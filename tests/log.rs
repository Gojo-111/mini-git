mod common;

use common::Repo;

#[test]
fn fresh_repo_has_no_commits_yet() {
    let r = Repo::new();
    assert_eq!(r.ok(&["log"]), "no commits yet\n");
}

#[test]
fn log_matches_git() {
    let r = Repo::new();
    for i in 0..5 {
        r.write("f.txt", &format!("{i}\n"));
        r.commit_all(&format!("commit number {i}\n\nwith a body"));
    }
    let mine: Vec<String> = r
        .ok(&["log"])
        .lines()
        .filter_map(|l| l.strip_prefix("commit ").map(str::to_string))
        .collect();
    let git: Vec<String> = r
        .git_ok(&["log", "--format=%H"])
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(mine, git);

    let oneline = r.ok(&["log", "--oneline"]);
    let git_oneline = r.git_ok(&["log", "--oneline", "--abbrev=7", "--no-decorate"]);
    assert_eq!(oneline, git_oneline);
}

#[test]
fn full_view_has_author_date_and_message() {
    let r = Repo::new();
    r.write("a", "a\n");
    r.commit_all("hello there\n\nsecond paragraph");
    let log = r.ok(&["log"]);
    let lines: Vec<&str> = log.lines().collect();
    assert!(lines[0].starts_with("commit "));
    assert_eq!(lines[1], "Author: Dany Aurenche Iteriteka <me@example.com>");
    assert!(lines[2].starts_with("Date:   ") && lines[2].ends_with(" +0000"));
    assert_eq!(
        &lines[3..],
        ["", "    hello there", "    ", "    second paragraph"]
    );

    // Same date Git prints, since both are UTC.
    let git_date = r.git_ok(&[
        "log",
        "-1",
        "--format=%ad",
        "--date=format-local:%a %b %-d %H:%M:%S %Y +0000",
    ]);
    assert_eq!(&lines[2]["Date:   ".len()..], git_date.trim());
}

#[test]
fn log_from_a_branch_or_hash() {
    let r = Repo::new();
    r.write("a", "1\n");
    let first = r.commit_all("one");
    r.write("a", "2\n");
    r.commit_all("two");
    assert_eq!(r.ok(&["log", "--oneline", &first]).lines().count(), 1);
    assert_eq!(r.ok(&["log", "--oneline", "Dmain"]).lines().count(), 2);
}
