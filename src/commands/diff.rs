use std::fs;

use crate::commands::status::{Change, compare, working_files};
use crate::commands::{FileMap, head_files};
use crate::diff::unified;
use crate::index::Index;
use crate::objects::{ObjectId, blob};
use crate::repo::Repo;
use crate::{BOLD, CYAN, GREEN, Output, RED, Result};

/// Where one side of a diff gets its bytes from.
enum Side {
    Stored,
    Working,
}

pub fn run(repo: &Repo, staged: bool, out: &mut Output) -> Result<()> {
    let index = Index::load(repo)?;
    let index_map = index.as_map();
    let mut warnings = Vec::new();

    let (old, new, new_side) = if staged {
        (head_files(repo)?, index_map.clone(), Side::Stored)
    } else {
        // Untracked files aren't part of `mgit diff`, same as Git.
        let work: FileMap = working_files(repo, &index, &mut warnings)?
            .into_iter()
            .filter(|(p, _)| index_map.contains_key(p))
            .collect();
        (index_map.clone(), work, Side::Working)
    };

    for (path, change) in compare(&old, &new) {
        let before = old.get(&path);
        let after = new.get(&path);
        let old_bytes = match before {
            Some((_, id)) => read(repo, &Side::Stored, &path, id)?,
            None => Vec::new(),
        };
        let new_bytes = match after {
            Some((_, id)) => read(repo, &new_side, &path, id)?,
            None => Vec::new(),
        };

        writeln!(
            out.out,
            "{}",
            out.paint(BOLD, &format!("diff --git a/{path} b/{path}"))
        )?;
        match (change, before, after) {
            (Change::New, _, Some((mode, _))) => {
                writeln!(out.out, "new file mode {}", mode.as_str())?
            }
            (Change::Deleted, Some((mode, _)), _) => {
                writeln!(out.out, "deleted file mode {}", mode.as_str())?
            }
            (Change::Modified, Some((m1, _)), Some((m2, _))) if m1 != m2 => {
                writeln!(
                    out.out,
                    "old mode {}\nnew mode {}",
                    m1.as_str(),
                    m2.as_str()
                )?;
            }
            _ => {}
        }
        if old_bytes == new_bytes {
            continue;
        }
        if blob::is_binary(&old_bytes) || blob::is_binary(&new_bytes) {
            writeln!(out.out, "binary files differ")?;
            continue;
        }
        let a = if before.is_some() {
            format!("a/{path}")
        } else {
            "/dev/null".into()
        };
        let b = if after.is_some() {
            format!("b/{path}")
        } else {
            "/dev/null".into()
        };
        writeln!(out.out, "{}", out.paint(BOLD, &format!("--- {a}")))?;
        writeln!(out.out, "{}", out.paint(BOLD, &format!("+++ {b}")))?;
        for line in unified(&old_bytes, &new_bytes) {
            let colored = match line.as_bytes().first() {
                Some(b'@') => out.paint(CYAN, &line),
                Some(b'-') => out.paint(RED, &line),
                Some(b'+') => out.paint(GREEN, &line),
                _ => line,
            };
            writeln!(out.out, "{colored}")?;
        }
    }

    for w in warnings {
        writeln!(out.err, "warning: {w}")?;
    }
    Ok(())
}

fn read(repo: &Repo, side: &Side, path: &str, id: &ObjectId) -> Result<Vec<u8>> {
    match side {
        Side::Stored => repo.store().read_blob(id),
        Side::Working => Ok(fs::read(repo.root.join(path))?),
    }
}
