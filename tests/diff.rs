mod common;

use std::fs;
use std::process::Command;

use common::Repo;

/// Pairs of (old, new) file contents, including the awkward ones.
fn pairs() -> Vec<(String, String)> {
    let numbers = |n: usize| (1..=n).map(|i| format!("line {i}\n")).collect::<String>();
    let big = numbers(200);
    vec![
        (String::new(), "a\nb\n".into()),
        ("a\nb\n".into(), String::new()),
        (numbers(9), numbers(9).replace("line 5\n", "LINE FIVE\n")),
        ("a\nb\nc\n".into(), "x\ny\nz\n".into()),
        ("a\nb".into(), "a\nb\n".into()),
        ("a\nb\n".into(), "a\nc".into()),
        (
            big.clone(),
            big.replace("line 3\n", "")
                .replace("line 100\n", "hundred\n")
                .replace("line 199\n", "a\nb\nc\n"),
        ),
        (big.clone(), format!("new first line\n{big}last\n")),
        (
            "same\nsame\nsame\nx\nsame\nsame\n".into(),
            "same\nx\nsame\nsame\nsame\nsame\nx\n".into(),
        ),
        ("a\n\n\nb\n".into(), "a\n\nb\n\n".into()),
    ]
}

#[test]
fn applying_my_diff_with_patch_gives_the_new_file() {
    for (n, (old, new)) in pairs().into_iter().enumerate() {
        let r = Repo::new();
        r.write("f.txt", &old);
        r.commit_all("old");
        r.write("f.txt", &new);
        let diff = r.ok(&["diff"]);

        // Apply it to a copy of the old file with the real `patch`.
        let work = tempfile::tempdir().unwrap();
        fs::write(work.path().join("f.txt"), &old).unwrap();
        fs::write(work.path().join("my.patch"), &diff).unwrap();
        let out = Command::new("patch")
            .current_dir(work.path())
            .args(["-p1", "--quiet", "-i", "my.patch"])
            .output()
            .expect("patch is installed");
        assert!(
            out.status.success(),
            "pair {n}: patch failed\n{diff}\n{}",
            String::from_utf8_lossy(&out.stdout)
        );
        let patched = fs::read_to_string(work.path().join("f.txt")).unwrap_or_default();
        assert_eq!(patched, new, "pair {n}, diff was:\n{diff}");
    }
}

#[test]
fn diff_output_looks_right() {
    let r = Repo::new();
    r.write("src/main.rs", "a\nb\nc\nd\n");
    r.commit_all("base");
    r.write("src/main.rs", "a\nb\nC\nd\n");
    assert_eq!(
        r.ok(&["diff"]),
        "diff --git a/src/main.rs b/src/main.rs\n--- a/src/main.rs\n+++ b/src/main.rs\n\
         @@ -1,4 +1,4 @@\n a\n b\n-c\n+C\n d\n"
    );
}

#[test]
fn staged_compares_against_last_commit() {
    let r = Repo::new();
    r.write("a.txt", "one\n");
    r.write("gone.txt", "bye\n");
    r.commit_all("base");
    r.write("a.txt", "two\n");
    r.write("new.txt", "hello\n");
    fs::remove_file(r.path("gone.txt")).unwrap();
    r.ok(&["add", "."]);
    r.write("a.txt", "three, not staged\n");

    assert!(!r.ok(&["diff"]).contains("-one"));
    let staged = r.ok(&["diff", "--staged"]);
    assert!(staged.contains("-one\n+two\n"), "{staged}");
    assert!(
        staged.contains("--- /dev/null\n+++ b/new.txt\n@@ -0,0 +1 @@\n+hello\n"),
        "{staged}"
    );
    assert!(
        staged.contains("--- a/gone.txt\n+++ /dev/null\n@@ -1 +0,0 @@\n-bye\n"),
        "{staged}"
    );
}

#[test]
fn staged_on_a_fresh_repo() {
    let r = Repo::new();
    r.write("a.txt", "one\n");
    r.ok(&["add", "."]);
    assert!(r.ok(&["diff", "--staged"]).contains("+one"));
}

#[test]
fn untracked_files_are_not_in_diff() {
    let r = Repo::new();
    r.write("a.txt", "one\n");
    r.commit_all("base");
    r.write("u.txt", "untracked\n");
    assert_eq!(r.ok(&["diff"]), "");
}

#[test]
fn binary_files_just_differ() {
    let r = Repo::new();
    r.write_bytes("bin", b"\x00\x01\x02");
    r.commit_all("base");
    r.write_bytes("bin", b"\x00\x01\x03");
    let d = r.ok(&["diff"]);
    assert!(d.contains("binary files differ"), "{d}");
    assert!(!d.contains("@@"));
}

#[test]
fn mode_change_only() {
    let r = Repo::new();
    r.write("s.sh", "x\n");
    r.commit_all("base");
    r.chmod("s.sh", 0o755);
    let d = r.ok(&["diff"]);
    assert!(d.contains("old mode 100644\nnew mode 100755\n"), "{d}");
    assert!(!d.contains("@@"));
}

#[test]
fn no_color_when_piped() {
    let r = Repo::new();
    r.write("a", "1\n");
    r.commit_all("base");
    r.write("a", "2\n");
    assert!(!r.ok(&["diff"]).contains('\x1b'));
}
