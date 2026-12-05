use super::diagnose::{find_known, line_before, FailureDiagnosis, FailureRemedy, KnownFailure};
use super::{generated_input_path, render_input_template, shell_word, FrameSpinState};
use crate::run::RunOptions;
use crate::text_file::read_user_text;
use crate::xyz::Frame;
use crate::{Result, SayukiError};
use std::path::{Path, PathBuf};

pub(super) const ENERGY_REGEX: &str = r"(?i)FINAL SINGLE POINT ENERGY\s+([-+0-9.EeDd]+)";

fn keywords_with_xyzfile(keywords: &str) -> String {
    let trimmed = keywords.trim();
    if trimmed
        .split_whitespace()
        .any(|item| item.eq_ignore_ascii_case("xyzfile"))
    {
        trimmed.to_string()
    } else if trimmed.is_empty() {
        "XYZFILE".to_string()
    } else {
        format!("{} XYZFILE", trimmed)
    }
}

pub(super) fn validate_options(options: &RunOptions) -> Result<()> {
    if matches!(options.orca_pal, Some(0)) {
        return Err(SayukiError::new("--orca-pal must be positive"));
    }
    generated_input_path(&options.orca_input, "--orca-input-name")?;
    Ok(())
}

fn build_input(options: &RunOptions, frame: &Frame, spin: FrameSpinState) -> Result<String> {
    validate_options(options)?;

    if let Some(template_path) = &options.orca_template {
        let template = read_user_text(template_path)
            .map_err(|err| {
                SayukiError::new(format!(
                    "failed to read ORCA template {}: {}",
                    template_path.display(),
                    err
                ))
            })?
            .text;
        return Ok(render_input_template(
            &template,
            Some(frame),
            spin,
            &[
                ("keywords", keywords_with_xyzfile(&options.orca_keywords)),
                ("blocks", options.orca_blocks.clone()),
                (
                    "pal",
                    options
                        .orca_pal
                        .map(|value| value.to_string())
                        .unwrap_or_default(),
                ),
            ],
        ));
    }

    let mut text = String::new();
    text.push_str("! ");
    text.push_str(&keywords_with_xyzfile(&options.orca_keywords));
    text.push('\n');
    if let Some(nprocs) = options.orca_pal {
        text.push_str(&format!("%pal nprocs {} end\n", nprocs));
    }
    let blocks = options.orca_blocks.trim();
    if !blocks.is_empty() {
        text.push_str(blocks);
        if !blocks.ends_with('\n') {
            text.push('\n');
        }
    }
    text.push_str(&format!(
        "* xyzfile {} {} input.xyz\n",
        spin.charge, spin.multiplicity
    ));
    Ok(text)
}

// ORCA stops a parallel run unless it was started by full pathname, so a bare name
// from PATH has to become one. The shell does this, because `[orca].setup` or a
// scheduler prelude may only put ORCA on PATH on the compute node. `|| echo` keeps
// the shell's plain "not found" error when the lookup fails. Custom commands and
// explicit paths, including `$ORCA_HOME/orca`, pass through unchanged.
//
// Resume compares rendered commands, so frames that finished under the older bare
// `orca input` form run again once after this change.
fn program_word(bin: &str) -> String {
    let bare_name = !bin.is_empty()
        && bin
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | '+'));
    if bare_name {
        format!("\"$(command -v {bin} || echo {bin})\"")
    } else {
        bin.to_string()
    }
}

pub(super) fn build_command(options: &RunOptions) -> Result<String> {
    let input = generated_input_path(&options.orca_input, "--orca-input-name")?;
    let bin = options.orca_bin.trim();
    if bin.is_empty() {
        return Err(SayukiError::new("--orca-bin cannot be empty"));
    }
    let mut command = program_word(bin);
    command.push(' ');
    command.push_str(&shell_word(&input.to_string_lossy()));
    Ok(command)
}

// Text from ORCA's own messages; see `diagnose` in the Gaussian adapter for the rule.
const KNOWN_FAILURES: &[KnownFailure] = &[
    KnownFailure {
        text: "-> impossible",
        advice: "The charge and multiplicity do not fit this structure's electron count. Correct them, then rerun.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "SCF NOT CONVERGED",
        advice: "The SCF did not converge. Add SlowConv or KDIIS to the ! line in the ORCA template, then rerun.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "NOT FULLY CONVERGED",
        advice: "The SCF did not converge. Add SlowConv or KDIIS to the ! line in the ORCA template, then rerun.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "reached the maximum number of optimization cycles",
        advice: "The optimization ran out of cycles. Continue from its last geometry.",
        remedy: FailureRemedy::ContinueFromLastGeometry,
    },
    KnownFailure {
        text: "UNRECOGNIZED OR DUPLICATED KEYWORD",
        advice: "ORCA could not read the ! line. Check its keywords in the ORCA template.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "INPUT ERROR",
        advice: "ORCA could not read its input. Check the ORCA template.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "increase MaxCore",
        advice: "ORCA ran out of memory. Raise %maxcore in the ORCA template and memory_per_job together.",
        remedy: FailureRemedy::ChangeSettings,
    },
];

const TERMINATION_BOOKKEEPING: &[&str] = &["ORCA finished by error", "Calling Command", "[file "];

pub(super) fn diagnose(log_text: &str) -> Option<FailureDiagnosis> {
    find_known(log_text, KNOWN_FAILURES)
        .or_else(|| line_before(log_text, "ORCA finished by error", TERMINATION_BOOKKEEPING))
}

// Convergence evidence. A frame is finished only when ORCA says so itself:
//
//    ****ORCA TERMINATED NORMALLY****
//
// and, for an optimization, also
//
//    ***        THE OPTIMIZATION HAS CONVERGED     ***
//
// with the optimized structure in the result XYZ. ORCA runs on after some failures:
// an optimization out of cycles prints "reached the maximum number of optimization
// cycles" and still terminates normally, and an SCF that does not converge can be
// carried into the next geometry step. Exit status zero is therefore not evidence,
// and neither is a result XYZ, which ORCA rewrites after every optimization cycle.
// Output with none of these lines holds the frame instead of passing it. Confirm
// every line against real logs from each ORCA version in use.
const NORMAL_TERMINATION: &str = "ORCA TERMINATED NORMALLY";
const OPTIMIZATION_CONVERGED: &str = "THE OPTIMIZATION HAS CONVERGED";
const OPTIMIZATION_OUT_OF_CYCLES: &str = "reached the maximum number of optimization cycles";
const OPTIMIZATION_BANNER: &str = "Geometry Optimization Run";
const SCF_CONVERGED: &str = "SCF CONVERGED AFTER";
const SCF_NOT_CONVERGED: &[&str] = &["SCF NOT CONVERGED", "NOT FULLY CONVERGED"];

// Whether the job optimized the geometry, read from its log rather than from the
// options, because a template can write any ! line and a worker spec does not carry
// the keywords. ORCA echoes its input as `|  1> ! B97-3c Opt XYZFILE`, and prints the
// banner above when the optimizer starts. Opt, TightOpt, COpt, OptTS and OptH all
// either start or end with "opt"; no single-point keyword does.
fn runs_optimization(log_text: &str) -> bool {
    log_text.contains(OPTIMIZATION_BANNER)
        || log_text.lines().any(|line| {
            echoed_keywords(line).is_some_and(|keywords| {
                keywords.split_whitespace().any(|word| {
                    let word = word.to_ascii_lowercase();
                    word.starts_with("opt") || word.ends_with("opt")
                })
            })
        })
}

fn echoed_keywords(line: &str) -> Option<&str> {
    let (_, input) = line.trim_start().strip_prefix('|')?.split_once('>')?;
    input.trim_start().strip_prefix('!')
}

// The SCF of the last geometry decides. One that needed a second attempt earlier in
// an optimization does not matter once a later one converged, but a final energy
// from an unconverged SCF is not a result. No SCF line at all leaves the decision to
// the termination checks.
fn last_scf_failed(log_text: &str) -> bool {
    log_text
        .lines()
        .rev()
        .find_map(|line| {
            if SCF_NOT_CONVERGED.iter().any(|text| line.contains(text)) {
                Some(true)
            } else if line.contains(SCF_CONVERGED) {
                Some(false)
            } else {
                None
            }
        })
        .unwrap_or(false)
}

pub(super) fn log_failure(log_text: &str, result_path: &Path) -> Option<String> {
    if log_text.contains("ORCA finished by error") {
        return Some(match diagnose(log_text) {
            Some(found) => format!("ORCA reported error termination: {}", found.reason),
            None => "ORCA reported error termination".to_string(),
        });
    }
    if last_scf_failed(log_text) {
        return Some("ORCA's last SCF did not converge".to_string());
    }
    let optimization = runs_optimization(log_text);
    if optimization && log_text.contains(OPTIMIZATION_OUT_OF_CYCLES) {
        return Some("ORCA optimization did not converge".to_string());
    }
    if !log_text.contains(NORMAL_TERMINATION) {
        return Some(
            "ORCA printed no ORCA TERMINATED NORMALLY line, so the job is not known to have finished"
                .to_string(),
        );
    }
    if optimization {
        if !log_text.contains(OPTIMIZATION_CONVERGED) {
            return Some(
                "ORCA printed no THE OPTIMIZATION HAS CONVERGED line, so the structure is not known to be converged"
                    .to_string(),
            );
        }
        if !result_path.exists() {
            return Some(format!(
                "ORCA optimization left no {}",
                result_path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| result_path.display().to_string())
            ));
        }
    }
    None
}

// Single points may finish without a result XYZ, and then the input geometry is the
// result. An optimization never may: `log_failure` holds it first.
pub(super) fn uses_input_geometry(log_text: &str) -> bool {
    !runs_optimization(log_text)
}

pub(super) fn input_files(
    options: &RunOptions,
    frame: &Frame,
    spin: FrameSpinState,
) -> Result<Vec<(PathBuf, String)>> {
    Ok(vec![(
        generated_input_path(&options.orca_input, "--orca-input-name")?,
        build_input(options, frame, spin)?,
    )])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const ECHO_OPT: &str = "|  1> ! B97-3c Opt XYZFILE\n|  2> %pal nprocs 4 end\n";
    const ECHO_SP: &str = "|  1> ! B97-3c XYZFILE\n";
    const SCF_OK: &str = "               *           SCF CONVERGED AFTER  13 CYCLES          *\n";
    const SCF_BAD: &str = "               *           SCF NOT CONVERGED AFTER 125 CYCLES      *\n";
    const HURRAY: &str = "                    ***        THE OPTIMIZATION HAS CONVERGED     ***\n";
    const NORMAL: &str = "                             ****ORCA TERMINATED NORMALLY****\n";

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sayuki-orca-unit-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn optimization_needs_its_converged_banner_and_result() {
        let dir = scratch("opt");
        let result = dir.join("orca.xyz");
        let converged = format!("{ECHO_OPT}{SCF_OK}{HURRAY}{NORMAL}");
        assert!(log_failure(&converged, &result)
            .unwrap()
            .contains("left no orca.xyz"));
        fs::write(&result, "1\n\nH 0 0 0\n").unwrap();
        assert_eq!(log_failure(&converged, &result), None);

        let out_of_cycles = format!(
            "{ECHO_OPT}{SCF_OK}The optimization did not converge but reached the maximum number of optimization cycles.\n{NORMAL}"
        );
        assert_eq!(
            log_failure(&out_of_cycles, &result).as_deref(),
            Some("ORCA optimization did not converge")
        );
        let silent = format!("{ECHO_OPT}{SCF_OK}{NORMAL}");
        assert!(log_failure(&silent, &result)
            .unwrap()
            .contains("not known to be converged"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn single_point_needs_normal_termination_and_a_converged_last_scf() {
        let missing = Path::new("/nonexistent/orca.xyz");
        assert_eq!(
            log_failure(&format!("{ECHO_SP}{SCF_OK}{NORMAL}"), missing),
            None
        );
        assert!(uses_input_geometry(&format!("{ECHO_SP}{SCF_OK}{NORMAL}")));
        assert!(log_failure(&format!("{ECHO_SP}{SCF_OK}"), missing)
            .unwrap()
            .contains("not known to have finished"));
        assert_eq!(
            log_failure(&format!("{ECHO_SP}{SCF_BAD}{NORMAL}"), missing).as_deref(),
            Some("ORCA's last SCF did not converge")
        );
        // A struggling SCF early in an optimization does not matter once a later one converged.
        assert_eq!(
            log_failure(&format!("{ECHO_SP}{SCF_BAD}{SCF_OK}{NORMAL}"), missing),
            None
        );
    }

    #[test]
    fn optimization_is_read_from_the_echoed_keywords_or_the_optimizer_banner() {
        assert!(runs_optimization("|  1> ! r2SCAN-3c TightOpt Freq\n"));
        assert!(runs_optimization("|  3> !OptTS\n"));
        assert!(runs_optimization("       * Geometry Optimization Run *\n"));
        assert!(!runs_optimization(
            "|  1> ! DLPNO-CCSD(T) def2-TZVP TightSCF\n"
        ));
        assert!(!runs_optimization(
            "Opt keyword mentioned outside the input echo\n"
        ));
    }
}
