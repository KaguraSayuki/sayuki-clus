//! A person's decisions on held structures: `retry`, `accept`, and `drop`
//! (docs/v1-overhaul.zh.md, section 7.5).
//!
//! All three act on the latest step, and only while none of its batches is running.
//! A later step started from an earlier step's selection, so changing that
//! selection would leave the later step computed from structures it no longer
//! keeps. `accept` and `drop` change records and select again; `retry` runs the
//! structures as a new batch, through the same wrap-up and advance as `go`.
//!
//! - `retry` starts each structure from its last geometry in the step: an
//!   unconverged run's restart, a suspicious one's result, or for a run that left
//!   none the geometry the step gave it. With `from_input` it always starts from
//!   the latter. The topology check compares with the latter in every case, so a
//!   bond broken in one attempt cannot pass by being the start of the next. The
//!   method is resolved again, so a template edited before the retry applies. The
//!   earlier attempt's work directory stays as `<id>.attemptN`. A converged
//!   structure has nothing to retry unless it ran with another method than the
//!   step's in job.toml (`stale_method_ids`); retrying a sampling step reruns the sampling
//!   and replaces its conformers. With `prepare_only` the retry is recorded and its
//!   inputs written, and nothing runs until the next `go`, so a person or an agent
//!   asked to prepare but not run can show the inputs without writing them by hand.
//! - `accept` lets a suspicious structure pass and records the person's reason. An
//!   unconverged or failed structure has no geometry anyone can vouch for, so it
//!   can only be retried or dropped. `accept` also undoes a `drop`, so a mistyped
//!   ID costs nothing.
//! - `drop` keeps a structure out of the selection, with an optional reason.

use super::executor::{
    drive, launch_batch, load_state, preflight, prepare_batch, refresh_final, save_and_export,
    select_step, stale_method_ids,
};
use super::report::{final_lines, next_action, records, step_lines, Activity};
use super::state::{JobLock, JobState, UnitRecord};
use super::Job;
use sayuki_core::evidence::StructureState;
use sayuki_core::{Result, SayukiError};

/// A held structure of the latest step, as the menu offers it.
#[derive(Clone, Debug, PartialEq)]
pub struct HeldStructure {
    pub id: String,
    pub state: StructureState,
    pub reason: String,
}

/// The latest step's name and its held structures, or `None` before any step has
/// run. These are the structures `retry`, `accept`, and `drop` act on.
pub fn held_structures(job: &Job) -> Result<Option<(String, Vec<HeldStructure>)>> {
    let state = load_state(job)?;
    let Some(step) = state.steps.last() else {
        return Ok(None);
    };
    let held = records(step)
        .filter(|(_, unit)| unit.is_held())
        .map(|(id, unit)| HeldStructure {
            id: id.clone(),
            state: unit.state,
            reason: unit.reasons.join("; "),
        })
        .collect();
    Ok(Some((step.name.clone(), held)))
}

/// What to run again.
#[derive(Clone, Debug, Default)]
pub struct RetryRequest {
    pub ids: Vec<String>,
    pub all_unconverged: bool,
    pub all_failed: bool,
    /// Start from the geometry the step gave each structure, not its last one.
    pub from_input: bool,
    /// Write the inputs and stop; the next `go` runs them.
    pub prepare_only: bool,
}

fn latest_step(state: &JobState, action: &str) -> Result<usize> {
    let index = state.steps.len().checked_sub(1).ok_or_else(|| {
        SayukiError::new(format!(
            "no step has run yet, so there is nothing to {action}; run `sayukiclus go` first"
        ))
    })?;
    let record = &state.steps[index];
    if record.running.is_some() {
        return Err(SayukiError::new(format!(
            "step {} is still running; wait for it, or run `sayukiclus go` if it was interrupted, then {action} again",
            record.name
        )));
    }
    Ok(index)
}

// Why an ID is not one this command can act on.
fn not_here(state: &JobState, index: usize, id: &str) -> SayukiError {
    let record = &state.steps[index];
    if record.waiting.iter().any(|waiting| waiting == id) {
        return SayukiError::new(format!(
            "{id} has not run in step {} yet; `sayukiclus go` runs it",
            record.name
        ));
    }
    if let Some(earlier) = state.steps[..index]
        .iter()
        .rev()
        .find(|step| step.results.contains_key(id))
    {
        return SayukiError::new(format!(
            "{id} is in step {}, but only the latest step, {}, can change: it started from step {}'s selection",
            earlier.name, record.name, earlier.name
        ));
    }
    SayukiError::new(format!(
        "step {} has no structure {id}; `sayukiclus status` lists the held ones",
        record.name
    ))
}

fn find<'a>(state: &'a JobState, index: usize, id: &str) -> Result<&'a UnitRecord> {
    let record = &state.steps[index];
    record
        .results
        .get(id)
        .or_else(|| record.units.get(id))
        .ok_or_else(|| not_here(state, index, id))
}

/// Runs structures of the latest step again, then goes on as `go` would.
pub fn retry(job: &Job, request: &RetryRequest) -> Result<String> {
    let _lock = JobLock::acquire(&job.dir)?;
    let mut state = load_state(job)?;
    let index = latest_step(&state, "retry")?;
    let (_, stale) = stale_method_ids(job, &state, index)?;
    let record = &state.steps[index];
    let mut ids: Vec<String> = Vec::new();
    for id in &request.ids {
        let Some(unit) = record.units.get(id) else {
            if record.results.contains_key(id) {
                return Err(SayukiError::new(format!(
                    "{id} came out of the sampling in step {} and has no calculation of its own; drop it, or accept it if it is suspicious",
                    record.name
                )));
            }
            return Err(not_here(&state, index, id));
        };
        // A converged structure has nothing to retry, unless it ran with another
        // method than the step's in job.toml: running it again is how a step whose
        // method changed after a pilot gets one method for all its energies.
        if unit.state == StructureState::Converged && !stale.contains(id) {
            return Err(SayukiError::new(format!(
                "{id} converged in step {} with the method job.toml gives the step; there is nothing to retry",
                record.name
            )));
        }
        if !ids.contains(id) {
            ids.push(id.clone());
        }
    }
    for (wanted, state_wanted) in [
        (request.all_unconverged, StructureState::Unconverged),
        (request.all_failed, StructureState::Failed),
    ] {
        if !wanted {
            continue;
        }
        for (id, unit) in &record.units {
            if unit.state == state_wanted && unit.dropped.is_none() && !ids.contains(id) {
                ids.push(id.clone());
            }
        }
    }
    if ids.is_empty() {
        return Err(SayukiError::new(
            if request.all_unconverged || request.all_failed {
                format!(
                    "step {} has no {} structure to retry",
                    record.name,
                    match (request.all_unconverged, request.all_failed) {
                        (true, true) => "unconverged or failed",
                        (true, false) => "unconverged",
                        _ => "failed",
                    }
                )
            } else {
                "name the structures to retry, or pass --all-unconverged or --all-failed"
                    .to_string()
            },
        ));
    }
    let name = record.name.clone();
    preflight(job, index)?;
    let first = format!(
        "Retrying {} in step {name} from {}.",
        ids.join(", "),
        if request.from_input {
            "the geometry the step started from"
        } else {
            "the last geometry"
        }
    );
    launch_batch(job, &mut state, index, ids, true, request.from_input)?;
    if request.prepare_only {
        let prepared = prepare_batch(job, &state, index)?;
        let dirs = prepared
            .iter()
            .map(|(_, workdir)| {
                workdir
                    .strip_prefix(&job.dir)
                    .unwrap_or(workdir)
                    .display()
                    .to_string()
            })
            .collect::<Vec<_>>();
        return Ok(format!(
            "{}\nPrepared without running: {}. Each directory holds the input and run.sh. `sayukiclus go` runs them and writes the inputs again from the method, so change job.toml or the template, not these files.",
            first.replacen("Retrying", "A retry of", 1),
            dirs.join(", ")
        ));
    }
    drive(job, &mut state, index, vec![first], false)
}

/// Lets suspicious structures of the latest step pass, or undoes a `drop`.
pub fn accept(job: &Job, ids: &[String], reason: &str) -> Result<String> {
    let reason = reason.trim();
    if reason.is_empty() {
        return Err(SayukiError::new(
            "accept needs a reason, which is kept with the structure: --reason \"...\"",
        ));
    }
    decide_by_hand(job, ids, "accept", |state, index, id| {
        let unit = find(state, index, id)?;
        let step = &state.steps[index].name;
        match unit.state {
            StructureState::Suspicious => Ok(()),
            StructureState::Converged if unit.dropped.is_some() => Ok(()),
            StructureState::Converged => Err(SayukiError::new(format!(
                "{id} converged in step {step}; it needs no accept"
            ))),
            StructureState::Unconverged => Err(SayukiError::new(format!(
                "{id} is unconverged in step {step}: its last geometry is only a restart, so it cannot be accepted. Retry it (`sayukiclus retry {id}`) or drop it."
            ))),
            StructureState::Failed => Err(SayukiError::new(format!(
                "{id} failed in step {step}, so there is no result to accept. Retry it (`sayukiclus retry {id}`) or drop it."
            ))),
        }
    }, |unit| {
        unit.dropped = None;
        if unit.state == StructureState::Suspicious {
            unit.accepted = Some(reason.to_string());
        }
    })
    .map(|(state_lines, name)| {
        let mut lines = vec![format!("Accepted {} in step {name}: {reason}", ids.join(", "))];
        lines.extend(state_lines);
        lines.join("\n")
    })
}

/// Keeps structures of the latest step out of its selection.
pub fn drop_structures(job: &Job, ids: &[String], reason: Option<&str>) -> Result<String> {
    let reason = reason
        .map(str::trim)
        .filter(|reason| !reason.is_empty())
        .unwrap_or("no reason given");
    decide_by_hand(job, ids, "drop", |state, index, id| {
        let record = &state.steps[index];
        if !record.results.contains_key(id) && record.units.contains_key(id) {
            return Err(SayukiError::new(format!(
                "{id} is the structure step {} sampled from, not one of its results; drop its conformers instead",
                record.name
            )));
        }
        find(state, index, id).map(|_| ())
    }, |unit| {
        unit.dropped = Some(reason.to_string());
    })
    .map(|(state_lines, name)| {
        let mut lines = vec![format!("Dropped {} in step {name}: {reason}", ids.join(", "))];
        lines.extend(state_lines);
        lines.join("\n")
    })
}

// Checks every ID before changing any, applies `change` to each one's records,
// selects again, and saves. Returns the step's summary and the step's name.
fn decide_by_hand(
    job: &Job,
    ids: &[String],
    action: &str,
    check: impl Fn(&JobState, usize, &str) -> Result<()>,
    change: impl Fn(&mut UnitRecord),
) -> Result<(Vec<String>, String)> {
    if ids.is_empty() {
        return Err(SayukiError::new(format!(
            "name the structures to {action}, such as `sayukiclus {action} c017`"
        )));
    }
    let _lock = JobLock::acquire(&job.dir)?;
    let mut state = load_state(job)?;
    let job = &*job.for_recorded_molecule(&state)?;
    let index = latest_step(&state, action)?;
    for id in ids {
        check(&state, index, id)?;
    }
    let record = &mut state.steps[index];
    for id in ids {
        // A calculation step keeps the same record in both maps.
        if let Some(unit) = record.results.get_mut(id) {
            change(unit);
        }
        if let Some(unit) = record.units.get_mut(id) {
            change(unit);
        }
    }
    let name = record.name.clone();
    select_step(job, &mut state, index)?;
    refresh_final(job, &mut state)?;
    let warning = save_and_export(job, &state)?;
    let mut lines = step_lines(job, &state, index);
    if let Some(final_result) = &state.final_result {
        lines.extend(final_lines(final_result));
    }
    lines.push(next_action(job, &state, &Activity::Idle));
    lines.extend(warning);
    Ok((lines, name))
}
