mod common;

use common::Repo;

fn repo_with_commit() -> (Repo, String) {
    let r = Repo::new();
    r.write("a", "a\n");
    let id = r.commit_all("base");
    (r, id)
}

#[test]
fn create_list_delete() {
    let (r, id) = repo_with_commit();
    r.ok(&["branch", "experiment"]);
    r.ok(&["branch", "fix-1.2_x"]);
    assert_eq!(r.ok(&["branch"]), "* Dmain\n  experiment\n  fix-1.2_x\n");
    assert_eq!(
        r.ok(&["branch", "-d", "experiment"]),
        format!("Deleted branch experiment (was {id})\n")
    );
    assert_eq!(r.ok(&["branch"]), "* Dmain\n  fix-1.2_x\n");
}

#[test]
fn bad_names_are_rejected() {
    let (r, _) = repo_with_commit();
    for bad in [".hidden", "a..b", "x.lock", "a/b", "sp ace", "ünï"] {
        assert!(
            r.fail(&["branch", bad]).contains("not a valid branch name"),
            "{bad}"
        );
    }
    assert!(
        r.fail(&["branch", "--", "-x"])
            .contains("not a valid branch name")
    );
    assert!(r.ok(&["branch"]).lines().count() == 1);
}

#[test]
fn deleting_the_current_branch_is_refused() {
    let (r, _) = repo_with_commit();
    assert!(
        r.fail(&["branch", "-d", "Dmain"])
            .contains("current branch")
    );
    assert!(r.path(".minigit/refs/heads/Dmain").exists());
}

#[test]
fn existing_and_missing_branches() {
    let (r, _) = repo_with_commit();
    r.ok(&["branch", "x"]);
    assert!(r.fail(&["branch", "x"]).contains("already exists"));
    assert!(r.fail(&["branch", "-d", "nope"]).contains("not found"));
}

#[test]
fn no_branch_before_the_first_commit() {
    let r = Repo::new();
    assert!(r.fail(&["branch", "x"]).contains("no commits yet"));
}

#[test]
fn git_sees_the_same_branches() {
    let (r, _) = repo_with_commit();
    r.ok(&["branch", "experiment"]);
    r.ok(&["branch", "other"]);
    let git = r.git_ok(&["branch", "--no-color"]);
    assert_eq!(git, r.ok(&["branch"]));
}

#[test]
fn branch_is_a_41_byte_file() {
    let (r, _) = repo_with_commit();
    r.ok(&["branch", "x"]);
    assert_eq!(
        std::fs::metadata(r.path(".minigit/refs/heads/x"))
            .unwrap()
            .len(),
        41
    );
}
