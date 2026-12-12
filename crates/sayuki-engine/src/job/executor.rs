//! Running a job on this machine: `go`, batches, the wrap-up after each batch, and
//! automatic advance (docs/v1-overhaul.zh.md, sections 7.2 to 7.4 and 7.7).
//!
//! A step runs in batches (see `state.rs`): all its structures, or a pilot of the
//! lowest N and later the rest, plus retries. `go` finishes the batch that is
//! running, else runs the rest of a pilot, else starts the next step. It runs the
//! batch in the foreground and wraps it up:
//!
//! 1. reads each calculation's log and decides its state through the gate;
//! 2. computes thermochemistry for structures that passed a frequency step;
//! 3. selects again among every structure of the step that passed, with the step's
//!    keep rules, so a later batch, an `accept`, and a `drop` all change the
//!    selection the same way;
//! 4. once the last step is complete, adds up the final energy and selects the
//!    final ensemble;
//! 5. writes the state.
//!
//! Only structures that passed are offered to the selection: converged ones, and
//! suspicious ones a person accepted. Only kept ones are the next step's input. An
//! unconverged structure's last geometry is recorded as a restart and nothing more.
//!
//! Advance. After each wrap-up `after_batch` decides what comes next. A pilot always
//! stops. Review, the default, stops after every step. Auto first retries each
//! unconverged structure once from its last geometry, then starts the next step
//! only when the step kept something and at most `max_held` of its structures are
//! held; otherwise it stops as review does. Neither mode passes a held structure
//! on: that is the gate's decision, not the advance's.
//!
//! Schedulers. With `[scheduler] kind = "slurm"` or `"pbs"` in the site settings, a
//! batch is submitted instead of run here (see `scheduler.rs`), and its wrap-up
//! happens in a wrap-up job, or in `status` or `go` when no wrap-up job does it.
//! Every path goes through the same `wrap_up` and `after_batch`.
//!
//! Resume. Each calculation runs `run.sh` in `.sayuki/<step>/<id>/`; the executor,
//! or the scheduler's array job, writes `started` before it and `exit_code` when it
//! ends. The batch is saved in
//! the state before its first calculation starts, so a `go` interrupted before the
//! wrap-up finds the same batch again and runs only the calculations without
//! `exit_code`. A calculation directory without `exit_code` is cleared before it
//! runs again, so a half-written log never mixes with a new one.

use super::check::check_job;
use super::keep::{relative_kcal, select_for_job, Candidate};
use super::method::{resolve_method, Fill, Method};
use super::program::{
    ensemble_file, prepare, result_geometry, sample_ensemble, Calculation, LOG_FILE,
};
use super::report::{final_lines, next_action, short_summary, step_lines, Activity};
use super::results::{
    method_description, method_parts, recorded_words, retained_details, write_results,
    ENSEMBLE_FILE, RESULTS_DIR, SUMMARY_FILE,
};
use super::scheduler;
use super::site::SchedulerKind;
use super::spec::{Advance, EnergyTerm, Quantity, Step, ThermoModel};
use super::state::{
    Batch, FinalEntry, FinalRecord, JobLock, JobState, MoleculeRecord, StepRecord, StructureRecord,
    ThermoBasis, ThermoRecord, UnitRecord, INPUT_ID, STATE_DIR,
};
use super::Job;
use sayuki_core::evidence::{Evidence, Program, StructureState, Task, Verdict};
use sayuki_core::gate::{decide, findings, GateInput};
use sayuki_core::thermo::{
    parse_thermo_log, parse_thermo_model, thermo_properties, ThermoEngine, ThermoOptions,
    ThermoStandardState,
};
use sayuki_core::xyz::{Atom, Frame};
use sayuki_core::{Result, SayukiError};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

pub const EXIT_CODE_FILE: &str = "exit_code";
pub const STARTED_FILE: &str = "started";
pub const SCRIPT_FILE: &str = "run.sh";
/// The method a calculation was prepared with, in the words of `methods.txt`, so
/// the wrap-up records what ran even when job.toml has changed since.
pub const METHOD_FILE: &str = "method.txt";

/// What `go` did.
#[derive(Debug)]
pub enum GoOutcome {
    Ran { report: String },
    Finished,
}

/// Default resources for a calculation when neither the job nor the site sets them.
pub(super) const DEFAULT_CORES: u32 = 1;
pub(super) const DEFAULT_MEMORY_GB: u32 = 4;

fn step_cores(job: &Job, step: &Step) -> u32 {
    step.cores
        .or(job.spec.cores)
        .or(job.site.scheduler().cores)
        .unwrap_or(DEFAULT_CORES)
        .max(1)
}

fn step_memory(job: &Job, step: &Step) -> u32 {
    step.memory_gb
        .or(job.spec.memory_gb)
        .or(job.site.scheduler().memory_gb)
        .unwrap_or(DEFAULT_MEMORY_GB)
        .max(1)
}

// The starting structures get their IDs the first time a job runs: `input` for one
// structure, `c001`... for the frames of a multi-structure file.
fn initial_state(job: &Job) -> JobState {
    let mut state = JobState::new();
    if job.structures.len() == 1 {
        state.structures.insert(
            INPUT_ID.to_string(),
            StructureRecord {
                id: INPUT_ID.to_string(),
                parent: None,
                origin: "input".to_string(),
                atoms: job.structures[0].atoms.clone(),
                energy_hartree: job.structures[0].energy_hartree,
            },
        );
    } else {
        for (index, frame) in job.structures.iter().enumerate() {
            let id = conformer_id(index);
            state.structures.insert(
                id.clone(),
                StructureRecord {
                    id,
                    parent: None,
                    origin: format!("input frame {}", index + 1),
                    atoms: frame.atoms.clone(),
                    energy_hartree: frame.energy_hartree,
                },
            );
        }
    }
    state
}

fn conformer_id(index: usize) -> String {
    format!("c{:03}", index + 1)
}

// Finished steps must still be the first steps of the route; a job.toml edited to
// rename or reorder them would otherwise pair records with the wrong step.
fn check_route_matches(job: &Job, state: &JobState) -> Result<()> {
    for (index, record) in state.steps.iter().enumerate() {
        match job.spec.steps.get(index) {
            Some(step) if step.name == record.name => {}
            _ => {
                return Err(SayukiError::new(format!(
                    "job.toml no longer starts with the finished steps ({}); restore them, or start the job again in a new directory",
                    state
                        .steps
                        .iter()
                        .map(|step| step.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )))
            }
        }
    }
    Ok(())
}

fn molecule_of(job: &Job) -> MoleculeRecord {
    MoleculeRecord {
        protected_centers: job.spec.checks.protected_centers.clone(),
        charge: job.charge,
        multiplicity: job.multiplicity,
        solvent: job.spec.solvent.map(|solvent| solvent.name.to_string()),
    }
}

// The molecule is fixed once the first batch is recorded (edit.rs refuses the
// menu's changes then). A hand-edited job.toml is caught here, before anything
// writes an input or judges a log with the new settings: a resumed pilot or retry
// would otherwise rank gas-phase and solvated energies, or two charges, together.
// Restoring the old settings lets the job go on; anything else is a new job.
// Reading commands (`status`, `results`, `accept`, `drop`) still work, so a person
// can see what ran.
fn check_molecule(job: &Job, state: &JobState) -> Result<()> {
    let Some(recorded) = &state.molecule else {
        return Ok(());
    };
    let now = molecule_of(job);
    if *recorded == now {
        return Ok(());
    }
    let mut changes = Vec::new();
    if recorded.protected_centers != now.protected_centers {
        changes.push(format!(
            "protected_centers {:?}, was {:?}",
            now.protected_centers, recorded.protected_centers
        ));
    }
    if recorded.charge != now.charge {
        changes.push(format!("charge {}, was {}", now.charge, recorded.charge));
    }
    if recorded.multiplicity != now.multiplicity {
        changes.push(format!(
            "multiplicity {}, was {}",
            now.multiplicity, recorded.multiplicity
        ));
    }
    if recorded.solvent != now.solvent {
        let name =
            |solvent: &Option<String>| solvent.clone().unwrap_or_else(|| "gas phase".to_string());
        changes.push(format!(
            "solvent {}, was {}",
            name(&now.solvent),
            name(&recorded.solvent)
        ));
    }
    Err(SayukiError::new(format!(
        "the molecule in job.toml changed after its calculations started ({}); results with the old settings cannot be ranked with new ones. Restore it to go on, or make a new job with `sayukiclus new`",
        changes.join("; ")
    )))
}

pub fn load_state(job: &Job) -> Result<JobState> {
    let state = JobState::load(&job.dir)?;
    if state.structures.is_empty() {
        return Ok(initial_state(job));
    }
    check_route_matches(job, &state)?;
    Ok(state)
}

/// One calculation of a batch.
struct Unit {
    id: String,
    workdir: PathBuf,
    /// The geometry the calculation starts from.
    start: Vec<Atom>,
    /// The geometry the step gave the structure, which the topology check compares
    /// with. It differs from `start` only for a retry from the last geometry.
    reference: Vec<Atom>,
}

/// Finishes the running batch, runs the rest of a pilot, or starts the next step,
/// then goes on as far as the advance mode allows.
pub fn go(job: &Job) -> Result<GoOutcome> {
    let _lock = JobLock::acquire(&job.dir)?;
    let mut state = load_state(job)?;
    check_molecule(job, &state)?;
    if let Some(index) = state.steps.len().checked_sub(1) {
        let record = &state.steps[index];
        if record.running.is_none() && !record.waiting.is_empty() {
            preflight(job, index)?;
            // The rest of a pilot runs with job.toml's method; structures the pilot
            // ran with another would be ranked with them, and a constant shift
            // between two methods can reverse the ranking (issue #35).
            let (current, stale) = stale_method_ids(job, &state, index)?;
            if !stale.is_empty() {
                return Err(SayukiError::new(format!(
                    "the method of step {} changed after {} ran: job.toml now gives it {current}. Energies of two methods cannot be ranked together, so run `sayukiclus retry {}` to run them with the new method first, or put the method back",
                    job.spec.steps[index].name,
                    stale.join(", "),
                    stale.join(" ")
                )));
            }
            let ids = std::mem::take(&mut state.steps[index].waiting);
            launch_batch(job, &mut state, index, ids, false, false)?;
        }
        if state.steps[index].running.is_some() {
            let report = drive(job, &mut state, index, Vec::new(), false)?;
            return Ok(GoOutcome::Ran { report });
        }
    }
    // Nothing is running here: a keep rule changed since the last selection is
    // applied before the route goes on, so the next step starts from it.
    let mut lines = reselect(job, &mut state)?;
    if state.steps.len() == job.spec.steps.len() {
        if lines.is_empty() {
            return Ok(GoOutcome::Finished);
        }
        if let Some(record) = &state.final_result {
            lines.extend(final_lines(record));
        }
        lines.extend(save_and_export(job, &state)?);
        return Ok(GoOutcome::Ran {
            report: lines.join("\n"),
        });
    }
    if !lines.is_empty() {
        state.save(&job.dir)?;
    }
    let index = start_step(job, &mut state)?;
    let report = drive(job, &mut state, index, lines, false)?;
    Ok(GoOutcome::Ran { report })
}

/// The wrap-up job's entry (`sayukiclus dev wrapup`): wraps up the batch whose
/// array job is `array_job` and advances as `go` would. When `status` or `go`
/// wrapped that batch up first, there is nothing left to do.
pub fn wrapup(job: &Job, array_job: &str) -> Result<String> {
    let _lock = JobLock::acquire(&job.dir)?;
    let mut state = load_state(job)?;
    let index = state.steps.iter().rposition(|step| {
        step.running
            .as_ref()
            .and_then(|batch| batch.submitted.as_ref())
            .is_some_and(|submission| submission.array_job == array_job)
    });
    let Some(index) = index else {
        return Ok(format!(
            "Nothing to wrap up: job {array_job} is not a running batch of {}.",
            job.name
        ));
    };
    let report = drive(job, &mut state, index, Vec::new(), true)?;
    scheduler::notify(job, &short_summary(job, &state));
    Ok(report)
}

/// `stop` (section 8.1): cancels the jobs of the batch the scheduler is running.
///
/// The wrap-up job is cancelled before the array, because an array that ends
/// first would let it start, and under `advance = "auto"` it would submit the next
/// step. Nothing is wrapped up here: the scheduler ends jobs in its own time, and
/// `status` or `go` wraps the step up once both have left the queue (`settle`).
/// Calculations that finished keep their results; the stopped ones have no
/// `exit_code` and are failed (`unfinished`), so nothing reruns them without a
/// person. A step running on this machine belongs to the `go` that holds the lock,
/// which stops with Ctrl-C.
pub fn stop(job: &Job) -> Result<String> {
    let _lock = JobLock::acquire(&job.dir).map_err(|error| {
        SayukiError::new(format!(
            "{error}. A `go` that runs calculations on this machine stops with Ctrl-C; the next `go` reruns what did not finish"
        ))
    })?;
    let state = load_state(job)?;
    let running = state.steps.iter().rev().find_map(|step| {
        let batch = step.running.as_ref()?;
        Some((step.name.clone(), batch.submitted.clone()))
    });
    let Some((step, submission)) = running else {
        return Ok(format!("Nothing is running in {}.", job.name));
    };
    let Some(submission) = submission else {
        return Ok(format!(
            "Nothing is running: step {step} was interrupted on this machine. `sayukiclus go` reruns the calculations that did not finish."
        ));
    };
    let mut ids = Vec::new();
    ids.extend(submission.wrapup_job.as_deref());
    ids.push(submission.array_job.as_str());
    scheduler::cancel(submission.scheduler, &ids)?;
    Ok(format!(
        "Asked {} to cancel job{} {} of step {step}. Once they have left the queue, `sayukiclus status` wraps the step up: finished calculations keep their results, and stopped ones are failed, to retry or drop.",
        scheduler::label(submission.scheduler),
        if ids.len() == 1 { "" } else { "s" },
        ids.join(" and ")
    ))
}

/// `status`'s share of the wrap-up (section 7.2). A batch whose calculations have
/// ended is wrapped up here when no wrap-up job will do it: the scheduler refused
/// the dependency, or the wrap-up job left the queue without doing it. It never
/// advances, because starting work is for `go` and the wrap-up job. Returns what it
/// did, for `status` to say; a job another command is working on is left alone.
pub fn settle(job: &Job) -> Result<Option<String>> {
    let waiting = |state: &JobState| {
        state
            .steps
            .last()
            .and_then(|step| step.running.as_ref())
            .is_some_and(|batch| batch.submitted.is_some())
    };
    if !waiting(&load_state(job)?) {
        return Ok(None);
    }
    let Ok(_lock) = JobLock::acquire(&job.dir) else {
        return Ok(None);
    };
    let mut state = load_state(job)?;
    if !waiting(&state) {
        return Ok(None);
    }
    let index = state.steps.len() - 1;
    let batch = state.steps[index].running.clone().expect("checked above");
    let submission = batch.submitted.clone().expect("checked above");
    let why = match &submission.wrapup_job {
        None => "the scheduler took no wrap-up job for it".to_string(),
        Some(wrapup) => match scheduler::queue_state(submission.scheduler, wrapup) {
            scheduler::Queue::Gone => format!(
                "its wrap-up job {wrapup} ended without doing it; see {}/{}",
                submission.dir,
                scheduler::WRAPUP_OUTPUT
            ),
            _ => return Ok(None),
        },
    };
    let units = batch_units(job, &state, index, &batch)?;
    let name = state.steps[index].name.clone();
    let workdirs = units.iter().map(|unit| unit.workdir.as_path());
    if scheduler::check_ended(&name, workdirs, &submission).is_err() {
        return Ok(None);
    }
    if let Err(error) = check_molecule(job, &state) {
        return Ok(Some(format!(
            "Step {name} has ended but is not wrapped up: {error}."
        )));
    }
    let mut lines = vec![format!("Wrapped up step {name} here, because {why}.")];
    lines.extend(wrap_up(job, index, &units, &batch, &mut state)?);
    lines.extend(save_and_export(job, &state)?);
    Ok(Some(lines.join("\n")))
}

/// The checks of `check` for one step, run before any of its batches starts,
/// so a template edited before a retry is checked again.
pub(super) fn preflight(job: &Job, index: usize) -> Result<()> {
    let step = &job.spec.steps[index];
    let report = check_job(job, index..index + 1);
    if report.failures() > 0 {
        return Err(SayukiError::new(format!(
            "step {} cannot start:\n{}\nFix these, then run `sayukiclus go` again.",
            step.name,
            report.text(true)
        )));
    }
    Ok(())
}

// Records the step after the last one with its inputs, lowest energy first, and
// launches its first batch: the pilot when the step has one.
fn start_step(job: &Job, state: &mut JobState) -> Result<usize> {
    let index = state.steps.len();
    let step = &job.spec.steps[index];
    preflight(job, index)?;
    let inputs = state.next_inputs();
    if inputs.is_empty() {
        let last = state
            .steps
            .last()
            .map_or("the input", |step| step.name.as_str());
        return Err(SayukiError::new(format!(
            "no structure passed step {last}, so step {} has nothing to run; see `sayukiclus status`",
            step.name
        )));
    }
    if step.task == Task::Sample && inputs.len() != 1 {
        return Err(SayukiError::new(format!(
            "step {} samples one structure, but {} are its input",
            step.name,
            inputs.len()
        )));
    }
    let first = step.pilot.unwrap_or(inputs.len()).min(inputs.len());
    state.steps.push(StepRecord {
        name: step.name.clone(),
        inputs: inputs.clone(),
        waiting: inputs[first..].to_vec(),
        ..StepRecord::default()
    });
    launch_batch(job, state, index, inputs[..first].to_vec(), false, false)?;
    Ok(index)
}

/// Records a batch of step `index` as running and saves the state, before any of
/// its calculations starts. A retry first moves each structure's earlier work
/// directory aside, so the new attempt starts in an empty one and the old log
/// stays for a person to compare.
pub(super) fn launch_batch(
    job: &Job,
    state: &mut JobState,
    index: usize,
    ids: Vec<String>,
    retry: bool,
    from_input: bool,
) -> Result<()> {
    check_molecule(job, state)?;
    if state.molecule.is_none() {
        state.molecule = Some(molecule_of(job));
    }
    if retry {
        let step_dir = job.dir.join(STATE_DIR).join(&state.steps[index].name);
        for id in &ids {
            let attempts = state.steps[index]
                .units
                .get(id)
                .map_or(1, |unit| unit.attempts);
            archive_attempt(&step_dir, id, attempts)?;
        }
        if index + 1 == job.spec.steps.len() {
            state.final_result = None;
        }
    }
    state.steps[index].running = Some(Batch {
        ids,
        retry,
        from_input,
        submitted: None,
    });
    state.save(&job.dir)
}

// `<id>` becomes `<id>.attemptN`. A retry interrupted between this move and the
// save of its batch leaves the name taken, so the next free number is used rather
// than overwriting anything.
fn archive_attempt(step_dir: &Path, id: &str, attempts: u32) -> Result<()> {
    let current = step_dir.join(id);
    if !current.exists() {
        return Ok(());
    }
    let mut number = attempts.max(1);
    loop {
        let target = step_dir.join(format!("{id}.attempt{number}"));
        if !target.exists() {
            fs::rename(&current, &target)?;
            return Ok(());
        }
        number += 1;
    }
}

/// What comes after a wrap-up.
enum Next {
    Stop,
    /// Auto advance retries these unconverged structures once.
    Retry(Vec<String>),
    /// Auto advance starts the next step.
    Step,
}

/// Runs the batch that is running in step `index`, wraps it up, and goes on while
/// the advance mode allows. `lines` already holds what the caller wants said first.
pub(super) fn drive(
    job: &Job,
    state: &mut JobState,
    mut index: usize,
    mut lines: Vec<String>,
    mut ended: bool,
) -> Result<String> {
    let queued = job.site.scheduler().kind.unwrap_or_default() != SchedulerKind::Local;
    let mut automatic = false;
    loop {
        match execute(job, state, index, ended, &mut lines) {
            Ok(true) => {}
            Ok(false) => return Ok(lines.join("\n")),
            // A batch the advance launched by itself, on a compute node that may not
            // submit jobs, stays recorded and unsubmitted for the next `go`; the
            // wrap-up that launched it is saved, and the reason is said last.
            Err(error) if automatic && queued => {
                lines.push(format!(
                    "Automatic advance stopped: {error}. Run `sayukiclus go` where the scheduler accepts jobs to submit step {}.",
                    job.spec.steps[index].name
                ));
                return Ok(lines.join("\n"));
            }
            Err(error) => return Err(error),
        }
        ended = false;
        lines.extend(step_lines(job, state, index));
        match after_batch(job, state, index, &mut lines) {
            Next::Stop => return Ok(lines.join("\n")),
            Next::Retry(ids) => {
                lines.push(format!(
                    "Retrying {} once from {} last geometry: {}",
                    plural(ids.len(), "unconverged structure"),
                    if ids.len() == 1 { "its" } else { "their" },
                    ids.join(", ")
                ));
                launch_batch(job, state, index, ids, true, false)?;
                automatic = true;
            }
            // A next step that cannot start stops the advance; the step that just
            // finished is saved, and the reason is the last thing said.
            Next::Step => match start_step(job, state) {
                Ok(next) => {
                    index = next;
                    automatic = true;
                }
                Err(error) => {
                    lines.push(format!("Automatic advance stopped: {error}"));
                    return Ok(lines.join("\n"));
                }
            },
        }
    }
}

fn plural(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}

fn after_batch(job: &Job, state: &JobState, index: usize, lines: &mut Vec<String>) -> Next {
    let step = &job.spec.steps[index];
    let record = &state.steps[index];
    if !record.waiting.is_empty() {
        lines.push(format!(
            "Pilot: {} of the {} structures of step {} ran. Check them, then run `sayukiclus go` for the other {}.",
            record.inputs.len() - record.waiting.len(),
            record.inputs.len(),
            step.name,
            record.waiting.len()
        ));
        return Next::Stop;
    }
    let auto = job.spec.advance == Advance::Auto;
    // A sampling step is never retried by itself: rerunning CREST costs hours and
    // replaces every conformer, which is a person's decision.
    if auto && step.task != Task::Sample {
        let ids = record
            .units
            .iter()
            .filter(|(_, unit)| {
                unit.state == StructureState::Unconverged
                    && unit.attempts < 2
                    && unit.dropped.is_none()
            })
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>();
        if !ids.is_empty() {
            return Next::Retry(ids);
        }
    }
    if let Some(final_result) = &state.final_result {
        lines.extend(final_lines(final_result));
        lines.push(if final_result.entries.is_empty() {
            "The route is finished without a final structure.".to_string()
        } else {
            format!(
                "Wrote {RESULTS_DIR}/: the final ensemble is {RESULTS_DIR}/{ENSEMBLE_FILE}, ranked in {RESULTS_DIR}/{SUMMARY_FILE}. The route is finished."
            )
        });
        return Next::Stop;
    }
    if !auto || record.kept.is_empty() {
        lines.push(next_action(job, state, &Activity::Idle));
        return Next::Stop;
    }
    if ranked_methods(job, step.program, record).len() > 1 {
        lines.push(format!(
            "Automatic advance stopped: step {} ranks energies of more than one method. Retry the structures of the old method, or run `sayukiclus go` if the methods differ only in convergence settings.",
            step.name
        ));
        return Next::Stop;
    }
    let held = record
        .results
        .values()
        .filter(|unit| unit.is_held())
        .count();
    let total = record.results.len();
    if held as f64 > job.spec.max_held * total as f64 {
        lines.push(format!(
            "Automatic advance stopped: step {} holds {held} of its {total} structures, more than max_held {:.2} allows. Retry, accept, or drop them, then run `sayukiclus go`.",
            step.name, job.spec.max_held
        ));
        return Next::Stop;
    }
    lines.push(format!(
        "Advancing automatically to step {} ({}).",
        job.spec.steps[index + 1].name,
        plural(record.kept.len(), "structure")
    ));
    Next::Step
}

/// Moves the running batch of step `index` on: runs it here, or submits it, or
/// finds that the scheduler has finished it. Returns true once the batch is
/// wrapped up and saved; false when it is with the scheduler, after saying so in
/// `lines`. `ended` says the caller knows the calculations have ended, as the
/// wrap-up job does: its dependency waited for them.
fn execute(
    job: &Job,
    state: &mut JobState,
    index: usize,
    ended: bool,
    lines: &mut Vec<String>,
) -> Result<bool> {
    let step = &job.spec.steps[index];
    check_molecule(job, state)?;
    let batch = state.steps[index]
        .running
        .clone()
        .ok_or_else(|| SayukiError::new(format!("step {} has no batch to run", step.name)))?;
    let units = batch_units(job, state, index, &batch)?;
    match &batch.submitted {
        Some(submission) => {
            if !ended {
                let workdirs = units.iter().map(|unit| unit.workdir.as_path());
                if let Err(still) = scheduler::check_ended(&step.name, workdirs, submission) {
                    lines.push(still);
                    return Ok(false);
                }
            }
        }
        None => {
            let pending = prepare_units(job, step, &step_method(job, step)?, &units)?;
            match job.site.scheduler().kind.unwrap_or_default() {
                SchedulerKind::Local => run_local(job, pending)?,
                _ if pending.is_empty() => {}
                kind => {
                    let settings = scheduler::BatchSettings {
                        kind,
                        step,
                        cores: step_cores(job, step),
                        memory_gb: step_memory(job, step),
                        walltime: step
                            .walltime
                            .clone()
                            .or_else(|| job.spec.walltime.clone())
                            .or_else(|| job.site.scheduler().walltime),
                    };
                    // The array is recorded the moment the scheduler has it, before
                    // the wrap-up job is asked for, so no later failure can leave a
                    // queued array that the next `go` would submit again.
                    let submission = scheduler::submit_array(job, &settings, &pending)?;
                    let array_job = submission.array_job.clone();
                    let running = state.steps[index]
                        .running
                        .as_mut()
                        .expect("the batch is running");
                    running.submitted = Some(submission);
                    state.save(&job.dir).map_err(|error| {
                        SayukiError::new(format!(
                            "submitted step {} as {} job {array_job}, but could not record it: {error}. Cancel job {array_job} before the next `sayukiclus go`, which would submit the step again",
                            step.name,
                            scheduler::label(kind)
                        ))
                    })?;
                    let submission = state.steps[index]
                        .running
                        .as_mut()
                        .and_then(|batch| batch.submitted.as_mut())
                        .expect("recorded above");
                    lines.push(scheduler::submit_wrapup(
                        job,
                        &settings,
                        submission,
                        pending.len(),
                    ));
                    state.save(&job.dir)?;
                    return Ok(false);
                }
            }
        }
    }
    lines.extend(wrap_up(job, index, &units, &batch, state)?);
    lines.extend(save_and_export(job, state)?);
    Ok(true)
}

pub(super) fn step_method(job: &Job, step: &Step) -> Result<Method> {
    resolve_method(
        step,
        &job.site,
        &job.dir,
        &job.spec.structure,
        Some(&job.structure_text),
        job.spec.solvent,
    )
}

/// The methods the structures of step `index` that a selection can use ran with,
/// each with its IDs, in the order first met. More than one means the step's
/// energies come from different methods: a pilot followed by a change of method,
/// or a retry after one (issue #35). Older attempts can use the retained input;
/// an unidentifiable attempt cannot establish that a pilot is safe to continue.
pub(super) fn ranked_methods(
    job: &Job,
    program: Program,
    record: &StepRecord,
) -> Vec<(String, Vec<String>)> {
    let mut methods: Vec<(String, Vec<String>)> = Vec::new();
    for (id, unit) in &record.results {
        if !unit.passes() {
            continue;
        }
        let method = record
            .units
            .get(id)
            .and_then(|own| recorded_words(job, program, own))
            .or_else(|| recorded_words(job, program, unit))
            .unwrap_or_else(|| "method unavailable for this attempt".to_string());
        match methods.iter_mut().find(|(known, _)| *known == method) {
            Some((_, ids)) => ids.push(id.clone()),
            None => methods.push((method, vec![id.clone()])),
        }
    }
    methods
}

/// The structures of step `index` a selection can use whose recorded method is
/// not the one job.toml gives the step now, with that method's words. `retry`
/// may run these again although they converged.
pub(super) fn stale_method_ids(
    job: &Job,
    state: &JobState,
    index: usize,
) -> Result<(String, Vec<String>)> {
    let step = &job.spec.steps[index];
    let current = method_description(job, step, &step_method(job, step)?);
    let Some(record) = state.steps.get(index) else {
        return Ok((current, Vec::new()));
    };
    if step.task == Task::Sample {
        return Ok((current, Vec::new()));
    }
    let ids = ranked_methods(job, step.program, record)
        .into_iter()
        .filter(|(method, _)| *method != current)
        .flat_map(|(_, ids)| ids)
        .collect();
    Ok((current, ids))
}

/// Writes the inputs and `run.sh` of the step's recorded batch without running
/// them, for a person to read first (`retry --prepare`). The batch stays
/// recorded, and `go` runs it, writing the inputs again from the method, so a
/// change belongs in `job.toml` or the template, never in these files.
pub(super) fn prepare_batch(
    job: &Job,
    state: &JobState,
    index: usize,
) -> Result<Vec<(String, PathBuf)>> {
    let step = &job.spec.steps[index];
    check_molecule(job, state)?;
    let batch = state.steps[index]
        .running
        .clone()
        .ok_or_else(|| SayukiError::new(format!("step {} has no batch to run", step.name)))?;
    let units = batch_units(job, state, index, &batch)?;
    prepare_units(job, step, &step_method(job, step)?, &units)
}

// The calculations of a batch. Each starts from the geometry the step gave it; a
// retry starts from the structure's last geometry in this step instead (an
// unconverged run's restart, a suspicious one's result) unless asked to start over.
// The old record stays until the wrap-up, so a resumed retry finds the same start.
fn batch_units(job: &Job, state: &JobState, index: usize, batch: &Batch) -> Result<Vec<Unit>> {
    let step_dir = job.dir.join(STATE_DIR).join(&job.spec.steps[index].name);
    batch
        .ids
        .iter()
        .map(|id| -> Result<Unit> {
            let reference = state
                .atoms_before(index, id)
                .ok_or_else(|| SayukiError::new(format!("structure {id} has no geometry")))?
                .to_vec();
            let start = match state.steps[index].units.get(id) {
                Some(unit) if batch.retry && !batch.from_input => {
                    unit.atoms.clone().unwrap_or_else(|| reference.clone())
                }
                _ => reference.clone(),
            };
            Ok(Unit {
                id: id.clone(),
                workdir: step_dir.join(id),
                start,
                reference,
            })
        })
        .collect()
}

/// Writes `run.sh` and the program input for each calculation that has not ended,
/// and returns those calculations. A directory without `exit_code` is cleared first.
fn prepare_units(
    job: &Job,
    step: &Step,
    method: &Method,
    units: &[Unit],
) -> Result<Vec<(String, PathBuf)>> {
    let cores = step_cores(job, step);
    let memory_gb = step_memory(job, step);
    let command = job.site.command(step.program);
    let load = job.site.program(step.program).load.unwrap_or_default();
    let (words, _) = method_parts(job, step, method);
    let mut pending = Vec::new();
    for unit in units {
        if unit.workdir.join(EXIT_CODE_FILE).exists() {
            continue;
        }
        clear_workdir(&unit.workdir)?;
        let title = one_line(&format!("{} {} {}", job.name, step.name, unit.id));
        let calculation = Calculation {
            program: step.program,
            task: step.task,
            method,
            fill: Fill {
                charge: job.charge,
                multiplicity: job.multiplicity,
                atoms: &unit.start,
                solvent: job.spec.solvent,
                cores,
                memory_gb,
                title: &title,
            },
            command: &command,
            options: &step.options,
        };
        let run = prepare(&calculation, &unit.workdir)
            .map_err(|error| SayukiError::new(format!("step {}: {error}", step.name)))?;
        let script = script_text(&job.name, &step.name, &unit.id, &load, &run);
        fs::write(unit.workdir.join(SCRIPT_FILE), script)?;
        fs::write(unit.workdir.join(METHOD_FILE), format!("{words}\n"))?;
        pending.push((unit.id.clone(), unit.workdir.clone()));
    }
    Ok(pending)
}

// Clears a calculation directory before it runs again. Its path is
// `.sayuki/<step>/<id>`, from names `JobState::load` checked; a directory there
// that is a link, or a step directory that is one, was not made by SayukiClus,
// and nothing is removed through it.
fn clear_workdir(workdir: &Path) -> Result<()> {
    for path in [workdir.parent(), Some(workdir)].into_iter().flatten() {
        if fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return Err(SayukiError::new(format!(
                "{} is a link, not a directory SayukiClus made; move it away, then run the command again",
                path.display()
            )));
        }
    }
    if fs::symlink_metadata(workdir).is_ok() {
        fs::remove_dir_all(workdir)?;
    }
    fs::create_dir_all(workdir)?;
    Ok(())
}

/// A calculation's `run.sh`. The script is the whole calculation, so a person can
/// rerun it by hand, and a scheduler job runs the same file. The site's load lines
/// and the program's command are shell by design; the names in the header comment
/// are not, and the job's comes from its directory, which may hold any character,
/// so they are put on one line (`one_line`) and can never start a line of shell.
fn script_text(job: &str, step: &str, id: &str, load: &str, run: &str) -> String {
    format!(
        "#!/bin/sh\n# SayukiClus: job {}, step {}, structure {}\ncd \"$(dirname \"$0\")\" || exit 1\n{}{}\n",
        one_line(job),
        one_line(step),
        one_line(id),
        if load.trim().is_empty() {
            String::new()
        } else {
            format!("{}\n", load.trim_end())
        },
        run
    )
}

/// Text for a comment or a title line: every control character and every Unicode
/// line or paragraph separator becomes `?`, so the text stays on its line in a
/// script, and a program's title line, wherever it came from. Spaces and other
/// Unicode stay as they are.
pub(super) fn one_line(text: &str) -> String {
    text.chars()
        .map(|ch| {
            if ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}') {
                '?'
            } else {
                ch
            }
        })
        .collect()
}

// Runs the prepared calculations on this machine, `parallel` at a time.
fn run_local(job: &Job, pending: Vec<(String, PathBuf)>) -> Result<()> {
    let pending = pending
        .into_iter()
        .map(|(_, workdir)| workdir)
        .collect::<Vec<_>>();
    let parallel = (job.spec.parallel as usize).min(pending.len()).max(1);
    let queue = Mutex::new(pending.into_iter());
    let failures = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..parallel {
            scope.spawn(|| loop {
                let next = queue.lock().expect("queue lock").next();
                let Some(workdir) = next else {
                    break;
                };
                if let Err(error) = run_script(&workdir) {
                    failures
                        .lock()
                        .expect("failure lock")
                        .push(error.to_string());
                }
            });
        }
    });
    let failures = failures.into_inner().expect("failure lock");
    if let Some(first) = failures.first() {
        return Err(SayukiError::new(first.clone()));
    }
    Ok(())
}

// A program that fails still ends here normally: its exit status is recorded and
// the log decides. Only a script that cannot be started at all is an error. The
// times of `started` and `exit_code` are what `status` estimates the rest from.
fn run_script(workdir: &Path) -> Result<()> {
    fs::write(workdir.join(STARTED_FILE), "")?;
    let status = Command::new("sh")
        .arg(SCRIPT_FILE)
        .current_dir(workdir)
        .status()
        .map_err(|error| {
            SayukiError::new(format!(
                "failed to start sh in {}: {error}",
                workdir.display()
            ))
        })?;
    let code = status.code().unwrap_or(-1);
    fs::write(workdir.join(EXIT_CODE_FILE), format!("{code}\n"))?;
    Ok(())
}

fn relative(job: &Job, path: &Path) -> String {
    path.strip_prefix(&job.dir)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

fn read_log(workdir: &Path) -> String {
    fs::read(workdir.join(LOG_FILE))
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default()
}

fn thermo_options(job: &Job, program: Program) -> ThermoOptions {
    let settings = &job.spec.thermo;
    let mut options = ThermoOptions {
        engine: match program {
            Program::Gaussian => ThermoEngine::Gaussian,
            _ => ThermoEngine::Orca,
        },
        model: match settings.model {
            ThermoModel::Rrho => sayuki_core::thermo::ThermoModel::Rrho,
            ThermoModel::Qrrho => sayuki_core::thermo::ThermoModel::Qrrho,
        },
        temperature: settings.temperature,
        qrrho_cutoff_cm: settings.qrrho_cutoff,
        ..ThermoOptions::default()
    };
    options.set_frequency_scale(settings.freq_scale);
    if let Some(concentration) = settings.concentration_molar {
        options.standard_state = ThermoStandardState::Molar;
        options.concentration_molar = concentration;
    }
    options
}

/// job.toml's `[thermo]`, as a `ThermoRecord` records what it was computed with.
pub(super) fn thermo_basis(job: &Job) -> ThermoBasis {
    let settings = &job.spec.thermo;
    ThermoBasis {
        temperature: settings.temperature,
        model: thermo_options(job, Program::Gaussian)
            .model
            .as_str()
            .to_string(),
        freq_scale: settings.freq_scale,
        qrrho_cutoff: settings.qrrho_cutoff,
        concentration_molar: settings.concentration_molar,
    }
}

/// Bind the calculation's energy and geometry to the frequency log. Only hash
/// text already read for thermochemistry, at collection and on a change of basis.
/// Equal electronic energies alone do not identify a conformer's frequencies.
fn thermo_record(
    job: &Job,
    program: Program,
    unit: &UnitRecord,
    log: &str,
) -> Result<ThermoRecord> {
    let mut digest = String::with_capacity(64);
    for byte in Sha256::digest(log.as_bytes()) {
        write!(digest, "{byte:02x}").expect("writing to a string");
    }
    let old = unit.thermo.as_ref();
    if old
        .and_then(|t| t.log_sha256.as_ref())
        .is_some_and(|hash| *hash != digest)
    {
        return Err(SayukiError::new(format!(
            "{LOG_FILE} differs from the recorded frequency log; restore the original file"
        )));
    }
    let energy = unit
        .energy_hartree
        .ok_or_else(|| SayukiError::new("missing electronic energy"))?;
    let frame = Frame {
        atoms: unit
            .atoms
            .clone()
            .ok_or_else(|| SayukiError::new("the state holds no geometry for it"))?,
        comment: String::new(),
        source_index: 1,
        // The standalone tool can fall back to an input E. A job must be
        // able to compare two independently read energies.
        energy_hartree: None,
        energy_key: None,
        charge: Some(job.charge),
        multiplicity: Some(job.multiplicity),
        metadata: Default::default(),
    };
    let options = thermo_options(job, program);
    let parsed = parse_thermo_log(options.engine, log)?;
    let properties = thermo_properties(&frame, &parsed, &options)?;
    // Allow for JSON roundoff when replaying saved Hartree values.
    const TOLERANCE: f64 = 1e-9;
    if (properties.electronic_energy_hartree - energy).abs() > TOLERANCE {
        return Err(SayukiError::new(format!(
            "{LOG_FILE} frequency analysis energy {} differs from the recorded electronic energy {energy}",
            properties.electronic_energy_hartree
        )));
    }
    // Legacy jobs have no digest. Require the same corrections at the old
    // settings before adopting a log. Very old states retain only T and model,
    // so the other current settings must reproduce the saved numbers.
    if let Some(previous) = old.filter(|t| t.log_sha256.is_none()) {
        let mut prior = options.clone();
        prior.temperature = previous.temperature;
        prior.model = parse_thermo_model(&previous.model)?;
        if let Some(basis) = &previous.basis {
            prior.set_frequency_scale(basis.freq_scale);
            prior.qrrho_cutoff_cm = basis.qrrho_cutoff;
            prior.standard_state = ThermoStandardState::Gas;
            if let Some(concentration) = basis.concentration_molar {
                prior.standard_state = ThermoStandardState::Molar;
                prior.concentration_molar = concentration;
            }
        }
        let replay = thermo_properties(&frame, &parsed, &prior)?;
        if (replay.zpe_hartree - previous.zpe).abs() > TOLERANCE
            || (replay.h_correction_hartree - previous.hcorr).abs() > TOLERANCE
            || (replay.g_correction_hartree - previous.gcorr).abs() > TOLERANCE
        {
            return Err(SayukiError::new(format!(
                "{LOG_FILE} does not reproduce the saved thermochemistry; restore the original frequency log and settings"
            )));
        }
    }
    Ok(ThermoRecord {
        log_sha256: Some(digest),
        zpe: properties.zpe_hartree,
        hcorr: properties.h_correction_hartree,
        gcorr: properties.g_correction_hartree,
        h: properties.h_hartree,
        g: properties.g_hartree,
        temperature: options.temperature,
        model: options.model.as_str().to_string(),
        basis: Some(thermo_basis(job)),
    })
}

/// Computes the thermochemistry of a frequency step again for each structure whose
/// record was computed with `[thermo]` settings other than job.toml's, from the log
/// its calculation kept (issue #17). Without this, a temperature changed after the
/// frequency step would rank a single point plus a correction from the old
/// temperature under the new one. A record that cannot be computed again keeps
/// its numbers and its basis, and `final_sums` leaves the structure out with why,
/// so restoring the settings restores it. A record from before the basis was kept
/// is computed again once. An unreadable legacy log cannot establish a basis.
fn refresh_thermo(job: &Job, state: &mut JobState) -> Vec<String> {
    let basis = thermo_basis(job);
    let mut lines = Vec::new();
    for (index, step) in job.spec.steps.iter().enumerate() {
        if !step.task.has_frequencies() {
            continue;
        }
        let Some(record) = state.steps.get_mut(index) else {
            break;
        };
        let mut changed = 0;
        let mut failed = Vec::new();
        let ids = record.results.keys().cloned().collect::<Vec<_>>();
        for id in ids {
            let unit = &record.results[&id];
            let Some(old) = &unit.thermo else {
                continue;
            };
            if old.basis.as_ref() == Some(&basis) {
                continue;
            }
            let workdir = job.dir.join(&unit.workdir);
            let computed = fs::read(workdir.join(LOG_FILE))
                .map_err(|error| SayukiError::new(format!("cannot read its {LOG_FILE}: {error}")))
                .and_then(|bytes| {
                    thermo_record(job, step.program, unit, &String::from_utf8_lossy(&bytes))
                });
            match computed {
                Ok(new) => {
                    // Persist a migrated basis even when the numeric values agree.
                    changed += 1;
                    for map in [&mut record.results, &mut record.units] {
                        if let Some(unit) = map.get_mut(&id) {
                            unit.thermo = Some(new.clone());
                        }
                    }
                }
                Err(error) => failed.push(format!("{id} ({error})")),
            }
        }
        if changed > 0 {
            lines.push(format!(
                "Thermochemistry of step {} computed again for {} with job.toml's [thermo] ({:.2} K).",
                step.name,
                plural(changed, "structure"),
                basis.temperature
            ));
        }
        if !failed.is_empty() {
            lines.push(format!(
                "Thermochemistry of step {} could not be computed again with job.toml's [thermo] for {}; these structures have no {}.G until it can, or until [thermo] is restored.",
                step.name,
                failed.join(", "),
                step.name
            ));
        }
    }
    lines
}

fn unit_record(state: StructureState, reasons: Vec<String>, workdir: String) -> UnitRecord {
    UnitRecord {
        state,
        reasons,
        checks: Vec::new(),
        workdir,
        energy_hartree: None,
        thermo: None,
        imaginary_cm: Vec::new(),
        s2: None,
        atoms: None,
        attempts: 1,
        method: None,
        input_details: None,
        accepted: None,
        dropped: None,
    }
}

fn recorded_method(workdir: &Path) -> Option<String> {
    let text = fs::read_to_string(workdir.join(METHOD_FILE)).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

// Merges a batch into its step: each structure's new record replaces its old one,
// with the attempt counted, and the step's selection and the final result are
// computed again from everything the step holds.
fn wrap_up(
    job: &Job,
    index: usize,
    units: &[Unit],
    batch: &Batch,
    state: &mut JobState,
) -> Result<Vec<String>> {
    let step = &job.spec.steps[index];
    let mut record = std::mem::take(&mut state.steps[index]);
    let merged = merge_batch(job, step, units, batch, state, &mut record);
    state.steps[index] = record;
    merged?;
    state.steps[index].running = None;
    select_after_change(job, state, index)
}

fn merge_batch(
    job: &Job,
    step: &Step,
    units: &[Unit],
    batch: &Batch,
    state: &mut JobState,
    record: &mut StepRecord,
) -> Result<()> {
    for unit in units {
        let workdir = relative(job, &unit.workdir);
        let attempts = match record.units.get(&unit.id) {
            Some(previous) if batch.retry => previous.attempts + 1,
            _ => 1,
        };
        let log = read_log(&unit.workdir);
        // A log or result file that cannot be read fails its own structure and
        // nothing more: an error here would leave the whole batch running, and
        // every later wrap-up would stop at the same file.
        let evidence = match Evidence::read(step.program, step.task, &log) {
            Ok(evidence) => evidence,
            Err(error) => {
                let mut entry = unit_record(
                    StructureState::Failed,
                    vec![format!("could not read {LOG_FILE}: {error}")],
                    workdir,
                );
                entry.attempts = attempts;
                entry.method = recorded_method(&unit.workdir);
                if step.task == Task::Sample {
                    forget_conformers(state, record, &unit.id);
                } else {
                    record.results.insert(unit.id.clone(), entry.clone());
                }
                record.units.insert(unit.id.clone(), entry);
                continue;
            }
        };
        let mut verdict = evidence.verdict(step.program, step.task);
        if !unit.workdir.join(EXIT_CODE_FILE).exists() {
            verdict = unfinished(&log);
        } else if verdict != Verdict::Converged && evidence.failure.is_none() {
            if let Some(killed) = killed(&unit.workdir) {
                verdict = killed;
            }
        }
        if step.task == Task::Sample {
            forget_conformers(state, record, &unit.id);
            let (unit_state, reasons) = decide(&verdict, &[]);
            let mut entry = unit_record(unit_state, reasons, workdir.clone());
            entry.attempts = attempts;
            entry.method = recorded_method(&unit.workdir);
            record.units.insert(unit.id.clone(), entry);
            if verdict == Verdict::Converged {
                if let Err(error) = sampled_conformers(
                    job,
                    step,
                    unit,
                    &workdir,
                    state,
                    record,
                    evidence.goat_conformers,
                ) {
                    forget_conformers(state, record, &unit.id);
                    let entry = record.units.get_mut(&unit.id).expect("inserted above");
                    entry.state = StructureState::Failed;
                    entry.reasons = vec![format!(
                        "could not read {}: {error}",
                        ensemble_file(step.program)
                    )];
                }
            }
            continue;
        }
        let mut entry = gate_unit(job, step, unit, &log, &evidence, &verdict)?;
        entry.input_details = retained_details(&unit.workdir, step.program);
        entry.workdir = workdir;
        entry.attempts = attempts;
        entry.method = recorded_method(&unit.workdir);
        record.units.insert(unit.id.clone(), entry.clone());
        record.results.insert(unit.id.clone(), entry);
    }
    Ok(())
}

// A calculation without `exit_code` was stopped by the scheduler before its script
// ended: a time limit, a cancel, or a failed node. Whatever its log says, it is not
// a result, though its last geometry can still be a restart for `retry`. Only a
// batch that went to a scheduler gets here; one run on this machine is wrapped up
// after every calculation wrote `exit_code`.
//
// It is failed, not unconverged. Section 6.4 calls a run unconverged when the
// program ended without convergence evidence, and this one never ended. The state
// also decides automatic advance, which retries only unconverged structures: a
// wrap-up job must not undo a person's `scancel`, and the same time limit would stop
// the same calculation again. The partial log's own verdict is not repeated either:
// a Gaussian `Opt Freq` stopped during its frequencies reads as an optimization
// without a frequency table, and that advice (the template lacks `Freq`) is wrong.
fn unfinished(log: &str) -> Verdict {
    if log.trim().is_empty() {
        return Verdict::Failed(
            "the calculation never ran or left no log; the scheduler may have cancelled it"
                .to_string(),
        );
    }
    Verdict::Failed(
        "the calculation was stopped before it ended (time limit, cancel, or node failure); retry or drop it".to_string(),
    )
}

// A program killed by SIGKILL ends `run.sh` with status 137 (128 + 9), and its log
// just stops, which alone reads as unconverged. On a cluster the usual sender is
// the job's memory limit: Slurm and PBS kill the process that went over it and
// leave the script running, so `exit_code` is still written. It is failed, so
// automatic advance does not run it again with the same memory. A log that names
// its own cause keeps that cause; a converged log is never touched.
fn killed(workdir: &Path) -> Option<Verdict> {
    let code = fs::read_to_string(workdir.join(EXIT_CODE_FILE)).ok()?;
    (code.trim() == "137").then(|| {
        Verdict::Failed(
            "the program was killed (exit status 137), usually for using more memory than the job asked for; raise memory_gb for the step, then retry".to_string(),
        )
    })
}

// Sampling again replaces the conformers an earlier attempt produced, records and
// IDs alike.
fn forget_conformers(state: &mut JobState, record: &mut StepRecord, parent: &str) {
    let old = state
        .structures
        .values()
        .filter(|structure| {
            structure.parent.as_deref() == Some(parent)
                && record.results.contains_key(&structure.id)
        })
        .map(|structure| structure.id.clone())
        .collect::<Vec<_>>();
    for id in old {
        record.results.remove(&id);
        state.structures.remove(&id);
    }
}

/// Batches and manual decisions replace the latest selection unconditionally.
/// Bring earlier results (including a pilot) onto the same basis first. Once
/// the selection is saved, automatic advance may immediately consume its IDs.
pub(super) fn select_after_change(
    job: &Job,
    state: &mut JobState,
    index: usize,
) -> Result<Vec<String>> {
    let lines = refresh_thermo(job, state);
    select_step(job, state, index)?;
    update_final(job, state)?;
    Ok(lines)
}

/// Selects among the structures of step `index` that passed.
fn select_step(job: &Job, state: &mut JobState, index: usize) -> Result<()> {
    let step = &job.spec.steps[index];
    let basis = thermo_basis(job);
    let candidates = state.steps[index]
        .results
        .iter()
        .filter(|(_, unit)| unit.passes())
        .filter_map(|(id, unit)| {
            Some(Candidate {
                id,
                atoms: unit.atoms.as_deref()?,
                energy_hartree: unit.energy_hartree?,
                gibbs_hartree: unit
                    .thermo
                    .as_ref()
                    .filter(|t| t.basis.as_ref() == Some(&basis))
                    .map(|t| t.g),
            })
        })
        .collect::<Vec<_>>();
    let temperature = job.spec.thermo.temperature;
    let mut selection = select_for_job(
        &candidates,
        &step.keep,
        false,
        temperature,
        job.spec.checks.protected_centers.is_empty(),
    )?;
    // Each reason names the quantity and temperature it was screened at. A
    // missing G already says both ("no G at T K"), and `stale_g_exclusion`
    // recognises that prefix, with or without the suffix earlier builds added.
    for reason in selection.dropped.values_mut() {
        if reason.starts_with("no G at ") {
            continue;
        }
        *reason = format!(
            "{reason} ({} at {temperature} K)",
            step.keep.quantity.label()
        );
    }
    let record = &mut state.steps[index];
    record.kept = selection.kept.into_iter().map(|(id, _)| id).collect();
    record.dropped = selection.dropped;
    record.kept_with = Some(step.keep.clone());
    record.kept_at = Some(job.spec.thermo.temperature);
    // The report can try a G window even when the recorded window used E.
    record.screening_basis = step.task.has_frequencies().then_some(basis);
    Ok(())
}

/// Selects again where `keep` in job.toml changed since the selection was made,
/// which is how a rule tried in `report.html` takes effect: the latest step, while
/// no later step has taken its structures, and the final ensemble. Report a
/// legacy migration even if the same IDs survive: `go` saves the new rules only
/// when there is something to report. A changed `[thermo]` computes the
/// frequency steps' thermochemistry again (`refresh_thermo`), and a changed
/// `[final] energy` sums and ranks the final ensemble again (issue #18), so the
/// state, `summary.csv`, and `methods.txt` always describe one final energy.
pub(super) fn reselect(job: &Job, state: &mut JobState) -> Result<Vec<String>> {
    let Some(index) = state.steps.len().checked_sub(1) else {
        return Ok(Vec::new());
    };
    let mut lines = refresh_thermo(job, state);
    let mut refresh = !lines.is_empty();
    let step = &job.spec.steps[index];
    let record = &state.steps[index];
    if record.is_complete()
        && (record.kept_with.as_ref() != Some(&step.keep)
            || record.kept_at != Some(job.spec.thermo.temperature)
            || record.stale_g_exclusion()
            || (step.task.has_frequencies()
                && (refresh || record.screening_basis.as_ref() != Some(&thermo_basis(job)))))
    {
        let before = record.kept.len();
        select_step(job, state, index)?;
        let kept = &state.steps[index].kept;
        lines.push(format!(
            "Step {} selected again with keep {}: {} kept, {before} before.",
            step.name,
            step.keep.toml_value(),
            kept.len()
        ));
        refresh = true;
    }
    let final_keep = &job.spec.final_energy.keep;
    let expression = &job.spec.final_energy.expression;
    let old_final = state.final_result.as_ref().map(|record| {
        (
            record.keep.as_ref() != Some(final_keep),
            record.expression != *expression,
            record
                .entries
                .iter()
                .map(|entry| entry.id.clone())
                .collect::<Vec<_>>(),
        )
    });
    // Electronic-only routes have no frequency records to invalidate.
    if let Some(record) = &state.final_result {
        if record.temperature != job.spec.thermo.temperature {
            lines.push(format!(
                "Final populations selected again at {} K (previously {} K).",
                job.spec.thermo.temperature, record.temperature
            ));
            refresh = true;
        } else if record.free_energy && record.thermo_basis.is_none() {
            lines.push("Updated the final free energy's standard-state record.".to_string());
            refresh = true;
        }
    }
    if refresh
        || old_final
            .as_ref()
            .is_some_and(|(changed, summed, _)| *changed || *summed)
    {
        update_final(job, state)?;
        if let (Some((changed, summed, ids)), Some(record)) = (old_final, &state.final_result) {
            let now = record.entries.iter().map(|entry| entry.id.as_str());
            if summed {
                lines.push(format!(
                    "The final energy is now {expression}: the final ensemble was summed and selected again with keep {}: {} structures, {} before.",
                    final_keep.toml_value(),
                    record.entries.len(),
                    ids.len()
                ));
            } else if changed || !now.eq(ids.iter().map(String::as_str)) {
                lines.push(format!(
                    "The final ensemble was selected again with keep {}: {} structures, {} before.",
                    final_keep.toml_value(),
                    record.entries.len(),
                    ids.len()
                ));
            }
        }
    }
    Ok(lines)
}

/// The final result exists exactly while the last step is complete.
fn update_final(job: &Job, state: &mut JobState) -> Result<()> {
    state.final_result = if state.steps.len() == job.spec.steps.len()
        && state.steps.last().is_some_and(StepRecord::is_complete)
    {
        Some(final_energy(job, state)?)
    } else {
        None
    };
    Ok(())
}

/// Saves the state and rebuilds `results/` from it, in that order, so the folder
/// never shows a state that was not saved. A failed export does not undo the
/// wrap-up: the state is already safe and `results` can rebuild the folder,
/// so the failure comes back as a line to print rather than an error.
pub(super) fn save_and_export(job: &Job, state: &JobState) -> Result<Option<String>> {
    state.save(&job.dir)?;
    Ok(write_results(job, state).err().map(|error| {
        format!("Could not rebuild {RESULTS_DIR}/: {error}. The step is wrapped up; run `sayukiclus results` to try again.")
    }))
}

// One structure through the gate, with its thermochemistry when the step computed
// frequencies.
fn gate_unit(
    job: &Job,
    step: &Step,
    unit: &Unit,
    log: &str,
    evidence: &Evidence,
    verdict: &Verdict,
) -> Result<UnitRecord> {
    let mut verdict = verdict.clone();
    // A result file the program left damaged, as a killed xTB leaves a cut
    // `xtbopt.xyz`, fails a converged structure and only costs any other its
    // restart geometry.
    let geometry = match result_geometry(step.program, step.task, &unit.workdir, log, &unit.start) {
        Ok(geometry) => geometry,
        Err(error) => {
            if verdict == Verdict::Converged {
                verdict = Verdict::Failed(format!(
                    "{} left a result geometry that cannot be read: {error}",
                    step.program.label()
                ));
            }
            None
        }
    };
    verdict = verdict.require_result_geometry(step.program, geometry.is_some());
    let mut found = Vec::new();
    if verdict == Verdict::Converged {
        let atoms = geometry.as_deref().expect("checked above");
        match findings(
            &GateInput {
                task: step.task,
                multiplicity: job.multiplicity,
                reference: &unit.reference,
                result: atoms,
                evidence,
            },
            &job.spec.checks,
        ) {
            Ok(list) => found = list,
            Err(error) => verdict = Verdict::Failed(error.to_string()),
        }
    }
    let (structure_state, reasons) = decide(&verdict, &found);
    let mut entry = unit_record(structure_state, reasons, String::new());
    entry.checks = found.iter().map(|finding| finding.check).collect();
    entry.energy_hartree = evidence.energy_hartree;
    entry.imaginary_cm = evidence.imaginary_frequencies();
    entry.s2 = evidence.s2;
    entry.atoms = geometry;
    // The electronic result of an intentional partial Hessian can be accepted.
    // No thermochemistry is stored, so a final expression requiring G stays incomplete.
    if step.task.has_frequencies()
        && !entry.checks.contains(&sayuki_core::gate::Check::Modes)
        && matches!(
            structure_state,
            StructureState::Converged | StructureState::Suspicious
        )
    {
        match thermo_record(job, step.program, &entry, log) {
            Ok(thermo) => entry.thermo = Some(thermo),
            Err(error) => {
                entry.state = StructureState::Failed;
                entry.reasons = vec![format!("thermochemistry failed: {error}")];
            }
        }
    }
    Ok(entry)
}

// Check each sampled geometry against the seed before deduplication. CREST
// supplies one search verdict. GOAT also marks each local optimization and
// reports how many frames belong to the final ensemble.
fn sampled_conformers(
    job: &Job,
    step: &Step,
    unit: &Unit,
    workdir: &str,
    state: &mut JobState,
    record: &mut StepRecord,
    expected: Option<usize>,
) -> Result<()> {
    let conformers = sample_ensemble(&unit.workdir, step.program)?;
    if let Some(count) = expected {
        if conformers.len() != count {
            return Err(SayukiError::new(format!(
                "GOAT reported {count} conformers but the ensemble contains {}",
                conformers.len()
            )));
        }
    }
    if conformers.is_empty() {
        let entry = record.units.get_mut(&unit.id).expect("inserted above");
        entry.state = StructureState::Failed;
        entry.reasons = vec![format!(
            "{} terminated normally but wrote no {}",
            step.program.label(),
            ensemble_file(step.program)
        )];
        return Ok(());
    }
    let evidence = Evidence::default();
    for (index, frame) in conformers.iter().enumerate() {
        let id = conformer_id(index);
        let verdict = if step.program == Program::Orca
            && frame.metadata.get("converged").map(String::as_str) != Some("true")
        {
            Verdict::Unconverged("GOAT did not mark this conformer converged=true".to_string())
        } else if frame.energy_hartree.is_some() {
            Verdict::Converged
        } else {
            Verdict::Failed(format!(
                "the conformer has no energy in the {} ensemble",
                step.program.label()
            ))
        };
        let mut found = Vec::new();
        let mut verdict = verdict;
        if verdict == Verdict::Converged {
            match findings(
                &GateInput {
                    task: Task::Sample,
                    multiplicity: job.multiplicity,
                    reference: &unit.reference,
                    result: &frame.atoms,
                    evidence: &evidence,
                },
                &job.spec.checks,
            ) {
                Ok(list) => found = list,
                Err(error) => verdict = Verdict::Failed(error.to_string()),
            }
        }
        let (structure_state, reasons) = decide(&verdict, &found);
        let mut entry = unit_record(structure_state, reasons, workdir.to_string());
        entry.checks = found.iter().map(|finding| finding.check).collect();
        entry.energy_hartree = frame.energy_hartree;
        entry.atoms = Some(frame.atoms.clone());
        state.structures.insert(
            id.clone(),
            StructureRecord {
                id: id.clone(),
                parent: Some(unit.id.clone()),
                origin: format!("step {}, conformer {}", step.name, index + 1),
                atoms: frame.atoms.clone(),
                energy_hartree: None,
            },
        );
        record.results.insert(id, entry);
    }
    Ok(())
}

fn quantity(unit: &UnitRecord, quantity: Quantity) -> Option<f64> {
    match quantity {
        Quantity::E => unit.energy_hartree,
        Quantity::G => unit.thermo.as_ref().map(|thermo| thermo.g),
        Quantity::H => unit.thermo.as_ref().map(|thermo| thermo.h),
        Quantity::Gcorr => unit.thermo.as_ref().map(|thermo| thermo.gcorr),
        Quantity::Hcorr => unit.thermo.as_ref().map(|thermo| thermo.hcorr),
        Quantity::Zpe => unit.thermo.as_ref().map(|thermo| thermo.zpe),
    }
}

/// The final energy of each structure the last step kept, in its order: the sum
/// the job declares, from the same structure's records in each named step, each of
/// which it passed. A structure missing a term is in the second map with why,
/// never given a partial sum. The final selection chooses among the sums, and
/// `report.html` offers the same sums to select again. Take the terms and basis
/// explicitly: a rebuild uses the recorded expression, a new selection uses the
/// current job. Reading job.toml here could silently mix the two.
pub(super) fn final_sums(
    state: &JobState,
    terms: &[EnergyTerm],
    basis: Option<&ThermoBasis>,
) -> (Vec<(String, f64)>, BTreeMap<String, String>) {
    let mut incomplete = BTreeMap::new();
    let mut sums = Vec::new();
    let ids = state
        .steps
        .last()
        .map(|step| step.kept.clone())
        .unwrap_or_default();
    'structures: for id in &ids {
        let mut total = 0.0;
        for term in terms {
            let unit = state
                .step(&term.step)
                .and_then(|step| step.results.get(id))
                .filter(|unit| unit.passes());
            // A missing basis cannot establish a match, even in a legacy state.
            if let Some(thermo) = unit.and_then(|unit| unit.thermo.as_ref()) {
                if term.quantity.needs_frequencies()
                    && (basis.is_none() || thermo.basis.as_ref() != basis)
                {
                    incomplete.insert(
                        id.clone(),
                        format!(
                            "{}.{} was computed at {:.2} K with other [thermo] settings than job.toml's, and could not be computed again",
                            term.step,
                            term.quantity.label(),
                            thermo.temperature
                        ),
                    );
                    continue 'structures;
                }
            }
            let value = unit.and_then(|unit| quantity(unit, term.quantity));
            match value {
                Some(value) => total += f64::from(term.sign) * value,
                None => {
                    incomplete.insert(
                        id.clone(),
                        format!(
                            "no {}.{} for this structure",
                            term.step,
                            term.quantity.label()
                        ),
                    );
                    continue 'structures;
                }
            }
        }
        sums.push((id.clone(), total));
    }
    (sums, incomplete)
}

fn final_energy(job: &Job, state: &JobState) -> Result<FinalRecord> {
    let final_spec = &job.spec.final_energy;
    let free_energy = final_spec.is_free_energy();
    let temperature = job.spec.thermo.temperature;
    // Even when the ranking uses only E, summary.csv has a G column for
    // every frequency step. Its values need the same recorded conditions.
    let basis = job
        .spec
        .steps
        .iter()
        .any(|step| step.task.has_frequencies())
        .then(|| thermo_basis(job));
    let (sums, incomplete) = final_sums(state, &final_spec.terms, basis.as_ref());
    let atoms = sums
        .iter()
        .map(|(id, _)| state.latest_atoms(id).unwrap_or_default().to_vec())
        .collect::<Vec<_>>();
    let candidates = sums
        .iter()
        .zip(&atoms)
        .map(|((id, energy), atoms)| Candidate {
            id,
            atoms,
            energy_hartree: *energy,
            gibbs_hartree: None,
        })
        .collect::<Vec<_>>();
    let selection = select_for_job(
        &candidates,
        &final_spec.keep,
        free_energy,
        temperature,
        job.spec.checks.protected_centers.is_empty(),
    )?;
    let energy_of = |id: &str| {
        sums.iter()
            .find(|(candidate, _)| candidate == id)
            .map(|(_, energy)| *energy)
            .unwrap_or(f64::NAN)
    };
    let lowest = selection
        .kept
        .first()
        .map(|(id, _)| energy_of(id))
        .unwrap_or(0.0);
    Ok(FinalRecord {
        expression: final_spec.expression.clone(),
        free_energy,
        temperature,
        thermo_basis: basis,
        entries: selection
            .kept
            .iter()
            .map(|(id, population)| FinalEntry {
                id: id.clone(),
                energy_hartree: energy_of(id),
                relative_kcal: relative_kcal(energy_of(id), lowest),
                population: *population,
            })
            .collect(),
        dropped: selection.dropped,
        incomplete,
        keep: Some(final_spec.keep.clone()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // A job directory may be named anything; its name stays in the comment line of
    // run.sh, whatever it holds (issue #9).
    #[test]
    fn names_stay_on_the_comment_line_of_run_sh() {
        for name in [
            "butane opt",
            "丁烷-构象",
            "x\ntouch pwned",
            "x\r\ntouch pwned",
            "x\u{2028}touch pwned",
            "x\u{0085}touch pwned",
        ] {
            let script = script_text(name, "dft", "c001", "module load g16", "g16 < input.gjf");
            let lines = script.lines().collect::<Vec<_>>();
            assert_eq!(lines.len(), 5, "{script:?}");
            assert!(lines[1].starts_with("# SayukiClus: job "), "{script:?}");
            assert!(
                lines[1].ends_with(", step dft, structure c001"),
                "{script:?}"
            );
            assert_eq!(lines[3], "module load g16");
            assert_eq!(lines[4], "g16 < input.gjf");
            assert!(!script.contains('\u{2028}') && !script.contains('\r'));
        }
        assert!(script_text("butane opt", "dft", "c001", "", "run")
            .contains("# SayukiClus: job butane opt, step dft"));
        assert!(script_text("丁烷", "dft", "c001", "", "run").contains("job 丁烷,"));
        assert_eq!(one_line("a\tb\nc"), "a?b?c");
    }
}
