//! `sayukiclus dev migrate`, and the one-time move of the 0.4 menu's defaults.
//!
//! The conversion itself is `sayuki_engine::job::migrate`; this module finds the
//! projects, prints what it found, and turns problems into the exit code. Like
//! `go` and `status`, it takes the named directory when that is a project, else
//! every subdirectory that is one, so a folder of projects the 0.4 menu made
//! converts in one command, and one project that needs a person does not stop the
//! others. It is under `dev` because it is used once per project, not because it
//! is unsafe: it writes only `job.toml`, and only for the two standard projects.

use sayuki_core::{Result, SayukiError};
use sayuki_engine::job::migrate::{convert_menu_defaults, plan, write, PROJECT_FILE};
use sayuki_engine::job::site::Site;
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) fn cmd_migrate(dir: Option<PathBuf>, dry_run: bool, force: bool) -> Result<()> {
    let dir = dir.unwrap_or_else(|| PathBuf::from("."));
    let projects = projects_in(&dir)?;
    let site = Site::load()?;
    if let [project] = projects.as_slice() {
        let shown = shown(project);
        if migrate_one(project, &shown, &site, dry_run, force)? {
            return Ok(());
        }
        return Err(SayukiError::new(format!(
            "{shown} was not converted; check the proposal above and save it as job.toml by hand, or fix what it names and run this again"
        )));
    }
    let mut not_converted = Vec::new();
    for project in &projects {
        let shown = shown(project);
        println!("== {shown}");
        match migrate_one(project, &shown, &site, dry_run, force) {
            Ok(true) => {}
            Ok(false) => not_converted.push(shown),
            Err(error) => {
                println!("sayukiclus: {error}");
                not_converted.push(shown);
            }
        }
        println!();
    }
    if not_converted.is_empty() {
        return Ok(());
    }
    Err(SayukiError::new(format!(
        "not converted: {}; see each report above",
        not_converted.join(", ")
    )))
}

// True when the project was converted, or would be with --dry-run.
fn migrate_one(dir: &Path, shown: &str, site: &Site, dry_run: bool, force: bool) -> Result<bool> {
    let migration = plan(dir, site)?;
    let template = if migration.template.is_empty() {
        "project".to_string()
    } else {
        format!("{} project", migration.template)
    };
    if !migration.convertible() {
        println!("{shown}: the {template} was not converted, because");
        for problem in &migration.problems {
            println!("  - {problem}");
        }
        print_notes(&migration.notes);
        if let Some(text) = &migration.job_text {
            println!();
            println!("A job.toml that follows the project, to check and save by hand:");
            println!();
            print!("{text}");
        }
        return Ok(false);
    }
    let job_file = dir.join(sayuki_engine::job::JOB_FILE);
    let target = display(&job_file);
    if dry_run {
        println!("{shown}: the {template} would become {target}:");
        println!();
        print!("{}", migration.job_text.as_deref().unwrap_or_default());
        print_notes(&migration.notes);
        println!("Nothing was written (--dry-run).");
        return Ok(true);
    }
    write(dir, &migration, force)?;
    println!("{shown}: converted the {template} into {target}.");
    print_notes(&migration.notes);
    let next = if shown == "this directory" {
        "`sayukiclus check`, then `sayukiclus go`".to_string()
    } else {
        format!("`sayukiclus check {shown}`, then `sayukiclus go {shown}`")
    };
    println!("Next: {next}.");
    Ok(true)
}

fn print_notes(notes: &[String]) {
    if notes.is_empty() {
        return;
    }
    println!("Notes:");
    for note in notes {
        println!("  - {note}");
    }
}

fn shown(dir: &Path) -> String {
    if dir == Path::new(".") {
        "this directory".to_string()
    } else {
        display(dir)
    }
}

fn display(path: &Path) -> String {
    path.strip_prefix(".").unwrap_or(path).display().to_string()
}

fn projects_in(dir: &Path) -> Result<Vec<PathBuf>> {
    if dir.join(PROJECT_FILE).is_file() {
        return Ok(vec![dir.to_path_buf()]);
    }
    let entries = fs::read_dir(dir)
        .map_err(|error| SayukiError::new(format!("cannot read {}: {error}", dir.display())))?;
    let mut found = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.join(PROJECT_FILE).is_file())
        .collect::<Vec<_>>();
    found.sort();
    if found.is_empty() {
        let shown = shown(dir);
        return Err(SayukiError::new(format!(
            "{shown} has no {PROJECT_FILE}, and no directory in it has one; run this in a 0.4 project or the folder that holds them"
        )));
    }
    Ok(found)
}

/// Converts the 0.4 menu's `defaults.toml` into `site.toml` the first time a 1.0
/// command that reads the site runs (docs/v1-overhaul.zh.md, section 11). It is a
/// convenience the old menu promised would never stop anything, so a file it
/// cannot read is a note on stderr, and the command goes on without it.
pub(crate) fn adopt_menu_defaults() {
    match convert_menu_defaults() {
        Ok(Some((defaults, site))) => eprintln!(
            "Note: converted {}, saved by the 0.4 menu, into {}; `sayukiclus site show` prints it.",
            defaults.display(),
            site.display()
        ),
        Ok(None) => {}
        Err(error) => eprintln!(
            "Note: the 0.4 menu's settings were not converted into site.toml: {error}. `sayukiclus site init` sets the site up instead."
        ),
    }
}
