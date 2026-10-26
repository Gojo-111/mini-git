use std::io;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not a mgit repo (or any parent folder). Run `mgit init` to make one")]
    NotARepo,

    #[error("object {0} not found")]
    ObjectNotFound(String),

    #[error("object {0} is corrupted. Run `mgit fsck` to see how much is affected")]
    Corrupted(String),

    #[error("short hash {0} matches more than one object, use more characters")]
    AmbiguousHash(String),

    #[error("{0} is not a valid hash (use at least 4 hex characters)")]
    BadHash(String),

    #[error("unknown branch or commit '{0}'")]
    UnknownRevision(String),

    #[error(
        ".minigit/index.lock exists. Another mgit command is running, or one crashed.\n\
         If you're sure nothing is running, delete .minigit/index.lock and try again."
    )]
    IndexLocked,

    #[error("the index is damaged ({0}). Delete .minigit/index and run `mgit add .` to rebuild it")]
    IndexDamaged(String),

    #[error("{0} is damaged: {1}")]
    BadRef(String, String),

    #[error(
        "checkout would overwrite changes that aren't committed:\n{}\n\
         Commit them or undo them, then try again.",
        .0.iter().map(|p| format!("    {p}")).collect::<Vec<_>>().join("\n")
    )]
    WouldOverwrite(Vec<String>),

    #[error("nothing to commit, stage changes with `mgit add` first")]
    NothingToCommit,

    #[error(
        "no author set. Add `name` and `email` under [user] in .minigit/config, \
         or set MGIT_AUTHOR_NAME and MGIT_AUTHOR_EMAIL"
    )]
    NoAuthor,

    #[error("no commits yet, make one with `mgit commit` first")]
    NoCommits,

    #[error("bad path '{0}': {1}")]
    BadPath(String, String),

    #[error("pathspec '{0}' did not match any files")]
    PathNotFound(String),

    #[error(
        "'{0}' is not a valid branch name. Use letters, digits, '.', '_' and '-', \
         don't start with '-' or '.', no '..', and don't end in '.lock'"
    )]
    BadBranchName(String),

    #[error("branch '{0}' already exists")]
    BranchExists(String),

    #[error("branch '{0}' not found")]
    BranchNotFound(String),

    #[error("can't delete branch '{0}' because it's the current branch. Switch away first")]
    DeleteCurrentBranch(String),

    #[error("{0} is a {1}, not a {2}")]
    WrongKind(String, String, String),

    #[error("fsck found {0} problem(s)")]
    FsckFailed(usize),

    #[error("{0}")]
    Other(String),

    #[error(transparent)]
    Io(#[from] io::Error),
}
