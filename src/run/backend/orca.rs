use super::{generated_input_path, shell_word, FrameSpinState};
use crate::run::RunOptions;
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

fn build_input(options: &RunOptions, spin: FrameSpinState) -> Result<String> {
    validate_options(options)?;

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

pub(super) fn build_command(options: &RunOptions) -> Result<String> {
    let input = generated_input_path(&options.orca_input, "--orca-input-name")?;
    let mut command = options.orca_bin.trim().to_string();
    if command.is_empty() {
        return Err(SayukiError::new("--orca-bin cannot be empty"));
    }
    command.push(' ');
    command.push_str(&shell_word(&input.to_string_lossy()));
    Ok(command)
}

pub(super) fn log_failure(log_text: &str) -> Option<String> {
    if log_text.contains("ORCA finished by error termination")
        || log_text.contains("ORCA finished by error")
    {
        Some("ORCA reported error termination".to_string())
    } else {
        None
    }
}

pub(super) fn input_files(
    options: &RunOptions,
    spin: FrameSpinState,
) -> Result<Vec<(PathBuf, String)>> {
    Ok(vec![(
        generated_input_path(&options.orca_input, "--orca-input-name")?,
        build_input(options, spin)?,
    )])
}
