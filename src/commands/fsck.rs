use std::collections::HashMap;

use crate::index::Index;
use crate::objects::{Kind, Mode, Object, ObjectId};
use crate::refs::{self, Head};
use crate::repo::Repo;
use crate::{Error, Output, Result};

/// Reads every object, checks every hash, and checks every link between them.
pub fn run(repo: &Repo, out: &mut Output) -> Result<()> {
    let store = repo.store();
    let mut problems = Vec::new();
    let mut kinds: HashMap<ObjectId, Kind> = HashMap::new();
    let mut links: Vec<(ObjectId, ObjectId, Kind)> = Vec::new();

    let ids = store.all_ids()?;
    for id in &ids {
        match store.read(id) {
            Ok(Object::Blob(_)) => {
                kinds.insert(*id, Kind::Blob);
            }
            Ok(Object::Tree(t)) => {
                kinds.insert(*id, Kind::Tree);
                for e in t.entries {
                    let want = if e.mode == Mode::Dir {
                        Kind::Tree
                    } else {
                        Kind::Blob
                    };
                    links.push((*id, e.id, want));
                }
            }
            Ok(Object::Commit(c)) => {
                kinds.insert(*id, Kind::Commit);
                links.push((*id, c.tree, Kind::Tree));
                if let Some(p) = c.parent {
                    links.push((*id, p, Kind::Commit));
                }
            }
            Err(Error::Corrupted(_)) => problems.push(format!("{id} is corrupted")),
            Err(e) => problems.push(format!("{id}: {e}")),
        }
    }

    for (from, to, want) in links {
        match kinds.get(&to) {
            Some(k) if *k == want => {}
            Some(k) => problems.push(format!(
                "{from} points at {to} as a {}, but it's a {}",
                want.as_str(),
                k.as_str()
            )),
            None if store.exists(&to) => {} // already reported as broken above
            None => problems.push(format!("{from} points at missing {} {to}", want.as_str())),
        }
    }

    // Refs and the index should only point at things that exist.
    let mut refs_found: Vec<(String, ObjectId)> = Vec::new();
    match refs::list_branches(repo) {
        Ok(names) => {
            for name in names {
                match refs::read_branch(repo, &name) {
                    Ok(Some(id)) => refs_found.push((format!("branch {name}"), id)),
                    Ok(None) => {}
                    Err(e) => problems.push(e.to_string()),
                }
            }
        }
        Err(e) => problems.push(e.to_string()),
    }
    match refs::read_head(repo) {
        Ok(Head::Detached(id)) => refs_found.push(("HEAD".into(), id)),
        Ok(Head::Branch(_)) => {}
        Err(e) => problems.push(e.to_string()),
    }
    for (name, id) in refs_found {
        if kinds.get(&id) != Some(&Kind::Commit) {
            problems.push(format!("{name} points at {id}, which isn't a good commit"));
        }
    }
    match Index::load(repo) {
        Ok(index) => {
            for (path, e) in &index.entries {
                if kinds.get(&e.id) != Some(&Kind::Blob) {
                    problems.push(format!(
                        "index entry {path} points at missing or broken blob {}",
                        e.id
                    ));
                }
            }
        }
        Err(e) => problems.push(e.to_string()),
    }

    if problems.is_empty() {
        writeln!(out.out, "ok: {} objects checked, nothing wrong", ids.len())?;
        return Ok(());
    }
    for p in &problems {
        writeln!(out.out, "problem: {p}")?;
    }
    Err(Error::FsckFailed(problems.len()))
}
