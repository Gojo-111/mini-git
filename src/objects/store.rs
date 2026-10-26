//! The only code that touches `.minigit/objects/`.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;

use super::{Commit, Kind, Object, ObjectId, Tree, is_hex, with_header};
use crate::repo::write_atomic;
use crate::{Error, Result};

pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(dir: PathBuf) -> Store {
        Store { dir }
    }

    fn path_for(&self, id: &ObjectId) -> PathBuf {
        let hex = id.to_hex();
        self.dir.join(&hex[..2]).join(&hex[2..])
    }

    pub fn exists(&self, id: &ObjectId) -> bool {
        self.path_for(id).exists()
    }

    /// Stores an object and returns its hash. Already there means already right.
    pub fn write(&self, kind: Kind, content: &[u8]) -> Result<ObjectId> {
        let full = with_header(kind, content);
        let id = ObjectId::hash(&full);
        let path = self.path_for(&id);
        if path.exists() {
            return Ok(id);
        }
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&full)?;
        let compressed = enc.finish()?;
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        write_atomic(&path, &compressed)?;
        Ok(id)
    }

    /// Reads an object back, checking its header and its hash on the way.
    pub fn read_raw(&self, id: &ObjectId) -> Result<(Kind, Vec<u8>)> {
        let hex = id.to_hex();
        let compressed = match fs::read(self.path_for(id)) {
            Ok(c) => c,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(Error::ObjectNotFound(hex));
            }
            Err(e) => return Err(e.into()),
        };
        let mut full = Vec::new();
        ZlibDecoder::new(&compressed[..])
            .read_to_end(&mut full)
            .map_err(|_| Error::Corrupted(hex.clone()))?;

        if ObjectId::hash(&full) != *id {
            return Err(Error::Corrupted(hex));
        }

        let nul = full
            .iter()
            .position(|&b| b == 0)
            .ok_or_else(|| Error::Corrupted(hex.clone()))?;
        let header = &full[..nul];
        let space = header
            .iter()
            .position(|&b| b == b' ')
            .ok_or_else(|| Error::Corrupted(hex.clone()))?;
        let kind = Kind::parse(&header[..space]).ok_or_else(|| Error::Corrupted(hex.clone()))?;
        let len: usize = std::str::from_utf8(&header[space + 1..])
            .ok()
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| Error::Corrupted(hex.clone()))?;
        let content = full.split_off(nul + 1);
        if content.len() != len {
            return Err(Error::Corrupted(hex));
        }
        Ok((kind, content))
    }

    pub fn read(&self, id: &ObjectId) -> Result<Object> {
        let hex = id.to_hex();
        let (kind, content) = self.read_raw(id)?;
        Ok(match kind {
            Kind::Blob => Object::Blob(content),
            Kind::Tree => Object::Tree(Tree::parse(&content, &hex)?),
            Kind::Commit => Object::Commit(Commit::parse(&content, &hex)?),
        })
    }

    fn wrong_kind(id: &ObjectId, got: Kind, want: Kind) -> Error {
        Error::WrongKind(id.short(), got.as_str().into(), want.as_str().into())
    }

    pub fn read_blob(&self, id: &ObjectId) -> Result<Vec<u8>> {
        match self.read_raw(id)? {
            (Kind::Blob, c) => Ok(c),
            (k, _) => Err(Self::wrong_kind(id, k, Kind::Blob)),
        }
    }

    pub fn read_tree(&self, id: &ObjectId) -> Result<Tree> {
        match self.read(id)? {
            Object::Tree(t) => Ok(t),
            Object::Blob(_) => Err(Self::wrong_kind(id, Kind::Blob, Kind::Tree)),
            Object::Commit(_) => Err(Self::wrong_kind(id, Kind::Commit, Kind::Tree)),
        }
    }

    pub fn read_commit(&self, id: &ObjectId) -> Result<Commit> {
        match self.read(id)? {
            Object::Commit(c) => Ok(c),
            Object::Blob(_) => Err(Self::wrong_kind(id, Kind::Blob, Kind::Commit)),
            Object::Tree(_) => Err(Self::wrong_kind(id, Kind::Tree, Kind::Commit)),
        }
    }

    /// Turns a short hash like `a1b2` into the full one. Never guesses.
    pub fn resolve_prefix(&self, prefix: &str) -> Result<ObjectId> {
        if prefix.len() < 4 || prefix.len() > 40 || !is_hex(prefix) {
            return Err(Error::BadHash(prefix.to_string()));
        }
        if prefix.len() == 40 {
            let id = ObjectId::from_hex(prefix)?;
            return if self.exists(&id) {
                Ok(id)
            } else {
                Err(Error::ObjectNotFound(prefix.into()))
            };
        }
        let (folder, rest) = prefix.split_at(2);
        let mut found = Vec::new();
        match fs::read_dir(self.dir.join(folder)) {
            Ok(entries) => {
                for entry in entries {
                    let name = entry?.file_name();
                    let Some(name) = name.to_str() else { continue };
                    if name.len() == 38 && is_hex(name) && name.starts_with(rest) {
                        found.push(format!("{folder}{name}"));
                    }
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        match found.len() {
            0 => Err(Error::ObjectNotFound(prefix.into())),
            1 => ObjectId::from_hex(&found[0]),
            _ => Err(Error::AmbiguousHash(prefix.into())),
        }
    }

    /// Every object id on disk, for fsck. Temp files and strays are skipped.
    pub fn all_ids(&self) -> Result<Vec<ObjectId>> {
        let mut ids = Vec::new();
        for folder in fs::read_dir(&self.dir)? {
            let folder = folder?;
            let fname = folder.file_name();
            let Some(fname) = fname.to_str() else {
                continue;
            };
            if fname.len() != 2 || !is_hex(fname) || !folder.file_type()?.is_dir() {
                continue;
            }
            for file in fs::read_dir(folder.path())? {
                let name = file?.file_name();
                let Some(name) = name.to_str() else { continue };
                if name.len() == 38 && is_hex(name) {
                    ids.push(ObjectId::from_hex(&format!("{fname}{name}"))?);
                }
            }
        }
        ids.sort();
        Ok(ids)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        (dir, store)
    }

    #[test]
    fn write_then_read() {
        let (_d, s) = store();
        let id = s.write(Kind::Blob, b"hello\n").unwrap();
        assert_eq!(id.to_hex(), "ce013625030ba8dba906f756967f9e9ca394464a");
        assert_eq!(s.read_blob(&id).unwrap(), b"hello\n");
        // Writing again is a no-op.
        assert_eq!(s.write(Kind::Blob, b"hello\n").unwrap(), id);
    }

    #[test]
    fn flipped_byte_is_caught() {
        let (_d, s) = store();
        let id = s.write(Kind::Blob, b"some content here\n").unwrap();
        let path = s.path_for(&id);
        let mut bytes = fs::read(&path).unwrap();
        let mid = bytes.len() / 2;
        bytes[mid] ^= 0x01;
        fs::write(&path, bytes).unwrap();
        assert!(matches!(s.read_raw(&id), Err(Error::Corrupted(_))));
    }

    #[test]
    fn short_hashes() {
        let (_d, s) = store();
        let id = s.write(Kind::Blob, b"hello\n").unwrap();
        assert_eq!(s.resolve_prefix("ce01").unwrap(), id);
        assert!(matches!(s.resolve_prefix("ce0"), Err(Error::BadHash(_))));
        assert!(matches!(
            s.resolve_prefix("ffff"),
            Err(Error::ObjectNotFound(_))
        ));

        // Two objects sharing a prefix: plant a second file name by hand.
        let other = s
            .dir
            .join("ce")
            .join("01ffffffffffffffffffffffffffffffffffff");
        fs::write(other, b"").unwrap();
        assert!(matches!(
            s.resolve_prefix("ce01"),
            Err(Error::AmbiguousHash(_))
        ));
        assert_eq!(s.resolve_prefix("ce0136").unwrap(), id);
    }
}
