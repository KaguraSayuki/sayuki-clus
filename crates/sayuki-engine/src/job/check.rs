//! Checks before a step starts (docs/v1-overhaul.zh.md, sections 8.1 and 8.3).
//!
//! `job check` prints every result; `job go` runs the same checks for the step it is
//! about to start and refuses on a failure, showing only the lines that need work.
//! The checks only read: the site files, the job's method templates rendered with
//! the job's first structure, and a PATH lookup of each program through the same
//! rules as the 0.4 `check` (`doctor::check_stage_program`). A program the site
//! loads with `[programs.X] load` is only a warning when it is missing here, because
//! `module load` cannot be tested from a login shell. Under Slurm or PBS, the
//! command that submits jobs must be here, and `[scheduler] notify` must be a value
//! the scripts can use. A job with `advance = "auto"` is warned when the newest
//! site probe found that compute nodes cannot submit jobs (`probe::node_can_submit`).

use super::method::{check_job_keywords, render, resolve_method, Fill, Method};
use super::probe::node_can_submit;
use super::scheduler::{label, mail_setting, submit_program};
use super::spec::{Advance, Step};
use super::Job;
use crate::doctor::{check_stage_program, stage_program_ready, CheckStatus};
use sayuki_core::evidence::Program;
use std::collections::BTreeSet;
use std::ops::Range;

#[derive(Clone, Debug)]
pub struct CheckReport {
    pub lines: Vec<(CheckStatus, String)>,
}

impl CheckReport {
    pub fn failures(&self) -> usize {
        self.lines
            .iter()
            .filter(|(status, _)| *status == CheckStatus::Fail)
            .count()
    }

    /// Every line, or with `problems_only` the warnings and failures.
    pub fn text(&self, problems_only: bool) -> String {
        self.lines
            .iter()
            .filter(|(status, _)| !problems_only || *status != CheckStatus::Ok)
            .map(|(status, line)| {
                let mark = match status {
                    CheckStatus::Ok => "ok  ",
                    CheckStatus::Warn => "warn",
                    CheckStatus::Fail => "FAIL",
                };
                format!("{mark}  {line}")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn push(&mut self, status: CheckStatus, line: impl Into<String>) {
        self.lines.push((status, line.into()));
    }
}

/// Checks the steps in `steps` (indexes into the route) and the site.
pub fn check_job(job: &Job, steps: Range<usize>) -> CheckReport {
    let mut report = CheckReport { lines: Vec::new() };
    if job.site.sources.is_empty() {
        report.push(
            CheckStatus::Warn,
            format!(
                "site: {}; using built-in defaults",
                job.site.describe_sources()
            ),
        );
    } else {
        report.push(
            CheckStatus::Ok,
            format!("site: {}", job.site.describe_sources()),
        );
    }
    report.push(
        CheckStatus::Ok,
        format!(
            "molecule: {} ({} structure{}), charge {}, multiplicity {}, {}",
            job.spec.structure,
            job.structures.len(),
            if job.structures.len() == 1 { "" } else { "s" },
            job.charge,
            job.multiplicity,
            job.spec.solvent.map_or_else(
                || "gas phase".to_string(),
                |solvent| format!("solvent {}", solvent.name)
            )
        ),
    );
    let mut programs = BTreeSet::new();
    for step in job.spec.steps.get(steps).unwrap_or_default() {
        programs.insert(step.program);
        match check_method(job, step) {
            Ok(origin) => report.push(
                CheckStatus::Ok,
                format!(
                    "step {} ({} {}): method {origin}, keep {}",
                    step.name,
                    step.program.name(),
                    step.task.name(),
                    step.keep.name
                ),
            ),
            Err(error) => report.push(CheckStatus::Fail, error),
        }
    }
    for program in programs {
        check_program(job, program, &mut report);
    }
    check_scheduler(job, &mut report);
    report
}

fn check_scheduler(job: &Job, report: &mut CheckReport) {
    let site = job.site.scheduler();
    let kind = site.kind.unwrap_or_default();
    let Some(submit) = submit_program(kind) else {
        report.push(
            CheckStatus::Ok,
            "scheduler: none; `sayukiclus job go` runs each step on this machine",
        );
        return;
    };
    if stage_program_ready(submit) {
        report.push(
            CheckStatus::Ok,
            format!("scheduler: {}, {submit} found", label(kind)),
        );
    } else {
        report.push(
            CheckStatus::Fail,
            format!(
                "scheduler: {}, but {submit} is not in PATH here; run this on a login node, or set [scheduler] kind = \"local\" in site.toml",
                label(kind)
            ),
        );
    }
    if let Err(error) = mail_setting(site.notify.as_deref()) {
        report.push(CheckStatus::Fail, format!("scheduler: {error}"));
    }
    if job.spec.advance == Advance::Auto && node_can_submit() == Some(false) {
        report.push(
            CheckStatus::Warn,
            format!(
                "advance = \"auto\": the last site probe found that compute nodes cannot run {submit}, so each step waits for `sayukiclus job go` before it starts (`sayukiclus site probe`)"
            ),
        );
    }
    // Without a time limit the job script has no --time line, and the partition's
    // default applies, which on many sites is short enough to stop a DFT step.
    let untimed = job
        .spec
        .steps
        .iter()
        .filter(|step| {
            step.walltime.is_none() && job.spec.walltime.is_none() && site.walltime.is_none()
        })
        .map(|step| step.name.as_str())
        .collect::<Vec<_>>();
    if !untimed.is_empty() {
        report.push(
            CheckStatus::Warn,
            format!(
                "scheduler: no time limit for step {}; the queue's default applies. Set walltime in [resources] of job.toml or [scheduler] of site.toml",
                untimed.join(", ")
            ),
        );
    }
}

// Resolves the method and renders it once with the first structure, so a template
// with an unknown placeholder or the wrong job keywords fails here rather than in
// the middle of a step.
fn check_method(job: &Job, step: &Step) -> Result<String, String> {
    let method = resolve_method(
        step,
        &job.site,
        &job.dir,
        &job.spec.structure,
        Some(&job.structure_text),
        job.spec.solvent,
    )
    .map_err(|error| error.to_string())?;
    if let Method::Template { text, origin } = &method {
        let fill = Fill {
            charge: job.charge,
            multiplicity: job.multiplicity,
            atoms: &job.structures[0].atoms,
            solvent: job.spec.solvent,
            cores: 1,
            memory_gb: 1,
            title: "check",
        };
        check_job_keywords(step.program, step.task, text)
            .and_then(|()| render(step.program, text, &fill))
            .map_err(|error| format!("step {}: method {origin}: {error}", step.name))?;
    }
    Ok(method.origin())
}

fn check_program(job: &Job, program: Program, report: &mut CheckReport) {
    let command = job.site.command(program);
    let load = job.site.program(program).load.unwrap_or_default();
    let setup = (!load.trim().is_empty()).then(|| format!("[programs.{}] load", program.name()));
    for check in check_stage_program(&command, setup.as_deref(), false) {
        let mut line = format!("{}: {}", program.label(), check.detail);
        if check.status == CheckStatus::Fail {
            line.push_str(&format!(
                "; set [programs.{}] command or load in site.toml (`sayukiclus site show`)",
                program.name()
            ));
        }
        report.push(check.status, line);
    }
}
