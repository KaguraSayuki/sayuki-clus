use super::diagnose::{find_known, line_before, FailureDiagnosis, FailureRemedy, KnownFailure};
use super::{generated_input_path, render_input_template, shell_word, FrameSpinState};
use crate::run::RunOptions;
use crate::text_file::read_user_text;
use crate::xyz::Frame;
use crate::{Result, SayukiError};
use std::path::PathBuf;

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

pub(super) fn log_failure(log_text: &str) -> Option<String> {
    if !log_text.contains("ORCA finished by error") {
        return None;
    }
    Some(match diagnose(log_text) {
        Some(found) => format!("ORCA reported error termination: {}", found.reason),
        None => "ORCA reported error termination".to_string(),
    })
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
