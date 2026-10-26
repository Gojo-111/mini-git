//! Finding the repo, safe writes, the lock file, and walking the working folder.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::index::IndexEntry;
use crate::objects::{Mode, ObjectId, Store, blob};
use crate::{Error, Result};

pub const REPO_DIR: &str = ".minigit";

/// Folders at the repo root that are never looked at.
pub const SKIPPED: [&str; 3] = [REPO_DIR, ".git", "target"];

pub struct Repo {
    /// The working folder, the one holding `.minigit`.
    pub root: PathBuf,
    /// The `.minigit` folder itself.
    pub dir: PathBuf,
}

impl Repo {
    /// Walks up from `start` until it finds a `.minigit` folder.
    pub fn discover(start: &Path) -> Result<Repo> {
        let start = start.canonicalize()?;
        for folder in start.ancestors() {
            let dir = folder.join(REPO_DIR);
            if dir.is_dir() {
                return Ok(Repo {
                    root: folder.to_path_buf(),
                    dir,
                });
            }
        }
        Err(Error::NotARepo)
    }

    pub fn open(root: &Path) -> Result<Repo> {
        let root = root.canonicalize()?;
        let dir = root.join(REPO_DIR);
        if !dir.is_dir() {
            return Err(Error::NotARepo);
        }
        Ok(Repo { root, dir })
    }

    pub fn store(&self) -> Store {
        Store::new(self.dir.join("objects"))
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.dir.join(rel)
    }

    pub fn lock(&self) -> Result<Lock> {
        Lock::acquire(&self.path("index.lock"))
    }

    /// The target of a checkout that crashed or got interrupted, if any.
    pub fn unfinished_checkout(&self) -> Option<String> {
        let text = fs::read_to_string(self.path("CHECKOUT_TARGET")).ok()?;
        let mut lines = text.lines();
        let hash = lines.next()?.to_string();
        Some(lines.next().map(str::to_string).unwrap_or(hash))
    }

    /// Turns a path the user typed (relative to `cwd`) into a repo-relative one,
    /// like `src/main.rs`. An empty string means the repo root.
    pub fn relative_path(&self, cwd: &Path, input: &str) -> Result<String> {
        let joined = cwd.join(input);
        let normal = normalize(&joined);
        let rel = normal
            .strip_prefix(&self.root)
            .map_err(|_| Error::BadPath(input.into(), "outside the repo".into()))?;
        let mut parts = Vec::new();
        for c in rel.components() {
            let s = c
                .as_os_str()
                .to_str()
                .ok_or_else(|| Error::BadPath(input.into(), "not valid UTF-8".into()))?;
            parts.push(s);
        }
        Ok(parts.join("/"))
    }
}

/// Resolves `.` and `..` without touching the disk, so deleted files still work.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// Creates a new repo in `root`. Returns false if one is already there.
pub fn init(root: &Path) -> Result<bool> {
    let dir = root.join(REPO_DIR);
    if dir.exists() {
        return Ok(false);
    }
    fs::create_dir_all(dir.join("objects"))?;
    fs::create_dir_all(dir.join("refs").join("heads"))?;
    write_atomic(&dir.join("HEAD"), b"ref: refs/heads/Dmain\n")?;
    write_atomic(&dir.join("config"), b"[user]\n    name =\n    email =\n")?;
    Ok(true)
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// The one way anything inside `.minigit` gets written: temp file in the same
/// folder, sync it, rename it over the real one. A crash leaves the old file or
/// the new one, never half of each.
pub fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let folder = path.parent().unwrap_or(Path::new("."));
    let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = folder.join(format!(".tmp-{}-{n}", std::process::id()));

    let result = (|| -> io::Result<()> {
        let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        fs::rename(&tmp, path)?;
        // Best effort: sync the folder so the rename itself sticks.
        if let Ok(d) = File::open(folder) {
            let _ = d.sync_all();
        }
        Ok(())
    })();

    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    Ok(result?)
}

/// `.minigit/index.lock`, held for the whole of any command that changes things.
pub struct Lock {
    path: PathBuf,
}

impl Lock {
    fn acquire(path: &Path) -> Result<Lock> {
        match OpenOptions::new().write(true).create_new(true).open(path) {
            Ok(_) => Ok(Lock {
                path: path.to_path_buf(),
            }),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(Error::IndexLocked),
            Err(e) => Err(e.into()),
        }
    }
}

impl Drop for Lock {
    // We only ever get here for a lock we created ourselves.
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// One regular file found in the working folder.
#[derive(Debug, Clone)]
pub struct WorkFile {
    pub path: String,
    pub meta: fs::Metadata,
}

impl WorkFile {
    pub fn mode(&self) -> Mode {
        Mode::from_permissions(self.meta.mode())
    }
}

/// Is this repo-relative path in one of the always-skipped root folders?
pub fn is_skipped(rel: &str) -> bool {
    let first = rel.split('/').next().unwrap_or("");
    SKIPPED.contains(&first)
}

/// Walks the working folder under `rel` (empty for everything). Symlinks are
/// skipped with a warning, non-UTF-8 names are refused.
pub fn walk(repo: &Repo, rel: &str, warnings: &mut Vec<String>) -> Result<Vec<WorkFile>> {
    let mut files = Vec::new();
    if is_skipped(rel) {
        return Ok(files);
    }
    let abs = if rel.is_empty() {
        repo.root.clone()
    } else {
        repo.root.join(rel)
    };
    let meta = match fs::symlink_metadata(&abs) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(files),
        Err(e) => return Err(e.into()),
    };
    walk_inner(&abs, rel, meta, &mut files, warnings)?;
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

fn walk_inner(
    abs: &Path,
    rel: &str,
    meta: fs::Metadata,
    files: &mut Vec<WorkFile>,
    warnings: &mut Vec<String>,
) -> Result<()> {
    let ft = meta.file_type();
    if ft.is_symlink() {
        warnings.push(format!(
            "skipping symlink '{rel}', mgit doesn't support symlinks"
        ));
    } else if ft.is_file() {
        files.push(WorkFile {
            path: rel.to_string(),
            meta,
        });
    } else if ft.is_dir() {
        for entry in fs::read_dir(abs)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_str().ok_or_else(|| {
                Error::BadPath(entry.path().display().to_string(), "not valid UTF-8".into())
            })?;
            let child = if rel.is_empty() {
                name.to_string()
            } else {
                format!("{rel}/{name}")
            };
            if is_skipped(&child) {
                continue;
            }
            let m = fs::symlink_metadata(entry.path())?;
            walk_inner(&entry.path(), &child, m, files, warnings)?;
        }
    }
    Ok(())
}

/// What a working file's blob hash is. Uses the quick size + time check when the
/// index entry allows it, otherwise reads and hashes the file.
pub fn working_id(
    repo: &Repo,
    file: &WorkFile,
    entry: Option<&IndexEntry>,
    index_mtime: Option<(i64, u32)>,
) -> Result<ObjectId> {
    if let Some(e) = entry
        && e.stat_matches(&file.meta, index_mtime)
    {
        return Ok(e.id);
    }
    let content = fs::read(repo.root.join(&file.path))?;
    Ok(blob::blob_id(&content))
}

/// Sets the executable bit to match the mode.
pub fn set_mode(path: &Path, mode: Mode) -> Result<()> {
    let bits = if mode == Mode::Exec { 0o755 } else { 0o644 };
    fs::set_permissions(path, fs::Permissions::from_mode(bits))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_handles_dots() {
        assert_eq!(
            normalize(Path::new("/a/b/../c/./d")),
            PathBuf::from("/a/c/d")
        );
    }

    #[test]
    fn skipped_folders() {
        assert!(is_skipped(".minigit/HEAD"));
        assert!(is_skipped("target"));
        assert!(!is_skipped("src/target"));
        assert!(!is_skipped("targets"));
    }

    #[test]
    fn lock_refuses_second_writer_and_cleans_up() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("index.lock");
        let first = Lock::acquire(&path).unwrap();
        assert!(matches!(Lock::acquire(&path), Err(Error::IndexLocked)));
        drop(first);
        assert!(!path.exists());
    }

    #[test]
    fn lock_never_removes_someone_elses() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("index.lock");
        fs::write(&path, "").unwrap();
        assert!(Lock::acquire(&path).is_err());
        assert!(path.exists());
    }

    #[test]
    fn atomic_write_replaces_and_leaves_no_temp() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        write_atomic(&path, b"one").unwrap();
        write_atomic(&path, b"two").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
