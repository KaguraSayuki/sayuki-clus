use super::diagnose::{find_known, line_before, FailureDiagnosis, FailureRemedy, KnownFailure};
use super::{absolute_input_path, push_flag, push_flag_value, push_optional_value, shell_word};
use crate::run::RunOptions;
use sayuki_core::{Result, SayukiError};

pub(super) const ENERGY_REGEX: &str = r"(?i)TOTAL ENERGY\s+([-+0-9.EeDd]+)";

// g-xTB is a method selected inside the xTB program, not a second executable
// lifecycle. Keep its validation and command differences in this adapter so
// result collection, scheduler behavior, and xcontrol handling remain shared
// with the established GFN path.
fn validate_method(options: &RunOptions) -> Result<()> {
    if let Some(method) = options.xtb_method.as_deref() {
        let normalized = method.trim().to_ascii_lowercase().replace('_', "-");
        if !matches!(normalized.as_str(), "gxtb" | "g-xtb") {
            return Err(SayukiError::new(format!(
                "--xtb-method expects gxtb, got {}",
                method
            )));
        }
    }
    if !options.uses_gxtb() {
        return Ok(());
    }
    if options.xtb_gfn.is_some() {
        return Err(SayukiError::new(
            "--xtb-method gxtb conflicts with --xtb-gfn",
        ));
    }
    if options.xtb_solvent.is_some()
        || options.xtb_solvent_model.is_some()
        || options.xtb_solvent_reference.is_some()
    {
        return Err(SayukiError::new(
            "g-xTB support is currently gas-phase only; remove xTB solvent settings or use raw --xtb-args for an explicitly experimental g-xTB solvent run",
        ));
    }
    Ok(())
}

fn solvent_flag(model: Option<&String>, solvent: Option<&String>) -> Result<Option<&'static str>> {
    let Some(solvent) = solvent else {
        if model.is_some() {
            return Err(SayukiError::new(
                "--xtb-solvent-model requires --xtb-solvent",
            ));
        }
        return Ok(None);
    };
    if solvent.trim().is_empty() {
        return Err(SayukiError::new("--xtb-solvent cannot be empty"));
    }
    match model
        .map(|item| item.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "alpb".to_string())
        .as_str()
    {
        "alpb" => Ok(Some("--alpb")),
        "gbsa" => Ok(Some("--gbsa")),
        other => Err(SayukiError::new(format!(
            "--xtb-solvent-model expects alpb or gbsa, got {}",
            other
        ))),
    }
}

pub(super) fn build_command(options: &RunOptions) -> Result<String> {
    validate_method(options)?;
    let mut command = format!("{} input.xyz", options.xtb_bin.trim());
    if options.uses_gxtb() {
        push_flag(&mut command, "--gxtb");
    }
    push_flag(&mut command, "--opt");
    if let Some(level) = &options.xtb_opt_level {
        if !level.trim().is_empty() {
            command.push(' ');
            command.push_str(&shell_word(level.trim()));
        }
    }
    push_flag_value(&mut command, "--chrg", "{charge}");
    if options.uses_gxtb() && options.uhf.is_none() {
        // In g-xTB, merely passing `--uhf 0` requests an unrestricted
        // wavefunction. The backend-specific placeholder therefore expands to
        // nothing for an ordinary closed shell and to ` --uhf N` for a
        // multiplicity-derived open shell. An explicit global `--uhf 0` still
        // uses the normal placeholder and deliberately forces unrestricted.
        command.push_str("{xtb_open_shell_uhf}");
    } else {
        push_flag_value(&mut command, "--uhf", "{uhf}");
    }
    push_optional_value(&mut command, "--gfn", options.xtb_gfn.as_ref());
    push_optional_value(&mut command, "-a", options.xtb_acc.as_ref());
    push_optional_value(&mut command, "--etemp", options.xtb_etemp.as_ref());
    if let Some(cycles) = options.xtb_cycles {
        push_flag_value(&mut command, "--cycles", &cycles.to_string());
    }
    if let Some(parallel) = options.xtb_parallel {
        push_flag_value(&mut command, "-P", &parallel.to_string());
    }
    if let Some(flag) = solvent_flag(
        options.xtb_solvent_model.as_ref(),
        options.xtb_solvent.as_ref(),
    )? {
        let solvent = options.xtb_solvent.as_ref().expect("solvent checked");
        push_flag_value(&mut command, flag, solvent.trim());
        if let Some(reference) = &options.xtb_solvent_reference {
            if !reference.trim().is_empty() {
                command.push(' ');
                command.push_str(&shell_word(reference.trim()));
            }
        }
    } else if options.xtb_solvent_reference.is_some() {
        return Err(SayukiError::new(
            "--xtb-solvent-reference requires --xtb-solvent",
        ));
    }
    if let Some(input) = &options.xtb_input {
        push_flag_value(&mut command, "--input", &absolute_input_path(input)?);
    }
    push_optional_value(&mut command, "--namespace", options.xtb_namespace.as_ref());
    if options.xtb_strict {
        push_flag(&mut command, "--strict");
    }
    if options.xtb_copy_input {
        push_flag(&mut command, "--copy");
    }
    if options.xtb_no_restart {
        push_flag(&mut command, "--norestart");
    }
    let args = options.xtb_args.trim();
    if !args.is_empty() {
        command.push(' ');
        command.push_str(args);
    }
    Ok(command)
}

// Convergence evidence. This adapter always runs `--opt`, so a frame is finished only
// when xTB prints its own banner for a converged optimization. These lines, and the
// fixtures below, are taken from xTB 6.7.1 logs:
//
//    *** GEOMETRY OPTIMIZATION CONVERGED AFTER 2 ITERATIONS ***
//
// Exit status zero and an `xtbopt.xyz` are not evidence. An optimization that runs
// out of cycles prints
//
//    *** FAILED TO CONVERGE GEOMETRY OPTIMIZATION IN 1000 CYCLES ***
//
// and still leaves its last structure in `xtbopt.xyz`; a later stage that started
// from it would compute everything on a structure that is not a minimum. An SCC that
// does not converge ends the run with `abnormal termination of xtb` and no
// structure; `diagnose` reads the cause from the error block above it. Output with none of these lines holds the frame rather than passing
// it: a missing convergence marker fails, never only a recognized error.
const OPTIMIZATION_CONVERGED: &str = "GEOMETRY OPTIMIZATION CONVERGED";
const OPTIMIZATION_FAILED: &str = "FAILED TO CONVERGE GEOMETRY OPTIMIZATION";
const ABNORMAL_TERMINATION: &str = "abnormal termination of xtb";

// Where an optimization that stopped early left its furthest geometry. xTB 6.7.1
// keeps it in `xtbopt.xyz` and writes no `xtblast.xyz`; other versions write
// `xtblast.xyz`. The caller takes the most recently written of the two, so a file
// left by an earlier attempt in the same frame directory never wins over this one.
pub(super) const LAST_GEOMETRY_FILES: &[&str] = &["xtblast.xyz", "xtbopt.xyz"];

pub(super) fn log_failure(log_text: &str) -> Option<String> {
    if log_text.contains(ABNORMAL_TERMINATION) {
        return Some(match diagnose(log_text) {
            Some(found) => format!("xTB stopped with abnormal termination: {}", found.reason),
            None => "xTB stopped with abnormal termination".to_string(),
        });
    }
    if log_text.contains(OPTIMIZATION_FAILED) {
        return Some("xTB optimization did not converge".to_string());
    }
    if !log_text.contains(OPTIMIZATION_CONVERGED) {
        return Some(
            "xTB printed no GEOMETRY OPTIMIZATION CONVERGED line, so the structure is not known to be converged"
                .to_string(),
        );
    }
    None
}

const KNOWN_FAILURES: &[KnownFailure] = &[
    KnownFailure {
        text: OPTIMIZATION_FAILED,
        advice: "The optimization ran out of cycles. Continue from its last geometry, or raise [xtb].cycles.",
        remedy: FailureRemedy::ContinueFromLastGeometry,
    },
    KnownFailure {
        text: "SCF not converged",
        advice: "The SCC did not converge. Check the charge and multiplicity, or raise [xtb].etemp, then rerun.",
        remedy: FailureRemedy::ChangeSettings,
    },
];

// xTB 6.7.1 prints its error stack in a fenced block just above the termination line:
//
//    ########################################################################
//    [ERROR] Program stopped due to fatal error
//    -2- Single point calculation terminated
//    -1- tblite_calculator_singlepoint: SCF not converged in 250 cycles
//    ########################################################################
//    abnormal termination of xtb
//
// The stack counts down to `-1-`, the error that started it, so for an error the
// table does not know, the last line inside the fence is the cause.
const ERROR_BLOCK_FRAMING: &[&str] = &["########", "[ERROR] Program stopped"];

pub(super) fn diagnose(log_text: &str) -> Option<FailureDiagnosis> {
    find_known(log_text, KNOWN_FAILURES)
        .or_else(|| line_before(log_text, ABNORMAL_TERMINATION, ERROR_BLOCK_FRAMING))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Lines copied from xTB 6.7.1 logs.
    const CONVERGED: &str = "   *** GEOMETRY OPTIMIZATION CONVERGED AFTER 2 ITERATIONS ***\nnormal termination of xtb\n";
    const OUT_OF_CYCLES: &str =
        "   *** FAILED TO CONVERGE GEOMETRY OPTIMIZATION IN 1000 CYCLES ***\n";
    const ABNORMAL: &str = "abnormal termination of xtb\n";
    const FENCE: &str =
        "########################################################################\n";

    fn error_block(cause: &str) -> String {
        format!("{FENCE}[ERROR] Program stopped due to fatal error\n-2- Single point calculation terminated\n{cause}\n{FENCE}{ABNORMAL}")
    }

    #[test]
    fn only_a_converged_banner_finishes_an_optimization() {
        assert_eq!(log_failure(CONVERGED), None);
        assert_eq!(
            log_failure(OUT_OF_CYCLES).as_deref(),
            Some("xTB optimization did not converge")
        );
        assert!(log_failure(ABNORMAL)
            .unwrap()
            .starts_with("xTB stopped with abnormal termination"));
        // An energy and a clean exit are not evidence of a converged structure.
        let silent = "          | TOTAL ENERGY               -5.069000 Eh   |\n";
        assert!(log_failure(silent)
            .unwrap()
            .contains("not known to be converged"));
    }

    #[test]
    fn an_optimization_out_of_cycles_can_continue_from_its_last_geometry() {
        let found = diagnose(OUT_OF_CYCLES).unwrap();
        assert_eq!(found.remedy, FailureRemedy::ContinueFromLastGeometry);
        assert_eq!(
            found.reason,
            "FAILED TO CONVERGE GEOMETRY OPTIMIZATION IN 1000 CYCLES"
        );
    }

    #[test]
    fn an_scc_failure_is_read_from_the_error_block() {
        let log = error_block("-1- tblite_calculator_singlepoint: SCF not converged in 250 cycles");
        let found = diagnose(&log).unwrap();
        assert_eq!(
            found.reason,
            "tblite_calculator_singlepoint: SCF not converged in 250 cycles"
        );
        assert_eq!(found.remedy, FailureRemedy::ChangeSettings);
        assert_eq!(
            log_failure(&log).as_deref(),
            Some("xTB stopped with abnormal termination: tblite_calculator_singlepoint: SCF not converged in 250 cycles")
        );
    }

    #[test]
    fn an_unknown_fatal_error_reports_the_cause_inside_the_fence() {
        let found = diagnose(&error_block("-1- some_routine: a complaint no table knows")).unwrap();
        assert_eq!(found.reason, "some_routine: a complaint no table knows");
        assert_eq!(found.remedy, FailureRemedy::Unknown);
    }
}
