//! `job.toml`, schema 1 (docs/v1-overhaul.zh.md, section 6.2).
//!
//! The file is the durable definition of one job: one system, one route. This module
//! owns its syntax and its meaning: the serde structures that mirror the file
//! (`JobFile`), and `JobFile::resolve`, which expands the route preset, applies the
//! file's overrides, and checks everything that can be checked without starting a
//! program. It does not read structure files or site settings; `Job::load` in the
//! parent module does that and calls in here.
//!
//! Field names are part of the user interface and of the 1.x contract (section 11):
//! rename nothing without a migration. Unknown fields are errors, so a typo in a
//! field name is caught rather than ignored.
//!
//! Presets and overrides. `[route] preset` names a route; each `[[step]]` then
//! overrides fields of the preset step with the same `name`, so a job that only
//! wants another DFT method writes a two-line step. With `preset = "custom"` the
//! steps are the whole route and each must say its `kind` and `program`.

use sayuki_core::evidence::{Program, Task};
use sayuki_core::gate::CheckSettings;
use sayuki_core::solvent::{find_solvent, Solvent};
use sayuki_core::{Result, SayukiError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SCHEMA: u32 = 1;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobFile {
    pub schema: u32,
    pub molecule: MoleculeSection,
    #[serde(default)]
    pub route: RouteSection,
    #[serde(default, rename = "step", skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<StepSection>,
    #[serde(default, rename = "final", skip_serializing_if = "Option::is_none")]
    pub final_energy: Option<FinalSection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checks: Option<ChecksSection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thermo: Option<ThermoSection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resources: Option<ResourcesSection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub results: Option<ResultsSection>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoleculeSection {
    /// `.xyz`, `.gjf`, `.com`, or `.inp`, relative to the job directory. A file with
    /// several structures starts at the first calculation step: there is nothing to
    /// sample.
    pub structure: String,
    /// Taken from a `.gjf`/`.inp` structure file when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charge: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub multiplicity: Option<i32>,
    /// One name for every program; see `sayuki_core::solvent`. Left out, or `gas`,
    /// means gas phase.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solvent: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Preset {
    Quick,
    #[default]
    Standard,
    Custom,
}

/// Review is the default for every preset (decision D11): a step's wrap-up never
/// starts the next step. `auto` must be written in `job.toml`; it advances only
/// when few enough structures are held (`max_held`), retries unconverged ones once
/// from their last geometry, and still never passes a held structure on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Advance {
    #[default]
    Review,
    Auto,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteSection {
    #[serde(default)]
    pub preset: Preset,
    #[serde(default)]
    pub advance: Advance,
    /// With `advance = "auto"`, the largest share of a step's structures that may
    /// be held for the route to go on by itself [default: 0.1].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_held: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepSection {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<Task>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<Program>,
    /// See `MethodChoice::parse`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep: Option<KeepSection>,
    /// Run only the N lowest-energy inputs first and stop for review, whatever the
    /// advance mode; the next `go` runs the rest (section 7.4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pilot: Option<u32>,
    /// Cores and memory for each calculation of this step, over `[resources]` and
    /// the site settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cores: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_gb: Option<u32>,
    /// Scheduler time limit for each calculation, such as `24:00:00`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub walltime: Option<String>,
    /// More command-line options for CREST or xTB, such as `-mquick`; see
    /// `program_options`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<String>,
}

/// `keep = "standard"`, or a table that starts from a preset and overrides numbers:
/// `keep = { preset = "standard", energy_window = 5.0 }`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum KeepSection {
    Preset(String),
    Table(KeepTable),
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeepTable {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    /// kcal/mol above the lowest structure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub energy_window: Option<f64>,
    /// Duplicate threshold on permutation-invariant RMSD, Å.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rmsd: Option<f64>,
    /// Duplicate threshold on energy, kcal/mol.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub energy_threshold: Option<f64>,
    /// Keep the lowest structures up to this cumulative Boltzmann population.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub population: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_structures: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinalSection {
    /// A sum of step energies, such as `sp.E + dft.Gcorr`.
    pub energy: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep: Option<KeepSection>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChecksSection {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topology: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bond_scale: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metal_bond_scale: Option<f64>,
    /// Cutoffs in Å for element pairs: `bonds = { "Pd-N" = 2.6 }`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub bonds: BTreeMap<String, f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imaginary: Option<bool>,
    /// Imaginary modes smaller than this, in cm⁻¹, are ignored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imaginary_cutoff: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spin: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spin_tolerance: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stability: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThermoModel {
    Rrho,
    #[default]
    Qrrho,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThermoSection {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<ThermoModel>,
    /// `gas` (1 atm) or a concentration such as `1M`. The default is 1 M in
    /// solution and 1 atm in the gas phase.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standard_state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub freq_scale: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qrrho_cutoff: Option<f64>,
}

/// What `results/` writes besides the files it always writes (section 9.1).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultsSection {
    /// Formats of the single-structure files in `results/structures/`: `gjf` for
    /// GaussView, `xyz`. An empty list writes none; `ensemble.xyz` is written
    /// whatever this says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structures: Option<Vec<String>>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourcesSection {
    /// Cores for each calculation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cores: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_gb: Option<u32>,
    /// Calculations run at once by the local executor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parallel: Option<u32>,
    /// Scheduler time limit for each calculation, over the site's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub walltime: Option<String>,
}

/// How a step's method is chosen, from its `method` field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MethodChoice {
    /// The program's default: for Gaussian the uploaded `.gjf` route when there is
    /// one, then the site default, then the built-in method; for ORCA the site
    /// default, then the built-in method; for CREST and xTB GFN2-xTB.
    Default,
    /// `from-input`: the route (Gaussian) or `!` lines and blocks (ORCA) of the
    /// uploaded structure file.
    FromInput,
    /// `site:NAME`: a method from the site's `[methods]`.
    Site(String),
    /// A template file, relative to the job directory: any value ending in
    /// `.gjf`, `.com`, or `.inp`.
    File(String),
    /// Anything else: the method keywords, such as `B3LYP/6-31G(d)
    /// EmpiricalDispersion=GD3BJ` for Gaussian, `r2SCAN-3c` for ORCA, or `gfn2`
    /// for CREST and xTB. SayukiClus adds the job keywords for the step's kind and
    /// the solvent.
    Keywords(String),
}

impl MethodChoice {
    pub fn parse(raw: Option<&str>) -> Self {
        let Some(raw) = raw.map(str::trim).filter(|raw| !raw.is_empty()) else {
            return Self::Default;
        };
        if raw.eq_ignore_ascii_case("default") {
            return Self::Default;
        }
        if raw.eq_ignore_ascii_case("from-input") {
            return Self::FromInput;
        }
        if let Some(name) = raw.strip_prefix("site:") {
            return Self::Site(name.trim().to_string());
        }
        let lower = raw.to_ascii_lowercase();
        if [".gjf", ".com", ".inp"]
            .iter()
            .any(|ext| lower.ends_with(ext))
        {
            return Self::File(raw.to_string());
        }
        Self::Keywords(raw.to_string())
    }
}

/// Selection after a step, resolved from a preset and overrides. Duplicates are
/// removed with isostat in CREGEN mode; `None` thresholds take isostat's CREGEN
/// defaults.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeepRules {
    pub name: String,
    /// `false` passes every structure that went through the gate.
    pub dedup: bool,
    pub energy_window: Option<f64>,
    pub rmsd: Option<f64>,
    pub energy_threshold: Option<f64>,
    pub population: Option<f64>,
    pub max_structures: Option<usize>,
}

impl KeepRules {
    /// The presets (section 6.1). Numbers follow the 0.4 standard project: 6 kcal/mol
    /// after sampling as CREST uses, then 3 kcal/mol and an RMSD of 0.20 Å after DFT
    /// and for the final ensemble.
    pub fn preset(name: &str) -> Result<Self> {
        let rules = |window: Option<f64>, rmsd: Option<f64>| Self {
            name: name.to_string(),
            dedup: true,
            energy_window: window,
            rmsd,
            energy_threshold: None,
            population: None,
            max_structures: None,
        };
        match name {
            "wide" => Ok(rules(Some(6.0), None)),
            "standard" | "final" => Ok(rules(Some(3.0), Some(0.20))),
            "all" => Ok(Self {
                dedup: false,
                ..rules(None, None)
            }),
            other => Err(SayukiError::new(format!(
                "unknown keep preset {other}; expected wide, standard, final, or all"
            ))),
        }
    }

    fn from_section(section: &KeepSection, context: &str) -> Result<Self> {
        let in_context = |error: SayukiError| SayukiError::new(format!("{context}: {error}"));
        match section {
            KeepSection::Preset(name) => Self::preset(name.trim()).map_err(in_context),
            KeepSection::Table(table) => {
                let mut rules = Self::preset(table.preset.as_deref().unwrap_or("standard").trim())
                    .map_err(in_context)?;
                let positive = |value: Option<f64>, field: &str| -> Result<Option<f64>> {
                    match value {
                        Some(value) if !(value.is_finite() && value > 0.0) => {
                            Err(SayukiError::new(format!(
                                "{context}: keep {field} must be a positive number"
                            )))
                        }
                        other => Ok(other),
                    }
                };
                if let Some(window) = positive(table.energy_window, "energy_window")? {
                    rules.energy_window = Some(window);
                }
                if let Some(rmsd) = positive(table.rmsd, "rmsd")? {
                    rules.rmsd = Some(rmsd);
                }
                if let Some(threshold) = positive(table.energy_threshold, "energy_threshold")? {
                    rules.energy_threshold = Some(threshold);
                }
                if let Some(population) = positive(table.population, "population")? {
                    if population > 1.0 {
                        return Err(SayukiError::new(format!(
                            "{context}: keep population is a fraction, at most 1"
                        )));
                    }
                    rules.population = Some(population);
                }
                if let Some(count) = table.max_structures {
                    if count == 0 {
                        return Err(SayukiError::new(format!(
                            "{context}: keep max_structures must be at least 1"
                        )));
                    }
                    rules.max_structures = Some(count);
                }
                Ok(rules)
            }
        }
    }
}

/// One term of the final energy: a sign, a step, and a quantity of that step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnergyTerm {
    pub sign: i8,
    pub step: String,
    pub quantity: Quantity,
}

/// Quantities a step records. `E` is the electronic energy of every step;
/// the others come from the thermochemistry computed after a frequency step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Quantity {
    E,
    G,
    H,
    Gcorr,
    Hcorr,
    Zpe,
}

impl Quantity {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "E" => Some(Self::E),
            "G" => Some(Self::G),
            "H" => Some(Self::H),
            "Gcorr" => Some(Self::Gcorr),
            "Hcorr" => Some(Self::Hcorr),
            "ZPE" => Some(Self::Zpe),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::E => "E",
            Self::G => "G",
            Self::H => "H",
            Self::Gcorr => "Gcorr",
            Self::Hcorr => "Hcorr",
            Self::Zpe => "ZPE",
        }
    }

    pub fn needs_frequencies(self) -> bool {
        !matches!(self, Self::E)
    }

    /// Whether the sum is a free energy, which decides the Boltzmann temperature
    /// and the energy key of the final ensemble.
    pub fn is_free_energy(self) -> bool {
        matches!(self, Self::G | Self::Gcorr)
    }
}

/// Parses `sp.E + dft.Gcorr`. Terms are `step.quantity`, joined by `+` or `-`.
pub fn parse_energy_expression(raw: &str) -> Result<Vec<EnergyTerm>> {
    let mut terms = Vec::new();
    let mut sign = 1i8;
    let mut expect_term = true;
    let spaced = raw.replace('+', " + ").replace('-', " - ");
    for word in spaced.split_whitespace() {
        match (word, expect_term) {
            ("+", true) => {}
            ("-", true) => sign = -sign,
            ("+", false) => {
                sign = 1;
                expect_term = true;
            }
            ("-", false) => {
                sign = -1;
                expect_term = true;
            }
            (term, true) => {
                let (step, quantity) = term.split_once('.').ok_or_else(|| {
                    SayukiError::new(format!(
                        "final energy term {term} should be step.quantity, such as sp.E"
                    ))
                })?;
                let quantity = Quantity::parse(quantity).ok_or_else(|| {
                    SayukiError::new(format!(
                        "unknown quantity {quantity} in {term}; expected E, G, H, Gcorr, Hcorr, or ZPE"
                    ))
                })?;
                terms.push(EnergyTerm {
                    sign,
                    step: step.to_string(),
                    quantity,
                });
                sign = 1;
                expect_term = false;
            }
            (word, false) => {
                return Err(SayukiError::new(format!(
                    "final energy {raw}: expected + or - before {word}"
                )))
            }
        }
    }
    if terms.is_empty() || expect_term {
        return Err(SayukiError::new(format!(
            "final energy {raw} is incomplete; write it as a sum such as sp.E + dft.Gcorr"
        )));
    }
    Ok(terms)
}

/// A step after preset expansion and overrides.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub name: String,
    pub task: Task,
    pub program: Program,
    pub method: MethodChoice,
    pub keep: KeepRules,
    pub cores: Option<u32>,
    pub memory_gb: Option<u32>,
    pub walltime: Option<String>,
    /// Inputs run before the first stop, lowest energy first.
    pub pilot: Option<usize>,
    /// Command-line words added after the ones the job sets (CREST and xTB only).
    pub options: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FinalEnergy {
    pub terms: Vec<EnergyTerm>,
    pub expression: String,
    pub keep: KeepRules,
}

/// Thermochemistry for frequency steps, resolved.
#[derive(Clone, Debug, PartialEq)]
pub struct ThermoSettings {
    pub temperature: f64,
    pub model: ThermoModel,
    /// `None` is the gas-phase 1 atm state; `Some(c)` a c mol/L state.
    pub concentration_molar: Option<f64>,
    pub freq_scale: f64,
    pub qrrho_cutoff: f64,
}

/// The job as the engine runs it.
#[derive(Clone, Debug)]
pub struct JobSpec {
    pub structure: String,
    pub charge: Option<i32>,
    pub multiplicity: Option<i32>,
    pub solvent: Option<&'static Solvent>,
    pub preset: Preset,
    pub advance: Advance,
    pub max_held: f64,
    pub steps: Vec<Step>,
    pub final_energy: FinalEnergy,
    pub checks: CheckSettings,
    pub thermo: ThermoSettings,
    pub cores: Option<u32>,
    pub memory_gb: Option<u32>,
    pub walltime: Option<String>,
    pub parallel: u32,
    pub results: ResultsSettings,
}

/// The single-structure formats `results/structures/` holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResultsSettings {
    pub gjf: bool,
    pub xyz: bool,
}

impl Default for ResultsSettings {
    fn default() -> Self {
        Self {
            gjf: true,
            xyz: true,
        }
    }
}

impl JobSpec {
    pub fn step(&self, name: &str) -> Option<&Step> {
        self.steps.iter().find(|step| step.name == name)
    }
}

fn preset_steps(preset: Preset) -> Vec<StepSection> {
    let step = |name: &str, task: Task, program: Program, keep: Option<&str>| StepSection {
        name: name.to_string(),
        kind: Some(task),
        program: Some(program),
        keep: keep.map(|keep| KeepSection::Preset(keep.to_string())),
        ..StepSection::default()
    };
    match preset {
        Preset::Quick => vec![step("sample", Task::Sample, Program::Crest, Some("wide"))],
        Preset::Standard => vec![
            step("sample", Task::Sample, Program::Crest, Some("wide")),
            step("dft", Task::Optfreq, Program::Gaussian, Some("standard")),
            step("sp", Task::Sp, Program::Orca, Some("all")),
        ],
        Preset::Custom => Vec::new(),
    }
}

fn preset_final(preset: Preset) -> Option<&'static str> {
    match preset {
        Preset::Quick => Some("sample.E"),
        Preset::Standard => Some("sp.E + dft.Gcorr"),
        Preset::Custom => None,
    }
}

fn merge_step(base: &mut StepSection, over: &StepSection) {
    if over.kind.is_some() {
        base.kind = over.kind;
    }
    if over.program.is_some() {
        base.program = over.program;
    }
    if over.method.is_some() {
        base.method.clone_from(&over.method);
    }
    if over.keep.is_some() {
        base.keep.clone_from(&over.keep);
    }
    if over.pilot.is_some() {
        base.pilot = over.pilot;
    }
    if over.cores.is_some() {
        base.cores = over.cores;
    }
    if over.memory_gb.is_some() {
        base.memory_gb = over.memory_gb;
    }
    if over.walltime.is_some() {
        base.walltime.clone_from(&over.walltime);
    }
    if over.options.is_some() {
        base.options.clone_from(&over.options);
    }
}

// Options the job sets itself, from the molecule, the method, the kind, and the
// resources. A second value would contradict the job's record of what ran, and
// most programs take the last one silently, so these are refused rather than
// passed on. The rest is the user's: CREST's run modes and xTB's settings change
// how a step searches or converges, which `methods.txt` reports with the options.
const CREST_SET_BY_JOB: &[(&str, &str)] = &[
    ("--chrg", "[molecule] charge"),
    ("-chrg", "[molecule] charge"),
    ("--uhf", "[molecule] multiplicity"),
    ("-uhf", "[molecule] multiplicity"),
    ("-T", "the step's cores"),
    ("--T", "the step's cores"),
    ("--threads", "the step's cores"),
    ("--alpb", "[molecule] solvent"),
    ("-alpb", "[molecule] solvent"),
    ("--gbsa", "[molecule] solvent"),
    ("-gbsa", "[molecule] solvent"),
    ("--gfn0", "the step's method"),
    ("--gfn1", "the step's method"),
    ("--gfn2", "the step's method"),
    ("--gfnff", "the step's method"),
    ("--gff", "the step's method"),
    ("--gfn2//gfnff", "the step's method"),
    ("-gfn0", "the step's method"),
    ("-gfn1", "the step's method"),
    ("-gfn2", "the step's method"),
    ("-gfnff", "the step's method"),
];

const XTB_SET_BY_JOB: &[(&str, &str)] = &[
    ("--chrg", "[molecule] charge"),
    ("-c", "[molecule] charge"),
    ("--uhf", "[molecule] multiplicity"),
    ("-u", "[molecule] multiplicity"),
    ("-P", "the step's cores"),
    ("--parallel", "the step's cores"),
    ("--alpb", "[molecule] solvent"),
    ("--gbsa", "[molecule] solvent"),
    ("-g", "[molecule] solvent"),
    ("--gfn", "the step's method"),
    ("--gfnff", "the step's method"),
    ("--opt", "the step's kind"),
    ("-o", "the step's kind"),
    ("--ohess", "the step's kind"),
    ("--hess", "the step's kind"),
    ("--md", "the step's kind"),
    ("--omd", "the step's kind"),
    ("--metaopt", "the step's kind"),
    ("--modef", "the step's kind"),
    ("--scan", "the step's kind"),
];

/// `options = "-mquick"`: words added to a CREST or xTB command line, after the
/// ones the job sets (Plan.md, from the M3 run whose 112-atom intermediate needed
/// CREST `-mquick` to finish in its time limit). Gaussian and ORCA take theirs in
/// the method, where `check` can read them.
///
/// Each word must be plain, made of letters, digits, and `-_.,:=+/`, because it
/// reaches `run.sh` unquoted and must mean the same in every shell. A word that
/// sets what the job sets is refused with the field to change instead.
pub fn program_options(program: Program, raw: &str, context: &str) -> Result<Vec<String>> {
    let set_by_job = match program {
        Program::Crest => CREST_SET_BY_JOB,
        Program::Xtb => XTB_SET_BY_JOB,
        Program::Gaussian | Program::Orca => {
            return Err(SayukiError::new(format!(
                "{context}: options are for crest and xtb; {} takes its keywords in the method",
                program.label()
            )))
        }
    };
    let words = raw
        .split_whitespace()
        .map(str::to_string)
        .collect::<Vec<_>>();
    for word in &words {
        if !word
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || "-_.,:=+/".contains(ch))
        {
            return Err(SayukiError::new(format!(
                "{context}: options take plain words such as -mquick, and {word:?} has a character the shell would read"
            )));
        }
        let flag = word.split('=').next().unwrap_or(word);
        if let Some((_, field)) = set_by_job.iter().find(|(name, _)| *name == flag) {
            return Err(SayukiError::new(format!(
                "{context}: options may not set {flag}, which the job sets from {field}"
            )));
        }
    }
    Ok(words)
}

pub const DEFAULT_MAX_HELD: f64 = 0.1;

// Slurm and PBS both read `[D-]HH:MM:SS`; Slurm also takes minutes alone. The check
// keeps a typo from reaching `sbatch`, which would refuse the whole step.
fn check_walltime(raw: &str, context: &str) -> Result<()> {
    let (days, clock) = match raw.trim().split_once('-') {
        Some((days, clock)) => (Some(days), clock),
        None => (None, raw.trim()),
    };
    let fields = clock.split(':').collect::<Vec<_>>();
    let digits = |text: &str| !text.is_empty() && text.chars().all(|ch| ch.is_ascii_digit());
    if days.is_none_or(digits)
        && (1..=3).contains(&fields.len())
        && fields.iter().all(|field| digits(field))
    {
        Ok(())
    } else {
        Err(SayukiError::new(format!(
            "{context}: walltime {raw:?} is not HH:MM:SS or D-HH:MM:SS"
        )))
    }
}

// Step names appear in the final energy (`sp.E + dft.Gcorr`), in directory names,
// and in commands, so they are plain identifiers: no `-`, which would read as a
// minus sign, and no `.`.
fn valid_step_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        && name
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphabetic())
}

impl JobFile {
    pub fn parse(text: &str) -> Result<Self> {
        let file: Self = toml::from_str(text).map_err(|error| {
            SayukiError::new(format!("job.toml: {}", error.to_string().trim_end()))
        })?;
        if file.schema != SCHEMA {
            return Err(SayukiError::new(format!(
                "job.toml: schema {} is not supported by this version, which reads schema {SCHEMA}",
                file.schema
            )));
        }
        Ok(file)
    }

    /// Expands the preset and checks the route. `multi_structure` says whether the
    /// structure file holds several structures, in which case a leading sampling
    /// step is dropped: the structures are already the ensemble.
    pub fn resolve(&self, multi_structure: bool) -> Result<JobSpec> {
        let molecule = &self.molecule;
        if molecule.structure.trim().is_empty() {
            return Err(SayukiError::new("job.toml: [molecule] structure is empty"));
        }
        if let Some(multiplicity) = molecule.multiplicity {
            if multiplicity < 1 {
                return Err(SayukiError::new(
                    "job.toml: [molecule] multiplicity must be at least 1",
                ));
            }
        }
        let solvent = match &molecule.solvent {
            Some(name) => find_solvent(name)
                .map_err(|error| SayukiError::new(format!("job.toml: [molecule] {error}")))?,
            None => None,
        };
        let max_held = self.route.max_held.unwrap_or(DEFAULT_MAX_HELD);
        if !(0.0..=1.0).contains(&max_held) {
            return Err(SayukiError::new(
                "job.toml: [route] max_held is a share of the structures, from 0 to 1",
            ));
        }

        let mut sections = preset_steps(self.route.preset);
        for over in &self.steps {
            if !valid_step_name(&over.name) {
                return Err(SayukiError::new(format!(
                    "job.toml: step name {:?} must start with a letter and use only letters, digits, and _",
                    over.name
                )));
            }
            if self
                .steps
                .iter()
                .filter(|other| other.name == over.name)
                .count()
                > 1
            {
                return Err(SayukiError::new(format!(
                    "job.toml: step {} is defined twice",
                    over.name
                )));
            }
            match sections.iter_mut().find(|base| base.name == over.name) {
                Some(base) => merge_step(base, over),
                None if self.route.preset == Preset::Custom => sections.push(over.clone()),
                None => {
                    return Err(SayukiError::new(format!(
                        "job.toml: preset {} has no step {}; its steps are {}. Use preset = \"custom\" to define your own route",
                        preset_name(self.route.preset),
                        over.name,
                        sections
                            .iter()
                            .map(|step| step.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    )))
                }
            }
        }
        if multi_structure {
            if let Some(first) = sections.first() {
                if first.kind == Some(Task::Sample) {
                    sections.remove(0);
                }
            }
        }
        if sections.is_empty() {
            return Err(SayukiError::new(
                "job.toml: the route has no steps; add [[step]] entries or use preset = \"quick\" or \"standard\"",
            ));
        }

        let mut steps = Vec::new();
        for (index, section) in sections.iter().enumerate() {
            let context = format!("job.toml: step {}", section.name);
            let task = section.kind.ok_or_else(|| {
                SayukiError::new(format!(
                    "{context} needs kind = \"sample\", \"opt\", \"freq\", \"optfreq\", or \"sp\""
                ))
            })?;
            let program = section.program.ok_or_else(|| {
                SayukiError::new(format!(
                    "{context} needs program = \"crest\", \"xtb\", \"gaussian\", or \"orca\""
                ))
            })?;
            match (task, program) {
                (Task::Sample, Program::Crest) => {
                    if index > 0 {
                        return Err(SayukiError::new(format!(
                            "{context}: sampling must be the first step"
                        )));
                    }
                }
                (Task::Sample, _) => {
                    return Err(SayukiError::new(format!(
                        "{context}: only crest samples conformers"
                    )))
                }
                (_, Program::Crest) => {
                    return Err(SayukiError::new(format!(
                        "{context}: crest runs only kind = \"sample\""
                    )))
                }
                (Task::Opt | Task::Sp, Program::Xtb) => {}
                (_, Program::Xtb) => {
                    return Err(SayukiError::new(format!(
                        "{context}: xtb runs kind = \"opt\" or \"sp\"; use gaussian or orca for frequencies"
                    )))
                }
                _ => {}
            }
            let pilot = match section.pilot {
                Some(0) => {
                    return Err(SayukiError::new(format!(
                        "{context}: pilot is the number of structures to run first, at least 1"
                    )))
                }
                Some(_) if task == Task::Sample => {
                    return Err(SayukiError::new(format!(
                        "{context}: a sampling step runs one structure, so it has no pilot"
                    )))
                }
                Some(count) => Some(count as usize),
                None => None,
            };
            if let Some(walltime) = &section.walltime {
                check_walltime(walltime, &context)?;
            }
            let method = MethodChoice::parse(section.method.as_deref());
            if matches!(program, Program::Crest | Program::Xtb)
                && matches!(method, MethodChoice::FromInput | MethodChoice::File(_))
            {
                return Err(SayukiError::new(format!(
                    "{context}: {} takes a method name such as gfn2, not a template",
                    program.name()
                )));
            }
            let keep = match &section.keep {
                Some(keep) => KeepRules::from_section(keep, &context)?,
                None => KeepRules::preset("all")?,
            };
            let options = match &section.options {
                Some(raw) => program_options(program, raw, &context)?,
                None => Vec::new(),
            };
            steps.push(Step {
                name: section.name.clone(),
                task,
                program,
                method,
                keep,
                cores: section.cores,
                memory_gb: section.memory_gb,
                walltime: section.walltime.clone(),
                pilot,
                options,
            });
        }

        let final_section = self.final_energy.as_ref();
        let expression = match final_section.map(|section| section.energy.trim()) {
            Some(expression) => expression.to_string(),
            None => default_final(self.route.preset, &steps)?,
        };
        let terms = parse_energy_expression(&expression)
            .map_err(|error| SayukiError::new(format!("job.toml: [final] {error}")))?;
        for term in &terms {
            let step = steps
                .iter()
                .find(|step| step.name == term.step)
                .ok_or_else(|| {
                    SayukiError::new(format!(
                        "job.toml: [final] energy uses step {}, which is not in the route ({})",
                        term.step,
                        steps
                            .iter()
                            .map(|step| step.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ))
                })?;
            if term.quantity.needs_frequencies() && !step.task.has_frequencies() {
                return Err(SayukiError::new(format!(
                    "job.toml: [final] energy uses {}.{}, but step {} computes no frequencies",
                    term.step,
                    term.quantity.label(),
                    term.step
                )));
            }
        }
        let keep = match final_section.and_then(|section| section.keep.as_ref()) {
            Some(keep) => KeepRules::from_section(keep, "job.toml: [final]")?,
            None => KeepRules::preset("final")?,
        };

        Ok(JobSpec {
            structure: molecule.structure.trim().to_string(),
            charge: molecule.charge,
            multiplicity: molecule.multiplicity,
            solvent,
            preset: self.route.preset,
            advance: self.route.advance,
            max_held,
            steps,
            final_energy: FinalEnergy {
                terms,
                expression,
                keep,
            },
            checks: self.check_settings()?,
            thermo: self.thermo_settings(solvent.is_some())?,
            cores: self.resources.as_ref().and_then(|section| section.cores),
            memory_gb: self
                .resources
                .as_ref()
                .and_then(|section| section.memory_gb),
            walltime: match self
                .resources
                .as_ref()
                .and_then(|section| section.walltime.clone())
            {
                Some(walltime) => {
                    check_walltime(&walltime, "job.toml: [resources]")?;
                    Some(walltime)
                }
                None => None,
            },
            parallel: self
                .resources
                .as_ref()
                .and_then(|section| section.parallel)
                .unwrap_or(1)
                .max(1),
            results: self.results_settings()?,
        })
    }

    fn results_settings(&self) -> Result<ResultsSettings> {
        let Some(formats) = self
            .results
            .as_ref()
            .and_then(|section| section.structures.as_ref())
        else {
            return Ok(ResultsSettings::default());
        };
        let mut settings = ResultsSettings {
            gjf: false,
            xyz: false,
        };
        for format in formats {
            match format.trim().to_ascii_lowercase().as_str() {
                "gjf" => settings.gjf = true,
                "xyz" => settings.xyz = true,
                other => {
                    return Err(SayukiError::new(format!(
                        "job.toml: [results] structures takes \"gjf\" and \"xyz\", not \"{other}\""
                    )))
                }
            }
        }
        Ok(settings)
    }

    fn check_settings(&self) -> Result<CheckSettings> {
        let mut settings = CheckSettings::default();
        let Some(section) = &self.checks else {
            return Ok(settings);
        };
        let positive = |value: f64, field: &str| -> Result<f64> {
            if value.is_finite() && value > 0.0 {
                Ok(value)
            } else {
                Err(SayukiError::new(format!(
                    "job.toml: [checks] {field} must be a positive number"
                )))
            }
        };
        if let Some(on) = section.topology {
            settings.topology = on;
        }
        if let Some(scale) = section.bond_scale {
            settings.bonds.scale = positive(scale, "bond_scale")?;
        }
        if let Some(scale) = section.metal_bond_scale {
            settings.bonds.metal_scale = positive(scale, "metal_bond_scale")?;
        }
        for (pair, cutoff) in &section.bonds {
            settings
                .bonds
                .set_pair_cutoff(pair, *cutoff)
                .map_err(|error| SayukiError::new(format!("job.toml: [checks] {error}")))?;
        }
        if let Some(on) = section.imaginary {
            settings.imaginary = on;
        }
        if let Some(cutoff) = section.imaginary_cutoff {
            if !(cutoff.is_finite() && cutoff >= 0.0) {
                return Err(SayukiError::new(
                    "job.toml: [checks] imaginary_cutoff must be zero or a positive number of cm-1",
                ));
            }
            settings.imaginary_cutoff_cm = cutoff;
        }
        if let Some(tolerance) = section.spin_tolerance {
            settings.spin_tolerance = Some(positive(tolerance, "spin_tolerance")?);
        }
        if section.spin == Some(false) {
            settings.spin_tolerance = None;
        }
        if let Some(on) = section.stability {
            settings.stability = on;
        }
        Ok(settings)
    }

    fn thermo_settings(&self, solution: bool) -> Result<ThermoSettings> {
        let section = self.thermo.clone().unwrap_or_default();
        let temperature = section.temperature.unwrap_or(298.15);
        if !(temperature.is_finite() && temperature > 0.0) {
            return Err(SayukiError::new(
                "job.toml: [thermo] temperature must be a positive number of kelvin",
            ));
        }
        let freq_scale = section.freq_scale.unwrap_or(1.0);
        if !(freq_scale.is_finite() && freq_scale > 0.0) {
            return Err(SayukiError::new(
                "job.toml: [thermo] freq_scale must be a positive number",
            ));
        }
        let qrrho_cutoff = section.qrrho_cutoff.unwrap_or(100.0);
        if !(qrrho_cutoff.is_finite() && qrrho_cutoff > 0.0) {
            return Err(SayukiError::new(
                "job.toml: [thermo] qrrho_cutoff must be a positive number of cm-1",
            ));
        }
        let concentration_molar = match section.standard_state.as_deref().map(str::trim) {
            None => solution.then_some(1.0),
            Some(state) if state.eq_ignore_ascii_case("gas") => None,
            Some(state) => {
                let number = state
                    .strip_suffix('M')
                    .or_else(|| state.strip_suffix('m'))
                    .unwrap_or(state)
                    .trim();
                match number.parse::<f64>() {
                    Ok(value) if value.is_finite() && value > 0.0 => Some(value),
                    _ => {
                        return Err(SayukiError::new(format!(
                            "job.toml: [thermo] standard_state {state} should be gas or a concentration such as 1M"
                        )))
                    }
                }
            }
        };
        Ok(ThermoSettings {
            temperature,
            model: section.model.unwrap_or_default(),
            concentration_molar,
            freq_scale,
            qrrho_cutoff,
        })
    }
}

pub fn preset_name(preset: Preset) -> &'static str {
    match preset {
        Preset::Quick => "quick",
        Preset::Standard => "standard",
        Preset::Custom => "custom",
    }
}

// Without `[final]`, a preset uses its own sum, and a custom route ranks by the
// electronic energy of its last step.
fn default_final(preset: Preset, steps: &[Step]) -> Result<String> {
    if let Some(expression) = preset_final(preset) {
        if parse_energy_expression(expression)?
            .iter()
            .all(|term| steps.iter().any(|step| step.name == term.step))
        {
            return Ok(expression.to_string());
        }
    }
    let last = steps.last().expect("route has steps");
    Ok(format!("{}.E", last.name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(text: &str) -> Result<JobSpec> {
        JobFile::parse(text)?.resolve(false)
    }

    const MINIMAL: &str =
        "schema = 1\n[molecule]\nstructure = \"mol.xyz\"\ncharge = 0\nmultiplicity = 1\n";

    #[test]
    fn the_standard_preset_is_the_default_route() {
        let spec = job(MINIMAL).unwrap();
        assert_eq!(spec.preset, Preset::Standard);
        assert_eq!(spec.advance, Advance::Review);
        let names = spec
            .steps
            .iter()
            .map(|step| step.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, ["sample", "dft", "sp"]);
        assert_eq!(spec.steps[1].task, Task::Optfreq);
        assert_eq!(spec.steps[1].program, Program::Gaussian);
        assert_eq!(spec.steps[0].keep.energy_window, Some(6.0));
        assert_eq!(spec.final_energy.expression, "sp.E + dft.Gcorr");
        assert_eq!(spec.final_energy.keep.rmsd, Some(0.20));
        assert!(spec.solvent.is_none());
        assert_eq!(spec.thermo.concentration_molar, None);
    }

    #[test]
    fn a_step_overrides_the_preset_step_of_the_same_name() {
        let spec = job(&format!(
            "{MINIMAL}solvent = \"dcm\"\n[[step]]\nname = \"dft\"\nmethod = \"site:PBE0\"\nkeep = {{ preset = \"standard\", energy_window = 5.0 }}\n"
        ))
        .unwrap();
        let dft = spec.step("dft").unwrap();
        assert_eq!(dft.method, MethodChoice::Site("PBE0".to_string()));
        assert_eq!(dft.keep.energy_window, Some(5.0));
        assert_eq!(dft.keep.rmsd, Some(0.20));
        assert_eq!(dft.program, Program::Gaussian);
        assert_eq!(spec.solvent.unwrap().orca, "CH2Cl2");
        assert_eq!(spec.thermo.concentration_molar, Some(1.0));
    }

    #[test]
    fn a_multi_structure_file_starts_at_the_first_calculation() {
        let spec = JobFile::parse(MINIMAL).unwrap().resolve(true).unwrap();
        assert_eq!(spec.steps[0].name, "dft");
        let quick = JobFile::parse(&format!("{MINIMAL}[route]\npreset = \"quick\"\n"))
            .unwrap()
            .resolve(true);
        assert!(quick.unwrap_err().to_string().contains("no steps"));
    }

    #[test]
    fn mistakes_are_reported_with_the_field() {
        let typo = job(&format!(
            "{MINIMAL}[route]\npreset = \"standard\"\nadvanse = \"review\"\n"
        ));
        assert!(typo
            .unwrap_err()
            .to_string()
            .contains("unknown field `advanse`"));
        let unknown_step = job(&format!(
            "{MINIMAL}[[step]]\nname = \"opt\"\nmethod = \"x\"\n"
        ));
        assert!(unknown_step
            .unwrap_err()
            .to_string()
            .contains("preset standard has no step opt; its steps are sample, dft, sp"));
        let auto = job(&format!(
            "{MINIMAL}[route]\nadvance = \"auto\"\nmax_held = 2.0\n"
        ));
        assert!(auto.unwrap_err().to_string().contains("max_held"));
        let schema = job("schema = 2\n[molecule]\nstructure = \"m.xyz\"\n");
        assert!(schema.unwrap_err().to_string().contains("schema 2"));
        let solvent = job(&format!("{MINIMAL}solvent = \"ethanol\"\n"));
        assert!(solvent
            .unwrap_err()
            .to_string()
            .contains("unknown solvent ethanol"));
        let crest_opt = job(&format!(
            "{MINIMAL}[route]\npreset = \"custom\"\n[[step]]\nname = \"x\"\nkind = \"opt\"\nprogram = \"crest\"\n"
        ));
        assert!(crest_opt
            .unwrap_err()
            .to_string()
            .contains("crest runs only"));
    }

    #[test]
    fn options_reach_crest_and_xtb_but_not_what_the_job_sets() {
        let spec = job(&format!(
            "{MINIMAL}[[step]]\nname = \"sample\"\noptions = \"-mquick  --noreftopo\"\n"
        ))
        .unwrap();
        assert_eq!(spec.steps[0].options, ["-mquick", "--noreftopo"]);
        assert!(spec.steps[1].options.is_empty());

        let refused = |options: &str, step: &str| {
            job(&format!(
                "{MINIMAL}[[step]]\nname = \"{step}\"\noptions = \"{options}\"\n"
            ))
            .unwrap_err()
            .to_string()
        };
        assert!(refused("-T 8", "sample")
            .contains("options may not set -T, which the job sets from the step's cores"));
        assert!(refused("--chrg=1", "sample").contains("[molecule] charge"));
        assert!(refused("--gfnff", "sample").contains("the step's method"));
        assert!(refused("-mquick;rm", "sample").contains("a character the shell would read"));
        assert!(refused("SCF=XQC", "dft")
            .contains("options are for crest and xtb; Gaussian takes its keywords in the method"));
    }

    #[test]
    fn custom_routes_and_final_energies() {
        let spec = job(&format!(
            "{MINIMAL}[route]\npreset = \"custom\"\n[[step]]\nname = \"pre\"\nkind = \"opt\"\nprogram = \"xtb\"\nkeep = \"wide\"\n[[step]]\nname = \"freq\"\nkind = \"optfreq\"\nprogram = \"orca\"\nmethod = \"r2SCAN-3c\"\n"
        ))
        .unwrap();
        assert_eq!(spec.final_energy.expression, "freq.E");
        assert_eq!(
            spec.step("freq").unwrap().method,
            MethodChoice::Keywords("r2SCAN-3c".to_string())
        );
        let bad = job(&format!(
            "{MINIMAL}[route]\npreset = \"quick\"\n[final]\nenergy = \"sample.Gcorr\"\n"
        ));
        assert!(bad
            .unwrap_err()
            .to_string()
            .contains("computes no frequencies"));
    }

    #[test]
    fn results_formats_are_chosen_in_job_toml() {
        assert_eq!(job(MINIMAL).unwrap().results, ResultsSettings::default());
        let only_xyz = job(&format!("{MINIMAL}[results]\nstructures = [\"xyz\"]\n")).unwrap();
        assert!(!only_xyz.results.gjf && only_xyz.results.xyz);
        let wrong = job(&format!("{MINIMAL}[results]\nstructures = [\"pdb\"]\n"))
            .unwrap_err()
            .to_string();
        assert!(
            wrong.contains("[results] structures takes \"gjf\" and \"xyz\", not \"pdb\""),
            "{wrong}"
        );
    }

    #[test]
    fn energy_expressions() {
        let terms = parse_energy_expression("sp.E + dft.Gcorr - ref.E").unwrap();
        assert_eq!(terms.len(), 3);
        assert_eq!(terms[2].sign, -1);
        assert_eq!(terms[1].quantity, Quantity::Gcorr);
        assert!(parse_energy_expression("sp.E +").is_err());
        assert!(parse_energy_expression("sp.E dft.G").is_err());
        assert!(parse_energy_expression("sp.Q").is_err());
        assert!(parse_energy_expression("spE").is_err());
    }

    #[test]
    fn method_choices() {
        assert_eq!(MethodChoice::parse(None), MethodChoice::Default);
        assert_eq!(
            MethodChoice::parse(Some("from-input")),
            MethodChoice::FromInput
        );
        assert_eq!(
            MethodChoice::parse(Some("templates/pbe0.gjf")),
            MethodChoice::File("templates/pbe0.gjf".to_string())
        );
        assert_eq!(
            MethodChoice::parse(Some("site:wB97M-V/def2-TZVPP")),
            MethodChoice::Site("wB97M-V/def2-TZVPP".to_string())
        );
    }
}
