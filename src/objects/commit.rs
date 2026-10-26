//! Commits are plain text: a few header lines, a blank line, then the message.

use super::ObjectId;
use crate::{Error, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    pub name: String,
    pub email: String,
    /// Seconds since 1970, always UTC.
    pub time: i64,
    pub tz: String,
}

impl Signature {
    fn format(&self) -> String {
        format!("{} <{}> {} {}", self.name, self.email, self.time, self.tz)
    }

    fn parse(s: &str) -> Option<Signature> {
        let open = s.find(" <")?;
        let close = s.rfind("> ")?;
        let name = s[..open].to_string();
        let email = s.get(open + 2..close)?.to_string();
        let mut rest = s[close + 2..].split(' ');
        let time = rest.next()?.parse().ok()?;
        let tz = rest.next()?.to_string();
        Some(Signature {
            name,
            email,
            time,
            tz,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub tree: ObjectId,
    /// No merges in v1, so never more than one parent.
    pub parent: Option<ObjectId>,
    pub author: Signature,
    pub committer: Signature,
    pub message: String,
}

impl Commit {
    pub fn serialize(&self) -> Vec<u8> {
        let mut out = format!("tree {}\n", self.tree);
        if let Some(p) = &self.parent {
            out.push_str(&format!("parent {p}\n"));
        }
        out.push_str(&format!("author {}\n", self.author.format()));
        out.push_str(&format!("committer {}\n", self.committer.format()));
        out.push('\n');
        out.push_str(&self.message);
        out.into_bytes()
    }

    pub fn parse(data: &[u8], id: &str) -> Result<Commit> {
        let corrupt = || Error::Corrupted(id.to_string());
        let text = std::str::from_utf8(data).map_err(|_| corrupt())?;
        let (headers, message) = text.split_once("\n\n").ok_or_else(corrupt)?;

        let (mut tree, mut parent, mut author, mut committer) = (None, None, None, None);
        for line in headers.lines() {
            // Lines starting with a space continue the previous header (gpgsig, etc).
            if line.starts_with(' ') {
                continue;
            }
            let (key, value) = line.split_once(' ').ok_or_else(corrupt)?;
            match key {
                "tree" => tree = Some(ObjectId::from_hex(value).map_err(|_| corrupt())?),
                "parent" => {
                    if parent.is_some() {
                        return Err(Error::Other(format!(
                            "commit {id} has more than one parent (a merge), which mgit doesn't support"
                        )));
                    }
                    parent = Some(ObjectId::from_hex(value).map_err(|_| corrupt())?);
                }
                "author" => author = Signature::parse(value),
                "committer" => committer = Signature::parse(value),
                _ => {}
            }
        }

        Ok(Commit {
            tree: tree.ok_or_else(corrupt)?,
            parent,
            author: author.ok_or_else(corrupt)?,
            committer: committer.ok_or_else(corrupt)?,
            message: message.to_string(),
        })
    }

    pub fn summary(&self) -> &str {
        self.message.lines().next().unwrap_or("")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sig() -> Signature {
        Signature {
            name: "Dany".into(),
            email: "me@example.com".into(),
            time: 1761066120,
            tz: "+0000".into(),
        }
    }

    #[test]
    fn round_trip() {
        for parent in [None, Some(ObjectId([2; 20]))] {
            let c = Commit {
                tree: ObjectId([1; 20]),
                parent,
                author: sig(),
                committer: sig(),
                message: "Add the index\n\nMore words.\n".into(),
            };
            assert_eq!(Commit::parse(&c.serialize(), "x").unwrap(), c);
        }
    }

    #[test]
    fn layout_matches_git() {
        let c = Commit {
            tree: ObjectId([1; 20]),
            parent: None,
            author: sig(),
            committer: sig(),
            message: "hi\n".into(),
        };
        let text = String::from_utf8(c.serialize()).unwrap();
        assert_eq!(
            text,
            "tree 0101010101010101010101010101010101010101\n\
             author Dany <me@example.com> 1761066120 +0000\n\
             committer Dany <me@example.com> 1761066120 +0000\n\nhi\n"
        );
    }

    #[test]
    fn missing_tree_is_corrupt() {
        assert!(Commit::parse(b"author a <b> 1 +0000\n\nmsg", "x").is_err());
    }
}
