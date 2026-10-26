mod common;

use common::Repo;

#[test]
fn init_makes_the_documented_layout() {
    let r = Repo::new();
    let layout: Vec<String> = r.repo_snapshot().into_keys().collect();
    assert_eq!(
        layout,
        [
            ".minigit/",
            ".minigit/HEAD",
            ".minigit/config",
            ".minigit/objects/",
            ".minigit/refs/",
            ".minigit/refs/heads/"
        ]
    );
    assert_eq!(r.read(".minigit/HEAD"), "ref: refs/heads/Dmain\n");
    assert!(r.read(".minigit/config").contains("[user]"));
}

#[test]
fn init_twice_changes_nothing() {
    let r = Repo::new();
    r.write("a.txt", "hi\n");
    r.commit_all("first");
    let before = r.repo_snapshot();
    let out = r.ok(&["init"]);
    assert!(out.contains("already a repo"), "{out}");
    assert_eq!(r.repo_snapshot(), before);
}

#[test]
fn commands_outside_a_repo_say_so() {
    let r = Repo::empty();
    for args in [
        &["status"][..],
        &["add", "."],
        &["commit", "-m", "x"],
        &["log"],
        &["diff"],
        &["branch"],
        &["checkout", "Dmain"],
        &["cat-file", "abcd"],
        &["hash-object", "x"],
        &["fsck"],
    ] {
        let err = r.fail(args);
        assert!(
            err.contains("not a mgit repo (or any parent folder)"),
            "{args:?}: {err}"
        );
    }
}

#[test]
fn works_from_a_subfolder() {
    let r = Repo::new();
    r.write("deep/er/file.txt", "x\n");
    let out = r
        .cmd(&["status"])
        .current_dir(r.path("deep/er"))
        .assert()
        .success()
        .get_output()
        .clone();
    assert!(String::from_utf8_lossy(&out.stdout).contains("deep/er/file.txt"));

    // Paths are relative to where I am.
    r.cmd(&["add", "file.txt"])
        .current_dir(r.path("deep/er"))
        .assert()
        .success();
    assert!(r.ok(&["status"]).contains("new file:   deep/er/file.txt"));
}
