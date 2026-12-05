use super::diagnose::{find_known, FailureDiagnosis, FailureRemedy, KnownFailure};
use super::{absolute_input_path, push_flag, push_flag_value, push_optional_value, shell_word};
use crate::run::RunOptions;
use crate::{Result, SayukiError};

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
// when xTB prints its own banner for a converged optimization:
//
//    *** GEOMETRY OPTIMIZATION CONVERGED AFTER 12 ITERATIONS ***
//
// Exit status zero and an `xtbopt.xyz` are not evidence. A job that runs out of
// cycles still leaves its last structure behind, and a later stage that starts from
// it computes everything after it on a structure that is not a minimum. xTB names
// that case with
//
//    *** FAILED TO CONVERGE GEOMETRY OPTIMIZATION IN 3 ITERATIONS ***
//
// and writes the last geometry to `xtblast.xyz`. Output with neither line, such as a
// version that words them differently, holds the frame rather than passing it: the
// rule is that a missing convergence marker fails, never that an error marker is
// required. Confirm both lines against real logs from each xTB version in use.
const OPTIMIZATION_CONVERGED: &str = "GEOMETRY OPTIMIZATION CONVERGED";
const OPTIMIZATION_FAILED: &str = "FAILED TO CONVERGE GEOMETRY OPTIMIZATION";

// The furthest geometry of an optimization that stopped early, newest first. A file
// left by an earlier attempt in the same frame directory is still a structure this
// frame reached, so reusing one is safe.
pub(super) const LAST_GEOMETRY_FILES: &[&str] = &["xtblast.xyz", "xtbopt.xyz"];

pub(super) fn log_failure(log_text: &str) -> Option<String> {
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

const KNOWN_FAILURES: &[KnownFailure] = &[KnownFailure {
    text: OPTIMIZATION_FAILED,
    advice: "The optimization ran out of cycles. Continue from its last geometry, or raise [xtb].cycles.",
    remedy: FailureRemedy::ContinueFromLastGeometry,
}];

pub(super) fn diagnose(log_text: &str) -> Option<FailureDiagnosis> {
    find_known(log_text, KNOWN_FAILURES)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONVERGED: &str = "   *** GEOMETRY OPTIMIZATION CONVERGED AFTER 12 ITERATIONS ***\n          | TOTAL ENERGY               -5.070544 Eh   |\n";
    const OUT_OF_CYCLES: &str = "   *** FAILED TO CONVERGE GEOMETRY OPTIMIZATION IN 3 ITERATIONS ***\n          | TOTAL ENERGY               -5.069000 Eh   |\n";

    #[test]
    fn only_a_converged_banner_finishes_an_optimization() {
        assert_eq!(log_failure(CONVERGED), None);
        assert_eq!(
            log_failure(OUT_OF_CYCLES).as_deref(),
            Some("xTB optimization did not converge")
        );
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
        assert!(found.reason.starts_with("*** FAILED TO CONVERGE"));
    }
}
