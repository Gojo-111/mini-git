mod common;

use std::fs;

use common::Repo;

/// Two branches that differ in content, adds, deletes, folders and modes.
/// Returns each branch's working folder snapshot.
fn two_branches(r: &Repo) -> (common::Snapshot, common::Snapshot) {
    r.write("same.txt", "same on both\n");
    r.write("changes.txt", "Dmain version\n");
    r.write("only_main.txt", "main only\n");
    r.write("dir/nested/main.rs", "fn main() {}\n");
    r.write("script.sh", "#!/bin/sh\n");
    r.commit_all("main");
    let main = r.snapshot();

    r.ok(&["checkout", "-b", "other"]);
    r.write("changes.txt", "other version\n");
    fs::remove_file(r.path("only_main.txt")).unwrap();
    fs::remove_dir_all(r.path("dir")).unwrap();
    r.write("only_other/a.txt", "a\n");
    r.write("only_other/b/c.txt", "c\n");
    r.chmod("script.sh", 0o755);
    r.commit_all("other");
    let other = r.snapshot();
    (main, other)
}

#[test]
fn switching_writes_and_deletes_the_right_files() {
    let r = Repo::new();
    let (main, other) = two_branches(&r);
    assert_eq!(r.ok(&["checkout", "Dmain"]), "Switched to branch 'Dmain'\n");
    assert_eq!(r.snapshot(), main);
    assert_eq!(r.read(".minigit/HEAD"), "ref: refs/heads/Dmain\n");
    r.ok(&["checkout", "other"]);
    assert_eq!(r.snapshot(), other);
    assert!(!r.path("dir").exists(), "empty folders get removed");
}

#[test]
fn status_is_clean_after_checkout() {
    let r = Repo::new();
    two_branches(&r);
    r.ok(&["checkout", "Dmain"]);
    assert!(
        r.ok(&["status"])
            .contains("nothing to commit, working folder clean")
    );
    r.ok(&["checkout", "other"]);
    assert!(
        r.ok(&["status"])
            .contains("nothing to commit, working folder clean")
    );
    assert_eq!(r.ok(&["diff"]), "");
    assert_eq!(r.ok(&["diff", "--staged"]), "");
}

#[test]
fn fifty_round_trips() {
    let r = Repo::new();
    let (main, other) = two_branches(&r);
    for i in 0..50 {
        let (name, want) = if i % 2 == 0 {
            ("Dmain", &main)
        } else {
            ("other", &other)
        };
        r.ok(&["checkout", name]);
        assert_eq!(&r.snapshot(), want, "round {i}");
    }
    r.git_fsck();
}

fn assert_refused(r: &Repo, target: &str, files: &[&str]) {
    let before_work = r.snapshot();
    let before_repo = r.repo_snapshot();
    let err = r.fail(&["checkout", target]);
    assert!(err.contains("would overwrite changes"), "{err}");
    for f in files {
        assert!(
            err.contains(&format!("    {f}\n")),
            "{f} missing from:\n{err}"
        );
    }
    assert_eq!(r.snapshot(), before_work, "working folder changed");
    assert_eq!(r.repo_snapshot(), before_repo, ".minigit changed");
}

#[test]
fn refuses_with_unstaged_change() {
    let r = Repo::new();
    two_branches(&r);
    r.write("changes.txt", "my unsaved work\n");
    assert_refused(&r, "Dmain", &["changes.txt"]);
}

#[test]
fn refuses_with_staged_change() {
    let r = Repo::new();
    two_branches(&r);
    r.write("changes.txt", "my staged work\n");
    r.ok(&["add", "changes.txt"]);
    assert_refused(&r, "Dmain", &["changes.txt"]);
}

#[test]
fn refuses_staged_change_even_if_working_copy_was_reverted() {
    let r = Repo::new();
    two_branches(&r);
    r.write("changes.txt", "staged\n");
    r.ok(&["add", "changes.txt"]);
    r.write("changes.txt", "other version\n");
    assert_refused(&r, "Dmain", &["changes.txt"]);
}

#[test]
fn refuses_a_local_delete() {
    let r = Repo::new();
    two_branches(&r);
    fs::remove_file(r.path("changes.txt")).unwrap();
    assert_refused(&r, "Dmain", &["changes.txt"]);
}

#[test]
fn refuses_untracked_file_in_the_way() {
    let r = Repo::new();
    two_branches(&r);
    r.write("only_main.txt", "untracked, not what Dmain has\n");
    assert_refused(&r, "Dmain", &["only_main.txt"]);
}

#[test]
fn untracked_file_with_the_same_content_is_fine() {
    let r = Repo::new();
    let (main, _) = two_branches(&r);
    r.write("only_main.txt", "main only\n");
    r.ok(&["checkout", "Dmain"]);
    assert_eq!(r.snapshot(), main);
}

#[test]
fn untracked_file_in_a_folder_that_must_become_a_file() {
    let r = Repo::new();
    r.write("thing", "a file on Dmain\n");
    r.commit_all("file");
    r.ok(&["checkout", "-b", "folder"]);
    fs::remove_file(r.path("thing")).unwrap();
    r.write("thing/inside.txt", "tracked\n");
    r.commit_all("folder");
    r.write("thing/untracked.txt", "mine\n");
    assert_refused(&r, "Dmain", &["thing/untracked.txt"]);

    // Without the untracked file it works both ways.
    fs::remove_file(r.path("thing/untracked.txt")).unwrap();
    r.ok(&["checkout", "Dmain"]);
    assert_eq!(r.read("thing"), "a file on Dmain\n");
    r.ok(&["checkout", "folder"]);
    assert_eq!(r.read("thing/inside.txt"), "tracked\n");
}

#[test]
fn every_problem_is_listed_at_once() {
    let r = Repo::new();
    two_branches(&r);
    r.write("changes.txt", "x\n");
    r.write("only_main.txt", "y\n");
    assert_refused(&r, "Dmain", &["changes.txt", "only_main.txt"]);
}

#[test]
fn untracked_files_not_in_the_way_are_left_alone() {
    let r = Repo::new();
    two_branches(&r);
    r.write("notes.txt", "mine\n");
    r.ok(&["checkout", "Dmain"]);
    assert_eq!(r.read("notes.txt"), "mine\n");
}

#[test]
fn changes_to_files_both_sides_share_come_along() {
    let r = Repo::new();
    two_branches(&r);
    r.write("same.txt", "edited\n");
    r.write("new.txt", "staged new\n");
    r.ok(&["add", "new.txt"]);
    r.ok(&["checkout", "Dmain"]);
    assert_eq!(r.read("same.txt"), "edited\n");
    let s = r.ok(&["status"]);
    assert!(s.contains("new file:   new.txt"), "{s}");
    assert!(s.contains("modified:   same.txt"), "{s}");
}

#[test]
fn wont_write_through_a_symlinked_folder() {
    let r = Repo::new();
    r.write("a.txt", "a\n");
    r.commit_all("base");
    r.ok(&["checkout", "-b", "with_dir"]);
    r.write("dir/file.txt", "x\n");
    r.commit_all("dir");
    r.ok(&["checkout", "Dmain"]);

    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), r.path("dir")).unwrap();
    assert_refused(&r, "with_dir", &["dir"]);
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
}

#[test]
fn checkout_b_and_detached_head() {
    let r = Repo::new();
    r.write("a", "1\n");
    let first = r.commit_all("one");
    r.write("a", "2\n");
    r.commit_all("two");

    let out = r.ok(&["checkout", &first]);
    assert!(
        out.starts_with(&format!("HEAD is now at {first} one")),
        "{out}"
    );
    assert_eq!(r.read("a"), "1\n");
    assert_eq!(r.read(".minigit/HEAD").len(), 41);

    // Committing while detached moves HEAD itself.
    r.write("a", "3\n");
    let detached = r.commit_all("three");
    assert!(r.read(".minigit/HEAD").starts_with(&detached));
    assert_eq!(r.ok(&["log", "--oneline", "Dmain"]).lines().count(), 2);

    assert_eq!(
        r.ok(&["checkout", "-b", "rescued"]),
        "Switched to a new branch 'rescued'\n"
    );
    assert_eq!(r.read(".minigit/HEAD"), "ref: refs/heads/rescued\n");
    // three -> one
    assert_eq!(r.ok(&["log", "--oneline"]).lines().count(), 2);
    assert!(
        r.fail(&["checkout", "-b", "rescued"])
            .contains("already exists")
    );
    assert!(
        r.fail(&["checkout", "nope"])
            .contains("unknown branch or commit")
    );
}

#[test]
fn checkout_b_with_a_start_point() {
    let r = Repo::new();
    r.write("a", "1\n");
    let first = r.commit_all("one");
    r.write("a", "2\n");
    r.commit_all("two");
    r.ok(&["checkout", "-b", "old", &first]);
    assert_eq!(r.read("a"), "1\n");
    assert_eq!(r.ok(&["branch"]), "  Dmain\n* old\n");
}

#[test]
fn refused_checkout_b_makes_no_branch() {
    let r = Repo::new();
    r.write("a", "1\n");
    let first = r.commit_all("one");
    r.write("a", "2\n");
    r.commit_all("two");
    r.write("a", "unsaved\n");
    r.fail(&["checkout", "-b", "old", &first]);
    assert!(!r.path(".minigit/refs/heads/old").exists());
}

#[test]
fn checkout_b_before_any_commit() {
    let r = Repo::new();
    r.ok(&["checkout", "-b", "start"]);
    r.write("a", "a\n");
    r.commit_all("first");
    assert_eq!(r.ok(&["branch"]), "* start\n");
}

#[test]
fn interrupted_checkout_can_be_finished() {
    let r = Repo::new();
    let (main, _) = two_branches(&r);
    let head_before = r.read(".minigit/HEAD");

    r.cmd(&["checkout", "Dmain"])
        .env("MGIT_TEST_CHECKOUT_FAIL_AFTER", "3")
        .assert()
        .failure();
    assert!(r.path(".minigit/CHECKOUT_TARGET").exists());
    assert_eq!(r.read(".minigit/HEAD"), head_before, "HEAD moves last");
    assert!(
        !r.path(".minigit/index.lock").exists(),
        "lock released on error"
    );

    // Every command warns about it.
    let out = r.cmd(&["status"]).assert().success().get_output().clone();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("a checkout to Dmain didn't finish. Run `mgit checkout Dmain` to finish it."),
        "{err}"
    );

    r.ok(&["checkout", "Dmain"]);
    assert_eq!(r.snapshot(), main);
    assert!(!r.path(".minigit/CHECKOUT_TARGET").exists());
    assert!(r.ok(&["status"]).contains("working folder clean"));
}

#[test]
fn interrupted_checkout_refuses_if_i_edit_in_between() {
    // Deletes go first (2 files), then writes, so stopping after 3 means
    // changes.txt is already done and script.sh hasn't been reached.
    for victim in ["changes.txt", "script.sh"] {
        let r = Repo::new();
        two_branches(&r);
        r.cmd(&["checkout", "Dmain"])
            .env("MGIT_TEST_CHECKOUT_FAIL_AFTER", "3")
            .assert()
            .failure();
        assert_eq!(r.read("changes.txt"), "Dmain version\n");
        assert!(!r.path("only_other").exists());

        // Either way, after this edit it matches neither side.
        r.write(victim, "edited mid-checkout\n");
        assert_refused(&r, "Dmain", &[victim]);
    }
}

#[test]
fn interrupted_detached_checkout_suggests_the_hash() {
    let r = Repo::new();
    r.write("a", "1\n");
    r.write("b", "1\n");
    let first = r.commit_all("one");
    r.write("a", "2\n");
    r.write("b", "2\n");
    r.commit_all("two");
    r.cmd(&["checkout", &first])
        .env("MGIT_TEST_CHECKOUT_FAIL_AFTER", "1")
        .assert()
        .failure();
    let err = String::from_utf8_lossy(&r.cmd(&["log"]).assert().success().get_output().stderr)
        .into_owned();
    assert!(err.contains("Run `mgit checkout "), "{err}");
    r.ok(&["checkout", &first]);
    assert_eq!((r.read("a"), r.read("b")), ("1\n".into(), "1\n".into()));
}

#[test]
fn executable_bit_follows_the_branch() {
    use std::os::unix::fs::PermissionsExt;
    let r = Repo::new();
    two_branches(&r);
    let mode = |r: &Repo| {
        fs::metadata(r.path("script.sh"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777
    };
    assert_eq!(mode(&r), 0o755);
    r.ok(&["checkout", "Dmain"]);
    assert_eq!(mode(&r), 0o644);
}
