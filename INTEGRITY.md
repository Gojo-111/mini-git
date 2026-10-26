# Mini Git: Integrity

How Mini Git avoids losing or corrupting my work.

This takes the place a security doc would have in a web project. Mini Git has no logins,
no network and no other users, so there's no attacker to defend against. The real danger
for a version control tool is quieter: a crash halfway through a write, a damaged file,
or a command that overwrites something I hadn't saved. That's what this doc is about.

`ARCHITECTURE.md` explains how things work. This doc only covers the safety side of
them. If it ever disagrees with `PRD.md`, the PRD wins.

**The ground rule:** a version control tool that loses your work is worse than no tool
at all. When I have to choose between convenient and safe, I pick safe and accept the
annoyance.

Two tags mark how strong each promise is:

- 🔒 **guaranteed in code:** the code makes this true, and there's a test for it
- 🟡 **best effort:** I do what I can, but something outside my control (the OS, the
  disk, the filesystem) has the final say

---

## 1. What Can Go Wrong

1. **A crash in the middle of a write.** Power cut, Ctrl+C, a panic. Without care, that
   leaves half a file behind: half an index, a branch file with half a hash in it.
2. **Two `mgit` commands at once.** Two terminals both rewriting the index means one of
   them silently wins and the other's work disappears.
3. **Damaged files.** A bad disk, a sync tool mangling a file, me poking around in
   `.minigit` by hand. Mini Git has to notice instead of trusting bad data.
4. **Bad paths inside a repo.** A tree entry named `../../somewhere` could make
   `checkout` write outside the repo. I'll only ever open my own repos, but my own bugs
   can produce bad trees too.
5. **Me, moving too fast.** Running `checkout` with unsaved changes and wiping them.
   This is the most likely way to actually lose work, so it gets the strictest rule.
6. **My own bugs.** Most likely of all, honestly. That's why the rules below are few and
   all go through the same couple of helpers, so there's only one place to get each one
   right.

**What I'm protecting, most important first:** uncommitted changes in my working
folder (they exist nowhere else), then committed history, then everything else.

**Not covered:** a disk that lies about saving data, a deliberately crafted SHA-1
collision, and someone else editing my `.minigit` folder on purpose. See section 10.

---

## 2. Rule One: Never Touch Uncommitted Work

🔒 `checkout` is the **only** command that writes to or deletes files in my working
folder. Every other command only writes inside `.minigit/`, or doesn't write at all.

🔒 `status`, `log`, `diff`, `cat-file`, `hash-object` and `fsck` never write anything.
I can run them as often as I want without worrying.

🔒 Before `checkout` touches a single file, it checks **every** file it's about to
change or delete. A file only counts as safe if both its staged version and its working
version match either the last commit or the version checkout is about to write. If any
file fails, checkout refuses, lists those files, and changes nothing.

🔒 An untracked file sitting where checkout wants to write is also a reason to refuse,
unless its content is exactly what checkout would write anyway.

🔒 There's no `--force` in v1. If checkout refuses, I commit my changes or undo them by
hand. Making the dangerous thing impossible beats making it easy to do carefully.

Why "or already matches the target" is in there: overwriting a file with the exact same
content loses nothing. It also makes finishing an interrupted checkout possible (see
section 7).

---

## 3. Writes Are All or Nothing

🔒 Every file written inside `.minigit/` goes through one helper in `repo.rs`:

1. Write the new content to a temporary file in the same folder.
2. Flush it and ask the OS to save it to disk (`sync_all`).
3. Rename it over the real file.

A rename within one folder is atomic on the filesystems I use. So after a crash the
real file is either the old version or the new one, never a mix.

🟡 Whether the disk truly saved the data when the OS said it did is up to the hardware.
I also sync the folder after the rename so the rename itself sticks, but how much that
helps depends on the filesystem.

Objects are a slightly easier case. They're named by their content, so if one already
exists it's already correct and doesn't get written again.

---

## 4. One Writer at a Time

🔒 Any command that changes anything (`add`, `commit`, `checkout`, `branch` create or
delete) creates `.minigit/index.lock` first, using "create only if it doesn't already
exist". If it already exists, the command stops right away with:

```
error: .minigit/index.lock exists. Another mgit command is running, or one crashed.
If you're sure nothing is running, delete .minigit/index.lock and try again.
```

🔒 The lock is held for the whole command and removed at the end, also when the command
fails with an error.

🔒 Mini Git **never** deletes a lock it didn't create, even if it looks old. Only I get to
decide that a lock is stale. Guessing wrong here is exactly how two writers end up
running at once.

Read-only commands don't take the lock. Worst case, `status` shows something that
changes a moment later, which is fine.

Git also uses its lock file as the temp file for the new index. I don't: renaming
`index.lock` to `index` would drop the lock before `checkout` gets to update HEAD. So
the new index goes through the normal safe-write helper, and the lock stays put until
the command is done.

---

## 5. Write Order: Content First, Pointers Last

Every command writes things in an order where a crash at any point leaves the repo
valid:

| Command | Order |
|---|---|
| `add` | blobs, then the index |
| `commit` | blobs and trees, then the commit, then the branch (or HEAD) |
| `checkout` | the "in progress" note, then working files, then the index, then HEAD, then remove the note |
| `branch -d` | just removes one file |

🔒 A ref is never written before the object it points at exists. So the worst a crash
can leave behind is some objects nothing points at yet. They take up a little space and
hurt nothing.

---

## 6. Catching Damaged Data

🔒 Every object is hashed again when it's read and compared to its file name. If they
don't match, Mini Git stops with "object 4a9c3e1... is corrupted" instead of using it.

🔒 The object header is checked too: a known type, and a length that matches the
content.

🔒 The index ends with a SHA-1 of everything before it. A truncated or damaged index
gets caught before anything trusts it.

🔒 A branch file or HEAD that isn't a valid hash or a valid `ref:` line is an error, not
something to guess around.

🔒 `mgit fsck` reads every object in the repo, checks every hash, and checks that every
tree and commit only points at objects that exist. On top of that, tests run real Git's
`git fsck --strict` on repos Mini Git made, as a second opinion I didn't write. (Real Git
stops at my index file, since it's not Git's format, so the tests point it at a copy of
`.minigit` without the index.)

---

## 7. Interrupted Checkouts

Checkout writes many files, so it can't be one atomic step. Here's why a crash halfway
through still doesn't lose anything:

- Before touching anything, checkout writes `.minigit/CHECKOUT_TARGET` with the target
  commit's hash.
- The safety check in section 2 already confirmed every file it's going to touch matches
  the last commit. So the old version of every one of those files is safe as a blob.
- HEAD is updated last. After a crash, HEAD still points at the old commit, which still
  has all the old files.

🔒 If `CHECKOUT_TARGET` exists when any command runs, it prints a warning first:

```
warning: a checkout to 4a9c3e1 didn't finish. Run `mgit checkout 4a9c3e1` to finish it.
```

🔒 Running that checkout again finishes the job. Files it already wrote now match the
target, so they pass the safety check. Files it hadn't reached yet still match the last
commit, so they pass too. And if I edited something in between, that file matches
neither, and checkout refuses like it normally would.

🟡 Until I finish it, the working folder is a mix of the two commits, and `status`
looks confusing. Nothing is lost, it's just untidy for a moment.

---

## 8. Paths Stay Inside the Repo

🔒 When a tree is read, every entry name gets checked. It can't be empty, can't be `.`
or `..`, can't contain `/` or a zero byte, and can't be `.minigit` or `.git`.

🔒 Before checkout writes or deletes anything, the full path is checked to still be
inside the repo folder.

🔒 Checkout won't write through a folder that's actually a symlink. Otherwise a symlink
I forgot about could send a file somewhere outside the repo.

🔒 `add` refuses paths outside the repo and paths that aren't valid UTF-8.

---

## 9. The Quick Change Check, and Where It Can Lie

`status` and `add` skip re-hashing a file if its size and modified time match what the
index remembers (see `ARCHITECTURE.md` section 6). There's one case where that lies: if a
file is edited in the same instant the index is written, it can keep the same size and
timestamp and look unchanged.

🔒 The fix, same as Git's: if a file's modified time is the same as or newer than the
index file's own modified time, don't trust the shortcut. Hash the file.

🔒 And like Git, an entry that was racy once stays untrusted. Otherwise the next `add`
of some other file would rewrite the index with a newer time and make it look safe again.
So when the index is read or written, those entries get their saved time wiped, and
they're always hashed until they're staged again.

🟡 This depends on the filesystem's timestamps being honest. If something sets a
file's time backwards on purpose, the shortcut can still be fooled.

---

## 10. Known Limits

Things I know about and chose not to handle in v1:

- **SHA-1 collisions.** It's possible to build two different files with the same SHA-1
  on purpose. Nobody is going to do that to my personal repos. Git itself moved to a
  hardened SHA-1 for this, and that's out of scope here.
- **Disks that lie.** If the hardware says data is saved when it isn't, no software can
  fully fix that.
- **Big files.** Files are read fully into memory. A huge file could run out of memory.
  That fails with an error, it doesn't corrupt anything.
- **No undo for `branch -d`.** It prints the old commit hash, and the commits stay in
  `objects/`, so `mgit checkout <hash>` and then `mgit checkout -b <name>` gets it
  back... as long as I copied that hash. No reflog to save me if I didn't.
- **No automatic cleanup.** Objects nothing points at stay forever. There's no garbage
  collection in v1.
- **Hand edits.** If I edit files inside `.minigit` myself, the checks above will catch
  most damage, but not all of it.

---

## 11. Tests That Back This Up

Each 🔒 above has at least one test. The important ones:

- **Checkout refusal:** unstaged change, staged change, and untracked file in the way.
  Each must refuse, list the right files, and leave every file byte for byte the same.
- **Interrupted checkout:** stop a checkout partway (a test-only hook makes it fail
  after N files), check that rerunning finishes it, and that a file edited in between
  makes it refuse.
- **Lock:** with `index.lock` already there, every writing command must refuse and
  change nothing.
- **Corruption:** flip one byte in an object, in the index, and in a branch file. Each
  must be caught with a clear error.
- **Bad paths:** a hand-built tree with `..`, `/`, `.minigit` and an empty name. Each
  must be rejected before anything is written.
- **Same-instant edit:** write the index, edit a file without changing its size or
  time, check that `status` still sees the change.
- **Real Git's opinion:** `git --git-dir=.minigit fsck` must pass on every repo the
  binary tests create.

---

## 12. If Something Does Go Wrong

- **"index.lock exists"** → make sure no `mgit` is running, then delete
  `.minigit/index.lock`.
- **"a checkout didn't finish"** → run the checkout command it suggests.
- **"object ... is corrupted"** → run `mgit fsck` to see how much is affected. Since the
  project also lives in real Git and on GitHub, worst case I make a fresh Mini Git repo.
  That's the nice part about this being a learning tool: the real copy is always
  somewhere else.
- **"index is damaged"** → the index is the only thing that can't be rebuilt from
  objects alone. Deleting it and running `mgit add .` brings it back, and the only thing
  lost is what was staged versus not.

---

*Thanks for reading this far :)*

***Dany Aurenche Iteriteka***
