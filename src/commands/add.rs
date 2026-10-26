use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;

use crate::index::{Index, IndexEntry};
use crate::objects::Kind;
use crate::repo::{self, Repo};
use crate::{Error, Output, Result};

pub fn run(repo: &Repo, cwd: &Path, paths: &[String], out: &mut Output) -> Result<()> {
    let _lock = repo.lock()?;
    let mut index = Index::load(repo)?;
    let store = repo.store();
    let mut warnings = Vec::new();

    for input in paths {
        let rel = repo.relative_path(cwd, input)?;
        if repo::is_skipped(&rel) {
            return Err(Error::BadPath(
                input.clone(),
                "mgit always skips .minigit, .git and target at the repo root".into(),
            ));
        }
        let files = repo::walk(repo, &rel, &mut warnings)?;
        let under = |p: &str| rel.is_empty() || p == rel || p.starts_with(&format!("{rel}/"));
        let tracked: Vec<String> = index.entries.keys().filter(|p| under(p)).cloned().collect();

        if files.is_empty() && tracked.is_empty() {
            match fs::symlink_metadata(repo.root.join(&rel)) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    return Err(Error::PathNotFound(input.clone()));
                }
                _ => continue,
            }
        }

        // Tracked files that are gone get their delete staged.
        let present: HashSet<&str> = files.iter().map(|f| f.path.as_str()).collect();
        for p in tracked {
            if !present.contains(p.as_str()) {
                index.entries.remove(&p);
            }
        }

        for f in &files {
            if let Some(e) = index.entries.get(&f.path)
                && e.stat_matches(&f.meta, index.mtime)
            {
                continue;
            }
            let content = fs::read(repo.root.join(&f.path))?;
            let id = store.write(Kind::Blob, &content)?;
            remove_conflicts(&mut index, &f.path);
            index
                .entries
                .insert(f.path.clone(), IndexEntry::new(&f.meta, f.mode(), id));
        }
    }

    // Blobs are all written, now the index can point at them.
    index.save(repo)?;
    for w in warnings {
        writeln!(out.err, "warning: {w}")?;
    }
    Ok(())
}

/// A path can't be both a file and a folder. Drop whichever entries clash with it.
fn remove_conflicts(index: &mut Index, path: &str) {
    let inside = format!("{path}/");
    index.entries.retain(|p, _| {
        let is_parent = path.starts_with(&format!("{p}/"));
        !is_parent && !p.starts_with(&inside)
    });
}
