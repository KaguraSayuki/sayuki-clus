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
//! With several jobs, `status` prints one line for each (`status_row`): the
//! latest step and what it is doing, its structures counted by state with held
//! ones by the check that held them, and the next action, which starts with
//! `you:` when a person has to act and `wait` when nothing is theirs to do.
//!
//! It estimates the time a batch has left from the calculations that finished:
//! `started` is written before each calculation and `exit_code` after it, and their
//! times are the measurement. The calculations running now are the slots. The
//! estimate assumes the rest take as long as the finished ones did on average,
//! which is rough for conformers of different shapes and says so by rounding.

use super::executor::{
    load_state, ranked_methods, settle, stale_method_ids, thermo_basis, EXIT_CODE_FILE,
    STARTED_FILE,
};
use super::results::{ENSEMBLE_FILE, RESULTS_DIR};
use super::scheduler::{label as scheduler_label, queue_state, Queue};
use super::site::SchedulerKind;
use super::spec::{preset_name, Advance};
use super::state::{lock_is_held, Batch, FinalRecord, JobState, StepRecord, UnitRecord, STATE_DIR};
use super::Job;
use sayuki_core::evidence::{Program, StructureState, Task};
use sayuki_core::gate::Check;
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
    // Energies of more than one method in one ranking: a constant shift between
    // methods can reverse it (issue #35). Only a person knows whether the methods
    // differ in convergence settings alone, so this is said, not refused.
    let methods = ranked_methods(job, step.program, record);
    if methods.len() > 1 {
        lines.push(format!(
            "Step {} ranks energies of {} methods together:",
            step.name,
            methods.len()
        ));
        for (method, ids) in &methods {
            lines.push(format!("  {method}: {}", ids.join(", ")));
        }
        if let Ok((_, stale)) = stale_method_ids(job, state, index) {
            if !stale.is_empty() {
                lines.push(format!(
                    "  They compare only if the methods differ in convergence settings alone; otherwise `sayukiclus retry {}` runs the others with job.toml's method.",
                    stale.join(" ")
                ));
            }
        }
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
    /// A batch is running, stopped, or with the scheduler.
    Busy {
        /// The word for the step: running, ready, or stopped.
        word: &'static str,
        /// What to say after the step's name.
        detail: String,
        /// The next action, as a sentence.
        next: String,
        /// The batch in a few words, for the table of several jobs.
        result: String,
        /// The table's next action when a person has nothing to do; `None` when
        /// they should run `go`.
        wait: Option<String>,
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
    let progress = progress(job, step, batch);
    let ended = progress.ended();
    let waiting = progress.wait();
    let busy =
        |word, detail: String, next: String, result: String, wait: Option<String>| Activity::Busy {
            word,
            detail,
            next,
            result,
            wait,
        };
    let to_run = format!(
        "{} to {}",
        batch.ids.len(),
        if batch.retry { "retry" } else { "run" }
    );
    let progress_text = progress.text();
    let short = progress.short();
    let Some(submission) = &batch.submitted else {
        if lock_is_held(&job.dir) {
            return busy(
                "running",
                progress_text,
                format!("Wait: step {step} is running."),
                short,
                Some(waiting),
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
                format!("Next: run `sayukiclus go` to submit step {step}."),
                to_run,
                None,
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
                format!("Next: run `sayukiclus go` to run step {step}."),
                to_run,
                None,
            );
        }
        return busy(
            "stopped",
            format!("{progress_text}; interrupted"),
            format!("Next: run `sayukiclus go` to finish step {step}, which was interrupted."),
            short,
            None,
        );
    };
    let label = scheduler_label(submission.scheduler);
    let id = &submission.array_job;
    let after = match &submission.wrapup_job {
        Some(wrapup) => format!("wrap-up job {wrapup} runs after it"),
        None => "`sayukiclus status` wraps it up once it ends".to_string(),
    };
    if !ended {
        match queue_state(submission.scheduler, id) {
            Queue::Waiting(queue) => {
                let wait = if progress.started() {
                    waiting
                } else {
                    format!("wait: {label} job {id} {queue}")
                };
                return busy(
                    "running",
                    format!("{label} job {id} {queue}, {progress_text}"),
                    format!("Wait: step {step} is running as {label} job {id}; {after}."),
                    short,
                    Some(wait),
                );
            }
            Queue::Unknown(why) => {
                return busy(
                    "running",
                    format!(
                        "{label} job {id}, {progress_text}; the queue cannot be read here ({why})"
                    ),
                    format!("Wait: step {step} is running as {label} job {id}; {after}."),
                    short,
                    Some(format!("wait: {label} job {id}")),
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
            short,
            Some(format!("wait: wrap-up job {wrapup}")),
        ),
        None => busy(
            "running",
            "calculations ended".to_string(),
            format!("Next: run `sayukiclus go` to wrap up step {step}."),
            short,
            None,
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
        "Retry or drop held structures. Use `sayukiclus accept` with a reason only after reviewing a suspicious result or to undo an eligible drop."
    } else {
        "Use `sayukiclus retry` to rerun failed or unconverged calculations, or `sayukiclus drop` to leave them out."
    }
}

/// The one thing a person should do next.
pub(super) fn next_action(job: &Job, state: &JobState, activity: &Activity) -> String {
    if let Activity::Busy { next, .. } = activity {
        return next.clone();
    }
    let Some(index) = state.steps.len().checked_sub(1) else {
        return "Next: run `sayukiclus go`.".to_string();
    };
    let record = &state.steps[index];
    if !record.waiting.is_empty() {
        if let Ok((_, stale)) = stale_method_ids(job, state, index) {
            if !stale.is_empty() {
                return format!(
                    "Next: the method of step {} changed after its pilot; run `sayukiclus retry {}` to run the pilot with it, then `sayukiclus go` for the other {}.",
                    record.name,
                    stale.join(" "),
                    record.waiting.len()
                );
            }
        }
        return format!(
            "Next: check the pilot structures of step {}, then run `sayukiclus go` for the other {}.",
            record.name,
            record.waiting.len()
        );
    }
    if record.stale_g_exclusion() {
        return format!(
            "Next: step {} excluded a structure whose G is now available. Run `sayukiclus go` to select again.",
            record.name
        );
    }
    if let Some(what) = changed_keep(job, state) {
        return format!(
            "Next: {what} changed in job.toml; run `sayukiclus go` to select again with it."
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
            "Next: review the results, then run `sayukiclus go` for step {} ({} structures).",
            next.name,
            record.kept.len()
        ),
        None => "Next: run `sayukiclus go`.".to_string(),
    }
}

// A keep rule changed in job.toml since its selection, which the next `go` applies
// (`executor::reselect`). Only rules the state recorded count, so a state written
// before they were recorded is not flagged.
fn changed_keep(job: &Job, state: &JobState) -> Option<String> {
    let index = state.steps.len().checked_sub(1)?;
    let record = &state.steps[index];
    let step = &job.spec.steps[index];
    if record.is_complete()
        && record
            .kept_with
            .as_ref()
            .is_some_and(|rules| *rules != step.keep)
    {
        return Some(format!("keep of step {}", step.name));
    }
    let current = thermo_basis(job);
    if record.is_complete()
        && (record
            .kept_at
            .is_some_and(|t| t != job.spec.thermo.temperature)
            || record
                .screening_basis
                .as_ref()
                .is_some_and(|basis| *basis != current))
    {
        return Some("[thermo]".to_string());
    }
    let final_keep = &job.spec.final_energy.keep;
    let final_result = state.final_result.as_ref()?;
    if final_result.expression != job.spec.final_energy.expression {
        return Some("[final] energy".to_string());
    }
    // A thermochemistry record computed with other `[thermo]` settings, which the
    // next `go` computes again (`executor::refresh_thermo`).
    let stale = state.steps.iter().any(|step| {
        step.results.values().any(|unit| {
            unit.thermo
                .as_ref()
                .is_some_and(|thermo| thermo.basis.as_ref() != Some(&current))
        })
    });
    if stale || final_result.temperature != job.spec.thermo.temperature {
        return Some("[thermo]".to_string());
    }
    final_result
        .keep
        .as_ref()
        .filter(|rules| *rules != final_keep)
        .map(|_| "[final] keep".to_string())
}

/// How far a running batch has got.
struct Progress {
    finished: usize,
    running: usize,
    total: usize,
    retry: bool,
    /// The time the rest should take, once a calculation has finished.
    left: Option<Duration>,
}

impl Progress {
    fn ended(&self) -> bool {
        self.finished == self.total
    }

    fn started(&self) -> bool {
        self.finished + self.running > 0
    }

    fn short(&self) -> String {
        format!(
            "{}{} of {} finished",
            if self.retry { "retry, " } else { "" },
            self.finished,
            self.total
        )
    }

    fn text(&self) -> String {
        let mut text = format!(
            "{}{} of {} calculations finished",
            if self.retry { "retry, " } else { "" },
            self.finished,
            self.total
        );
        if let Some(left) = self.left {
            text.push_str(&format!(", about {} left", human(left)));
        }
        text
    }

    fn wait(&self) -> String {
        match self.left {
            Some(left) => format!("wait, about {} left", human(left)),
            None => "wait".to_string(),
        }
    }
}

// Finished calculations of a running batch and the time the rest should take.
fn progress(job: &Job, step: &str, batch: &Batch) -> Progress {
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
    let remaining = total - finished;
    let left = (remaining > 0 && !durations.is_empty()).then(|| {
        let mean = durations.iter().sum::<Duration>() / durations.len() as u32;
        let rounds = remaining.div_ceil(running.max(1));
        mean * rounds as u32
    });
    Progress {
        finished,
        running,
        total,
        retry: batch.retry,
        left,
    }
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
/// action. A batch whose wrap-up job is gone is wrapped up first (`settle`).
pub fn status(job: &Job) -> Result<String> {
    let settled_here = settle(job)?;
    describe(job, settled_here)
}

/// `status` without wrapping anything up, for `dev bundle`, which records a job
/// as it is and changes nothing.
pub fn status_as_is(job: &Job) -> Result<String> {
    describe(job, None)
}

fn describe(job: &Job, settled_here: Option<String>) -> Result<String> {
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
            None if index == state.steps.len() && ready => {
                let count = state.next_inputs().len();
                format!(
                    "  next     {label}: {count} structure{} to run",
                    if count == 1 { "" } else { "s" }
                )
            }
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

/// One job's line in the table `status` prints for several jobs (section 7.6).
pub struct StatusRow {
    /// The latest step, as `2/3 dft done`.
    pub step: String,
    /// Its structures, or how far its batch has got.
    pub result: String,
    /// `you: ...` when a person has to act, `wait ...` when not, or `finished`.
    pub next: String,
    /// A batch `status` wrapped up on the way, as `status` reports it.
    pub note: Option<String>,
}

// What a held structure is held for, in the words of the status table.
pub(super) fn check_word(check: Check) -> &'static str {
    match check {
        Check::Stereo => "stereocenter configuration",
        Check::Topology => "bond change",
        Check::Imaginary => "imaginary freq",
        Check::Spin => "spin contaminated",
        Check::Stability => "unstable wavefunction",
        Check::Modes => "missing modes",
    }
}

// A finished step in a few words: what it produced, then the held structures by
// what held them. A suspicious structure is counted once for each check that
// found something; one recorded before checks were kept counts as suspicious.
pub(super) fn result_counts(record: &StepRecord, task: Task) -> String {
    let results = &record.results;
    let live = |unit: &&UnitRecord| unit.dropped.is_none() && unit.accepted.is_none();
    let count = |state: StructureState| {
        results
            .values()
            .filter(live)
            .filter(|unit| unit.state == state)
            .count()
    };
    let mut parts = Vec::new();
    let converged = count(StructureState::Converged);
    if task == Task::Sample {
        parts.push(format!("{} conformers", results.len()));
    } else if converged > 0 {
        parts.push(format!("{converged} converged"));
    }
    for state in [StructureState::Unconverged, StructureState::Failed] {
        let found = count(state);
        if found > 0 {
            parts.push(format!("{found} {}", state.name()));
        }
    }
    let mut by_check = BTreeMap::new();
    let mut unexplained = 0usize;
    for unit in results
        .values()
        .filter(live)
        .filter(|unit| unit.state == StructureState::Suspicious)
    {
        if unit.checks.is_empty() {
            unexplained += 1;
        }
        for check in &unit.checks {
            *by_check.entry(check_word(*check)).or_insert(0usize) += 1;
        }
    }
    for (word, found) in by_check {
        parts.push(format!("{found} {word}"));
    }
    if unexplained > 0 {
        parts.push(format!("{unexplained} suspicious"));
    }
    let accepted = results
        .values()
        .filter(|unit| unit.accepted.is_some() && unit.dropped.is_none())
        .count();
    if accepted > 0 {
        parts.push(format!("{accepted} accepted"));
    }
    let dropped = results
        .values()
        .filter(|unit| unit.dropped.is_some())
        .count();
    if dropped > 0 {
        parts.push(format!("{dropped} dropped"));
    }
    if parts.is_empty() {
        "-".to_string()
    } else {
        parts.join(", ")
    }
}

/// `status` for the table of several jobs. `shown` is how the person named the
/// job, so the next action is a command they can copy from where they are; `.`
/// is the job they are in, which commands need no name for.
pub fn status_row(job: &Job, shown: &str) -> Result<StatusRow> {
    let note = settle(job)?;
    let state = load_state(job)?;
    let total = job.spec.steps.len();
    let (go, here) = if shown == "." {
        ("sayukiclus go".to_string(), String::new())
    } else {
        (format!("sayukiclus go {shown}"), format!("{shown}/"))
    };
    let Some(index) = state.steps.len().checked_sub(1) else {
        let first = job.spec.steps.first().map_or("", |step| step.name.as_str());
        return Ok(StatusRow {
            step: format!("0/{total} {first} next"),
            result: "-".to_string(),
            next: format!("you: {go}"),
            note,
        });
    };
    let record = &state.steps[index];
    let step = &job.spec.steps[index];
    let position = format!("{}/{total} {}", index + 1, record.name);
    if let Activity::Busy {
        word, result, wait, ..
    } = activity(job, &state)
    {
        return Ok(StatusRow {
            step: format!("{position} {word}"),
            result,
            next: wait.unwrap_or_else(|| format!("you: {go}")),
            note,
        });
    }
    let held = records(record).any(|(_, unit)| unit.is_held());
    let held_dir = format!("{here}{RESULTS_DIR}/held/");
    let (word, next) = if changed_keep(job, &state).is_some() {
        ("done", format!("you: job.toml changed, {go}"))
    } else if let Some(final_result) = &state.final_result {
        if final_result.entries.is_empty() {
            (
                "done",
                format!("you: nothing reached the end; check {held_dir}"),
            )
        } else {
            ("done", format!("finished: {here}{RESULTS_DIR}/"))
        }
    } else if !record.waiting.is_empty() {
        (
            "pilot done",
            if held {
                format!("you: check {held_dir}")
            } else {
                format!("you: check the pilot, then {go}")
            },
        )
    } else if record.kept.is_empty() {
        ("done", format!("you: nothing passed; check {held_dir}"))
    } else {
        ("done", format!("you: review, then {go}"))
    };
    Ok(StatusRow {
        step: format!("{position} {word}"),
        result: result_counts(record, step.task),
        next,
        note,
    })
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
