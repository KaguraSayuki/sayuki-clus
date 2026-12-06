use super::{push_flag, push_flag_value, push_optional_value};
use crate::run::RunOptions;
use sayuki_core::{Result, SayukiError};

fn minimize_enabled(options: &RunOptions) -> bool {
    options.openbabel_minimize
        || options.openbabel_forcefield.is_some()
        || options.openbabel_steps.is_some()
        || options.openbabel_crit.is_some()
        || options.openbabel_sd
        || options.openbabel_newton
        || options.openbabel_log
}

pub(super) fn validate_options(options: &RunOptions) -> Result<()> {
    if options.openbabel_add_hydrogens && options.openbabel_delete_hydrogens {
        return Err(SayukiError::new(
            "--obabel-add-hydrogens and --obabel-delete-hydrogens cannot be used together",
        ));
    }
    if matches!(options.openbabel_steps, Some(0)) {
        return Err(SayukiError::new("--obabel-steps must be positive"));
    }
    if matches!(options.openbabel_crit.as_deref(), Some(value) if value.trim().is_empty()) {
        return Err(SayukiError::new("--obabel-crit cannot be empty"));
    }
    if matches!(
        options.openbabel_forcefield.as_deref(),
        Some(value) if value.trim().is_empty()
    ) {
        return Err(SayukiError::new("--obabel-ff cannot be empty"));
    }
    Ok(())
}

pub(super) fn build_command(options: &RunOptions) -> Result<String> {
    validate_options(options)?;

    let mut command = options.openbabel_bin.trim().to_string();
    if command.is_empty() {
        return Err(SayukiError::new("--obabel-bin cannot be empty"));
    }
    command.push(' ');
    command.push_str("input.xyz");
    push_flag_value(&mut command, "-O", "{output}");
    if options.openbabel_gen3d {
        push_flag(&mut command, "--gen3d");
    }
    if options.openbabel_add_hydrogens {
        push_flag(&mut command, "-h");
    }
    if options.openbabel_delete_hydrogens {
        push_flag(&mut command, "-d");
    }
    if minimize_enabled(options) {
        push_flag(&mut command, "--minimize");
        push_optional_value(&mut command, "--ff", options.openbabel_forcefield.as_ref());
        if let Some(steps) = options.openbabel_steps {
            push_flag_value(&mut command, "--steps", &steps.to_string());
        }
        push_optional_value(&mut command, "--crit", options.openbabel_crit.as_ref());
        if options.openbabel_sd {
            push_flag(&mut command, "--sd");
        }
        if options.openbabel_newton {
            push_flag(&mut command, "--newton");
        }
        if options.openbabel_log {
            push_flag(&mut command, "--log");
        }
    }
    let args = options.openbabel_args.trim();
    if !args.is_empty() {
        command.push(' ');
        command.push_str(args);
    }
    Ok(command)
}

pub(super) fn log_failed(log_text: &str) -> bool {
    log_text.contains("Open Babel Error")
        || log_text.lines().any(|line| {
            let line = line.trim();
            line.starts_with("0 molecule converted") || line.starts_with("0 molecules converted")
        })
}

pub(super) fn log_failure(log_text: &str) -> Option<String> {
    if log_failed(log_text) {
        Some("Open Babel reported no converted molecule".to_string())
    } else {
        None
    }
}
