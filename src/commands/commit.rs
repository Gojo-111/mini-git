use std::time::{SystemTime, UNIX_EPOCH};

use crate::commands::write_tree;
use crate::index::Index;
use crate::objects::{Commit, Kind, Signature};
use crate::refs::{self, Head};
use crate::repo::Repo;
use crate::{Error, Output, Result, config};

pub fn run(repo: &Repo, message: &str, out: &mut Output) -> Result<()> {
    let _lock = repo.lock()?;
    let author = config::author(repo)?;
    let index = Index::load(repo)?;
    let store = repo.store();
    let parent = refs::head_commit(repo)?;

    if index.entries.is_empty() && parent.is_none() {
        return Err(Error::NothingToCommit);
    }
    let tree = write_tree(&store, &index)?;
    if let Some(p) = &parent
        && store.read_commit(p)?.tree == tree
    {
        return Err(Error::NothingToCommit);
    }

    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let sig = Signature {
        name: author.name,
        email: author.email,
        time,
        tz: "+0000".into(),
    };
    let mut message = message.trim_end().to_string();
    if message.is_empty() {
        return Err(Error::Other(
            "empty commit message, pass one with -m".into(),
        ));
    }
    message.push('\n');

    let commit = Commit {
        tree,
        parent,
        author: sig.clone(),
        committer: sig,
        message,
    };
    let id = store.write(Kind::Commit, &commit.serialize())?;
    // The commit exists on disk before anything points at it.
    refs::advance_head(repo, &id)?;

    let place = match refs::read_head(repo)? {
        Head::Branch(name) => name,
        Head::Detached(_) => "detached HEAD".into(),
    };
    let root = if parent.is_none() {
        " (root-commit)"
    } else {
        ""
    };
    writeln!(
        out.out,
        "[{place}{root} {}] {}",
        id.short(),
        commit.summary()
    )?;
    Ok(())
}
