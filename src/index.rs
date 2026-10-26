//! The staging area, in my own binary format (all numbers big-endian):
//!
//! `MGIX` | version u32 | count u32 | entries... | SHA-1 of everything before it
//!
//! Each entry: mtime secs i64 | mtime nanos u32 | size u64 | mode u32 | hash [20] |
//! path length u16 | path bytes

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;

use crate::objects::{Mode, ObjectId, sha1};
use crate::repo::{Repo, write_atomic};
use crate::{Error, Result};

const MAGIC: &[u8; 4] = b"MGIX";
const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexEntry {
    pub mtime_s: i64,
    pub mtime_ns: u32,
    pub size: u64,
    pub mode: Mode,
    pub id: ObjectId,
}

impl IndexEntry {
    pub fn new(meta: &fs::Metadata, mode: Mode, id: ObjectId) -> IndexEntry {
        IndexEntry {
            mtime_s: meta.mtime(),
            mtime_ns: meta.mtime_nsec() as u32,
            size: meta.len(),
            mode,
            id,
        }
    }

    /// The quick change check. Only trusted when the file is older than the
    /// index itself, otherwise an edit in the same instant could slip past.
    pub fn stat_matches(&self, meta: &fs::Metadata, index_mtime: Option<(i64, u32)>) -> bool {
        let file_time = (meta.mtime(), meta.mtime_nsec() as u32);
        let same = self.size == meta.len()
            && (self.mtime_s, self.mtime_ns) == file_time
            && self.mode == Mode::from_permissions(meta.mode());
        match index_mtime {
            Some(index_time) => same && file_time < index_time,
            None => false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Index {
    /// Sorted by path, which is what a BTreeMap of Strings gives for free.
    pub entries: BTreeMap<String, IndexEntry>,
    /// When the index file was last written, for the quick change check.
    pub mtime: Option<(i64, u32)>,
}

impl Index {
    pub fn load(repo: &Repo) -> Result<Index> {
        let path = repo.path("index");
        let data = match fs::read(&path) {
            Ok(d) => d,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Index::default()),
            Err(e) => return Err(e.into()),
        };
        let meta = fs::metadata(&path)?;
        let mut index = Index::parse(&data)?;
        let mtime = (meta.mtime(), meta.mtime_nsec() as u32);
        index.mtime = Some(mtime);
        // Racy entries can't be trusted now, and mustn't become trusted just
        // because a later write gives the index a newer time.
        index.smudge_racy(mtime);
        Ok(index)
    }

    pub fn save(&mut self, repo: &Repo) -> Result<()> {
        let path = repo.path("index");
        write_atomic(&path, &self.serialize())?;
        let meta = fs::metadata(&path)?;
        let mtime = (meta.mtime(), meta.mtime_nsec() as u32);
        if self.smudge_racy(mtime) {
            write_atomic(&path, &self.serialize())?;
        }
        self.mtime = Some(fs::metadata(&path).map(|m| (m.mtime(), m.mtime_nsec() as u32))?);
        Ok(())
    }

    /// Wipes the saved time of any entry as new as the index, so the quick
    /// check never trusts it and the file always gets hashed.
    fn smudge_racy(&mut self, index_mtime: (i64, u32)) -> bool {
        let mut any = false;
        for e in self.entries.values_mut() {
            if (e.mtime_s, e.mtime_ns) >= index_mtime {
                e.mtime_s = 0;
                e.mtime_ns = 0;
                any = true;
            }
        }
        any
    }

    pub fn serialize(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&VERSION.to_be_bytes());
        out.extend_from_slice(&(self.entries.len() as u32).to_be_bytes());
        for (path, e) in &self.entries {
            out.extend_from_slice(&e.mtime_s.to_be_bytes());
            out.extend_from_slice(&e.mtime_ns.to_be_bytes());
            out.extend_from_slice(&e.size.to_be_bytes());
            out.extend_from_slice(&e.mode.as_u32().to_be_bytes());
            out.extend_from_slice(&e.id.0);
            out.extend_from_slice(&(path.len() as u16).to_be_bytes());
            out.extend_from_slice(path.as_bytes());
        }
        let sum = sha1::sha1(&out);
        out.extend_from_slice(&sum);
        out
    }

    pub fn parse(data: &[u8]) -> Result<Index> {
        let damaged = |why: &str| Error::IndexDamaged(why.to_string());
        if data.len() < 32 {
            return Err(damaged("too short"));
        }
        let (body, sum) = data.split_at(data.len() - 20);
        if sha1::sha1(body) != sum {
            return Err(damaged("checksum doesn't match"));
        }

        let mut r = Reader { data: body };
        if r.take(4)? != MAGIC {
            return Err(damaged("not a mgit index"));
        }
        if r.u32()? != VERSION {
            return Err(damaged("unknown version"));
        }
        let count = r.u32()?;
        let mut entries = BTreeMap::new();
        for _ in 0..count {
            let mtime_s = r.u64()? as i64;
            let mtime_ns = r.u32()?;
            let size = r.u64()?;
            let mode = Mode::from_u32(r.u32()?).ok_or_else(|| damaged("bad mode"))?;
            let mut hash = [0u8; 20];
            hash.copy_from_slice(r.take(20)?);
            let len = r.u16()? as usize;
            let path = std::str::from_utf8(r.take(len)?)
                .map_err(|_| damaged("path isn't UTF-8"))?
                .to_string();
            entries.insert(
                path,
                IndexEntry {
                    mtime_s,
                    mtime_ns,
                    size,
                    mode,
                    id: ObjectId(hash),
                },
            );
        }
        if !r.data.is_empty() {
            return Err(damaged("extra bytes at the end"));
        }
        if entries.len() != count as usize {
            return Err(damaged("same path listed twice"));
        }
        Ok(Index {
            entries,
            mtime: None,
        })
    }

    /// Path to blob hash, for comparing against trees.
    pub fn as_map(&self) -> BTreeMap<String, (Mode, ObjectId)> {
        self.entries
            .iter()
            .map(|(p, e)| (p.clone(), (e.mode, e.id)))
            .collect()
    }
}

struct Reader<'a> {
    data: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.data.len() < n {
            return Err(Error::IndexDamaged("cut off in the middle".into()));
        }
        let (head, rest) = self.data.split_at(n);
        self.data = rest;
        Ok(head)
    }

    fn u16(&mut self) -> Result<u16> {
        let b = self.take(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Result<u32> {
        let b = self.take(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn u64(&mut self) -> Result<u64> {
        let b = self.take(8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(b);
        Ok(u64::from_be_bytes(a))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn entry(n: u8) -> IndexEntry {
        IndexEntry {
            mtime_s: 1761066120,
            mtime_ns: 123,
            size: 42,
            mode: Mode::File,
            id: ObjectId([n; 20]),
        }
    }

    #[test]
    fn round_trip() {
        let mut index = Index::default();
        index.entries.insert("README.md".into(), entry(1));
        index.entries.insert(
            "src/main.rs".into(),
            IndexEntry {
                mode: Mode::Exec,
                ..entry(2)
            },
        );
        assert_eq!(Index::parse(&index.serialize()).unwrap(), index);
    }

    #[test]
    fn damage_is_caught() {
        let mut index = Index::default();
        index.entries.insert("a.txt".into(), entry(1));
        let bytes = index.serialize();
        for i in 0..bytes.len() {
            let mut bad = bytes.clone();
            bad[i] ^= 0x20;
            assert!(Index::parse(&bad).is_err(), "flip at byte {i}");
        }
        assert!(Index::parse(&bytes[..bytes.len() - 5]).is_err());
    }

    proptest! {
        #[test]
        fn random_round_trip(
            items in proptest::collection::btree_map(
                "[a-z0-9_/.-]{1,40}",
                (any::<i64>(), any::<u32>(), any::<u64>(), any::<bool>(), any::<[u8; 20]>()),
                0..30,
            )
        ) {
            let mut index = Index::default();
            for (path, (s, ns, size, exec, hash)) in items {
                let mode = if exec { Mode::Exec } else { Mode::File };
                index.entries.insert(path, IndexEntry { mtime_s: s, mtime_ns: ns, size, mode, id: ObjectId(hash) });
            }
            prop_assert_eq!(Index::parse(&index.serialize()).unwrap(), index);
        }
    }
}
