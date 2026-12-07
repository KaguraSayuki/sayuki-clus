//! `sayukiclus job` and `sayukiclus site`: the 1.0 job model before its command set.
//!
//! These are interim entry points for milestone M2. M4 replaces the whole command
//! line with `clap` and moves `new`, `go`, `status`, and `check` to the top level
//! (docs/v1-overhaul.zh.md, section 8.1), so these parsers stay small and their
//! words follow that plan: nothing here should become a compatibility promise.
//! Every action calls `sayuki_engine::job`; this module only parses and prints.
//!
//! The job directory is a positional argument and defaults to the current
//! directory, as it will in 1.0. `retry`, `accept`, and `drop` take structure IDs
//! as their positional arguments instead, so their job directory is `--dir`.

use crate::cli::help::{print_job_help, print_site_help};
use crate::cli::parse::{parse_i32, parse_value};
use sayuki_core::{Result, SayukiError};
use sayuki_engine::job::check::check_job;
use sayuki_engine::job::executor::{go, wrapup, GoOutcome};
use sayuki_engine::job::report::status;
use sayuki_engine::job::review::{accept, drop_structures, retry, RetryRequest};
use sayuki_engine::job::site::{export_site, import_site, site_text, Site, SITE_FILE};
use sayuki_engine::job::spec::Preset;
use sayuki_engine::job::{create_job, Job, NewJob};
use std::path::PathBuf;

pub(crate) fn cmd_job(args: &[String]) -> Result<()> {
    let Some(action) = args.first() else {
        print_job_help();
        return Ok(());
    };
    let rest = &args[1..];
    match action.as_str() {
        "-h" | "--help" | "help" => {
            print_job_help();
            Ok(())
        }
        "new" => job_new(rest),
        "check" => {
            let job = Job::load(&job_dir(rest, "check")?)?;
            let report = check_job(&job, 0..job.spec.steps.len());
            println!("{}", report.text(false));
            match report.failures() {
                0 => Ok(()),
                count => Err(SayukiError::new(format!(
                    "{count} check{} failed; fix {}, then run `sayukiclus job check` again",
                    if count == 1 { "" } else { "s" },
                    if count == 1 { "it" } else { "them" }
                ))),
            }
        }
        "go" => {
            let job = Job::load(&job_dir(rest, "go")?)?;
            match go(&job)? {
                GoOutcome::Ran { report } => println!("{report}"),
                GoOutcome::Finished => println!(
                    "Every step of {} has run; see `sayukiclus job status`.",
                    job.name
                ),
            }
            Ok(())
        }
        "status" => {
            let job = Job::load(&job_dir(rest, "status")?)?;
            println!("{}", status(&job)?);
            Ok(())
        }
        "retry" => {
            let args = Decision::parse(rest, "retry")?;
            let request = RetryRequest {
                ids: args.ids,
                all_unconverged: args.all_unconverged,
                all_failed: args.all_failed,
                from_input: args.from_input,
            };
            println!("{}", retry(&Job::load(&args.dir)?, &request)?);
            Ok(())
        }
        "accept" => {
            let args = Decision::parse(rest, "accept")?;
            let reason = args.reason.ok_or_else(|| {
                SayukiError::new(
                    "accept needs a reason, which is kept with the structure: sayukiclus job accept c017 --reason \"...\"",
                )
            })?;
            println!("{}", accept(&Job::load(&args.dir)?, &args.ids, &reason)?);
            Ok(())
        }
        "drop" => {
            let args = Decision::parse(rest, "drop")?;
            println!(
                "{}",
                drop_structures(&Job::load(&args.dir)?, &args.ids, args.reason.as_deref())?
            );
            Ok(())
        }
        // Run by the wrap-up job a step submits (sayuki_engine::job::scheduler); a
        // person never needs it, so the help only mentions it.
        "wrapup" => {
            let mut dir = None;
            let mut batch = None;
            let mut index = 0usize;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--batch" => batch = Some(parse_value(rest, &mut index, "--batch")?),
                    other if other.starts_with('-') => {
                        return Err(SayukiError::new(format!(
                            "unknown job wrapup option: {other}"
                        )))
                    }
                    other => dir = Some(PathBuf::from(other)),
                }
                index += 1;
            }
            let batch = batch.ok_or_else(|| {
                SayukiError::new(
                    "job wrapup needs --batch <array job ID>; the wrap-up job passes it",
                )
            })?;
            let job = Job::load(&dir.unwrap_or_else(|| PathBuf::from(".")))?;
            println!("{}", wrapup(&job, &batch)?);
            Ok(())
        }
        other => Err(SayukiError::new(format!(
            "unknown job action: {other}; use new, check, go, status, retry, accept, or drop"
        ))),
    }
}

fn job_dir(args: &[String], action: &str) -> Result<PathBuf> {
    let mut dir = None;
    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => {
                print_job_help();
                std::process::exit(0);
            }
            other if other.starts_with('-') => {
                return Err(SayukiError::new(format!(
                    "unknown job {action} option: {other}"
                )))
            }
            other if dir.is_none() => dir = Some(PathBuf::from(other)),
            other => {
                return Err(SayukiError::new(format!(
                    "job {action} takes one job directory, not also {other}"
                )))
            }
        }
    }
    Ok(dir.unwrap_or_else(|| PathBuf::from(".")))
}

/// The arguments of `retry`, `accept`, and `drop`. Each action accepts only its
/// own options: `--reason` for accept and drop, the `--all-*` and `--from-input`
/// switches for retry.
#[derive(Default)]
struct Decision {
    ids: Vec<String>,
    dir: PathBuf,
    reason: Option<String>,
    all_unconverged: bool,
    all_failed: bool,
    from_input: bool,
}

impl Decision {
    fn parse(args: &[String], action: &str) -> Result<Self> {
        let mut parsed = Self {
            dir: PathBuf::from("."),
            ..Self::default()
        };
        let retry = action == "retry";
        let mut index = 0usize;
        while index < args.len() {
            match args[index].as_str() {
                "-h" | "--help" => {
                    print_job_help();
                    std::process::exit(0);
                }
                "--dir" => parsed.dir = PathBuf::from(parse_value(args, &mut index, "--dir")?),
                "--reason" if !retry => {
                    parsed.reason = Some(parse_value(args, &mut index, "--reason")?)
                }
                "--all-unconverged" if retry => parsed.all_unconverged = true,
                "--all-failed" if retry => parsed.all_failed = true,
                "--from-input" if retry => parsed.from_input = true,
                other if other.starts_with('-') => {
                    return Err(SayukiError::new(format!(
                        "unknown job {action} option: {other}"
                    )))
                }
                other => parsed.ids.push(other.to_string()),
            }
            index += 1;
        }
        Ok(parsed)
    }
}

fn job_new(args: &[String]) -> Result<()> {
    let mut structure = None;
    let mut options = NewJob {
        structure: PathBuf::new(),
        dir: None,
        preset: Preset::Standard,
        charge: None,
        multiplicity: None,
        solvent: None,
        force: false,
    };
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_job_help();
                std::process::exit(0);
            }
            "-o" | "--output" | "--dir" => {
                options.dir = Some(PathBuf::from(parse_value(args, &mut index, "--output")?))
            }
            "--preset" => {
                options.preset = match parse_value(args, &mut index, "--preset")?.as_str() {
                    "quick" => Preset::Quick,
                    "standard" => Preset::Standard,
                    other => {
                        return Err(SayukiError::new(format!(
                            "--preset {other}: use quick or standard"
                        )))
                    }
                }
            }
            "--quick" => options.preset = Preset::Quick,
            "--charge" => {
                options.charge = Some(parse_i32(
                    &parse_value(args, &mut index, "--charge")?,
                    "--charge",
                )?)
            }
            "--multiplicity" | "--mult" => {
                options.multiplicity = Some(parse_i32(
                    &parse_value(args, &mut index, "--multiplicity")?,
                    "--multiplicity",
                )?)
            }
            "--solvent" => options.solvent = Some(parse_value(args, &mut index, "--solvent")?),
            "--force" => options.force = true,
            other if other.starts_with('-') => {
                return Err(SayukiError::new(format!("unknown job new option: {other}")))
            }
            other if structure.is_none() => structure = Some(PathBuf::from(other)),
            other => {
                return Err(SayukiError::new(format!(
                    "job new takes one structure file, not also {other}"
                )))
            }
        }
        index += 1;
    }
    options.structure = structure.ok_or_else(|| {
        SayukiError::new("job new needs a structure file: sayukiclus job new molecule.gjf")
    })?;
    let job = create_job(&options)?;
    let steps = job
        .spec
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
        .join(" -> ");
    println!("Created {}", job.dir.join("job.toml").display());
    println!("Route: {steps}");
    println!(
        "Next: cd {} && sayukiclus job check && sayukiclus job go",
        job.dir.display()
    );
    Ok(())
}

pub(crate) fn cmd_site(args: &[String]) -> Result<()> {
    let Some(action) = args.first() else {
        print_site_help();
        return Ok(());
    };
    let rest = &args[1..];
    match action.as_str() {
        "-h" | "--help" | "help" => {
            print_site_help();
            Ok(())
        }
        "show" => {
            if let Some(extra) = rest.first() {
                return Err(SayukiError::new(format!(
                    "unknown site show option: {extra}"
                )));
            }
            let site = Site::load()?;
            println!("# {}", site.describe_sources());
            print!("{}", site_text(&site.self_contained()?)?);
            Ok(())
        }
        "import" => {
            let (paths, force) = paths_and_force(rest, "import")?;
            let [source] = paths.as_slice() else {
                return Err(SayukiError::new(
                    "site import takes one file: sayukiclus site import site.toml",
                ));
            };
            let written = import_site(source, force)?;
            println!("Imported {} to {}", source.display(), written.display());
            Ok(())
        }
        "export" => {
            let mut output = PathBuf::from(SITE_FILE);
            let mut force = false;
            let mut index = 0usize;
            while index < rest.len() {
                match rest[index].as_str() {
                    "-o" | "--output" => {
                        output = PathBuf::from(parse_value(rest, &mut index, "--output")?)
                    }
                    "--force" => force = true,
                    other => {
                        return Err(SayukiError::new(format!(
                            "unknown site export option: {other}"
                        )))
                    }
                }
                index += 1;
            }
            let site = Site::load()?;
            if site.sources.is_empty() {
                return Err(SayukiError::new(format!(
                    "nothing to export: {}",
                    site.describe_sources()
                )));
            }
            export_site(&site, &output, force)?;
            println!(
                "Wrote {}; the other user runs `sayukiclus site import {}`",
                output.display(),
                output.file_name().map_or_else(
                    || output.display().to_string(),
                    |name| name.to_string_lossy().into_owned()
                )
            );
            Ok(())
        }
        other => Err(SayukiError::new(format!(
            "unknown site action: {other}; use show, import, or export"
        ))),
    }
}

fn paths_and_force(args: &[String], action: &str) -> Result<(Vec<PathBuf>, bool)> {
    let mut paths = Vec::new();
    let mut force = false;
    for arg in args {
        match arg.as_str() {
            "--force" => force = true,
            other if other.starts_with('-') => {
                return Err(SayukiError::new(format!(
                    "unknown site {action} option: {other}"
                )))
            }
            other => paths.push(PathBuf::from(other)),
        }
    }
    Ok((paths, force))
}
