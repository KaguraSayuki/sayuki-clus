use super::ui::{Lang, Ui};
use sayuki_clus::config::edit::{
    replace_in_file, set_config_value, set_first_config_value, ConfigScalar,
};
use sayuki_clus::config::SayukiConfig;
use sayuki_clus::project::ProjectDefinition;
use sayuki_clus::run::{parse_run_scheduler, RunScheduler};
use sayuki_clus::text_file::read_user_text;
use sayuki_clus::Result;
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
    zh: &'static str,
    en: &'static str,
    gaussian: &'static str,
    orca: &'static str,
    crest: &'static str,
}

pub(super) const SOLVENTS: &[Solvent] = &[
    Solvent {
        zh: "二氯甲烷",
        en: "Dichloromethane",
        gaussian: "Dichloromethane",
        orca: "CH2Cl2",
        crest: "dichloromethane",
    },
    Solvent {
        zh: "水",
        en: "Water",
        gaussian: "Water",
        orca: "water",
        crest: "water",
    },
    Solvent {
        zh: "甲醇",
        en: "Methanol",
        gaussian: "Methanol",
        orca: "methanol",
        crest: "methanol",
    },
    Solvent {
        zh: "乙腈",
        en: "Acetonitrile",
        gaussian: "Acetonitrile",
        orca: "acetonitrile",
        crest: "acetonitrile",
    },
    Solvent {
        zh: "氯仿",
        en: "Chloroform",
        gaussian: "Chloroform",
        orca: "chloroform",
        crest: "chcl3",
    },
    Solvent {
        zh: "甲苯",
        en: "Toluene",
        gaussian: "Toluene",
        orca: "toluene",
        crest: "toluene",
    },
    Solvent {
        zh: "四氢呋喃",
        en: "Tetrahydrofuran",
        gaussian: "TetraHydroFuran",
        orca: "THF",
        crest: "thf",
    },
    Solvent {
        zh: "二甲基亚砜",
        en: "DMSO",
        gaussian: "DiMethylSulfoxide",
        orca: "DMSO",
        crest: "dmso",
    },
];

impl Solvent {
    pub(super) fn label(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::Zh => self.zh,
            Lang::En => self.en,
        }
    }
}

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
    // Starting values are the generated project's own, so pressing Enter through
    // the questions leaves a project equal to what `sayukiclus new` writes.
    pub(super) fn starting_values() -> Self {
        Self {
            scheduler: detect_scheduler(),
            queue: "cpu".to_string(),
            account: String::new(),
            cores: 24,
            memory_gb: 240,
            walltime: "48:00:00".to_string(),
            gaussian_load: "module load gaussian".to_string(),
            orca_load: "module load orca".to_string(),
            crest_load: "module load crest".to_string(),
        }
    }

    pub(super) fn summary(&self, ui: &Ui) -> String {
        match self.scheduler {
            RunScheduler::Local => ui.t("在这台机器上运行", "runs on this machine").to_string(),
            scheduler => format!(
                "{} {} {}, {} {}, {} GB, {}",
                scheduler.as_str(),
                ui.t("队列", "queue"),
                display_or_none(ui, &self.queue),
                self.cores,
                ui.t("核", "cores"),
                self.memory_gb,
                self.walltime
            ),
        }
    }
}

pub(super) fn display_or_none<'a>(ui: &'a Ui, value: &'a str) -> &'a str {
    if value.is_empty() {
        ui.t("（未设置）", "(not set)")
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
pub(super) struct ChemistrySettings {
    pub(super) charge: i64,
    pub(super) multiplicity: i64,
    pub(super) solvent: String,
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

pub(super) fn load_chemistry(files: &ProjectFiles, lang: Lang) -> Result<ChemistrySettings> {
    let crest_toml = file_text(files.crest_toml.as_ref());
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
    let raw = captured(&crest_toml, r#"(?m)^\s*alpb\s*=\s*"([^"]*)""#).unwrap_or_default();
    let solvent = SOLVENTS
        .iter()
        .find(|item| item.crest.eq_ignore_ascii_case(&raw))
        .map(|item| item.label(lang).to_string())
        .unwrap_or(raw);
    Ok(ChemistrySettings {
        charge,
        multiplicity,
        solvent,
    })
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
            &format!("${{1}} {}", solvent.en),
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
