use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "mgit",
    version,
    about = "Mini Git: a small Git, built to learn how Git works"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Create a new .minigit folder here
    Init,
    /// Stage files, folders, or `.` for everything
    Add {
        #[arg(required = true)]
        paths: Vec<String>,
    },
    /// Save what's staged as a new commit
    Commit {
        #[arg(short, long)]
        message: String,
    },
    /// Show history, newest first
    Log {
        /// One line per commit
        #[arg(long)]
        oneline: bool,
        /// Start from this branch or commit instead of HEAD
        start: Option<String>,
    },
    /// Show staged, changed and untracked files
    Status,
    /// Show line changes (working folder vs staged)
    Diff {
        /// Compare staged vs last commit instead
        #[arg(long)]
        staged: bool,
    },
    /// List branches, create one, or delete one with -d
    Branch {
        name: Option<String>,
        #[arg(
            short = 'd',
            long = "delete",
            value_name = "NAME",
            conflicts_with = "name"
        )]
        delete: Option<String>,
    },
    /// Switch to a branch or a commit
    Checkout {
        #[arg(required_unless_present = "new_branch")]
        target: Option<String>,
        /// Create a new branch and switch to it
        #[arg(short = 'b', value_name = "NAME")]
        new_branch: Option<String>,
    },
    /// Print the hash a file would get
    HashObject {
        file: String,
        /// Also store it as a blob
        #[arg(short)]
        w: bool,
    },
    /// Print what's inside an object
    CatFile { hash: String },
    /// Check every object in the repo
    Fsck,
}
