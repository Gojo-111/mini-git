use std::collections::BTreeSet;

use crate::commands::{FileMap, head_files};
use crate::index::Index;
use crate::refs::{self, Head};
use crate::repo::{self, Repo};
use crate::{GREEN, Output, RED, Result};

/// Every file in the working folder with its blob hash, quick check included.
pub fn working_files(repo: &Repo, index: &Index, warnings: &mut Vec<String>) -> Result<FileMap> {
    let mut out = FileMap::new();
    for f in repo::walk(repo, "", warnings)? {
        let id = repo::working_id(repo, &f, index.entries.get(&f.path), index.mtime)?;
        out.insert(f.path.clone(), (f.mode(), id));
    }
    Ok(out)
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Change {
    New,
    Modified,
    Deleted,
}

impl Change {
    fn label(self) -> &'static str {
        match self {
            Change::New => "new file:   ",
            Change::Modified => "modified:   ",
            Change::Deleted => "deleted:    ",
        }
    }
}

/// What changed going from snapshot `a` to snapshot `b`.
pub fn compare(a: &FileMap, b: &FileMap) -> Vec<(String, Change)> {
    let paths: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    paths
        .into_iter()
        .filter_map(|p| match (a.get(p), b.get(p)) {
            (None, Some(_)) => Some((p.clone(), Change::New)),
            (Some(_), None) => Some((p.clone(), Change::Deleted)),
            (Some(x), Some(y)) if x != y => Some((p.clone(), Change::Modified)),
            _ => None,
        })
        .collect()
}

pub fn run(repo: &Repo, out: &mut Output) -> Result<()> {
    let index = Index::load(repo)?;
    let head = head_files(repo)?;
    let staged_map = index.as_map();
    let mut warnings = Vec::new();
    let work = working_files(repo, &index, &mut warnings)?;

    for w in &warnings {
        writeln!(out.err, "warning: {w}")?;
    }

    match refs::read_head(repo)? {
        Head::Branch(name) => writeln!(out.out, "On branch {name}")?,
        Head::Detached(id) => writeln!(out.out, "HEAD detached at {}", id.short())?,
    }
    if refs::head_commit(repo)?.is_none() {
        writeln!(out.out, "\nNo commits yet")?;
    }

    let staged = compare(&head, &staged_map);
    // Changed but not staged: only files the index knows about.
    let unstaged: Vec<_> = compare(&staged_map, &work)
        .into_iter()
        .filter(|(_, c)| *c != Change::New)
        .collect();
    let untracked: Vec<&String> = work
        .keys()
        .filter(|p| !staged_map.contains_key(*p))
        .collect();

    if !staged.is_empty() {
        writeln!(out.out, "\nChanges to be committed:")?;
        for (path, change) in &staged {
            writeln!(
                out.out,
                "  {}",
                out.paint(GREEN, &format!("{}{path}", change.label()))
            )?;
        }
    }
    if !unstaged.is_empty() {
        writeln!(out.out, "\nChanges not staged for commit:")?;
        for (path, change) in &unstaged {
            writeln!(
                out.out,
                "  {}",
                out.paint(RED, &format!("{}{path}", change.label()))
            )?;
        }
    }
    if !untracked.is_empty() {
        writeln!(out.out, "\nUntracked files:")?;
        for path in &untracked {
            writeln!(out.out, "  {}", out.paint(RED, path))?;
        }
    }

    if staged.is_empty() && unstaged.is_empty() {
        if untracked.is_empty() {
            writeln!(out.out, "\nnothing to commit, working folder clean")?;
        } else {
            writeln!(out.out, "\nnothing staged, use `mgit add` to track files")?;
        }
    }
    Ok(())
}
