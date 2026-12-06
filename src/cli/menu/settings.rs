use sayuki_core::Result;
use sayuki_engine::config::edit::{
    replace_in_file, set_config_value, set_first_config_value, ConfigScalar,
};
use sayuki_engine::config::SayukiConfig;
use sayuki_engine::doctor::{module_system_present, prelude_module_lines, stage_program_ready};
use sayuki_engine::project::ProjectDefinition;
use sayuki_engine::run::{parse_run_scheduler, RunScheduler};
use sayuki_engine::text_file::read_user_text;
use std::env;
use std::path::{Path, PathBuf};

// The handful of decisions a person actually makes about a project, mapped onto
// the task files that hold them. The files stay the durable state: nothing here is
// stored anywhere else, so a value set in the menu is what `sayukiclus check`,
// `plan`, and a hand edit all see, and the menu reads the files back on every
// screen. One charge lives in three files, one solvent in three spellings across
// three programs, and that fan-out is this module's reason to exist.
#[derive(Clone, Debug)]
pub(super) struct StageFile {
    pub(super) stage: String,
    pub(super) config: PathBuf,
}

#[derive(Clone, Debug, Default)]
pub(super) struct ProjectFiles {
    pub(super) project: PathBuf,
    pub(super) crest: Option<StageFile>,
    pub(super) gaussian: Option<StageFile>,
    pub(super) orca: Option<StageFile>,
    pub(super) combine: Option<PathBuf>,
    pub(super) crest_toml: Option<PathBuf>,
    pub(super) gaussian_template: Option<PathBuf>,
    pub(super) orca_template: Option<PathBuf>,
}

impl ProjectFiles {
    // Stages are recognised by what they run, not by name, so a project a user
    // renamed or trimmed still works. Paths are relative to the project root, where
    // the menu stays while a project is open.
    pub(super) fn discover(project: &ProjectDefinition) -> Result<Self> {
        let mut files = Self {
            project: project.path.clone(),
            ..Self::default()
        };
        for stage in &project.stages {
            if stage.command == "thermo combine" {
                files.combine = Some(stage.config_path.clone());
            }
            if stage.command != "workflow" {
                continue;
            }
            let config = SayukiConfig::load(&stage.config_path)?;
            let file = StageFile {
                stage: stage.name.clone(),
                config: stage.config_path.clone(),
            };
            if config.workflow_source()?.as_deref() == Some("sample") {
                files.crest_toml = config
                    .get_string_value("crest", &["input"])?
                    .map(Into::into);
                files.crest = Some(file);
                continue;
            }
            match config.get_string_value("run", &["backend"])?.as_deref() {
                Some("gaussian") => {
                    files.gaussian_template = config
                        .get_string_value("gaussian", &["template"])?
                        .map(Into::into);
                    files.gaussian = Some(file);
                }
                Some("orca") => {
                    files.orca_template = config
                        .get_string_value("orca", &["template"])?
                        .map(Into::into);
                    files.orca = Some(file);
                }
                _ => {}
            }
        }
        Ok(files)
    }

    pub(super) fn has_queue_stages(&self) -> bool {
        self.crest.is_some() || self.gaussian.is_some() || self.orca.is_some()
    }
}

// Program spellings differ on purpose. Gaussian's come from the SCRF keyword list,
// ORCA's from its solvent table (SMD-capable entries only), and CREST takes xTB's
// ALPB names, whose list excludes several common solvents, which is why this is a
// short table of solvents all three share. `dichloromethane` is the spelling the
// project's CREST template was validated with.
pub(super) struct Solvent {
    pub(super) name: &'static str,
    gaussian: &'static str,
    orca: &'static str,
    crest: &'static str,
}

pub(super) const SOLVENTS: &[Solvent] = &[
    Solvent {
        name: "Dichloromethane",
        gaussian: "Dichloromethane",
        orca: "CH2Cl2",
        crest: "dichloromethane",
    },
    Solvent {
        name: "Water",
        gaussian: "Water",
        orca: "water",
        crest: "water",
    },
    Solvent {
        name: "Methanol",
        gaussian: "Methanol",
        orca: "methanol",
        crest: "methanol",
    },
    Solvent {
        name: "Acetonitrile",
        gaussian: "Acetonitrile",
        orca: "acetonitrile",
        crest: "acetonitrile",
    },
    Solvent {
        name: "Chloroform",
        gaussian: "Chloroform",
        orca: "chloroform",
        crest: "chcl3",
    },
    Solvent {
        name: "Toluene",
        gaussian: "Toluene",
        orca: "toluene",
        crest: "toluene",
    },
    Solvent {
        name: "Tetrahydrofuran",
        gaussian: "TetraHydroFuran",
        orca: "THF",
        crest: "thf",
    },
    Solvent {
        name: "DMSO",
        gaussian: "DiMethylSulfoxide",
        orca: "DMSO",
        crest: "dmso",
    },
];

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct ClusterSettings {
    pub(super) scheduler: RunScheduler,
    pub(super) queue: String,
    pub(super) account: String,
    pub(super) cores: usize,
    pub(super) memory_gb: usize,
    pub(super) walltime: String,
    pub(super) gaussian_load: String,
    pub(super) orca_load: String,
    pub(super) crest_load: String,
}

impl ClusterSettings {
    // Starting values are the generated project's own, except where they would stop
    // a job on this machine; see `starting_load`.
    pub(super) fn starting_values() -> Self {
        Self {
            scheduler: detect_scheduler(),
            queue: "cpu".to_string(),
            account: String::new(),
            cores: 24,
            memory_gb: 240,
            walltime: "48:00:00".to_string(),
            gaussian_load: starting_load("g16", "gaussian"),
            orca_load: starting_load("orca", "orca"),
            crest_load: starting_load("crest", "crest"),
        }
    }

    // A saved profile or a job script can carry `module` lines from another machine.
    // On one with no module system those lines would end every job at once.
    pub(super) fn drop_unusable_loads(&mut self) {
        if module_system_present() {
            return;
        }
        for load in [
            &mut self.gaussian_load,
            &mut self.orca_load,
            &mut self.crest_load,
        ] {
            let dead = prelude_module_lines(load)
                .into_iter()
                .map(str::to_string)
                .collect::<Vec<_>>();
            *load = load
                .lines()
                .filter(|line| !dead.iter().any(|item| item == line.trim()))
                .collect::<Vec<_>>()
                .join("\n");
        }
    }

    pub(super) fn summary(&self) -> String {
        match self.scheduler {
            RunScheduler::Local => "runs on this machine".to_string(),
            scheduler => format!(
                "{} queue {}, {} cores, {} GB, {}",
                scheduler.as_str(),
                display_or_none(&self.queue),
                self.cores,
                self.memory_gb,
                self.walltime
            ),
        }
    }
}

// A `module load` guess only helps where modules exist and the program is not
// already there. Anywhere else it is a line that stops the job.
fn starting_load(program: &str, module: &str) -> String {
    if !stage_program_ready(program) && module_system_present() {
        format!("module load {}", module)
    } else {
        String::new()
    }
}

pub(super) fn display_or_none(value: &str) -> &str {
    if value.is_empty() {
        "(not set)"
    } else {
        value
    }
}

fn detect_scheduler() -> RunScheduler {
    let on_path = |program: &str| {
        env::var_os("PATH")
            .is_some_and(|paths| env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
    };
    if on_path("sbatch") {
        RunScheduler::Slurm
    } else if on_path("qsub") {
        RunScheduler::Pbs
    } else {
        RunScheduler::Local
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct GaussianLevel {
    pub(super) method: String,
    pub(super) basis: String,
    // The value of EmpiricalDispersion=, empty when the route has none.
    pub(super) dispersion: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct OrcaLevel {
    pub(super) method: String,
    // Empty for a composite method such as r2SCAN-3c.
    pub(super) basis: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Sampling {
    pub(super) temperature: String,
    // The value of CREST's -mdlen, or None to let CREST choose.
    pub(super) length: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct ChemistrySettings {
    pub(super) charge: i64,
    pub(super) multiplicity: i64,
    pub(super) solvent: String,
    pub(super) gaussian: Option<GaussianLevel>,
    pub(super) orca: Option<OrcaLevel>,
    pub(super) sampling: Option<Sampling>,
}

impl GaussianLevel {
    pub(super) fn label(&self) -> String {
        format!("{}/{}", self.method_with_dispersion(), self.basis)
    }

    fn method_with_dispersion(&self) -> String {
        if self.dispersion.is_empty() {
            self.method.clone()
        } else {
            format!("{}-{}", self.method, self.dispersion)
        }
    }
}

impl OrcaLevel {
    pub(super) fn label(&self) -> String {
        if self.basis.is_empty() {
            self.method.clone()
        } else {
            format!("{}/{}", self.method, self.basis)
        }
    }
}

fn file_text(path: Option<&PathBuf>) -> String {
    path.and_then(|path| read_user_text(path).ok())
        .map(|decoded| decoded.text)
        .unwrap_or_default()
}

fn captured(text: &str, pattern: &str) -> Option<String> {
    let pattern = regex::Regex::new(pattern).ok()?;
    pattern
        .captures(text)
        .and_then(|caps| caps.get(1))
        .map(|item| item.as_str().to_string())
}

const GAUSSIAN_ROUTE: &str = r"(?im)^#\S*\s+(\S+)/(\S+)";
const GAUSSIAN_DISPERSION: &str = r"(?i)EmpiricalDispersion=([A-Za-z0-9]+)";
const ORCA_KEYWORD_LINE: &str = r"(?m)^!\s*(.*)$";

// ORCA's first keywords can be a method and basis or a composite method alone, so
// the second word counts as a basis unless it is a keyword of the standard template
// family. A template with neither shape shows no level rather than a wrong one.
const ORCA_NON_BASIS_KEYWORDS: &[&str] = &[
    "tightscf",
    "verytightscf",
    "normalscf",
    "xyzfile",
    "opt",
    "tightopt",
    "freq",
    "numfreq",
    "sp",
    "rijcosx",
    "rij",
    "rijk",
    "d3bj",
    "d4",
    "slowconv",
    "kdiis",
];

fn read_gaussian_level(text: &str) -> Option<GaussianLevel> {
    let pattern = regex::Regex::new(GAUSSIAN_ROUTE).ok()?;
    let caps = pattern.captures(text)?;
    Some(GaussianLevel {
        method: caps[1].to_string(),
        basis: caps[2].to_string(),
        dispersion: captured(text, GAUSSIAN_DISPERSION).unwrap_or_default(),
    })
}

fn read_orca_level(text: &str) -> Option<OrcaLevel> {
    let line = captured(text, ORCA_KEYWORD_LINE)?;
    let mut words = line.split_whitespace();
    let method = words.next()?.to_string();
    let basis = words
        .next()
        .filter(|word| !ORCA_NON_BASIS_KEYWORDS.contains(&word.to_ascii_lowercase().as_str()))
        .unwrap_or_default()
        .to_string();
    Some(OrcaLevel { method, basis })
}

// -mdlen and its short form -len are the only length flags CREST has, and everything
// else in `args` belongs to the user.
fn crest_length_in(args: &str) -> Option<String> {
    let words = args.split_whitespace().collect::<Vec<_>>();
    words
        .windows(2)
        .find(|pair| matches!(pair[0], "-mdlen" | "-len"))
        .map(|pair| pair[1].to_string())
}

fn with_crest_length(args: &str, length: Option<&str>) -> String {
    let mut kept = Vec::new();
    let mut words = args.split_whitespace();
    while let Some(word) = words.next() {
        if matches!(word, "-mdlen" | "-len") {
            words.next();
        } else {
            kept.push(word);
        }
    }
    if let Some(length) = length {
        kept.extend(["-mdlen", length]);
    }
    kept.join(" ")
}

pub(super) fn load_chemistry(files: &ProjectFiles) -> Result<ChemistrySettings> {
    let crest_toml = file_text(files.crest_toml.as_ref());
    let gaussian_text = file_text(files.gaussian_template.as_ref());
    let orca_text = file_text(files.orca_template.as_ref());
    let mut charge = None;
    let mut multiplicity = None;
    for stage in [&files.gaussian, &files.orca].into_iter().flatten() {
        let config = SayukiConfig::load(&stage.config)?;
        charge = charge.or(config.get_string_value("run", &["charge"]).ok().flatten());
        multiplicity = multiplicity.or(config
            .get_string_value("run", &["multiplicity"])
            .ok()
            .flatten());
    }
    let charge = charge
        .or_else(|| captured(&crest_toml, r"(?m)^\s*chrg\s*=\s*(-?\d+)"))
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let multiplicity = multiplicity
        .and_then(|value| value.parse().ok())
        .or_else(|| {
            captured(&crest_toml, r"(?m)^\s*uhf\s*=\s*(\d+)")
                .and_then(|value| value.parse::<i64>().ok())
                .map(|uhf| uhf + 1)
        })
        .unwrap_or(1);
    // A project started from existing structures has no CREST input to read.
    let crest_solvent = captured(&crest_toml, r#"(?m)^\s*alpb\s*=\s*"([^"]*)""#);
    let gaussian_solvent = captured(&gaussian_text, GAUSSIAN_SOLVENT);
    let solvent = crest_solvent
        .as_deref()
        .and_then(|raw| {
            SOLVENTS
                .iter()
                .find(|item| item.crest.eq_ignore_ascii_case(raw))
        })
        .or_else(|| {
            let raw = gaussian_solvent.as_deref()?;
            SOLVENTS
                .iter()
                .find(|item| item.gaussian.eq_ignore_ascii_case(raw))
        })
        .map(|item| item.name.to_string())
        .or(crest_solvent)
        .or(gaussian_solvent)
        .unwrap_or_default();
    let sampling = match &files.crest {
        Some(stage) => captured(&crest_toml, CREST_TEMPERATURE).map(|temperature| {
            let args = SayukiConfig::load(&stage.config)
                .ok()
                .and_then(|config| config.get_string_value("crest", &["args"]).ok().flatten())
                .unwrap_or_default();
            Sampling {
                temperature,
                length: crest_length_in(&args),
            }
        }),
        None => None,
    };
    Ok(ChemistrySettings {
        charge,
        multiplicity,
        solvent,
        gaussian: read_gaussian_level(&gaussian_text),
        orca: read_orca_level(&orca_text),
        sampling,
    })
}

const GAUSSIAN_SOLVENT: &str = r"(?i)Solvent=([A-Za-z0-9-]+)";
const ORCA_SOLVENT: &str = r#"(?i)SMDsolvent\s+"([^"]*)""#;
const CREST_TEMPERATURE: &str = r"(?m)^\s*temp\s*=\s*([0-9.]+)";

// Records of what was computed live beside the templates that decide it: labels that
// end up in every final XYZ comment, and stage summaries. They are rebuilt from the
// templates rather than edited, so no change can leave them out of step.
fn refresh_descriptions(files: &ProjectFiles) -> Result<()> {
    let gaussian_text = file_text(files.gaussian_template.as_ref());
    let orca_text = file_text(files.orca_template.as_ref());
    let gaussian = read_gaussian_level(&gaussian_text);
    let orca = read_orca_level(&orca_text);
    if let (Some(path), Some(level)) = (&files.combine, &orca) {
        let solvent = captured(&orca_text, ORCA_SOLVENT)
            .map(|name| format!("/SMD-{}", name))
            .unwrap_or_default();
        let label = format!("E_ORCA({}{})", level.label(), solvent);
        set_config_value(
            path,
            "thermo",
            &["sp_method_label"],
            "sp_method_label",
            ConfigScalar::Text(&label),
        )?;
    }
    if let (Some(path), Some(level)) = (&files.combine, &gaussian) {
        let solvent = captured(&gaussian_text, GAUSSIAN_SOLVENT)
            .map(|name| format!("/IEFPCM-{}", name))
            .unwrap_or_default();
        let label = format!("Gcorr_Gaussian({}{})", level.label(), solvent);
        set_config_value(
            path,
            "thermo",
            &["correction_method_label"],
            "correction_method_label",
            ConfigScalar::Text(&label),
        )?;
    }
    let mut summaries = Vec::new();
    if let (Some(stage), Some(level)) = (&files.gaussian, &gaussian) {
        summaries.push((
            stage,
            format!("Gaussian {} optfreq for selected conformers", level.label()),
        ));
    }
    if let (Some(stage), Some(level)) = (&files.orca, &orca) {
        summaries.push((stage, format!("ORCA {} single points", level.label())));
    }
    if let (Some(stage), Some(temperature)) = (
        &files.crest,
        captured(&file_text(files.crest_toml.as_ref()), CREST_TEMPERATURE),
    ) {
        summaries.push((
            stage,
            format!(
                "CREST/GFN2-xTB sampling at {} K and population cleanup",
                temperature
            ),
        ));
    }
    for (stage, summary) in summaries {
        set_config_value(
            &files.project,
            &format!("stage.{}", stage.stage),
            &["summary"],
            "summary",
            ConfigScalar::Text(&summary),
        )?;
    }
    Ok(())
}

pub(super) fn write_gaussian_level(files: &ProjectFiles, level: &GaussianLevel) -> Result<()> {
    let Some(path) = &files.gaussian_template else {
        return Ok(());
    };
    replace_in_file(
        path,
        r"(?im)^(#\S*\s+)\S+/\S+",
        &format!("${{1}}{}/{}", literal(&level.method), literal(&level.basis)),
    )?;
    replace_in_file(path, r"(?i)[ \t]*EmpiricalDispersion=[A-Za-z0-9]+", "")?;
    if !level.dispersion.is_empty() {
        replace_in_file(
            path,
            r"(?im)^(#\S*\s+\S+/\S+)",
            &format!("${{1}} EmpiricalDispersion={}", literal(&level.dispersion)),
        )?;
    }
    // The title goes into every Gaussian log, where a stale method misleads.
    replace_in_file(
        path,
        r"(?m)^SayukiClus \S+ optfreq",
        &format!(
            "SayukiClus {} optfreq",
            literal(&level.method_with_dispersion())
        ),
    )?;
    refresh_descriptions(files)
}

pub(super) fn write_orca_level(files: &ProjectFiles, level: &OrcaLevel) -> Result<()> {
    let Some(path) = &files.orca_template else {
        return Ok(());
    };
    let Some(old) = read_orca_level(&file_text(Some(path))) else {
        return Ok(());
    };
    let pattern = if old.basis.is_empty() {
        format!(r"(?m)^(!\s*){}", regex::escape(&old.method))
    } else {
        format!(
            r"(?m)^(!\s*){}\s+{}",
            regex::escape(&old.method),
            regex::escape(&old.basis)
        )
    };
    let words = if level.basis.is_empty() {
        literal(&level.method)
    } else {
        format!("{} {}", literal(&level.method), literal(&level.basis))
    };
    replace_in_file(path, &pattern, &format!("${{1}}{}", words))?;
    refresh_descriptions(files)
}

pub(super) fn write_sampling_temperature(files: &ProjectFiles, kelvin: f64) -> Result<()> {
    let (Some(stage), Some(path)) = (&files.crest, &files.crest_toml) else {
        return Ok(());
    };
    // The cleanup after sampling weighs conformers at the temperature they were
    // sampled at, so the two values move together.
    replace_in_file(
        path,
        r"(?m)^(\s*temp\s*=\s*)[0-9.]+",
        &format!("${{1}}{}", kelvin),
    )?;
    replace_in_file(
        &stage.config,
        r"(?m)^(temperature\s*=\s*)[0-9.]+",
        &format!("${{1}}{}", kelvin),
    )?;
    refresh_descriptions(files)
}

pub(super) fn write_sampling_length(files: &ProjectFiles, length: Option<&str>) -> Result<()> {
    let Some(stage) = &files.crest else {
        return Ok(());
    };
    let args = SayukiConfig::load(&stage.config)?
        .get_string_value("crest", &["args"])?
        .unwrap_or_default();
    set_config_value(
        &stage.config,
        "crest",
        &["args"],
        "args",
        ConfigScalar::Text(&with_crest_length(&args, length)),
    )
}

// `$` starts a group reference in a regex replacement.
fn literal(text: &str) -> String {
    text.replace('$', "$$")
}

pub(super) fn load_cluster(files: &ProjectFiles) -> Result<ClusterSettings> {
    let mut cluster = ClusterSettings::starting_values();
    let stages = [
        (&files.gaussian, "resources.gaussian"),
        (&files.orca, "resources.orca"),
        (&files.crest, "resources.crest"),
    ];
    let mut scheduler_read = false;
    for (stage, resources) in stages {
        let Some(stage) = stage else {
            continue;
        };
        let config = SayukiConfig::load(&stage.config)?;
        let prelude = config.get_string_value("scheduler", &["prelude", "module_load"])?;
        if let Some(load) = prelude {
            match resources {
                "resources.gaussian" => cluster.gaussian_load = load,
                "resources.orca" => cluster.orca_load = load,
                _ => cluster.crest_load = load,
            }
        }
        if scheduler_read {
            continue;
        }
        let Some(kind) = config.get_string_value("scheduler", &["kind", "scheduler"])? else {
            continue;
        };
        scheduler_read = true;
        cluster.scheduler = parse_run_scheduler(&kind)?;
        if let Some(queue) = config.get_string_value("scheduler", &["queue", "partition"])? {
            cluster.queue = queue;
        }
        if let Some(account) = config.get_string_value("scheduler", &["account", "project"])? {
            cluster.account = account;
        }
        if let Some(cores) = config.get_usize_value(resources, &["cores_per_job"])? {
            cluster.cores = cores;
        }
        if let Some(memory) = config.get_string_value(resources, &["memory_per_job"])? {
            let digits = memory.trim_end_matches(|ch: char| ch.is_ascii_alphabetic());
            cluster.memory_gb = digits.parse().unwrap_or(cluster.memory_gb);
        }
        if let Some(walltime) = config.get_string_value(resources, &["walltime"])? {
            cluster.walltime = walltime;
        }
    }
    Ok(cluster)
}

pub(super) fn write_charge_spin(
    files: &ProjectFiles,
    charge: i64,
    multiplicity: i64,
) -> Result<()> {
    for stage in [&files.gaussian, &files.orca].into_iter().flatten() {
        set_config_value(
            &stage.config,
            "run",
            &["charge"],
            "charge",
            ConfigScalar::Integer(charge),
        )?;
        set_config_value(
            &stage.config,
            "run",
            &["multiplicity"],
            "multiplicity",
            ConfigScalar::Integer(multiplicity),
        )?;
    }
    if let Some(path) = &files.crest_toml {
        set_first_config_value(path, "chrg", ConfigScalar::Integer(charge))?;
        set_first_config_value(path, "uhf", ConfigScalar::Integer(multiplicity - 1))?;
    }
    Ok(())
}

// Returns the templates with no solvent line to change. A template someone rewrote
// for the gas phase, say, must not end up disagreeing with the others in silence.
pub(super) fn write_solvent(files: &ProjectFiles, solvent: &Solvent) -> Result<Vec<PathBuf>> {
    let mut unchanged = Vec::new();
    if let Some(path) = &files.crest_toml {
        if !replace_in_file(
            path,
            r#"(?m)^(\s*alpb\s*=\s*)"[^"]*""#,
            &format!("${{1}}\"{}\"", solvent.crest),
        )? {
            unchanged.push(path.clone());
        }
    }
    if let Some(path) = &files.gaussian_template {
        if !replace_in_file(
            path,
            r"(?i)Solvent=[A-Za-z0-9-]+",
            &format!("Solvent={}", solvent.gaussian),
        )? {
            unchanged.push(path.clone());
        }
        // The title goes into every Gaussian log, where a stale solvent misleads.
        replace_in_file(
            path,
            r"(?m)^(SayukiClus .* IEFPCM) \S+$",
            &format!("${{1}} {}", solvent.name),
        )?;
    }
    if let Some(path) = &files.orca_template {
        if !replace_in_file(
            path,
            r#"(?i)SMDsolvent\s+"[^"]*""#,
            &format!("SMDsolvent \"{}\"", solvent.orca),
        )? {
            unchanged.push(path.clone());
        }
    }
    refresh_descriptions(files)?;
    Ok(unchanged)
}

fn write_scheduler(config: &Path, cluster: &ClusterSettings, load: &str) -> Result<()> {
    let fields = [
        ("kind", cluster.scheduler.as_str()),
        ("queue", cluster.queue.as_str()),
        ("account", cluster.account.as_str()),
        ("prelude", load),
    ];
    for (key, value) in fields {
        set_config_value(config, "scheduler", &[key], key, ConfigScalar::Text(value))?;
    }
    Ok(())
}

fn write_resources(config: &Path, section: &str, cluster: &ClusterSettings) -> Result<()> {
    set_config_value(
        config,
        section,
        &["cores_per_job"],
        "cores_per_job",
        ConfigScalar::Integer(cluster.cores as i64),
    )?;
    set_config_value(
        config,
        section,
        &["memory_per_job"],
        "memory_per_job",
        ConfigScalar::Text(&format!("{}G", cluster.memory_gb)),
    )?;
    set_config_value(
        config,
        section,
        &["walltime"],
        "walltime",
        ConfigScalar::Text(&cluster.walltime),
    )
}

// CREST requires routes * threads to equal the total exactly, so the route count
// drops to the largest divisor of the core count, at most the template's 12.
fn crest_routes(cores: usize) -> usize {
    (1..=12)
        .rev()
        .find(|routes| cores.is_multiple_of(*routes))
        .unwrap_or(1)
}

// Program memory sits below the job's limit because the scheduler kills on the
// process total, and these programs use more than the figure they are given.
// Gaussian's %Mem covers its main arrays only; the ORCA manual advises %maxcore at
// about 75% of physical memory per core.
fn gaussian_memory_gb(memory_gb: usize) -> usize {
    (memory_gb * 9 / 10).max(1)
}

fn orca_maxcore_mb(memory_gb: usize, cores: usize) -> usize {
    (memory_gb * 1024 * 3 / 4 / cores.max(1)).max(1)
}

pub(super) fn write_cluster(files: &ProjectFiles, cluster: &ClusterSettings) -> Result<()> {
    let stages = [
        (&files.crest, "resources.crest", &cluster.crest_load),
        (
            &files.gaussian,
            "resources.gaussian",
            &cluster.gaussian_load,
        ),
        (&files.orca, "resources.orca", &cluster.orca_load),
    ];
    for (stage, resources, load) in stages {
        let Some(stage) = stage else {
            continue;
        };
        write_scheduler(&stage.config, cluster, load)?;
        write_resources(&stage.config, resources, cluster)?;
        set_config_value(
            &files.project,
            &format!("stage.{}", stage.stage),
            &["scheduler"],
            "scheduler",
            ConfigScalar::Text(cluster.scheduler.as_str()),
        )?;
    }
    if let Some(stage) = &files.crest {
        let routes = crest_routes(cluster.cores);
        set_config_value(
            &stage.config,
            "crest",
            &["mtd_routes"],
            "mtd_routes",
            ConfigScalar::Integer(routes as i64),
        )?;
        set_config_value(
            &stage.config,
            "crest",
            &["threads_per_route"],
            "threads_per_route",
            ConfigScalar::Integer((cluster.cores / routes) as i64),
        )?;
    }
    if let Some(stage) = &files.gaussian {
        set_config_value(
            &stage.config,
            "gaussian",
            &["mem"],
            "mem",
            ConfigScalar::Text(&format!("{}GB", gaussian_memory_gb(cluster.memory_gb))),
        )?;
    }
    if let Some(path) = &files.orca_template {
        replace_in_file(
            path,
            r"(?im)^(\s*%maxcore\s+)\d+",
            &format!(
                "${{1}}{}",
                orca_maxcore_mb(cluster.memory_gb, cluster.cores)
            ),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crest_length_only_touches_its_own_flag() {
        assert_eq!(
            crest_length_in("-mdlen 10000 --noreftopo"),
            Some("10000".to_string())
        );
        assert_eq!(crest_length_in("-len x0.5"), Some("x0.5".to_string()));
        assert_eq!(crest_length_in("--noreftopo"), None);
        assert_eq!(
            with_crest_length("-mdlen 10000 --noreftopo", None),
            "--noreftopo"
        );
        assert_eq!(
            with_crest_length("--noreftopo -len 5", Some("20")),
            "--noreftopo -mdlen 20"
        );
    }

    #[test]
    fn orca_levels_read_composite_methods() {
        let plain = read_orca_level("! wB97M-V def2-TZVPP TightSCF XYZFILE\n").unwrap();
        assert_eq!(plain.label(), "wB97M-V/def2-TZVPP");
        let composite = read_orca_level("! r2SCAN-3c TightSCF\n").unwrap();
        assert_eq!(composite.label(), "r2SCAN-3c");
    }

    #[test]
    fn gaussian_levels_read_the_route_line() {
        let level = read_gaussian_level(
            "%Mem=1GB\n#P PBE1PBE/6-31G(d,p) EmpiricalDispersion=GD3BJ Opt Freq\n",
        )
        .unwrap();
        assert_eq!(level.label(), "PBE1PBE-GD3BJ/6-31G(d,p)");
    }

    #[test]
    fn crest_routes_always_divide_the_core_count() {
        for cores in 1..=256 {
            let routes = crest_routes(cores);
            assert!(routes <= 12);
            assert_eq!(cores % routes, 0);
        }
        assert_eq!(crest_routes(96), 12);
        assert_eq!(crest_routes(32), 8);
        assert_eq!(crest_routes(17), 1);
    }

    #[test]
    fn program_memory_stays_inside_the_job_limit() {
        assert_eq!(gaussian_memory_gb(240), 216);
        assert_eq!(gaussian_memory_gb(1), 1);
        assert_eq!(orca_maxcore_mb(240, 24), 7680);
        assert!(orca_maxcore_mb(16, 32) * 32 <= 16 * 1024);
    }
}
