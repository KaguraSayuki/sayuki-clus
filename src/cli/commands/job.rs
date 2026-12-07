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
//!
//! `site init --from` reads a job script through the 0.4 menu's parser
//! (`menu::job_script`), which M4 moves under `site init` (section 12 of the design).

use crate::cli::help::{print_job_help, print_site_help};
use crate::cli::menu::job_script::{parse_job_script, JobScript};
use crate::cli::parse::{parse_i32, parse_value};
use sayuki_core::evidence::Program;
use sayuki_core::{Result, SayukiError};
use sayuki_engine::job::check::check_job;
use sayuki_engine::job::executor::{go, wrapup, GoOutcome};
use sayuki_engine::job::probe::{self, scheduler_here};
use sayuki_engine::job::report::status;
use sayuki_engine::job::results::rebuild;
use sayuki_engine::job::review::{accept, drop_structures, retry, RetryRequest};
use sayuki_engine::job::site::{
    export_site, import_site, site_text, update_user_site, ProgramSection, SchedulerKind,
    SchedulerSection, Site, SiteFile, SCHEMA, SITE_FILE,
};
use sayuki_engine::job::spec::Preset;
use sayuki_engine::job::{create_job, Job, NewJob};
use sayuki_engine::run::RunScheduler;
use sayuki_engine::text_file::read_user_text;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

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
        "results" => {
            let job = Job::load(&job_dir(rest, "results")?)?;
            println!("{}", rebuild(&job)?);
            Ok(())
        }
        "retry" => {
            let args = Decision::parse(rest, "retry")?;
            let request = RetryRequest {
                ids: args.ids,
                all_unconverged: args.all_unconverged,
                all_failed: args.all_failed,
                from_input: args.from_input,
                prepare_only: args.prepare_only,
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
            "unknown job action: {other}; use new, check, go, status, results, retry, accept, or drop"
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
    prepare_only: bool,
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
                "--prepare" if retry => parsed.prepare_only = true,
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
        "init" => site_init(rest),
        "probe" => {
            if let Some(extra) = rest.first() {
                return Err(SayukiError::new(format!(
                    "unknown site probe option: {extra}"
                )));
            }
            println!("{}", probe::report()?);
            Ok(())
        }
        other => Err(SayukiError::new(format!(
            "unknown site action: {other}; use init, probe, show, import, or export"
        ))),
    }
}

// `site init`: settings from a job script, or a minimal file when there are none
// anywhere, then the probe. Existing settings with no `--from` are probed as they
// are, so `site init` is also how a person checks the site again.
fn site_init(args: &[String]) -> Result<()> {
    let mut from = None;
    let mut molecule = None;
    let mut force = false;
    let mut probe = true;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "--from" => from = Some(PathBuf::from(parse_value(args, &mut index, "--from")?)),
            "--molecule" => {
                molecule = Some(PathBuf::from(parse_value(args, &mut index, "--molecule")?))
            }
            "--force" => force = true,
            "--no-probe" => probe = false,
            other => {
                return Err(SayukiError::new(format!(
                    "unknown site init option: {other}"
                )))
            }
        }
        index += 1;
    }
    if let Some(path) = &from {
        let text = read_user_text(path)
            .map_err(|error| {
                SayukiError::new(format!("failed to read {}: {error}", path.display()))
            })?
            .text;
        let script = parse_job_script(&text).ok_or_else(|| {
            SayukiError::new(format!(
                "{} has no #SBATCH or #PBS lines; name a job script you submit calculations with",
                path.display()
            ))
        })?;
        let header = format!(
            "# SayukiClus site settings, read from {} by `sayukiclus site init`.\n# Edit them freely: `sayukiclus site show` prints them, and\n# `sayukiclus site init` probes them again.\n\n",
            path.display()
        );
        let (written, existed) = update_user_site(&site_from_script(&script), &header, force)?;
        println!("{}", describe_script(path, &script));
        if existed {
            println!(
                "Updated {}; the old file is kept as site.toml.bak.",
                written.display()
            );
        } else {
            println!("Wrote {}.", written.display());
        }
    } else {
        let site = Site::load()?;
        if site.sources.is_empty() {
            let kind = scheduler_here();
            // No scheduler section for this machine: a user file that said
            // `local` would hide a group's scheduler added later.
            let changes = SiteFile {
                schema: SCHEMA,
                scheduler: (kind != SchedulerKind::Local).then(|| SchedulerSection {
                    kind: Some(kind),
                    ..SchedulerSection::default()
                }),
                ..SiteFile::default()
            };
            let header = "# SayukiClus site settings, written by `sayukiclus site init`.\n# Set queue, cores, memory_gb, and walltime under [scheduler] and each program's\n# load lines under [programs.NAME], or let `sayukiclus site init --from job.sh --force`\n# read them from a job script that works on this cluster.\n\n";
            let (written, _) = update_user_site(&changes, header, false)?;
            println!(
                "Wrote {}: {}.",
                written.display(),
                match kind {
                    SchedulerKind::Local => "no sbatch or qsub here, so steps run on this machine",
                    SchedulerKind::Slurm =>
                        "sbatch is here, so steps go to Slurm; its queue, cores, memory, and time limit are not set yet",
                    SchedulerKind::Pbs =>
                        "qsub is here, so steps go to PBS; its queue, cores, memory, and time limit are not set yet",
                }
            );
            if kind != SchedulerKind::Local {
                println!("`sayukiclus site init --from job.sh --force` reads them from a job script that works here.");
            }
        } else {
            println!(
                "Probing the site settings in place ({}).",
                site.describe_sources()
            );
        }
    }
    if !probe {
        return Ok(());
    }
    let site = Site::load()?;
    if site.scheduler().kind.unwrap_or_default() == SchedulerKind::Local {
        println!("Probing on this machine; each program runs one short calculation.");
    }
    println!("{}", probe::start(&site, molecule.as_deref())?);
    Ok(())
}

// A load line that mentions xTB goes to xTB as well as CREST; CREST 2 needs it.
fn site_from_script(script: &JobScript) -> SiteFile {
    let mut programs = BTreeMap::new();
    let mut add = |program: Program, load: &Option<String>| {
        if let Some(load) = load {
            programs.insert(
                program,
                ProgramSection {
                    load: Some(load.clone()),
                    command: None,
                },
            );
        }
    };
    add(Program::Gaussian, &script.gaussian_load);
    add(Program::Orca, &script.orca_load);
    add(Program::Crest, &script.crest_load);
    if script
        .crest_load
        .as_deref()
        .is_some_and(|load| load.to_ascii_lowercase().contains("xtb"))
    {
        add(Program::Xtb, &script.crest_load);
    }
    let to_u32 = |value: Option<usize>| value.and_then(|value| u32::try_from(value).ok());
    SiteFile {
        schema: SCHEMA,
        scheduler: Some(SchedulerSection {
            kind: Some(match script.scheduler {
                RunScheduler::Pbs => SchedulerKind::Pbs,
                _ => SchedulerKind::Slurm,
            }),
            queue: script.queue.clone(),
            account: script.account.clone(),
            cores: to_u32(script.cores),
            memory_gb: to_u32(script.memory_gb),
            walltime: script.walltime.clone(),
            max_queued_jobs: None,
            // PBS takes a user name in -M as well as an address; mail to a user
            // name is the scheduler's default, `mail`.
            notify: script.mail_user.as_ref().map(|user| {
                if user.contains('@') {
                    user.clone()
                } else {
                    "mail".to_string()
                }
            }),
        }),
        programs,
        ..SiteFile::default()
    }
}

fn describe_script(path: &Path, script: &JobScript) -> String {
    let mut found = vec![match script.scheduler {
        RunScheduler::Pbs => "PBS".to_string(),
        _ => "Slurm".to_string(),
    }];
    let mut missing = Vec::new();
    // A value the script does not set is named only when a job needs it.
    for (value, needed) in [
        (
            script.queue.as_ref().map(|queue| format!("queue {queue}")),
            "queue",
        ),
        (
            script
                .account
                .as_ref()
                .map(|account| format!("account {account}")),
            "",
        ),
        (script.cores.map(|cores| format!("{cores} cores")), "cores"),
        (
            script.memory_gb.map(|memory| format!("{memory} GB")),
            "memory",
        ),
        (
            script
                .walltime
                .as_ref()
                .map(|time| format!("time limit {time}")),
            "time limit",
        ),
        (
            script
                .mail_user
                .as_ref()
                .map(|user| format!("mail to {user}")),
            "",
        ),
    ] {
        match value {
            Some(value) => found.push(value),
            None if !needed.is_empty() => missing.push(needed),
            None => {}
        }
    }
    // Loads are named from what lands in site.toml, so xTB counts when the CREST
    // line loads it too.
    let imported = site_from_script(script);
    let (loads, absent): (Vec<_>, Vec<_>) = [
        Program::Gaussian,
        Program::Orca,
        Program::Xtb,
        Program::Crest,
    ]
    .into_iter()
    .partition(|program| imported.programs.contains_key(program));
    let names = |programs: &[Program]| {
        programs
            .iter()
            .map(|program| program.label())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut text = format!("Read {}: {}", path.display(), found.join(", "));
    if !loads.is_empty() {
        text.push_str(&format!("; load lines for {}", names(&loads)));
    }
    text.push('.');
    // One "Not in it" sentence: scheduler values a job needs, then the programs the
    // script loads nothing for. A program already on PATH needs no load line, so
    // those are named without being called errors; the probe finds out.
    let mut not_in_it = Vec::new();
    if !missing.is_empty() {
        not_in_it.push(format!(
            "{} (set under [scheduler] in site.toml)",
            missing.join(", ")
        ));
    }
    if !absent.is_empty() {
        not_in_it.push(format!(
            "load lines for {} (set under [programs] where one is not on PATH)",
            names(&absent)
        ));
    }
    if !not_in_it.is_empty() {
        text.push_str(&format!(" Not in it: {}.", not_in_it.join("; ")));
    }
    text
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
