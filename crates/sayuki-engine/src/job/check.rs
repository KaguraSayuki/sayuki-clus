//! Checks before a step starts (docs/v1-overhaul.zh.md, sections 8.1 and 8.3).
//!
//! `check` prints every result; `go` runs the same checks for the step it is
//! about to start and refuses on a failure, showing only the lines that need work.
//! The checks only read: the site files, the job's method templates rendered with
//! the job's first structure, and a PATH lookup of each program through the same
//! rules as the 0.4 `check` (`doctor::check_stage_program`). A program the site
//! loads with `[programs.X] load` is only a warning when it is missing here, because
//! `module load` cannot be tested from a login shell. Under Slurm or PBS, the
//! command that submits jobs must be here, and `[scheduler] notify` must be a value
//! the scripts can use. A job with `advance = "auto"` is warned when the newest
//! site probe found that compute nodes cannot submit jobs (`probe::node_can_submit`).
//! A method in paper notation that the program refuses, such as Gaussian's
//! `def2-SVP` or `D3(BJ)` in either program, fails here with the program's own
//! name for it (`method::paper_notation`), instead of in the queue. So does an
//! ORCA method whose `!` line sets its own process count (`PALn`) beside the
//! `%pal` that follows the step's cores (`method::pal_keyword`), and one that
//! combines ORCA 7's MOIST solvation with SMD, DRACO, or a `%cpcm` block, which
//! ORCA 7 stops on (`method::moist_conflict`), or that asks ORCA 7.0.0 for a
//! range-separated hybrid on the GPU, whose energies its manual says are wrong
//! (`method::gpu_problem`). Any other `UseGPU true` is warned with what the GPU
//! needs (`method::gpu_note`), and `g-xTB` unless `[programs.orca] load` sets
//! `XTBEXE`, because ORCA 7's regular xtb runs GFN2-xTB for it
//! (`method::gxtb_note`).
//! A method template that sets its own solvent, or none, while `[molecule] solvent`
//! says another, is warned: the other steps follow `[molecule]`, so one step would
//! run in another medium than the rest without anything saying so. MOIST's
//! solvent models count as a template's own solvent, and `{solvent}` beside one
//! is warned, because MOIST would add both models' solvation terms.

use super::method::{
    check_job_keywords, gaussian_route, gpu_note, gpu_problem, gxtb_note, gxtb_solvent_problem,
    moist_conflict, moist_double, moist_solvent, pal_keyword, paper_notation, render,
    rendered_state, resolve_method, Fill, Method,
};
use super::probe::node_can_submit;
use super::scheduler::{label, mail_setting, submit_program};
use super::site::SchedulerKind;
use super::spec::{Advance, Step};
use super::Job;
use crate::doctor::{check_stage_program, stage_program_ready, CheckStatus};
use sayuki_core::evidence::Program;
use sayuki_core::solvent::Solvent;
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
            Ok((origin, warnings)) => {
                report.push(
                    CheckStatus::Ok,
                    format!(
                        "step {} ({} {}): method {origin}{}, keep {}",
                        step.name,
                        step.program.name(),
                        step.task.name(),
                        if step.options.is_empty() {
                            String::new()
                        } else {
                            format!(", options {}", step.options.join(" "))
                        },
                        step.keep.name
                    ),
                );
                for warning in warnings {
                    report.push(CheckStatus::Warn, warning);
                }
            }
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
            "scheduler: none; `sayukiclus go` runs each step on this machine",
        );
        return;
    };
    if stage_program_ready(submit) {
        // PBS is experimental in 1.0 (docs/maintainer-guide.en.md, section 3): its
        // scripts have run only against the simulated PBS Pro of tests/cli_job.rs.
        // `check` says so on the line that names it, and `go`, which shows only the
        // lines that need work, stays quiet.
        let experimental = if kind == SchedulerKind::Pbs {
            "; PBS is experimental in 1.0, so look over the first step's scripts in .sayuki/jobs/"
        } else {
            ""
        };
        report.push(
            CheckStatus::Ok,
            format!("scheduler: {}, {submit} found{experimental}", label(kind)),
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
                "advance = \"auto\": the last site probe found that compute nodes cannot run {submit}, so each step waits for `sayukiclus go` before it starts (`sayukiclus site probe`)"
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
// the middle of a step. Returns where the method came from and, for a template,
// warnings: its solvent and the job's disagree, `{solvent}` comes beside an ORCA 7
// MOIST model, or the method asks ORCA for a GPU.
fn check_method(job: &Job, step: &Step) -> Result<(String, Vec<String>), String> {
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
        let input = check_job_keywords(step.program, step.task, text)
            .and_then(|()| render(step.program, text, &fill))
            .map_err(|error| format!("step {}: method {origin}: {error}", step.name))?;
        if let Some(problem) = paper_notation(step.program, text) {
            return Err(format!("step {}: method {origin} {problem}", step.name));
        }
        if step.program == Program::Orca {
            // MOIST is read on the rendered input, because the %cpcm block it
            // conflicts with may be SayukiClus's own, for a keyword method.
            if let Some(problem) = pal_keyword(text)
                .or_else(|| moist_conflict(&input))
                .or_else(|| gpu_problem(text))
                .or_else(|| gxtb_solvent_problem(&input, job.spec.solvent.is_some()))
            {
                return Err(format!("step {}: method {origin} {problem}", step.name));
            }
        }
        if let Some((charge, multiplicity)) = rendered_state(step.program, &input) {
            if (charge, multiplicity) != (job.charge, job.multiplicity) {
                return Err(format!(
                    "step {}: method {origin} asks {} for charge {charge} and multiplicity {multiplicity}, but the job is charge {} and multiplicity {}; write {{charge}} {{multiplicity}} there",
                    step.name,
                    step.program.label(),
                    job.charge,
                    job.multiplicity
                ));
            }
        }
        let mut warnings = Vec::new();
        warnings.extend(solvent_mismatch(step, text, job.spec.solvent));
        if step.program == Program::Orca {
            warnings.extend(
                job.spec
                    .solvent
                    .and_then(|solvent| moist_double(text, solvent.orca)),
            );
            warnings.extend(gpu_note(text));
            let load = job.site.program(Program::Orca).load.unwrap_or_default();
            warnings.extend(gxtb_note(text, &load));
        }
        let warnings = warnings
            .into_iter()
            .map(|problem| format!("step {}: method {origin}: {problem}", step.name))
            .collect();
        return Ok((method.origin(), warnings));
    }
    Ok((method.origin(), Vec::new()))
}

// What a template says about the solvent, read from its keywords: `{solvent}` follows
// `[molecule]`; Gaussian's SCRF in the route, or ORCA's CPCM, SMD, or COSMO
// anywhere in the input, or one of ORCA 7's MOIST solvent models
// (`method::moist_solvent`), sets one of its own. A `.gjf` from GaussView usually
// carries its SCRF, and `from-input` keeps it as written, which is why this is
// checked. The name is compared loosely, with the table's names and aliases, and
// only to warn: the template stays as the person wrote it.
fn solvent_mismatch(step: &Step, text: &str, job: Option<&Solvent>) -> Option<String> {
    if text.contains("{solvent}") {
        return None;
    }
    let searched = match step.program {
        Program::Gaussian => gaussian_route(text).unwrap_or_default(),
        _ => text.to_string(),
    }
    .to_ascii_lowercase();
    let own = match step.program {
        Program::Gaussian => searched.contains("scrf"),
        _ => {
            ["cpcm", "smd", "cosmo"]
                .iter()
                .any(|word| searched.contains(word))
                || moist_solvent(text)
        }
    };
    match (own, job) {
        (false, None) => None,
        (true, None) => Some(
            "the template sets a solvent, but [molecule] solvent is not set, so the other steps run in the gas phase; set [molecule] solvent in job.toml to the same one".to_string(),
        ),
        (false, Some(solvent)) => Some(format!(
            "the template sets no solvent and has no {{solvent}}, so this step runs in the gas phase while [molecule] solvent is {}; add the solvent, or {{solvent}}, to the template's route",
            solvent.name
        )),
        (true, Some(solvent)) => {
            let mut names = [solvent.name, solvent.gaussian, solvent.orca]
                .into_iter()
                .chain(solvent.aliases.iter().copied())
                .map(str::to_ascii_lowercase);
            if names.any(|name| searched.contains(&name)) {
                None
            } else {
                Some(format!(
                    "the template sets a solvent that does not look like [molecule] solvent {}; check that every step uses the same one",
                    solvent.name
                ))
            }
        }
    }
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
