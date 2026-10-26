mod common;

use std::fs;

use common::Repo;
use mini_git::objects::Kind;

fn sample_project(r: &Repo) {
    r.write("README.md", "# hi\n");
    r.write("foo.txt", "file named foo.txt\n");
    r.write("foo/bar.txt", "inside folder foo\n");
    r.write("foo-bar", "dash\n");
    r.write("src/main.rs", "fn main() {}\n");
    r.write("src/deep/er/x.rs", "// deep\n");
    r.write("empty", "");
    r.write("run.sh", "#!/bin/sh\necho hi\n");
    r.chmod("run.sh", 0o755);
}

#[test]
fn root_tree_matches_git_write_tree() {
    let r = Repo::new();
    sample_project(&r);
    r.commit_all("first");
    let mine = r.ok(&["cat-file", "HEAD"]).lines().next().unwrap()["tree ".len()..].to_string();

    // Same files in a scratch real-Git repo.
    let g = tempfile::tempdir().unwrap();
    for (path, (content, mode)) in r.snapshot() {
        let p = g.path().join(&path);
        if path.ends_with('/') {
            fs::create_dir_all(p).unwrap();
        } else {
            fs::write(&p, content).unwrap();
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&p, fs::Permissions::from_mode(mode)).unwrap();
        }
    }
    common::git_in(g.path(), &["init", "-q"]);
    common::git_in(g.path(), &["add", "."]);
    assert_eq!(mine, common::git_in(g.path(), &["write-tree"]));
}

#[test]
fn git_accepts_my_commits() {
    let r = Repo::new();
    sample_project(&r);
    r.commit_all("first");
    r.write("README.md", "# changed\n");
    r.commit_all("second");
    r.git_fsck();
    let log = r.git_ok(&["log", "--format=%s"]);
    assert_eq!(log, "second\nfirst\n");
    let author = r.git_ok(&["log", "-1", "--format=%an <%ae> %ad", "--date=raw"]);
    assert!(
        author.starts_with("Dany Aurenche Iteriteka <me@example.com> "),
        "{author}"
    );
    assert!(author.trim().ends_with("+0000"));
}

#[test]
fn first_commit_creates_the_branch() {
    let r = Repo::new();
    assert!(!r.path(".minigit/refs/heads/Dmain").exists());
    r.write("a", "a\n");
    r.ok(&["add", "."]);
    let out = r.ok(&["commit", "-m", "first"]);
    assert!(out.starts_with("[Dmain (root-commit) "), "{out}");
    let id = fs::read_to_string(r.path(".minigit/refs/heads/Dmain")).unwrap();
    assert_eq!(id.len(), 41);
    assert!(id.ends_with('\n'));
}

#[test]
fn nothing_to_commit_is_refused() {
    let r = Repo::new();
    assert!(
        r.fail(&["commit", "-m", "empty"])
            .contains("nothing to commit")
    );
    r.write("a", "a\n");
    r.commit_all("first");
    assert!(
        r.fail(&["commit", "-m", "again"])
            .contains("nothing to commit")
    );
    // An edit that isn't staged doesn't count either.
    r.write("a", "b\n");
    assert!(
        r.fail(&["commit", "-m", "unstaged"])
            .contains("nothing to commit")
    );
}

#[test]
fn no_author_means_no_commit() {
    let r = Repo::new();
    r.write("a", "a\n");
    r.ok(&["add", "."]);
    let err = r
        .cmd(&["commit", "-m", "x"])
        .env_remove("MGIT_AUTHOR_NAME")
        .env_remove("MGIT_AUTHOR_EMAIL")
        .assert()
        .failure()
        .get_output()
        .stderr
        .clone();
    let err = String::from_utf8_lossy(&err);
    assert!(
        err.contains(".minigit/config") && err.contains("MGIT_AUTHOR_NAME"),
        "{err}"
    );
}

#[test]
fn config_beats_env_vars() {
    let r = Repo::new();
    fs::write(
        r.path(".minigit/config"),
        "[user]\n    name = From Config\n    email = cfg@example.com\n",
    )
    .unwrap();
    r.write("a", "a\n");
    r.commit_all("first");
    assert_eq!(
        r.git_ok(&["log", "--format=%an %ae"]).trim(),
        "From Config cfg@example.com"
    );
}

#[test]
fn cat_file_prints_trees_and_commits() {
    let r = Repo::new();
    r.write("a.txt", "a\n");
    r.write("d/b.txt", "b\n");
    r.commit_all("msg here");
    let commit = r.ok(&["cat-file", "HEAD"]);
    assert!(commit.contains("author Dany Aurenche Iteriteka <me@example.com>"));
    assert!(commit.ends_with("\nmsg here\n"));
    let tree_id = &commit.lines().next().unwrap()[5..];
    let tree = r.ok(&["cat-file", tree_id]);
    assert_eq!(tree, r.git_ok(&["cat-file", "-p", tree_id]));
}

#[test]
fn tree_with_dotdot_is_rejected() {
    let r = Repo::new();
    let repo = mini_git::repo::Repo::open(r.root()).unwrap();
    let store = repo.store();
    let blob = store.write(Kind::Blob, b"evil\n").unwrap();
    let mut data = b"100644 ..\0".to_vec();
    data.extend_from_slice(&blob.0);
    let tree = store.write(Kind::Tree, &data).unwrap();
    let err = r.fail(&["cat-file", &tree.to_hex()]);
    assert!(err.contains("bad path '..'"), "{err}");
}
