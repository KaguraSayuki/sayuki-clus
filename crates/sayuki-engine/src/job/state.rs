//! Job state: `.sayuki/state.json` (docs/v1-overhaul.zh.md, section 6.4).
//!
//! The state records which steps have finished, and for each structure in each
//! step its state, the reasons a person reads, its energy and thermochemistry, and
//! the geometry the step produced. Only the wrap-up after a step writes it, and it
//! does so while holding the job's lock, so two `go` commands cannot interleave.
//! Calculations write only their own work directories; the wrap-up reads those and
//! merges them in here. `status` reads the file without the lock: every write
//! replaces the whole file at once.
//!
//! Structure IDs. Each structure gets an ID once and keeps it to the end: `input`
//! for a job's single starting structure, `c001`, `c002`, ... for sampled
//! conformers in the order the sampler ranks them, or for the frames of a
//! multi-structure input file in file order. A step's result for `c017` is still
//! `c017`, which is what lets the final energy add `sp.E` and `dft.Gcorr` of the
//! same structure. The parent of a conformer is the structure it was sampled from.
//!
//! Batches. A step runs its structures in one or more batches: all of them, or a
//! pilot and then the rest, plus any retries a person or automatic advance asks
//! for. A batch is recorded in `running` before its first calculation starts and
//! cleared by the wrap-up that reads it back, so an interrupted `go`, a scheduler
//! job, and a later `status` all find the same unfinished batch. Only the latest
//! step can change: once the next step has started from its kept structures, a
//! person's `retry`, `accept`, or `drop` on an earlier step would leave the later
//! steps computed from a different selection.
//!
//! The file is internal and carries a version; it is not part of the 1.x contract
//! (section 11), so its layout may change with a migration.

use super::site::SchedulerKind;
use super::spec::{valid_step_name, KeepRules};
use crate::safe_write::atomic_write;
use sayuki_core::evidence::StructureState;
use sayuki_core::gate::Check;
use sayuki_core::xyz::Atom;
use sayuki_core::{Result, SayukiError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};

pub const STATE_DIR: &str = ".sayuki";
pub const STATE_FILE: &str = "state.json";
pub const LOCK_FILE: &str = "lock";
pub const STATE_VERSION: u32 = 1;

pub const INPUT_ID: &str = "input";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct JobState {
    pub version: u32,
    pub structures: BTreeMap<String, StructureRecord>,
    /// Finished steps, in route order.
    pub steps: Vec<StepRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub final_result: Option<FinalRecord>,
    /// The molecule the job's calculations were written for, recorded at its first
    /// batch. `None` before that, and in a state written before 1.0.0-beta.2, which
    /// records it at its next batch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub molecule: Option<MoleculeRecord>,
}

/// Charge, multiplicity, and solvent as the calculations used them. A job's results
/// are only comparable while these stay the same, so a `job.toml` that changes them
/// after the first batch is refused until it is restored (see `executor.rs`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MoleculeRecord {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub protected_centers: Vec<usize>,
    pub charge: i32,
    pub multiplicity: i32,
    /// The solvent's name, `None` in gas phase.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solvent: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StructureRecord {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// Where the structure came from: `input`, `input frame 3`, or the step that
    /// sampled it.
    pub origin: String,
    /// The geometry it started with: the input structure, or as sampled.
    pub atoms: Vec<Atom>,
    /// The energy the input file gave a starting structure, in Hartree, which
    /// orders the first step's inputs, so its pilot runs the lowest. A sampled
    /// conformer's energy is its step's result, not this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub energy_hartree: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StepRecord {
    pub name: String,
    /// The structures the step was given, lowest energy first.
    #[serde(default)]
    pub inputs: Vec<String>,
    /// Inputs a pilot held back until a person runs the rest with `go`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waiting: Vec<String>,
    /// The batch launched and not yet wrapped up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub running: Option<Batch>,
    /// One record per structure that ran in the step. A sampling step has one,
    /// for the structure it sampled from.
    pub units: BTreeMap<String, UnitRecord>,
    /// Structures that came out of the step: the units themselves, or for a
    /// sampling step the conformers, each with its gate state.
    pub results: BTreeMap<String, UnitRecord>,
    /// IDs that passed the gate and the selection, lowest energy first. These are
    /// the next step's input.
    pub kept: Vec<String>,
    /// IDs that passed the gate but were removed by the selection, with the reason.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dropped: BTreeMap<String, String>,
    /// The keep rules `kept` was selected with. While this is the latest step,
    /// `go` selects again when the step's `keep` in job.toml differs; once the next
    /// step has started, `kept` is that step's input and stays. `None` in a state
    /// written before 1.0.0-beta.2.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept_with: Option<KeepRules>,
    /// A population cutoff also depends on the Boltzmann temperature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept_at: Option<f64>,
    /// Thermochemical settings of a frequency step at selection time. An E
    /// selection also needs them when trying a G window in the offline report.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screening_basis: Option<ThermoBasis>,
}

/// Calculations launched together, and how they were started.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Batch {
    /// The calculations, by structure ID (for a sampling step, the structure
    /// sampled from).
    pub ids: Vec<String>,
    /// A retry of structures the step already ran: each starts from its last
    /// geometry unless `from_input`, and its earlier attempt is kept beside it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub retry: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub from_input: bool,
    /// Set when the batch went to a scheduler; `None` runs on this machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub submitted: Option<Submission>,
}

/// The scheduler jobs of a batch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Submission {
    pub scheduler: SchedulerKind,
    /// The array job that runs the calculations.
    pub array_job: String,
    /// The job that wraps the batch up after the array ends; `None` when the
    /// scheduler refused the dependency, so `status` or `go` wraps up instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrapup_job: Option<String>,
    /// Where the job scripts and their output are, relative to the job directory.
    pub dir: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UnitRecord {
    pub state: StructureState,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<String>,
    /// The gate checks that found something on a converged structure, so a
    /// summary can count held structures by kind. States written before this
    /// field have none, and their suspicious structures count as suspicious.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<Check>,
    /// The work directory, relative to the job directory.
    pub workdir: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub energy_hartree: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thermo: Option<ThermoRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub imaginary_cm: Vec<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub s2: Option<f64>,
    /// The geometry the step produced; for an unconverged structure, its last
    /// geometry, kept only as a restart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atoms: Option<Vec<Atom>>,
    /// How many times the step has run this structure.
    #[serde(default = "first_attempt")]
    pub attempts: u32,
    /// The method this attempt ran with, as `methods.txt` writes it, recorded when
    /// its inputs were written. `None` in a state written before 1.0.0-beta.2.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    /// Settings outside the route, read from the actual input during collection.
    /// Some("") records an input with no additional settings. Older jobs fall
    /// back to their retained input when continuing a pilot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_details: Option<String>,
    /// A person accepted this suspicious structure, with their reason; it is
    /// offered to the selection like a converged one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accepted: Option<String>,
    /// A person dropped this structure, with their reason; it is never offered to
    /// the selection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dropped: Option<String>,
}

fn first_attempt() -> u32 {
    1
}

impl UnitRecord {
    /// Whether the selection may consider this structure.
    pub fn passes(&self) -> bool {
        self.dropped.is_none()
            && (self.state == StructureState::Converged
                || (self.state == StructureState::Suspicious && self.accepted.is_some()))
    }

    /// Held by the gate and not yet settled by a person.
    pub fn is_held(&self) -> bool {
        self.dropped.is_none() && self.state != StructureState::Converged && self.accepted.is_none()
    }
}

impl StepRecord {
    /// Every input has run and nothing is running.
    pub fn is_complete(&self) -> bool {
        self.running.is_none() && self.waiting.is_empty()
    }

    /// Earlier 1.1 builds could save a "no G" exclusion and *then* recompute
    /// that same G. The old reason string is the only record of this case.
    /// Never undo a manual drop or change the inputs of an existing later step.
    pub(super) fn stale_g_exclusion(&self) -> bool {
        let Some(basis) = &self.screening_basis else {
            return false;
        };
        self.dropped.iter().any(|(id, reason)| {
            reason.starts_with("no G at ")
                && self.results.get(id).is_some_and(|unit| {
                    unit.passes()
                        && unit.thermo.as_ref().and_then(|t| t.basis.as_ref()) == Some(basis)
                })
        })
    }
}

/// Thermochemistry of one structure from its frequency step, in Hartree.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThermoRecord {
    /// Identity of the frequency log actually read for this result. Old jobs
    /// have no digest and must reproduce their stored corrections on first reuse.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log_sha256: Option<String>,
    pub zpe: f64,
    pub hcorr: f64,
    pub gcorr: f64,
    pub h: f64,
    pub g: f64,
    pub temperature: f64,
    pub model: String,
    /// Every `[thermo]` setting the numbers were computed with. A record whose
    /// basis differs from job.toml's is computed again from its log before any
    /// sum uses it (`executor::refresh_thermo`), so a final G never adds a
    /// correction from another temperature. `None` in a state written before
    /// 1.0.0-rc.1, which is computed again once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub basis: Option<ThermoBasis>,
}

/// The `[thermo]` settings of a `ThermoRecord`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThermoBasis {
    pub temperature: f64,
    pub model: String,
    pub freq_scale: f64,
    pub qrrho_cutoff: f64,
    /// `None` is the 1 atm gas-phase standard state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concentration_molar: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FinalRecord {
    pub expression: String,
    pub free_energy: bool,
    pub temperature: f64,
    /// Basis of frequency terms at selection time, independent of later job.toml
    /// edits. Older states only recorded it for sums classified as free energies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thermo_basis: Option<ThermoBasis>,
    /// Kept structures, lowest first.
    pub entries: Vec<FinalEntry>,
    /// Structures that had every term but were removed by the final selection.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dropped: BTreeMap<String, String>,
    /// Structures that reached the end of the route without every term, with why.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub incomplete: BTreeMap<String, String>,
    /// The keep rules of `[final]` the entries were selected with; `go` selects
    /// again when job.toml's differ. `None` in a state written before 1.0.0-beta.2.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep: Option<KeepRules>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FinalEntry {
    pub id: String,
    pub energy_hartree: f64,
    pub relative_kcal: f64,
    pub population: f64,
}

impl JobState {
    pub fn new() -> Self {
        Self {
            version: STATE_VERSION,
            ..Self::default()
        }
    }

    pub fn path(job_dir: &Path) -> PathBuf {
        job_dir.join(STATE_DIR).join(STATE_FILE)
    }

    /// Reads the state, or a new one when the job has not run yet.
    pub fn load(job_dir: &Path) -> Result<Self> {
        let path = Self::path(job_dir);
        if !path.exists() {
            return Ok(Self::new());
        }
        let text = fs::read_to_string(&path)?;
        let state: Self = serde_json::from_str(&text)
            .map_err(|error| SayukiError::new(format!("{} is damaged: {error}", path.display())))?;
        if state.version != STATE_VERSION {
            return Err(SayukiError::new(format!(
                "{} has version {}, this SayukiClus reads version {STATE_VERSION}",
                path.display(),
                state.version
            )));
        }
        state.check_names().map_err(|problem| {
            SayukiError::new(format!(
                "{} is damaged: {problem}; restore it from a copy, or start the job again in a new directory",
                path.display()
            ))
        })?;
        Ok(state)
    }

    // Step names and structure IDs become directory names, and work directories
    // are cleared, archived, and copied from, so the state is read only when every
    // name in it is one SayukiClus makes: a step name of the job's form, an ID of
    // `is_structure_id`'s, and a work directory `.sayuki/<step>/<id>` of its own
    // step. A damaged or hand-edited state can then never point a command at a
    // path outside its step's directory.
    fn check_names(&self) -> std::result::Result<(), String> {
        let id = |id: &str| -> std::result::Result<(), String> {
            if is_structure_id(id) {
                Ok(())
            } else {
                Err(format!("{id:?} is not a structure ID"))
            }
        };
        for (key, record) in &self.structures {
            id(key)?;
            if record.id != *key {
                return Err(format!("structure {key} is recorded as {:?}", record.id));
            }
            if let Some(parent) = &record.parent {
                id(parent)?;
            }
        }
        for step in &self.steps {
            if !valid_step_name(&step.name) {
                return Err(format!("{:?} is not a step name", step.name));
            }
            let batch = step.running.iter().flat_map(|batch| &batch.ids);
            for key in step
                .inputs
                .iter()
                .chain(&step.waiting)
                .chain(batch)
                .chain(&step.kept)
                .chain(step.dropped.keys())
            {
                id(key)?;
            }
            for (key, unit) in step.units.iter().chain(&step.results) {
                id(key)?;
                if !managed_workdir(&step.name, &unit.workdir) {
                    return Err(format!(
                        "structure {key} of step {} has work directory {:?}, which is not one of the step's",
                        step.name, unit.workdir
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn save(&self, job_dir: &Path) -> Result<()> {
        let path = Self::path(job_dir);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut text = serde_json::to_string_pretty(self)
            .map_err(|error| SayukiError::new(format!("failed to write job state: {error}")))?;
        text.push('\n');
        atomic_write(&path, text.as_bytes())
    }

    pub fn step(&self, name: &str) -> Option<&StepRecord> {
        self.steps.iter().find(|step| step.name == name)
    }

    /// The structures the step after the recorded ones starts from, lowest energy
    /// first: the kept results of the last step, or every starting structure, by
    /// the energy its input frame gave it. Starting structures without one come
    /// after those with one, in file order, which is the order of their IDs.
    pub fn next_inputs(&self) -> Vec<String> {
        match self.steps.last() {
            Some(step) => step.kept.clone(),
            None => {
                let mut roots = self
                    .structures
                    .values()
                    .filter(|record| record.parent.is_none())
                    .collect::<Vec<_>>();
                // A stable sort, so ties and missing energies keep file order.
                roots.sort_by(|left, right| {
                    let energy =
                        |record: &StructureRecord| record.energy_hartree.unwrap_or(f64::INFINITY);
                    energy(left).total_cmp(&energy(right))
                });
                roots.into_iter().map(|record| record.id.clone()).collect()
            }
        }
    }

    /// The latest geometry of a structure: its result in the last step that
    /// produced one, else the geometry it started with.
    pub fn latest_atoms(&self, id: &str) -> Option<&[Atom]> {
        self.atoms_before(self.steps.len(), id)
    }

    /// The geometry a structure had when step `index` started: its result in the
    /// last earlier step that produced one, else the geometry it started with.
    pub fn atoms_before(&self, index: usize, id: &str) -> Option<&[Atom]> {
        self.steps[..index.min(self.steps.len())]
            .iter()
            .rev()
            .find_map(|step| step.results.get(id).and_then(|unit| unit.atoms.as_deref()))
            .or_else(|| {
                self.structures
                    .get(id)
                    .map(|record| record.atoms.as_slice())
            })
    }
}

/// Whether `id` is a structure ID SayukiClus gives: `input`, or `c` and three or
/// more digits.
pub fn is_structure_id(id: &str) -> bool {
    id == INPUT_ID
        || id
            .strip_prefix('c')
            .is_some_and(|digits| digits.len() >= 3 && digits.bytes().all(|b| b.is_ascii_digit()))
}

// A work directory as the state records it, relative to the job directory:
// `.sayuki/<step>/<id>`, `/`-separated as the executor writes it. A sampled
// conformer's is the directory of the structure it was sampled from, so the last
// part is any structure ID, not necessarily its own. An empty one is a record that
// never had a directory.
fn managed_workdir(step: &str, workdir: &str) -> bool {
    if workdir.is_empty() {
        return true;
    }
    let parts = workdir.split(['/', '\\']).collect::<Vec<_>>();
    matches!(parts.as_slice(), [dir, name, id] if *dir == STATE_DIR && *name == step && is_structure_id(id))
}

/// Whether another process holds the job's lock now. `status` uses it to tell a
/// `go` that is running from one that was interrupted; it never creates files.
pub fn lock_is_held(job_dir: &Path) -> bool {
    let Ok(file) = OpenOptions::new()
        .write(true)
        .open(job_dir.join(STATE_DIR).join(LOCK_FILE))
    else {
        return false;
    };
    matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock))
}

/// The job's lock, held while a command changes the job. Dropping it releases it.
pub struct JobLock {
    _file: File,
}

// How long a lock that looks held is tried again before another command is named,
// in milliseconds between tries, about half a second in all. `File::try_lock` locks
// the open file, and a process that starts programs from several threads, as the
// local executor and the test harness do, copies every open file into each child
// for the moment between fork and exec, close-on-exec files included. A lock this
// process dropped a moment ago can still be held by such a copy until the child
// execs. Another command holds the lock for its whole run, so a short wait tells
// the two apart.
const LOCK_RETRY_MS: [u64; 5] = [10, 30, 60, 120, 250];

impl JobLock {
    /// Takes the lock, or says which command to wait for. `File::try_lock` is an
    /// advisory lock that the system releases when the process ends, so a killed
    /// `go` never leaves the job locked.
    pub fn acquire(job_dir: &Path) -> Result<Self> {
        Self::try_acquire(job_dir)?.ok_or_else(|| {
            SayukiError::new(format!(
                "another sayukiclus command is working on {}; wait for it to finish",
                job_dir.display()
            ))
        })
    }

    /// Takes the lock, `None` when another command holds it, or the error that kept
    /// the lock file from opening, which callers report as it is rather than as a
    /// busy job.
    pub fn try_acquire(job_dir: &Path) -> Result<Option<Self>> {
        let dir = job_dir.join(STATE_DIR);
        fs::create_dir_all(&dir)?;
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join(LOCK_FILE))?;
        for wait in std::iter::once(0).chain(LOCK_RETRY_MS) {
            if wait > 0 {
                std::thread::sleep(std::time::Duration::from_millis(wait));
            }
            match file.try_lock() {
                Ok(()) => return Ok(Some(Self { _file: file })),
                Err(std::fs::TryLockError::WouldBlock) => {}
                Err(std::fs::TryLockError::Error(error)) => return Err(error.into()),
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn scratch() -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("sayuki-state-{}-{stamp}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn state_round_trips_and_the_lock_is_exclusive() {
        let dir = scratch();
        let mut state = JobState::new();
        state.structures.insert(
            INPUT_ID.to_string(),
            StructureRecord {
                id: INPUT_ID.to_string(),
                parent: None,
                origin: "input".to_string(),
                atoms: Vec::new(),
                energy_hartree: None,
            },
        );
        state.save(&dir).unwrap();
        assert_eq!(JobState::load(&dir).unwrap(), state);
        assert_eq!(state.next_inputs(), vec![INPUT_ID.to_string()]);

        let lock = JobLock::acquire(&dir).unwrap();
        assert!(JobLock::acquire(&dir)
            .err()
            .unwrap()
            .to_string()
            .contains("another sayukiclus command"));
        drop(lock);
        assert!(JobLock::acquire(&dir).is_ok());
        let _ = fs::remove_dir_all(dir);
    }
}
