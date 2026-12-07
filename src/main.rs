mod cli;

use crate::cli::commands::doctor::cmd_doctor;
use crate::cli::commands::generate::cmd_generate;
use crate::cli::commands::isostat::cmd_isostat;
use crate::cli::commands::job::{cmd_job, cmd_site};
use crate::cli::commands::production::{
    cmd_archive, cmd_check, cmd_clean, cmd_collect, cmd_failed, cmd_final, cmd_go, cmd_log,
    cmd_new, cmd_plan, cmd_retry, cmd_status, cmd_stop, cmd_submit,
};
use crate::cli::commands::run::cmd_run;
use crate::cli::commands::sample::cmd_sample;
use crate::cli::commands::stage::cmd_stage;
use crate::cli::commands::thermo::cmd_thermo;
use crate::cli::commands::utility::{cmd_inspect, cmd_run_pool, cmd_run_worker};
use crate::cli::commands::workflow::cmd_workflow;
use crate::cli::commands::writers::{cmd_init, cmd_project, cmd_recipe, cmd_script};
use crate::cli::help::{print_help, print_version};
use crate::cli::menu::cmd_menu;
use sayuki_core::{Result, SayukiError};
use std::env;
use std::io::{self, IsTerminal};

fn run() -> Result<()> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    // Bare `sayukiclus` at a terminal is the guided menu. Anything piped or captured
    // keeps getting the help text, which wrappers and tests have always received.
    if args.is_empty() && io::stdin().is_terminal() && io::stdout().is_terminal() {
        return cmd_menu(&[]);
    }
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        print_help();
        return Ok(());
    }
    if matches!(args[0].as_str(), "-V" | "--version" | "version") {
        print_version();
        return Ok(());
    }
    match args[0].as_str() {
        "menu" => cmd_menu(&args[1..]),
        "project" => cmd_project(&args[1..]),
        "stage" => cmd_stage(&args[1..]),
        "new" => cmd_new(&args[1..]),
        "check" => cmd_check(&args[1..]),
        "plan" => cmd_plan(&args[1..]),
        "go" => cmd_go(&args[1..]),
        "submit" => cmd_submit(&args[1..]),
        "collect" => cmd_collect(&args[1..]),
        "status" => cmd_status(&args[1..]),
        "failed" | "failures" => cmd_failed(&args[1..]),
        "log" | "logs" => cmd_log(&args[1..]),
        "stop" | "cancel" => cmd_stop(&args[1..]),
        "retry" => cmd_retry(&args[1..]),
        "clean" | "cleanup" => cmd_clean(&args[1..]),
        "archive" => cmd_archive(&args[1..]),
        "final" => cmd_final(&args[1..]),
        "init" => cmd_init(&args[1..]),
        "recipe" => cmd_recipe(&args[1..]),
        "script" => cmd_script(&args[1..]),
        "generate" | "gen" | "seed" => cmd_generate(&args[1..]),
        "isostat" => cmd_isostat(&args[1..]),
        // The 1.0 job model, before M4 moves its actions to the top level.
        "job" => cmd_job(&args[1..]),
        "site" => cmd_site(&args[1..]),
        "thermo" | "shermo" => cmd_thermo(&args[1..]),
        "run" => cmd_run(&args[1..]),
        "sample" => cmd_sample(&args[1..]),
        "workflow" => cmd_workflow(&args[1..]),
        "inspect" => cmd_inspect(&args[1..]),
        "doctor" => cmd_doctor(&args[1..]),
        "run-worker" => cmd_run_worker(&args[1..]),
        "run-pool" => cmd_run_pool(&args[1..]),
        other => Err(SayukiError::new(format!("unknown command: {}", other))),
    }
}

fn main() {
    if let Err(err) = run() {
        eprintln!("sayukiclus: {}", err);
        std::process::exit(1);
    }
}
