//! The only place that knows about the terminal: parse args, run one command,
//! print errors, pick the exit code.

mod cli;

use std::io::{self, IsTerminal};
use std::process::ExitCode;

use clap::Parser;

use cli::{Cli, Command};
use mini_git::commands;
use mini_git::repo::Repo;
use mini_git::{Output, YELLOW};

fn main() -> ExitCode {
    let cli = Cli::parse();
    let color = io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    let (stdout, stderr) = (io::stdout(), io::stderr());
    let (mut o, mut e) = (stdout.lock(), stderr.lock());
    let mut out = Output {
        out: &mut o,
        err: &mut e,
        color,
    };

    match run(cli.command, &mut out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            let _ = writeln!(out.err, "error: {err:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(command: Command, out: &mut Output) -> anyhow::Result<()> {
    let cwd = std::env::current_dir()?;
    if let Command::Init = command {
        return Ok(commands::init::run(&cwd, out)?);
    }

    let repo = Repo::discover(&cwd)?;
    if let Some(target) = repo.unfinished_checkout() {
        let warning = out.paint(YELLOW, "warning:");
        writeln!(
            out.err,
            "{warning} a checkout to {target} didn't finish. Run `mgit checkout {target}` to finish it."
        )?;
    }

    match command {
        Command::Init => unreachable!("handled above"),
        Command::Add { paths } => commands::add::run(&repo, &cwd, &paths, out)?,
        Command::Commit { message } => commands::commit::run(&repo, &message, out)?,
        Command::Log { oneline, start } => {
            commands::log::run(&repo, oneline, start.as_deref(), out)?
        }
        Command::Status => commands::status::run(&repo, out)?,
        Command::Diff { staged } => commands::diff::run(&repo, staged, out)?,
        Command::Branch { name, delete } => {
            commands::branch::run(&repo, name.as_deref(), delete.as_deref(), out)?
        }
        Command::Checkout { target, new_branch } => {
            commands::checkout::run(&repo, target.as_deref(), new_branch.as_deref(), out)?
        }
        Command::HashObject { file, w } => commands::hash_object::run(&repo, &cwd, &file, w, out)?,
        Command::CatFile { hash } => commands::cat_file::run(&repo, &hash, out)?,
        Command::Fsck => commands::fsck::run(&repo, out)?,
    }
    Ok(())
}
