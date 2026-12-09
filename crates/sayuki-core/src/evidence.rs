//! Convergence evidence read from a program's own output (docs/v1-overhaul.zh.md,
//! section 7.1).
//!
//! This module owns what a log says: whether the program ended normally, whether an
//! optimization and the last SCF converged, the final energy, the frequencies,
//! `<S²>`, the wavefunction stability result, and the final geometry where the log
//! prints it. `Evidence::verdict` turns that into one of three outcomes for the
//! step that ran. It does not decide whether a converged structure is suspicious;
//! `gate` does that with the structure in hand, and it does not run programs or find
//! their files; the engine's program adapters do that and pass the text in.
//!
//! The rule the whole module serves: a structure is finished only on positive
//! evidence, the program's own line saying so. A clean exit, an energy, or a result
//! file is not evidence: xTB and ORCA leave both behind after an optimization that
//! ran out of cycles. Output this module does not recognize therefore gives
//! `Unconverged`, never `Converged`. Every marker below was checked against real
//! logs: xTB 6.7.1, ORCA 6.1.1, Gaussian 16 A.03, B.01, C.01, and C.02, and the
//! CREST 3 source (`src/sigterm.f90`, `src/eval_timer.f90`). When a version words a
//! marker differently, add its line here with a fixture, never a looser match.

use crate::coordinates::atomic_number_symbol;
use crate::diagnose::{diagnose, orca_ignored_xtb_option};
use crate::thermo::{
    gaussian_electronic_energy, gaussian_energy_pattern, last_gaussian_energy,
    parse_gaussian_thermo_log, parse_orca_thermo_log,
};
use crate::xyz::{parse_float, Atom, FLOAT_PATTERN};
use crate::{Result, SayukiError};
use regex::Regex;
use serde::{Deserialize, Serialize};

/// The programs 1.0 supports (decision D5). Serialized names are the ones a user
/// writes in `job.toml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Program {
    Crest,
    Xtb,
    Gaussian,
    Orca,
}

impl Program {
    pub fn name(self) -> &'static str {
        match self {
            Self::Crest => "crest",
            Self::Xtb => "xtb",
            Self::Gaussian => "gaussian",
            Self::Orca => "orca",
        }
    }

    /// The name people see in messages.
    pub fn label(self) -> &'static str {
        match self {
            Self::Crest => "CREST",
            Self::Xtb => "xTB",
            Self::Gaussian => "Gaussian",
            Self::Orca => "ORCA",
        }
    }
}

/// What a step asks of its program. It decides which evidence is required: an
/// optimization needs the program's converged line, a frequency step needs a
/// frequency table. `sample` is CREST's whole conformer search.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Task {
    Sample,
    Opt,
    Freq,
    Optfreq,
    Sp,
}

impl Task {
    pub fn name(self) -> &'static str {
        match self {
            Self::Sample => "sample",
            Self::Opt => "opt",
            Self::Freq => "freq",
            Self::Optfreq => "optfreq",
            Self::Sp => "sp",
        }
    }

    pub fn optimizes(self) -> bool {
        matches!(self, Self::Opt | Self::Optfreq)
    }

    pub fn has_frequencies(self) -> bool {
        matches!(self, Self::Freq | Self::Optfreq)
    }

    /// Whether the step's structure is meant to be a minimum. Every 1.0 route
    /// optimizes minima; a transition-state template is still checked as one, and
    /// its imaginary frequency makes it suspicious for a person to accept.
    pub fn targets_minimum(self) -> bool {
        matches!(self, Self::Opt | Self::Optfreq | Self::Freq)
    }
}

/// How an optimization ended, as its log says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Optimization {
    /// The log shows no optimization.
    #[default]
    NotRun,
    Converged,
    /// The program's own message for running out of cycles.
    OutOfCycles,
    /// An optimization started and the log ends with neither line, as when a job
    /// is killed at its time limit.
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stability {
    Stable,
    Unstable,
}

/// Everything one log says about convergence. Fields the log does not mention
/// stay at their defaults, which never count as evidence.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Evidence {
    /// The program's own normal-termination line is the last termination line.
    pub normal_termination: bool,
    /// The program's own words when it stopped on an error, for the reason shown
    /// to a person. Convergence failures are recorded in the fields below instead.
    pub error: Option<String>,
    /// A known cause from `diagnose`, with what to change, for a log without a
    /// normal termination, or for an ORCA log whose xtb ignored an option and so
    /// ran another method. It makes the calculation failed, not unconverged:
    /// running the same input again in the same environment fails the same way,
    /// so automatic advance must not retry it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<String>,
    /// The backend computed another method. Retrying convergence cannot repair
    /// this failure, even when the same log also reports an iteration limit.
    #[serde(default)]
    pub method_mismatch: bool,
    /// Number of ranked entries in the completed GOAT final ensemble table.
    #[serde(default)]
    pub goat_conformers: Option<usize>,
    pub optimization: Optimization,
    /// The last SCF (or SCC, or coupled-cluster iteration) result in the log.
    pub scf_converged: Option<bool>,
    pub energy_hartree: Option<f64>,
    /// The program marked its final energy as coming from an unconverged
    /// wavefunction, as ORCA does with "(Wavefunction not fully converged!)".
    pub energy_unconverged: bool,
    /// The frequency table of the last frequency calculation, in cm⁻¹, negative
    /// for imaginary modes.
    pub frequencies_cm: Vec<f64>,
    /// The last `<S²>` of an unrestricted wavefunction, before annihilation.
    pub s2: Option<f64>,
    pub stability: Option<Stability>,
}

/// The outcome of one structure in one step, before suspicious checks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Converged,
    /// The program finished or was stopped without evidence of convergence. Its
    /// last geometry may serve as a restart, never as a result.
    Unconverged(String),
    /// The program stopped on an error or left no result.
    Failed(String),
}

impl Verdict {
    /// A converged calculation must supply the geometry its program adapter
    /// expects. The executor and offline log reader use the same final check.
    pub fn require_result_geometry(self, program: Program, present: bool) -> Self {
        if self == Self::Converged && !present {
            Self::Failed(format!("{} left no result geometry", program.label()))
        } else {
            self
        }
    }
}

/// The four states of a structure in a step (section 7.1). The serialized names are
/// part of the 1.x contract (section 11).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StructureState {
    Converged,
    Unconverged,
    Suspicious,
    Failed,
}

impl StructureState {
    pub fn name(self) -> &'static str {
        match self {
            Self::Converged => "converged",
            Self::Unconverged => "unconverged",
            Self::Suspicious => "suspicious",
            Self::Failed => "failed",
        }
    }
}

impl Evidence {
    /// Reads `log` as written by `program` for a step of kind `task`.
    pub fn read(program: Program, task: Task, log: &str) -> Result<Self> {
        let mut evidence = match program {
            Program::Crest => crest_evidence(log),
            Program::Xtb => xtb_evidence(task, log)?,
            Program::Gaussian => gaussian_evidence(log)?,
            Program::Orca => {
                let mut orca = orca_evidence(log)?;
                if task == Task::Sample && orca.normal_termination {
                    orca.goat_conformers = goat_conformers(log);
                }
                orca
            }
        };
        // A line `diagnose` matches can also appear in a run that went on and
        // ended normally, so only a log without that ending is explained. An
        // ORCA run whose xtb ignored an option ends normally with another
        // method's energy, and is explained either way.
        let mismatch = match program {
            Program::Orca => orca_ignored_xtb_option(log),
            _ => None,
        };
        evidence.method_mismatch = mismatch.is_some();
        let found = mismatch.or_else(|| {
            if evidence.normal_termination {
                None
            } else {
                diagnose(program, log)
            }
        });
        evidence.failure = found.map(|found| found.sentence(program));
        Ok(evidence)
    }

    /// A method mismatch invalidates even a converged result. For a calculation
    /// of the requested method, convergence failures precede other errors because
    /// they say what to do next: continue from the last geometry or change the SCF
    /// settings, where an error needs its message read. A known cause (`failure`)
    /// comes before the program's bare error line because it says what to change.
    /// Missing evidence is never a pass: each requirement of the task must be
    /// shown by the log.
    pub fn verdict(&self, program: Program, task: Task) -> Verdict {
        let label = program.label();
        if let Some(reason) = self.failure.as_ref().filter(|_| self.method_mismatch) {
            return Verdict::Failed(reason.clone());
        }
        if self.optimization == Optimization::OutOfCycles {
            return Verdict::Unconverged(format!("{label} optimization ran out of cycles"));
        }
        if self.scf_converged == Some(false) {
            return Verdict::Unconverged(format!("{label} SCF did not converge"));
        }
        if self.energy_unconverged {
            return Verdict::Unconverged(format!(
                "{label} marked its final energy as not fully converged"
            ));
        }
        if let Some(failure) = &self.failure {
            return Verdict::Failed(failure.clone());
        }
        if let Some(error) = &self.error {
            return Verdict::Failed(error.clone());
        }
        if !self.normal_termination {
            return Verdict::Unconverged(format!(
                "{label} printed no normal-termination line; the job may have been stopped"
            ));
        }
        if program == Program::Orca && task == Task::Sample && self.goat_conformers.is_none() {
            return Verdict::Unconverged(
                "ORCA printed no complete GOAT final ensemble table and file announcement"
                    .to_string(),
            );
        }
        if task.optimizes() && self.optimization != Optimization::Converged {
            return Verdict::Unconverged(format!("{label} printed no optimization-converged line"));
        }
        if task.has_frequencies() && self.frequencies_cm.is_empty() {
            return Verdict::Failed(format!(
                "{label} log has no frequency table; does the method template ask for frequencies?"
            ));
        }
        if task != Task::Sample && self.energy_hartree.is_none() {
            return Verdict::Failed(format!("{label} log has no final energy"));
        }
        Verdict::Converged
    }

    /// Imaginary modes of the last frequency table, most negative first.
    pub fn imaginary_frequencies(&self) -> Vec<f64> {
        let mut values = self
            .frequencies_cm
            .iter()
            .copied()
            .filter(|value| *value < 0.0)
            .collect::<Vec<_>>();
        values.sort_by(f64::total_cmp);
        values
    }
}

fn last_float(text: &str, pattern: &str) -> Result<Option<f64>> {
    Ok(Regex::new(pattern)?
        .captures_iter(text)
        .filter_map(|caps| caps.get(1))
        .filter_map(|matched| parse_float(matched.as_str()).ok())
        .last())
}

// CREST 3 ends every run through one of two calls (src/sigterm.f90,
// src/eval_timer.f90), which print
//
//     CREST terminated normally.
//     CREST terminated abnormally.
//
// The conformers themselves are optimized by CREST's own convergence rules and come
// with energies in the ensemble file, which the engine reads.
const CREST_NORMAL: &str = "CREST terminated normally.";
const CREST_ABNORMAL: &str = "CREST terminated abnormally.";

fn crest_evidence(log: &str) -> Evidence {
    let normal = log.rfind(CREST_NORMAL);
    let abnormal = log.rfind(CREST_ABNORMAL);
    let normal_termination = match (normal, abnormal) {
        (Some(normal), Some(abnormal)) => normal > abnormal,
        (Some(_), None) => true,
        _ => false,
    };
    Evidence {
        normal_termination,
        error: (abnormal.is_some() && !normal_termination)
            .then(|| "CREST terminated abnormally".to_string()),
        ..Evidence::default()
    }
}

// xTB 6.7.1. An optimization ends with one of
//
//    *** GEOMETRY OPTIMIZATION CONVERGED AFTER 2 ITERATIONS ***
//    *** FAILED TO CONVERGE GEOMETRY OPTIMIZATION IN 1000 CYCLES ***
//
// and the run with `normal termination of xtb`. A fatal error prints its stack in a
// fenced block above `abnormal termination of xtb`, counting down to `-1-`, the
// error that started it:
//
//    ########################################################################
//    [ERROR] Program stopped due to fatal error
//    -2- Single point calculation terminated
//    -1- tblite_calculator_singlepoint: SCF not converged in 250 cycles
//    ########################################################################
//    abnormal termination of xtb
//
// The summary prints `| TOTAL ENERGY  -5.069 Eh |`, once per summary; the last is
// the final structure's.
const XTB_NORMAL: &str = "normal termination of xtb";
const XTB_ABNORMAL: &str = "abnormal termination of xtb";
const XTB_OPT_CONVERGED: &str = "GEOMETRY OPTIMIZATION CONVERGED";
const XTB_OPT_FAILED: &str = "FAILED TO CONVERGE GEOMETRY OPTIMIZATION";

fn xtb_evidence(task: Task, log: &str) -> Result<Evidence> {
    // "abnormal termination" contains "normal termination", so compare positions
    // of whole lines.
    let abnormal = log.rfind(XTB_ABNORMAL);
    let normal = log
        .match_indices(XTB_NORMAL)
        .map(|(index, _)| index)
        .filter(|index| !log[..*index].ends_with("ab"))
        .last();
    let normal_termination = match (normal, abnormal) {
        (Some(normal), Some(abnormal)) => normal > abnormal,
        (Some(_), None) => true,
        _ => false,
    };
    let mut evidence = Evidence {
        normal_termination,
        energy_hartree: last_float(log, &format!(r"TOTAL ENERGY\s+({FLOAT_PATTERN})\s+Eh"))?,
        ..Evidence::default()
    };
    evidence.optimization = if log.contains(XTB_OPT_CONVERGED) {
        Optimization::Converged
    } else if log.contains(XTB_OPT_FAILED) {
        Optimization::OutOfCycles
    } else if task.optimizes() {
        Optimization::Stopped
    } else {
        Optimization::NotRun
    };
    if !normal_termination && abnormal.is_some() {
        let cause = xtb_error_cause(log);
        if cause
            .as_deref()
            .is_some_and(|cause| cause.to_ascii_lowercase().contains("not converged"))
        {
            evidence.scf_converged = Some(false);
        } else {
            evidence.error = Some(match cause {
                Some(cause) => format!("xTB stopped with abnormal termination: {cause}"),
                None => "xTB stopped with abnormal termination".to_string(),
            });
        }
    }
    Ok(evidence)
}

// The last line inside the error fence, with its stack number, for an error a
// person can read. None when the log has no fence.
fn xtb_error_cause(log: &str) -> Option<String> {
    let lines = log.lines().collect::<Vec<_>>();
    let end = lines.iter().rposition(|line| line.contains(XTB_ABNORMAL))?;
    lines[..end]
        .iter()
        .rev()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty() && !line.starts_with("####"))
        .take_while(|line| !line.starts_with("[ERROR] Program stopped"))
        .next()
        .map(|line| {
            let mut rest = line;
            if let Some(stripped) = rest.strip_prefix('-') {
                if let Some((number, tail)) = stripped.split_once('-') {
                    if number.trim().chars().all(|ch| ch.is_ascii_digit()) {
                        rest = tail.trim();
                    }
                }
            }
            rest.to_string()
        })
}

// ORCA 6.1.1. The run ends with `****ORCA TERMINATED NORMALLY****` or with
// `ORCA finished by error termination in LEANSCF`. An optimization prints
//
//                    ***        THE OPTIMIZATION HAS CONVERGED     ***
//
// or, out of cycles and wrapped over two lines, "The optimization did not converge
// but reached the maximum number of / optimization cycles." and then still
// terminates normally. ORCA echoes its input (`|  1> ! B97-3c Opt`) and prints
// `* Geometry Optimization Run *` when an optimizer starts. SCF results read
// `SCF CONVERGED AFTER  13 CYCLES` and `SCF NOT CONVERGED AFTER 124 CYCLES`; an
// unconverged SCF may be carried on into the next optimization step, so only the
// last one counts. Coupled cluster (MDCI) prints "iterations have converged" or
// "iterations have NOT converged", then aborts with "This wavefunction IS NOT FULLY
// CONVERGED!", or marks its final energy "(Wavefunction not fully converged!)".
// An open shell prints `Expectation value of <S**2>     :     0.952920`. Every
// geometry is printed under `CARTESIAN COORDINATES (ANGSTROEM)`; the last block is
// the final structure, also after a frequency calculation.
//
// A stability analysis (`%scf STABPerform true end`, or `! Stab`) ends with a
// verdict. ORCA 7.0.0 prints, in real logs (tests/fixtures/orca7), for a stable
// wavefunction:
//
//   The lowest eigenvalue of the stability matrix of 2.234e-01 indicates that the wavefunction is stable
//
// and for an unstable one (stretched H2 from a restricted guess) two lines, before
// it displaces the orbitals along that eigenvector and converges the SCF again:
//
//   Lowest Eigenvalue of the stability matrix:  -0.168739640061
//                     * The wavefunction in try  1/ 5 is unstable.     *
//
// ORCA 7.0.0 followed the instability even with `STABRestartUHFifUnstable false`,
// analysed the new solution, and printed the stable line above for it. The manual
// (7.0, section 2.18) defines an instability as a negative eigenvalue of this
// matrix, so an eigenvalue line that does not say "is stable" is read by its
// number: negative is unstable, and anything else stays unknown. What ORCA prints
// when the last try is still unstable has not been seen; its try line or a
// negative eigenvalue holds the structure. Issue #33 quoted an older wording,
// `Stability Analysis indicates an UNSTABLE HF/KS wave function ...` (and `... a
// stable HF/KS wave function.`), which ORCA 7.0.0 no longer prints; it is still
// read, for logs of earlier versions. The last verdict line of any of these
// wordings decides, because an earlier one belongs to a wavefunction ORCA has
// since replaced. A verdict this reader misses leaves the stability unknown, and
// one it reads can only hold a structure, never pass one.
const ORCA_NORMAL: &str = "ORCA TERMINATED NORMALLY";
const ORCA_ERROR: &str = "ORCA finished by error termination";
const ORCA_OPT_CONVERGED: &str = "THE OPTIMIZATION HAS CONVERGED";
const ORCA_OPT_OUT_OF_CYCLES: &str = "did not converge but reached the maximum number of";
const ORCA_OPT_BANNER: &str = "Geometry Optimization Run";
const ORCA_SCF_CONVERGED: &str = "SCF CONVERGED AFTER";
const ORCA_SCF_NOT_CONVERGED: &str = "SCF NOT CONVERGED";
const ORCA_CC_CONVERGED: &str = "iterations have converged";
const ORCA_CC_NOT_CONVERGED: &str = "iterations have NOT";
const ORCA_WAVEFUNCTION_ABORT: &str = "IS NOT FULLY CONVERGED";
const ORCA_ENERGY: &str = "FINAL SINGLE POINT ENERGY";
const ORCA_ENERGY_NOT_CONVERGED: &str = "not fully converged";
const ORCA_STABILITY: &str = "Stability Analysis indicates";
const ORCA_STABILITY_EIGENVALUE: &str = "The lowest eigenvalue of the stability matrix of";
const ORCA_STABLE: &str = "indicates that the wavefunction is stable";
const ORCA_LOWEST_EIGENVALUE: &str = "Lowest Eigenvalue of the stability matrix:";
const ORCA_STABILITY_TRY: &str = "The wavefunction in try";
const ORCA_TRY_UNSTABLE: &str = "is unstable.";

// Only the final table counts. GOAT also prints and writes intermediate ensembles.
fn goat_conformers(log: &str) -> Option<usize> {
    let (run, _) = log.rsplit_once(ORCA_NORMAL)?;
    let run = run.rsplit(ORCA_NORMAL).next()?.rsplit(ORCA_ERROR).next()?;
    let (_, table) = run.rsplit_once("# Final ensemble info #")?;
    let mut count = 0;
    for line in table.lines().map(str::trim) {
        if let Some(file) = line.strip_prefix("Writing final ensemble to ") {
            return (count > 0 && file.ends_with(".finalensemble.xyz")).then_some(count);
        }
        let mut words = line.split_whitespace();
        if let Some(rank) = words.next().and_then(|word| word.parse::<usize>().ok()) {
            if rank != count || !words.next()?.parse::<f64>().ok()?.is_finite() {
                return None;
            }
            count += 1;
        }
    }
    None
}

fn orca_evidence(log: &str) -> Result<Evidence> {
    let mut evidence = Evidence {
        normal_termination: orca_last_termination_is_normal(log),
        ..Evidence::default()
    };
    if let Some(line) = log.lines().rev().find(|line| line.contains(ORCA_ERROR)) {
        if !evidence.normal_termination {
            evidence.error = Some(line.trim().to_string());
        }
    }
    evidence.optimization = if log.contains(ORCA_OPT_CONVERGED) {
        Optimization::Converged
    } else if log.contains(ORCA_OPT_OUT_OF_CYCLES) {
        Optimization::OutOfCycles
    } else if log.contains(ORCA_OPT_BANNER) {
        Optimization::Stopped
    } else {
        Optimization::NotRun
    };
    // The last SCF or correlation result decides.
    let mut last_result: Option<(usize, bool)> = None;
    for (marker, converged) in [
        (ORCA_SCF_CONVERGED, true),
        (ORCA_SCF_NOT_CONVERGED, false),
        (ORCA_CC_CONVERGED, true),
        (ORCA_CC_NOT_CONVERGED, false),
        (ORCA_WAVEFUNCTION_ABORT, false),
    ] {
        if let Some(index) = log.rfind(marker) {
            if last_result.is_none_or(|(last, _)| index > last) {
                last_result = Some((index, converged));
            }
        }
    }
    evidence.scf_converged = last_result.map(|(_, converged)| converged);
    if let Some(line) = log.lines().rev().find(|line| line.contains(ORCA_ENERGY)) {
        let value = line
            .split(ORCA_ENERGY)
            .nth(1)
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|word| parse_float(word).ok());
        evidence.energy_hartree = value;
        evidence.energy_unconverged = line.contains(ORCA_ENERGY_NOT_CONVERGED);
    }
    if log.contains("VIBRATIONAL FREQUENCIES") {
        if let Ok(data) = parse_orca_thermo_log(log) {
            evidence.frequencies_cm = data.frequencies_cm;
        }
    }
    evidence.s2 = last_float(
        log,
        &format!(r"Expectation value of <S\*\*2>\s*:\s*({FLOAT_PATTERN})"),
    )?;
    evidence.stability = log.lines().rev().find_map(orca_stability_line).flatten();
    Ok(evidence)
}

// `None` for a line that is no stability verdict, `Some(None)` for a verdict line
// whose outcome this reader cannot tell, which ends the search all the same: an
// earlier verdict belongs to a wavefunction ORCA has since replaced.
fn orca_stability_line(line: &str) -> Option<Option<Stability>> {
    if let Some((_, rest)) = line.split_once(ORCA_STABILITY_EIGENVALUE) {
        if rest.contains(ORCA_STABLE) {
            return Some(Some(Stability::Stable));
        }
        return Some(negative_is_unstable(rest));
    }
    if let Some((_, rest)) = line.split_once(ORCA_LOWEST_EIGENVALUE) {
        return Some(negative_is_unstable(rest));
    }
    if let Some((_, rest)) = line.split_once(ORCA_STABILITY_TRY) {
        return Some(
            rest.contains(ORCA_TRY_UNSTABLE)
                .then_some(Stability::Unstable),
        );
    }
    let (_, rest) = line.split_once(ORCA_STABILITY)?;
    let verdict = rest.to_ascii_lowercase();
    Some(if verdict.contains("unstable") {
        Some(Stability::Unstable)
    } else if verdict.contains("stable") {
        Some(Stability::Stable)
    } else {
        None
    })
}

// The eigenvalue that starts `rest`: a negative one is the instability the manual
// defines; a positive or unreadable one says nothing without ORCA's own words.
fn negative_is_unstable(rest: &str) -> Option<Stability> {
    rest.split_whitespace()
        .next()
        .and_then(|word| parse_float(word).ok())
        .filter(|value| *value < 0.0)
        .map(|_| Stability::Unstable)
}

fn orca_last_termination_is_normal(log: &str) -> bool {
    match (log.rfind(ORCA_NORMAL), log.rfind(ORCA_ERROR)) {
        (Some(normal), Some(error)) => normal > error,
        (Some(_), None) => true,
        _ => false,
    }
}

const ORCA_GEOMETRY: &str = "CARTESIAN COORDINATES (ANGSTROEM)";

/// The last geometry ORCA printed, under `CARTESIAN COORDINATES (ANGSTROEM)`.
pub fn orca_last_geometry(log: &str) -> Option<Vec<Atom>> {
    let lines = log.lines().collect::<Vec<_>>();
    let header = lines
        .iter()
        .rposition(|line| line.contains(ORCA_GEOMETRY))?;
    orca_geometry_block(&lines[header + 1..])
}

/// Every geometry ORCA printed, each with the `FINAL SINGLE POINT ENERGY` printed
/// after it and before the next geometry, in Hartree: an optimization's path, for
/// a page to play. A geometry with no energy after it, such as the last of a
/// crashed run, has none.
pub fn orca_path(log: &str) -> Vec<(Vec<Atom>, Option<f64>)> {
    let lines = log.lines().collect::<Vec<_>>();
    path_with_energies(&lines, ORCA_GEOMETRY, orca_geometry_block, |block| {
        block.iter().find_map(|line| {
            line.split(ORCA_ENERGY)
                .nth(1)
                .and_then(|rest| rest.split_whitespace().next())
                .and_then(|word| parse_float(word).ok())
        })
    })
}

/// Every geometry a Gaussian log printed, under the same header
/// `gaussian_geometries` reads, each with the method's energy printed after it and
/// before the next geometry, in Hartree: the last line of that part that
/// `gaussian_electronic_energy` reads, so `EUMP2` after `SCF Done` for MP2 and the
/// TD-DFT total for an excited-state optimization, as the job model reads the
/// whole log. The `SCF Done` line alone is only the reference energy of a
/// post-HF method and can rank the geometries differently (issue #26).
pub fn gaussian_path(log: &str) -> Vec<(Vec<Atom>, Option<f64>)> {
    let lines = log.lines().collect::<Vec<_>>();
    let header = if log.contains("Input orientation:") {
        "Input orientation:"
    } else {
        "Standard orientation:"
    };
    // The pattern is a constant, so it always compiles; a page must still get
    // its geometries if it somehow did not.
    let pattern = gaussian_energy_pattern().ok();
    path_with_energies(&lines, header, gaussian_orientation_block, |block| {
        let pattern = pattern.as_ref()?;
        last_gaussian_energy(pattern, &block.join("\n"))
    })
}

// The geometries under every `header`, each paired with the energy `energy`
// reads from the lines between it and the next header.
fn path_with_energies(
    lines: &[&str],
    header: &str,
    block: fn(&[&str]) -> Option<Vec<Atom>>,
    energy: impl Fn(&[&str]) -> Option<f64>,
) -> Vec<(Vec<Atom>, Option<f64>)> {
    let starts = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.contains(header))
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    starts
        .iter()
        .enumerate()
        .filter_map(|(position, &start)| {
            let end = starts.get(position + 1).copied().unwrap_or(lines.len());
            let atoms = block(&lines[start + 1..end])?;
            let value = energy(&lines[start + 1..end]);
            Some((atoms, value))
        })
        .collect()
}

//   ---------------------------------
//   C      0.000000    0.000000    0.765000
fn orca_geometry_block(lines: &[&str]) -> Option<Vec<Atom>> {
    let mut atoms = Vec::new();
    for line in lines {
        let trimmed = line.trim();
        if trimmed.starts_with("---") {
            continue;
        }
        let parts = trimmed.split_whitespace().collect::<Vec<_>>();
        if parts.len() != 4 {
            break;
        }
        let (Ok(x), Ok(y), Ok(z)) = (
            parse_float(parts[1]),
            parse_float(parts[2]),
            parse_float(parts[3]),
        ) else {
            break;
        };
        atoms.push(Atom {
            symbol: parts[0].to_string(),
            x,
            y,
            z,
            extra: Vec::new(),
        });
    }
    (!atoms.is_empty()).then_some(atoms)
}

// Gaussian 16. Each job step ends with `Normal termination of Gaussian 16 at ...`
// or `Error termination via Lnk1e in ...`; `Opt Freq` runs two steps, so only the
// last termination line decides. An optimization prints `-- Stationary point
// found.` when it converges and `-- Number of steps exceeded,  NStep=   3` followed
// by an error termination when it runs out of cycles. The Freq step of `Opt Freq`
// prints "Stationary point found" again, which does no harm: an optimization that
// failed never reaches the Freq step. An SCF that does not converge ends the job
// with `Convergence failure -- run terminated.` Unrestricted wavefunctions print
// ` <Sx>= 0.0000 <Sy>= 0.0000 <Sz>= 0.5000 <S**2>= 0.9594 S= 0.5997` after every
// SCF; the first one is the initial guess, so the last one counts. `Stable` prints
// "The wavefunction is stable under the perturbations considered." or "The
// wavefunction has an RHF -> UHF instability." (or an internal one).
const GAUSSIAN_NORMAL: &str = "Normal termination of Gaussian";
const GAUSSIAN_ERROR: &str = "Error termination";
const GAUSSIAN_STATIONARY: &str = "Stationary point found";
const GAUSSIAN_OPT_COMPLETED: &str = "Optimization completed";
const GAUSSIAN_STEPS_EXCEEDED: &str = "Number of steps exceeded";
const GAUSSIAN_OPT_BANNER: &str = "Berny optimization";
const GAUSSIAN_SCF_FAILURE: &str = "Convergence failure -- run terminated";
const GAUSSIAN_STABLE: &str = "The wavefunction is stable under the perturbations considered";
const GAUSSIAN_UNSTABLE: &str = "instability";

fn gaussian_evidence(log: &str) -> Result<Evidence> {
    let normal = log.rfind(GAUSSIAN_NORMAL);
    let error = log.rfind(GAUSSIAN_ERROR);
    let normal_termination = match (normal, error) {
        (Some(normal), Some(error)) => normal > error,
        (Some(_), None) => true,
        _ => false,
    };
    let mut evidence = Evidence {
        normal_termination,
        energy_hartree: gaussian_electronic_energy(log)?,
        ..Evidence::default()
    };
    evidence.optimization =
        if log.contains(GAUSSIAN_STATIONARY) || log.contains(GAUSSIAN_OPT_COMPLETED) {
            Optimization::Converged
        } else if log.contains(GAUSSIAN_STEPS_EXCEEDED) {
            Optimization::OutOfCycles
        } else if log.contains(GAUSSIAN_OPT_BANNER) {
            Optimization::Stopped
        } else {
            Optimization::NotRun
        };
    if log.contains(GAUSSIAN_SCF_FAILURE) {
        evidence.scf_converged = Some(false);
    }
    if !normal_termination && error.is_some() {
        evidence.error = Some("Gaussian ended with Error termination".to_string());
    }
    if log.contains("Frequencies --") {
        if let Ok(data) = parse_gaussian_thermo_log(log) {
            evidence.frequencies_cm = data.frequencies_cm;
        }
    }
    evidence.s2 = last_float(log, &format!(r"<S\*\*2>=\s*({FLOAT_PATTERN})"))?;
    let stable = log.rfind(GAUSSIAN_STABLE);
    let unstable = log
        .match_indices(GAUSSIAN_UNSTABLE)
        .map(|(index, _)| index)
        .filter(|index| {
            let line_start = log[..*index].rfind('\n').map_or(0, |start| start + 1);
            log[line_start..*index].contains("The wavefunction has")
        })
        .last();
    evidence.stability = match (stable, unstable) {
        (Some(stable), Some(unstable)) if unstable > stable => Some(Stability::Unstable),
        (Some(_), _) => Some(Stability::Stable),
        (None, Some(_)) => Some(Stability::Unstable),
        (None, None) => None,
    };
    Ok(evidence)
}

/// The last geometry Gaussian printed. `Input orientation` keeps the input frame of
/// reference, so it is preferred; `Standard orientation` is used only for a log that
/// prints no input orientation. Atom labels come from atomic numbers; the caller
/// checks them against the input structure.
pub fn gaussian_last_geometry(log: &str) -> Option<Vec<Atom>> {
    let lines = log.lines().collect::<Vec<_>>();
    ["Input orientation:", "Standard orientation:"]
        .iter()
        .find_map(|header| {
            let index = lines.iter().rposition(|line| line.contains(header))?;
            gaussian_orientation_block(&lines[index + 1..])
        })
}

/// Every geometry a Gaussian log printed, in order: an optimization's path, for
/// `results/held/`. One header is read throughout, `Input orientation:` when the
/// log has it and `Standard orientation:` otherwise, because Gaussian prints both
/// at each step unless the route says `NoSymm`, and mixing them would make the
/// molecule jump between frames.
pub fn gaussian_geometries(log: &str) -> Vec<Vec<Atom>> {
    let lines = log.lines().collect::<Vec<_>>();
    let header = if log.contains("Input orientation:") {
        "Input orientation:"
    } else {
        "Standard orientation:"
    };
    lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.contains(header))
        .filter_map(|(index, _)| gaussian_orientation_block(&lines[index + 1..]))
        .collect()
}

// The table under an orientation header:
//
//  ---------------------------------------------------------------------
//  Center     Atomic      Atomic             Coordinates (Angstroms)
//  Number     Number       Type             X           Y           Z
//  ---------------------------------------------------------------------
//       1          6           0        0.000000    0.000000    0.000000
//  ---------------------------------------------------------------------
fn gaussian_orientation_block(lines: &[&str]) -> Option<Vec<Atom>> {
    let mut rules = 0;
    let mut atoms = Vec::new();
    for line in lines {
        if line.trim_start().starts_with("-----") {
            rules += 1;
            if rules == 3 {
                break;
            }
            continue;
        }
        if rules < 2 {
            continue;
        }
        let parts = line.split_whitespace().collect::<Vec<_>>();
        if parts.len() != 6 {
            return None;
        }
        let number = parts[1].parse::<usize>().ok()?;
        atoms.push(Atom {
            symbol: atomic_number_symbol(number)?.to_string(),
            x: parse_float(parts[3]).ok()?,
            y: parse_float(parts[4]).ok()?,
            z: parse_float(parts[5]).ok()?,
            extra: Vec::new(),
        });
    }
    (!atoms.is_empty()).then_some(atoms)
}

/// Rejects a program or task name with the accepted words, for task-file errors.
pub fn parse_program(raw: &str) -> Result<Program> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "crest" => Ok(Program::Crest),
        "xtb" => Ok(Program::Xtb),
        "gaussian" | "g16" => Ok(Program::Gaussian),
        "orca" => Ok(Program::Orca),
        other => Err(SayukiError::new(format!(
            "unknown program {other}; expected crest, xtb, gaussian, or orca"
        ))),
    }
}

/// A task by the name `job.toml` writes as a step's `kind`.
pub fn parse_task(raw: &str) -> Result<Task> {
    let raw = raw.trim().to_ascii_lowercase();
    [Task::Sample, Task::Opt, Task::Freq, Task::Optfreq, Task::Sp]
        .into_iter()
        .find(|task| task.name() == raw)
        .ok_or_else(|| {
            SayukiError::new(format!(
                "unknown task {raw}; expected sample, opt, freq, optfreq, or sp"
            ))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Every line below is copied from a real log; see the module comment for the
    // versions. The surrounding text of each fixture is cut to the lines a test
    // needs.

    fn read(program: Program, task: Task, log: &str) -> Evidence {
        Evidence::read(program, task, log).unwrap()
    }

    #[test]
    fn crest_needs_its_normal_termination_line() {
        let ok = read(
            Program::Crest,
            Task::Sample,
            " CREST terminated normally.\n",
        );
        assert_eq!(ok.verdict(Program::Crest, Task::Sample), Verdict::Converged);
        let bad = read(
            Program::Crest,
            Task::Sample,
            " CREST terminated abnormally.\n",
        );
        assert_eq!(
            bad.verdict(Program::Crest, Task::Sample),
            Verdict::Failed("CREST terminated abnormally".to_string())
        );
        let silent = read(Program::Crest, Task::Sample, "some output\n");
        assert!(matches!(
            silent.verdict(Program::Crest, Task::Sample),
            Verdict::Unconverged(_)
        ));
    }

    const XTB_CONVERGED: &str = "          | TOTAL ENERGY             -199.473328387808 Eh   |\n   *** GEOMETRY OPTIMIZATION CONVERGED AFTER 2 ITERATIONS ***\n          | TOTAL ENERGY             -199.473549427331 Eh   |\nnormal termination of xtb\n";

    #[test]
    fn xtb_optimization_needs_the_converged_banner() {
        let ok = read(Program::Xtb, Task::Opt, XTB_CONVERGED);
        assert_eq!(ok.verdict(Program::Xtb, Task::Opt), Verdict::Converged);
        assert_eq!(ok.energy_hartree, Some(-199.473549427331));

        let cycles = "   *** FAILED TO CONVERGE GEOMETRY OPTIMIZATION IN 1000 CYCLES ***\n          | TOTAL ENERGY             -370.897424182710 Eh   |\nnormal termination of xtb\n";
        assert_eq!(
            read(Program::Xtb, Task::Opt, cycles).verdict(Program::Xtb, Task::Opt),
            Verdict::Unconverged("xTB optimization ran out of cycles".to_string())
        );

        // A clean exit and an energy without the banner are not evidence.
        let silent =
            "          | TOTAL ENERGY             -5.069000 Eh   |\nnormal termination of xtb\n";
        assert!(matches!(
            read(Program::Xtb, Task::Opt, silent).verdict(Program::Xtb, Task::Opt),
            Verdict::Unconverged(_)
        ));
    }

    #[test]
    fn xtb_fatal_errors_are_read_from_the_fence() {
        let fence = "########################################################################\n";
        let scc = format!("{fence}[ERROR] Program stopped due to fatal error\n-2- Single point calculation terminated\n-1- tblite_calculator_singlepoint: SCF not converged in 250 cycles\n{fence}abnormal termination of xtb\n");
        let evidence = read(Program::Xtb, Task::Opt, &scc);
        assert!(!evidence.normal_termination);
        assert_eq!(
            evidence.verdict(Program::Xtb, Task::Opt),
            Verdict::Unconverged("xTB SCF did not converge".to_string())
        );

        let other = format!("{fence}[ERROR] Program stopped due to fatal error\n-1- some_routine: a complaint\n{fence}abnormal termination of xtb\n");
        assert_eq!(
            read(Program::Xtb, Task::Opt, &other).verdict(Program::Xtb, Task::Opt),
            Verdict::Failed(
                "xTB stopped with abnormal termination: some_routine: a complaint".to_string()
            )
        );
    }

    const ORCA_OPT_OK: &str = "|  1> ! ExtOpt Opt TightOpt\n                       * Geometry Optimization Run *\n               *           SCF CONVERGED AFTER  13 CYCLES          *\n                    ***        THE OPTIMIZATION HAS CONVERGED     ***\nFINAL SINGLE POINT ENERGY      -113.876169309302\n                             ****ORCA TERMINATED NORMALLY****\n";

    #[test]
    fn orca_optimization_needs_the_converged_line() {
        let ok = read(Program::Orca, Task::Opt, ORCA_OPT_OK);
        assert_eq!(ok.verdict(Program::Orca, Task::Opt), Verdict::Converged);
        assert_eq!(ok.energy_hartree, Some(-113.876169309302));

        let cycles = "                       * Geometry Optimization Run *\n       The optimization did not converge but reached the maximum number of\n       optimization cycles.\nFINAL SINGLE POINT ENERGY      -113.8\n                             ****ORCA TERMINATED NORMALLY****\n";
        assert_eq!(
            read(Program::Orca, Task::Opt, cycles).verdict(Program::Orca, Task::Opt),
            Verdict::Unconverged("ORCA optimization ran out of cycles".to_string())
        );

        // Killed at the time limit: no termination line at all.
        let walltime = "|  3> ! B97-3c UKS CPCM(Water)\n                       * Geometry Optimization Run *\n";
        assert!(matches!(
            read(Program::Orca, Task::Opt, walltime).verdict(Program::Orca, Task::Opt),
            Verdict::Unconverged(_)
        ));
    }

    #[test]
    fn orca_scf_and_correlation_failures_hold_the_structure() {
        let scf = "               *        SCF NOT CONVERGED AFTER 124 CYCLES         *\nORCA finished by error termination in LEANSCF\n";
        let evidence = read(Program::Orca, Task::Sp, scf);
        assert_eq!(
            evidence.error.as_deref(),
            Some("ORCA finished by error termination in LEANSCF")
        );
        assert_eq!(
            evidence.verdict(Program::Orca, Task::Sp),
            Verdict::Unconverged("ORCA SCF did not converge".to_string())
        );

        let cc = "               *           SCF CONVERGED AFTER  13 CYCLES          *\n              --- The Coupled-Cluster iterations have NOT converged ---\n FINAL SINGLE POINT ENERGY      -113.876169309302   (Wavefunction not fully converged!)\n                             ****ORCA TERMINATED NORMALLY****\n";
        assert!(matches!(
            read(Program::Orca, Task::Sp, cc).verdict(Program::Orca, Task::Sp),
            Verdict::Unconverged(_)
        ));
    }

    #[test]
    fn orca_reads_imaginary_modes_spin_and_geometry() {
        let log = "CARTESIAN COORDINATES (ANGSTROEM)\n---------------------------------\n  C      0.000000    0.000000    0.765000\n  C      0.000000    0.000000   -0.765000\n\nVIBRATIONAL FREQUENCIES\n-----------------------\n     5:       0.00 cm**-1\n     6:    -293.79 cm**-1  ***imaginary mode***\n     7:     910.68 cm**-1\n\nNORMAL MODES\nExpectation value of <S**2>     :     0.952920\nIdeal value S*(S+1) for S=0.5   :     0.750000\n";
        let evidence = read(Program::Orca, Task::Freq, log);
        assert_eq!(evidence.imaginary_frequencies(), vec![-293.79]);
        assert_eq!(evidence.s2, Some(0.952920));
        let atoms = orca_last_geometry(log).unwrap();
        assert_eq!(atoms.len(), 2);
        assert_eq!(atoms[1].z, -0.765);
    }

    const GAUSSIAN_OPT_FREQ: &str = " #p opt freq b3lyp/6-31g(d)\n Berny optimization.\n SCF Done:  E(RB3LYP) =  -79.8300000000     A.U. after   10 cycles\n    -- Stationary point found.\n Normal termination of Gaussian 16 at Sat Sep 19 21:23:03 2026.\n Link1:  Proceeding to internal job step number  2.\n SCF Done:  E(RB3LYP) =  -79.8301234567     A.U. after    1 cycles\n ******    1 imaginary frequencies (negative Signs) ****** \n Frequencies --   -303.7296               910.6783               910.7248\n    -- Stationary point found.\n Normal termination of Gaussian 16 at Sat Sep 19 21:48:17 2026.\n";

    #[test]
    fn gaussian_opt_freq_reads_both_steps() {
        let evidence = read(Program::Gaussian, Task::Optfreq, GAUSSIAN_OPT_FREQ);
        assert_eq!(
            evidence.verdict(Program::Gaussian, Task::Optfreq),
            Verdict::Converged
        );
        assert_eq!(evidence.energy_hartree, Some(-79.8301234567));
        assert_eq!(evidence.imaginary_frequencies(), vec![-303.7296]);
    }

    #[test]
    fn gaussian_failures_hold_or_fail_the_structure() {
        let nstep = " Berny optimization.\n    -- Number of steps exceeded,  NStep=   3\n Error termination request processed by link 9999.\n Error termination via Lnk1e in /PATH at Sun Jun  7 14:39:51 2026.\n";
        assert_eq!(
            read(Program::Gaussian, Task::Opt, nstep).verdict(Program::Gaussian, Task::Opt),
            Verdict::Unconverged("Gaussian optimization ran out of cycles".to_string())
        );
        let scf = " Convergence failure -- run terminated.\n Error termination via Lnk1e in /PATH at Fri May  1 03:54:59 2026.\n";
        assert_eq!(
            read(Program::Gaussian, Task::Sp, scf).verdict(Program::Gaussian, Task::Sp),
            Verdict::Unconverged("Gaussian SCF did not converge".to_string())
        );
        let other = " Error termination via Lnk1e in /PATH at Fri May  1 03:54:59 2026.\n";
        assert!(matches!(
            read(Program::Gaussian, Task::Sp, other).verdict(Program::Gaussian, Task::Sp),
            Verdict::Failed(_)
        ));
        // Stopped at the time limit in the middle of an optimization.
        let walltime = " Berny optimization.\n Berny optimization.\n";
        assert!(matches!(
            read(Program::Gaussian, Task::Opt, walltime).verdict(Program::Gaussian, Task::Opt),
            Verdict::Unconverged(_)
        ));
        // A single point that terminated normally needs no optimization line.
        let sp = " SCF Done:  E(RB3LYP) =  -79.83     A.U. after   10 cycles\n Normal termination of Gaussian 16 at Sat Sep 19 21:23:03 2026.\n";
        assert_eq!(
            read(Program::Gaussian, Task::Sp, sp).verdict(Program::Gaussian, Task::Sp),
            Verdict::Converged
        );
        // The same log for an optimization step lacks its evidence.
        assert!(matches!(
            read(Program::Gaussian, Task::Opt, sp).verdict(Program::Gaussian, Task::Opt),
            Verdict::Unconverged(_)
        ));
        // A frequency step without a frequency table is a template mistake.
        assert!(matches!(
            read(Program::Gaussian, Task::Freq, sp).verdict(Program::Gaussian, Task::Freq),
            Verdict::Failed(_)
        ));
    }

    #[test]
    fn gaussian_reads_the_last_spin_and_stability() {
        let log = " <Sx>= 0.0000 <Sy>= 0.0000 <Sz>= 0.5000 <S**2>= 0.7500 S= 0.5000\n <Sx>= 0.0000 <Sy>= 0.0000 <Sz>= 0.5000 <S**2>= 0.9594 S= 0.5997\n S**2 before annihilation     0.9594,   after     0.7576\n The wavefunction has an RHF -> UHF instability.\n";
        let evidence = read(Program::Gaussian, Task::Sp, log);
        assert_eq!(evidence.s2, Some(0.9594));
        assert_eq!(evidence.stability, Some(Stability::Unstable));
        let stable = " The wavefunction is stable under the perturbations considered.\n";
        assert_eq!(
            read(Program::Gaussian, Task::Sp, stable).stability,
            Some(Stability::Stable)
        );
    }

    #[test]
    fn gaussian_geometry_prefers_the_input_orientation() {
        let table = |header: &str, z: &str| {
            format!("                          {header}\n ---------------------------------------------------------------------\n Center     Atomic      Atomic             Coordinates (Angstroms)\n Number     Number       Type             X           Y           Z\n ---------------------------------------------------------------------\n      1          6           0        0.000000    0.000000    {z}\n      2          8           0        0.000000    0.000000    1.200000\n ---------------------------------------------------------------------\n")
        };
        let log = format!(
            "{}{}{}",
            table("Input orientation:", "0.100000"),
            table("Input orientation:", "0.200000"),
            table("Standard orientation:", "-0.600000")
        );
        let atoms = gaussian_last_geometry(&log).unwrap();
        assert_eq!(atoms[0].symbol, "C");
        assert_eq!(atoms[1].symbol, "O");
        assert_eq!(atoms[0].z, 0.2);

        // The path reads one header only, so the standard orientation, a rotated
        // copy of the same step, never joins it.
        let path = gaussian_geometries(&log);
        assert_eq!(path.len(), 2);
        assert_eq!((path[0][0].z, path[1][0].z), (0.1, 0.2));
        let standard = format!(
            "{}{}",
            table("Standard orientation:", "0.300000"),
            table("Standard orientation:", "0.400000")
        );
        assert_eq!(gaussian_geometries(&standard).len(), 2);
    }

    // Each geometry of an optimization takes the energy printed after it; the
    // standard orientation between them belongs to the same step, and a last
    // geometry with no energy after it has none.
    #[test]
    fn paths_pair_each_geometry_with_its_energy() {
        let table = |header: &str, z: &str| {
            format!("                          {header}\n ---------------------------------------------------------------------\n Center     Atomic      Atomic             Coordinates (Angstroms)\n Number     Number       Type             X           Y           Z\n ---------------------------------------------------------------------\n      1          6           0        0.000000    0.000000    {z}\n      2          8           0        0.000000    0.000000    1.200000\n ---------------------------------------------------------------------\n")
        };
        let scf = |energy: &str| {
            format!(" SCF Done:  E(RB3LYP) =  {energy}     A.U. after   10 cycles\n")
        };
        let log = format!(
            "{}{}{}{}{}{}",
            table("Input orientation:", "0.100000"),
            table("Standard orientation:", "-0.600000"),
            scf("-113.2000000000"),
            table("Input orientation:", "0.200000"),
            scf("-113.3000000000"),
            table("Input orientation:", "0.300000"),
        );
        let path = gaussian_path(&log);
        assert_eq!(path.len(), 3);
        assert_eq!(path[0].0[0].z, 0.1);
        assert_eq!(path[0].1, Some(-113.2));
        assert_eq!(path[1].1, Some(-113.3));
        assert_eq!(path[2].1, None);

        // Issue #26: an MP2 optimization's geometries carry the MP2 totals, which
        // rank them the other way from the reference energies.
        let mp2 = |scf_energy: &str, total: &str| {
            format!(
                "{} E2 =    -0.3000000000D-01 EUMP2 =    {total}\n",
                scf(scf_energy)
            )
        };
        let log = format!(
            "{}{}{}{}",
            table("Input orientation:", "0.100000"),
            mp2("-1.1000000000", "-0.11300000000D+01"),
            table("Input orientation:", "0.200000"),
            mp2("-1.0990000000", "-0.11400000000D+01"),
        );
        let path = gaussian_path(&log);
        assert_eq!(path[0].1, Some(-1.13));
        assert_eq!(path[1].1, Some(-1.14));

        let geometry = |z: &str| {
            format!("---------------------------------\nCARTESIAN COORDINATES (ANGSTROEM)\n---------------------------------\n  C      0.000000    0.000000    {z}\n  O      0.000000    0.000000    1.200000\n\n")
        };
        let log = format!(
            "{}FINAL SINGLE POINT ENERGY      -113.876169309302\n{}FINAL SINGLE POINT ENERGY      -113.9\n",
            geometry("0.100000"),
            geometry("0.200000")
        );
        let path = orca_path(&log);
        assert_eq!(path.len(), 2);
        assert_eq!(path[1].0[0].z, 0.2);
        assert_eq!(path[0].1, Some(-113.876169309302));
        assert_eq!(path[1].1, Some(-113.9));
        assert_eq!(orca_last_geometry(&log).unwrap()[0].z, 0.2);
    }

    // ORCA's stability verdict holds an unstable wavefunction; the last verdict
    // decides, so an instability ORCA followed to a stable solution passes (issue
    // #33).
    #[test]
    fn orca_reads_its_stability_verdict() {
        let unstable = "SCF CONVERGED AFTER  10 CYCLES\nSCF STABILITY ANALYSIS RESULT\nStability Analysis indicates an UNSTABLE HF/KS wave function with SEVERAL negative eigenvalues.\nFINAL SINGLE POINT ENERGY -1.0\n****ORCA TERMINATED NORMALLY****\n";
        let evidence = read(Program::Orca, Task::Sp, unstable);
        assert_eq!(evidence.stability, Some(Stability::Unstable));
        assert_eq!(
            evidence.verdict(Program::Orca, Task::Sp),
            Verdict::Converged
        );

        let followed = unstable.replace(
            "FINAL SINGLE POINT ENERGY",
            "SCF CONVERGED AFTER   8 CYCLES\nStability Analysis indicates a stable HF/KS wave function.\nFINAL SINGLE POINT ENERGY",
        );
        assert_eq!(
            read(Program::Orca, Task::Sp, &followed).stability,
            Some(Stability::Stable)
        );
        let none = "SCF CONVERGED AFTER  10 CYCLES\nFINAL SINGLE POINT ENERGY -1.0\n****ORCA TERMINATED NORMALLY****\n";
        assert_eq!(read(Program::Orca, Task::Sp, none).stability, None);
    }

    // ORCA 7.0.0 with the regular xtb 6.8.0 as otool_xtb, asked for g-xTB: xtb
    // ignores `--gxtb` and computes GFN2-xTB, and ORCA ends normally (real log,
    // tests/fixtures/orca7/gxtb.out).
    #[test]
    fn an_orca_run_whose_xtb_ignored_an_option_fails() {
        let log = "-1- prog_main_parseArguments: Unknown option '--gxtb' provided\nFINAL SINGLE POINT ENERGY        -5.070370764476\n                             ****ORCA TERMINATED NORMALLY****\n";
        let evidence = read(Program::Orca, Task::Sp, log);
        assert!(evidence.normal_termination);
        match evidence.verdict(Program::Orca, Task::Sp) {
            Verdict::Failed(reason) => assert!(reason.contains("'--gxtb'"), "{reason}"),
            other => panic!("{other:?}"),
        }
        for convergence_failure in [ORCA_OPT_OUT_OF_CYCLES, "SCF NOT CONVERGED AFTER 50 CYCLES"] {
            let mixed = format!("{convergence_failure}\n{log}");
            let evidence = read(Program::Orca, Task::Opt, &mixed);
            assert!(matches!(evidence.verdict(Program::Orca, Task::Opt),
                Verdict::Failed(reason) if reason.contains("'--gxtb'")));
        }
        let gfn2 = log.replace(
            "-1- prog_main_parseArguments: Unknown option '--gxtb' provided\n",
            "",
        );
        assert_eq!(
            read(Program::Orca, Task::Sp, &gfn2).verdict(Program::Orca, Task::Sp),
            Verdict::Converged
        );
    }

    // ORCA 7.0.0's verdict line, from a real UHF HF-3c log of the allyl radical
    // (tests/fixtures/orca7/stability.out). A negative lowest eigenvalue in this
    // wording is read as the instability the manual defines; a later verdict of
    // either wording replaces an earlier one.
    #[test]
    fn orca_7_reads_the_lowest_eigenvalue_of_the_stability_matrix() {
        let stable = "SCF CONVERGED AFTER  12 CYCLES\n                 *** DAVIDSON DONE ***\nThe lowest eigenvalue of the stability matrix of 2.234e-01 indicates that the wavefunction is stable\nFINAL SINGLE POINT ENERGY      -115.703634929279\n                             ****ORCA TERMINATED NORMALLY****\n";
        assert_eq!(
            read(Program::Orca, Task::Sp, stable).stability,
            Some(Stability::Stable)
        );
        let negative = stable.replace(
            "of 2.234e-01 indicates that the wavefunction is stable",
            "of -4.512e-02 indicates an instability",
        );
        assert_eq!(
            read(Program::Orca, Task::Sp, &negative).stability,
            Some(Stability::Unstable)
        );
        // A positive eigenvalue in words this reader does not know says nothing.
        let unknown = stable.replace("that the wavefunction is stable", "something else");
        assert_eq!(read(Program::Orca, Task::Sp, &unknown).stability, None);
        // ORCA followed the instability and analysed the new solution.
        let followed = negative.replace(
            "FINAL SINGLE POINT ENERGY",
            "The lowest eigenvalue of the stability matrix of 1.100e-01 indicates that the wavefunction is stable\nFINAL SINGLE POINT ENERGY",
        );
        assert_eq!(
            read(Program::Orca, Task::Sp, &followed).stability,
            Some(Stability::Stable)
        );
        // An unreadable last verdict is not replaced by an earlier one.
        let replaced = format!(
            "Stability Analysis indicates a stable HF/KS wave function.\n{}",
            negative.replace("-4.512e-02", "n/a")
        );
        assert_eq!(read(Program::Orca, Task::Sp, &replaced).stability, None);
    }

    // ORCA 7.0.0 on stretched H2 from a restricted guess (real log,
    // tests/fixtures/orca7/unstable.out): the first analysis finds the instability,
    // ORCA follows it, and the second analysis finds the new solution stable. A
    // log that ends at an unstable try, or at a negative lowest eigenvalue, holds.
    #[test]
    fn orca_7_reads_an_instability_it_followed() {
        let first = "               *           SCF CONVERGED AFTER   1 CYCLES          *\n                              WAVEFUNCTION STABILITY ANALYSIS (RHF/UHF)\nLowest Eigenvalue of the stability matrix:  -0.168739640061\n                  * The wavefunction in try  1/ 5 is unstable.     *\n";
        let second = "               *           SCF CONVERGED AFTER   7 CYCLES          *\n                              WAVEFUNCTION STABILITY ANALYSIS (RHF/UHF)\nThe lowest eigenvalue of the stability matrix of 2.755e-01 indicates that the wavefunction is stable\n";
        let end = "Expectation value of <S**2>     :     0.599719\nFINAL SINGLE POINT ENERGY        -0.966646954698\n                             ****ORCA TERMINATED NORMALLY****\n";

        let followed = read(Program::Orca, Task::Sp, &format!("{first}{second}{end}"));
        assert_eq!(followed.stability, Some(Stability::Stable));
        assert_eq!(followed.s2, Some(0.599719));
        assert_eq!(
            followed.verdict(Program::Orca, Task::Sp),
            Verdict::Converged
        );

        let unstable = read(Program::Orca, Task::Sp, &format!("{first}{end}"));
        assert_eq!(unstable.stability, Some(Stability::Unstable));
        assert_eq!(
            unstable.verdict(Program::Orca, Task::Sp),
            Verdict::Converged
        );

        // The eigenvalue line alone, as when the try line is worded otherwise.
        let eigenvalue = first.replace(
            "                  * The wavefunction in try  1/ 5 is unstable.     *\n",
            "",
        );
        assert_eq!(
            read(Program::Orca, Task::Sp, &format!("{eigenvalue}{end}")).stability,
            Some(Stability::Unstable)
        );
        // A try line in other words, last, says nothing.
        let other = first.replace("is unstable.", "is something else.");
        assert_eq!(
            read(Program::Orca, Task::Sp, &format!("{other}{end}")).stability,
            None
        );
        // A positive lowest eigenvalue without ORCA's verdict says nothing either.
        let positive = eigenvalue.replace("-0.168739640061", "0.275501666254");
        assert_eq!(
            read(Program::Orca, Task::Sp, &format!("{positive}{end}")).stability,
            None
        );
    }
}
