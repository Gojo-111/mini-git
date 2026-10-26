use std::path::Path;

use crate::{Output, Result, repo};

pub fn run(cwd: &Path, out: &mut Output) -> Result<()> {
    let dir = cwd.join(repo::REPO_DIR);
    if repo::init(cwd)? {
        writeln!(out.out, "Initialized empty mgit repo in {}", dir.display())?;
    } else {
        writeln!(
            out.out,
            "already a repo ({} exists), nothing changed",
            dir.display()
        )?;
    }
    Ok(())
}
