use super::{absolute_input_path, push_flag, push_flag_value, push_optional_value, shell_word};
use crate::run::RunOptions;
use crate::{Result, SayukiError};

pub(super) const ENERGY_REGEX: &str = r"(?i)TOTAL ENERGY\s+([-+0-9.EeDd]+)";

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
    let mut command = format!("{} input.xyz --opt", options.xtb_bin.trim());
    if let Some(level) = &options.xtb_opt_level {
        if !level.trim().is_empty() {
            command.push(' ');
            command.push_str(&shell_word(level.trim()));
        }
    }
    push_flag_value(&mut command, "--chrg", "{charge}");
    push_flag_value(&mut command, "--uhf", "{uhf}");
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
