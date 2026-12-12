//! `results/`: what a person takes home from a job (docs/v1-overhaul.zh.md,
//! section 9.1).
//!
//! ```text
//! results/
//!   summary.csv              rank, ID, relative energy, population, each step's
//!                            energies, imaginary modes, frame and vmd_frame
//!   ensemble.xyz             the final ensemble, lowest first (final only)
//!   structures/01_c017_dG0.00.gjf, .xyz   one file per final structure
//!   steps/2-dft.xyz          what each step kept
//!   held/held.xyz            structures the gate held, at their last geometry
//!   held/c023_dft.log        the program's output of a held calculation
//!   held/c023_dft_trj.xyz    its optimization path, where the program left one
//!   logs/01_c017_dft.log     the outputs of the lowest few final structures
//!   methods.txt              programs, methods, rules, and decisions by hand
//!   report.html              one offline page of all the above: the route, the
//!                            ranked table and its chart, a 3D view, and the held
//!                            structures with their reasons and changed bonds
//! ```
//!
//! The folder is generated from `.sayuki/state.json` and nothing else, so it can be
//! rebuilt at any time (`sayukiclus results`). It is rebuilt after every
//! wrap-up and every `retry`, `accept`, or `drop`, which lets a person download a
//! job halfway through. It is built in `.sayuki/results.new` and swapped in whole,
//! so a reader never sees half of it and a file from an earlier selection never
//! outlives it; a person's own files belong outside it.
//!
//! The layout, the columns of `summary.csv`, and the comment keys of the XYZ
//! files are part of the 1.x contract (section 11). Every multi-frame file keeps
//! the job's atom order, which VMD needs, and that is checked again on export.
//!
//! What this module must not do: decide anything. States, selections, and final
//! energies come from the state as the wrap-up left them. `report.html` shows the
//! same numbers as `summary.csv`; the page itself only draws them
//! (`sayuki_web::job_report`).

use super::executor::{final_sums, load_state, step_method, thermo_basis};
use super::method::{gaussian_route, input_details, render, Fill, Method};
use super::program::LOG_FILE;
use super::report::{
    check_word, next_action, records, result_counts, settled, step_line, Activity,
};
use super::spec::{preset_name, Advance, KeepRules, Step};
use super::state::{
    JobLock, JobState, StepRecord, ThermoBasis, ThermoRecord, UnitRecord, STATE_DIR,
};
use super::Job;
use sayuki_core::evidence::{gaussian_geometries, Program, Task};
use sayuki_core::topology::BondRules;
use sayuki_core::xyz::{xyz_text, Atom, Frame};
use sayuki_core::{Result, SayukiError};
use sayuki_web::job_report::{
    atoms_in, formula, job_report_html, keep_presets, symbols, JobReport, ReportDecision,
    ReportEntry, ReportHeld, ReportSelection, ReportStep, ReportStructure, SelectionCandidate,
    COORDINATE_SCALE, MAX_EMBEDDED_ATOMS,
};
use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

pub const RESULTS_DIR: &str = "results";
pub const ENSEMBLE_FILE: &str = "ensemble.xyz";
pub const SUMMARY_FILE: &str = "summary.csv";
pub const METHODS_FILE: &str = "methods.txt";
pub const HELD_FILE: &str = "held.xyz";
pub const REPORT_FILE: &str = "report.html";
const STAGING_DIR: &str = "results.new";
const OLD_DIR: &str = "results.old";

/// Final structures whose program outputs are copied to `logs/`: enough for the
/// frequencies and an SI table, few enough that `results/` stays small.
const LOG_COUNT: usize = 5;

// ORCA writes the path of an optimization beside its input as `<base>_trj.xyz`,
// and xTB writes its own as `xtbopt.log`, which is XYZ despite the name. Gaussian
// leaves only its log, which is read for the path.
const ORCA_TRAJECTORY: &str = "input_trj.xyz";
const XTB_TRAJECTORY: &str = "xtbopt.log";

/// Rebuilds `results/` from the state. Returns the files it wrote, relative to the
/// job directory, for a person to be told.
pub fn write_results(job: &Job, state: &JobState) -> Result<Vec<String>> {
    let job = &*job.for_recorded_molecule(state)?;
    let staging = job.dir.join(STATE_DIR).join(STAGING_DIR);
    if staging.exists() {
        fs::remove_dir_all(&staging)?;
    }
    fs::create_dir_all(&staging)?;
    let mut out = Output {
        root: &staging,
        files: Vec::new(),
    };
    let rows = rows(state);
    let key = final_key(job, state);
    write_summary(job, state, &rows, key, &mut out)?;
    if let Some(final_result) = &state.final_result {
        if !final_result.entries.is_empty() {
            write_ensemble(job, state, &rows, key, &mut out)?;
            write_structures(job, state, &rows, key, &mut out)?;
        }
    }
    write_steps(job, state, &mut out)?;
    write_held(job, state, &mut out)?;
    write_logs(job, state, &rows, &mut out)?;
    write_methods(job, state, &mut out)?;
    // Last, so its links name every other file of the folder.
    write_report(job, state, &rows, key, &mut out)?;
    swap_in(job, &staging)?;
    Ok(out
        .files
        .into_iter()
        .map(|file| format!("{RESULTS_DIR}/{file}"))
        .collect())
}

/// `results`: rebuilds `results/` by hand, for a folder a failed export left
/// stale or one a person emptied. It takes the job lock like every command that
/// writes, so it never races a wrap-up.
pub fn rebuild(job: &Job) -> Result<String> {
    let _lock = JobLock::acquire(&job.dir)?;
    let state = load_state(job)?;
    let files = write_results(job, &state)?;
    let what = if state.final_result.is_some() {
        "the final ensemble"
    } else if state.steps.iter().any(|step| !step.kept.is_empty()) {
        "the route so far; the final ensemble follows the last step"
    } else {
        "nothing yet; run `sayukiclus go`"
    };
    Ok(format!(
        "Rebuilt {RESULTS_DIR}/ from {what} ({} file{}).",
        files.len(),
        if files.len() == 1 { "" } else { "s" }
    ))
}

// Replaces `results/` with the staged folder. The old one is moved aside first,
// because a directory cannot be renamed over another, and removed last.
fn swap_in(job: &Job, staging: &Path) -> Result<()> {
    let target = job.dir.join(RESULTS_DIR);
    let old = job.dir.join(STATE_DIR).join(OLD_DIR);
    if old.exists() {
        fs::remove_dir_all(&old)?;
    }
    if target.exists() {
        fs::rename(&target, &old)?;
    }
    fs::rename(staging, &target)?;
    if old.exists() {
        fs::remove_dir_all(&old)?;
    }
    Ok(())
}

struct Output<'a> {
    root: &'a Path,
    files: Vec<String>,
}

impl Output<'_> {
    // Names are built from step names and structure IDs, which `JobState::load`
    // checked; this keeps every file inside the staging folder all the same, so
    // the export fails before `results/` is swapped rather than write elsewhere.
    fn target(&self, name: &str) -> Result<PathBuf> {
        let inside = Path::new(name)
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
        if name.is_empty() || !inside {
            return Err(SayukiError::new(format!(
                "results: {name:?} is not a file name inside {RESULTS_DIR}/"
            )));
        }
        let path = self.root.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        Ok(path)
    }

    fn write(&mut self, name: &str, bytes: &[u8]) -> Result<()> {
        let path = self.target(name)?;
        fs::write(&path, bytes)?;
        self.files.push(name.to_string());
        Ok(())
    }

    // Copies a program's file from a calculation directory. Only a plain file is
    // copied: a link could name any file the user can read, and `results/` is the
    // folder people send to others.
    fn copy(&mut self, from: &Path, name: &str) -> Result<()> {
        if !fs::symlink_metadata(from).is_ok_and(|meta| meta.file_type().is_file()) {
            return Ok(());
        }
        let path = self.target(name)?;
        fs::copy(from, &path)?;
        self.files.push(name.to_string());
        Ok(())
    }
}

/// One structure in `summary.csv`, ranked: the final ensemble when the route is
/// finished, else what the latest step kept, in its order, without the final
/// columns.
struct Row {
    id: String,
    relative_kcal: Option<f64>,
    population: Option<f64>,
    energy_hartree: Option<f64>,
}

fn rows(state: &JobState) -> Vec<Row> {
    if let Some(final_result) = &state.final_result {
        return final_result
            .entries
            .iter()
            .map(|entry| Row {
                id: entry.id.clone(),
                relative_kcal: Some(entry.relative_kcal),
                population: Some(entry.population),
                energy_hartree: Some(entry.energy_hartree),
            })
            .collect();
    }
    state
        .steps
        .iter()
        .rev()
        .find(|step| !step.kept.is_empty())
        .map(|step| {
            step.kept
                .iter()
                .map(|id| Row {
                    id: id.clone(),
                    relative_kcal: None,
                    population: None,
                    energy_hartree: None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `G` when the final energy is a free energy, else `E`, as in `ensemble.xyz`.
/// The route decides it, so a file written before the final has the same columns.
fn final_key(job: &Job, state: &JobState) -> &'static str {
    let free = match &state.final_result {
        Some(record) => record.free_energy,
        None => job.spec.final_energy.is_free_energy(),
    };
    if free {
        "G"
    } else {
        "E"
    }
}

fn has_frequencies(task: Task) -> bool {
    matches!(task, Task::Freq | Task::Optfreq)
}

// `summary.csv` opens in Excel by double-click: UTF-8 with a byte-order mark,
// commas, and one header line. The columns are fixed by the route, so a file
// written halfway has the same header as the finished one; cells a step has not
// filled yet are empty. `frame` counts from 1 in `ensemble.xyz`, `vmd_frame` from
// 0 as VMD does.
fn write_summary(
    job: &Job,
    state: &JobState,
    rows: &[Row],
    key: &str,
    out: &mut Output<'_>,
) -> Result<()> {
    let mut header = vec![
        "rank".to_string(),
        "id".to_string(),
        format!("d{key}_kcal"),
        "population_pct".to_string(),
        format!("{key}_hartree"),
    ];
    for step in &job.spec.steps {
        header.push(format!("{}_E_hartree", step.name));
        if has_frequencies(step.task) {
            header.push(format!("{}_G_hartree", step.name));
        }
    }
    header.extend(["imaginary", "frame", "vmd_frame"].map(String::from));
    let frequency_step = job
        .spec
        .steps
        .iter()
        .rev()
        .find(|step| has_frequencies(step.task));
    let in_ensemble = state
        .final_result
        .as_ref()
        .is_some_and(|record| !record.entries.is_empty());
    let mut text = String::from("\u{feff}");
    text.push_str(&header.join(","));
    text.push('\n');
    for (index, row) in rows.iter().enumerate() {
        let unit = |step: &Step| {
            state
                .step(&step.name)
                .and_then(|record| record.results.get(&row.id))
        };
        let mut cells = vec![
            (index + 1).to_string(),
            row.id.clone(),
            optional(row.relative_kcal, 2),
            optional(row.population.map(|value| value * 100.0), 1),
            optional(row.energy_hartree, 8),
        ];
        for step in &job.spec.steps {
            cells.push(optional(unit(step).and_then(|unit| unit.energy_hartree), 8));
            if has_frequencies(step.task) {
                cells.push(optional(
                    unit(step)
                        .and_then(|unit| reported_thermo(state, unit))
                        .map(|thermo| thermo.g),
                    8,
                ));
            }
        }
        cells.push(
            frequency_step
                .and_then(unit)
                .map(|unit| unit.imaginary_cm.len().to_string())
                .unwrap_or_default(),
        );
        if in_ensemble {
            cells.push((index + 1).to_string());
            cells.push(index.to_string());
        } else {
            cells.extend([String::new(), String::new()]);
        }
        text.push_str(&cells.join(","));
        text.push('\n');
    }
    out.write(SUMMARY_FILE, text.as_bytes())
}

fn optional(value: Option<f64>, decimals: usize) -> String {
    value
        .map(|value| format!("{value:.decimals$}"))
        .unwrap_or_default()
}

// A failed refresh retains the old correction so that restoring the basis is
// reversible. It must not fill a column or an XYZ label at the new conditions.
fn reported_thermo<'a>(state: &JobState, unit: &'a UnitRecord) -> Option<&'a ThermoRecord> {
    let basis = state
        .final_result
        .as_ref()
        .and_then(|r| r.thermo_basis.as_ref())
        .or_else(|| state.steps.last()?.screening_basis.as_ref());
    unit.thermo
        .as_ref()
        .filter(|t| basis.is_none() || t.basis.as_ref() == basis)
}

fn standard_state_label(basis: &ThermoBasis) -> String {
    match basis.concentration_molar {
        Some(c) => format!("standard_state=molar standard_concentration_m={c}"),
        None => "standard_state=gas standard_pressure_atm=1".to_string(),
    }
}

// Older RCs recorded the basis on individual frequency results only. Rebuild
// from the terms of the recorded expression, even after job.toml changed.
fn ensemble_basis<'a>(
    state: &'a JobState,
    record: &'a super::state::FinalRecord,
) -> Result<&'a ThermoBasis> {
    if let Some(basis) = &record.thermo_basis {
        return Ok(basis);
    }
    let unavailable = || {
        SayukiError::new("the final free energy has no verifiable common standard state; restore the frequency logs and run `sayukiclus go` to recompute it")
    };
    let terms = super::spec::parse_energy_expression(&record.expression)?;
    let mut common = None;
    for term in terms
        .iter()
        .filter(|term| term.quantity.needs_frequencies())
    {
        let step = state.step(&term.step).ok_or_else(unavailable)?;
        for entry in &record.entries {
            let basis = step
                .results
                .get(&entry.id)
                .and_then(|unit| unit.thermo.as_ref())
                .and_then(|thermo| thermo.basis.as_ref())
                .ok_or_else(unavailable)?;
            if basis.temperature != record.temperature || common.is_some_and(|prior| prior != basis)
            {
                return Err(unavailable());
            }
            common = Some(basis);
        }
    }
    common.ok_or_else(unavailable)
}

// The comment keys `id=`, `E=`/`G=`, `dE_kcal=`/`dG_kcal=`, `population=`, and
// `rank=` are part of the 1.x contract: `isostat --energy-key G` reads this file
// back, and scripts read the IDs. A free energy carries the temperature it and the
// populations were computed at as `T=`, which `isostat` and `thermo ensemble` take
// as their Boltzmann temperature, so reading the file back gives the same
// populations (issue #41).
fn write_ensemble(
    job: &Job,
    state: &JobState,
    rows: &[Row],
    key: &str,
    out: &mut Output<'_>,
) -> Result<()> {
    let conditions = match state.final_result.as_ref().filter(|r| r.free_energy) {
        Some(record) => format!(
            " {} T={:.2}",
            standard_state_label(ensemble_basis(state, record)?),
            record.temperature
        ),
        None => String::new(),
    };
    let frames = rows
        .iter()
        .enumerate()
        .map(|(rank, row)| {
            let energy = row.energy_hartree.unwrap_or(f64::NAN);
            let mut comment = format!(
                "id={} {key}={energy:.10} d{key}_kcal={:.3} population={:.4} rank={}",
                row.id,
                row.relative_kcal.unwrap_or(f64::NAN),
                row.population.unwrap_or(f64::NAN),
                rank + 1
            );
            comment.push_str(&conditions);
            frame(
                job,
                state.latest_atoms(&row.id).unwrap_or_default().to_vec(),
                comment,
                Some((energy, key)),
            )
        })
        .collect::<Vec<_>>();
    write_frames(job, ENSEMBLE_FILE, &frames, out)
}

// One file per final structure, named so the folder sorts by rank and the name
// says the structure and its energy: `01_c017_dG0.00.gjf`. The `.gjf` is for
// GaussView to open; its route is a bare `#`, so it says nothing about a method
// that was not run.
fn write_structures(
    job: &Job,
    state: &JobState,
    rows: &[Row],
    key: &str,
    out: &mut Output<'_>,
) -> Result<()> {
    let settings = job.spec.results;
    let width = rank_width(rows.len());
    for (index, row) in rows.iter().enumerate() {
        let atoms = state.latest_atoms(&row.id).unwrap_or_default();
        check_atom_order(job, atoms, &format!("structure {}", row.id))?;
        let relative = row.relative_kcal.unwrap_or(f64::NAN);
        let base = format!(
            "structures/{:0width$}_{}_d{key}{relative:.2}",
            index + 1,
            row.id
        );
        let title = format!(
            "{} rank {} d{key} {relative:.2} kcal/mol {key} {:.10} Hartree",
            row.id,
            index + 1,
            row.energy_hartree.unwrap_or(f64::NAN)
        );
        if settings.gjf {
            let mut text = format!("#\n\n{title}\n\n{} {}\n", job.charge, job.multiplicity);
            text.push_str(&coordinate_lines(atoms));
            text.push('\n');
            out.write(&format!("{base}.gjf"), text.as_bytes())?;
        }
        if settings.xyz {
            let mut text = format!(
                "{}\n{} {} {title}\n",
                atoms.len(),
                job.charge,
                job.multiplicity
            );
            text.push_str(&coordinate_lines(atoms));
            out.write(&format!("{base}.xyz"), text.as_bytes())?;
        }
    }
    Ok(())
}

fn rank_width(count: usize) -> usize {
    count.to_string().len().max(2)
}

fn coordinate_lines(atoms: &[Atom]) -> String {
    atoms
        .iter()
        .map(|atom| {
            format!(
                "{:<2} {:>14.8} {:>14.8} {:>14.8}\n",
                atom.symbol, atom.x, atom.y, atom.z
            )
        })
        .collect()
}

// What each step kept, lowest first, as the next step received it. The energy is
// the step's own electronic energy, the one its selection ranked by.
fn write_steps(job: &Job, state: &JobState, out: &mut Output<'_>) -> Result<()> {
    for (index, record) in state.steps.iter().enumerate() {
        if record.kept.is_empty() {
            continue;
        }
        // A G or union window orders by G. The first kept ID need not have
        // the lowest electronic energy, which is the reference for dE_kcal.
        let lowest = record
            .kept
            .iter()
            .filter_map(|id| record.results.get(id)?.energy_hartree)
            .min_by(f64::total_cmp);
        let frames = record
            .kept
            .iter()
            .filter_map(|id| {
                let unit = record.results.get(id)?;
                let atoms = unit.atoms.clone()?;
                let mut comment = format!("id={id} step={}", record.name);
                if let Some(energy) = unit.energy_hartree {
                    comment.push_str(&format!(" E={energy:.10}"));
                    if let Some(lowest) = lowest {
                        comment.push_str(&format!(
                            " dE_kcal={:.3}",
                            super::keep::relative_kcal(energy, lowest)
                        ));
                    }
                }
                if let Some((thermo, basis)) = reported_thermo(state, unit)
                    .and_then(|thermo| Some((thermo, thermo.basis.as_ref()?)))
                {
                    comment.push_str(&format!(
                        " G={:.10} {} T={:.2}",
                        thermo.g,
                        standard_state_label(basis),
                        thermo.temperature
                    ));
                }
                Some(frame(
                    job,
                    atoms,
                    comment,
                    unit.energy_hartree.map(|energy| (energy, "E")),
                ))
            })
            .collect::<Vec<_>>();
        write_frames(
            job,
            &format!("steps/{}-{}.xyz", index + 1, record.name),
            &frames,
            out,
        )?;
    }
    Ok(())
}

// Structures the gate held and no person has settled, in every step: a sampling
// step's failed calculation and its suspicious conformers, and each held
// calculation of the other steps. The geometry is the last one the step left, or
// the one the step started from when it left none, and the comment says which;
// neither is ever passed on. Each held calculation's log is copied beside it, with
// its optimization path where there is one.
fn write_held(job: &Job, state: &JobState, out: &mut Output<'_>) -> Result<()> {
    let mut frames = Vec::new();
    for (index, record) in state.steps.iter().enumerate() {
        let Some(step) = job.spec.steps.get(index) else {
            continue;
        };
        for (id, unit) in records(record).filter(|(_, unit)| unit.is_held()) {
            let (atoms, geometry) = match &unit.atoms {
                Some(atoms) => (atoms.clone(), "last"),
                None => (
                    state.atoms_before(index, id).unwrap_or_default().to_vec(),
                    "step-input",
                ),
            };
            let reason = unit.reasons.join("; ").replace('"', "'");
            frames.push(frame(
                job,
                atoms,
                format!(
                    "id={id} step={} state={} geometry={geometry} reason=\"{reason}\"",
                    record.name,
                    unit.state.name()
                ),
                None,
            ));
            if record.units.contains_key(id) {
                let workdir = job.dir.join(&unit.workdir);
                out.copy(
                    &workdir.join(LOG_FILE),
                    &format!("held/{id}_{}.log", record.name),
                )?;
                write_trajectory(job, step, id, &workdir, out)?;
            }
        }
    }
    if frames.is_empty() {
        return Ok(());
    }
    write_frames(job, &format!("held/{HELD_FILE}"), &frames, out)
}

fn write_trajectory(
    job: &Job,
    step: &Step,
    id: &str,
    workdir: &Path,
    out: &mut Output<'_>,
) -> Result<()> {
    if !matches!(step.task, Task::Opt | Task::Optfreq) {
        return Ok(());
    }
    let name = format!("held/{id}_{}_trj.xyz", step.name);
    match step.program {
        Program::Orca => out.copy(&workdir.join(ORCA_TRAJECTORY), &name),
        Program::Xtb => out.copy(&workdir.join(XTB_TRAJECTORY), &name),
        Program::Gaussian => {
            let log = fs::read_to_string(workdir.join(LOG_FILE)).unwrap_or_default();
            let path = gaussian_geometries(&log);
            if path.is_empty() {
                return Ok(());
            }
            let total = path.len();
            let frames = path
                .into_iter()
                .enumerate()
                .map(|(index, atoms)| {
                    frame(
                        job,
                        atoms,
                        format!("id={id} step={} geometry={}/{total}", step.name, index + 1),
                        None,
                    )
                })
                .collect::<Vec<_>>();
            write_frames(job, &name, &frames, out)
        }
        Program::Crest => Ok(()),
    }
}

// The program outputs of the lowest final structures, one per calculation step,
// for the frequencies and the supporting information.
fn write_logs(job: &Job, state: &JobState, rows: &[Row], out: &mut Output<'_>) -> Result<()> {
    let width = rank_width(rows.len());
    for (index, row) in rows.iter().take(LOG_COUNT).enumerate() {
        for step in job
            .spec
            .steps
            .iter()
            .filter(|step| step.task != Task::Sample)
        {
            let Some(unit) = state
                .step(&step.name)
                .and_then(|record| record.results.get(&row.id))
            else {
                continue;
            };
            if unit.thermo.is_none() || reported_thermo(state, unit).is_some() {
                out.copy(
                    &job.dir.join(&unit.workdir).join(LOG_FILE),
                    &format!("logs/{:0width$}_{}_{}.log", index + 1, row.id, step.name),
                )?;
            }
        }
    }
    Ok(())
}

// A plain account of how the results were made, in the order a methods section
// would give it: the structure, each step's program, method, and selection, the
// final energy, what each step produced, and every decision made by hand.
fn write_methods(job: &Job, state: &JobState, out: &mut Output<'_>) -> Result<()> {
    out.write(METHODS_FILE, methods_text(job, state).as_bytes())
}

// The methods file and the report's step table describe the same decision.
// Use the plan only for an unstarted step. A legacy state with no saved rule
// cannot tell us which rule was used.
fn step_keep<'a>(state: &'a JobState, index: usize, step: &'a Step) -> Option<(&'a str, String)> {
    let (rules, temperature) = match state.steps.get(index) {
        Some(record) if !record.results.is_empty() || record.is_complete() => {
            (record.kept_with.as_ref()?, record.kept_at)
        }
        _ => (&step.keep, None),
    };
    Some((&rules.name, keep_words(rules, temperature)))
}

fn methods_text(job: &Job, state: &JobState) -> String {
    let spec = &job.spec;
    let mut lines = vec![
        format!(
            "SayukiClus {}: methods of job {}",
            env!("CARGO_PKG_VERSION"),
            job.name
        ),
        String::new(),
        format!(
            "Structure: {}, {} atoms, charge {}, multiplicity {}",
            spec.structure,
            job.structures.first().map_or(0, |frame| frame.atoms.len()),
            job.charge,
            job.multiplicity
        ),
        format!(
            "Solvent: {}",
            spec.solvent
                .map_or("none (gas phase)".to_string(), |solvent| format!(
                    "{}, implicit",
                    solvent.name
                ))
        ),
        format!(
            "Route: {}; advance: {}",
            preset_name(spec.preset),
            advance_words(spec.advance)
        ),
        String::new(),
        "Steps".to_string(),
    ];
    for (index, step) in spec.steps.iter().enumerate() {
        let selection = match step_keep(state, index, step) {
            Some((name, words)) => format!("Keep \"{name}\": {words}"),
            None => "Keep rule not recorded".to_string(),
        };
        lines.push(format!(
            "{}. {}: {}, {}, {}. {selection}.",
            index + 1,
            step.name,
            step.program.label(),
            task_words(step.task),
            step_methods(job, state, index, step),
        ));
    }
    // The final energy and the thermochemistry are described as the state holds
    // them, which is what summary.csv and ensemble.xyz show: a `[final] energy` or
    // `[thermo]` edited since only applies at the next `go` (`reselect`), and
    // `status` says it is waiting.
    let expression = state
        .final_result
        .as_ref()
        .map_or(spec.final_energy.expression.as_str(), |record| {
            record.expression.as_str()
        });
    let final_keep = match &state.final_result {
        Some(record) => record.keep.as_ref(),
        None => Some(&spec.final_energy.keep),
    };
    let thermo = state
        .final_result
        .as_ref()
        .and_then(|r| r.thermo_basis.clone())
        .or_else(|| {
            state
                .steps
                .iter()
                .flat_map(|step| step.results.values())
                .find_map(|unit| unit.thermo.as_ref()?.basis.clone())
        })
        .unwrap_or_else(|| thermo_basis(job));
    lines.push(String::new());
    let selection = match final_keep {
        Some(keep) => format!("kept with \"{}\": {}", keep.name, keep_words(keep, None)),
        None => "keep rule not recorded".to_string(),
    };
    lines.push(format!(
        "Final energy: {} = {expression}, {selection}.",
        final_key(job, state)
    ));
    if spec.steps.iter().any(|step| has_frequencies(step.task)) {
        lines.push(format!(
            "Thermochemistry at {:.2} K: {}, frequencies scaled by {}, {}.",
            thermo.temperature,
            if thermo.model == "rrho" {
                "RRHO".to_string()
            } else {
                format!(
                    "quasi-RRHO (entropy interpolated below {:.0} cm-1)",
                    thermo.qrrho_cutoff
                )
            },
            thermo.freq_scale,
            match thermo.concentration_molar {
                Some(molar) => format!("standard state {molar} mol/L"),
                None => "standard state 1 atm".to_string(),
            }
        ));
    }
    lines.push(String::new());
    lines.push("Outcome".to_string());
    for (index, record) in state.steps.iter().enumerate() {
        let Some(step) = spec.steps.get(index) else {
            continue;
        };
        lines.push(format!(
            "{}. {}",
            index + 1,
            step_line(record, step.program, step.task)
        ));
    }
    match &state.final_result {
        Some(record) => lines.push(format!(
            "Final: {} structure{}",
            record.entries.len(),
            if record.entries.len() == 1 { "" } else { "s" }
        )),
        None => lines.push("Final: the route has not finished".to_string()),
    }
    let decided = state.steps.iter().flat_map(settled).collect::<Vec<_>>();
    if !decided.is_empty() {
        lines.push(String::new());
        lines.push("Decided by hand".to_string());
        lines.extend(decided.into_iter().map(|line| line.trim().to_string()));
    }
    lines.push(String::new());
    lines.join("\n")
}

fn advance_words(advance: Advance) -> &'static str {
    match advance {
        Advance::Review => "review after every step",
        Advance::Auto => "automatic",
    }
}

// `report.html`: the state arranged for one page. Every number is one this folder
// already holds, ranked as `summary.csv` ranks it; this function only gathers
// them, with each structure's files for links. The pictures are the geometries the
// other files hold: an entry's latest geometry, a held structure's as `held.xyz`
// has it, marked with the bonds it formed or broke against the geometry its step
// started from. Pictures stop at `MAX_EMBEDDED_ATOMS`, entries by rank first, and
// the page names how many went without.
fn write_report(
    job: &Job,
    state: &JobState,
    rows: &[Row],
    key: &str,
    out: &mut Output<'_>,
) -> Result<()> {
    let spec = &job.spec;
    let rules = &spec.checks.bonds;
    let first = job
        .structures
        .first()
        .map(|frame| frame.atoms.as_slice())
        .unwrap_or_default();
    let mut pictures = Pictures::default();
    let width = rank_width(rows.len());
    let frequency_step = spec
        .steps
        .iter()
        .rev()
        .find(|step| has_frequencies(step.task));
    let unit = |step: &Step, id: &str| {
        state
            .step(&step.name)
            .and_then(|record| record.results.get(id))
    };
    let ensemble = rows
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let prefixes = [
                format!("structures/{:0width$}_{}_", index + 1, row.id),
                format!("logs/{:0width$}_{}_", index + 1, row.id),
            ];
            ReportEntry {
                rank: index + 1,
                id: row.id.clone(),
                relative_kcal: row.relative_kcal,
                population: row.population,
                energy_hartree: row.energy_hartree,
                step_energies: spec
                    .steps
                    .iter()
                    .map(|step| unit(step, &row.id).and_then(|unit| unit.energy_hartree))
                    .collect(),
                imaginary_cm: frequency_step
                    .and_then(|step| unit(step, &row.id))
                    .map(|unit| unit.imaginary_cm.clone())
                    .unwrap_or_default(),
                picture: state
                    .latest_atoms(&row.id)
                    .and_then(|atoms| pictures.plain(&row.id, atoms, rules)),
                files: files_starting(&out.files, &prefixes),
            }
        })
        .collect();
    let mut held = Vec::new();
    let mut decided = Vec::new();
    for (index, record) in state.steps.iter().enumerate() {
        for (id, unit) in records(record) {
            if let Some((decision, reason)) = match (&unit.dropped, &unit.accepted) {
                (Some(why), _) => Some(("dropped", why)),
                (None, Some(why)) => Some(("accepted", why)),
                (None, None) => None,
            } {
                decided.push(ReportDecision {
                    step: record.name.clone(),
                    id: id.clone(),
                    decision: decision.to_string(),
                    reason: reason.clone(),
                });
            }
            if !unit.is_held() {
                continue;
            }
            let before = state.atoms_before(index, id);
            let reference = gate_reference(state, index, record, id);
            let (picture, geometry) = match &unit.atoms {
                Some(atoms) => (pictures.add(atoms, rules, reference), "last"),
                None => (
                    before.and_then(|atoms| pictures.add(atoms, rules, None)),
                    "step-input",
                ),
            };
            // The geometry the gate compared it with, drawn underneath. Only a
            // structure shown at its own last geometry has one: shown at its step's
            // input, the two would be the same. It does not count as a structure
            // left without a picture when it does not fit.
            let overlay = match (picture, &unit.atoms, reference) {
                (Some(_), Some(atoms), Some(reference)) => {
                    ReportStructure::overlay(reference, atoms, rules)
                        .and_then(|(overlay, rmsd)| Some((pictures.fit(overlay)?, rmsd)))
                }
                _ => None,
            };
            let prefix = format!("held/{id}_{}", record.name);
            held.push(ReportHeld {
                id: id.clone(),
                step: record.name.clone(),
                state: unit.state.name().to_string(),
                reasons: unit.reasons.clone(),
                checks: unit
                    .checks
                    .iter()
                    .map(|check| check_word(*check).to_string())
                    .collect(),
                imaginary_cm: unit.imaginary_cm.clone(),
                geometry: geometry.to_string(),
                picture,
                overlay: overlay.map(|(index, _)| index),
                overlay_rmsd: overlay.map(|(_, rmsd)| rmsd),
                files: files_starting(
                    &out.files,
                    &[format!("{prefix}.log"), format!("{prefix}_trj.xyz")],
                ),
            });
        }
    }
    let steps = spec
        .steps
        .iter()
        .enumerate()
        .map(|(index, step)| ReportStep {
            name: step.name.clone(),
            program: step.program.label().to_string(),
            task: task_words(step.task).to_string(),
            method: step_methods(job, state, index, step),
            keep: step_keep(state, index, step)
                .map(|(_, words)| words)
                .unwrap_or_else(|| "keep rule not recorded".to_string()),
            outcome: state.steps.get(index).map(|record| {
                let mut outcome = format!(
                    "{}; kept {}",
                    result_counts(record, step.task),
                    record.kept.len()
                );
                if record.running.is_some() {
                    outcome.push_str("; a batch was running");
                } else if !record.waiting.is_empty() {
                    outcome.push_str(&format!("; {} wait for the pilot", record.waiting.len()));
                }
                outcome
            }),
        })
        .collect();
    let next = match state.steps.last() {
        Some(record) if record.running.is_some() => format!(
            "Step {} was running when this page was written; `sayukiclus status` shows how far it has got.",
            record.name
        ),
        _ => next_action(job, state, &Activity::Idle),
    };
    let selection = report_selection(job, state, rules, &mut pictures);
    let report = JobReport {
        version: env!("CARGO_PKG_VERSION").to_string(),
        job: job.name.clone(),
        structure: spec.structure.clone(),
        formula: formula(first),
        charge: job.charge,
        multiplicity: job.multiplicity,
        solvent: spec.solvent.map(|solvent| solvent.name.to_string()),
        route: preset_name(spec.preset).to_string(),
        advance: advance_words(spec.advance).to_string(),
        energy_key: key.to_string(),
        steps_run: state.steps.len(),
        finished: state.final_result.is_some(),
        next,
        steps,
        ensemble,
        energy_steps: spec.steps.iter().map(|step| step.name.clone()).collect(),
        held,
        decided,
        methods: methods_text(job, state),
        files: out.files.clone(),
        symbols: symbols(first),
        structures: pictures.structures,
        structures_left_out: pictures.left_out,
        coordinate_scale: COORDINATE_SCALE,
        selection,
    };
    out.write(REPORT_FILE, job_report_html(&report).as_bytes())
}

// What the page may select again, with the candidates `go` would select among if
// `keep` changed (`executor::reselect`): the final ensemble's sums once the job
// has finished; before that the latest step's passing structures, while its
// batches are all wrapped up and no later step has taken them. A running or
// waiting step offers nothing, since its selection is not made yet.
//
// The page starts from the rule that made the current selection, as the state
// recorded it, so its first answer matches what the job kept; a job.toml changed
// since then shows as a difference until the next `go`. Candidates reuse the
// entries' pictures: an ID's picture is its latest geometry, which is what both
// selections read.
fn report_selection(
    job: &Job,
    state: &JobState,
    rules: &BondRules,
    pictures: &mut Pictures,
) -> Option<ReportSelection> {
    let (target, keep, free_energy, temperature, kept, sums) = match &state.final_result {
        Some(record) => {
            // Include candidates dropped by the *recorded* final rule, so the
            // page can try a wider window. Edits apply only on the next go.
            let terms = super::spec::parse_energy_expression(&record.expression).ok()?;
            let basis = if terms.iter().any(|term| term.quantity.needs_frequencies()) {
                Some(ensemble_basis(state, record).ok()?)
            } else {
                None
            };
            (
                "final".to_string(),
                record.keep.as_ref()?,
                record.free_energy,
                record.temperature,
                record
                    .entries
                    .iter()
                    .map(|entry| entry.id.clone())
                    .collect(),
                final_sums(state, &terms, basis).0,
            )
        }
        None => {
            let record = state.steps.last().filter(|record| record.is_complete())?;
            let step = job.spec.steps.get(state.steps.len() - 1)?;
            let sums = record
                .results
                .iter()
                .filter(|(_, unit)| unit.passes() && unit.atoms.is_some())
                .filter_map(|(id, unit)| Some((id.clone(), unit.energy_hartree?)))
                .collect();
            (
                step.name.clone(),
                record.kept_with.as_ref()?,
                false,
                record.kept_at?,
                record.kept.clone(),
                sums,
            )
        }
    };
    if sums.is_empty() {
        return None;
    }
    // Only an intermediate frequency step can switch between E and G. For
    // legacy E selections recover its basis from the saved frequency records.
    let step = state.steps.last()?;
    let basis = step.screening_basis.as_ref().or_else(|| {
        step.results.values().find_map(|unit| {
            unit.thermo
                .as_ref()?
                .basis
                .as_ref()
                .filter(|b| b.temperature == temperature)
        })
    });
    let mut left_out = 0;
    let candidates = sums
        .into_iter()
        .filter_map(|(id, energy_hartree)| {
            let picture = state
                .latest_atoms(&id)
                .and_then(|atoms| pictures.cached(&id, atoms, rules));
            if picture.is_none() {
                left_out += 1;
            }
            Some(SelectionCandidate {
                gibbs_hartree: basis.and_then(|b| {
                    let t = step.results.get(&id)?.thermo.as_ref()?;
                    (t.basis.as_ref() == Some(b)).then_some(t.g)
                }),
                id,
                energy_hartree,
                picture: picture?,
            })
        })
        .collect();
    Some(ReportSelection {
        frequency_step: state.final_result.is_none()
            && job
                .spec
                .steps
                .get(state.steps.len().checked_sub(1)?)
                .is_some_and(|s| s.task.has_frequencies()),
        protect_stereo: !job.spec.checks.protected_centers.is_empty(),
        target,
        keep: keep.table(),
        presets: keep_presets(),
        free_energy,
        temperature,
        candidates,
        kept,
        left_out,
    })
}

// The geometry the gate compared a structure with: what the step started it
// from, or, for a conformer a sampling step made, the structure it was sampled
// from. A conformer's own record holds its sampled geometry, which would show no
// change at all.
fn gate_reference<'a>(
    state: &'a JobState,
    index: usize,
    record: &StepRecord,
    id: &str,
) -> Option<&'a [Atom]> {
    let parent = state
        .structures
        .get(id)
        .and_then(|structure| structure.parent.as_deref())
        .filter(|_| !record.units.contains_key(id));
    state.atoms_before(index, parent.unwrap_or(id))
}

/// The pictures of one report, within `MAX_EMBEDDED_ATOMS`. `left_out` counts the
/// shown structures that went without one; a ghost underneath or a candidate of
/// the selection that does not fit is accounted for where it is used.
#[derive(Default)]
struct Pictures {
    structures: Vec<ReportStructure>,
    atoms: usize,
    left_out: usize,
    /// Pictures of an ID's latest geometry with no bonds marked, which an entry
    /// and a candidate of the selection share.
    latest: HashMap<String, usize>,
}

impl Pictures {
    fn add(
        &mut self,
        atoms: &[Atom],
        rules: &BondRules,
        reference: Option<&[Atom]>,
    ) -> Option<usize> {
        let picture = self.fit(ReportStructure::new(atoms, rules, reference));
        if picture.is_none() {
            self.left_out += 1;
        }
        picture
    }

    /// `atoms`, the latest geometry of `id`, counted in `left_out` when it does not
    /// fit.
    fn plain(&mut self, id: &str, atoms: &[Atom], rules: &BondRules) -> Option<usize> {
        let picture = self.cached(id, atoms, rules);
        if picture.is_none() {
            self.left_out += 1;
        }
        picture
    }

    fn cached(&mut self, id: &str, atoms: &[Atom], rules: &BondRules) -> Option<usize> {
        if let Some(&index) = self.latest.get(id) {
            return Some(index);
        }
        let index = self.fit(ReportStructure::new(atoms, rules, None))?;
        self.latest.insert(id.to_string(), index);
        Some(index)
    }

    fn fit(&mut self, picture: ReportStructure) -> Option<usize> {
        let atoms = atoms_in(&picture);
        if self.atoms + atoms > MAX_EMBEDDED_ATOMS {
            return None;
        }
        self.atoms += atoms;
        self.structures.push(picture);
        Some(self.structures.len() - 1)
    }
}

fn files_starting(files: &[String], prefixes: &[String]) -> Vec<String> {
    files
        .iter()
        .filter(|file| {
            prefixes
                .iter()
                .any(|prefix| file.starts_with(prefix.as_str()))
        })
        .cloned()
        .collect()
}

fn task_words(task: Task) -> &'static str {
    match task {
        Task::Sample => "conformer search",
        Task::Opt => "optimization",
        Task::Freq => "frequencies",
        Task::Optfreq => "optimization and frequencies",
        Task::Sp => "single point",
    }
}

// The methods a step's calculations ran with, from what each recorded when its
// inputs were written, so a method changed in job.toml later, for a retry or the
// rest of a pilot, never rewrites what earlier results were computed with. One
// method reads as it is; several name the structures each one made, and a retried
// structure its attempt. A step that has not run yet shows job.toml's method.
fn step_methods(job: &Job, state: &JobState, index: usize, step: &Step) -> String {
    let current = || match step_method(job, step) {
        Ok(method) => method_description(job, step, &method),
        Err(error) => format!("method not readable: {error}"),
    };
    let Some(record) = state
        .steps
        .get(index)
        .filter(|record| !record.units.is_empty())
    else {
        return current();
    };
    let mut methods: Vec<(String, Vec<String>)> = Vec::new();
    for (id, unit) in &record.units {
        let words = recorded_words(job, step.program, unit)
            .unwrap_or_else(|| format!("{} (as job.toml says now; not recorded)", current()));
        let label = if unit.attempts > 1 {
            format!("{id} (attempt {})", unit.attempts)
        } else {
            id.clone()
        };
        match methods.iter_mut().find(|(known, _)| *known == words) {
            Some((_, ids)) => ids.push(label),
            None => methods.push((words, vec![label])),
        }
    }
    if methods.len() == 1 {
        return methods.remove(0).0;
    }
    methods
        .into_iter()
        .map(|(words, ids)| format!("{words} for {}", ids.join(", ")))
        .collect::<Vec<_>>()
        .join("; ")
}

pub(super) fn retained_details(workdir: &Path, program: Program) -> Option<String> {
    let name = match program {
        Program::Gaussian => "input.gjf",
        Program::Orca => "input.inp",
        _ => return None,
    };
    fs::read_to_string(workdir.join(name))
        .ok()
        .map(|input| input_details(program, &input))
}

fn with_details(words: String, details: &str) -> String {
    if details.is_empty() {
        words
    } else {
        format!("{words} [{}]", details.replace('\n', " | "))
    }
}

pub(super) fn recorded_words(job: &Job, program: Program, unit: &UnitRecord) -> Option<String> {
    let workdir = job.dir.join(&unit.workdir);
    let words = unit
        .method
        .clone()
        .or_else(|| retained_method(&workdir, program))?;
    if !matches!(program, Program::Gaussian | Program::Orca) {
        return Some(words);
    }
    let details = unit
        .input_details
        .clone()
        .or_else(|| retained_details(&workdir, program));
    Some(with_details(
        words,
        details.as_deref().unwrap_or("original input unavailable"),
    ))
}

// The method of a calculation from before methods were recorded (1.0.0-beta.1),
// read from the input it kept: a Gaussian route or ORCA's `!` lines. xTB and CREST
// keep theirs only in a command line full of job settings, so they have none here.
fn retained_method(workdir: &Path, program: Program) -> Option<String> {
    let keywords = match program {
        Program::Gaussian => gaussian_route(&fs::read_to_string(workdir.join("input.gjf")).ok()?)?,
        Program::Orca => fs::read_to_string(workdir.join("input.inp"))
            .ok()?
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with('!'))
            .collect::<Vec<_>>()
            .join(" "),
        Program::Xtb | Program::Crest => return None,
    };
    (!keywords.trim().is_empty()).then_some(keywords)
}

/// The method as the program was given it: the route of a Gaussian input, the `!`
/// lines of an ORCA input, or the level of xTB and CREST, together with any
/// additional method blocks. The pilot compares this description against the
/// headline saved at preparation and the settings collected from the input.
pub(super) fn method_description(job: &Job, step: &Step, method: &Method) -> String {
    let (words, details) = method_parts(job, step, method);
    with_details(words, &details)
}

pub(super) fn method_parts(job: &Job, step: &Step, method: &Method) -> (String, String) {
    let (text, origin) = match method.clone() {
        Method::Level(level) if step.options.is_empty() => {
            return (format!("level {level}"), String::new())
        }
        Method::Level(level) => {
            return (
                format!("level {level}, options {}", step.options.join(" ")),
                String::new(),
            )
        }
        Method::Template { text, origin } => (text, origin),
    };
    let atoms = job
        .structures
        .first()
        .map(|frame| frame.atoms.as_slice())
        .unwrap_or_default();
    let fill = Fill {
        charge: job.charge,
        multiplicity: job.multiplicity,
        atoms,
        solvent: job.spec.solvent,
        cores: 1,
        memory_gb: 1,
        title: &job.name,
    };
    let filled = render(step.program, &text, &fill).unwrap_or(text);
    let keywords = if step.program == Program::Gaussian {
        gaussian_route(&filled).unwrap_or_default()
    } else {
        filled
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with('!'))
            .collect::<Vec<_>>()
            .join(" ")
    };
    // Where the method came from, unless the keywords already say it: a template
    // file, a site method, the uploaded input, or the built-in method.
    let source = if origin.starts_with("built-in") {
        Some("built-in".to_string())
    } else if keywords.contains(origin.as_str()) {
        None
    } else {
        Some(format!("from {origin}"))
    };
    let description = match (keywords.is_empty(), source) {
        (true, _) => format!("method {origin}"),
        (false, Some(source)) => format!("{keywords} ({source})"),
        (false, None) => keywords,
    };
    (description, input_details(step.program, &filled))
}

fn keep_words(rules: &KeepRules, temperature: Option<f64>) -> String {
    let mut words = Vec::new();
    if rules.quantity != sayuki_core::keep::Screening::E {
        // Final populations may later be recomputed at another temperature.
        let at = temperature
            .map(|t| format!(" at {t} K"))
            .unwrap_or_default();
        words.push(format!("screening by {}{at}", rules.quantity.label()));
    }
    if let Some(window) = rules.energy_window {
        words.push(format!("energy window {window} kcal/mol"));
    }
    if rules.dedup {
        let mut dedup = "duplicates removed".to_string();
        if let Some(rmsd) = rules.rmsd {
            dedup.push_str(&format!(" at RMSD {rmsd} Å"));
        }
        if let Some(threshold) = rules.energy_threshold {
            dedup.push_str(&format!(" within {threshold} kcal/mol"));
        }
        words.push(dedup);
    }
    if let Some(population) = rules.population {
        words.push(format!("cumulative population {population}"));
    }
    if let Some(count) = rules.max_structures {
        words.push(format!(
            "at most {count} structure{}",
            if count == 1 { "" } else { "s" }
        ));
    }
    if words.is_empty() {
        "every structure that passed".to_string()
    } else {
        words.join(", ")
    }
}

// Every comment starts with the job's charge and multiplicity, the form XYZ
// readers take them from, so a file from `results/` that starts a new job, or goes
// to `thermo` or a program, keeps the electrons the structures were computed
// with (issue #46).
fn frame(job: &Job, atoms: Vec<Atom>, comment: String, energy: Option<(f64, &str)>) -> Frame {
    Frame {
        atoms,
        comment: format!("{} {} {comment}", job.charge, job.multiplicity),
        source_index: 0,
        energy_hartree: energy.map(|(value, _)| value),
        energy_key: energy.map(|(_, key)| key.to_string()),
        charge: Some(job.charge),
        multiplicity: Some(job.multiplicity),
        metadata: Default::default(),
    }
}

// Every frame of a multi-frame file has the job's atoms in the job's order, which
// VMD needs to read the file as one trajectory. SayukiClus never reorders atoms,
// so a difference here is a bug, and the file is refused rather than written.
fn write_frames(job: &Job, name: &str, frames: &[Frame], out: &mut Output<'_>) -> Result<()> {
    for (index, frame) in frames.iter().enumerate() {
        check_atom_order(job, &frame.atoms, &format!("frame {} of {name}", index + 1))?;
    }
    let frames = frames
        .iter()
        .map(|frame| (frame.clone(), Some(frame.comment.clone())))
        .collect::<Vec<_>>();
    out.write(name, xyz_text(&frames)?.as_bytes())
}

fn check_atom_order(job: &Job, atoms: &[Atom], what: &str) -> Result<()> {
    let Some(reference) = job.structures.first() else {
        return Ok(());
    };
    let same = atoms.len() == reference.atoms.len()
        && atoms
            .iter()
            .zip(&reference.atoms)
            .all(|(atom, expected)| atom.symbol.eq_ignore_ascii_case(&expected.symbol));
    if same {
        Ok(())
    } else {
        Err(SayukiError::new(format!(
            "{what} does not have the atoms of {} in their order, so results/ was not written",
            job.spec.structure
        )))
    }
}
