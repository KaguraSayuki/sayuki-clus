use super::RunOptions;
use crate::xyz::Frame;
use crate::{Result, SayukiError};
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

fn build_xtb_command(xtb_bin: &str, xtb_args: &str) -> String {
    let mut command = format!(
        "{} input.xyz --opt --chrg {{charge}} --uhf {{uhf}}",
        xtb_bin.trim()
    );
    let args = xtb_args.trim();
    if !args.is_empty() {
        command.push(' ');
        command.push_str(args);
    }
    command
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
                resolved.command_template =
                    build_xtb_command(&resolved.xtb_bin, &resolved.xtb_args);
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
            xtb_args: "--gfn 2".to_string(),
            ..RunOptions::default()
        };
        let resolved = resolve_run_options(&options).unwrap();
        assert_eq!(
            resolved.command_template,
            "xtb input.xyz --opt --chrg {charge} --uhf {uhf} --gfn 2"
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
}
