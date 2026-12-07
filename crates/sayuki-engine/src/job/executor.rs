//! Running a job on this machine: `go`, the wrap-up after each step, and `status`
//! (docs/v1-overhaul.zh.md, sections 7.2, 7.3, and 7.7).
//!
//! `go` runs the next step in the foreground and wraps it up, then stops: review is
//! the only advance mode in M2, so nothing here ever starts a second step. The
//! wrap-up, in order:
//!
//! 1. reads each calculation's log and decides its state through the gate;
//! 2. computes thermochemistry for structures that passed a frequency step;
//! 3. selects among the structures that passed, with the step's keep rules;
//! 4. after the last step, adds up the final energy and selects the final
//!    ensemble;
//! 5. writes the state.
//!
//! Only structures with state `converged` are offered to the selection, and only
//! kept ones are the next step's input. An unconverged structure's last geometry is
//! recorded as a restart and nothing more.
//!
//! Resume. Each calculation runs `run.sh` in `.sayuki/<step>/<id>/` and the
//! executor writes `exit_code` there when it ends. A `go` interrupted before the
//! wrap-up runs again for the calculations without `exit_code` and collects the
//! others as they are. A calculation directory without `exit_code` is cleared
//! before it runs again, so a half-written log never mixes with a new one.

use super::check::check_job;
use super::keep::{relative_kcal, select, Candidate};
use super::method::{resolve_method, Fill, Method};
use super::program::{crest_conformers, prepare, result_geometry, Calculation, LOG_FILE};
use super::spec::{preset_name, Quantity, Step, ThermoModel};
use super::state::{
    FinalEntry, FinalRecord, JobLock, JobState, StepRecord, StructureRecord, ThermoRecord,
    UnitRecord, INPUT_ID, STATE_DIR,
};
use super::Job;
use crate::safe_write::atomic_write;
use sayuki_core::evidence::{Evidence, Program, StructureState, Task, Verdict};
use sayuki_core::gate::{decide, findings, GateInput};
use sayuki_core::thermo::{thermo_frame, ThermoEngine, ThermoOptions, ThermoStandardState};
use sayuki_core::xyz::{xyz_text, Atom, Frame};
use sayuki_core::{Result, SayukiError};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

pub const EXIT_CODE_FILE: &str = "exit_code";
pub const SCRIPT_FILE: &str = "run.sh";
pub const RESULTS_DIR: &str = "results";
pub const ENSEMBLE_FILE: &str = "ensemble.xyz";

/// What `go` did.
#[derive(Debug)]
pub enum GoOutcome {
    Ran { step: String, report: String },
    Finished,
}

/// Default resources for a calculation when neither the job nor the site sets them.
const DEFAULT_CORES: u32 = 1;
const DEFAULT_MEMORY_GB: u32 = 4;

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

pub fn load_state(job: &Job) -> Result<JobState> {
    let state = JobState::load(&job.dir)?;
    if state.structures.is_empty() {
        return Ok(initial_state(job));
    }
    check_route_matches(job, &state)?;
    Ok(state)
}

/// One calculation of the step.
struct Unit {
    id: String,
    workdir: PathBuf,
    atoms: Vec<Atom>,
}

/// Runs the next step and wraps it up.
pub fn go(job: &Job) -> Result<GoOutcome> {
    let _lock = JobLock::acquire(&job.dir)?;
    let mut state = load_state(job)?;
    let index = state.steps.len();
    let Some(step) = job.spec.steps.get(index) else {
        return Ok(GoOutcome::Finished);
    };
    let report = check_job(job, index..index + 1);
    if report.failures() > 0 {
        return Err(SayukiError::new(format!(
            "step {} cannot start:\n{}\nFix these, then run `sayukiclus job go` again.",
            step.name,
            report.text(true)
        )));
    }
    let inputs = state.next_inputs();
    if inputs.is_empty() {
        let last = state
            .steps
            .last()
            .map_or("the input", |step| step.name.as_str());
        return Err(SayukiError::new(format!(
            "no structure passed step {last}, so step {} has nothing to run; see `sayukiclus job status`",
            step.name
        )));
    }
    let method = resolve_method(
        step,
        &job.site,
        &job.dir,
        &job.spec.structure,
        Some(&job.structure_text),
        job.spec.solvent,
    )?;
    let step_dir = job.dir.join(STATE_DIR).join(&step.name);
    let units = inputs
        .iter()
        .map(|id| -> Result<Unit> {
            let atoms = state
                .latest_atoms(id)
                .ok_or_else(|| SayukiError::new(format!("structure {id} has no geometry")))?
                .to_vec();
            Ok(Unit {
                id: id.clone(),
                workdir: step_dir.join(id),
                atoms,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    if step.task == Task::Sample && units.len() != 1 {
        return Err(SayukiError::new(format!(
            "step {} samples one structure, but {} are its input",
            step.name,
            units.len()
        )));
    }
    run_units(job, step, &method, &units)?;
    let record = wrap_up(job, step, &units, &mut state)?;
    state.steps.push(record);
    if state.steps.len() == job.spec.steps.len() {
        state.final_result = Some(final_energy(job, &state)?);
        write_ensemble(job, &state)?;
    }
    state.save(&job.dir)?;
    Ok(GoOutcome::Ran {
        step: step.name.clone(),
        report: step_report(job, &state, index),
    })
}

fn run_units(job: &Job, step: &Step, method: &Method, units: &[Unit]) -> Result<()> {
    let cores = step_cores(job, step);
    let memory_gb = step_memory(job, step);
    let command = job.site.command(step.program);
    let load = job.site.program(step.program).load.unwrap_or_default();
    let mut pending = Vec::new();
    for unit in units {
        if unit.workdir.join(EXIT_CODE_FILE).exists() {
            continue;
        }
        if unit.workdir.exists() {
            fs::remove_dir_all(&unit.workdir)?;
        }
        fs::create_dir_all(&unit.workdir)?;
        let title = format!("{} {} {}", job.name, step.name, unit.id);
        let calculation = Calculation {
            program: step.program,
            task: step.task,
            method,
            fill: Fill {
                charge: job.charge,
                multiplicity: job.multiplicity,
                atoms: &unit.atoms,
                solvent: job.spec.solvent,
                cores,
                memory_gb,
                title: &title,
            },
            command: &command,
        };
        let run = prepare(&calculation, &unit.workdir)
            .map_err(|error| SayukiError::new(format!("step {}: {error}", step.name)))?;
        // The script is the whole calculation, so a person can rerun it by hand,
        // and M3's scheduler jobs will run the same file.
        let script = format!(
            "#!/bin/sh\n# SayukiClus: job {}, step {}, structure {}\ncd \"$(dirname \"$0\")\" || exit 1\n{}{}\n",
            job.name,
            step.name,
            unit.id,
            if load.trim().is_empty() {
                String::new()
            } else {
                format!("{}\n", load.trim_end())
            },
            run
        );
        fs::write(unit.workdir.join(SCRIPT_FILE), script)?;
        pending.push(unit.workdir.clone());
    }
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
// the log decides. Only a script that cannot be started at all is an error.
fn run_script(workdir: &Path) -> Result<()> {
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

fn unit_record(state: StructureState, reasons: Vec<String>, workdir: String) -> UnitRecord {
    UnitRecord {
        state,
        reasons,
        workdir,
        energy_hartree: None,
        thermo: None,
        imaginary_cm: Vec::new(),
        s2: None,
        atoms: None,
    }
}

fn wrap_up(job: &Job, step: &Step, units: &[Unit], state: &mut JobState) -> Result<StepRecord> {
    let mut record = StepRecord {
        name: step.name.clone(),
        units: BTreeMap::new(),
        results: BTreeMap::new(),
        kept: Vec::new(),
        dropped: BTreeMap::new(),
    };
    for unit in units {
        let workdir = relative(job, &unit.workdir);
        let log = read_log(&unit.workdir);
        let evidence = Evidence::read(step.program, step.task, &log)?;
        let verdict = evidence.verdict(step.program, step.task);
        if step.task == Task::Sample {
            let (unit_state, reasons) = decide(&verdict, &[]);
            record.units.insert(
                unit.id.clone(),
                unit_record(unit_state, reasons, workdir.clone()),
            );
            if verdict == Verdict::Converged {
                sampled_conformers(job, step, unit, &workdir, state, &mut record)?;
            }
            continue;
        }
        let mut entry = gate_unit(job, step, unit, &log, &evidence, &verdict)?;
        entry.workdir = workdir;
        record.units.insert(unit.id.clone(), entry.clone());
        record.results.insert(unit.id.clone(), entry);
    }

    let candidates = record
        .results
        .iter()
        .filter(|(_, unit)| unit.state == StructureState::Converged)
        .filter_map(|(id, unit)| {
            Some(Candidate {
                id,
                atoms: unit.atoms.as_deref()?,
                energy_hartree: unit.energy_hartree?,
            })
        })
        .collect::<Vec<_>>();
    let selection = select(&candidates, &step.keep, false, job.spec.thermo.temperature)?;
    record.kept = selection.kept.into_iter().map(|(id, _)| id).collect();
    record.dropped = selection.dropped;
    Ok(record)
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
    let geometry = result_geometry(step.program, step.task, &unit.workdir, log, &unit.atoms)?;
    let mut verdict = verdict.clone();
    if verdict == Verdict::Converged && geometry.is_none() {
        verdict = Verdict::Failed(format!("{} left no result geometry", step.program.label()));
    }
    let mut found = Vec::new();
    if verdict == Verdict::Converged {
        let atoms = geometry.as_deref().expect("checked above");
        match findings(
            &GateInput {
                task: step.task,
                multiplicity: job.multiplicity,
                reference: &unit.atoms,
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
    entry.energy_hartree = evidence.energy_hartree;
    entry.imaginary_cm = evidence.imaginary_frequencies();
    entry.s2 = evidence.s2;
    entry.atoms = geometry;
    if step.task.has_frequencies()
        && matches!(
            structure_state,
            StructureState::Converged | StructureState::Suspicious
        )
    {
        let frame = Frame {
            atoms: entry.atoms.clone().unwrap_or_default(),
            comment: String::new(),
            source_index: 1,
            energy_hartree: evidence.energy_hartree,
            energy_key: Some("E".to_string()),
            charge: Some(job.charge),
            multiplicity: Some(job.multiplicity),
            metadata: Default::default(),
        };
        let options = thermo_options(job, step.program);
        match thermo_frame(&frame, log, &options) {
            Ok((_, properties)) => {
                entry.thermo = Some(ThermoRecord {
                    zpe: properties.zpe_hartree,
                    hcorr: properties.h_correction_hartree,
                    gcorr: properties.g_correction_hartree,
                    h: properties.h_hartree,
                    g: properties.g_hartree,
                    temperature: options.temperature,
                    model: options.model.as_str().to_string(),
                })
            }
            Err(error) => {
                entry.state = StructureState::Failed;
                entry.reasons = vec![format!("thermochemistry failed: {error}")];
            }
        }
    }
    Ok(entry)
}

// CREST's conformers become new structures, each checked against the structure it
// was sampled from. They carry no log of their own: CREST's normal termination is
// the evidence for all of them, and their energies come from the ensemble file.
fn sampled_conformers(
    job: &Job,
    step: &Step,
    unit: &Unit,
    workdir: &str,
    state: &mut JobState,
    record: &mut StepRecord,
) -> Result<()> {
    let conformers = crest_conformers(&unit.workdir)?;
    if conformers.is_empty() {
        let entry = record.units.get_mut(&unit.id).expect("inserted above");
        entry.state = StructureState::Failed;
        entry.reasons = vec![format!(
            "CREST terminated normally but wrote no {}",
            super::program::CREST_ENSEMBLE
        )];
        return Ok(());
    }
    let evidence = Evidence::default();
    for (index, frame) in conformers.iter().enumerate() {
        let id = conformer_id(index);
        let verdict = if frame.energy_hartree.is_some() {
            Verdict::Converged
        } else {
            Verdict::Failed("the conformer has no energy in the CREST ensemble".to_string())
        };
        let mut found = Vec::new();
        let mut verdict = verdict;
        if verdict == Verdict::Converged {
            match findings(
                &GateInput {
                    task: Task::Sample,
                    multiplicity: job.multiplicity,
                    reference: &unit.atoms,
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
        entry.energy_hartree = frame.energy_hartree;
        entry.atoms = Some(frame.atoms.clone());
        state.structures.insert(
            id.clone(),
            StructureRecord {
                id: id.clone(),
                parent: Some(unit.id.clone()),
                origin: format!("step {}, conformer {}", step.name, index + 1),
                atoms: frame.atoms.clone(),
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

// The final energy of each structure the last step kept: the sum the job declares,
// from the same structure's records in each named step. A structure missing a term
// is reported, never given a partial sum.
fn final_energy(job: &Job, state: &JobState) -> Result<FinalRecord> {
    let final_spec = &job.spec.final_energy;
    let free_energy = final_spec
        .terms
        .iter()
        .any(|term| term.quantity.is_free_energy());
    let temperature = job.spec.thermo.temperature;
    let mut incomplete = BTreeMap::new();
    let mut sums = Vec::new();
    let ids = state
        .steps
        .last()
        .map(|step| step.kept.clone())
        .unwrap_or_default();
    'structures: for id in &ids {
        let mut total = 0.0;
        for term in &final_spec.terms {
            let value = state
                .step(&term.step)
                .and_then(|step| step.results.get(id))
                .filter(|unit| unit.state == StructureState::Converged)
                .and_then(|unit| quantity(unit, term.quantity));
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
        })
        .collect::<Vec<_>>();
    let selection = select(&candidates, &final_spec.keep, free_energy, temperature)?;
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
    })
}

// A first export of the final ensemble, lowest first. M4 builds `results/` around
// it; the comment keys `id=`, `E=`/`G=`, and `population=` are part of the 1.x
// contract (section 11).
fn write_ensemble(job: &Job, state: &JobState) -> Result<()> {
    let Some(final_result) = &state.final_result else {
        return Ok(());
    };
    if final_result.entries.is_empty() {
        return Ok(());
    }
    let key = if final_result.free_energy { "G" } else { "E" };
    let frames = final_result
        .entries
        .iter()
        .enumerate()
        .map(|(rank, entry)| {
            let frame = Frame {
                atoms: state.latest_atoms(&entry.id).unwrap_or_default().to_vec(),
                comment: format!(
                    "id={} {key}={:.10} d{key}_kcal={:.3} population={:.4} rank={}",
                    entry.id,
                    entry.energy_hartree,
                    entry.relative_kcal,
                    entry.population,
                    rank + 1
                ),
                source_index: rank + 1,
                energy_hartree: Some(entry.energy_hartree),
                energy_key: Some(key.to_string()),
                charge: Some(job.charge),
                multiplicity: Some(job.multiplicity),
                metadata: Default::default(),
            };
            (frame.clone(), Some(frame.comment))
        })
        .collect::<Vec<_>>();
    let dir = job.dir.join(RESULTS_DIR);
    fs::create_dir_all(&dir)?;
    atomic_write(&dir.join(ENSEMBLE_FILE), xyz_text(&frames)?.as_bytes())
}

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
    if counts.is_empty() {
        "none".to_string()
    } else {
        counts.join(", ")
    }
}

fn held(step: &StepRecord) -> Vec<String> {
    let mut lines = Vec::new();
    for (id, unit) in step.units.iter().chain(
        step.results
            .iter()
            .filter(|(id, _)| !step.units.contains_key(*id)),
    ) {
        if unit.state != StructureState::Converged {
            lines.push(format!(
                "  {} {} {:<11} {}",
                step.name,
                id,
                unit.state.name(),
                unit.reasons.join("; ")
            ));
        }
    }
    lines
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

fn final_lines(record: &FinalRecord) -> Vec<String> {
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

fn step_report(job: &Job, state: &JobState, index: usize) -> String {
    let record = &state.steps[index];
    let step = &job.spec.steps[index];
    let mut lines = vec![step_line(record, step.program, step.task)];
    let held = held(record);
    if !held.is_empty() {
        lines.push("Held, not passed to the next step:".to_string());
        lines.extend(held);
    }
    if let Some(final_result) = &state.final_result {
        lines.extend(final_lines(final_result));
        if final_result.entries.is_empty() {
            lines.push("The route is finished without a final structure.".to_string());
        } else {
            lines.push(format!(
                "Wrote {}/{ENSEMBLE_FILE}. The route is finished.",
                RESULTS_DIR
            ));
        }
    } else if record.kept.is_empty() {
        lines.push(format!(
            "No structure passed step {}, so the route stops here; the reasons are above.",
            record.name
        ));
    } else if let Some(next) = job.spec.steps.get(index + 1) {
        lines.push(format!(
            "Next: review the results, then run `sayukiclus job go` for step {} ({} structures).",
            next.name,
            record.kept.len()
        ));
    }
    lines.join("\n")
}

/// `status`: every step, held structures, and the next action.
pub fn status(job: &Job) -> Result<String> {
    let state = load_state(job)?;
    let mut lines = vec![format!(
        "Job {} ({} route, review each step)",
        job.name,
        preset_name(job.spec.preset)
    )];
    for (index, step) in job.spec.steps.iter().enumerate() {
        match state.steps.get(index) {
            Some(record) => lines.push(format!(
                "  done     {}",
                step_line(record, step.program, step.task)
            )),
            None if index == state.steps.len() => lines.push(format!(
                "  next     {} ({} {}): {} structures to run",
                step.name,
                step.program.name(),
                step.task.name(),
                state.next_inputs().len()
            )),
            None => lines.push(format!(
                "  waiting  {} ({} {})",
                step.name,
                step.program.name(),
                step.task.name()
            )),
        }
    }
    let held = state.steps.iter().flat_map(held).collect::<Vec<_>>();
    if !held.is_empty() {
        lines.push("Held structures:".to_string());
        lines.extend(held);
    }
    match &state.final_result {
        Some(record) => lines.extend(final_lines(record)),
        None if state.steps.is_empty() => lines.push("Next: sayukiclus job go".to_string()),
        None if state.next_inputs().is_empty() => lines.push(format!(
            "No structure passed step {}, so the route stops here.",
            state.steps.last().map_or("", |step| step.name.as_str())
        )),
        None => lines.push("Next: review the results, then sayukiclus job go".to_string()),
    }
    Ok(lines.join("\n"))
}
