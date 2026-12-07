//! The `sayukiclus` binary: parses the command line with clap (`cli::app`), runs
//! the command, and turns its result into the exit code. Errors are printed as
//! one `sayukiclus: ...` line on stderr whose end says what to do next.

mod cli;

use crate::cli::app::{retired, Cli, Command};
use crate::cli::commands::dev::cmd_dev;
use crate::cli::commands::generate::cmd_generate;
use crate::cli::commands::isostat::cmd_isostat;
use crate::cli::commands::job::{
    cmd_accept, cmd_check, cmd_drop, cmd_go, cmd_interim_job, cmd_new, cmd_results, cmd_retry,
    cmd_status, cmd_stop,
};
use crate::cli::commands::site::cmd_site;
use crate::cli::commands::thermo::cmd_thermo;
use crate::cli::menu::run_menu;
use clap::{CommandFactory, Parser};
use sayuki_core::{Result, SayukiError};
use std::io::IsTerminal;

/// Exit code for a command that could not do what it was asked. clap exits with
/// 2 for a command line it cannot parse; both are part of the 1.x contract.
const EXIT_FAILED: i32 = 1;

fn run(cli: Cli) -> Result<()> {
    let Some(command) = cli.command else {
        // Bare `sayukiclus` is the menu at a terminal. Piped or captured, as in a
        // script or an agent's shell, nobody can answer it, so it prints the help.
        if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
            return run_menu();
        }
        Cli::command().print_help()?;
        println!();
        return Ok(());
    };
    match command {
        Command::New(args) => cmd_new(args),
        Command::Go(args) => cmd_go(args),
        Command::Status(args) => cmd_status(args),
        Command::Results(args) => cmd_results(args),
        Command::Retry(args) => cmd_retry(args),
        Command::Accept(args) => cmd_accept(args),
        Command::Drop(args) => cmd_drop(args),
        Command::Stop(args) => cmd_stop(args),
        Command::Check(args) => cmd_check(args),
        Command::Site(command) => cmd_site(command),
        Command::Isostat(rest) => cmd_isostat(&rest.args),
        Command::Gen(rest) => cmd_generate(&rest.args),
        Command::Thermo(rest) => cmd_thermo(&rest.args),
        Command::Dev(command) => cmd_dev(command),
        Command::Job(rest) => cmd_interim_job(&rest.args),
        Command::Menu => run_menu(),
    }
}

fn main() {
    let first = std::env::args().nth(1);
    if let Some(message) = first.as_deref().and_then(retired) {
        eprintln!("sayukiclus: {message}");
        std::process::exit(EXIT_FAILED);
    }
    if let Err(error) = run(Cli::parse()).map_err(|error: SayukiError| error) {
        eprintln!("sayukiclus: {error}");
        std::process::exit(EXIT_FAILED);
    }
}
