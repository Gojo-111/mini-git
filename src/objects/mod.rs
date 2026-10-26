//! The three kinds of objects, in Git's exact format.

pub mod blob;
pub mod commit;
pub mod sha1;
pub mod store;
pub mod tree;

use std::fmt;

use crate::{Error, Result};

pub use commit::{Commit, Signature};
pub use store::Store;
pub use tree::{Mode, Tree, TreeEntry};

/// A 20-byte SHA-1 hash. A real type so it can't get mixed up with a path or a name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObjectId(pub [u8; 20]);

impl ObjectId {
    pub fn hash(data: &[u8]) -> Self {
        ObjectId(sha1::sha1(data))
    }

    pub fn from_hex(s: &str) -> Result<Self> {
        let bytes = s.as_bytes();
        if bytes.len() != 40 {
            return Err(Error::BadHash(s.to_string()));
        }
        let mut out = [0u8; 20];
        for (i, pair) in bytes.as_chunks::<2>().0.iter().enumerate() {
            let hi = hex_val(pair[0]).ok_or_else(|| Error::BadHash(s.to_string()))?;
            let lo = hex_val(pair[1]).ok_or_else(|| Error::BadHash(s.to_string()))?;
            out[i] = (hi << 4) | lo;
        }
        Ok(ObjectId(out))
    }

    pub fn to_hex(&self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// The 7-character form used in log, branch and checkout output.
    pub fn short(&self) -> String {
        self.to_hex()[..7].to_string()
    }
}

// Only lowercase, since that's what file names and refs use.
fn hex_val(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    }
}

pub fn is_hex(s: &str) -> bool {
    s.bytes().all(|c| hex_val(c).is_some())
}

impl fmt::Display for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl fmt::Debug for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "ObjectId({})", self.to_hex())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Blob,
    Tree,
    Commit,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Blob => "blob",
            Kind::Tree => "tree",
            Kind::Commit => "commit",
        }
    }

    pub fn parse(s: &[u8]) -> Option<Kind> {
        match s {
            b"blob" => Some(Kind::Blob),
            b"tree" => Some(Kind::Tree),
            b"commit" => Some(Kind::Commit),
            _ => None,
        }
    }
}

// Objects are short-lived, so the size gap between variants doesn't matter.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Object {
    Blob(Vec<u8>),
    Tree(Tree),
    Commit(Commit),
}

/// The bytes that get hashed and stored: `<type> <len>\0<content>`.
pub fn with_header(kind: Kind, content: &[u8]) -> Vec<u8> {
    let mut full = format!("{} {}\0", kind.as_str(), content.len()).into_bytes();
    full.extend_from_slice(content);
    full
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trip() {
        let hex = "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391";
        assert_eq!(ObjectId::from_hex(hex).unwrap().to_hex(), hex);
        assert!(ObjectId::from_hex("E69DE29BB2D1D6434B8B29AE775AD8C2E48C5391").is_err());
        assert!(ObjectId::from_hex("abc").is_err());
    }

    #[test]
    fn empty_blob_matches_git() {
        let id = ObjectId::hash(&with_header(Kind::Blob, b""));
        assert_eq!(id.to_hex(), "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391");
    }
}
