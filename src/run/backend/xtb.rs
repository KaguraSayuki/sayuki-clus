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
