//! The 🔒 promises from INTEGRITY.md that aren't already covered next to the
//! command they belong to.

mod common;

use std::fs;

use common::Repo;
use mini_git::objects::{Commit, Kind, Signature};

fn repo_with_history() -> Repo {
    let r = Repo::new();
    r.write("a.txt", "a\n");
    r.write("dir/b.txt", "b\n");
    r.commit_all("one");
    r.write("a.txt", "a2\n");
    r.commit_all("two");
    r.ok(&["branch", "side"]);
    r
}

#[test]
fn fsck_is_clean_on_a_good_repo() {
    let r = repo_with_history();
    assert!(r.ok(&["fsck"]).starts_with("ok: "));
    r.git_fsck();
}

#[test]
fn every_writing_command_refuses_while_locked() {
    let r = repo_with_history();
    r.write("a.txt", "staged?\n");
    fs::write(r.path(".minigit/index.lock"), "").unwrap();
    let before = r.repo_snapshot();
    let work = r.snapshot();
    for args in [
        &["add", "."][..],
        &["commit", "-m", "x"],
        &["branch", "new"],
        &["branch", "-d", "side"],
        &["checkout", "side"],
        &["checkout", "-b", "other"],
    ] {
        let err = r.fail(args);
        assert!(
            err.contains(".minigit/index.lock exists"),
            "{args:?}: {err}"
        );
        assert!(err.contains("delete .minigit/index.lock and try again"));
        assert_eq!(r.repo_snapshot(), before, "{args:?} changed .minigit");
        assert_eq!(r.snapshot(), work, "{args:?} changed my files");
    }
}

#[test]
fn lock_is_gone_after_success_and_after_errors() {
    let r = repo_with_history();
    r.ok(&["branch", "x"]);
    assert!(!r.path(".minigit/index.lock").exists());
    r.fail(&["commit", "-m", "nothing"]);
    assert!(!r.path(".minigit/index.lock").exists());
    r.fail(&["branch", "x"]);
    assert!(!r.path(".minigit/index.lock").exists());
}

#[test]
fn read_only_commands_ignore_the_lock() {
    let r = repo_with_history();
    fs::write(r.path(".minigit/index.lock"), "").unwrap();
    for args in [&["status"][..], &["log"], &["diff"], &["branch"], &["fsck"]] {
        r.ok(args);
    }
}

fn object_path(r: &Repo, id: &str) -> std::path::PathBuf {
    r.path(&format!(".minigit/objects/{}/{}", &id[..2], &id[2..]))
}

#[test]
fn flipped_byte_in_an_object_is_caught_by_fsck() {
    let r = repo_with_history();
    let id = r.ok(&["hash-object", "a.txt"]).trim().to_string();
    let p = object_path(&r, &id);
    let mut bytes = fs::read(&p).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0x80;
    fs::write(&p, bytes).unwrap();
    let out = r.cmd(&["fsck"]).assert().failure().get_output().clone();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains(&id) && text.contains("corrupted"), "{text}");
}

#[test]
fn missing_object_is_caught_by_fsck() {
    let r = repo_with_history();
    let id = r.ok(&["hash-object", "dir/b.txt"]).trim().to_string();
    fs::remove_file(object_path(&r, &id)).unwrap();
    let out = r.cmd(&["fsck"]).assert().failure().get_output().clone();
    assert!(
        String::from_utf8_lossy(&out.stdout)
            .contains(&format!("points at missing or broken blob {id}"))
    );
}

#[test]
fn flipped_byte_in_the_index_is_caught() {
    let r = repo_with_history();
    let p = r.path(".minigit/index");
    let mut bytes = fs::read(&p).unwrap();
    bytes[14] ^= 0x01;
    fs::write(&p, bytes).unwrap();
    assert!(r.fail(&["status"]).contains("the index is damaged"));
    assert!(r.fail(&["add", "."]).contains("the index is damaged"));
    assert!(r.fail(&["fsck"]).contains("problem"));
}

#[test]
fn truncated_index_is_caught() {
    let r = repo_with_history();
    let p = r.path(".minigit/index");
    let bytes = fs::read(&p).unwrap();
    fs::write(&p, &bytes[..bytes.len() / 2]).unwrap();
    assert!(r.fail(&["status"]).contains("the index is damaged"));
}

#[test]
fn flipped_byte_in_a_branch_file_is_caught() {
    let r = repo_with_history();
    let p = r.path(".minigit/refs/heads/Dmain");
    let mut bytes = fs::read(&p).unwrap();
    bytes[3] = b'z';
    fs::write(&p, bytes).unwrap();
    let err = r.fail(&["log"]);
    assert!(err.contains("refs/heads/Dmain is damaged"), "{err}");
    r.fail(&["fsck"]);
}

#[test]
fn branch_pointing_at_a_missing_commit_is_caught() {
    let r = repo_with_history();
    fs::write(
        r.path(".minigit/refs/heads/side"),
        format!("{}\n", "1".repeat(40)),
    )
    .unwrap();
    let out = r.cmd(&["fsck"]).assert().failure().get_output().clone();
    assert!(String::from_utf8_lossy(&out.stdout).contains("branch side points at"));
}

#[test]
fn garbage_head_is_an_error() {
    let r = repo_with_history();
    fs::write(r.path(".minigit/HEAD"), "what\n").unwrap();
    assert!(r.fail(&["status"]).contains("HEAD is damaged"));
}

/// Builds a commit around a hand-made tree with one bad entry name, on branch `evil`.
fn plant_bad_tree(r: &Repo, name: &[u8]) {
    let repo = mini_git::repo::Repo::open(r.root()).unwrap();
    let store = repo.store();
    let blob = store.write(Kind::Blob, b"evil\n").unwrap();
    let mut data = b"100644 ".to_vec();
    data.extend_from_slice(name);
    data.push(0);
    data.extend_from_slice(&blob.0);
    let tree = store.write(Kind::Tree, &data).unwrap();
    let sig = Signature {
        name: "x".into(),
        email: "x@x".into(),
        time: 0,
        tz: "+0000".into(),
    };
    let commit = Commit {
        tree,
        parent: None,
        author: sig.clone(),
        committer: sig,
        message: "evil\n".into(),
    };
    let id = store.write(Kind::Commit, &commit.serialize()).unwrap();
    fs::write(r.path(".minigit/refs/heads/evil"), format!("{id}\n")).unwrap();
}

#[test]
fn bad_tree_entries_are_rejected_before_anything_is_written() {
    // ".." and ".minigit" as plain names, "../x" and "a/b" with a slash, and empty.
    for name in [
        &b".."[..],
        b".minigit",
        b".git",
        b"../escape",
        b"a/b",
        b"",
        b".",
    ] {
        let r = repo_with_history();
        plant_bad_tree(&r, name);
        let before_work = r.snapshot();
        let err = r.fail(&["checkout", "evil"]);
        assert!(err.contains("bad path"), "{name:?}: {err}");
        assert_eq!(r.snapshot(), before_work);
        assert!(!r.path(".minigit/CHECKOUT_TARGET").exists());
        r.cmd(&["fsck"]).assert().failure();
    }
}

#[test]
fn only_checkout_touches_my_files() {
    let r = repo_with_history();
    r.write("a.txt", "unsaved\n");
    r.write("untracked", "u\n");
    let work = r.snapshot();
    r.ok(&["add", "a.txt"]);
    r.ok(&["commit", "-m", "three"]);
    r.ok(&["branch", "b2"]);
    r.ok(&["branch", "-d", "b2"]);
    r.ok(&["status"]);
    r.ok(&["log"]);
    r.ok(&["diff"]);
    r.ok(&["fsck"]);
    assert_eq!(r.snapshot(), work);
}

#[test]
fn no_temp_files_left_behind() {
    let r = repo_with_history();
    r.ok(&["checkout", "side"]);
    r.ok(&["checkout", "Dmain"]);
    for (path, _) in r.repo_snapshot() {
        assert!(
            !path.contains(".tmp-") && !path.contains("mgit-tmp"),
            "{path}"
        );
    }
}

#[test]
fn every_repo_these_tests_make_passes_git_fsck() {
    let r = repo_with_history();
    r.ok(&["checkout", "-b", "feature"]);
    r.write("dir/c.sh", "#!/bin/sh\n");
    r.chmod("dir/c.sh", 0o755);
    r.write("z/y/x.txt", "deep\n");
    r.commit_all("feature");
    fs::remove_file(r.path("a.txt")).unwrap();
    r.commit_all("delete a");
    r.ok(&["checkout", "Dmain"]);
    r.git_fsck();
    assert!(r.ok(&["fsck"]).starts_with("ok"));
}
