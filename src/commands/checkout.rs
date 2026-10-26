//! The only command that writes to the working folder, so it's the careful one.
//! Every file it would touch is checked first. Then: the CHECKOUT_TARGET note,
//! deletes, writes, the index, HEAD, and finally removing the note.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use crate::commands::{commit_files, head_files};
use crate::index::{Index, IndexEntry};
use crate::objects::{Mode, ObjectId, blob, tree};
use crate::refs::{self, Head};
use crate::repo::{self, Repo, write_atomic};
use crate::{Error, Output, Result};

/// Test-only hook: stop with an error after this many files, to fake a crash.
const FAIL_AFTER_ENV: &str = "MGIT_TEST_CHECKOUT_FAIL_AFTER";

/// What's on disk at a path right now.
#[derive(Debug, PartialEq, Eq)]
enum Disk {
    Missing,
    File(Mode, ObjectId),
    Dir,
    /// A symlink or something else mgit won't touch.
    Other,
}

pub fn run(
    repo: &Repo,
    target: Option<&str>,
    new_branch: Option<&str>,
    out: &mut Output,
) -> Result<()> {
    let _lock = repo.lock()?;
    let head = refs::read_head(repo)?;

    // Work out where we're going.
    let (dest, dest_head, spec) = match new_branch {
        Some(name) => {
            refs::check_branch_name(name)?;
            if refs::read_branch(repo, name)?.is_some() {
                return Err(Error::BranchExists(name.to_string()));
            }
            let start = match target {
                Some(t) => Some(refs::resolve(repo, t)?),
                None => refs::head_commit(repo)?,
            };
            let Some(start) = start else {
                // No commits yet, so there's nothing to write. Just rename where HEAD points.
                refs::write_head(repo, &Head::Branch(name.to_string()))?;
                writeln!(out.out, "Switched to a new branch '{name}'")?;
                return Ok(());
            };
            (start, Head::Branch(name.to_string()), name.to_string())
        }
        None => {
            let t = target
                .ok_or_else(|| Error::Other("say which branch or commit to check out".into()))?;
            let branch = match refs::check_branch_name(t) {
                Ok(()) => refs::read_branch(repo, t)?,
                Err(_) => None,
            };
            match branch {
                Some(id) => (id, Head::Branch(t.to_string()), t.to_string()),
                None => {
                    let id = refs::resolve(repo, t)?;
                    (id, Head::Detached(id), id.to_hex())
                }
            }
        }
    };

    let store = repo.store();
    let current = head_files(repo)?;
    let wanted = commit_files(repo, &dest)?;
    let mut index = Index::load(repo)?;
    let staged = index.as_map();

    // Only paths that differ between the two commits get touched.
    let changing: Vec<String> = current
        .keys()
        .chain(wanted.keys())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|p| current.get(*p) != wanted.get(*p))
        .cloned()
        .collect();
    let deleting: BTreeSet<&str> = changing
        .iter()
        .filter(|p| !wanted.contains_key(*p))
        .map(String::as_str)
        .collect();

    // The safety check, all of it before anything is written.
    let mut disk = BTreeMap::new();
    let mut refuse = BTreeSet::new();
    for p in &changing {
        let (h, t, i) = (current.get(p), wanted.get(p), staged.get(p));
        let state = disk_state(repo, p, &index)?;

        let index_ok = i == h || i == t;
        let work_ok = match &state {
            Disk::Missing => h.is_none() || t.is_none(),
            Disk::File(m, id) => Some(&(*m, *id)) == h || Some(&(*m, *id)) == t,
            Disk::Dir => {
                // Fine to delete "nothing", but a folder where a file must go has
                // to be emptied by this same checkout first.
                if t.is_some() {
                    let mut warnings = Vec::new();
                    for f in repo::walk(repo, p, &mut warnings)? {
                        if !deleting.contains(f.path.as_str()) {
                            refuse.insert(f.path);
                        }
                    }
                    if !warnings.is_empty() {
                        refuse.insert(p.clone());
                    }
                }
                true
            }
            Disk::Other => false,
        };
        if !index_ok || !work_ok {
            refuse.insert(p.clone());
        }

        // Nothing in the way on the road to this file either.
        if t.is_some() {
            let parts: Vec<&str> = p.split('/').collect();
            for n in 1..parts.len() {
                let parent = parts[..n].join("/");
                match fs::symlink_metadata(repo.root.join(&parent)) {
                    Ok(m) if m.file_type().is_symlink() => {
                        refuse.insert(parent);
                    }
                    Ok(m) if !m.is_dir() && !deleting.contains(parent.as_str()) => {
                        refuse.insert(parent);
                    }
                    _ => {}
                }
            }
        }
        disk.insert(p.clone(), state);
    }
    if !refuse.is_empty() {
        return Err(Error::WouldOverwrite(refuse.into_iter().collect()));
    }

    // From here on things change. The note goes first so a crash leaves a trail.
    let note = format!("{}\n{spec}\n", dest.to_hex());
    if let Head::Branch(name) = &dest_head
        && new_branch.is_some()
    {
        refs::write_branch(repo, name, &dest)?;
    }
    write_atomic(&repo.path("CHECKOUT_TARGET"), note.as_bytes())?;

    let fail_after: Option<usize> = std::env::var(FAIL_AFTER_ENV)
        .ok()
        .and_then(|v| v.parse().ok());
    let mut touched = 0;
    let mut tick = || -> Result<()> {
        touched += 1;
        match fail_after {
            Some(n) if touched >= n => Err(Error::Other(format!(
                "stopped after {n} files ({FAIL_AFTER_ENV})"
            ))),
            _ => Ok(()),
        }
    };

    for p in &deleting {
        if let Some(Disk::File(..)) = disk.get(*p) {
            let abs = safe_path(repo, p)?;
            fs::remove_file(&abs)?;
            remove_empty_parents(repo, &abs);
            tick()?;
        }
    }

    for p in &changing {
        let Some(&(mode, id)) = wanted.get(p) else {
            continue;
        };
        if disk.get(p) == Some(&Disk::File(mode, id)) {
            continue; // Already right, maybe from an earlier run that got cut off.
        }
        let abs = safe_path(repo, p)?;
        if let Some(folder) = abs.parent() {
            fs::create_dir_all(folder)?;
        }
        if abs.is_dir() {
            fs::remove_dir(&abs)?;
        }
        write_working_file(&abs, &store.read_blob(&id)?, mode)?;
        tick()?;
    }

    // The index follows the target for every path that changed. Anything else
    // that was staged stays staged.
    for p in &changing {
        match wanted.get(p) {
            Some(&(mode, id)) => {
                let meta = fs::metadata(repo.root.join(p))?;
                index
                    .entries
                    .insert(p.clone(), IndexEntry::new(&meta, mode, id));
            }
            None => {
                index.entries.remove(p);
            }
        }
    }
    index.save(repo)?;

    // HEAD last, then the note goes away.
    refs::write_head(repo, &dest_head)?;
    fs::remove_file(repo.path("CHECKOUT_TARGET"))?;

    match &dest_head {
        Head::Branch(name) if new_branch.is_some() => {
            writeln!(out.out, "Switched to a new branch '{name}'")?
        }
        Head::Branch(name) if head == dest_head => writeln!(out.out, "Already on '{name}'")?,
        Head::Branch(name) => writeln!(out.out, "Switched to branch '{name}'")?,
        Head::Detached(id) => {
            let summary = store.read_commit(id)?.summary().to_string();
            writeln!(out.out, "HEAD is now at {} {summary}", id.short())?;
            writeln!(
                out.out,
                "You're not on a branch. `mgit checkout -b <name>` makes one here."
            )?;
        }
    }
    Ok(())
}

fn disk_state(repo: &Repo, rel: &str, index: &Index) -> Result<Disk> {
    let abs = repo.root.join(rel);
    let meta = match fs::symlink_metadata(&abs) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Disk::Missing),
        // A file sitting where a folder should be makes the path unreachable.
        Err(e) if e.kind() == io::ErrorKind::NotADirectory => return Ok(Disk::Missing),
        Err(e) => return Err(e.into()),
    };
    if meta.file_type().is_symlink() {
        return Ok(Disk::Other);
    }
    if meta.is_dir() {
        return Ok(Disk::Dir);
    }
    if !meta.is_file() {
        return Ok(Disk::Other);
    }
    let mode = Mode::from_permissions(meta.mode());
    if let Some(e) = index.entries.get(rel)
        && e.stat_matches(&meta, index.mtime)
    {
        return Ok(Disk::File(mode, e.id));
    }
    Ok(Disk::File(mode, blob::blob_id(&fs::read(&abs)?)))
}

/// Checks a path right before it's written or deleted: clean names, inside the
/// repo, and no symlinked folder on the way there.
fn safe_path(repo: &Repo, rel: &str) -> Result<PathBuf> {
    let mut abs = repo.root.clone();
    let parts: Vec<&str> = rel.split('/').collect();
    for (n, part) in parts.iter().enumerate() {
        tree::check_name(part)?;
        abs.push(part);
        if n + 1 < parts.len()
            && let Ok(m) = fs::symlink_metadata(&abs)
            && m.file_type().is_symlink()
        {
            return Err(Error::BadPath(
                rel.into(),
                "won't write through a symlinked folder".into(),
            ));
        }
    }
    if repo::is_skipped(rel) || !abs.starts_with(&repo.root) {
        return Err(Error::BadPath(
            rel.into(),
            "outside the repo's working folder".into(),
        ));
    }
    Ok(abs)
}

/// Same temp-then-rename idea as inside `.minigit`, so a file is never half written.
fn write_working_file(abs: &Path, data: &[u8], mode: Mode) -> Result<()> {
    let name = abs.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = abs.with_file_name(format!(".{name}.mgit-tmp-{}", std::process::id()));
    let result = (|| -> Result<()> {
        let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        repo::set_mode(&tmp, mode)?;
        fs::rename(&tmp, abs)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn remove_empty_parents(repo: &Repo, abs: &Path) {
    let mut folder = abs.parent();
    while let Some(f) = folder {
        if f == repo.root || fs::remove_dir(f).is_err() {
            break;
        }
        folder = f.parent();
    }
}
