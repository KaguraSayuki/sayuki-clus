//! The job commands of 1.0 (docs/v1-overhaul.zh.md, section 8.1): `new`, `go`,
//! `status`, `results`, `retry`, `accept`, `drop`, `stop`, `check`, and the
//! wrap-up entry `dev wrapup`.
//!
//! Every action calls `sayuki_engine::job`; this module only finds the job
//! directories, prints what the engine returns, and turns a refusal into an exit
//! code. Which directory a command means follows one rule: a command for many
//! jobs (`go`, `status`) takes them as arguments, and with none it takes this
//! directory when it is a job, else every subdirectory that is one, so a person
//! who made several jobs with `new` runs them all from the folder above. A
//! command for one job takes it as its argument, or `--job` where the arguments
//! are structure IDs, and defaults to this directory. `status` prints one job in
//! full and several as one table (`StatusTable`), which the menu shows too.

use crate::cli::app::{AcceptArgs, DropArgs, JobArg, JobsArgs, NewArgs, RetryArgs};
use crate::cli::input_resolver::coordinate_inputs_in;
use sayuki_core::{Result, SayukiError};
use sayuki_engine::job::check::check_job;
use sayuki_engine::job::executor::{go, stop, wrapup, GoOutcome};
use sayuki_engine::job::migrate::PROJECT_FILE as PROJECT_FILE_04;
use sayuki_engine::job::report::{status, status_row};
use sayuki_engine::job::results::rebuild;
use sayuki_engine::job::review::{accept, drop_structures, retry, RetryRequest};
use sayuki_engine::job::spec::Preset;
use sayuki_engine::job::{create_job, Job, NewJob, JOB_FILE};
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) fn cmd_new(args: NewArgs) -> Result<()> {
    let preset = if args.quick {
        Preset::Quick
    } else {
        match args.preset.as_str() {
            "quick" => Preset::Quick,
            "standard" => Preset::Standard,
            other => {
                return Err(SayukiError::new(format!(
                    "--preset {other}: use quick or standard; for another route, edit job.toml after `new`"
                )))
            }
        }
    };
    if args.structures.is_empty() {
        return list_structures();
    }
    if args.output.is_some() && args.structures.len() > 1 {
        return Err(SayukiError::new(
            "--output names one job directory, so give one structure file with it; without it each job is named after its file",
        ));
    }
    let make = |structure: &PathBuf| {
        create_job(&NewJob {
            structure: structure.clone(),
            dir: args.output.clone(),
            preset,
            charge: args.charge,
            multiplicity: args.multiplicity,
            solvent: args.solvent.clone(),
            force: args.force,
        })
    };
    let mut made = Vec::new();
    let mut failed = 0usize;
    for structure in &args.structures {
        let job = match make(structure) {
            Ok(job) => job,
            // One file: its error is the command's.
            Err(error) if args.structures.len() == 1 => return Err(error),
            Err(error) => {
                failed += 1;
                eprintln!("sayukiclus: {}: {error}", structure.display());
                continue;
            }
        };
        println!("Created {}", job.dir.join(JOB_FILE).display());
        println!("Route: {}", route(&job));
        made.push(job.dir);
    }
    match made.as_slice() {
        [] => {}
        [one] => println!("Next: cd {} && sayukiclus go", one.display()),
        _ => println!(
            "Next: `sayukiclus go` here runs the first step of each job, and `sayukiclus status` follows them."
        ),
    }
    many_failed(
        failed,
        args.structures.len(),
        "structure files could not be made into jobs",
    )
}

fn route(job: &Job) -> String {
    job.spec
        .steps
        .iter()
        .map(|step| {
            format!(
                "{} ({} {})",
                step.name,
                step.program.name(),
                step.task.name()
            )
        })
        .collect::<Vec<_>>()
        .join(" -> ")
}

// `new` with no files: the structure files here, so the next command is a copy
// away. A file that looked like a structure but could not be read is named too.
fn list_structures() -> Result<()> {
    let scan = coordinate_inputs_in(Path::new("."))?;
    if scan.candidates.is_empty() && scan.unreadable.is_empty() {
        return Err(SayukiError::new(
            "no structure file (.xyz, .gjf, .inp) here; name one: sayukiclus new molecule.gjf",
        ));
    }
    if !scan.candidates.is_empty() {
        println!("Structure files here:");
        for candidate in &scan.candidates {
            let mut facts = vec![format!("{} atoms", candidate.atom_count)];
            if candidate.frame_count > 1 {
                facts.push(format!("{} structures", candidate.frame_count));
            }
            if let Some(charge) = candidate.charge {
                facts.push(format!("charge {charge}"));
            }
            if let Some(multiplicity) = candidate.multiplicity {
                facts.push(format!("multiplicity {multiplicity}"));
            }
            println!(
                "  {}  {}",
                candidate.display_path.display(),
                facts.join(", ")
            );
        }
    }
    for (file, reason) in &scan.unreadable {
        println!("  {file}  not readable: {reason}");
    }
    println!("Make a job from each with `sayukiclus new <file>...`.");
    Ok(())
}

pub(crate) fn cmd_go(args: JobsArgs) -> Result<()> {
    each_job(args.jobs, "jobs could not go on", go_report)
}

/// What `go` prints for one job.
pub(crate) fn go_report(job: &Job) -> Result<String> {
    match go(job)? {
        GoOutcome::Ran { report } => Ok(report),
        GoOutcome::Finished => Ok(format!(
            "Every step of {} has run; see `sayukiclus status`.",
            job.name
        )),
    }
}

/// `status`: one job in full, several as one table (section 7.6).
pub(crate) fn cmd_status(args: JobsArgs) -> Result<()> {
    let dirs = job_dirs(args.jobs)?;
    if let [dir] = dirs.as_slice() {
        println!("{}", status(&load_job(Some(dir.clone()))?)?);
        return Ok(());
    }
    let table = StatusTable::read(&dirs);
    println!("{}", table.text());
    println!("One job in full: sayukiclus status <job>");
    many_failed(table.failed, dirs.len(), "jobs could not be read")
}

/// The rows of the status table and the lines that follow it: errors, and batches
/// `status` wrapped up on the way. A job that cannot be read keeps its row, so the
/// table still lists every job. The job one is in (`.`) is named by its directory.
pub(crate) struct StatusTable {
    pub(crate) rows: Vec<[String; 4]>,
    pub(crate) after: Vec<String>,
    pub(crate) failed: usize,
}

impl StatusTable {
    pub(crate) fn read(dirs: &[PathBuf]) -> Self {
        let mut table = Self {
            rows: Vec::new(),
            after: Vec::new(),
            failed: 0,
        };
        for dir in dirs {
            let shown = dir.display().to_string();
            match load_job(Some(dir.clone())).and_then(|job| {
                let row = status_row(&job, &shown)?;
                Ok((job.name, row))
            }) {
                Ok((name, row)) => {
                    let label = if shown == "." { name } else { shown };
                    if let Some(note) = row.note {
                        table.after.push(format!("{label}: {note}"));
                    }
                    table.rows.push([label, row.step, row.result, row.next]);
                }
                Err(error) => {
                    table.failed += 1;
                    table.after.push(format!("sayukiclus: {shown}: {error}"));
                    table.rows.push([
                        shown.clone(),
                        "?".to_string(),
                        "cannot be read".to_string(),
                        format!("you: sayukiclus status {shown}"),
                    ]);
                }
            }
        }
        table
    }

    pub(crate) fn text(&self) -> String {
        let mut rows = vec![["JOB", "STEP", "RESULT", "NEXT"].map(String::from)];
        rows.extend(self.rows.iter().cloned());
        let mut lines = table(&rows);
        lines.extend(self.after.iter().cloned());
        lines.join("\n")
    }
}

// Columns padded to their widest cell, two spaces apart; the last is not padded,
// so no line ends in spaces.
fn table<const N: usize>(rows: &[[String; N]]) -> Vec<String> {
    let mut widths = [0usize; N];
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }
    rows.iter()
        .map(|row| {
            let mut line = String::new();
            for (index, cell) in row.iter().enumerate() {
                if index + 1 == N {
                    line.push_str(cell);
                } else {
                    line.push_str(cell);
                    line.push_str(&" ".repeat(widths[index] - cell.chars().count() + 2));
                }
            }
            line
        })
        .collect()
}

pub(crate) fn cmd_results(args: JobArg) -> Result<()> {
    println!("{}", rebuild(&load_job(args.job)?)?);
    Ok(())
}

pub(crate) fn cmd_stop(args: JobArg) -> Result<()> {
    println!("{}", stop(&load_job(args.job)?)?);
    Ok(())
}

pub(crate) fn cmd_check(args: JobArg) -> Result<()> {
    let job = load_job(args.job)?;
    let report = check_job(&job, 0..job.spec.steps.len());
    println!("{}", report.text(false));
    match report.failures() {
        0 => Ok(()),
        count => Err(SayukiError::new(format!(
            "{count} check{} failed; fix {}, then run `sayukiclus check` again",
            if count == 1 { "" } else { "s" },
            if count == 1 { "it" } else { "them" }
        ))),
    }
}

pub(crate) fn cmd_retry(args: RetryArgs) -> Result<()> {
    let request = RetryRequest {
        ids: args.ids,
        all_unconverged: args.all_unconverged,
        all_failed: args.all_failed,
        from_input: args.from_input,
        prepare_only: args.prepare,
    };
    println!("{}", retry(&load_job(args.job)?, &request)?);
    Ok(())
}

pub(crate) fn cmd_accept(args: AcceptArgs) -> Result<()> {
    println!(
        "{}",
        accept(
            &load_job(args.job)?,
            &args.ids,
            args.reason.as_deref().unwrap_or("")
        )?
    );
    Ok(())
}

pub(crate) fn cmd_drop(args: DropArgs) -> Result<()> {
    println!(
        "{}",
        drop_structures(&load_job(args.job)?, &args.ids, args.reason.as_deref())?
    );
    Ok(())
}

/// `dev wrapup`, which the wrap-up job a step submits runs (`job::scheduler`).
pub(crate) fn cmd_wrapup(job: Option<PathBuf>, batch: &str) -> Result<()> {
    println!("{}", wrapup(&load_job(job)?, batch)?);
    Ok(())
}

/// The hidden `job` command. Wrap-up jobs submitted by a binary from milestones
/// M2 and M3 run `sayukiclus job wrapup <dir> --batch <id>`; they keep working
/// after an upgrade. Everything else `job` did is a top-level command now.
pub(crate) fn cmd_interim_job(args: &[String]) -> Result<()> {
    if args.first().map(String::as_str) == Some("wrapup") {
        let mut dir = None;
        let mut batch = None;
        let mut words = args[1..].iter();
        while let Some(word) = words.next() {
            match word.as_str() {
                "--batch" => batch = words.next().cloned(),
                other => dir = Some(PathBuf::from(other)),
            }
        }
        let batch = batch.ok_or_else(|| SayukiError::new("job wrapup needs --batch <ID>"))?;
        return cmd_wrapup(dir, &batch);
    }
    let action = args.first().map_or("<action>", String::as_str);
    Err(SayukiError::new(format!(
        "`sayukiclus job {action}` is `sayukiclus {action}` in 1.0; see `sayukiclus --help`"
    )))
}

pub(crate) fn load_job(dir: Option<PathBuf>) -> Result<Job> {
    let dir = dir.unwrap_or_else(|| PathBuf::from("."));
    require_job(&dir)?;
    Job::load(&dir)
}

fn require_job(dir: &Path) -> Result<()> {
    if dir.join(JOB_FILE).is_file() {
        return Ok(());
    }
    let shown = if dir == Path::new(".") {
        "this directory".to_string()
    } else {
        dir.display().to_string()
    };
    // A 0.4 project, or a folder of them, is named as such, with the way over.
    if dir.join(PROJECT_FILE_04).is_file() {
        return Err(SayukiError::new(format!(
            "{shown} is a SayukiClus 0.4 project, not a job; `sayukiclus dev migrate` turns a project that `new` or the 0.4 menu made into one, or finish it with SayukiClus 0.4"
        )));
    }
    let mut projects = fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok().map(|entry| entry.path()))
                .filter(|path| path.join(PROJECT_FILE_04).is_file())
                .filter_map(|path| {
                    path.file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if !projects.is_empty() {
        projects.sort();
        return Err(SayukiError::new(format!(
            "{shown} has no job, but {} {} SayukiClus 0.4 {}; `sayukiclus dev migrate` here turns the ones `new` or the 0.4 menu made into jobs",
            projects.join(", "),
            if projects.len() == 1 { "is a" } else { "are" },
            if projects.len() == 1 { "project" } else { "projects" }
        )));
    }
    Err(SayukiError::new(format!(
        "{shown} has no {JOB_FILE}; run this in a job directory or name one. `sayukiclus new <structure>` makes a job"
    )))
}

// The jobs a many-job command means; see the module comment.
fn job_dirs(given: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
    if !given.is_empty() {
        return Ok(given);
    }
    let found = jobs_here()?;
    if found.is_empty() {
        require_job(Path::new("."))?;
    }
    Ok(found)
}

/// This directory when it is a job, else its subdirectories that are, sorted.
pub(crate) fn jobs_here() -> Result<Vec<PathBuf>> {
    let here = PathBuf::from(".");
    if here.join(JOB_FILE).is_file() {
        return Ok(vec![here]);
    }
    let mut found = fs::read_dir(&here)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.join(JOB_FILE).is_file())
        .map(|path| {
            path.strip_prefix(".")
                .map(Path::to_path_buf)
                .unwrap_or(path)
        })
        .collect::<Vec<_>>();
    found.sort();
    Ok(found)
}

// Runs one action on each job. With more than one, each report is headed by the
// job's directory, and one job that fails does not stop the others: its error is
// printed where its report would be, and the command fails at the end.
fn each_job(
    given: Vec<PathBuf>,
    failure: &str,
    action: impl Fn(&Job) -> Result<String>,
) -> Result<()> {
    let dirs = job_dirs(given)?;
    if let [dir] = dirs.as_slice() {
        println!("{}", action(&load_job(Some(dir.clone()))?)?);
        return Ok(());
    }
    let mut failed = 0usize;
    for (index, dir) in dirs.iter().enumerate() {
        if index > 0 {
            println!();
        }
        println!("== {}", dir.display());
        match load_job(Some(dir.clone())).and_then(|job| action(&job)) {
            Ok(report) => println!("{report}"),
            Err(error) => {
                failed += 1;
                println!("sayukiclus: {error}");
            }
        }
    }
    many_failed(failed, dirs.len(), failure)
}

fn many_failed(failed: usize, total: usize, what: &str) -> Result<()> {
    match failed {
        0 => Ok(()),
        _ => Err(SayukiError::new(format!("{failed} of {total} {what}"))),
    }
}
