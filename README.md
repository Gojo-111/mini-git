# Mini Git

[![CI](https://github.com/Gojo-111/mini-git/actions/workflows/ci.yml/badge.svg)](https://github.com/Gojo-111/mini-git/actions/workflows/ci.yml)
![Rust](https://img.shields.io/badge/rust-2024_edition-orange)
![License: MIT](https://img.shields.io/badge/license-MIT-blue)

**Git, rebuilt from scratch in Rust, to finally understand what it's doing.**

`mgit` does the everyday basics: init, add, commit, log, status, diff, branch, checkout.
It writes objects in **Git's exact format**, so its hashes match real Git byte for byte,
and real Git can read its history.

SHA-1 and the Myers diff algorithm are written by hand. No `git2`, no `libgit2`, no
`sha1` crate.

```console
$ mgit hash-object main.rs
f328e4d9d04c31d0d70d16d21a07d1613be9d577
$ git hash-object main.rs
f328e4d9d04c31d0d70d16d21a07d1613be9d577
```

---

## A quick tour

```console
$ mgit init
Initialized empty mgit repo in /tmp/demo/.minigit

$ echo 'fn main() {}' > main.rs
$ mgit add .
$ mgit commit -m "first commit"
[Dmain (root-commit) 0e1dad2] first commit

$ echo 'fn main() { println!("hi"); }' > main.rs
$ mgit diff
diff --git a/main.rs b/main.rs
--- a/main.rs
+++ b/main.rs
@@ -1 +1 @@
-fn main() {}
+fn main() { println!("hi"); }

$ mgit add . && mgit commit -m "say hi"
[Dmain a2e3966] say hi

$ mgit log --oneline
a2e3966 say hi
0e1dad2 first commit

$ mgit cat-file a2e3966
tree d6c83df207c58a00ca39b7ea1ea2109caed08950
parent 0e1dad225b0f40796e56a6afbde8581c9fd0ffd6
author you <you@example.com> 1793033307 +0000
committer you <you@example.com> 1793033307 +0000

say hi

$ mgit checkout -b feature
Switched to a new branch 'feature'

$ mgit fsck
ok: 6 objects checked, nothing wrong

# and real Git can read it:
$ git --git-dir=.minigit log --oneline
a2e3966 say hi
0e1dad2 first commit
```

(Yes, the default branch is `Dmain`. Dany's main. My project, my branch name.)

## Install

You need a recent stable Rust (2024 edition).

```sh
git clone https://github.com/Gojo-111/mini-git
cd mini-git
cargo install --path .
```

Set who you are, once per repo in `.minigit/config`:

```ini
[user]
name = Your Name
email = you@example.com
```

or with `MGIT_AUTHOR_NAME` and `MGIT_AUTHOR_EMAIL`.

## Commands

| Command | What it does |
|---|---|
| `mgit init` | Create a `.minigit` folder here |
| `mgit add <paths>...` | Stage files, folders, or `.` for everything |
| `mgit commit -m <msg>` | Save what's staged as a new commit |
| `mgit status` | Show staged, changed and untracked files |
| `mgit diff [--staged]` | Line changes: working folder vs staged, or staged vs last commit |
| `mgit log [--oneline] [start]` | History, newest first |
| `mgit branch [name] [-d name]` | List, create or delete branches |
| `mgit checkout <target>` / `-b <name>` | Switch to a branch or commit, or create one and switch |
| `mgit hash-object [-w] <file>` | Print the hash a file would get (and store it with `-w`) |
| `mgit cat-file <hash>` | Print what's inside an object |
| `mgit fsck` | Check every object in the repo for damage |

## What's interesting inside

- **Hand-written SHA-1** ([`src/objects/sha1.rs`](src/objects/sha1.rs)), following FIPS 180-4.
- **Myers diff** ([`src/diff.rs`](src/diff.rs)), the same shortest-edit-script algorithm Git uses, printed as unified hunks.
- **Git-compatible objects**: blobs, trees and commits are byte-for-byte what Git writes, zlib-compressed into `.minigit/objects/`.
- **My own index format**: Git's staging area has fields I'd never use, so I designed a small binary one instead (`MGIX`, big-endian).
- **Careful with your files**: `checkout` refuses to overwrite uncommitted work, writes are atomic (temp file then rename), a lock file keeps two `mgit`s from racing, and an interrupted checkout can be resumed. See [INTEGRITY.md](INTEGRITY.md).
- **Tested against the real binary**: 128 tests, including property tests, run `mgit` in throwaway folders and check the results.

## Why it uses `.minigit` and not `.git`

Two tools writing to one `.git` folder is how you wreck a real repo. A separate folder
makes that impossible, and you can still run real Git beside it.

## The docs

These explain the *why* behind every decision, not just the *what*:

- [PRD.md](PRD.md): what Mini Git is, what's in and out of scope
- [ARCHITECTURE.md](ARCHITECTURE.md): file formats, code layout, how each command works
- [INTEGRITY.md](INTEGRITY.md): how it avoids losing or corrupting files
- [BUILD_PLAN.md](BUILD_PLAN.md): the order I built it in

## Not in v1

No merge, remotes, rebase, stash, tags, `.gitignore` or packfiles yet. That's on purpose. See
[PRD.md](PRD.md#8-what-im-not-building-in-v1).

## License

MIT
