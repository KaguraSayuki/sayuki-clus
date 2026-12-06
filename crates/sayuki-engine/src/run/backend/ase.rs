use super::{generated_input_path, shell_word};
use crate::run::RunOptions;
use sayuki_core::{Result, SayukiError};
use std::fs;
use std::path::PathBuf;

pub(super) const ENERGY_REGEX: &str = r"(?i)\bASE_ENERGY\s*[:=]\s*([-+0-9.EeDd]+)";

pub(super) fn script_frame_name(options: &RunOptions) -> Result<PathBuf> {
    let Some(script) = &options.ase_script else {
        return Err(SayukiError::new(
            "--ase-script is required for --backend ase",
        ));
    };
    let Some(name) = script.file_name().and_then(|name| name.to_str()) else {
        return Err(SayukiError::new("--ase-script must point to a file"));
    };
    generated_input_path(name, "--ase-script")
}

pub(super) fn validate_options(options: &RunOptions) -> Result<()> {
    if options.ase_python.trim().is_empty() {
        return Err(SayukiError::new("--ase-python cannot be empty"));
    }
    let Some(script) = &options.ase_script else {
        return Err(SayukiError::new(
            "--ase-script is required for --backend ase",
        ));
    };
    if !script.is_file() {
        return Err(SayukiError::new(format!(
            "--ase-script not found or not a file: {}",
            script.display()
        )));
    }
    generated_input_path(&options.ase_result, "--ase-result")?;
    script_frame_name(options)?;
    Ok(())
}

pub(super) fn build_command(options: &RunOptions) -> Result<String> {
    validate_options(options)?;
    let script_name = script_frame_name(options)?;
    let mut command = String::new();
    // Command placeholders are shell-word encoded by the shared final
    // renderer. Do not quote them here: nested quoting would turn a legitimate
    // result filename containing spaces into multiple shell words.
    command.push_str("SAYUKICLUS_INPUT=input.xyz");
    command.push_str(" SAYUKICLUS_OUTPUT={output}");
    command.push_str(" SAYUKICLUS_CHARGE={charge}");
    command.push_str(" SAYUKICLUS_MULTIPLICITY={multiplicity}");
    command.push_str(" SAYUKICLUS_UHF={uhf}");
    command.push_str(" SAYUKICLUS_FRAME_INDEX={index} ");
    command.push_str(options.ase_python.trim());
    command.push(' ');
    command.push_str(&shell_word(&script_name.to_string_lossy()));
    Ok(command)
}

pub(super) fn input_files(options: &RunOptions) -> Result<Vec<(PathBuf, String)>> {
    validate_options(options)?;
    let script = options
        .ase_script
        .as_ref()
        .expect("ASE script validated by validate_options");
    Ok(vec![(
        script_frame_name(options)?,
        fs::read_to_string(script).map_err(|err| {
            SayukiError::new(format!(
                "failed to read --ase-script {}: {}",
                script.display(),
                err
            ))
        })?,
    )])
}

pub(super) fn log_failure(log_text: &str) -> Option<String> {
    if log_text.contains("Traceback (most recent call last)")
        || log_text.contains("ASE_BRIDGE_ERROR")
    {
        Some("ASE bridge reported an unsuccessful calculation".to_string())
    } else {
        None
    }
}
