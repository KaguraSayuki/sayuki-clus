//! What a person reads about a job: `status`, and the summary that `go`, `retry`,
//! `accept`, and `drop` print after they change it (docs/v1-overhaul.zh.md,
//! section 7.6).
//!
//! Nothing here changes the job, so `status` runs without the job's lock while a
//! `go` works. It tells a `go` that is still running from one that was interrupted
//! by asking whether the lock is held, and it estimates the time a batch has left
//! from the calculations that finished: the executor writes `started` before each
//! calculation and `exit_code` after it, and their times are the measurement. The
//! estimate assumes the rest take as long as those did on average, which is rough
//! for conformers of different shapes and says so by rounding.

use super::executor::{load_state, ENSEMBLE_FILE, EXIT_CODE_FILE, RESULTS_DIR, STARTED_FILE};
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
fn records(step: &StepRecord) -> impl Iterator<Item = (&String, &UnitRecord)> {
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

fn settled(step: &StepRecord) -> Vec<String> {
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

fn step_line(step: &StepRecord, program: Program, task: Task) -> String {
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

/// The one thing a person should do next. `running_now` says whether a command
/// holds the job's lock, which separates a running batch from an interrupted one.
pub(super) fn next_action(job: &Job, state: &JobState, running_now: bool) -> String {
    let Some(index) = state.steps.len().checked_sub(1) else {
        return "Next: run `sayukiclus job go`.".to_string();
    };
    let record = &state.steps[index];
    if record.running.is_some() {
        return if running_now {
            format!("Wait: step {} is running.", record.name)
        } else {
            format!(
                "Next: run `sayukiclus job go` to finish step {}, which was interrupted.",
                record.name
            )
        };
    }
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
                "The route is finished without a final structure; retry, accept, or drop the held structures of step {} to change that.",
                record.name
            )
        } else {
            format!("The route is finished; the final ensemble is {RESULTS_DIR}/{ENSEMBLE_FILE}.")
        };
    }
    if record.kept.is_empty() {
        return format!(
            "No structure passed step {}, so the route stops here; retry, accept, or drop the held structures above (`sayukiclus job retry`, `accept`, `drop`).",
            record.name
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

// Finished calculations of a running batch, and the time the rest should take
// with `slots` of them running at once.
fn progress(job: &Job, step: &str, batch: &Batch, slots: usize) -> String {
    let step_dir = job.dir.join(STATE_DIR).join(step);
    let mut finished = 0usize;
    let mut durations = Vec::new();
    for id in &batch.ids {
        let dir = step_dir.join(id);
        let Ok(end) = fs::metadata(dir.join(EXIT_CODE_FILE)).and_then(|meta| meta.modified())
        else {
            continue;
        };
        finished += 1;
        if let Ok(start) = fs::metadata(dir.join(STARTED_FILE)).and_then(|meta| meta.modified()) {
            if let Ok(duration) = end.duration_since(start) {
                durations.push(duration);
            }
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
        let rounds = remaining.div_ceil(slots.max(1));
        text.push_str(&format!(", about {} left", human(mean * rounds as u32)));
    }
    text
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
    let state = load_state(job)?;
    let running_now = lock_is_held(&job.dir);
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
            Some(record) => match &record.running {
                Some(batch) => {
                    let progress = progress(job, &record.name, batch, job.spec.parallel as usize);
                    if running_now {
                        format!("  running  {label}: {progress}")
                    } else {
                        format!("  stopped  {label}: {progress}; interrupted")
                    }
                }
                None if !record.waiting.is_empty() => format!(
                    "  pilot    {}; {} waiting",
                    step_line(record, step.program, step.task),
                    record.waiting.len()
                ),
                None => format!("  done     {}", step_line(record, step.program, step.task)),
            },
            None if index == state.steps.len() && ready => format!(
                "  next     {label}: {} structures to run",
                state.next_inputs().len()
            ),
            None => format!("  later    {label}"),
        };
        lines.push(line);
    }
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
    lines.push(next_action(job, &state, running_now));
    Ok(lines.join("\n"))
}
