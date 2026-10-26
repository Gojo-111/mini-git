//! Trees: one per folder, each entry is `<mode> <name>\0<20 raw hash bytes>`.

use super::ObjectId;
use crate::{Error, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    File,
    Exec,
    Dir,
}

impl Mode {
    /// How the mode is spelled inside a tree. Note: no leading zero on folders.
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::File => "100644",
            Mode::Exec => "100755",
            Mode::Dir => "40000",
        }
    }

    pub fn parse(s: &[u8]) -> Option<Mode> {
        match s {
            b"100644" => Some(Mode::File),
            b"100755" => Some(Mode::Exec),
            b"40000" => Some(Mode::Dir),
            _ => None,
        }
    }

    /// The number form stored in the index.
    pub fn as_u32(self) -> u32 {
        match self {
            Mode::File => 0o100644,
            Mode::Exec => 0o100755,
            Mode::Dir => 0o040000,
        }
    }

    pub fn from_u32(n: u32) -> Option<Mode> {
        match n {
            0o100644 => Some(Mode::File),
            0o100755 => Some(Mode::Exec),
            0o040000 => Some(Mode::Dir),
            _ => None,
        }
    }

    /// Executable if the owner can run it, same as Git.
    pub fn from_permissions(unix_mode: u32) -> Mode {
        if unix_mode & 0o100 != 0 {
            Mode::Exec
        } else {
            Mode::File
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeEntry {
    pub mode: Mode,
    pub name: String,
    pub id: ObjectId,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tree {
    pub entries: Vec<TreeEntry>,
}

/// Git sorts folders as if their name ended in `/`, so `foo.txt` comes before `foo/`.
fn sort_key(e: &TreeEntry) -> Vec<u8> {
    let mut key = e.name.as_bytes().to_vec();
    if e.mode == Mode::Dir {
        key.push(b'/');
    }
    key
}

/// The rules every entry name has to follow before Mini Git trusts it.
pub fn check_name(name: &str) -> Result<()> {
    let bad = |why: &str| Err(Error::BadPath(name.to_string(), why.to_string()));
    if name.is_empty() {
        return bad("empty name in a tree");
    }
    if name == "." || name == ".." {
        return bad("'.' and '..' aren't allowed in a tree");
    }
    if name.contains('/') || name.contains('\0') {
        return bad("names in a tree can't contain '/' or a zero byte");
    }
    if name == ".minigit" || name == ".git" {
        return bad("a tree can't contain a repo folder");
    }
    Ok(())
}

impl Tree {
    pub fn serialize(&self) -> Vec<u8> {
        let mut entries = self.entries.clone();
        entries.sort_by_key(sort_key);
        let mut out = Vec::new();
        for e in &entries {
            out.extend_from_slice(e.mode.as_str().as_bytes());
            out.push(b' ');
            out.extend_from_slice(e.name.as_bytes());
            out.push(0);
            out.extend_from_slice(&e.id.0);
        }
        out
    }

    /// Parses a tree and checks every name. `id` is only used in error messages.
    pub fn parse(data: &[u8], id: &str) -> Result<Tree> {
        let corrupt = || Error::Corrupted(id.to_string());
        let mut entries: Vec<TreeEntry> = Vec::new();
        let mut rest = data;
        while !rest.is_empty() {
            let space = rest.iter().position(|&b| b == b' ').ok_or_else(corrupt)?;
            let mode = Mode::parse(&rest[..space]).ok_or_else(corrupt)?;
            rest = &rest[space + 1..];

            let nul = rest.iter().position(|&b| b == 0).ok_or_else(corrupt)?;
            let name = std::str::from_utf8(&rest[..nul])
                .map_err(|_| {
                    Error::BadPath(
                        String::from_utf8_lossy(&rest[..nul]).into(),
                        "not UTF-8".into(),
                    )
                })?
                .to_string();
            check_name(&name)?;
            rest = &rest[nul + 1..];

            if rest.len() < 20 {
                return Err(corrupt());
            }
            let mut hash = [0u8; 20];
            hash.copy_from_slice(&rest[..20]);
            rest = &rest[20..];

            if entries.iter().any(|e| e.name == name) {
                return Err(Error::BadPath(name, "listed twice in one tree".into()));
            }
            entries.push(TreeEntry {
                mode,
                name,
                id: ObjectId(hash),
            });
        }
        Ok(Tree { entries })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn entry(mode: Mode, name: &str) -> TreeEntry {
        TreeEntry {
            mode,
            name: name.into(),
            id: ObjectId([7; 20]),
        }
    }

    #[test]
    fn folders_sort_with_a_slash() {
        let tree = Tree {
            entries: vec![
                entry(Mode::Dir, "foo"),
                entry(Mode::File, "foo.txt"),
                entry(Mode::File, "foo-bar"),
            ],
        };
        let parsed = Tree::parse(&tree.serialize(), "x").unwrap();
        let names: Vec<_> = parsed.entries.iter().map(|e| e.name.as_str()).collect();
        // '-' < '.' < '/'
        assert_eq!(names, ["foo-bar", "foo.txt", "foo"]);
    }

    #[test]
    fn bad_names_are_rejected() {
        for name in ["..", ".", "", ".minigit", ".git", "a/b"] {
            let mut data = b"100644 ".to_vec();
            data.extend_from_slice(name.as_bytes());
            data.push(0);
            data.extend_from_slice(&[1; 20]);
            assert!(
                Tree::parse(&data, "x").is_err(),
                "{name:?} should be rejected"
            );
        }
    }

    #[test]
    fn truncated_tree_is_corrupt() {
        let tree = Tree {
            entries: vec![entry(Mode::File, "a")],
        };
        let data = tree.serialize();
        assert!(Tree::parse(&data[..data.len() - 1], "x").is_err());
    }

    proptest! {
        #[test]
        fn round_trip(names in proptest::collection::btree_set("[a-zA-Z0-9_.-]{1,12}", 0..20), dirs in any::<u32>()) {
            let entries: Vec<TreeEntry> = names
                .iter()
                .filter(|n| n.as_str() != "." && n.as_str() != ".." && n.as_str() != ".git" && n.as_str() != ".minigit")
                .enumerate()
                .map(|(i, n)| {
                    let mode = if dirs & (1 << (i % 32)) != 0 { Mode::Dir } else { Mode::File };
                    TreeEntry { mode, name: n.clone(), id: ObjectId([i as u8; 20]) }
                })
                .collect();
            let tree = Tree { entries };
            let bytes = tree.serialize();
            let parsed = Tree::parse(&bytes, "x").unwrap();
            prop_assert_eq!(parsed.serialize(), bytes);
            prop_assert_eq!(parsed.entries.len(), tree.entries.len());
        }
    }
}
