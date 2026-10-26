# Mini Git: Architecture

This doc is about **how** Mini Git is built. `PRD.md` says what it does and why. This one
covers what's on disk, how the code is split up, and what actually happens when I run
each command.

If this ever disagrees with `PRD.md`, the PRD wins.

---

## 1. The Big Picture

Mini Git is one small Rust program. No server, no network, no database. Everything it
knows lives in a `.minigit` folder next to my files.

```mermaid
flowchart TB
    Me(("Me in a terminal"))
    Main["main.rs + cli.rs<br/>parse args, print errors"]
    Cmd["commands/<br/>one file per command"]
    Lib["objects · index · refs · diff · repo"]
    Disk[(".minigit/ folder<br/>+ my working files")]

    Me --> Main --> Cmd --> Lib --> Disk
```

Three things matter, and every command is some mix of them:

- **Objects** are the saved content: files, folders and commits. They never change once
  written.
- **The index** (staging area) is the list of what the next commit will contain.
- **Refs** are names pointing at commits: branches, and HEAD (where I am right now).

---

## 2. What's Inside `.minigit`

```
.minigit/
├── HEAD                 # "ref: refs/heads/Dmain" or a raw commit hash (detached)
├── config               # my name and email for commits
├── index                # the staging area, my own binary format
├── CHECKOUT_TARGET      # only exists while a checkout is running (or crashed)
├── objects/
│   ├── 4a/
│   │   └── 9c3e...      # one file per object, named by its hash
│   └── b7/
│       └── e1f0...
└── refs/
    └── heads/
        ├── Dmain        # each branch is a tiny file holding one commit hash
        └── experiment
```

Lock files like `index.lock` show up for a split second while something is being
written. If one is still there when nothing is running, something crashed. More on that
in `INTEGRITY.md`.

`init` creates `HEAD`, `config` (with empty name and email), `objects/` and
`refs/heads/`. It doesn't create `refs/heads/Dmain`. Like in Git, the branch only exists
once the first commit does.

The `config` file uses the same simple style as Git's:

```
[user]
    name = Dany Aurenche Iteriteka
    email = me@example.com
```

That's the only section Mini Git reads. If a value is missing, it falls back to the
`MGIT_AUTHOR_NAME` and `MGIT_AUTHOR_EMAIL` environment variables.

---

## 3. Objects

There are three kinds, all in Git's exact format so the hashes match real Git.

Every object on disk is: a header, a zero byte, then the content. The whole thing is
zlib compressed. The object's name is the SHA-1 of the **uncompressed** bytes, header
included.

```
<type> <content length in bytes>\0<content>
```

### Blob (a file's content)

Just the raw bytes of the file. No name, no permissions. Two files with the same content
are the same blob, stored once.

### Tree (a folder)

A list of entries, one per file or subfolder:

```
<mode> <name>\0<20 raw bytes of the hash>
```

| Mode | Means |
|---|---|
| `100644` | normal file |
| `100755` | executable file |
| `40000` | subfolder (points at another tree) |

Two details that are easy to get wrong, and if I get them wrong my hashes won't match
Git's:

- The hash is stored as 20 raw bytes, not 40 hex characters.
- Entries are sorted by name byte by byte, but a folder sorts as if its name had a `/`
  on the end. So `foo.txt` comes before the folder `foo`, because `.` sorts before `/`.

### Commit

Plain text:

```
tree 9f2c...
parent 4a9c...
author Dany Aurenche Iteriteka <me@example.com> 1761066120 +0000
committer Dany Aurenche Iteriteka <me@example.com> 1761066120 +0000

Add the index
```

The first commit has no `parent` line. Since there's no merge, a commit never has more
than one.

Times are always written in UTC (`+0000`). Getting the local timezone in Rust needs an
extra crate, and that's not what I'm here to learn. `log` prints dates in UTC with a
small date formatter I write myself.

### How they link together

```mermaid
flowchart LR
    C2["commit b7e1<br/>Add src"] -->|parent| C1["commit 4a9c<br/>First commit"]
    C2 -->|tree| T2["tree (root)"]
    C1 -->|tree| T1["tree (root)"]
    T2 -->|README.md| B1["blob"]
    T1 -->|README.md| B1
    T2 -->|src/| T3["tree (src)"]
    T3 -->|main.rs| B2["blob"]
```

This picture is the whole trick behind Git. The second commit didn't touch `README.md`,
so both trees point at the same blob. Nothing gets copied. A commit only costs as much
as what actually changed.

---

## 4. Hashing

SHA-1 is written by hand in `objects/sha1.rs`. It's about 100 lines and one of the things
I most want to understand properly.

It's tested three ways: against the standard test values (the hashes of `""` and
`"abc"` are published), against `git hash-object` on real files, and by hashing inputs
of awkward lengths (55, 56, 63, 64, 65 bytes), since padding at those sizes is where
SHA-1 bugs usually hide.

In code a hash is an `ObjectId`, a wrapper around `[u8; 20]` that prints as 40 hex
characters. Using a real type instead of passing around `String`s means I can't mix up a
hash with a file path or a branch name.

---

## 5. The Object Store

`objects/store.rs` is the only code that touches `.minigit/objects/`.

**Writing an object:**
1. Build the full bytes (header + content) and hash them.
2. If `objects/ab/cdef...` already exists, stop. Same hash means same content, so
   there's nothing to do.
3. Compress, write to a temp file in the same folder, then rename it into place.

**Reading an object:**
1. Find the file by hash, decompress it.
2. Check the header: is the type real, and does the length match?
3. Hash the bytes again and compare to the file name. If they don't match, the object
   is corrupted and Mini Git says so, instead of quietly using bad data.

Step 3 costs a bit of speed on every read. For a learning project with small repos,
that's a good trade. Why I care so much is in `INTEGRITY.md`.

**Short hashes:** to turn `a1b2` into a full hash, look in `objects/a1/` for files
starting with `b2`. Fewer than 4 characters, no matches, or more than one match is an
error.

---

## 6. The Index

The index is the staging area: a sorted list of every file the next commit will
contain. This is my own format, not Git's.

All numbers are big-endian. The layout:

| Part | Size | What it is |
|---|---|---|
| Magic | 4 bytes | `MGIX`, so I can tell it's really my index file |
| Version | 4 bytes | `1` |
| Entry count | 4 bytes | how many entries follow |
| Entries | varies | one per file, sorted by path |
| Checksum | 20 bytes | SHA-1 of everything above it |

Each entry:

| Field | Size | Why it's there |
|---|---|---|
| Modified time, seconds | 8 bytes | for quick change checks |
| Modified time, nanoseconds | 4 bytes | same |
| File size | 8 bytes | same |
| Mode | 4 bytes | `100644` or `100755` |
| Hash | 20 bytes | the blob for this file |
| Path length | 2 bytes | |
| Path | varies | relative to the repo root, `/` between folders, UTF-8 |

Paths that aren't valid UTF-8 are refused when adding. That's rare on macOS and Linux,
and handling it properly isn't worth it for v1.

The checksum at the end catches a truncated or damaged index file before Mini Git trusts
it.

**Spotting changed files quickly.** Hashing every file on every `status` gets slow. So
the index remembers each file's size and modified time from when it was staged. If both
still match, the file is assumed unchanged. If either is different, the file gets hashed
to find out for sure.

There's one sneaky case where that shortcut lies: a file edited in the same instant the
index was written can keep the same size and timestamp. The fix (same as Git's) is
explained in `INTEGRITY.md`.

---

## 7. Refs and HEAD

- A branch is a file in `refs/heads/` holding one commit hash and a newline.
- `HEAD` either holds `ref: refs/heads/Dmain` (I'm on a branch) or a raw hash (I'm on a
  commit directly, "detached").
- Committing on a branch updates the branch file. Committing while detached updates
  `HEAD` itself.

**Branch names** can use letters, digits, `.`, `_` and `-`. They can't start with `-` or
`.`, can't contain `..`, and can't end in `.lock`. That keeps them safe as file names and
avoids clashing with lock files.

**Turning a name into a commit** (`checkout`, `log <name>`, `cat-file`): try it as a
branch name first, then as a hash or short hash.

---

## 8. How the Commands Work Inside

### `add` and `commit`

```mermaid
sequenceDiagram
    participant Me
    participant Add as add
    participant Commit as commit
    participant Store as object store
    participant Index as index
    participant Refs as refs

    Me->>Add: mgit add src/
    Add->>Store: write a blob for each file
    Add->>Index: update entries (path, hash, mode, size, time)
    Me->>Commit: mgit commit -m "msg"
    Commit->>Index: read all entries
    Commit->>Store: write trees, deepest folders first
    Commit->>Store: write the commit (tree + parent + author + message)
    Commit->>Refs: move the branch to the new commit
```

Trees get built from the bottom up because a folder's tree needs the hashes of
everything inside it first.

If the new root tree is the same as the parent commit's tree, nothing changed, and
commit stops with "nothing to commit".

### `status`

Status compares three snapshots, each turned into a map of path to hash:

| Snapshot | Comes from |
|---|---|
| Last commit | HEAD's commit, its tree flattened |
| Staged | the index |
| Working folder | walking the folder (with the quick check from section 6) |

- **Staged** = last commit vs index
- **Changed but not staged** = index vs working folder
- **Untracked** = in the working folder but not in the index

On a brand new repo there's no last commit, so everything in the index shows as staged
and new.

### `checkout`

This is the dangerous one, because it rewrites files in my working folder.

```mermaid
flowchart TD
    A["mgit checkout target"] --> B["resolve target to a commit"]
    B --> C["compare current tree vs target tree"]
    C --> D{"any file that would change<br/>has uncommitted changes?<br/>or an untracked file is in the way?"}
    D -->|yes| E["refuse, list the files<br/>nothing touched"]
    D -->|no| F["write changed files<br/>delete files the target doesn't have<br/>remove folders left empty"]
    F --> G["rewrite the index from the target tree"]
    G --> H["update HEAD last"]
```

The safety check runs fully before a single file is touched. The exact rule: a file is
safe to change only if its staged version and its working version both match either the
last commit or what checkout is about to write. Untracked files that aren't in the way
are left alone.

Only files that differ between the two commits get touched. A file that's the same on
both sides keeps whatever I did to it, staged or not, same as Git.

Checkout also drops a `CHECKOUT_TARGET` note before writing and removes it after
updating HEAD. Why that note exists, and why HEAD goes last, is in `INTEGRITY.md`.

### `log`

Start at HEAD's commit and follow `parent` until there isn't one. With no merges,
history is a straight line, which keeps this simple.

### `branch`

Listing reads `refs/heads/`. Creating writes a new file with the current commit hash.
Deleting removes the file, refuses if it's the current branch, and prints the hash it
pointed at (`Deleted branch experiment (was 4a9c3e1)`), so I can get back to it if I
didn't mean it.

### `diff`

Line diffs use the Myers algorithm, the same one Git uses by default. It finds the
smallest set of line additions and deletions that turns the old file into the new one.
Written by hand in `diff.rs`.

Output is the usual unified format with 3 lines of context:

```
--- a/src/main.rs
+++ b/src/main.rs
@@ -3,4 +3,5 @@
```

A file counts as binary if there's a zero byte in its first 8,000 bytes (Git's rule). Binary
files just get "binary files differ".

### The working folder walk

Used by `add` and `status`. Walks from the repo root and always skips `.minigit/`,
`.git/` and `target/` at the root. Skipping `.git/` matters because I'll be using Mini
Git inside a folder that's also a real Git repo. Symlinks are skipped with a warning.
Empty folders aren't tracked, same as Git.

Since every platform I support is Unix-like (macOS, Linux, WSL), the executable bit comes
straight from Unix file permissions.

---

## 9. Code Layout

One crate: a library with all the real logic, and a small binary on top.

```
mini-git/
├── src/
│   ├── main.rs          # parse args, run one command, print errors, exit code
│   ├── cli.rs           # clap definitions for every command and flag
│   ├── lib.rs
│   ├── error.rs         # the Error enum
│   ├── repo.rs          # find .minigit, paths, safe writes, lock files, folder walk
│   ├── objects/
│   │   ├── mod.rs       # ObjectId, the Object enum
│   │   ├── sha1.rs      # hand-written SHA-1
│   │   ├── store.rs     # read and write objects, compression, hash checks
│   │   ├── blob.rs
│   │   ├── tree.rs
│   │   └── commit.rs
│   ├── index.rs         # read and write the index
│   ├── refs.rs          # HEAD, branches, name and short-hash lookup
│   ├── diff.rs          # Myers diff + unified output
│   └── commands/        # init.rs, add.rs, commit.rs, log.rs, status.rs,
│                        # diff.rs, branch.rs, checkout.rs, hash_object.rs,
│                        # cat_file.rs, fsck.rs
├── tests/               # tests that run the real mgit binary
├── Cargo.toml
└── *.md                 # these docs
```

**The one rule:** only `main.rs` and `cli.rs` know about the terminal. Each command takes
its parsed arguments, the repo, and something to write output into, then returns a
`Result`. Nothing below `commands/` prints anything. That way I can test a command by
calling it and checking the output, without running the program.

`repo.rs` holds the safe-write and lock-file helpers. Every write into `.minigit/` goes
through them, so there's exactly one place where "how do I write a file safely" lives.

`#![forbid(unsafe_code)]` is on. Nothing here needs `unsafe`.

---

## 10. Errors and Output

- The library has one `Error` enum (using `thiserror`) with a variant per thing that can
  go wrong: not a repo, object not found, object corrupted, ambiguous short hash, index
  locked, would overwrite changes (with the list of files), nothing to commit, bad path,
  bad branch name, and I/O errors.
- `main.rs` uses `anyhow` to print the error and exit with code `1`. Success is `0`.
- Error messages say what to do next when there's something to do. "index is locked" by
  itself is useless. "index is locked, another mgit is running or one crashed, delete
  `.minigit/index.lock` if you're sure nothing is running" is useful.
- No `unwrap()` outside tests. Clippy's `unwrap_used` lint is turned on for the library
  to keep me honest.
- Color only when output goes to a terminal (`std::io::IsTerminal`), and never when the
  `NO_COLOR` environment variable is set. Colors are plain ANSI codes, no crate needed.

---

## 11. Crates

Short list, each with a reason. Anything new needs a reason too.

| Crate | Used for | Why not write it myself |
|---|---|---|
| `clap` | parsing commands and flags | not what I'm learning |
| `flate2` | zlib compression | compression is its own deep topic, not on my list |
| `thiserror` | defining the `Error` enum | saves boilerplate, nothing to learn there |
| `anyhow` | error printing in `main.rs` | same |
| `tempfile` (tests only) | throwaway folders | |
| `assert_cmd` (tests only) | running the binary in tests | |
| `proptest` (tests only) | random round-trip tests | |

Not on the list on purpose: a SHA-1 crate and a diff crate (I'm writing those), and a
date crate (UTC plus a small formatter is enough).

Rust 2024 edition, latest stable.

---

## 12. Testing Setup

- **Unit tests** live inside each module. SHA-1 test values, tree sorting, parsing and
  writing each object type, index round trips, Myers diff on small cases.
- **Round-trip tests:** write something to bytes, read it back, it must be identical.
  For the index and trees, `proptest` throws random inputs at this too.
- **Binary tests** in `tests/` run `mgit` in a temp folder with `assert_cmd`: init, add,
  commit, status, checkout, the refusal cases.
- **Real Git checks:** compare `mgit hash-object` to `git hash-object`, and run
  `git fsck --strict` and `git log` on repos Mini Git made. Real Git can't read my
  index, so those run against a copy of `.minigit` without it. These need real Git
  installed, which my machine and GitHub Actions both have.
- **GitHub Actions** runs `cargo fmt --check`, `cargo clippy` and `cargo test` on every
  push.

No coverage target and no benchmarks. Speed isn't a goal for v1.

---

## 13. Tradeoffs I Made

- **Git's object format, my own index.** Matching objects means real Git can check my
  work for free. My own index means I design a binary format from scratch. I get both
  lessons. The cost: real Git can't read my staging area, which I don't need anyway.
- **Hash checks on every read.** Slower, but corruption gets caught the moment it's
  read, not three commits later.
- **Whole files in memory.** Simple and fine for source code. A 2 GB video would be a
  problem. That's a known limit, not a bug.
- **UTC only.** One less crate. Dates in `log` look a little different from Git's, and I
  can live with that.
- **Refuse instead of force.** `checkout` has no `--force`. Sometimes that'll be
  annoying, and I'll commit or undo my changes by hand. That's the right kind of
  annoying for a tool that's still new.
- **One crate.** A workspace with several crates would be tidier on paper, but for a
  project this size it's just extra `Cargo.toml` files.

---

## 14. Things I Decided Against

| Idea | Why not |
|---|---|
| Using `.git` as the folder | One bug and I'd damage a real repo. A separate folder costs nothing. |
| Git's real index format | Lots of fields I'd never use, and designing my own is better practice. |
| SHA-256 | Wouldn't match Git's hashes, so I'd lose real Git as a checker. |
| A SHA-1 crate | Writing it is one of the reasons this project exists. |
| A diff crate | Same. |
| Packfiles | A big topic on their own. Loose objects are enough for small repos. |
| A reflog | Nice safety net, but more files to keep in sync. `branch -d` printing the old hash covers the main case. |
| `chrono` or `time` for dates | Only needed for local timezones. UTC is fine. |
| Async | Nothing here waits on a network. Plain blocking file I/O is simpler and fast enough. |
| A `--verbose` mode | Not needed while `cat-file` and `hash-object` exist for poking around. |

---

*Thanks for reading this far :)*

***Dany Aurenche Iteriteka***
