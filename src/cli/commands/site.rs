//! `sayukiclus site`: the settings of this machine (docs/v1-overhaul.zh.md, section
//! 6.3), written and probed with user permissions only.
//!
//! This module parses nothing itself: clap fills `SiteCommand`, the engine's
//! `job::site` and `job::probe` do the work, and `job_script` reads a person's
//! Slurm or PBS script for `site init --from`. What stays here is the mapping from
//! a job script to `site.toml` keys and the sentences that say what was read.

use crate::cli::app::{SiteCommand, SiteInitArgs};
use crate::cli::job_script::{job_scripts_in, parse_job_script, JobScript};
use sayuki_core::evidence::Program;
use sayuki_core::{Result, SayukiError};
use sayuki_engine::job::probe::{self, scheduler_here};
use sayuki_engine::job::site::{
    export_site, import_site, site_text, update_user_site, ProgramSection, SchedulerKind,
    SchedulerSection, Site, SiteFile, SCHEMA,
};
use sayuki_engine::run::RunScheduler;
use sayuki_engine::text_file::read_user_text;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub(crate) fn cmd_site(command: SiteCommand) -> Result<()> {
    match command {
        SiteCommand::Init(args) => site_init(args),
        SiteCommand::Probe => {
            println!("{}", probe::report()?);
            Ok(())
        }
        SiteCommand::Show => {
            let site = Site::load()?;
            println!("# {}", site.describe_sources());
            print!("{}", site_text(&site.self_contained()?)?);
            Ok(())
        }
        SiteCommand::Import { file, force } => {
            let written = import_site(&file, force)?;
            println!("Imported {} to {}", file.display(), written.display());
            Ok(())
        }
        SiteCommand::Export { output, force } => {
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
    }
}

// Where a person keeps the job script they submit with: here or in their home
// directory. A script found there is named, so `--from` needs no guessing.
fn script_hint() -> String {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let here = PathBuf::from(".");
    let mut dirs = vec![here.as_path()];
    if let Some(home) = &home {
        dirs.push(home.as_path());
    }
    match job_scripts_in(&dirs).first() {
        Some((path, _)) => format!(
            "{} looks like a job script that works here; `sayukiclus site init --from {} --force` reads them from it.",
            path.display(),
            path.display()
        ),
        None => "`sayukiclus site init --from job.sh --force` reads them from a job script that works here.".to_string(),
    }
}

// `site init`: settings from a job script, or a minimal file when there are none
// anywhere, then the probe. Existing settings with no `--from` are probed as they
// are, so `site init` is also how a person checks the site again.
pub(crate) fn site_init(args: SiteInitArgs) -> Result<()> {
    let SiteInitArgs {
        from,
        molecule,
        no_probe,
        force,
    } = args;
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
                println!("{}", script_hint());
            }
        } else {
            println!(
                "Probing the site settings in place ({}).",
                site.describe_sources()
            );
        }
    }
    if no_probe {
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
