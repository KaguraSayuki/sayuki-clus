//! `sayukiclus dev`: commands that jobs do not need (docs/v1-overhaul.zh.md,
//! section 8.1), kept out of the help and the user documentation.
//!
//! `wrapup` is what a step's wrap-up job runs, `migrate` turns a standard 0.4
//! project into a job once (`commands::migrate`), `bundle` packs a job for the
//! group's maintainer (`job::bundle`; the manual, the maintainer guide, and the
//! skill name it, because a member is told to send one), `build-info` says
//! whether this build carries the pages' two wasm modules, which the release
//! smoke test requires, `workbench` writes the `workbench.html` each release publishes,
//! `reference` writes `docs/command-reference.md` from the help (`cli::reference`),
//! and `evidence` prints what the job model reads from one program log
//! (`job::evidence_report`), for checking a new program version such as ORCA 7.
//! The others are the 0.4 single-task
//! commands, each still on its hand-written parser and the 0.4 `run`, `sample`,
//! and `config` modules: per-frame runs of any backend, CREST or ASE sampling,
//! `workflow` pipelines from a `sayuki.toml`, offline `inspect`, backend `doctor`
//! checks, and the `run-worker` and `run-pool` entries their scheduler scripts
//! call. The job model must not depend on any of them, and none is a 1.x
//! compatibility promise; they stay until the job model's program adapters cover
//! what group members still use them for.

use crate::cli::app::DevCommand;
use crate::cli::commands::doctor::cmd_doctor;
use crate::cli::commands::job::cmd_wrapup;
use crate::cli::commands::migrate::cmd_migrate;
use crate::cli::commands::run::cmd_run;
use crate::cli::commands::sample::cmd_sample;
use crate::cli::commands::utility::{cmd_inspect, cmd_run_pool, cmd_run_worker};
use crate::cli::commands::workflow::cmd_workflow;
use crate::cli::reference::command_reference;
use sayuki_core::evidence::{parse_program, parse_task};
use sayuki_core::{Result, SayukiError};
use sayuki_engine::coordinates::read_coordinate_frames;
use sayuki_engine::job::bundle::bundle;
use sayuki_engine::job::evidence_report::evidence_report;
use sayuki_engine::safe_write::atomic_write;
use sayuki_web::page_wasm::PageWasm;
use sayuki_web::workbench_html;
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) fn cmd_dev(command: DevCommand) -> Result<()> {
    match command {
        DevCommand::Wrapup { job, batch } => cmd_wrapup(job, &batch),
        DevCommand::Migrate {
            dir,
            dry_run,
            force,
        } => cmd_migrate(dir, dry_run, force),
        DevCommand::Run(rest) => cmd_run(&rest.args),
        DevCommand::Sample(rest) => cmd_sample(&rest.args),
        DevCommand::Workflow(rest) => cmd_workflow(&rest.args),
        DevCommand::Inspect(rest) => cmd_inspect(&rest.args),
        DevCommand::Doctor(rest) => cmd_doctor(&rest.args),
        DevCommand::RunWorker(rest) => cmd_run_worker(&rest.args),
        DevCommand::RunPool(rest) => cmd_run_pool(&rest.args),
        DevCommand::Bundle { job, output } => cmd_bundle(job, output.as_deref()),
        DevCommand::BuildInfo => {
            cmd_build_info();
            Ok(())
        }
        DevCommand::Evidence {
            log,
            program,
            task,
            multiplicity,
            input,
            json,
        } => cmd_evidence(&log, &program, &task, multiplicity, input.as_deref(), json),
        DevCommand::Workbench { output } => cmd_workbench(&output),
        DevCommand::Reference { output } => cmd_reference(output.as_deref()),
    }
}

// A log is read as bytes and decoded leniently, as the job model reads a
// calculation's log (`executor::read_log`): program output is not a file a person
// edits, and a stray byte must not hide the lines around it.
fn cmd_evidence(
    log: &Path,
    program: &str,
    task: &str,
    multiplicity: i32,
    input: Option<&Path>,
    json: bool,
) -> Result<()> {
    let program = parse_program(program)?;
    let task = parse_task(task)?;
    let bytes = fs::read(log)
        .map_err(|error| SayukiError::new(format!("cannot read {}: {error}", log.display())))?;
    let text = String::from_utf8_lossy(&bytes);
    let reference = match input {
        Some(path) => Some(
            read_coordinate_frames(path)?
                .into_iter()
                .next()
                .ok_or_else(|| SayukiError::new(format!("{} has no structure", path.display())))?
                .atoms,
        ),
        None => None,
    };
    let report = evidence_report(program, task, &text, multiplicity, reference.as_deref())?;
    if json {
        println!("{}", report.to_json()?);
    } else {
        println!("log: {}", log.display());
        print!("{report}");
    }
    Ok(())
}

// The size is shown in MB with one decimal, which is what a person checks
// against a mail or chat program's limit.
fn cmd_bundle(job: Option<PathBuf>, output: Option<&Path>) -> Result<()> {
    let dir = job.unwrap_or_else(|| PathBuf::from("."));
    let bundled = bundle(&dir, output)?;
    println!(
        "Wrote {} ({} files, {:.1} MB).",
        bundled.path.display(),
        bundled.files,
        bundled.bytes as f64 / 1_048_576.0
    );
    if !bundled.notes.is_empty() {
        println!(
            "{} part{} left out or cut; README.txt in it lists them.",
            bundled.notes.len(),
            if bundled.notes.len() == 1 {
                " was"
            } else {
                "s were"
            }
        );
    }
    println!(
        "It holds this job's settings, state, and the logs of its held structures, with your paths, user name, and site settings: send it to your group's maintainer, not to a public page."
    );
    Ok(())
}

// The release workflow writes the page with the binary it built, so the page and
// its module are always that release's. A build without the module would write
// a page that opens nothing, so it refuses instead.
fn cmd_workbench(output: &Path) -> Result<()> {
    if !PageWasm::Workbench.available() {
        return Err(SayukiError::new(
            "this build carries no workbench module, so workbench.html could open nothing; build it with scripts/build-wasm.sh before cargo build",
        ));
    }
    atomic_write(output, workbench_html().as_bytes())?;
    println!(
        "Wrote {}; open it in a browser, where it works offline.",
        output.display()
    );
    Ok(())
}

// `docs/command-reference.md` is this output; tests/cli_help.rs compares the two.
fn cmd_reference(output: Option<&Path>) -> Result<()> {
    let page = command_reference();
    match output {
        Some(output) => {
            atomic_write(output, page.as_bytes())?;
            println!("Wrote {}.", output.display());
        }
        None => print!("{page}"),
    }
    Ok(())
}

// The first line matches `--version`; the next two are what
// `scripts/smoke-release.sh` looks for when SAYUKICLUS_REQUIRE_WASM=1: a byte
// count after each module's name, or `none`.
fn cmd_build_info() {
    println!("sayukiclus {}", env!("CARGO_PKG_VERSION"));
    for (module, name, use_) in [
        (
            PageWasm::Report,
            "report module",
            "report.html selects again in the browser",
        ),
        (
            PageWasm::Workbench,
            "workbench module",
            "dev workbench writes workbench.html",
        ),
    ] {
        if module.available() {
            println!("{name}: {} bytes; {use_}", module.bytes().len());
        } else {
            println!("{name}: none; build it with scripts/build-wasm.sh before cargo build");
        }
    }
}
