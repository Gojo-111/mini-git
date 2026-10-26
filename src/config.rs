//! Reads `[user] name` and `email` from `.minigit/config`, with env var fallback.

use std::fs;

use crate::repo::Repo;
use crate::{Error, Result};

pub struct Author {
    pub name: String,
    pub email: String,
}

/// Pulls one `key = value` out of the `[user]` section.
fn user_value(text: &str, key: &str) -> Option<String> {
    let mut in_user = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_user = line == "[user]";
            continue;
        }
        if !in_user {
            continue;
        }
        if let Some((k, v)) = line.split_once('=')
            && k.trim() == key
        {
            let v = v.trim();
            return (!v.is_empty()).then(|| v.to_string());
        }
    }
    None
}

pub fn author(repo: &Repo) -> Result<Author> {
    let text = fs::read_to_string(repo.path("config")).unwrap_or_default();
    let pick = |key: &str, env: &str| {
        user_value(&text, key).or_else(|| std::env::var(env).ok().filter(|v| !v.trim().is_empty()))
    };
    let name = pick("name", "MGIT_AUTHOR_NAME").ok_or(Error::NoAuthor)?;
    let email = pick("email", "MGIT_AUTHOR_EMAIL").ok_or(Error::NoAuthor)?;
    // These end up inside the commit header, so keep it parseable.
    if name.contains(['<', '>', '\n']) || email.contains(['<', '>', '\n']) {
        return Err(Error::Other(
            "author name and email can't contain '<', '>' or newlines".into(),
        ));
    }
    Ok(Author { name, email })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_user_section_only() {
        let text =
            "[core]\n  name = nope\n[user]\n    name = Dany Aurenche Iteriteka\n    email =\n";
        assert_eq!(
            user_value(text, "name").as_deref(),
            Some("Dany Aurenche Iteriteka")
        );
        assert_eq!(user_value(text, "email"), None);
    }
}
