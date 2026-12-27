# Mini Git: Build Plan

The order I'm building Mini Git in, from an empty folder to a v1 I trust with my own
code.

`PRD.md` says what I'm building, `ARCHITECTURE.md` says how it works, and
`INTEGRITY.md` says how it stays safe. This doc is the path between "nothing" and
"done". If it ever disagrees with `PRD.md`, the PRD wins.

---

## How This Plan Works

- **Ten milestones, in order.** Each one only needs the ones before it.
- **Each one ends with something I can run.** Not "the index module exists", but "I
  can `mgit add` a folder and read the index back".
- **No dates.** This is a learning project with no deadline. The order matters, the
  speed doesn't.
- **Safety pieces show up when they're first needed,** not all at the end. Safe writes
  come with the first file I write, the lock comes with the first command that changes
  the index, and so on. Milestone 10 just covers what's left.
- **Every milestone ends with a "What I learned" note.** A few honest lines, filled in
  when it's done. That's for future me, and for anyone reading the repo who wants to
  know what building this was actually like.
- A milestone is only done when it meets the Definition of Done in `PRD.md` section 9.

```mermaid
flowchart LR
    M1["1 Setup<br/>+ init"] --> M2["2 Blobs"] --> M3["3 Staging<br/>add"] --> M4["4 Trees +<br/>commit"] --> M5["5 log"]
    M5 --> M6["6 status"] --> M7["7 branch"] --> M8["8 checkout"] --> M9["9 diff"] --> M10["10 Hardening<br/>+ one week of use"]
```

---

## Milestone 1: Setup and `init`

**Goal:** a project that builds, a CI that runs, and `mgit init` making a real
`.minigit` folder.

**Build:**
- `cargo new mini-git`, binary named `mgit`, Rust 2024 edition.
- Add `clap`, `flate2`, `thiserror`, `anyhow`, and the test-only crates.
- Turn on `#![forbid(unsafe_code)]` and clippy's `unwrap_used` lint.
- `cli.rs` with every v1 command already listed. The ones not built yet just say
  "not built yet". That way the command list matches the PRD from day one.
- `error.rs` with the first few error variants.
- `repo.rs`: find `.minigit` by walking up from the current folder.
- `mgit init`: creates `HEAD` (pointing at `Dmain`), an empty `config`, `objects/` and
  `refs/heads/`.
- GitHub Actions: `cargo fmt --check`, `cargo clippy`, `cargo test`.
- Add `/target` and `/.minigit` to the real Git repo's `.gitignore`, so real Git never
  tracks Mini Git's data.

**Done when:**
- `mgit init` creates exactly the layout in `ARCHITECTURE.md` section 2.
- Running it twice prints "already a repo" and changes nothing.
- Any other command outside a repo says "not a mgit repo (or any parent folder)".
- CI is green on the first push.

**What I'll learn:** setting up a Rust project properly, clap, how a tool finds "its"
folder from anywhere inside a project.

**What I learned:**
Git finds your repo by walking up the folders until it sees `.git`. Mine does the same
with `.minigit`. That's all it takes to make commands work from any subfolder. Also, an
empty repo is just a few small files and folders.

---

## Milestone 2: Blobs and the Object Store

**Goal:** turn a file into a blob, store it, read it back, and get the same hash real
Git does.

**Build:**
- `objects/sha1.rs`: SHA-1 by hand.
- `ObjectId`: the 20-byte hash type, printing as hex.
- The safe-write helper in `repo.rs` (temp file, sync, rename). Built now because this
  is the first time Mini Git writes anything that matters. See `INTEGRITY.md` section 3.
- `objects/store.rs`: write objects (skip if already there), read them back with the
  header check and the hash check.
- Short hash lookup (4 characters minimum, error if ambiguous).
- `mgit hash-object <file>` and `mgit cat-file <hash>` for blobs.

**Done when:**
- SHA-1 passes the standard test values, plus inputs of 55, 56, 63, 64 and 65 bytes.
- `mgit hash-object` matches `git hash-object` on at least 20 files: empty, tiny, a big
  text file, a binary file, a file with no newline at the end.
- A blob written by Mini Git can be read by `git --git-dir=.minigit cat-file -p`.
- Flipping one byte in a stored object makes `cat-file` fail with "corrupted".

**What I'll learn:** how SHA-1 works inside, why content-addressed storage is so clever,
zlib in practice, what "atomic write" actually means.

**What I learned:**
A file's name in Git is the hash of what's inside it. So two files with the same content
are only saved once. The hard part of SHA-1 is the padding at the end. That's why I test
sizes like 55, 56 and 64 bytes. And to save a file safely, you write a temp file first,
then rename it.

---

## Milestone 3: Staging with `add`

**Goal:** `mgit add` builds a real index I can read back exactly.

**Build:**
- `index.rs`: my index format from `ARCHITECTURE.md` section 6, with the checksum.
- The lock file (`INTEGRITY.md` section 4), since `add` is the first command that
  changes the index.
- The working folder walk: skip `.minigit/`, `.git/` and `target/` at the root, warn on
  symlinks, refuse non-UTF-8 paths and paths outside the repo.
- `mgit add` for files, folders and `.`, including staging deletes of tracked files.
- Storing size and modified time per entry, for the quick change check later.

**Done when:**
- Writing an index and reading it back gives the exact same entries. `proptest` agrees
  on random inputs.
- `mgit add .` on a copy of this project's own source works.
- Deleting a tracked file and running `add` removes it from the index.
- With `index.lock` already there, `add` refuses and changes nothing.
- A damaged index is caught by the checksum.

**What I'll learn:** designing a binary format from scratch, big-endian encoding, file
metadata, walking folders in Rust.

**What I learned:**
The staging area is just a sorted list of files with their hashes. Making my own format
meant deciding what every byte is for. A checksum at the end is a cheap way to notice a
broken file.

---

## Milestone 4: Trees and `commit`

**Goal:** real commits, good enough that real Git accepts them.

**Build:**
- `objects/tree.rs`: write trees with the right sort order and modes, read them with
  the path checks from `INTEGRITY.md` section 8.
- `objects/commit.rs`: write and read commits, UTC times.
- Reading `.minigit/config`, with the env var fallback.
- Building trees from the index, deepest folders first.
- Enough of `refs.rs` to update `Dmain` or HEAD, including the very first commit when
  the branch doesn't exist yet.
- `mgit commit -m`, refusing when there's nothing to commit.
- `cat-file` learns to print trees and commits.

**Done when:**
- `git --git-dir=.minigit fsck` reports nothing wrong.
- `git --git-dir=.minigit log` shows my commits.
- For the same folder, my root tree hash matches what real Git gets from
  `git add . && git write-tree` in a scratch repo. This is the big one. If it matches,
  my trees are byte for byte right.
- A hand-built tree with `..` in an entry name gets rejected.

**What I'll learn:** how a folder becomes a tree, why the sort rule matters, what's
really inside a commit, how cheap commits are.

**What I learned:**
A commit is a short text file. It points to one tree and to the commit before it. Files
that didn't change are reused, so commits are cheap. The weird part is sorting: a folder
sorts as if its name ends with `/`. Get that wrong and the hashes don't match Git.

---

## Milestone 5: History with `log`

**Goal:** see the history I've been building.

**Build:**
- `mgit log`: walk from HEAD through each `parent`.
- `--oneline`: short hash (7 characters) and the first line of the message.
- A small UTC date formatter, by hand.
- A friendly "no commits yet" on a fresh repo.

**Done when:**
- The hashes and order match `git --git-dir=.minigit log`.
- Dates are right, checked against a few known timestamps.

**What I'll learn:** history is just a linked list of commits. And how to turn a Unix
timestamp into a calendar date without a library.

**What I learned:**
History is a linked list. You start at the last commit and keep following the parent.
Dates were harder than they look because of leap years. It gets easier if you pretend the
year starts in March, so the leap day comes last.

---

## Milestone 6: `status`

**Goal:** `mgit status` tells me the truth about staged, changed and untracked files.

**Build:**
- Flatten a commit's tree into a map of path to hash.
- The three-way compare from `ARCHITECTURE.md` section 8.
- The quick change check, including the same-instant fix from `INTEGRITY.md` section 9.
- Colors when printing to a terminal, off with `NO_COLOR` or when piped.

**Done when:**
- A test for every case: new file, changed file, deleted file, staged then changed
  again, untracked file, fresh repo with no commits.
- The same-instant edit test passes.
- Output is plain when piped to a file.

**What I'll learn:** what `git status` has been comparing all these years, and why
timestamps are a shortcut you can't fully trust.

**What I learned:**
`status` compares three things: the last commit, the staging area and my folder. It
checks file size and time first, so it doesn't hash everything. But that shortcut can be
wrong if a file changes right when the index is saved. In that case you have to hash the
file.

---

## Milestone 7: Branches

**Goal:** make, list and delete branches.

**Build:**
- Branch name rules from `ARCHITECTURE.md` section 7.
- `mgit branch` (list, with `*` on the current one), `mgit branch <name>`,
  `mgit branch -d <name>`.
- Detached HEAD support in `refs.rs`.
- Turning a name into a commit: branch first, then hash or short hash.

**Done when:**
- Creating, listing and deleting all work, and bad names are rejected.
- Deleting the current branch is refused.
- Deleting prints the old hash.
- `git --git-dir=.minigit branch` shows the same branches.

**What I'll learn:** that a branch is just a 41-byte file. Seriously.

**What I learned:**
A branch is a tiny file with one commit hash in it. Making a branch just means writing
that file. Deleting one doesn't delete the commits, so I print the old hash in case I want
it back.

---

## Milestone 8: `checkout`

**Goal:** switch between branches and commits without ever losing uncommitted work.
This is the scariest milestone, so it gets the most tests.

**Build:**
- The safety check from `INTEGRITY.md` section 2, run fully before touching anything.
- The `CHECKOUT_TARGET` note and the "didn't finish" warning (`INTEGRITY.md` section 7).
- Writing changed files (with the executable bit), deleting files the target doesn't
  have, removing folders left empty.
- Path checks before every write and delete, and no writing through symlinked folders.
- Rewriting the index from the target tree, then HEAD last.
- `-b <name>` and checking out a raw hash (detached).

**Done when:**
- Every refusal case is tested: unstaged change, staged change, untracked file in the
  way. Each one leaves every file byte for byte the same.
- An interrupted checkout (test hook stops it after N files) can be finished by running
  it again, and a file edited in between makes it refuse.
- Switching back and forth between two branches 50 times leaves the folder identical to
  each branch's tree.
- After a checkout, `status` is clean.

**What I'll learn:** why `git checkout` sometimes refuses, how to design an operation
that can be safely redone after a crash.

**What I learned:**
Check everything first, then change files. If one file isn't safe, nothing gets touched.
HEAD is updated last, so a crash in the middle doesn't lose anything. You can just run the
same checkout again and it finishes.

---

## Milestone 9: `diff`

**Goal:** see exactly which lines changed.

**Build:**
- Myers diff on lines, by hand, in `diff.rs`.
- Unified output with 3 lines of context and `@@` hunk headers.
- Binary file detection (a zero byte in the first 8,000 bytes).
- `mgit diff` (working vs staged) and `mgit diff --staged` (staged vs last commit).
- Colors, same rules as `status`.

**Done when:**
- Unit tests for the edge cases: empty to something, something to empty, one line
  changed in the middle, everything changed, no newline at the end.
- For a set of file pairs, applying my diff output with `patch` turns the old file into
  the new one exactly. My hunks don't have to look identical to Git's, they have to be
  correct.

**What I'll learn:** the Myers algorithm, which is the part of this project I
understand least going in.

**What I learned:**
Myers looks for the fewest edits that turn one file into the other. It tries 0 edits, then
1, then 2, until it gets to the end. Then it walks backwards to find the path it took. A
good way to test a diff is to run it through `patch` and see if you get the new file back.

---

## Milestone 10: Hardening and One Week of Real Use

**Goal:** trust it.

**Build:**
- `mgit fsck`: check every object and every link between them.
- Go through every 🔒 in `INTEGRITY.md` and confirm it has a test. Write the missing
  ones.
- The corruption tests: one flipped byte in an object, the index, and a branch file.
- One pass over every error message: does it say what to do next?
- A `README.md` with install steps and a short tour.

**Then the real test:** use `mgit` on Mini Git's own source code for one full week,
alongside real Git. Every time I commit with Git, I commit with Mini Git too. At the end
of the week, `mgit fsck` and `git --git-dir=.minigit fsck` must both be clean, and every
commit's tree must match what real Git has for the same files.

**Done when:**
- The week passes without losing or mangling anything.
- Every 🔒 has a test.
- I tag `v1.0` in the real Git repo. :)

**What I'll learn:** the difference between "it works in my tests" and "I trust it".

**What I learned:**
It's not enough to test that things work. I also had to break things on purpose: flip a
byte, cut a file short, stop a checkout halfway. Using real Git to check my repos helped
too, because it doesn't share my bugs. Passing tests is a good start, but trust comes from
using it.

---

## After v1

From the "maybe later" list in `PRD.md`, roughly in the order I'd want them:
`.gitignore`, tags, packfiles, then merge. Merge is basically a second project, so it
gets its own plan if I get there.

---

## Reading List

- [Pro Git, chapter 10: Git Internals](https://git-scm.com/book/en/v2/Git-Internals-Plumbing-and-Porcelain),
  the main reference for objects, trees, commits and refs.

I'll add whatever I end up reading for SHA-1 and the Myers algorithm here as I go.


*Thanks for reading this far :)*

***Dany Aurenche Iteriteka***