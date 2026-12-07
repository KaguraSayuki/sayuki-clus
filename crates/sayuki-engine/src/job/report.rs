//! What a person reads about a job: `status`, and the summary that `go`, `retry`,
//! `accept`, and `drop` print after they change it (docs/v1-overhaul.zh.md,
//! section 7.6).
//!
//! `status` reads without the job's lock while a `go` works, with one exception:
//! a batch whose calculations ended under a scheduler that ran no wrap-up job is
//! wrapped up first (`executor::settle`, section 7.2). It tells a `go` that is
//! still running from one that was interrupted by asking whether the lock is held,
//! and asks the scheduler, best effort, about a submitted batch.
//!
//! It estimates the time a batch has left from the calculations that finished:
//! `started` is written before each calculation and `exit_code` after it, and their
//! times are the measurement. The calculations running now are the slots. The
//! estimate assumes the rest take as long as the finished ones did on average,
//! which is rough for conformers of different shapes and says so by rounding.

use super::executor::{load_state, settle, EXIT_CODE_FILE, STARTED_FILE};
use super::results::{ENSEMBLE_FILE, RESULTS_DIR};
use super::scheduler::{label as scheduler_label, queue_state, Queue};
use super::site::SchedulerKind;
use super::spec::{preset_name, Advance};
use super::state::{lock_is_held, Batch, FinalRecord, JobState, StepRecord, UnitRecord, STATE_DIR};
use super::Job;
use sayuki_core::evidence::{Program, StructureState, Task};
use sayuki_core::Result;
use std::collections::BTreeMap;
use std::fs;
use std::time::Duration;

fn count_states(units: &BTreeMap<String, UnitRecord>) -> String {
    let mut counts = Vec::new();
    for state in [
        StructureState::Converged,
        StructureState::Unconverged,
        StructureState::Suspicious,
        StructureState::Failed,
    ] {
        let count = units.values().filter(|unit| unit.state == state).count();
        if count > 0 {
            counts.push(format!("{count} {}", state.name()));
        }
    }
    let accepted = units
        .values()
        .filter(|unit| unit.accepted.is_some() && unit.dropped.is_none())
        .count();
    if accepted > 0 {
        counts.push(format!("{accepted} accepted"));
    }
    let dropped = units.values().filter(|unit| unit.dropped.is_some()).count();
    if dropped > 0 {
        counts.push(format!("{dropped} dropped"));
    }
    if counts.is_empty() {
        "none".to_string()
    } else {
        counts.join(", ")
    }
}

// The structures of a step a person may want to look at: a sampling step's own
// calculation first, then what came out of it.
pub(super) fn records(step: &StepRecord) -> impl Iterator<Item = (&String, &UnitRecord)> {
    step.units.iter().chain(
        step.results
            .iter()
            .filter(|(id, _)| !step.units.contains_key(*id)),
    )
}

fn held(step: &StepRecord) -> Vec<String> {
    records(step)
        .filter(|(_, unit)| unit.is_held())
        .map(|(id, unit)| {
            format!(
                "  {} {} {:<11} {}",
                step.name,
                id,
                unit.state.name(),
                unit.reasons.join("; ")
            )
        })
        .collect()
}

pub(super) fn settled(step: &StepRecord) -> Vec<String> {
    records(step)
        .filter_map(|(id, unit)| {
            let (what, why) = match (&unit.dropped, &unit.accepted) {
                (Some(why), _) => ("dropped", why),
                (None, Some(why)) => ("accepted", why),
                (None, None) => return None,
            };
            Some(format!("  {} {} {what}: {why}", step.name, id))
        })
        .collect()
}

pub(super) fn step_line(step: &StepRecord, program: Program, task: Task) -> String {
    let produced = if task == Task::Sample {
        format!(
            "{} conformers: {}",
            step.results.len(),
            count_states(&step.results)
        )
    } else {
        count_states(&step.results)
    };
    format!(
        "{} ({} {}): {produced}; kept {}",
        step.name,
        program.name(),
        task.name(),
        step.kept.len()
    )
}

/// A step's summary and the structures it holds, as `go` prints it after a batch.
pub(super) fn step_lines(job: &Job, state: &JobState, index: usize) -> Vec<String> {
    let record = &state.steps[index];
    let step = &job.spec.steps[index];
    let mut lines = vec![step_line(record, step.program, step.task)];
    let held = held(record);
    if !held.is_empty() {
        lines.push("Held, not passed to the next step:".to_string());
        lines.extend(held);
    }
    let settled = settled(record);
    if !settled.is_empty() {
        lines.push("Decided by hand:".to_string());
        lines.extend(settled);
    }
    lines
}

pub(super) fn final_lines(record: &FinalRecord) -> Vec<String> {
    let key = if record.free_energy { "G" } else { "E" };
    let mut lines = vec![format!(
        "Final ({} = {}, {:.2} K): {} structures",
        key,
        record.expression,
        record.temperature,
        record.entries.len()
    )];
    if record.entries.is_empty() {
        lines[0] = format!(
            "Final ({key} = {}): no structure reached the end of the route",
            record.expression
        );
    }
    for entry in record.entries.iter().take(10) {
        lines.push(format!(
            "  {:<6} d{key} {:>7.2} kcal/mol  {:>5.1} %",
            entry.id,
            entry.relative_kcal,
            entry.population * 100.0
        ));
    }
    if record.entries.len() > 10 {
        lines.push(format!("  ... and {} more", record.entries.len() - 10));
    }
    for (id, why) in &record.incomplete {
        lines.push(format!("  {id} left out: {why}"));
    }
    lines
}

/// What is happening to the latest step's batch.
pub(super) enum Activity {
    /// No batch is running.
    Idle,
    /// A batch is running, stopped, or with the scheduler: the word for the status
    /// table, what to say after the step's name, and the next action.
    Busy {
        word: &'static str,
        detail: String,
        next: String,
    },
}

// Reads the running batch of the latest step, if any: on this machine through the
// job's lock, under a scheduler through the queue.
fn activity(job: &Job, state: &JobState) -> Activity {
    let Some(record) = state.steps.last() else {
        return Activity::Idle;
    };
    let Some(batch) = &record.running else {
        return Activity::Idle;
    };
    let step = &record.name;
    let (progress, ended) = progress(job, step, batch);
    let busy = |word, detail: String, next: String| Activity::Busy { word, detail, next };
    let Some(submission) = &batch.submitted else {
        if lock_is_held(&job.dir) {
            return busy(
                "running",
                progress,
                format!("Wait: step {step} is running."),
            );
        }
        if job.site.scheduler().kind.unwrap_or_default() != SchedulerKind::Local {
            return busy(
                "ready",
                if batch.retry
                    && batch.ids.iter().all(|id| {
                        let dir = job.dir.join(STATE_DIR).join(step).join(id);
                        dir.join("run.sh").is_file() && !dir.join(STARTED_FILE).exists()
                    })
                {
                    "prepared, not started"
                } else {
                    "not submitted yet"
                }
                .to_string(),
                format!("Next: run `sayukiclus job go` to submit step {step}."),
            );
        }
        // `retry --prepare` writes inputs and starts nothing.
        let step_dir = job.dir.join(STATE_DIR).join(step);
        if !batch
            .ids
            .iter()
            .any(|id| step_dir.join(id).join(STARTED_FILE).exists())
        {
            return busy(
                "ready",
                "prepared, not started".to_string(),
                format!("Next: run `sayukiclus job go` to run step {step}."),
            );
        }
        return busy(
            "stopped",
            format!("{progress}; interrupted"),
            format!("Next: run `sayukiclus job go` to finish step {step}, which was interrupted."),
        );
    };
    let label = scheduler_label(submission.scheduler);
    let id = &submission.array_job;
    let after = match &submission.wrapup_job {
        Some(wrapup) => format!("wrap-up job {wrapup} runs after it"),
        None => "`sayukiclus job status` wraps it up once it ends".to_string(),
    };
    if !ended {
        match queue_state(submission.scheduler, id) {
            Queue::Waiting(queue) => {
                return busy(
                    "running",
                    format!("{label} job {id} {queue}, {progress}"),
                    format!("Wait: step {step} is running as {label} job {id}; {after}."),
                )
            }
            Queue::Unknown(why) => {
                return busy(
                    "running",
                    format!("{label} job {id}, {progress}; the queue cannot be read here ({why})"),
                    format!("Wait: step {step} is running as {label} job {id}; {after}."),
                )
            }
            Queue::Gone => {}
        }
    }
    match &submission.wrapup_job {
        Some(wrapup) => busy(
            "running",
            format!("calculations ended; wrap-up job {wrapup} has not finished"),
            format!("Wait: wrap-up job {wrapup} finishes step {step}."),
        ),
        None => busy(
            "running",
            "calculations ended".to_string(),
            format!("Next: run `sayukiclus job go` to wrap up step {step}."),
        ),
    }
}

// A truncated calculation may leave enough coordinates to retry but can never
// be accepted. Keep the empty-selection message consistent with review::accept.
fn review_options(record: &StepRecord) -> &'static str {
    if records(record).any(|(_, unit)| {
        unit.state == StructureState::Suspicious
            || (unit.state == StructureState::Converged && unit.dropped.is_some())
    }) {
        "Retry or drop held structures. Use `sayukiclus job accept` with a reason only after reviewing a suspicious result or to undo an eligible drop."
    } else {
        "Use `sayukiclus job retry` to rerun failed or unconverged calculations, or `sayukiclus job drop` to leave them out."
    }
}

/// The one thing a person should do next.
pub(super) fn next_action(job: &Job, state: &JobState, activity: &Activity) -> String {
    if let Activity::Busy { next, .. } = activity {
        return next.clone();
    }
    let Some(index) = state.steps.len().checked_sub(1) else {
        return "Next: run `sayukiclus job go`.".to_string();
    };
    let record = &state.steps[index];
    if !record.waiting.is_empty() {
        return format!(
            "Next: check the pilot structures of step {}, then run `sayukiclus job go` for the other {}.",
            record.name,
            record.waiting.len()
        );
    }
    if let Some(final_result) = &state.final_result {
        return if final_result.entries.is_empty() {
            format!(
                "The route is finished without a final structure after step {}. {}",
                record.name,
                review_options(record)
            )
        } else {
            format!("The route is finished; the final ensemble is {RESULTS_DIR}/{ENSEMBLE_FILE}.")
        };
    }
    if record.kept.is_empty() {
        return format!(
            "No structure passed step {}, so the route stops here. {}",
            record.name,
            review_options(record)
        );
    }
    match job.spec.steps.get(index + 1) {
        Some(next) => format!(
            "Next: review the results, then run `sayukiclus job go` for step {} ({} structures).",
            next.name,
            record.kept.len()
        ),
        None => "Next: run `sayukiclus job go`.".to_string(),
    }
}

// Finished calculations of a running batch and the time the rest should take,
// and whether every calculation has ended.
fn progress(job: &Job, step: &str, batch: &Batch) -> (String, bool) {
    let step_dir = job.dir.join(STATE_DIR).join(step);
    let modified = |path: std::path::PathBuf| fs::metadata(path).and_then(|meta| meta.modified());
    let (mut finished, mut running) = (0usize, 0usize);
    let mut durations = Vec::new();
    for id in &batch.ids {
        let dir = step_dir.join(id);
        let start = modified(dir.join(STARTED_FILE));
        match modified(dir.join(EXIT_CODE_FILE)) {
            Ok(end) => {
                finished += 1;
                if let Ok(duration) = start.and_then(|start| {
                    end.duration_since(start)
                        .map_err(|error| std::io::Error::other(error.to_string()))
                }) {
                    durations.push(duration);
                }
            }
            Err(_) if start.is_ok() => running += 1,
            Err(_) => {}
        }
    }
    let total = batch.ids.len();
    let mut text = format!(
        "{}{finished} of {total} calculations finished",
        if batch.retry { "retry, " } else { "" }
    );
    let remaining = total - finished;
    if remaining > 0 && !durations.is_empty() {
        let mean = durations.iter().sum::<Duration>() / durations.len() as u32;
        let rounds = remaining.div_ceil(running.max(1));
        text.push_str(&format!(", about {} left", human(mean * rounds as u32)));
    }
    (text, remaining == 0)
}

fn human(duration: Duration) -> String {
    let minutes = duration.as_secs().div_ceil(60).max(1);
    if minutes < 90 {
        return format!("{minutes} min");
    }
    let hours = duration.as_secs_f64() / 3600.0;
    if hours < 48.0 {
        format!("{:.0} h", hours.round())
    } else {
        format!("{:.1} days", hours / 24.0)
    }
}

/// `status`: every step, held structures, decisions made by hand, and the next
/// action.
pub fn status(job: &Job) -> Result<String> {
    let settled_here = settle(job)?;
    let state = load_state(job)?;
    let activity = activity(job, &state);
    let advance = match job.spec.advance {
        Advance::Review => "review each step".to_string(),
        Advance::Auto => format!("advance automatically, max_held {:.2}", job.spec.max_held),
    };
    let mut lines = vec![format!(
        "Job {} ({} route, {advance})",
        job.name,
        preset_name(job.spec.preset)
    )];
    let ready = state.steps.last().is_none_or(StepRecord::is_complete);
    for (index, step) in job.spec.steps.iter().enumerate() {
        let label = format!(
            "{} ({} {})",
            step.name,
            step.program.name(),
            step.task.name()
        );
        let line = match state.steps.get(index) {
            Some(record) => match (&record.running, &activity) {
                (Some(_), Activity::Busy { word, detail, .. }) => {
                    format!("  {word:<8} {label}: {detail}")
                }
                (Some(_), Activity::Idle) => format!("  running  {label}"),
                (None, _) if !record.waiting.is_empty() => format!(
                    "  pilot    {}; {} waiting",
                    step_line(record, step.program, step.task),
                    record.waiting.len()
                ),
                (None, _) => format!("  done     {}", step_line(record, step.program, step.task)),
            },
            None if index == state.steps.len() && ready => format!(
                "  next     {label}: {} structures to run",
                state.next_inputs().len()
            ),
            None => format!("  later    {label}"),
        };
        lines.push(line);
    }
    lines.extend(settled_here);
    let held = state.steps.iter().flat_map(held).collect::<Vec<_>>();
    if !held.is_empty() {
        lines.push("Held structures:".to_string());
        lines.extend(held);
    }
    let settled = state.steps.iter().flat_map(settled).collect::<Vec<_>>();
    if !settled.is_empty() {
        lines.push("Decided by hand:".to_string());
        lines.extend(settled);
    }
    if let Some(record) = &state.final_result {
        lines.extend(final_lines(record));
    }
    lines.push(next_action(job, &state, &activity));
    Ok(lines.join("\n"))
}

/// One line for the wrap-up job's mail: the job, the latest step with results, its
/// counts, and what happens next.
pub(super) fn short_summary(job: &Job, state: &JobState) -> String {
    let Some(record) = state.steps.iter().rev().find(|step| !step.units.is_empty()) else {
        return format!("{}: nothing ran", job.name);
    };
    let next = if state.final_result.is_some() {
        "finished"
    } else if state
        .steps
        .last()
        .is_some_and(|step| step.running.is_some())
    {
        "running on"
    } else if !record.waiting.is_empty() {
        "pilot, review"
    } else {
        "review"
    };
    format!(
        "{} {}: {}, kept {}; {next}",
        job.name,
        record.name,
        count_states(&record.results),
        record.kept.len()
    )
}
