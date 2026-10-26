use crate::objects::{Mode, Object};
use crate::refs;
use crate::repo::Repo;
use crate::{Output, Result};

/// Prints what's inside an object, like `git cat-file -p`.
pub fn run(repo: &Repo, name: &str, out: &mut Output) -> Result<()> {
    let store = repo.store();
    let id = match store.resolve_prefix(name) {
        Ok(id) => id,
        // Let branch names work too, it's handy.
        Err(e) => refs::resolve(repo, name).map_err(|_| e)?,
    };
    match store.read(&id)? {
        Object::Blob(data) => out.out.write_all(&data)?,
        Object::Commit(c) => out.out.write_all(&c.serialize())?,
        Object::Tree(tree) => {
            for e in tree.entries {
                let kind = if e.mode == Mode::Dir { "tree" } else { "blob" };
                writeln!(
                    out.out,
                    "{:0>6} {kind} {}\t{}",
                    e.mode.as_str(),
                    e.id,
                    e.name
                )?;
            }
        }
    }
    Ok(())
}
