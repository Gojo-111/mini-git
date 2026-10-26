//! Helpers for tests that run the real `mgit` binary in a throwaway folder.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command as StdCommand;

use assert_cmd::Command;
use tempfile::TempDir;

pub type Snapshot = BTreeMap<String, (Vec<u8>, u32)>;

pub struct Repo {
    pub dir: TempDir,
}

impl Repo {
    /// A fresh folder with `mgit init` already run.
    pub fn new() -> Repo {
        let r = Repo::empty();
        r.ok(&["init"]);
        r
    }

    /// A fresh folder, no repo.
    pub fn empty() -> Repo {
        Repo {
            dir: tempfile::tempdir().expect("tempdir"),
        }
    }

    pub fn root(&self) -> &Path {
        self.dir.path()
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.root().join(rel)
    }

    pub fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_mgit"));
        c.current_dir(self.root())
            .args(args)
            .env("MGIT_AUTHOR_NAME", "Dany Aurenche Iteriteka")
            .env("MGIT_AUTHOR_EMAIL", "me@example.com")
            .env_remove("MGIT_TEST_CHECKOUT_FAIL_AFTER")
            .env_remove("NO_COLOR");
        c
    }

    /// Runs mgit, expects success, returns stdout.
    pub fn ok(&self, args: &[&str]) -> String {
        let out = self.cmd(args).assert().success().get_output().clone();
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// Runs mgit, expects failure, returns stderr.
    pub fn fail(&self, args: &[&str]) -> String {
        let out = self.cmd(args).assert().failure().get_output().clone();
        String::from_utf8_lossy(&out.stderr).into_owned()
    }

    pub fn write(&self, rel: &str, content: &str) {
        self.write_bytes(rel, content.as_bytes());
    }

    pub fn write_bytes(&self, rel: &str, content: &[u8]) {
        let p = self.path(rel);
        fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        fs::write(p, content).expect("write");
    }

    pub fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.path(rel)).expect("read")
    }

    pub fn chmod(&self, rel: &str, mode: u32) {
        fs::set_permissions(self.path(rel), fs::Permissions::from_mode(mode)).expect("chmod");
    }

    /// Commits everything currently in the folder.
    pub fn commit_all(&self, msg: &str) -> String {
        self.ok(&["add", "."]);
        self.ok(&["commit", "-m", msg]);
        self.ok(&["log", "--oneline"])
            .lines()
            .next()
            .expect("a commit")[..7]
            .to_string()
    }

    /// Every file in the working folder (outside .minigit), with content and mode.
    pub fn snapshot(&self) -> BTreeMap<String, (Vec<u8>, u32)> {
        fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, (Vec<u8>, u32)>) {
            for e in fs::read_dir(dir).expect("read_dir") {
                let e = e.expect("entry");
                let p = e.path();
                let rel = p
                    .strip_prefix(base)
                    .expect("prefix")
                    .to_string_lossy()
                    .into_owned();
                if rel == ".minigit" {
                    continue;
                }
                let meta = fs::symlink_metadata(&p).expect("meta");
                if meta.file_type().is_symlink() {
                    let target = fs::read_link(&p).expect("link");
                    out.insert(
                        rel,
                        (target.to_string_lossy().into_owned().into_bytes(), 0o120000),
                    );
                } else if meta.is_dir() {
                    out.insert(format!("{rel}/"), (Vec::new(), 0));
                    walk(base, &p, out);
                } else {
                    out.insert(
                        rel,
                        (
                            fs::read(&p).expect("read"),
                            meta.permissions().mode() & 0o777,
                        ),
                    );
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(self.root(), self.root(), &mut out);
        out
    }

    /// Everything inside .minigit too, for "changes nothing" checks.
    pub fn repo_snapshot(&self) -> BTreeMap<String, Vec<u8>> {
        fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
            for e in fs::read_dir(dir).expect("read_dir") {
                let p = e.expect("entry").path();
                let rel = p
                    .strip_prefix(base)
                    .expect("prefix")
                    .to_string_lossy()
                    .into_owned();
                if p.is_dir() {
                    out.insert(format!("{rel}/"), Vec::new());
                    walk(base, &p, out);
                } else {
                    out.insert(rel, fs::read(&p).expect("read"));
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(self.root(), self.root(), &mut out);
        out
    }

    /// Real Git, pointed at a copy of .minigit without my index (Git can't
    /// read that one, on purpose).
    pub fn git(&self, args: &[&str]) -> std::process::Output {
        let copy = tempfile::tempdir().expect("tempdir");
        copy_dir(&self.path(".minigit"), copy.path());
        let _ = fs::remove_file(copy.path().join("index"));
        StdCommand::new("git")
            .arg(format!("--git-dir={}", copy.path().display()))
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("HOME", copy.path())
            .env("TZ", "UTC")
            .output()
            .expect("git is installed")
    }

    pub fn git_ok(&self, args: &[&str]) -> String {
        let out = self.git(args);
        assert!(
            out.status.success(),
            "git {args:?} failed:\n{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// Real Git's second opinion on the whole repo.
    pub fn git_fsck(&self) {
        let out = self.git(&["fsck", "--strict"]);
        let all = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "git fsck failed:\n{all}");
        assert!(
            !all.contains("error") && !all.contains("warning"),
            "git fsck complained:\n{all}"
        );
    }
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("mkdir");
    for e in fs::read_dir(from).expect("read_dir") {
        let e = e.expect("entry");
        let dest = to.join(e.file_name());
        if e.path().is_dir() {
            copy_dir(&e.path(), &dest);
        } else {
            fs::copy(e.path(), dest).expect("copy");
        }
    }
}

/// Runs real git in a scratch folder (not --git-dir), returns stdout.
pub fn git_in(dir: &Path, args: &[&str]) -> String {
    let out = StdCommand::new("git")
        .current_dir(dir)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("HOME", dir)
        .output()
        .expect("git is installed");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}
