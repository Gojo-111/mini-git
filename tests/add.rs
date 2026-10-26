mod common;

use std::fs;

use common::Repo;

#[test]
fn add_dot_on_this_projects_own_source() {
    let r = Repo::new();
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for dir in ["src", "tests"] {
        copy(&src.join(dir), &r.path(dir));
    }
    fs::copy(src.join("Cargo.toml"), r.path("Cargo.toml")).unwrap();
    // These must be skipped.
    r.write("target/debug/junk", "x");
    r.write(".git/HEAD", "x");

    r.ok(&["add", "."]);
    let status = r.ok(&["status"]);
    assert!(status.contains("new file:   src/main.rs"), "{status}");
    assert!(status.contains("new file:   src/objects/sha1.rs"));
    assert!(!status.contains("target"));
    assert!(!status.contains(".git/"));
    assert!(!status.contains("Untracked"));
    r.ok(&["commit", "-m", "own source"]);
    r.git_fsck();
}

fn copy(from: &std::path::Path, to: &std::path::Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        if e.path().is_dir() {
            copy(&e.path(), &to.join(e.file_name()));
        } else {
            fs::copy(e.path(), to.join(e.file_name())).unwrap();
        }
    }
}

#[test]
fn add_files_and_folders() {
    let r = Repo::new();
    r.write("a.txt", "a\n");
    r.write("dir/b.txt", "b\n");
    r.write("dir/sub/c.txt", "c\n");
    r.write("other.txt", "o\n");
    r.ok(&["add", "a.txt", "dir"]);
    let s = r.ok(&["status"]);
    for p in ["a.txt", "dir/b.txt", "dir/sub/c.txt"] {
        assert!(s.contains(&format!("new file:   {p}")), "{s}");
    }
    assert!(s.contains("Untracked files:\n  other.txt"), "{s}");
}

#[test]
fn deleting_a_tracked_file_and_adding_stages_the_delete() {
    let r = Repo::new();
    r.write("keep.txt", "k\n");
    r.write("gone.txt", "g\n");
    r.write("dir/gone2.txt", "g\n");
    r.commit_all("first");
    fs::remove_file(r.path("gone.txt")).unwrap();
    fs::remove_dir_all(r.path("dir")).unwrap();
    r.ok(&["add", "gone.txt", "dir"]);
    let s = r.ok(&["status"]);
    assert!(s.contains("deleted:    gone.txt"), "{s}");
    assert!(s.contains("deleted:    dir/gone2.txt"), "{s}");
    r.ok(&["commit", "-m", "deletes"]);
    let tree = r.git_ok(&["ls-tree", "-r", "--name-only", "HEAD"]);
    assert_eq!(tree.trim(), "keep.txt");
}

#[test]
fn unknown_paths_and_paths_outside_are_refused() {
    let r = Repo::new();
    assert!(r.fail(&["add", "nope.txt"]).contains("did not match"));
    assert!(r.fail(&["add", "../outside"]).contains("outside the repo"));
    assert!(r.fail(&["add", ".minigit"]).contains("always skips"));
}

#[test]
fn symlinks_are_skipped_with_a_warning() {
    let r = Repo::new();
    r.write("real.txt", "r\n");
    std::os::unix::fs::symlink("real.txt", r.path("link")).unwrap();
    let out = r.cmd(&["add", "."]).assert().success().get_output().clone();
    assert!(String::from_utf8_lossy(&out.stderr).contains("skipping symlink 'link'"));
    assert!(!r.ok(&["status"]).contains("new file:   link"));
}

#[test]
fn non_utf8_names_are_refused() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let r = Repo::new();
    let name = OsStr::from_bytes(b"bad\xffname");
    if fs::write(r.root().join(name), "x").is_err() {
        return; // Some filesystems won't even store it.
    }
    assert!(r.fail(&["add", "."]).contains("not valid UTF-8"));
}

#[test]
fn executable_bit_is_tracked() {
    let r = Repo::new();
    r.write("run.sh", "#!/bin/sh\n");
    r.chmod("run.sh", 0o755);
    r.write("plain.txt", "p\n");
    r.commit_all("modes");
    let tree = r.git_ok(&["ls-tree", "HEAD"]);
    assert!(tree.contains("100755 blob"), "{tree}");
    assert!(tree.contains("100644 blob"), "{tree}");
}

#[test]
fn locked_index_refuses_and_changes_nothing() {
    let r = Repo::new();
    r.write("a.txt", "a\n");
    fs::write(r.path(".minigit/index.lock"), "").unwrap();
    let before = r.repo_snapshot();
    assert!(r.fail(&["add", "."]).contains("index.lock exists"));
    assert_eq!(r.repo_snapshot(), before);
    // And it's still there, mgit never removes a lock it didn't make.
    assert!(r.path(".minigit/index.lock").exists());
}

#[test]
fn damaged_index_is_caught() {
    let r = Repo::new();
    r.write("a.txt", "a\n");
    r.ok(&["add", "."]);
    let p = r.path(".minigit/index");
    let mut bytes = fs::read(&p).unwrap();
    bytes[20] ^= 0x40;
    fs::write(&p, bytes).unwrap();
    assert!(r.fail(&["status"]).contains("index is damaged"));
}

#[test]
fn file_replaced_by_folder() {
    let r = Repo::new();
    r.write("thing", "file\n");
    r.commit_all("file");
    fs::remove_file(r.path("thing")).unwrap();
    r.write("thing/inside.txt", "now a folder\n");
    r.ok(&["add", "."]);
    r.ok(&["commit", "-m", "folder"]);
    let tree = r.git_ok(&["ls-tree", "-r", "--name-only", "HEAD"]);
    assert_eq!(tree.trim(), "thing/inside.txt");
    r.git_fsck();
}
