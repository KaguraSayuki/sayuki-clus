use super::RunOptions;
use crate::xyz::Frame;
use crate::{Result, SayukiError};
use std::env;
use std::path::Path;

const XTB_ENERGY_REGEX: &str = r"(?i)TOTAL ENERGY\s+([-+0-9.EeDd]+)";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunBackend {
    Generic,
    Xtb,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct FrameSpinState {
    pub charge: i32,
    pub multiplicity: i32,
    pub uhf: i32,
}

pub(crate) fn frame_spin_state(options: &RunOptions, frame: &Frame) -> FrameSpinState {
    let charge = options.charge.or(frame.charge).unwrap_or(0);
    let multiplicity = options.multiplicity.or(frame.multiplicity).unwrap_or(1);
    let uhf = options.uhf.unwrap_or_else(|| (multiplicity - 1).max(0));
    FrameSpinState {
        charge,
        multiplicity,
        uhf,
    }
}

fn shell_word(raw: &str) -> String {
    if raw.chars().all(|ch| {
        ch.is_ascii_alphanumeric()
            || matches!(
                ch,
                '_' | '-' | '.' | '/' | ':' | '+' | '=' | ',' | '{' | '}'
            )
    }) {
        return raw.to_string();
    }
    format!("'{}'", raw.replace('\'', "'\\''"))
}

fn push_flag(command: &mut String, flag: &str) {
    command.push(' ');
    command.push_str(flag);
}

fn push_flag_value(command: &mut String, flag: &str, value: &str) {
    command.push(' ');
    command.push_str(flag);
    command.push(' ');
    command.push_str(&shell_word(value));
}

fn push_optional_value(command: &mut String, flag: &str, value: Option<&String>) {
    if let Some(value) = value {
        if !value.trim().is_empty() {
            push_flag_value(command, flag, value.trim());
        }
    }
}

fn absolute_input_path(path: &Path) -> Result<String> {
    if path.is_absolute() {
        return Ok(path.to_string_lossy().to_string());
    }
    Ok(env::current_dir()?.join(path).to_string_lossy().to_string())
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

fn build_xtb_command(options: &RunOptions) -> Result<String> {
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

pub(crate) fn resolve_run_options(options: &RunOptions) -> Result<RunOptions> {
    if options.jobs == 0 {
        return Err(SayukiError::new("--jobs must be positive"));
    }

    let mut resolved = options.clone();
    match resolved.backend {
        RunBackend::Generic => {}
        RunBackend::Xtb => {
            if resolved.command_template.trim().is_empty() {
                resolved.command_template = build_xtb_command(&resolved)?;
            }
            if resolved.result_xyz == "input.xyz" {
                resolved.result_xyz = "xtbopt.xyz".to_string();
            }
            if resolved.energy_regex.is_none() {
                resolved.energy_regex = Some(XTB_ENERGY_REGEX.to_string());
            }
        }
    }

    if resolved.command_template.trim().is_empty() {
        return Err(SayukiError::new(
            "--command is required unless a backend preset supplies one",
        ));
    }

    Ok(resolved)
}

pub(crate) fn render_command(
    template: &str,
    frame_dir: &Path,
    index: usize,
    result_xyz: &str,
    spin: FrameSpinState,
) -> String {
    template
        .replace("{input}", "input.xyz")
        .replace("{output}", result_xyz)
        .replace("{index}", &index.to_string())
        .replace("{frame}", &index.to_string())
        .replace("{workdir}", &frame_dir.to_string_lossy())
        .replace("{charge}", &spin.charge.to_string())
        .replace("{multiplicity}", &spin.multiplicity.to_string())
        .replace("{mult}", &spin.multiplicity.to_string())
        .replace("{uhf}", &spin.uhf.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xtb_backend_supplies_command_result_and_energy_regex() {
        let options = RunOptions {
            backend: RunBackend::Xtb,
            xtb_opt_level: Some("tight".to_string()),
            xtb_gfn: Some("2".to_string()),
            xtb_acc: Some("0.5".to_string()),
            xtb_etemp: Some("500".to_string()),
            xtb_cycles: Some(200),
            xtb_parallel: Some(4),
            xtb_solvent_model: Some("alpb".to_string()),
            xtb_solvent: Some("water".to_string()),
            xtb_solvent_reference: Some("bar1M".to_string()),
            xtb_namespace: Some("sayuki".to_string()),
            xtb_strict: true,
            xtb_args: "--gfn 2".to_string(),
            ..RunOptions::default()
        };
        let resolved = resolve_run_options(&options).unwrap();
        assert_eq!(
            resolved.command_template,
            "xtb input.xyz --opt tight --chrg {charge} --uhf {uhf} --gfn 2 -a 0.5 --etemp 500 --cycles 200 -P 4 --alpb water bar1M --namespace sayuki --strict --gfn 2"
        );
        assert_eq!(resolved.result_xyz, "xtbopt.xyz");
        assert_eq!(resolved.energy_regex.as_deref(), Some(XTB_ENERGY_REGEX));
    }

    #[test]
    fn rejects_zero_jobs() {
        let options = RunOptions {
            command_template: "true".to_string(),
            jobs: 0,
            ..RunOptions::default()
        };
        let err = resolve_run_options(&options).unwrap_err();
        assert!(err.to_string().contains("--jobs"));
    }

    #[test]
    fn renders_spin_placeholders() {
        let spin = FrameSpinState {
            charge: -1,
            multiplicity: 3,
            uhf: 2,
        };
        let rendered = render_command(
            "echo {charge} {multiplicity} {mult} {uhf} {index} {output}",
            Path::new("frame"),
            7,
            "result.xyz",
            spin,
        );
        assert_eq!(rendered, "echo -1 3 3 2 7 result.xyz");
    }

    #[test]
    fn rejects_solvent_model_without_solvent() {
        let options = RunOptions {
            backend: RunBackend::Xtb,
            xtb_solvent_model: Some("gbsa".to_string()),
            ..RunOptions::default()
        };
        let err = resolve_run_options(&options).unwrap_err();
        assert!(err.to_string().contains("--xtb-solvent"));
    }
}
