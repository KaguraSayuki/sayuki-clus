//! `sayukiclus dev migrate`: the definition of a 0.4 project as a `job.toml`, and
//! the 0.4 menu's `defaults.toml` as `site.toml` (docs/v1-overhaul.zh.md, section
//! 11, decision D7).
//!
//! What becomes a job. Only the two projects that `sayukiclus new` and the 0.4 menu
//! made, lab-gaussian-orca and lab-quick, and only their definition: the molecule,
//! charge and multiplicity, solvent, the methods in the Gaussian and ORCA templates,
//! and every number a person changed from the template. Runs under `.sayukiclus/`
//! and `outputs/` are not carried over, so the job starts from its first step; a
//! project still running finishes with 0.4. A project anything else made, or one
//! whose files say what a job cannot (another program, input after the Gaussian
//! coordinates, an ORCA block other than the solvent, charges that disagree), gets
//! a report and a proposed `job.toml` for a person to check, and nothing is written.
//!
//! Template values against choices. The 0.4 templates wrote their own numbers into
//! every project: selection windows, thermochemistry settings, cores, memory, and
//! time limits. A number still equal to the template's was never anyone's choice,
//! so the 1.0 preset or the site replaces it; a different number was, and is
//! carried over. The `TEMPLATE_*` tables hold the template's numbers, taken from
//! `examples/lab-production` and `examples/lab-quick`, which are those templates.
//!
//! Reading. The 0.4 files are read with `toml` as plain tables, under the key
//! aliases the 0.4 parser accepted, and never through the 0.4 `config` module, which
//! the job model does not use. This is the one place those key names live on.
//!
//! What it must not do: touch the project's own files, or write a `job.toml` that
//! `Job::from_text` refuses. The proposal is checked as a whole job first.

use super::method::gaussian_route;
use super::program::read_structures;
use super::site::{
    update_user_site, user_dir, ProgramSection, SchedulerKind, SchedulerSection, Site, SiteFile,
    SCHEMA as SITE_SCHEMA, SITE_FILE,
};
use super::spec::{preset_name, Preset, Quantity};
use super::{toml_string, Job, JOB_FILE};
use crate::safe_write::atomic_write;
use crate::text_file::read_user_text;
use sayuki_core::evidence::Program;
use sayuki_core::solvent::{find_solvent, Solvent};
use sayuki_core::{Result, SayukiError};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The file that made a directory a 0.4 project.
pub const PROJECT_FILE: &str = "sayuki.project.toml";
/// What the 0.4 menu saved in the user's directory: queue and program settings.
pub const MENU_DEFAULTS_FILE: &str = "defaults.toml";

const STANDARD_TEMPLATE: &str = "lab-gaussian-orca";
const QUICK_TEMPLATE: &str = "lab-quick";

/// What the conversion of one project found.
#[derive(Clone, Debug, Default)]
pub struct Migration {
    /// The project's `[project] template`, or empty.
    pub template: String,
    /// The proposed `job.toml`; `None` when the project gave too little to write one.
    pub job_text: Option<String>,
    /// What changes with the move, for the person to read. Nothing here stops it.
    pub notes: Vec<String>,
    /// Why this project needs a person; any one keeps `job.toml` from being written.
    pub problems: Vec<String>,
}

impl Migration {
    pub fn convertible(&self) -> bool {
        self.problems.is_empty() && self.job_text.is_some()
    }
}

// ---------------------------------------------------------------------------
// 0.4 files as plain tables.

fn read_table(path: &Path) -> Result<toml::Table> {
    let text = read_user_text(path)
        .map_err(|error| SayukiError::new(format!("failed to read {}: {error}", path.display())))?
        .text;
    toml::from_str::<toml::Table>(&text)
        .map_err(|error| SayukiError::new(format!("{}: {error}", path.display())))
}

// The value under the first of `keys` present in `section`, a dotted table path.
fn value<'a>(table: &'a toml::Table, section: &str, keys: &[&str]) -> Option<&'a toml::Value> {
    let mut current = table;
    for part in section.split('.').filter(|part| !part.is_empty()) {
        current = current.get(part)?.as_table()?;
    }
    keys.iter().find_map(|key| current.get(*key))
}

fn text(table: &toml::Table, section: &str, keys: &[&str]) -> Option<String> {
    value(table, section, keys)?
        .as_str()
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
}

fn number(table: &toml::Table, section: &str, keys: &[&str]) -> Option<f64> {
    match value(table, section, keys)? {
        toml::Value::Integer(number) => Some(*number as f64),
        toml::Value::Float(number) => Some(*number),
        toml::Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

// Two numbers the same as far as a person typing them could mean.
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

// Debug keeps the decimal point, so `8.0` stays a TOML float.
fn float(number: f64) -> String {
    format!("{number:?}")
}

// ---------------------------------------------------------------------------
// Stages.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum StageKind {
    Sample,
    Gaussian,
    Orca,
    Thermo,
    Combine,
    Isostat,
}

impl StageKind {
    fn label(self) -> &'static str {
        match self {
            Self::Sample => "CREST sampling",
            Self::Gaussian => "Gaussian",
            Self::Orca => "ORCA",
            Self::Thermo => "thermochemistry",
            Self::Combine => "thermo combine",
            Self::Isostat => "final isostat",
        }
    }
}

struct Stage {
    name: String,
    config: String,
    table: toml::Table,
}

// A stage is recognised by what it runs, not by its name, as the 0.4 menu did, so a
// renamed stage still converts. The error says what an unknown stage runs instead.
fn classify(command: &str, table: &toml::Table) -> std::result::Result<StageKind, String> {
    let words = command.split_whitespace().collect::<Vec<_>>();
    let source = match words.as_slice() {
        ["workflow"] => text(table, "workflow", &["source"]).unwrap_or_else(|| "run".to_string()),
        ["run"] => "run".to_string(),
        ["sample"] => "sample".to_string(),
        ["isostat"] => return Ok(StageKind::Isostat),
        ["thermo", "combine"] => return Ok(StageKind::Combine),
        ["thermo", ..] => "thermo".to_string(),
        _ => return Err(format!("`{command}`")),
    };
    match source.to_ascii_lowercase().as_str() {
        "sample" => match text(table, "sample", &["engine"]) {
            None => Ok(StageKind::Sample),
            Some(engine) if engine.eq_ignore_ascii_case("crest") => Ok(StageKind::Sample),
            Some(engine) => Err(format!("sampling with {engine}")),
        },
        "thermo" => Ok(StageKind::Thermo),
        "isostat" => Ok(StageKind::Isostat),
        "run" => match text(table, "run", &["backend"]).map(|name| name.to_ascii_lowercase()) {
            Some(backend) if backend == "gaussian" => Ok(StageKind::Gaussian),
            Some(backend) if backend == "orca" => Ok(StageKind::Orca),
            Some(backend) => Err(format!("{backend} on each structure")),
            None => Err("a shell command on each structure".to_string()),
        },
        other => Err(format!("a workflow with source {other}")),
    }
}

fn read_stages(
    dir: &Path,
    project: &toml::Table,
    problems: &mut Vec<String>,
) -> BTreeMap<StageKind, Stage> {
    let mut stages = Vec::new();
    let entries = project.get("stage").and_then(toml::Value::as_table);
    for (name, entry) in entries.into_iter().flatten() {
        let Some(entry) = entry.as_table() else {
            continue;
        };
        let Some(config) = entry.get("config").and_then(toml::Value::as_str) else {
            problems.push(format!("stage {name} names no config file"));
            continue;
        };
        let table = match read_table(&dir.join(config)) {
            Ok(table) => table,
            Err(error) => {
                problems.push(format!("stage {name}: {error}"));
                continue;
            }
        };
        let command = entry
            .get("command")
            .and_then(toml::Value::as_str)
            .unwrap_or("workflow")
            .trim()
            .to_string();
        let order = number(entry, "", &["order"]).unwrap_or(f64::MAX);
        stages.push((order, name.clone(), command, config.to_string(), table));
    }
    stages.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let mut found = BTreeMap::new();
    for (_, name, command, config, table) in stages {
        match classify(&command, &table) {
            Ok(kind) => {
                if let Some(first) = found.get(&kind).map(|stage: &Stage| stage.name.clone()) {
                    problems.push(format!(
                        "stages {first} and {name} are both {}; a job has one",
                        kind.label()
                    ));
                    continue;
                }
                found.insert(
                    kind,
                    Stage {
                        name,
                        config,
                        table,
                    },
                );
            }
            Err(what) => problems.push(format!(
                "stage {name} runs {what}, which no step of a 1.0 route does"
            )),
        }
    }
    found
}

// ---------------------------------------------------------------------------
// Methods out of the 0.4 templates.

/// A Gaussian route made into 1.0 method keywords: the job keywords and the
/// solvent come off, because a 1.0 step adds them from its kind and the job.
#[derive(Debug, Default, PartialEq)]
struct GaussianMethod {
    keywords: String,
    solvent: Option<String>,
    opt: bool,
    freq: bool,
}

// Route words split on spaces outside parentheses, so `SCRF=(IEFPCM, Solvent=X)`
// stays one word.
fn route_words(route: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    for character in route.chars() {
        match character {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if character.is_whitespace() && depth == 0 {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
        } else {
            current.push(character);
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

// The keyword a route word starts with, lowercase: `opt` for `Opt=(MaxCycles=50)`.
fn route_keyword(word: &str) -> String {
    word.split(['=', '('])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn solvent_in(word: &str) -> Option<String> {
    let lower = word.to_ascii_lowercase();
    let start = lower.find("solvent=")? + "solvent=".len();
    let name = word[start..]
        .chars()
        .take_while(|character| character.is_ascii_alphanumeric() || *character == '-')
        .collect::<String>();
    (!name.is_empty()).then_some(name)
}

fn gaussian_route_method(route: &str, origin: &str, notes: &mut Vec<String>) -> GaussianMethod {
    let mut method = GaussianMethod::default();
    let mut kept = Vec::new();
    for (index, word) in route_words(route).into_iter().enumerate() {
        let word = if index == 0 {
            // `#`, `#P`, `#N`, or `#T` alone is the print level; `#PBE1PBE/...`
            // keeps everything after the `#`.
            match word.to_ascii_lowercase().as_str() {
                "#" | "#p" | "#n" | "#t" => continue,
                _ => word.trim_start_matches('#').to_string(),
            }
        } else {
            word
        };
        if word.is_empty() {
            continue;
        }
        match route_keyword(&word).as_str() {
            keyword @ ("opt" | "freq") => {
                if keyword == "opt" {
                    method.opt = true;
                } else {
                    method.freq = true;
                }
                if word.len() > keyword.len() {
                    notes.push(format!(
                        "{origin} asks for {word}; 1.0 writes a plain {} for the step's kind, so add those options to the step's method if they are still wanted.",
                        &word[..keyword.len()]
                    ));
                }
            }
            "scrf" => {
                method.solvent = Some(solvent_in(&word).unwrap_or_else(|| "water".to_string()));
            }
            _ => kept.push(word),
        }
    }
    method.keywords = kept.join(" ");
    method
}

// A whole 0.4 Gaussian template: Link 0 lines, the route, the title, the molecule,
// and nothing after it. Cores, memory, and the checkpoint file are the site's in
// 1.0, so those Link 0 lines go; any other Link 0 line, or input after the
// coordinates, is something keywords cannot hold.
fn gaussian_template_method(
    text: &str,
    origin: &str,
    notes: &mut Vec<String>,
    problems: &mut Vec<String>,
) -> Option<GaussianMethod> {
    for line in text.lines().map(str::trim) {
        if line.starts_with('#') {
            break;
        }
        let Some(link0) = line.strip_prefix('%') else {
            continue;
        };
        let name = link0
            .split('=')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if !matches!(
            name.as_str(),
            "chk" | "mem" | "nprocshared" | "nproc" | "nprocs"
        ) {
            problems.push(format!(
                "{origin} has the Link 0 line {line}, which a 1.0 method cannot hold; write the method as a 1.0 template file"
            ));
        }
    }
    let Some(route) = gaussian_route(text) else {
        problems.push(format!("{origin} has no route line starting with #"));
        return None;
    };
    let mut sections = 0;
    let mut in_section = false;
    let mut after_molecule = false;
    let lines = text
        .lines()
        .map(str::trim)
        .skip_while(|line| !line.starts_with('#'));
    for line in lines {
        if line.is_empty() {
            in_section = false;
            continue;
        }
        if !in_section {
            in_section = true;
            sections += 1;
            if sections > 3 {
                after_molecule = true;
            }
        }
    }
    if after_molecule {
        problems.push(format!(
            "{origin} has input after the coordinates (basis sets, ECPs, or ModRedundant lines), which a 1.0 method cannot hold; write the method as a 1.0 template file"
        ));
    }
    let method = gaussian_route_method(&route, origin, notes);
    for word in route_words(&method.keywords) {
        if matches!(route_keyword(&word).as_str(), "geom" | "guess") {
            problems.push(format!(
                "{origin} has {word}, which reads the checkpoint file; 1.0 jobs keep none"
            ));
        }
    }
    Some(method)
}

#[derive(Debug, Default, PartialEq)]
struct OrcaMethod {
    keywords: String,
    solvent: Option<String>,
}

// ORCA keywords that say what the job does, which a single-point step sets itself.
const ORCA_JOB_KEYWORDS: &[&str] = &["xyzfile", "sp", "energy"];
const ORCA_GEOMETRY_KEYWORDS: &[&str] = &[
    "opt",
    "tightopt",
    "verytightopt",
    "looseopt",
    "copt",
    "zopt",
    "freq",
    "numfreq",
    "anfreq",
];

// A 0.4 ORCA template: `!` lines, `%pal`/`%maxcore` (the site's now), a `%cpcm`
// block that only switches on SMD, and the coordinates. Any other block is part of
// the method that keywords cannot hold.
fn orca_template_method(
    text: &str,
    origin: &str,
    problems: &mut Vec<String>,
) -> Option<OrcaMethod> {
    let mut method = OrcaMethod::default();
    let mut keywords = Vec::new();
    let mut lines = text.lines().map(str::trim);
    while let Some(line) = lines.next() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(bang) = line.strip_prefix('!') {
            for word in bang.split_whitespace() {
                let lower = word.to_ascii_lowercase();
                let name = lower.split('(').next().unwrap_or_default();
                if ORCA_JOB_KEYWORDS.contains(&name) {
                    continue;
                }
                if ORCA_GEOMETRY_KEYWORDS.contains(&name) {
                    problems.push(format!(
                        "{origin} has {word}, but the ORCA step of the standard route is a single point"
                    ));
                    continue;
                }
                if matches!(name, "cpcm" | "smd" | "cpcmc") {
                    if let Some(inner) = word.split_once('(').map(|(_, rest)| rest) {
                        method.solvent = Some(inner.trim_end_matches(')').to_string());
                    }
                    continue;
                }
                keywords.push(word.to_string());
            }
            continue;
        }
        if let Some(block) = line.strip_prefix('%') {
            let name = block
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            let one_line = name == "maxcore" || block.to_ascii_lowercase().ends_with(" end");
            let mut body = Vec::new();
            if !one_line {
                for inner in lines.by_ref() {
                    if inner.eq_ignore_ascii_case("end") {
                        break;
                    }
                    body.push(inner);
                }
            }
            match name.as_str() {
                "pal" | "maxcore" => {}
                "cpcm" => {
                    for inner in body.iter().filter(|inner| !inner.is_empty()) {
                        let mut words = inner.split_whitespace();
                        let key = words.next().unwrap_or_default().to_ascii_lowercase();
                        let rest = words.collect::<Vec<_>>().join(" ");
                        match key.as_str() {
                            "smd" if rest.eq_ignore_ascii_case("true") => {}
                            "smdsolvent" => {
                                method.solvent = Some(rest.trim_matches('"').to_string());
                            }
                            _ => problems.push(format!(
                                "{origin} sets {inner} in its %cpcm block, which a 1.0 method cannot hold; write the method as a 1.0 template file"
                            )),
                        }
                    }
                }
                other => problems.push(format!(
                    "{origin} has a %{other} block, which a 1.0 method cannot hold; write the method as a 1.0 template file"
                )),
            }
            continue;
        }
        if line.starts_with('*') {
            // `* xyzfile ...` is one line; `* xyz ...` runs to the closing `*`.
            if line.to_ascii_lowercase().starts_with("* xyz ")
                || line.to_ascii_lowercase().starts_with("*xyz ")
            {
                for inner in lines.by_ref() {
                    if inner.starts_with('*') {
                        break;
                    }
                }
            }
            continue;
        }
        problems.push(format!(
            "{origin} has the line {line}, which a 1.0 method cannot hold; write the method as a 1.0 template file"
        ));
    }
    if keywords.is_empty() {
        problems.push(format!("{origin} has no method on its ! lines"));
        return None;
    }
    method.keywords = keywords.join(" ");
    Some(method)
}

// ---------------------------------------------------------------------------
// The numbers the 0.4 templates wrote.

struct TemplateKeep {
    energy_window: Option<f64>,
    rmsd: Option<f64>,
    population: Option<f64>,
}

const TEMPLATE_SAMPLE_KEEP: TemplateKeep = TemplateKeep {
    energy_window: Some(6.0),
    rmsd: Some(0.25),
    population: Some(0.99),
};
const TEMPLATE_DFT_KEEP: TemplateKeep = TemplateKeep {
    energy_window: Some(5.0),
    rmsd: Some(0.20),
    population: None,
};
const TEMPLATE_FINAL_KEEP: TemplateKeep = TEMPLATE_DFT_KEEP;

struct TemplateResources {
    cores: u32,
    memory_gb: u32,
    walltime: &'static str,
}

const TEMPLATE_CREST_RESOURCES: TemplateResources = TemplateResources {
    cores: 96,
    memory_gb: 240,
    walltime: "48:00:00",
};
const TEMPLATE_GAUSSIAN_RESOURCES: TemplateResources = TemplateResources {
    cores: 24,
    memory_gb: 240,
    walltime: "48:00:00",
};
const TEMPLATE_ORCA_RESOURCES: TemplateResources = TemplateResources {
    cores: 24,
    memory_gb: 240,
    walltime: "24:00:00",
};

const TEMPLATE_THERMO_TEMPERATURE: f64 = 298.15;
const TEMPLATE_THERMO_MODEL: &str = "qrrho";
const TEMPLATE_THERMO_STANDARD_STATE: &str = "gas";
const TEMPLATE_THERMO_FREQ_SCALE: f64 = 1.0;
const TEMPLATE_THERMO_QRRHO_CUTOFF: f64 = 100.0;

// `keep = { preset = ..., ... }` entries for every number a person changed in a
// stage's `[isostat]`.
fn changed_keep(stage: &Stage, template: &TemplateKeep) -> Vec<(&'static str, f64)> {
    let table = &stage.table;
    let mut changed = Vec::new();
    let read = [
        (
            "energy_window",
            number(
                table,
                "isostat",
                &["energy_window", "energy_window_kcal", "ewin"],
            ),
            template.energy_window,
        ),
        (
            "rmsd",
            number(
                table,
                "isostat",
                &["rmsd_threshold", "rmsd_threshold_angstrom", "rmsd_thresh"],
            ),
            template.rmsd,
        ),
        (
            "population",
            number(table, "isostat", &["cumulative_population"]),
            template.population,
        ),
    ];
    for (key, found, template) in read {
        if let Some(found) = found {
            if !template.is_some_and(|template| same(template, found)) {
                changed.push((key, found));
            }
        }
    }
    changed
}

fn keep_line(preset: &str, changed: &[(&str, f64)]) -> Option<String> {
    if changed.is_empty() {
        return None;
    }
    let mut parts = vec![format!("preset = {}", toml_string(preset))];
    parts.extend(
        changed
            .iter()
            .map(|(key, number)| format!("{key} = {}", float(*number))),
    );
    Some(format!("keep = {{ {} }}", parts.join(", ")))
}

// Memory as the 0.4 files wrote it, `240G` or `4096MB`, in whole GB.
fn memory_gb(raw: &str) -> Option<u32> {
    let lower = raw.trim().to_ascii_lowercase();
    let digits = lower.trim_end_matches(|character: char| character.is_ascii_alphabetic());
    let unit = &lower[digits.len()..];
    let amount = digits.trim().parse::<f64>().ok()?;
    let gb = match unit {
        "g" | "gb" => amount,
        "m" | "mb" => amount / 1024.0,
        "t" | "tb" => amount * 1024.0,
        _ => return None,
    };
    (gb > 0.0).then(|| gb.ceil() as u32)
}

// Cores, memory, and time limit a person set for one stage, as step fields, when
// they differ from what the site gives every step. `from_template` is set when the
// stage still had one of the template's own values, which the site now replaces.
fn changed_resources(
    stage: &Stage,
    backend: &str,
    template: &TemplateResources,
    site: &SchedulerSection,
    notes: &mut Vec<String>,
    from_template: &mut bool,
) -> Vec<String> {
    let table = &stage.table;
    let specific = format!("resources.{backend}");
    let lookup = |keys: &[&str]| {
        value(table, &specific, keys)
            .or_else(|| value(table, "resources", keys))
            .cloned()
    };
    let as_text = |value: Option<toml::Value>| match value {
        Some(toml::Value::String(text)) => Some(text.trim().to_string()),
        Some(toml::Value::Integer(number)) => Some(number.to_string()),
        _ => None,
    };
    let cores = lookup(&[
        "cores_per_job",
        "cores",
        "cpus_per_job",
        "threads_per_job",
        "threads",
        "nprocs",
        "parallel",
    ])
    .and_then(|value| value.as_integer())
    .and_then(|number| u32::try_from(number).ok());
    let memory_text = as_text(lookup(&["memory_per_job", "mem_per_job", "mem", "memory"]));
    let memory = memory_text.as_deref().and_then(memory_gb);
    if let (Some(raw), None) = (&memory_text, memory) {
        notes.push(format!(
            "{} asks for memory {raw}, which is not in G or M; the step takes the site's memory.",
            stage.config
        ));
    }
    let walltime = as_text(lookup(&["walltime", "time", "time_per_job", "job_time"]));
    *from_template |= cores == Some(template.cores)
        || memory == Some(template.memory_gb)
        || walltime.as_deref() == Some(template.walltime);
    let mut fields = Vec::new();
    if let Some(cores) = cores.filter(|cores| *cores != template.cores) {
        if site.cores != Some(cores) {
            fields.push(format!("cores = {cores}"));
        }
    }
    if let Some(memory) = memory.filter(|memory| *memory != template.memory_gb) {
        if site.memory_gb != Some(memory) {
            fields.push(format!("memory_gb = {memory}"));
        }
    }
    if let Some(walltime) = walltime.filter(|walltime| walltime != template.walltime) {
        if site.walltime.as_deref() != Some(walltime.as_str()) {
            fields.push(format!("walltime = {}", toml_string(&walltime)));
        }
    }
    fields
}

// ---------------------------------------------------------------------------
// The conversion.

// One value several files may state, with where each said it.
struct Agreed<T> {
    what: &'static str,
    found: Vec<(T, String)>,
}

impl<T: PartialEq + Clone + std::fmt::Display> Agreed<T> {
    fn new(what: &'static str) -> Self {
        Self {
            what,
            found: Vec::new(),
        }
    }

    fn add(&mut self, value: Option<T>, source: &str) {
        if let Some(value) = value {
            self.found.push((value, source.to_string()));
        }
    }

    fn value(&self, problems: &mut Vec<String>) -> Option<T> {
        let first = self.found.first()?.0.clone();
        if self.found.iter().any(|(value, _)| *value != first) {
            let list = self
                .found
                .iter()
                .map(|(value, source)| format!("{value} in {source}"))
                .collect::<Vec<_>>()
                .join(", ");
            problems.push(format!("the {} differs between files: {list}", self.what));
            return None;
        }
        Some(first)
    }
}

fn solvent_name(solvent: Option<&'static Solvent>) -> String {
    solvent.map_or_else(
        || "gas phase".to_string(),
        |solvent| solvent.name.to_ascii_lowercase(),
    )
}

/// Reads the 0.4 project in `dir` and proposes its `job.toml`. An error means
/// `dir` is not a project or its project file cannot be read; everything else a
/// person must look at is in `problems`.
pub fn plan(dir: &Path, site: &Site) -> Result<Migration> {
    let project_path = dir.join(PROJECT_FILE);
    if !project_path.is_file() {
        return Err(SayukiError::new(format!(
            "{} has no {PROJECT_FILE}, so it is not a 0.4 project",
            dir.display()
        )));
    }
    let project = read_table(&project_path)?;
    let mut migration = Migration {
        template: text(&project, "project", &["template"]).unwrap_or_default(),
        ..Migration::default()
    };
    let mut notes = Vec::new();
    let mut problems = Vec::new();
    let named = match migration.template.as_str() {
        STANDARD_TEMPLATE => Some(Preset::Standard),
        QUICK_TEMPLATE => Some(Preset::Quick),
        other => {
            problems.push(format!(
                "its template is {}, not {STANDARD_TEMPLATE} or {QUICK_TEMPLATE}, the two that `sayukiclus new` and the 0.4 menu made",
                if other.is_empty() { "not named" } else { other }
            ));
            None
        }
    };
    let stages = read_stages(dir, &project, &mut problems);
    // A project of another template is read as the route its stages look like.
    let preset = named.unwrap_or(
        if stages.contains_key(&StageKind::Gaussian) || stages.contains_key(&StageKind::Orca) {
            Preset::Standard
        } else {
            Preset::Quick
        },
    );
    let stage = |kind| stages.get(&kind);
    match preset {
        Preset::Quick => {
            for kind in stages.keys().filter(|kind| **kind != StageKind::Sample) {
                problems.push(format!(
                    "a quick route is CREST alone, but the project has a {} stage",
                    kind.label()
                ));
            }
            if stage(StageKind::Sample).is_none() {
                problems.push("the project has no CREST sampling stage".to_string());
            }
        }
        _ => {
            for kind in [StageKind::Gaussian, StageKind::Orca] {
                if stage(kind).is_none() {
                    problems.push(format!(
                        "the project has no {} stage, which the standard route needs",
                        kind.label()
                    ));
                }
            }
        }
    }

    // The molecule: what the sampling stage reads, or for a project the 0.4 menu
    // started from several structures, what the Gaussian stage reads.
    let structure = stage(StageKind::Sample)
        .and_then(|stage| text(&stage.table, "sample", &["input", "input_path"]))
        .or_else(|| {
            stage(StageKind::Gaussian)
                .filter(|_| stage(StageKind::Sample).is_none())
                .and_then(|stage| text(&stage.table, "run", &["input", "input_path"]))
        })
        .or_else(|| text(&project, "project", &["default_input"]))
        .unwrap_or_else(|| "input.xyz".to_string());
    let structure_path = dir.join(&structure);
    let mut file_charge = None;
    let mut file_multiplicity = None;
    if structure_path.is_file() {
        match read_user_text(&structure_path)
            .map_err(|error| SayukiError::new(error.to_string()))
            .and_then(|decoded| read_structures(&structure_path, &decoded.text))
        {
            Ok(frames) => {
                if let Some(first) = frames.first() {
                    file_charge = first.charge;
                    file_multiplicity = first.multiplicity;
                }
            }
            Err(error) => problems.push(format!("the molecule {structure}: {error}")),
        }
    } else {
        problems.push(format!(
            "the molecule {structure} is not there; the project reads it from there, so put the structure in place and run this again"
        ));
    }

    let mut charge = Agreed::<i32>::new("charge");
    let mut multiplicity = Agreed::<i32>::new("multiplicity");
    let mut solvents = Agreed::<String>::new("solvent");
    let as_int = |number: Option<f64>| number.map(|number| number.round() as i32);
    for kind in [StageKind::Gaussian, StageKind::Orca] {
        if let Some(stage) = stage(kind) {
            charge.add(
                as_int(number(&stage.table, "run", &["charge"])),
                &stage.config,
            );
            multiplicity.add(
                as_int(number(&stage.table, "run", &["multiplicity", "mult"])),
                &stage.config,
            );
        }
    }

    // CREST: its level, and charge, spin, and solvent from the 0.4 CREST input.
    let mut crest_level = None;
    if let Some(sample) = stage(StageKind::Sample) {
        if let Some(input) = text(&sample.table, "crest", &["input", "input_file"]) {
            match read_table(&dir.join(&input)) {
                Ok(crest) => {
                    let level = crest
                        .get("calculation")
                        .and_then(|calculation| calculation.get("level"))
                        .and_then(toml::Value::as_array)
                        .and_then(|levels| levels.first())
                        .and_then(toml::Value::as_table);
                    if let Some(level) = level {
                        crest_level = text(level, "", &["method"]);
                        charge.add(as_int(number(level, "", &["chrg"])), &input);
                        multiplicity.add(
                            as_int(number(level, "", &["uhf"])).map(|uhf| uhf + 1),
                            &input,
                        );
                        solvents.add(
                            Some(
                                text(level, "", &["alpb", "gbsa"])
                                    .unwrap_or_else(|| "gas".to_string()),
                            ),
                            &input,
                        );
                    }
                    let mut dropped = vec![format!("{input} is not read")];
                    if let Some(runtype) = text(&crest, "", &["runtype"]) {
                        if !runtype.eq_ignore_ascii_case("imtd-gc") {
                            dropped.push(format!("nor its runtype {runtype}"));
                        }
                    }
                    if let Some(args) = text(&sample.table, "crest", &["args", "extra_args"]) {
                        dropped.push(format!(
                            "nor the CREST arguments `{args}`, which the sample step's options can carry if they are still wanted"
                        ));
                    }
                    notes.push(format!(
                        "1.0 runs CREST with the job's level, charge, multiplicity, and solvent, and CREST's own sampling settings: {}.",
                        dropped.join(", ")
                    ));
                }
                Err(error) => problems.push(error.to_string()),
            }
        }
    }
    let crest_level = crest_level.map(|level| level.to_ascii_lowercase());
    if let Some(level) = &crest_level {
        if !["gfn2", "gfn1", "gfnff", "gfn2//gfnff"].contains(&level.as_str()) {
            problems.push(format!(
                "CREST ran with method {level}; a 1.0 CREST step runs gfn2, gfn1, gfnff, or gfn2//gfnff"
            ));
        }
    }

    // Gaussian: the route of its template, or of `[gaussian] route`.
    let mut gaussian = None;
    if let Some(stage) = stage(StageKind::Gaussian) {
        if let Some(template) = text(&stage.table, "gaussian", &["template", "template_file"]) {
            match read_user_text(dir.join(&template)) {
                Ok(decoded) => {
                    gaussian = gaussian_template_method(
                        &decoded.text,
                        &template,
                        &mut notes,
                        &mut problems,
                    )
                    .map(|method| (method, template.clone()));
                }
                Err(error) => problems.push(format!("failed to read {template}: {error}")),
            }
        } else if let Some(route) = text(&stage.table, "gaussian", &["route", "keywords"]) {
            let origin = format!("the route in {}", stage.config);
            gaussian = Some((gaussian_route_method(&route, &origin, &mut notes), origin));
        } else {
            problems.push(format!(
                "{} names no Gaussian template or route",
                stage.config
            ));
        }
        if let Some((method, origin)) = &gaussian {
            if !(method.opt && method.freq) {
                problems.push(format!(
                    "{origin} does not ask for Opt and Freq, which the standard route's Gaussian step runs"
                ));
            }
            solvents.add(
                Some(method.solvent.clone().unwrap_or_else(|| "gas".to_string())),
                origin,
            );
        }
    }

    // ORCA: the template's ! lines, or `[orca] keywords`.
    let mut orca = None;
    if let Some(stage) = stage(StageKind::Orca) {
        if let Some(template) = text(&stage.table, "orca", &["template", "template_file"]) {
            match read_user_text(dir.join(&template)) {
                Ok(decoded) => {
                    orca = orca_template_method(&decoded.text, &template, &mut problems)
                        .map(|method| (method, template.clone()));
                }
                Err(error) => problems.push(format!("failed to read {template}: {error}")),
            }
        } else if let Some(keywords) = text(&stage.table, "orca", &["keywords", "simple_input"]) {
            let origin = format!("the keywords in {}", stage.config);
            orca = orca_template_method(&format!("! {keywords}"), &origin, &mut problems)
                .map(|method| (method, origin));
            if text(
                &stage.table,
                "orca",
                &["blocks", "extra_input", "input_blocks"],
            )
            .is_some()
            {
                problems.push(format!(
                    "{} adds ORCA input blocks, which a 1.0 method cannot hold; write the method as a 1.0 template file",
                    stage.config
                ));
            }
        } else {
            problems.push(format!(
                "{} names no ORCA template or keywords",
                stage.config
            ));
        }
        if let Some((method, origin)) = &orca {
            solvents.add(
                Some(method.solvent.clone().unwrap_or_else(|| "gas".to_string())),
                origin,
            );
        }
    }

    // One solvent for every program, by the 1.0 name.
    let mut solvent: Option<&'static Solvent> = None;
    let mut named = Agreed::<String>::new("solvent");
    let mut resolved = Vec::new();
    for (raw, source) in &solvents.found {
        match find_solvent(raw) {
            Ok(found) => {
                named.add(Some(solvent_name(found)), source);
                resolved.push(found);
            }
            Err(error) => problems.push(format!("{source}: {error}")),
        }
    }
    if named.value(&mut problems).is_some() {
        solvent = resolved.first().copied().flatten();
    }

    // Charge and multiplicity: one value, which must agree with the structure file
    // when that file says it, as in `new`.
    let mut molecule = Vec::new();
    for (what, agreed, in_file, default) in [
        ("charge", &charge, file_charge, 0),
        ("multiplicity", &multiplicity, file_multiplicity, 1),
    ] {
        let value = agreed.value(&mut problems);
        match (value, in_file) {
            (Some(value), Some(in_file)) if value != in_file => problems.push(format!(
                "the project's {what} is {value}, but {structure} says {in_file}"
            )),
            (_, Some(_)) => molecule.push(format!("# {what} is read from {structure}")),
            (Some(value), None) => molecule.push(format!("{what} = {value}")),
            (None, None) if agreed.found.is_empty() => {
                molecule.push(format!(
                    "{what} = {default}  # the project does not say; check this"
                ));
            }
            (None, None) => {}
        }
    }

    // Steps: what a person changed from the template.
    let scheduler = site.scheduler();
    let mut steps = Vec::new();
    let mut from_template = false;
    let mut step = |name: &str, fields: Vec<String>| {
        if !fields.is_empty() {
            steps.push(format!(
                "[[step]]\nname = {}\n{}\n",
                toml_string(name),
                fields.join("\n")
            ));
        }
    };
    if let Some(sample) = stage(StageKind::Sample) {
        let mut fields = Vec::new();
        if let Some(level) = crest_level.as_deref().filter(|level| *level != "gfn2") {
            fields.push(format!("method = {}", toml_string(level)));
        }
        fields.extend(keep_line(
            "wide",
            &changed_keep(sample, &TEMPLATE_SAMPLE_KEEP),
        ));
        let resources = changed_resources(
            sample,
            "crest",
            &TEMPLATE_CREST_RESOURCES,
            &scheduler,
            &mut notes,
            &mut from_template,
        );
        fields.extend(resources);
        step("sample", fields);
    }
    if let Some(stage) = stage(StageKind::Gaussian) {
        let mut fields = Vec::new();
        if let Some((method, origin)) = &gaussian {
            fields.push(format!(
                "method = {}  # from {origin}",
                toml_string(&method.keywords)
            ));
        }
        fields.extend(keep_line(
            "standard",
            &changed_keep(stage, &TEMPLATE_DFT_KEEP),
        ));
        let resources = changed_resources(
            stage,
            "gaussian",
            &TEMPLATE_GAUSSIAN_RESOURCES,
            &scheduler,
            &mut notes,
            &mut from_template,
        );
        fields.extend(resources);
        step("dft", fields);
    }
    if let Some(stage) = stage(StageKind::Orca) {
        let mut fields = Vec::new();
        if let Some((method, origin)) = &orca {
            fields.push(format!(
                "method = {}  # from {origin}",
                toml_string(&method.keywords)
            ));
        }
        if !changed_keep(stage, &TEMPLATE_DFT_KEEP).is_empty() {
            notes.push(format!(
                "{} changed how the ORCA results were filtered; 1.0 keeps every single point and filters the final ensemble.",
                stage.config
            ));
        }
        let resources = changed_resources(
            stage,
            "orca",
            &TEMPLATE_ORCA_RESOURCES,
            &scheduler,
            &mut notes,
            &mut from_template,
        );
        fields.extend(resources);
        step("sp", fields);
    }
    if from_template {
        notes.push(
            "Cores, memory, and time limits the 0.4 template set now come from the site settings (`sayukiclus site show`).".to_string(),
        );
    }

    // The final energy and its selection.
    let mut final_lines = Vec::new();
    if preset == Preset::Standard {
        let mut energy = None;
        if let Some(combine) = stage(StageKind::Combine) {
            let sp = text(&combine.table, "thermo", &["sp_energy_key"])
                .unwrap_or_else(|| "E".to_string());
            let correction = text(&combine.table, "thermo", &["correction_key"])
                .unwrap_or_else(|| "Gcorr".to_string());
            if sp != "E" || correction != "Gcorr" {
                if Quantity::parse(&sp).is_some() && Quantity::parse(&correction).is_some() {
                    energy = Some(format!("sp.{sp} + dft.{correction}"));
                } else {
                    problems.push(format!(
                        "{} combines {sp} with {correction}, which a 1.0 final energy cannot name",
                        combine.config
                    ));
                }
            }
        }
        let keep = stage(StageKind::Isostat)
            .and_then(|stage| keep_line("final", &changed_keep(stage, &TEMPLATE_FINAL_KEEP)));
        if energy.is_some() || keep.is_some() {
            final_lines.push(format!(
                "energy = {}",
                toml_string(energy.as_deref().unwrap_or("sp.E + dft.Gcorr"))
            ));
            final_lines.extend(keep);
        }
    }

    // Thermochemistry settings a person changed.
    let mut thermo_lines = Vec::new();
    if let Some(thermo) = stage(StageKind::Thermo) {
        let table = &thermo.table;
        if let Some(temperature) = number(table, "thermo", &["temperature", "t"])
            .filter(|value| !same(*value, TEMPLATE_THERMO_TEMPERATURE))
        {
            thermo_lines.push(format!("temperature = {}", float(temperature)));
        }
        if let Some(model) = text(
            table,
            "thermo",
            &["model", "thermo_model", "low_freq_model"],
        )
        .map(|model| model.to_ascii_lowercase())
        .filter(|model| model != TEMPLATE_THERMO_MODEL)
        {
            thermo_lines.push(format!("model = {}", toml_string(&model)));
        }
        let state = text(
            table,
            "thermo",
            &["standard_state", "state", "thermo_standard_state"],
        );
        match state {
            Some(state) if !state.eq_ignore_ascii_case(TEMPLATE_THERMO_STANDARD_STATE) => {
                thermo_lines.push(format!("standard_state = {}", toml_string(&state)));
            }
            _ if solvent.is_some() => notes.push(
                "0.4 took free energies at the gas-phase standard state (1 atm); 1.0 takes 1 M in solution. Every structure moves by the same amount, so the ranking does not change; `[thermo] standard_state = \"gas\"` gives the old numbers.".to_string(),
            ),
            _ => {}
        }
        if let Some(scale) = number(table, "thermo", &["freq_scale", "frequency_scale", "scale"])
            .filter(|value| !same(*value, TEMPLATE_THERMO_FREQ_SCALE))
        {
            thermo_lines.push(format!("freq_scale = {}", float(scale)));
        }
        if let Some(cutoff) = number(
            table,
            "thermo",
            &["qrrho_cutoff", "qrrho_threshold", "interp_cutoff"],
        )
        .filter(|value| !same(*value, TEMPLATE_THERMO_QRRHO_CUTOFF))
        {
            thermo_lines.push(format!("qrrho_cutoff = {}", float(cutoff)));
        }
    }

    // Where and how the programs ran: the site's business in 1.0.
    let mut ran_on = None;
    for kind in [StageKind::Sample, StageKind::Gaussian, StageKind::Orca] {
        let Some(stage) = stage(kind) else {
            continue;
        };
        if ran_on.is_none() {
            if let Some(found) = text(&stage.table, "scheduler", &["kind", "type"]) {
                ran_on = Some((
                    found.to_ascii_lowercase(),
                    text(&stage.table, "scheduler", &["queue", "partition"]),
                ));
            }
        }
        let (program, section, usual) = match kind {
            StageKind::Sample => (Program::Crest, "crest", "crest"),
            StageKind::Gaussian => (Program::Gaussian, "gaussian", "g16"),
            _ => (Program::Orca, "orca", "orca"),
        };
        if let Some(prelude) = text(&stage.table, "scheduler", &["prelude", "setup"]) {
            if site.program(program).load.is_none() {
                notes.push(format!(
                    "The project made {} available with `{}`; the site settings have no load line for it, so add one under [programs.{}] in site.toml if jobs need it.",
                    program.label(),
                    prelude.replace('\n', "; "),
                    program.name()
                ));
            }
        }
        if let Some(bin) = text(&stage.table, section, &["bin", "executable"]) {
            if bin != usual && bin != site.command(program) {
                notes.push(format!(
                    "The project ran {} as `{bin}`, the site runs `{}`; set [programs.{}] command in site.toml if that is wrong.",
                    program.label(),
                    site.command(program),
                    program.name()
                ));
            }
        }
    }
    if let Some((kind, queue)) = ran_on {
        let site_kind = scheduler.kind.unwrap_or_default();
        let wanted = match kind.as_str() {
            "slurm" => Some(SchedulerKind::Slurm),
            "pbs" | "torque" => Some(SchedulerKind::Pbs),
            _ => None,
        };
        if wanted.is_some_and(|wanted| wanted != site_kind) {
            notes.push(format!(
                "The project submitted to {kind}{}, but the site settings run jobs {}. `sayukiclus site init --from <job script>` reads a scheduler from a job script you already use.",
                queue.map(|queue| format!(" queue {queue}")).unwrap_or_default(),
                match site_kind {
                    SchedulerKind::Local => "on this machine".to_string(),
                    other => format!("on {}", super::site::scheduler_kind_name(other)),
                }
            ));
        }
    }
    if dir.join(".sayukiclus").is_dir() || dir.join("outputs").is_dir() {
        notes.push(
            "The 0.4 runs in .sayukiclus/ and outputs/ are not carried over: the job starts from its first step. A project still running should finish with SayukiClus 0.4.".to_string(),
        );
    }

    // The proposal.
    let mut job = format!(
        "# SayukiClus job, converted by `sayukiclus dev migrate` from the 0.4 project\n# in {PROJECT_FILE} ({}).\n# `sayukiclus check` reads it back; `sayukiclus go` runs the next step.\nschema = 1\n\n[molecule]\nstructure = {}\n",
        if migration.template.is_empty() { "no template" } else { &migration.template },
        toml_string(&structure)
    );
    for line in &molecule {
        job.push_str(line);
        job.push('\n');
    }
    match solvent {
        Some(solvent) => job.push_str(&format!(
            "solvent = {}\n",
            toml_string(&solvent_name(Some(solvent)))
        )),
        None => job.push_str("# gas phase: the project used no solvent\n"),
    }
    job.push_str(&format!(
        "\n[route]\npreset = {}\nadvance = \"review\"  # stop after every step until the next `sayukiclus go`\n",
        toml_string(preset_name(preset))
    ));
    for step in &steps {
        job.push('\n');
        job.push_str(step);
    }
    if !final_lines.is_empty() {
        job.push_str(&format!("\n[final]\n{}\n", final_lines.join("\n")));
    }
    if !thermo_lines.is_empty() {
        job.push_str(&format!("\n[thermo]\n{}\n", thermo_lines.join("\n")));
    }

    // The whole proposal must load as a job, or it is a problem like any other.
    if problems.is_empty() {
        if let Err(error) = Job::from_text(dir, &job, site.clone()) {
            problems.push(format!("the proposed job.toml does not load: {error}"));
        }
    }
    migration.job_text = Some(job);
    migration.notes = notes;
    migration.problems = problems;
    Ok(migration)
}

/// Writes the proposal of a convertible project as `dir/job.toml`.
pub fn write(dir: &Path, migration: &Migration, force: bool) -> Result<PathBuf> {
    let Some(text) = migration
        .job_text
        .as_deref()
        .filter(|_| migration.convertible())
    else {
        return Err(SayukiError::new(format!(
            "{} cannot be converted without a person",
            dir.display()
        )));
    };
    let path = dir.join(JOB_FILE);
    if path.exists() && !force {
        return Err(SayukiError::new(format!(
            "{} already exists; pass --force to replace it",
            path.display()
        )));
    }
    atomic_write(&path, text.as_bytes())?;
    Ok(path)
}

// ---------------------------------------------------------------------------
// The 0.4 menu's defaults.

/// Converts the 0.4 menu's `~/.sayukiclus/defaults.toml` into `site.toml` in the
/// same directory, once: only while there is no `site.toml` there. The old file is
/// left alone, so a 0.4 binary installed beside 1.0 still finds it. Returns the
/// two paths when it wrote, `None` when there was nothing to do.
pub fn convert_menu_defaults() -> Result<Option<(PathBuf, PathBuf)>> {
    let Some(user) = user_dir() else {
        return Ok(None);
    };
    let defaults = user.join(MENU_DEFAULTS_FILE);
    if !defaults.is_file() || user.join(SITE_FILE).exists() {
        return Ok(None);
    }
    let table = read_table(&defaults)?;
    let Some(changes) = site_from_menu_defaults(&table)
        .map_err(|error| SayukiError::new(format!("{}: {error}", defaults.display())))?
    else {
        return Ok(None);
    };
    let header = format!(
        "# SayukiClus site settings, converted from {MENU_DEFAULTS_FILE}, which the 0.4 menu saved.\n# `sayukiclus site show` prints them with any other source.\n"
    );
    let (site, _) = update_user_site(&changes, &header, false)?;
    Ok(Some((defaults, site)))
}

// The menu saved one `[cluster]` table: scheduler, queue, account, cores,
// memory_gb, walltime, and a load line for each program. Empty text was a setting
// left unset. A file without the table saved nothing.
fn site_from_menu_defaults(table: &toml::Table) -> Result<Option<SiteFile>> {
    let Some(kind) = text(table, "cluster", &["scheduler"]) else {
        return Ok(None);
    };
    let kind = match kind.to_ascii_lowercase().as_str() {
        "local" | "none" => SchedulerKind::Local,
        "slurm" => SchedulerKind::Slurm,
        "pbs" | "torque" => SchedulerKind::Pbs,
        other => {
            return Err(SayukiError::new(format!(
                "[cluster] scheduler {other} is not local, slurm, or pbs"
            )))
        }
    };
    let count = |key: &str| {
        value(table, "cluster", &[key])
            .and_then(toml::Value::as_integer)
            .and_then(|number| u32::try_from(number).ok())
            .filter(|number| *number > 0)
    };
    let mut programs = BTreeMap::new();
    for (program, key) in [
        (Program::Gaussian, "gaussian_load"),
        (Program::Orca, "orca_load"),
        (Program::Crest, "crest_load"),
    ] {
        if let Some(load) = text(table, "cluster", &[key]) {
            programs.insert(
                program,
                ProgramSection {
                    load: Some(load),
                    command: None,
                },
            );
        }
    }
    Ok(Some(SiteFile {
        schema: SITE_SCHEMA,
        scheduler: Some(SchedulerSection {
            kind: Some(kind),
            queue: text(table, "cluster", &["queue"]),
            account: text(table, "cluster", &["account"]),
            cores: count("cores"),
            memory_gb: count("memory_gb"),
            walltime: text(table, "cluster", &["walltime"]),
            ..SchedulerSection::default()
        }),
        programs,
        ..SiteFile::default()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const STANDARD_GAUSSIAN: &str =
        include_str!("../../../../examples/lab-production/templates/gaussian-pbe0-631gdp-dcm.gjf");
    const STANDARD_ORCA: &str = include_str!(
        "../../../../examples/lab-production/templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp"
    );

    // The standard templates become the built-in methods, with the solvent taken
    // out for the job to put back.
    #[test]
    fn standard_templates_become_keywords_and_a_solvent() {
        let mut notes = Vec::new();
        let mut problems = Vec::new();
        let gaussian =
            gaussian_template_method(STANDARD_GAUSSIAN, "dft.gjf", &mut notes, &mut problems)
                .unwrap();
        assert_eq!(
            gaussian,
            GaussianMethod {
                keywords: super::super::method::BUILTIN_GAUSSIAN.to_string(),
                solvent: Some("Dichloromethane".to_string()),
                opt: true,
                freq: true,
            }
        );
        let orca = orca_template_method(STANDARD_ORCA, "sp.inp", &mut problems).unwrap();
        assert_eq!(
            orca,
            OrcaMethod {
                keywords: super::super::method::BUILTIN_ORCA.to_string(),
                solvent: Some("CH2Cl2".to_string()),
            }
        );
        assert!(notes.is_empty(), "{notes:?}");
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn what_keywords_cannot_hold_is_a_problem() {
        let mut notes = Vec::new();
        let mut problems = Vec::new();
        let gjf = "%OldChk=a.chk\n#P B3LYP/gen Opt=(MaxCycles=50) Freq\n\ntitle\n\n0 1\n{coordinates}\n\nC 0\n6-31G(d)\n****\n\n";
        let method = gaussian_template_method(gjf, "a.gjf", &mut notes, &mut problems).unwrap();
        assert_eq!(method.keywords, "B3LYP/gen");
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains("Opt=(MaxCycles=50)"), "{notes:?}");
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems[0].contains("%OldChk"), "{problems:?}");
        assert!(
            problems[1].contains("after the coordinates"),
            "{problems:?}"
        );

        let mut problems = Vec::new();
        let inp = "! r2SCAN-3c CPCM(water) Opt\n%scf maxiter 500 end\n* xyz 0 1\nH 0 0 0\n*\n";
        let method = orca_template_method(inp, "a.inp", &mut problems).unwrap();
        assert_eq!(method.keywords, "r2SCAN-3c");
        assert_eq!(method.solvent.as_deref(), Some("water"));
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems[0].contains("single point"), "{problems:?}");
        assert!(problems[1].contains("%scf"), "{problems:?}");
    }

    #[test]
    fn memory_reads_in_whole_gigabytes() {
        assert_eq!(memory_gb("240G"), Some(240));
        assert_eq!(memory_gb("240gb"), Some(240));
        assert_eq!(memory_gb("4500MB"), Some(5));
        assert_eq!(memory_gb("1T"), Some(1024));
        assert_eq!(memory_gb("lots"), None);
        assert_eq!(memory_gb("240"), None);
    }

    #[test]
    fn menu_defaults_become_site_settings() {
        let table = toml::from_str::<toml::Table>(
            "[cluster]\nscheduler = \"slurm\"\nqueue = \"cpu\"\naccount = \"\"\nwalltime = \"48:00:00\"\ngaussian_load = \"module load gaussian\"\norca_load = \"\"\ncrest_load = \"\"\ncores = 24\nmemory_gb = 240\n",
        )
        .unwrap();
        let site = site_from_menu_defaults(&table).unwrap().unwrap();
        let scheduler = site.scheduler.unwrap();
        assert_eq!(scheduler.kind, Some(SchedulerKind::Slurm));
        assert_eq!(scheduler.queue.as_deref(), Some("cpu"));
        assert_eq!(scheduler.account, None);
        assert_eq!(scheduler.cores, Some(24));
        assert_eq!(scheduler.memory_gb, Some(240));
        assert_eq!(site.programs.len(), 1);
        assert_eq!(
            site.programs[&Program::Gaussian].load.as_deref(),
            Some("module load gaussian")
        );
        let empty = toml::from_str::<toml::Table>("[other]\nx = 1\n").unwrap();
        assert!(site_from_menu_defaults(&empty).unwrap().is_none());
    }
}
