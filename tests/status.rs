mod common;

use std::fs;
use std::time::{Duration, SystemTime};

use common::Repo;

#[test]
fn fresh_repo() {
    let r = Repo::new();
    let s = r.ok(&["status"]);
    assert!(s.starts_with("On branch Dmain\n\nNo commits yet\n"), "{s}");
    assert!(s.contains("working folder clean"));
}

#[test]
fn staged_new_files_on_fresh_repo() {
    let r = Repo::new();
    r.write("a.txt", "a\n");
    r.ok(&["add", "."]);
    let s = r.ok(&["status"]);
    assert!(s.contains("No commits yet"));
    assert!(
        s.contains("Changes to be committed:\n  new file:   a.txt"),
        "{s}"
    );
}

#[test]
fn every_case() {
    let r = Repo::new();
    r.write("changed.txt", "1\n");
    r.write("deleted.txt", "1\n");
    r.write("staged_then_changed.txt", "1\n");
    r.write("staged_delete.txt", "1\n");
    r.write("same.txt", "1\n");
    r.commit_all("base");

    r.write("changed.txt", "2\n");
    fs::remove_file(r.path("deleted.txt")).unwrap();
    r.write("staged_then_changed.txt", "2\n");
    r.ok(&["add", "staged_then_changed.txt"]);
    r.write("staged_then_changed.txt", "3\n");
    fs::remove_file(r.path("staged_delete.txt")).unwrap();
    r.ok(&["add", "staged_delete.txt"]);
    r.write("new_staged.txt", "n\n");
    r.ok(&["add", "new_staged.txt"]);
    r.write("untracked.txt", "u\n");

    let s = r.ok(&["status"]);
    let expected = "On branch Dmain

Changes to be committed:
  new file:   new_staged.txt
  deleted:    staged_delete.txt
  modified:   staged_then_changed.txt

Changes not staged for commit:
  modified:   changed.txt
  deleted:    deleted.txt
  modified:   staged_then_changed.txt

Untracked files:
  untracked.txt
";
    assert_eq!(s, expected);
}

#[test]
fn mode_change_shows_as_modified() {
    let r = Repo::new();
    r.write("s.sh", "x\n");
    r.commit_all("base");
    r.chmod("s.sh", 0o755);
    assert!(r.ok(&["status"]).contains("modified:   s.sh"));
}

#[test]
fn same_instant_edit_is_still_seen() {
    let r = Repo::new();
    let t = SystemTime::now() - Duration::from_secs(100);
    r.write("f.txt", "aaaa\n");
    fs::File::options()
        .write(true)
        .open(r.path("f.txt"))
        .unwrap()
        .set_modified(t)
        .unwrap();
    r.commit_all("base");

    // Pretend the index was written in that same instant...
    fs::File::options()
        .write(true)
        .open(r.path(".minigit/index"))
        .unwrap()
        .set_modified(t)
        .unwrap();
    // ...and the file was edited then too: same size, same time.
    fs::write(r.path("f.txt"), "bbbb\n").unwrap();
    fs::File::options()
        .write(true)
        .open(r.path("f.txt"))
        .unwrap()
        .set_modified(t)
        .unwrap();

    assert!(r.ok(&["status"]).contains("modified:   f.txt"));
}

#[test]
fn racy_entry_stays_untrusted_after_another_add() {
    let r = Repo::new();
    let t = SystemTime::now() - Duration::from_secs(100);
    r.write("a.txt", "aaaa\n");
    r.write("b.txt", "b\n");
    fs::File::options()
        .write(true)
        .open(r.path("a.txt"))
        .unwrap()
        .set_modified(t)
        .unwrap();
    r.commit_all("base");
    fs::File::options()
        .write(true)
        .open(r.path(".minigit/index"))
        .unwrap()
        .set_modified(t)
        .unwrap();
    fs::write(r.path("a.txt"), "zzzz\n").unwrap();
    fs::File::options()
        .write(true)
        .open(r.path("a.txt"))
        .unwrap()
        .set_modified(t)
        .unwrap();

    // Rewriting the index for another file mustn't make a.txt look clean.
    r.write("b.txt", "b2\n");
    r.ok(&["add", "b.txt"]);
    assert!(
        r.ok(&["status"])
            .contains("Changes not staged for commit:\n  modified:   a.txt")
    );
}

#[test]
fn status_never_writes() {
    let r = Repo::new();
    r.write("a", "a\n");
    r.commit_all("base");
    r.write("a", "b\n");
    r.write("u", "u\n");
    let before = r.repo_snapshot();
    for cmd in [
        &["status"][..],
        &["log"],
        &["diff"],
        &["diff", "--staged"],
        &["fsck"],
        &["branch"],
    ] {
        r.ok(cmd);
    }
    r.ok(&["hash-object", "a"]);
    assert_eq!(r.repo_snapshot(), before);
}

#[test]
fn plain_when_piped() {
    let r = Repo::new();
    r.write("a", "a\n");
    let s = r.ok(&["status"]);
    assert!(!s.contains('\x1b'), "{s:?}");
}

#[test]
fn detached_head_is_shown() {
    let r = Repo::new();
    r.write("a", "a\n");
    let id = r.commit_all("base");
    r.ok(&["checkout", &id]);
    assert!(
        r.ok(&["status"])
            .starts_with(&format!("HEAD detached at {id}"))
    );
}
