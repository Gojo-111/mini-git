use crate::refs::{self, Head};
use crate::repo::Repo;
use crate::{Error, GREEN, Output, Result};

pub fn run(
    repo: &Repo,
    create: Option<&str>,
    delete: Option<&str>,
    out: &mut Output,
) -> Result<()> {
    if let Some(name) = delete {
        return remove(repo, name, out);
    }
    if let Some(name) = create {
        let _lock = repo.lock()?;
        return create_branch(repo, name);
    }

    let head = refs::read_head(repo)?;
    if let Head::Detached(id) = &head {
        writeln!(
            out.out,
            "* {}",
            out.paint(GREEN, &format!("(HEAD detached at {})", id.short()))
        )?;
    }
    for name in refs::list_branches(repo)? {
        if head == Head::Branch(name.clone()) {
            writeln!(out.out, "* {}", out.paint(GREEN, &name))?;
        } else {
            writeln!(out.out, "  {name}")?;
        }
    }
    Ok(())
}

/// A new branch at the current commit. Caller holds the lock.
pub fn create_branch(repo: &Repo, name: &str) -> Result<()> {
    refs::check_branch_name(name)?;
    if refs::read_branch(repo, name)?.is_some() {
        return Err(Error::BranchExists(name.to_string()));
    }
    let id = refs::head_commit(repo)?.ok_or(Error::NoCommits)?;
    refs::write_branch(repo, name, &id)
}

fn remove(repo: &Repo, name: &str, out: &mut Output) -> Result<()> {
    let _lock = repo.lock()?;
    if refs::read_head(repo)? == Head::Branch(name.to_string()) {
        return Err(Error::DeleteCurrentBranch(name.to_string()));
    }
    let id = match refs::check_branch_name(name) {
        Ok(()) => refs::read_branch(repo, name)?,
        Err(_) => None,
    }
    .ok_or_else(|| Error::BranchNotFound(name.to_string()))?;
    refs::delete_branch(repo, name)?;
    writeln!(out.out, "Deleted branch {name} (was {})", id.short())?;
    Ok(())
}
