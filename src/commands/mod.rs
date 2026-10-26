//! One file per command. Nothing in here prints to the terminal directly,
//! everything goes through `Output`.

pub mod add;
pub mod branch;
pub mod cat_file;
pub mod checkout;
pub mod commit;
pub mod diff;
pub mod fsck;
pub mod hash_object;
pub mod init;
pub mod log;
pub mod status;

use std::collections::BTreeMap;

use crate::Result;
use crate::index::Index;
use crate::objects::{Mode, ObjectId, Store, Tree, TreeEntry};
use crate::refs;
use crate::repo::Repo;

/// Path to (mode, blob hash) for every file in a snapshot.
pub type FileMap = BTreeMap<String, (Mode, ObjectId)>;

/// Flattens a tree into every file under it, with full paths.
pub fn flatten_tree(store: &Store, id: &ObjectId) -> Result<FileMap> {
    let mut out = FileMap::new();
    flatten_into(store, id, "", &mut out)?;
    Ok(out)
}

fn flatten_into(store: &Store, id: &ObjectId, prefix: &str, out: &mut FileMap) -> Result<()> {
    for e in store.read_tree(id)?.entries {
        let path = format!("{prefix}{}", e.name);
        if e.mode == Mode::Dir {
            flatten_into(store, &e.id, &format!("{path}/"), out)?;
        } else {
            out.insert(path, (e.mode, e.id));
        }
    }
    Ok(())
}

/// The files in HEAD's commit, or nothing on a fresh repo.
pub fn head_files(repo: &Repo) -> Result<FileMap> {
    match refs::head_commit(repo)? {
        Some(id) => commit_files(repo, &id),
        None => Ok(FileMap::new()),
    }
}

pub fn commit_files(repo: &Repo, commit: &ObjectId) -> Result<FileMap> {
    let store = repo.store();
    let c = store.read_commit(commit)?;
    flatten_tree(&store, &c.tree)
}

/// Writes trees for everything in the index and returns the root tree's hash.
pub fn write_tree(store: &Store, index: &Index) -> Result<ObjectId> {
    #[derive(Default)]
    struct Folder {
        files: Vec<TreeEntry>,
        folders: BTreeMap<String, Folder>,
    }

    let mut root = Folder::default();
    for (path, e) in &index.entries {
        let mut parts: Vec<&str> = path.split('/').collect();
        let name = parts.pop().unwrap_or_default();
        let mut folder = &mut root;
        for p in parts {
            folder = folder.folders.entry(p.to_string()).or_default();
        }
        folder.files.push(TreeEntry {
            mode: e.mode,
            name: name.to_string(),
            id: e.id,
        });
    }

    // Deepest folders first, since a tree needs its children's hashes.
    fn write(store: &Store, folder: Folder) -> Result<ObjectId> {
        let mut entries = folder.files;
        for (name, sub) in folder.folders {
            let id = write(store, sub)?;
            entries.push(TreeEntry {
                mode: Mode::Dir,
                name,
                id,
            });
        }
        store.write(crate::objects::Kind::Tree, &Tree { entries }.serialize())
    }
    write(store, root)
}
