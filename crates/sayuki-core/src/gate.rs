//! The convergence gate (docs/v1-overhaul.zh.md, section 7.1): one structure, one
//! step, one state.
//!
//! `Evidence::verdict` says whether the program showed convergence. A converged
//! structure then goes through the suspicious checks below; any finding makes it
//! `suspicious`, which holds it from the next step until a person accepts it with a
//! reason. Unconverged and failed structures are never checked further, because
//! nothing about them can let them through.
//!
//! The checks report evidence and decide nothing about chemistry: SayukiClus does
//! not choose spin states, broken-symmetry solutions, or functionals. Each check
//! can be turned off or given another threshold in the job.

use crate::evidence::{Evidence, Stability, StructureState, Task, Verdict};
use crate::thermo::{missing_modes, missing_modes_message};
use crate::topology::{compare, BondRules};
use crate::xyz::Atom;
use crate::Result;
use serde::{Deserialize, Serialize};

/// `<S²>` may differ from S(S+1) by this much before the check holds a structure.
/// UB3LYP on the allyl radical gives 0.7804 against 0.75 and passes; UHF gives
/// 0.9594 and is held.
pub const DEFAULT_SPIN_TOLERANCE: f64 = 0.1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CheckSettings {
    pub topology: bool,
    #[serde(default)]
    pub protected_centers: Vec<usize>,
    pub bonds: BondRules,
    /// Hold minima that have an imaginary frequency.
    pub imaginary: bool,
    /// Imaginary modes smaller in magnitude than this, in cm⁻¹, are ignored. Zero,
    /// the default, counts every one.
    pub imaginary_cutoff_cm: f64,
    /// `None` turns the spin check off.
    pub spin_tolerance: Option<f64>,
    /// Read a stability result when the template asked for one.
    pub stability: bool,
}

impl Default for CheckSettings {
    fn default() -> Self {
        Self {
            topology: true,
            protected_centers: Vec::new(),
            bonds: BondRules::default(),
            imaginary: true,
            imaginary_cutoff_cm: 0.0,
            spin_tolerance: Some(DEFAULT_SPIN_TOLERANCE),
            stability: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Check {
    Topology,
    Stereo,
    Imaginary,
    Spin,
    Stability,
    /// A frequency table with fewer modes than the molecule has.
    Modes,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub check: Check,
    pub message: String,
}

/// What the checks look at for one structure.
pub struct GateInput<'a> {
    pub task: Task,
    pub multiplicity: i32,
    /// The structure as it entered the step.
    pub reference: &'a [Atom],
    /// The structure the step produced.
    pub result: &'a [Atom],
    pub evidence: &'a Evidence,
}

/// Runs the suspicious checks on a converged structure.
///
/// A result whose atoms differ from the input's is an error: it means the engine
/// paired the wrong files, not that the chemistry changed.
pub fn findings(input: &GateInput<'_>, settings: &CheckSettings) -> Result<Vec<Finding>> {
    let mut found = Vec::new();
    // Bonds change only where geometry changes, and CREST's conformers are new
    // geometries too. The comparison runs for every step that writes one.
    let changes = compare(input.reference, input.result, &settings.bonds)?;
    if settings.topology {
        found.extend(changes.describe().into_iter().map(|message| Finding {
            check: Check::Topology,
            message,
        }));
    }
    for &center in &settings.protected_centers {
        if let Some(message) =
            crate::topology::stereo_problem(input.reference, input.result, center, &settings.bonds)
        {
            found.push(Finding {
                check: Check::Stereo,
                message,
            });
        }
    }
    if settings.imaginary && input.task.targets_minimum() {
        let imaginary = input
            .evidence
            .imaginary_frequencies()
            .into_iter()
            .filter(|value| -value > settings.imaginary_cutoff_cm)
            .collect::<Vec<_>>();
        if let Some(lowest) = imaginary.first() {
            found.push(Finding {
                check: Check::Imaginary,
                message: format!(
                    "{} imaginary frequenc{}, lowest {:.1} cm-1",
                    imaginary.len(),
                    if imaginary.len() == 1 { "y" } else { "ies" },
                    lowest
                ),
            });
        }
    }
    // A frequency table short of modes would leave their zero-point energy out
    // of G (issue #34). It holds the structure rather than failing it, so a person
    // who ran a partial Hessian on purpose can accept it with that reason. It has
    // no setting: a full table is what every frequency step asks for.
    if input.task.has_frequencies() {
        if let Some((modes, expected)) =
            missing_modes(input.result.len(), &input.evidence.frequencies_cm)
        {
            found.push(Finding {
                check: Check::Modes,
                message: missing_modes_message(input.result.len(), modes, expected),
            });
        }
    }
    if let (Some(tolerance), Some(s2)) = (settings.spin_tolerance, input.evidence.s2) {
        let spin = f64::from((input.multiplicity - 1).max(0)) / 2.0;
        let ideal = spin * (spin + 1.0);
        if (s2 - ideal).abs() > tolerance {
            found.push(Finding {
                check: Check::Spin,
                message: format!(
                    "<S**2> {s2:.4}, expected {ideal:.4} for multiplicity {}",
                    input.multiplicity
                ),
            });
        }
    }
    if settings.stability && input.evidence.stability == Some(Stability::Unstable) {
        found.push(Finding {
            check: Check::Stability,
            message: "the wavefunction stability check found an instability".to_string(),
        });
    }
    Ok(found)
}

/// The state and the reasons a person reads for it.
pub fn decide(verdict: &Verdict, findings: &[Finding]) -> (StructureState, Vec<String>) {
    match verdict {
        Verdict::Failed(reason) => (StructureState::Failed, vec![reason.clone()]),
        Verdict::Unconverged(reason) => (StructureState::Unconverged, vec![reason.clone()]),
        Verdict::Converged if findings.is_empty() => (StructureState::Converged, Vec::new()),
        Verdict::Converged => (
            StructureState::Suspicious,
            findings
                .iter()
                .map(|finding| finding.message.clone())
                .collect(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evidence::Evidence;

    fn atom(symbol: &str, z: f64) -> Atom {
        Atom {
            symbol: symbol.to_string(),
            x: 0.0,
            y: 0.0,
            z,
            extra: Vec::new(),
        }
    }

    fn gate(task: Task, multiplicity: i32, result_z: f64, evidence: &Evidence) -> Vec<Finding> {
        let reference = vec![atom("C", 0.0), atom("C", 1.53)];
        let result = vec![atom("C", 0.0), atom("C", result_z)];
        findings(
            &GateInput {
                task,
                multiplicity,
                reference: &reference,
                result: &result,
                evidence,
            },
            &CheckSettings::default(),
        )
        .unwrap()
    }

    #[test]
    fn a_clean_minimum_passes() {
        let evidence = Evidence {
            frequencies_cm: vec![910.7, 1200.0],
            ..Evidence::default()
        };
        assert!(gate(Task::Optfreq, 1, 1.54, &evidence).is_empty());
    }

    #[test]
    fn each_check_holds_what_it_should() {
        let saddle = Evidence {
            frequencies_cm: vec![-303.7296, 910.6783],
            ..Evidence::default()
        };
        let found = gate(Task::Optfreq, 1, 1.54, &saddle);
        assert_eq!(found[0].check, Check::Imaginary);
        assert_eq!(
            found[0].message,
            "1 imaginary frequency, lowest -303.7 cm-1"
        );
        // A single point is not a minimum search.
        assert!(gate(Task::Sp, 1, 1.54, &saddle).is_empty());

        let broken = gate(Task::Opt, 1, 2.2, &Evidence::default());
        assert_eq!(broken[0].check, Check::Topology);

        let contaminated = Evidence {
            s2: Some(0.9594),
            ..Evidence::default()
        };
        assert_eq!(gate(Task::Sp, 2, 1.54, &contaminated)[0].check, Check::Spin);
        let fine = Evidence {
            s2: Some(0.7804),
            ..Evidence::default()
        };
        assert!(gate(Task::Sp, 2, 1.54, &fine).is_empty());

        let unstable = Evidence {
            stability: Some(Stability::Unstable),
            ..Evidence::default()
        };
        assert_eq!(
            gate(Task::Sp, 1, 1.54, &unstable)[0].check,
            Check::Stability
        );
    }

    #[test]
    fn decide_keeps_convergence_ahead_of_checks() {
        let finding = Finding {
            check: Check::Imaginary,
            message: "1 imaginary frequency".to_string(),
        };
        assert_eq!(
            decide(&Verdict::Converged, std::slice::from_ref(&finding)).0,
            StructureState::Suspicious
        );
        assert_eq!(
            decide(&Verdict::Converged, &[]).0,
            StructureState::Converged
        );
        let unconverged = Verdict::Unconverged("ran out of cycles".to_string());
        assert_eq!(
            decide(&unconverged, &[finding]),
            (
                StructureState::Unconverged,
                vec!["ran out of cycles".to_string()]
            )
        );
    }

    // A frequency step whose table is short of modes is held, not failed, so a
    // partial Hessian run on purpose can be accepted (issue #34).
    #[test]
    fn a_frequency_table_short_of_modes_is_held() {
        let water = vec![atom("O", 0.0), atom("H", 0.96), atom("H", -0.96)];
        let check = |frequencies: Vec<f64>, task: Task| {
            let evidence = Evidence {
                frequencies_cm: frequencies,
                ..Evidence::default()
            };
            findings(
                &GateInput {
                    task,
                    multiplicity: 1,
                    reference: &water,
                    result: &water,
                    evidence: &evidence,
                },
                &CheckSettings {
                    topology: false,
                    ..CheckSettings::default()
                },
            )
            .unwrap()
        };
        let found = check(vec![1595.0], Task::Freq);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].check, Check::Modes);
        assert!(found[0]
            .message
            .starts_with("the frequency table has 1 vibrational mode"));
        assert!(check(vec![1595.0, 3657.0, 3756.0], Task::Optfreq).is_empty());
        assert!(check(Vec::new(), Task::Sp).is_empty());
    }
}
