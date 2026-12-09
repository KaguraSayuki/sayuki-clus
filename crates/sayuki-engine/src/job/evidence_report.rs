//! `sayukiclus dev evidence`: what the job model reads from one program log, for
//! checking a new program version against SayukiClus before a group moves to it
//! (Plan.md, phase O7, ORCA 7.0).
//!
//! It runs the job model's own readers on the log and nothing else: core's
//! `Evidence::read` and `verdict`, the gate's checks with job.toml's default
//! `[checks]`, and for a frequency log the thermochemistry under job.toml's default
//! `[thermo]` (qRRHO at 298.15 K, 1 atm). The bond check compares the result with
//! `reference`, the structure the calculation started from, or else the log's
//! first geometry. The result is what the job model keeps
//! (`program::result_geometry`): an optimization's last geometry in the log, and
//! for a single point or frequency step the structure it was given, which an ORCA
//! log of a semiempirical or g-xTB single point does not print. Only ORCA and
//! Gaussian logs carry geometries; for CREST and xTB, whose results are files
//! beside the log, the report stops at the verdict. It decides nothing about a job
//! and writes nothing; a reading that fails is a line of the report, so one run
//! over a folder of logs reports them all.

use sayuki_core::evidence::{
    gaussian_last_geometry, gaussian_path, orca_last_geometry, orca_path, Evidence, Program,
    StructureState, Task, Verdict,
};
use sayuki_core::gate::{decide, findings, CheckSettings, GateInput};
use sayuki_core::thermo::{thermo_frame, ThermoEngine, ThermoModel, ThermoOptions};
use sayuki_core::xyz::{Atom, Frame};
use sayuki_core::Result;
use serde::Serialize;
use std::fmt::{self, Display, Formatter};

/// The thermochemistry the job model would record for a frequency log.
#[derive(Clone, Debug, Serialize)]
pub struct ThermoReading {
    pub zpe: f64,
    pub hcorr: f64,
    pub gcorr: f64,
    pub g: f64,
    pub symmetry_number: usize,
    /// Where the symmetry number came from: the log, or the default of 1.
    pub symmetry_source: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct EvidenceReport {
    pub program: Program,
    pub task: Task,
    pub evidence: Evidence,
    /// `converged`, `unconverged`, or `failed`, before the gate.
    pub verdict: &'static str,
    pub verdict_reason: Option<String>,
    /// Geometries of the log's optimization path, or its one geometry.
    pub geometries: usize,
    /// The state the gate gives a converged structure, and its reasons; for an
    /// unconverged or failed one, the verdict's.
    pub state: Option<StructureState>,
    pub reasons: Vec<String>,
    /// Why the gate or the thermochemistry could not be read.
    pub notes: Vec<String>,
    pub thermo: Option<ThermoReading>,
}

/// Reads `log` as the job model reads a calculation of `task` by `program`.
/// `multiplicity` drives the `<S**2>` check, and `reference` is the starting
/// structure for the bond check.
pub fn evidence_report(
    program: Program,
    task: Task,
    log: &str,
    multiplicity: i32,
    reference: Option<&[Atom]>,
) -> Result<EvidenceReport> {
    let evidence = Evidence::read(program, task, log)?;
    let path = match program {
        Program::Orca => orca_path(log),
        Program::Gaussian => gaussian_path(log),
        _ => Vec::new(),
    };
    let first = path.first().map(|(atoms, _)| atoms.as_slice());
    let mut verdict = evidence.verdict(program, task);
    // A path skips unreadable blocks. For an optimization use the adapter's
    // final-block reader, so an earlier geometry cannot stand in for the last.
    let optimized = match (task.optimizes(), program) {
        (true, Program::Orca) => orca_last_geometry(log),
        (true, Program::Gaussian) => gaussian_last_geometry(log),
        _ => None,
    };
    let result = if task.optimizes() {
        if matches!(program, Program::Orca | Program::Gaussian) {
            verdict = verdict.require_result_geometry(program, optimized.is_some());
        }
        optimized.as_deref()
    } else {
        reference.or_else(|| path.last().map(|(atoms, _)| atoms.as_slice()))
    };
    let (label, verdict_reason) = match &verdict {
        Verdict::Converged => ("converged", None),
        Verdict::Unconverged(reason) => ("unconverged", Some(reason.clone())),
        Verdict::Failed(reason) => ("failed", Some(reason.clone())),
    };
    let mut report = EvidenceReport {
        program,
        task,
        evidence,
        verdict: label,
        verdict_reason,
        geometries: path.len(),
        state: None,
        reasons: Vec::new(),
        notes: Vec::new(),
        thermo: None,
    };
    match (&verdict, result, reference.or(first)) {
        (Verdict::Converged, _, _) if task == Task::Sample => report.notes.push(
            "gate: the sampling log is complete; each conformer is checked from the ensemble file".to_string()
        ),
        (Verdict::Converged, Some(result), Some(reference)) => {
            let input = GateInput {
                task,
                multiplicity,
                reference,
                result,
                evidence: &report.evidence,
            };
            match findings(&input, &CheckSettings::default()) {
                Ok(found) => {
                    let (state, reasons) = decide(&verdict, &found);
                    report.state = Some(state);
                    report.reasons = reasons;
                }
                Err(error) => report.notes.push(format!("gate: {error}")),
            }
        }
        (Verdict::Converged, _, _) => report.notes.push(match program {
            Program::Orca | Program::Gaussian => {
                "gate: the log prints no geometry; give --input, the structure the calculation was given"
                    .to_string()
            }
            _ => "gate: the job model reads this program's result from its files, not the log"
                .to_string(),
        }),
        _ => {
            let (state, reasons) = decide(&verdict, &[]);
            report.state = Some(state);
            report.reasons = reasons;
        }
    }
    if task.has_frequencies() && !report.evidence.frequencies_cm.is_empty() {
        match (result, report.evidence.energy_hartree) {
            (Some(atoms), Some(energy)) => {
                match thermo_reading(program, atoms, energy, multiplicity, log) {
                    Ok(thermo) => report.thermo = Some(thermo),
                    Err(error) => report.notes.push(format!("thermo: {error}")),
                }
            }
            _ => report
                .notes
                .push("thermo: the log has no geometry or no final energy".to_string()),
        }
    }
    Ok(report)
}

impl EvidenceReport {
    /// The reading as JSON, for comparing two program versions by script. Its
    /// layout is `dev`'s and makes no compatibility promise.
    pub fn to_json(&self) -> Result<String> {
        serde_json::to_string_pretty(self)
            .map_err(|error| sayuki_core::SayukiError::new(error.to_string()))
    }
}

fn thermo_reading(
    program: Program,
    atoms: &[Atom],
    energy: f64,
    multiplicity: i32,
    log: &str,
) -> Result<ThermoReading> {
    let frame = Frame {
        atoms: atoms.to_vec(),
        comment: String::new(),
        source_index: 1,
        energy_hartree: Some(energy),
        energy_key: Some("E".to_string()),
        charge: None,
        multiplicity: Some(multiplicity),
        metadata: Default::default(),
    };
    // job.toml's default [thermo]: qRRHO at 298.15 K with a 100 cm-1 cutoff, no
    // frequency scale, and the gas-phase 1 atm standard state.
    let options = ThermoOptions {
        engine: match program {
            Program::Gaussian => ThermoEngine::Gaussian,
            _ => ThermoEngine::Orca,
        },
        model: ThermoModel::Qrrho,
        temperature: 298.15,
        qrrho_cutoff_cm: 100.0,
        ..ThermoOptions::default()
    };
    let (_, properties) = thermo_frame(&frame, log, &options)?;
    Ok(ThermoReading {
        zpe: properties.zpe_hartree,
        hcorr: properties.h_correction_hartree,
        gcorr: properties.g_correction_hartree,
        g: properties.g_hartree,
        symmetry_number: properties.rotational_symmetry_number,
        symmetry_source: properties.rotational_symmetry_source,
    })
}

fn yes_no(value: bool) -> &'static str {
    if value {
        "yes"
    } else {
        "no"
    }
}

fn or_none(value: Option<&str>) -> &str {
    value.unwrap_or("none")
}

/// One line per reading, in the order the gate decides, so two versions' reports
/// of the same calculation can be compared line by line.
impl Display for EvidenceReport {
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        let evidence = &self.evidence;
        writeln!(
            out,
            "program: {}, task: {}",
            self.program.name(),
            self.task.name()
        )?;
        writeln!(
            out,
            "normal termination: {}",
            yes_no(evidence.normal_termination)
        )?;
        writeln!(out, "error line: {}", or_none(evidence.error.as_deref()))?;
        writeln!(out, "known cause: {}", or_none(evidence.failure.as_deref()))?;
        let optimization = match evidence.optimization {
            sayuki_core::evidence::Optimization::NotRun => "not run",
            sayuki_core::evidence::Optimization::Converged => "converged",
            sayuki_core::evidence::Optimization::OutOfCycles => "out of cycles",
            sayuki_core::evidence::Optimization::Stopped => "stopped",
        };
        writeln!(out, "optimization: {optimization}")?;
        writeln!(
            out,
            "SCF converged: {}",
            evidence.scf_converged.map_or("not seen", yes_no)
        )?;
        match evidence.energy_hartree {
            Some(energy) => writeln!(
                out,
                "energy: {energy:.10} Eh{}",
                if evidence.energy_unconverged {
                    ", marked unconverged"
                } else {
                    ""
                }
            )?,
            None => writeln!(out, "energy: none")?,
        }
        let imaginary = evidence.imaginary_frequencies();
        if evidence.frequencies_cm.is_empty() {
            writeln!(out, "frequencies: none")?;
        } else {
            writeln!(
                out,
                "frequencies: {} ({} imaginary{})",
                evidence.frequencies_cm.len(),
                imaginary.len(),
                imaginary
                    .first()
                    .map(|lowest| format!(", lowest {lowest:.2} cm-1"))
                    .unwrap_or_default()
            )?;
        }
        match evidence.s2 {
            Some(s2) => writeln!(out, "<S**2>: {s2:.4}")?,
            None => writeln!(out, "<S**2>: none")?,
        }
        let stability = match evidence.stability {
            Some(sayuki_core::evidence::Stability::Stable) => "stable",
            Some(sayuki_core::evidence::Stability::Unstable) => "unstable",
            None => "none",
        };
        writeln!(out, "stability: {stability}")?;
        writeln!(out, "geometries: {}", self.geometries)?;
        match &self.verdict_reason {
            Some(reason) => writeln!(out, "verdict: {} ({reason})", self.verdict)?,
            None => writeln!(out, "verdict: {}", self.verdict)?,
        }
        if let Some(state) = self.state {
            if self.reasons.is_empty() {
                writeln!(out, "state: {}", state.name())?;
            } else {
                writeln!(out, "state: {} ({})", state.name(), self.reasons.join("; "))?;
            }
        }
        if let Some(thermo) = &self.thermo {
            writeln!(
                out,
                "thermo (qRRHO, 298.15 K, 1 atm): ZPE {:.6} Hcorr {:.6} Gcorr {:.6} G {:.8} Eh, symmetry number {} ({})",
                thermo.zpe,
                thermo.hcorr,
                thermo.gcorr,
                thermo.g,
                thermo.symmetry_number,
                thermo.symmetry_source
            )?;
        }
        for note in &self.notes {
            writeln!(out, "note: {note}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A synthetic ORCA optimization built from the markers the readers look for.
    const OPT: &str = "\
                                 * O   R   C   A *
---------------------------------
CARTESIAN COORDINATES (ANGSTROEM)
---------------------------------
  O      0.000000    0.000000    0.117000
  H      0.000000    0.757000   -0.468000
  H      0.000000   -0.757000   -0.468000

SCF CONVERGED AFTER  10 CYCLES
FINAL SINGLE POINT ENERGY       -76.000000000000
                    *** THE OPTIMIZATION HAS CONVERGED ***
---------------------------------
CARTESIAN COORDINATES (ANGSTROEM)
---------------------------------
  O      0.000000    0.000000    0.118000
  H      0.000000    0.758000   -0.469000
  H      0.000000   -0.758000   -0.469000

FINAL SINGLE POINT ENERGY       -76.100000000000
                             ****ORCA TERMINATED NORMALLY****
";

    #[test]
    fn an_orca_optimization_reads_as_the_job_model_reads_it() {
        let report = evidence_report(Program::Orca, Task::Opt, OPT, 1, None).unwrap();
        assert_eq!(report.verdict, "converged");
        assert_eq!(report.geometries, 2);
        assert_eq!(report.state, Some(StructureState::Converged));
        let text = report.to_string();
        assert!(text.contains("normal termination: yes\n"), "{text}");
        assert!(text.contains("optimization: converged\n"), "{text}");
        assert!(text.contains("energy: -76.1000000000 Eh\n"), "{text}");
        assert!(
            text.contains("verdict: converged\nstate: converged\n"),
            "{text}"
        );
        assert!(report.thermo.is_none());
    }

    #[test]
    fn a_log_without_its_ending_is_unconverged_with_the_reason() {
        let cut = OPT.replace("****ORCA TERMINATED NORMALLY****", "");
        let report = evidence_report(Program::Orca, Task::Opt, &cut, 1, None).unwrap();
        assert_ne!(report.verdict, "converged");
        assert_ne!(report.state, Some(StructureState::Converged));
        assert!(report.to_string().contains("verdict: "));
    }

    // An ORCA single point by a tight-binding method prints no geometry; the job
    // model keeps the structure it was given, and so does the report.
    #[test]
    fn a_single_point_is_checked_on_the_structure_it_was_given() {
        let log = "FINAL SINGLE POINT ENERGY        -5.070370764476\n                             ****ORCA TERMINATED NORMALLY****\n";
        let report = evidence_report(Program::Orca, Task::Sp, log, 1, None).unwrap();
        assert_eq!(report.verdict, "converged");
        assert_eq!(report.state, None);
        assert!(report.notes[0].contains("--input"), "{:?}", report.notes);
        let water = orca_path(OPT).remove(0).0;
        let report = evidence_report(Program::Orca, Task::Sp, log, 1, Some(&water)).unwrap();
        assert_eq!(report.state, Some(StructureState::Converged));
        assert!(report.notes.is_empty(), "{:?}", report.notes);
    }

    #[test]
    fn missing_final_optimization_geometry_fails_even_with_an_input() {
        let input = orca_path(OPT).remove(0).0;
        let missing = "THE OPTIMIZATION HAS CONVERGED\nFINAL SINGLE POINT ENERGY -76.1\n****ORCA TERMINATED NORMALLY****";
        let truncated = format!("{OPT}\nCARTESIAN COORDINATES (ANGSTROEM)\n----\n");
        for log in [missing, truncated.as_str()] {
            let report = evidence_report(Program::Orca, Task::Opt, log, 1, Some(&input)).unwrap();
            assert_eq!(report.verdict, "failed");
            assert_eq!(report.state, Some(StructureState::Failed));
            assert_eq!(report.reasons, ["ORCA left no result geometry"]);
        }
    }

    #[test]
    fn a_reference_of_other_atoms_is_a_note_not_an_error() {
        let reference = vec![Atom {
            symbol: "C".to_string(),
            x: 0.0,
            y: 0.0,
            z: 0.0,
            extra: Vec::new(),
        }];
        let report = evidence_report(Program::Orca, Task::Opt, OPT, 1, Some(&reference)).unwrap();
        assert_eq!(report.state, None);
        assert!(report.notes[0].starts_with("gate: "), "{:?}", report.notes);
    }
}
