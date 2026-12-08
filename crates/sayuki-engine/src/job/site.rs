//! `site.toml`: what a group's machines provide, set up with user permissions only
//! (docs/v1-overhaul.zh.md, section 6.3, decision D10).
//!
//! This module owns the file's schema, where SayukiClus looks for it, how the
//! sources combine, and `site import`/`site export`. It writes only into the user's
//! own directory and never needs root: a site that lacks a setting only loses the
//! feature that needs it.
//!
//! Lookup, highest priority first. A job's own `[resources]` overrides all of them.
//!
//! 1. `~/.sayukiclus/site.toml` (`$SAYUKICLUS_HOME/site.toml` when that is set),
//!    each user's own.
//! 2. The file `$SAYUKICLUS_SITE` names, one line in `~/.bashrc`.
//! 3. `../share/sayukiclus/site.toml` beside the binary, for a group that installs
//!    SayukiClus in a shared directory.
//!
//! Every file found takes part, field by field: a user's file that sets only
//! `[programs.orca] load` keeps the group's queue and methods. `site show` lists the
//! sources so this is never a guess.
//!
//! Method templates may be files beside the site file. Paths are resolved against
//! the file that names them, and `site import` and `site export` copy their text
//! inline, so a file sent over Xftp or a chat works without its directory.

use super::spec::check_walltime;
use crate::safe_write::atomic_write;
use crate::text_file::read_user_text;
use sayuki_core::evidence::Program;
use sayuki_core::{Result, SayukiError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub const SITE_FILE: &str = "site.toml";
pub const SCHEMA: u32 = 1;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteFile {
    pub schema: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduler: Option<SchedulerSection>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub programs: BTreeMap<Program, ProgramSection>,
    /// Methods the group has agreed on, by the name people pick them by.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub methods: BTreeMap<String, MethodEntry>,
    /// The method each program uses when a job names none: a name from `[methods]`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub default_methods: BTreeMap<Program, String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SchedulerKind {
    #[default]
    Local,
    Slurm,
    Pbs,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SchedulerSection {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<SchedulerKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// Cores for each calculation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cores: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_gb: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub walltime: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_queued_jobs: Option<u32>,
    /// `mail` asks the scheduler to send mail at the end of each step (M3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notify: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProgramSection {
    /// Shell lines that make the program available, such as `module load
    /// gaussian/16` or an `export PATH=...` for a program in a home directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load: Option<String>,
    /// The program's command when it is not the usual name (crest, xtb, g16, orca).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

/// A path to a template file, or a table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MethodEntry {
    File(String),
    Table(MethodTable),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MethodTable {
    /// Needed for `keywords`; a template's file name says it otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<Program>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keywords: Option<String>,
}

/// A site method, ready to render.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SiteMethod {
    Template { program: Program, text: String },
    Keywords { program: Program, keywords: String },
}

impl SiteMethod {
    pub fn program(&self) -> Program {
        match self {
            Self::Template { program, .. } | Self::Keywords { program, .. } => *program,
        }
    }
}

fn program_from_extension(path: &str) -> Option<Program> {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".gjf") || lower.ends_with(".com") {
        Some(Program::Gaussian)
    } else if lower.ends_with(".inp") {
        Some(Program::Orca)
    } else {
        None
    }
}

impl SiteFile {
    pub fn parse(text: &str, source: &Path) -> Result<Self> {
        let file: Self = toml::from_str(text).map_err(|error| {
            SayukiError::new(format!(
                "{}: {}",
                source.display(),
                error.to_string().trim_end()
            ))
        })?;
        if file.schema != SCHEMA {
            return Err(SayukiError::new(format!(
                "{}: schema {} is not supported by this version, which reads schema {SCHEMA}",
                source.display(),
                file.schema
            )));
        }
        // These reach `#SBATCH`/`#PBS` lines as they are, where a line break would
        // end the directive and start a shell line of the job script, and a space
        // would split it; directive lines cannot be quoted. Queue and account names
        // are single words on every scheduler, and walltime has its own form.
        if let Some(scheduler) = &file.scheduler {
            for (field, value) in [("queue", &scheduler.queue), ("account", &scheduler.account)] {
                if let Some(value) = value {
                    if !directive_word(value) {
                        return Err(SayukiError::new(format!(
                            "{}: [scheduler] {field} = {value:?} must be one word, without spaces or line breaks",
                            source.display()
                        )));
                    }
                }
            }
            if let Some(walltime) = &scheduler.walltime {
                check_walltime(walltime, &format!("{}: [scheduler]", source.display()))?;
            }
        }
        for (name, entry) in &file.methods {
            let table = match entry {
                MethodEntry::File(path) => {
                    if program_from_extension(path).is_none() {
                        return Err(SayukiError::new(format!(
                            "{}: method {name}: {path} should be a .gjf, .com, or .inp template",
                            source.display()
                        )));
                    }
                    continue;
                }
                MethodEntry::Table(table) => table,
            };
            let given = [&table.file, &table.template, &table.keywords]
                .iter()
                .filter(|field| field.is_some())
                .count();
            if given != 1 {
                return Err(SayukiError::new(format!(
                    "{}: method {name} needs exactly one of file, template, or keywords",
                    source.display()
                )));
            }
            if table.program.is_none()
                && table
                    .file
                    .as_deref()
                    .and_then(program_from_extension)
                    .is_none()
            {
                return Err(SayukiError::new(format!(
                    "{}: method {name} needs program = \"gaussian\" or \"orca\"",
                    source.display()
                )));
            }
        }
        for (program, name) in &file.default_methods {
            if !file.methods.contains_key(name) {
                return Err(SayukiError::new(format!(
                    "{}: default method {name} for {} is not in [methods]",
                    source.display(),
                    program.name()
                )));
            }
        }
        Ok(file)
    }

    // Template paths become absolute, against the directory of the file that
    // names them, before files are combined.
    fn anchor_paths(&mut self, dir: &Path) {
        for entry in self.methods.values_mut() {
            let path = match entry {
                MethodEntry::File(path) => path,
                MethodEntry::Table(MethodTable {
                    file: Some(path), ..
                }) => path,
                MethodEntry::Table(_) => continue,
            };
            let anchored = dir.join(&*path);
            *path = anchored.to_string_lossy().into_owned();
        }
    }

    // Fills what `self` leaves unset from `lower`, field by field.
    fn fill_from(&mut self, lower: &SiteFile) {
        match (&mut self.scheduler, &lower.scheduler) {
            (None, Some(scheduler)) => self.scheduler = Some(scheduler.clone()),
            (Some(mine), Some(theirs)) => {
                macro_rules! fill {
                    ($($field:ident),*) => {$(
                        if mine.$field.is_none() {
                            mine.$field.clone_from(&theirs.$field);
                        }
                    )*};
                }
                fill!(
                    kind,
                    queue,
                    account,
                    cores,
                    memory_gb,
                    walltime,
                    max_queued_jobs,
                    notify
                );
            }
            _ => {}
        }
        for (program, theirs) in &lower.programs {
            let mine = self.programs.entry(*program).or_default();
            if mine.load.is_none() {
                mine.load.clone_from(&theirs.load);
            }
            if mine.command.is_none() {
                mine.command.clone_from(&theirs.command);
            }
        }
        for (name, entry) in &lower.methods {
            self.methods
                .entry(name.clone())
                .or_insert_with(|| entry.clone());
        }
        for (program, name) in &lower.default_methods {
            self.default_methods
                .entry(*program)
                .or_insert_with(|| name.clone());
        }
    }
}

/// The combined site settings and where they came from.
#[derive(Clone, Debug, Default)]
pub struct Site {
    pub sources: Vec<PathBuf>,
    pub file: SiteFile,
}

/// `~/.sayukiclus`, or `$SAYUKICLUS_HOME`. The 0.4 menu keeps its answers here too.
pub fn user_dir() -> Option<PathBuf> {
    env::var_os("SAYUKICLUS_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".sayukiclus")))
}

/// Where SayukiClus looks, in priority order, whether or not the files exist.
pub fn lookup_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(dir) = user_dir() {
        paths.push(dir.join(SITE_FILE));
    }
    if let Some(path) = env::var_os("SAYUKICLUS_SITE").filter(|value| !value.is_empty()) {
        paths.push(PathBuf::from(path));
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(prefix) = exe.parent().and_then(Path::parent) {
            paths.push(prefix.join("share").join("sayukiclus").join(SITE_FILE));
        }
    }
    paths
}

fn read_site_text(path: &Path) -> Result<String> {
    read_user_text(path)
        .map(|decoded| decoded.text)
        .map_err(|error| SayukiError::new(format!("failed to read {}: {error}", path.display())))
}

impl Site {
    /// Reads every site file found, in lookup order.
    pub fn load() -> Result<Self> {
        Self::load_from(&lookup_paths())
    }

    pub fn load_from(paths: &[PathBuf]) -> Result<Self> {
        let mut site = Site {
            sources: Vec::new(),
            file: SiteFile {
                schema: SCHEMA,
                ..SiteFile::default()
            },
        };
        for path in paths {
            if !path.is_file() || site.sources.contains(path) {
                continue;
            }
            let mut file = SiteFile::parse(&read_site_text(path)?, path)?;
            file.anchor_paths(path.parent().unwrap_or(Path::new(".")));
            site.file.fill_from(&file);
            site.sources.push(path.clone());
        }
        Ok(site)
    }

    pub fn scheduler(&self) -> SchedulerSection {
        self.file.scheduler.clone().unwrap_or_default()
    }

    pub fn program(&self, program: Program) -> ProgramSection {
        self.file
            .programs
            .get(&program)
            .cloned()
            .unwrap_or_default()
    }

    /// The command that starts `program`, without its arguments.
    pub fn command(&self, program: Program) -> String {
        self.program(program)
            .command
            .filter(|command| !command.trim().is_empty())
            .unwrap_or_else(|| {
                match program {
                    Program::Crest => "crest",
                    Program::Xtb => "xtb",
                    Program::Gaussian => "g16",
                    Program::Orca => "orca",
                }
                .to_string()
            })
    }

    pub fn default_method(&self, program: Program) -> Option<&str> {
        self.file.default_methods.get(&program).map(String::as_str)
    }

    /// A method from `[methods]`, with its template read when it is a file.
    pub fn method(&self, name: &str) -> Result<SiteMethod> {
        let entry = self.file.methods.get(name).ok_or_else(|| {
            let known = self.file.methods.keys().cloned().collect::<Vec<_>>();
            SayukiError::new(if known.is_empty() {
                format!(
                    "site method {name} is not defined: no site.toml has a [methods] table ({})",
                    self.describe_sources()
                )
            } else {
                format!(
                    "site method {name} is not defined; site methods: {}",
                    known.join(", ")
                )
            })
        })?;
        let read_template = |path: &str| -> Result<String> {
            read_user_text(Path::new(path))
                .map(|decoded| decoded.text)
                .map_err(|error| {
                    SayukiError::new(format!(
                        "site method {name}: failed to read {path}: {error}"
                    ))
                })
        };
        match entry {
            MethodEntry::File(path) => Ok(SiteMethod::Template {
                program: program_from_extension(path).expect("checked when parsed"),
                text: read_template(path)?,
            }),
            MethodEntry::Table(table) => {
                let program = table
                    .program
                    .or_else(|| table.file.as_deref().and_then(program_from_extension))
                    .expect("checked when parsed");
                if let Some(path) = &table.file {
                    Ok(SiteMethod::Template {
                        program,
                        text: read_template(path)?,
                    })
                } else if let Some(text) = &table.template {
                    Ok(SiteMethod::Template {
                        program,
                        text: text.clone(),
                    })
                } else {
                    Ok(SiteMethod::Keywords {
                        program,
                        keywords: table.keywords.clone().expect("checked when parsed"),
                    })
                }
            }
        }
    }

    pub fn describe_sources(&self) -> String {
        if self.sources.is_empty() {
            "no site.toml found; looked in ".to_string()
                + &lookup_paths()
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
        } else {
            "read ".to_string()
                + &self
                    .sources
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
        }
    }

    /// The combined settings as one self-contained file: template files are copied
    /// inline. This is what `site export` writes and `site show` prints.
    pub fn self_contained(&self) -> Result<SiteFile> {
        let mut file = self.file.clone();
        for (name, entry) in file.methods.iter_mut() {
            if let SiteMethod::Template { program, text } = self.method(name)? {
                *entry = MethodEntry::Table(MethodTable {
                    program: Some(program),
                    template: Some(text),
                    ..MethodTable::default()
                });
            }
        }
        Ok(file)
    }
}

pub fn site_text(file: &SiteFile) -> Result<String> {
    toml::to_string_pretty(file)
        .map_err(|error| SayukiError::new(format!("failed to write site settings: {error}")))
}

/// `site export`: the combined settings as one file another user can import.
pub fn export_site(site: &Site, output: &Path, force: bool) -> Result<()> {
    if output.exists() && !force {
        return Err(SayukiError::new(format!(
            "{} already exists; pass --force to replace it",
            output.display()
        )));
    }
    let mut text = format!(
        "# SayukiClus site settings, exported from: {}\n# Import with: sayukiclus site import {}\n\n",
        site.sources
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>()
            .join(", "),
        output.file_name().map_or_else(|| output.display().to_string(), |name| name.to_string_lossy().into_owned())
    );
    text.push_str(&site_text(&site.self_contained()?)?);
    atomic_write(output, text.as_bytes())
}

/// `site import`: checks a site file and copies it to the user's own directory,
/// with template files it names copied inline. Comments in the file are kept.
/// Returns where it was written.
pub fn import_site(source: &Path, force: bool) -> Result<PathBuf> {
    let text = read_site_text(source)?;
    let parsed = SiteFile::parse(&text, source)?;
    let dir = source.parent().unwrap_or(Path::new("."));
    let mut document = text
        .parse::<toml_edit::DocumentMut>()
        .map_err(|error| SayukiError::new(format!("{}: {error}", source.display())))?;
    for (name, entry) in &parsed.methods {
        let path = match entry {
            MethodEntry::File(path) => path,
            MethodEntry::Table(MethodTable {
                file: Some(path), ..
            }) => path,
            MethodEntry::Table(_) => continue,
        };
        let full = dir.join(path);
        let template = read_user_text(&full)
            .map(|decoded| decoded.text)
            .map_err(|error| {
                SayukiError::new(format!(
                    "method {name} names {}, which could not be read ({error}); import the file that `sayukiclus site export` writes, which carries its templates inline",
                    full.display()
                ))
            })?;
        let mut table = toml_edit::InlineTable::new();
        table.insert(
            "program",
            program_from_extension(path)
                .or(match entry {
                    MethodEntry::Table(table) => table.program,
                    MethodEntry::File(_) => None,
                })
                .expect("checked when parsed")
                .name()
                .into(),
        );
        table.insert("template", template.into());
        document["methods"][name.as_str()] = toml_edit::value(table);
    }
    let (user, target) = user_site()?;
    if target.exists() && !force {
        return Err(SayukiError::new(format!(
            "{} already exists; pass --force to replace it (the old file is kept as {BACKUP_FILE})",
            target.display()
        )));
    }
    write_user_site(&user, &target, &document.to_string())?;
    Ok(target)
}

const BACKUP_FILE: &str = "site.toml.bak";

// The user's own directory and the site file in it.
fn user_site() -> Result<(PathBuf, PathBuf)> {
    let user = user_dir().ok_or_else(|| {
        SayukiError::new(
            "cannot find the home directory; set SAYUKICLUS_HOME to a directory of your own",
        )
    })?;
    let target = user.join(SITE_FILE);
    Ok((user, target))
}

// The text must still read as a site file before it replaces anything, and a file
// it replaces is kept as `site.toml.bak`.
fn write_user_site(user: &Path, target: &Path, text: &str) -> Result<()> {
    SiteFile::parse(text, target)?;
    fs::create_dir_all(user)?;
    if target.exists() {
        fs::copy(target, user.join(BACKUP_FILE))?;
    }
    atomic_write(target, text.as_bytes())
}

pub fn scheduler_kind_name(kind: SchedulerKind) -> &'static str {
    match kind {
        SchedulerKind::Local => "local",
        SchedulerKind::Slurm => "slurm",
        SchedulerKind::Pbs => "pbs",
    }
}

/// `site init`: puts what a job script says into the user's own `site.toml`. A new
/// file is `changes` under `header`, a comment saying where it came from. A file
/// that exists needs `force`, and is then updated key by key through `toml_edit`:
/// the keys `changes` sets are replaced, and its comments, methods, and every other
/// key stay. The old file is kept as `site.toml.bak`. Returns where it was written
/// and whether a file was there before.
pub fn update_user_site(changes: &SiteFile, header: &str, force: bool) -> Result<(PathBuf, bool)> {
    let (user, target) = user_site()?;
    let existed = target.exists();
    let text = if existed {
        if !force {
            return Err(SayukiError::new(format!(
                "{} already exists; pass --force to update it from the job script (the old file is kept as {BACKUP_FILE})",
                target.display()
            )));
        }
        let text = read_site_text(&target)?;
        SiteFile::parse(&text, &target)?;
        let mut document = text
            .parse::<toml_edit::DocumentMut>()
            .map_err(|error| SayukiError::new(format!("{}: {error}", target.display())))?;
        merge_site(&mut document, changes);
        document.to_string()
    } else {
        format!("{header}{}", site_text(changes)?)
    };
    write_user_site(&user, &target, &text)?;
    Ok((target, existed))
}

// The table under `key`, made when it is missing. An inline table stays inline.
fn child_table<'a>(
    parent: &'a mut dyn toml_edit::TableLike,
    key: &str,
    implicit: bool,
) -> &'a mut dyn toml_edit::TableLike {
    if !parent.get(key).is_some_and(toml_edit::Item::is_table_like) {
        let mut table = toml_edit::Table::new();
        table.set_implicit(implicit);
        parent.insert(key, toml_edit::Item::Table(table));
    }
    parent
        .get_mut(key)
        .and_then(toml_edit::Item::as_table_like_mut)
        .expect("a table was just put here")
}

fn merge_site(document: &mut toml_edit::DocumentMut, changes: &SiteFile) {
    use toml_edit::value;
    if let Some(scheduler) = &changes.scheduler {
        let table = child_table(document.as_table_mut(), "scheduler", false);
        if let Some(kind) = scheduler.kind {
            table.insert("kind", value(scheduler_kind_name(kind)));
        }
        for (key, text) in [
            ("queue", &scheduler.queue),
            ("account", &scheduler.account),
            ("walltime", &scheduler.walltime),
            ("notify", &scheduler.notify),
        ] {
            if let Some(text) = text {
                table.insert(key, value(text.clone()));
            }
        }
        for (key, number) in [
            ("cores", scheduler.cores),
            ("memory_gb", scheduler.memory_gb),
            ("max_queued_jobs", scheduler.max_queued_jobs),
        ] {
            if let Some(number) = number {
                table.insert(key, value(i64::from(number)));
            }
        }
    }
    if changes.programs.is_empty() {
        return;
    }
    let programs = child_table(document.as_table_mut(), "programs", true);
    for (program, section) in &changes.programs {
        let table = child_table(programs, program.name(), false);
        if let Some(load) = &section.load {
            table.insert("load", value(load.clone()));
        }
        if let Some(command) = &section.command {
            table.insert("command", value(command.clone()));
        }
    }
}

/// Whether a value may stand in a scheduler directive line as it is: one word of
/// printable characters.
pub(super) fn directive_word(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|ch| !ch.is_whitespace() && !ch.is_control())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn scratch(label: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!(
            "sayuki-site-{label}-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sources_combine_field_by_field_with_the_first_winning() {
        let dir = scratch("merge");
        let user = dir.join("user.toml");
        let group = dir.join("group/site.toml");
        fs::create_dir_all(dir.join("group/methods")).unwrap();
        fs::write(
            &user,
            "schema = 1\n[scheduler]\ncores = 8\n[programs.orca]\nload = \"export PATH=$HOME/orca:$PATH\"\n",
        )
        .unwrap();
        fs::write(
            &group,
            "schema = 1\n[scheduler]\nkind = \"slurm\"\nqueue = \"cpu\"\ncores = 32\n[programs.orca]\nload = \"module load orca\"\ncommand = \"/opt/orca/orca\"\n[programs.gaussian]\nload = \"module load gaussian/16\"\n[methods]\n\"PBE0\" = \"methods/pbe0.gjf\"\n[default_methods]\ngaussian = \"PBE0\"\n",
        )
        .unwrap();
        fs::write(
            dir.join("group/methods/pbe0.gjf"),
            "# PBE1PBE/6-31G(d) Opt Freq\n\nt\n\n{charge} {multiplicity}\n{coordinates}\n\n",
        )
        .unwrap();

        let site =
            Site::load_from(&[user.clone(), dir.join("missing.toml"), group.clone()]).unwrap();
        assert_eq!(site.sources, vec![user, group]);
        let scheduler = site.scheduler();
        assert_eq!(scheduler.cores, Some(8));
        assert_eq!(scheduler.kind, Some(SchedulerKind::Slurm));
        assert_eq!(scheduler.queue.as_deref(), Some("cpu"));
        let orca = site.program(Program::Orca);
        assert_eq!(orca.load.as_deref(), Some("export PATH=$HOME/orca:$PATH"));
        assert_eq!(site.command(Program::Orca), "/opt/orca/orca");
        assert_eq!(site.command(Program::Gaussian), "g16");
        assert_eq!(site.default_method(Program::Gaussian), Some("PBE0"));
        match site.method("PBE0").unwrap() {
            SiteMethod::Template { program, text } => {
                assert_eq!(program, Program::Gaussian);
                assert!(text.contains("PBE1PBE"));
            }
            other => panic!("{other:?}"),
        }
        let missing = site.method("B3LYP").unwrap_err().to_string();
        assert!(missing.contains("site methods: PBE0"));

        // Export carries the template inline, and the export imports cleanly.
        let exported = dir.join("export.toml");
        export_site(&site, &exported, false).unwrap();
        let text = fs::read_to_string(&exported).unwrap();
        assert!(text.contains("PBE1PBE"));
        assert!(export_site(&site, &exported, false).is_err());
        let again = Site::load_from(&[exported]).unwrap();
        assert!(matches!(
            again.method("PBE0").unwrap(),
            SiteMethod::Template { .. }
        ));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn mistakes_name_the_file_and_field() {
        let path = Path::new("/x/site.toml");
        let typo = SiteFile::parse("schema = 1\n[scheduler]\nqueu = \"cpu\"\n", path);
        assert!(typo
            .unwrap_err()
            .to_string()
            .contains("unknown field `queu`"));
        let no_program = SiteFile::parse(
            "schema = 1\n[methods]\nX = { keywords = \"B3LYP\" }\n",
            path,
        );
        assert!(no_program
            .unwrap_err()
            .to_string()
            .contains("needs program"));
        let bad_default = SiteFile::parse("schema = 1\n[default_methods]\norca = \"X\"\n", path);
        assert!(bad_default
            .unwrap_err()
            .to_string()
            .contains("not in [methods]"));
        let no_schema = SiteFile::parse("[scheduler]\nqueue = \"cpu\"\n", path);
        assert!(no_schema.unwrap_err().to_string().contains("schema"));
        // A value with a line break would end its directive and start a line of
        // shell in every job script (issue #12).
        for (field, value) in [
            ("queue", "cpu\\nrm -rf work"),
            ("account", "grp\\r"),
            ("queue", "two words"),
            ("walltime", "24:00:00\\nexit"),
        ] {
            let error = SiteFile::parse(
                &format!("schema = 1\n[scheduler]\n{field} = \"{value}\"\n"),
                path,
            )
            .unwrap_err()
            .to_string();
            assert!(
                error.contains(&format!("[scheduler] {field}"))
                    || error.contains("[scheduler]: walltime"),
                "{error}"
            );
        }
        assert!(SiteFile::parse(
            "schema = 1\n[scheduler]\nqueue = \"cpu-long\"\naccount = \"grp_1\"\nwalltime = \"1-00:00:00\"\n",
            path
        )
        .is_ok());
    }
}
