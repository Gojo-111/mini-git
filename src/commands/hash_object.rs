use std::fs;
use std::path::Path;

use crate::objects::{Kind, blob};
use crate::repo::Repo;
use crate::{Output, Result};

/// Prints the blob hash a file would get. With `write`, also stores it.
pub fn run(repo: &Repo, cwd: &Path, file: &str, write: bool, out: &mut Output) -> Result<()> {
    let content = fs::read(cwd.join(file))?;
    let id = if write {
        repo.store().write(Kind::Blob, &content)?
    } else {
        blob::blob_id(&content)
    };
    writeln!(out.out, "{id}")?;
    Ok(())
}
