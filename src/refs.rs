//! HEAD and branches. A branch is just a file holding a hash and a newline.

use std::fs;
use std::io;

use crate::objects::{Kind, ObjectId, is_hex};
use crate::repo::{Repo, write_atomic};
use crate::{Error, Result};

pub const DEFAULT_BRANCH: &str = "Dmain";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Head {
    Branch(String),
    Detached(ObjectId),
}

pub fn read_head(repo: &Repo) -> Result<Head> {
    let text = fs::read_to_string(repo.path("HEAD"))
        .map_err(|e| Error::BadRef("HEAD".into(), e.to_string()))?;
    let line = text.strip_suffix('\n').unwrap_or(&text);
    if let Some(name) = line.strip_prefix("ref: refs/heads/") {
        check_branch_name(name)
            .map_err(|_| Error::BadRef("HEAD".into(), "bad branch name".into()))?;
        return Ok(Head::Branch(name.to_string()));
    }
    parse_hash(line)
        .map(Head::Detached)
        .ok_or_else(|| Error::BadRef("HEAD".into(), "not a hash or a `ref:` line".into()))
}

pub fn write_head(repo: &Repo, head: &Head) -> Result<()> {
    let text = match head {
        Head::Branch(name) => format!("ref: refs/heads/{name}\n"),
        Head::Detached(id) => format!("{id}\n"),
    };
    write_atomic(&repo.path("HEAD"), text.as_bytes())
}

fn parse_hash(s: &str) -> Option<ObjectId> {
    if s.len() == 40 && is_hex(s) {
        ObjectId::from_hex(s).ok()
    } else {
        None
    }
}

/// A branch's commit, or None if the branch doesn't exist.
pub fn read_branch(repo: &Repo, name: &str) -> Result<Option<ObjectId>> {
    let path = repo.path("refs/heads").join(name);
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let line = text.strip_suffix('\n').unwrap_or(&text);
    parse_hash(line).map(Some).ok_or_else(|| {
        Error::BadRef(
            format!(".minigit/refs/heads/{name}"),
            "not a valid hash".into(),
        )
    })
}

pub fn write_branch(repo: &Repo, name: &str, id: &ObjectId) -> Result<()> {
    check_branch_name(name)?;
    write_atomic(
        &repo.path("refs/heads").join(name),
        format!("{id}\n").as_bytes(),
    )
}

pub fn delete_branch(repo: &Repo, name: &str) -> Result<()> {
    fs::remove_file(repo.path("refs/heads").join(name))?;
    Ok(())
}

pub fn list_branches(repo: &Repo) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(repo.path("refs/heads"))? {
        let entry = entry?;
        if let Some(name) = entry.file_name().to_str()
            && entry.file_type()?.is_file()
            && check_branch_name(name).is_ok()
        {
            names.push(name.to_string());
        }
    }
    names.sort();
    Ok(names)
}

/// The commit HEAD points at, or None on a branch with no commits yet.
pub fn head_commit(repo: &Repo) -> Result<Option<ObjectId>> {
    match read_head(repo)? {
        Head::Branch(name) => read_branch(repo, &name),
        Head::Detached(id) => Ok(Some(id)),
    }
}

/// Moves whatever HEAD points at to a new commit: the branch, or HEAD itself.
pub fn advance_head(repo: &Repo, id: &ObjectId) -> Result<()> {
    match read_head(repo)? {
        Head::Branch(name) => write_branch(repo, &name, id),
        Head::Detached(_) => write_head(repo, &Head::Detached(*id)),
    }
}

/// Letters, digits, `.`, `_`, `-`. No leading `-` or `.`, no `..`, no `.lock` ending.
pub fn check_branch_name(name: &str) -> Result<()> {
    let ok = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        && !name.starts_with(['-', '.'])
        && !name.contains("..")
        && !name.ends_with(".lock");
    if ok {
        Ok(())
    } else {
        Err(Error::BadBranchName(name.to_string()))
    }
}

/// Turns a name into a commit: branch first, then a full or short hash.
pub fn resolve(repo: &Repo, name: &str) -> Result<ObjectId> {
    if name == "HEAD" {
        return head_commit(repo)?.ok_or(Error::NoCommits);
    }
    if check_branch_name(name).is_ok()
        && let Some(id) = read_branch(repo, name)?
    {
        return Ok(id);
    }
    if name.len() < 4 || !is_hex(name) {
        return Err(Error::UnknownRevision(name.to_string()));
    }
    let store = repo.store();
    let id = store.resolve_prefix(name)?;
    let (kind, _) = store.read_raw(&id)?;
    if kind != Kind::Commit {
        return Err(Error::WrongKind(
            id.short(),
            kind.as_str().into(),
            "commit".into(),
        ));
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branch_names() {
        for good in ["Dmain", "experiment", "fix-1", "v1.0", "a_b"] {
            assert!(check_branch_name(good).is_ok(), "{good}");
        }
        for bad in ["", "-x", ".x", "a..b", "x.lock", "a/b", "sp ace", "ü"] {
            assert!(check_branch_name(bad).is_err(), "{bad}");
        }
    }
}
