# Mini Git: Product Requirements

This is the doc that says what Mini Git is, why I'm building it, and what's in and out.
It has three siblings:

- `ARCHITECTURE.md` explains how it's built: the file formats, the code layout, how each
  command works inside.
- `INTEGRITY.md` explains how it avoids losing or corrupting my files.
- `BUILD_PLAN.md` is the order I'm building it in, step by step, from an empty folder to
  done.

If any of them ever disagrees with this one, this one wins. If this one is wrong, I fix
it here first and then fix the others.

---

## 1. What This Is

Mini Git is my own version of Git, written in Rust. It's a command line tool called
`mgit` that can do the everyday basics: start a repo, stage files, commit, look at
history, see what changed, make branches and switch between them.

It's not trying to replace Git. I'll keep using real Git for real work. Mini Git exists
because I use Git every day and I only half know what it's doing. The best way I know to
fix that is to build it myself.

---

## 2. Why I'm Building It

This is a learning project first. Everything else comes second. Here's what I want to
come out of it understanding, in the order I care about them:

1. **Object storage.** How Git stores every version of every file without just copying
   folders around.
2. **Trees.** How a whole folder structure turns into a few small linked objects.
3. **Hashing.** Why everything in Git is named by a hash, and what that buys you. I'm
   writing SHA-1 myself to really get it.
4. **File systems.** Walking folders, file modes, timestamps, writing files safely.
5. **Serialization.** Turning structs into bytes on disk and back again, byte for byte.
6. **Diffs.** How you figure out which lines changed between two versions. I'm writing
   the diff algorithm myself too.

Rust is on purpose as well. A project with lots of bytes, files and error cases is a good
way to get better at ownership and error handling.

---

## 3. Who It's For

Me. I'm the only one building it and the only one really using it.

The repo is public on GitHub, so other people might read these docs. That's why they
explain the *why* behind each decision and not just the *what*. If you're one of those
people: hi! This is a record of what I decided and why :)

---

## 4. What "Finished" Looks Like

Mini Git v1 is finished when I can use `mgit` on its own source code for a full week,
alongside real Git, and it never loses or mangles anything.

That's the real test. Passing tests is necessary, but it isn't the goal. The goal is
trusting it with code I care about.

---

## 5. The Big Decisions

| Decision | What I picked | Why |
|---|---|---|
| Match Git's object format? | **Yes** for blobs, trees and commits | I can check my work against real Git. If `git hash-object` and `mgit hash-object` give the same hash, I got it right. |
| Repo folder name | `.minigit` | Two tools writing to one `.git` folder is how you wreck a real repo. A separate folder makes that impossible. |
| Command name | `mgit` | Short, and it won't clash with `git`. |
| Hash | SHA-1 | It's what Git uses, so it's needed to match Git's hashes. |
| Default branch | `Dmain` | Dany's main. My project, my branch name lol. |
| Staging area (index) format | My own simple format, not Git's | Git's index has a lot of fields I'd never use. Designing my own is better serialization practice. |
| What I write by hand | SHA-1 and the diff algorithm | They're on my learning list. Using a crate would skip the part I want to learn. |
| What I use crates for | zlib compression, argument parsing, error types, test helpers | Those aren't what I'm here to learn. Full list in `ARCHITECTURE.md`. |
| Platforms | macOS, Linux and WSL | That's where I work. Windows outside WSL isn't a goal. |
| Deadline | None | It's done when it's done. |

One thing that falls out of matching Git's formats: since my objects and refs look like
Git's, real Git should be able to read a Mini Git repo with
`git --git-dir=.minigit log`. That's a nice extra check, not a promise I'm making. My
index won't be readable by Git, on purpose.

---

## 6. Commands in v1

| Command | What it does |
|---|---|
| `mgit init` | Creates a new `.minigit` folder in the current folder |
| `mgit add <paths>` | Stages files (also folders and `.`) |
| `mgit commit -m "msg"` | Saves what's staged as a new commit |
| `mgit log` | Shows history, newest first. `--oneline` for the short view |
| `mgit status` | Shows staged, changed and untracked files |
| `mgit diff` | Shows line changes. `--staged` compares staged vs last commit |
| `mgit branch` | Lists branches. `mgit branch <name>` creates one, `-d <name>` deletes one |
| `mgit checkout <branch or hash>` | Switches to a branch or a specific commit. `-b <name>` creates and switches |
| `mgit hash-object <file>` | Prints the hash a file would get. `-w` also stores it. Debugging tool |
| `mgit cat-file <hash>` | Prints what's inside an object. Debugging tool |
| `mgit fsck` | Checks every object in the repo. Last thing I build, nice to have |

`hash-object` and `cat-file` aren't everyday commands, but they let me check each step
before the next one depends on it.

---

## 7. How Each Command Behaves

When in doubt I copy real Git, unless that's a lot of extra work for little learning.

**init**
- Running it in a folder that's already a repo prints "already a repo" and changes
  nothing.

**add**
- Takes files, folders, or `.` for everything.
- If a tracked file was deleted, `add` stages the delete. That's how I commit deletes
  without an `rm` command.
- `.minigit/`, `.git/` and `target/` at the repo root are always skipped. No
  `.gitignore` in v1.

**commit**
- Only `-m "message"`. No text editor.
- Refuses with "nothing to commit" if nothing changed since the last commit.
- Author name and email come from `.minigit/config`, or the `MGIT_AUTHOR_NAME` and
  `MGIT_AUTHOR_EMAIL` environment variables if the config doesn't have them. No name
  means no commit, with a message saying where to set it.

**log**
- Full view by default (hash, author, date, message). `--oneline` gives one line per
  commit.

**status**
- Shows three groups: staged, changed but not staged, untracked.

**diff**
- `mgit diff`: working folder vs staged.
- `mgit diff --staged`: staged vs last commit.
- Binary files just print "binary files differ".

**branch**
- Lists branches with a `*` next to the current one.
- `-d` deletes a branch, but never the one I'm on.

**checkout**
- Works with a branch name or a commit hash. A hash puts me on that commit directly,
  not on a branch ("detached HEAD", same as Git).
- `-b <name>` makes a new branch and switches to it.
- **If switching would overwrite changes I haven't committed, it refuses and lists the
  files.** There's no `--force` in v1. This is the most important rule in the whole
  project, and `INTEGRITY.md` is mostly about keeping it true.

**All commands**
- Work from any subfolder of the repo. Mini Git walks up until it finds `.minigit`.
- Accept short hashes like `a1b2` (4 characters minimum). If a short hash matches more
  than one object, it's an error, not a guess.
- Track whether a file is executable. Symlinks are not supported.
- Color in `status` and `diff` when printing to a terminal, plain text otherwise.

---

## 8. What I'm Not Building (in v1)

Keeping this short on purpose is the whole point. Everything here is a real feature of
Git, and most would be fun. They're out because otherwise it would be just too much work. Will probably comeback to this at one point and implement them.

- Merge
- Remotes: push, pull, fetch, clone
- Rebase, stash, reset, tags
- `rm` as its own command
- `.gitignore`
- Packfiles (Git's compressed bundles of objects)
- Submodules, hooks
- Reflog (the history of where HEAD has been)
- A text editor for commit messages
- `--force` on anything
- `--verbose` output
- Windows outside WSL
- Huge files (v1 reads whole files into memory)

**Maybe later**, once v1 is solid: merge, `.gitignore`, tags, packfiles. From what I read, Merge is the big
one, it's basically a second project so we will see.

---

## 9. Definition of Done

Same idea as my other projects: written code isn't done code. A milestone or feature
counts as done when all of this is true:

- It does what this doc says, or I've changed this doc on purpose first.
- `cargo fmt` and `cargo clippy` are clean.
- Tests exist and pass, both unit tests and tests that run the real `mgit` binary.
- Where Git does the same thing, I've checked my output against real Git.
- I've run it by hand and watched it work. Tests passing isn't enough on its own.
- Anything that writes to disk follows the rules in `INTEGRITY.md`.
- The docs still match the code.
- I wrote a few lines in `BUILD_PLAN.md` about what I learned.

---

## Closing

I want to finish this knowing Git from the inside: what's in the `.git` folder, why
commits are cheap, why branches are just tiny files, what `status` is actually comparing.

And I want to build it carefully, because a version control tool that loses your work is
worse than no tool at all.

*Thanks for reading this far :)*

***Dany Aurenche Iteriteka***
