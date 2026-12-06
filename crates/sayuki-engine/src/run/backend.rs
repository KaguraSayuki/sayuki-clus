use super::RunOptions;
use sayuki_core::xyz::{read_xyz, write_plain_xyz, Frame};
use sayuki_core::{Result, SayukiError};
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};

mod ase;
mod diagnose;
mod gaussian;
mod maple;
mod mopac;
mod openbabel;
mod orca;
mod xtb;

pub use diagnose::{diagnose_log, FailureDiagnosis, FailureRemedy};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunBackend {
    Generic,
    Xtb,
    Orca,
    Gaussian,
    Mopac,
    Ase,
    Maple,
    OpenBabel,
}

impl RunBackend {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Generic => "generic",
            Self::Xtb => "xtb",
            Self::Orca => "orca",
            Self::Gaussian => "gaussian",
            Self::Mopac => "mopac",
            Self::Ase => "ase",
            Self::Maple => "maple",
            Self::OpenBabel => "openbabel",
        }
    }

    pub fn parse_name(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "generic" => Ok(Self::Generic),
            "xtb" => Ok(Self::Xtb),
            "orca" => Ok(Self::Orca),
            "gaussian" | "g16" | "g09" => Ok(Self::Gaussian),
            "mopac" => Ok(Self::Mopac),
            "ase" => Ok(Self::Ase),
            "maple" => Ok(Self::Maple),
            "openbabel" | "obabel" => Ok(Self::OpenBabel),
            other => Err(SayukiError::new(format!(
                "backend expects generic, xtb, orca, gaussian, mopac, ase, maple, or openbabel, got {}",
                other
            ))),
        }
    }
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

fn generated_input_path(raw: &str, flag: &str) -> Result<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(SayukiError::new(format!("{} cannot be empty", flag)));
    }
    let path = PathBuf::from(trimmed);
    if path.is_absolute()
        || path
            .components()
            .any(|component| matches!(component, Component::ParentDir | Component::Prefix(_)))
    {
        return Err(SayukiError::new(format!(
            "{} must be a relative path inside each frame directory",
            flag
        )));
    }
    Ok(path)
}

pub(crate) fn validate_result_xyz_path(raw: &str) -> Result<()> {
    if raw.is_empty() {
        return Err(SayukiError::new(
            "--result-xyz must be a non-empty relative path",
        ));
    }
    validate_structured_shell_path(raw, "--result-xyz")?;
    let path = Path::new(raw);
    if path.is_absolute()
        || path.file_name().is_none()
        || path
            .components()
            .any(|component| matches!(component, Component::ParentDir | Component::Prefix(_)))
    {
        return Err(SayukiError::new(
            "--result-xyz must name a file inside each frame directory",
        ));
    }
    Ok(())
}

fn validate_structured_shell_path(raw: &str, flag: &str) -> Result<()> {
    // These paths are substituted into a user-authored shell template. The
    // renderer understands ordinary unquoted, single-quoted, and double-quoted
    // placeholders, but deliberately keeps the accepted path alphabet
    // conservative so exotic shell contexts (command substitutions, heredocs,
    // and escaped markers) cannot reinterpret path data as shell grammar.
    let unsafe_character = raw.chars().find(|ch| {
        ch.is_control()
            || (ch.is_ascii()
                && !ch.is_ascii_alphanumeric()
                && !matches!(
                    ch,
                    ' ' | '_' | '-' | '.' | '/' | ':' | '+' | '=' | ',' | '@' | '%'
                ))
    });
    if let Some(character) = unsafe_character {
        return Err(SayukiError::new(format!(
            "{} contains shell-sensitive character {:?}; use letters, numbers, spaces, '/', '_', '-', '.', ':', '+', '=', ',', '@', or '%'",
            flag, character
        )));
    }
    Ok(())
}

fn coordinate_block(frame: &Frame) -> String {
    let mut text = String::new();
    for atom in &frame.atoms {
        text.push_str(&format!(
            "{:<3} {:>16.8} {:>16.8} {:>16.8}\n",
            atom.symbol, atom.x, atom.y, atom.z
        ));
    }
    text.trim_end_matches('\n').to_string()
}

fn replace_all_markers(mut text: String, markers: &[&str], value: &str) -> String {
    for marker in markers {
        text = text.replace(marker, value);
    }
    text
}

fn render_input_template(
    template: &str,
    frame: Option<&Frame>,
    spin: FrameSpinState,
    extra: &[(&str, String)],
) -> String {
    let mut text = template.to_string();
    text = text.replace("{charge}", &spin.charge.to_string());
    text = text.replace("{multiplicity}", &spin.multiplicity.to_string());
    text = text.replace("{mult}", &spin.multiplicity.to_string());
    text = text.replace("{uhf}", &spin.uhf.to_string());
    text = text.replace("{input}", "input.xyz");
    text = text.replace("{input_xyz}", "input.xyz");
    if let Some(frame) = frame {
        text = replace_all_markers(
            text,
            &[
                "{coordinates}",
                "{coords}",
                "{atoms}",
                "{coordinate_block}",
                "@COORDINATES@",
                "@COORDS@",
            ],
            &coordinate_block(frame),
        );
    }
    for (key, value) in extra {
        text = text.replace(&format!("{{{}}}", key), value);
    }
    text
}

pub(crate) fn backend_input_files(
    options: &RunOptions,
    spin: FrameSpinState,
    frame: &Frame,
) -> Result<Vec<(PathBuf, String)>> {
    match options.backend {
        RunBackend::Generic | RunBackend::Xtb | RunBackend::OpenBabel => Ok(Vec::new()),
        RunBackend::Orca => orca::input_files(options, frame, spin),
        RunBackend::Gaussian => gaussian::input_files(options, frame, spin),
        RunBackend::Mopac => mopac::input_files(options, frame, spin),
        RunBackend::Ase => ase::input_files(options),
        RunBackend::Maple => maple::input_files(options, frame, spin),
    }
}

// Whether a frame whose command exited 0 still failed. xTB, ORCA and Gaussian need
// positive evidence that the job finished and, for an optimization, converged: a
// missing convergence line fails the frame, because a structure that was never shown
// to be a minimum must not reach the next stage. The other presets still fail only on
// an error they recognize. Runs again at collect and before resume reuses a frame, so
// a frame judged by an older binary is judged by today's rule.
pub(crate) fn backend_log_failure(
    options: &RunOptions,
    frame_dir: &Path,
    log_text: &str,
) -> Option<String> {
    match options.backend {
        RunBackend::Xtb => xtb::log_failure(log_text),
        RunBackend::Orca => orca::log_failure(log_text, &frame_dir.join(&options.result_xyz)),
        RunBackend::Gaussian => gaussian::log_failure(log_text),
        RunBackend::Mopac => mopac::log_failure(log_text),
        RunBackend::OpenBabel => openbabel::log_failure(log_text),
        RunBackend::Ase => ase::log_failure(log_text),
        RunBackend::Maple => maple::log_failure(log_text),
        _ => None,
    }
}

// The furthest geometry a failed job reached, for continuing it. Only programs that
// record their progress can answer: Gaussian's log holds every orientation, ORCA
// rewrites its result XYZ after each optimization cycle, and xTB leaves it in
// `xtbopt.xyz` (6.7.1) or `xtblast.xyz` (some other versions).
pub(crate) fn backend_last_geometry(
    options: &RunOptions,
    frame_dir: &Path,
    log_text: &str,
    input_frame: &Frame,
) -> Option<Frame> {
    match options.backend {
        RunBackend::Gaussian => gaussian::frame_from_log(log_text, input_frame),
        RunBackend::Orca => last_frame_in(&frame_dir.join(&options.result_xyz), input_frame),
        RunBackend::Xtb => xtb::LAST_GEOMETRY_FILES
            .iter()
            .map(|name| frame_dir.join(name))
            .filter_map(|path| Some((fs::metadata(&path).ok()?.modified().ok()?, path)))
            .max_by_key(|(modified, _)| *modified)
            .and_then(|(_, path)| last_frame_in(&path, input_frame)),
        _ => None,
    }
}

fn last_frame_in(path: &Path, input_frame: &Frame) -> Option<Frame> {
    read_xyz(path, None)
        .ok()?
        .pop()
        .filter(|frame| frame.atoms.len() == input_frame.atoms.len())
}

pub(crate) fn finalize_backend_result(
    options: &RunOptions,
    frame_dir: &Path,
    result_path: &Path,
    input_frame: &Frame,
    log_text: &str,
) -> Result<()> {
    if result_path.exists() {
        return Ok(());
    }
    match options.backend {
        // Only a single point may stand in its input geometry; `orca::log_failure`
        // fails an optimization without a result first, and this keeps it that way.
        RunBackend::Orca if !orca::uses_input_geometry(log_text) => Err(SayukiError::new(format!(
            "ORCA optimization did not produce {}",
            result_path.display()
        ))),
        RunBackend::Orca => {
            let mut result_frame = fallback_frame(input_frame, "ORCA fallback geometry");
            result_frame.source_index = input_frame.source_index;
            write_plain_xyz(result_path, &[result_frame])
        }
        RunBackend::Gaussian => {
            let mut result_frame =
                gaussian::frame_from_log(log_text, input_frame).unwrap_or_else(|| {
                    fallback_frame(input_frame, "Gaussian single-point fallback geometry")
                });
            result_frame.source_index = input_frame.source_index;
            write_plain_xyz(result_path, &[result_frame])
        }
        RunBackend::Mopac => {
            let mut output_text = log_text.to_string();
            let stem = mopac::output_stem(&generated_input_path(
                &options.mopac_input,
                "--mopac-input-name",
            )?);
            for path in [
                frame_dir.join(stem.with_extension("out")),
                frame_dir.join(stem.with_extension("arc")),
            ] {
                if let Ok(text) = fs::read_to_string(path) {
                    output_text.push('\n');
                    output_text.push_str(&text);
                }
            }
            let mut result_frame = mopac::frame_from_text(&output_text, input_frame)
                .unwrap_or_else(|| fallback_frame(input_frame, "MOPAC fallback geometry"));
            result_frame.source_index = input_frame.source_index;
            write_plain_xyz(result_path, &[result_frame])
        }
        RunBackend::Ase => Ok(()),
        RunBackend::Maple => {
            if maple::uses_input_geometry_fallback(options)? {
                let mut result_frame = fallback_frame(input_frame, "MAPLE fallback geometry");
                result_frame.source_index = input_frame.source_index;
                write_plain_xyz(result_path, &[result_frame])
            } else {
                Err(SayukiError::new(format!(
                    "MAPLE {} job did not produce {}",
                    maple::task_label(options)?,
                    result_path.display()
                )))
            }
        }
        _ => Ok(()),
    }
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
                resolved.command_template = xtb::build_command(&resolved)?;
            }
            if resolved.result_xyz == "input.xyz" {
                resolved.result_xyz = "xtbopt.xyz".to_string();
            }
            if resolved.energy_regex.is_none() {
                resolved.energy_regex = Some(xtb::ENERGY_REGEX.to_string());
            }
        }
        RunBackend::Orca => {
            orca::validate_options(&resolved)?;
            if resolved.command_template.trim().is_empty() {
                resolved.command_template = orca::build_command(&resolved)?;
            }
            if resolved.result_xyz == "input.xyz" {
                resolved.result_xyz = "orca.xyz".to_string();
            }
            if resolved.energy_regex.is_none() {
                resolved.energy_regex = Some(orca::ENERGY_REGEX.to_string());
            }
        }
        RunBackend::Gaussian => {
            gaussian::validate_options(&resolved)?;
            if resolved.command_template.trim().is_empty() {
                resolved.command_template = gaussian::build_command(&resolved)?;
            }
            if resolved.result_xyz == "input.xyz" {
                resolved.result_xyz = "gaussian.xyz".to_string();
            }
            if resolved.energy_regex.is_none() {
                resolved.energy_regex = Some(gaussian::ENERGY_REGEX.to_string());
            }
        }
        RunBackend::Mopac => {
            mopac::validate_options(&resolved)?;
            if resolved.command_template.trim().is_empty() {
                resolved.command_template = mopac::build_command(&resolved)?;
            }
            if resolved.result_xyz == "input.xyz" {
                resolved.result_xyz = "mopac.xyz".to_string();
            }
            if resolved.energy_regex.is_none() {
                resolved.energy_regex = Some(mopac::ENERGY_REGEX.to_string());
            }
            if !resolved.energy_unit_explicit {
                resolved.energy_unit = super::EnergyUnit::KcalMol;
            }
        }
        RunBackend::Ase => {
            ase::validate_options(&resolved)?;
            if resolved.result_xyz == "input.xyz" {
                resolved.result_xyz = resolved.ase_result.clone();
            }
            if resolved.command_template.trim().is_empty() {
                resolved.command_template = ase::build_command(&resolved)?;
            }
            if resolved.energy_regex.is_none() {
                resolved.energy_regex = Some(
                    resolved
                        .ase_energy_regex
                        .clone()
                        .unwrap_or_else(|| ase::ENERGY_REGEX.to_string()),
                );
            }
            if !resolved.energy_unit_explicit {
                resolved.energy_unit = resolved.ase_energy_unit.unwrap_or(super::EnergyUnit::Ev);
            }
        }
        RunBackend::Maple => {
            maple::validate_options(&resolved)?;
            if resolved.result_xyz == "input.xyz" {
                resolved.result_xyz = maple::default_result_xyz(&resolved)?;
            }
            if resolved.command_template.trim().is_empty() {
                resolved.command_template = maple::build_command(&resolved)?;
            }
            if resolved.energy_regex.is_none() {
                resolved.energy_regex = Some(maple::ENERGY_REGEX.to_string());
            }
            if !resolved.energy_unit_explicit {
                resolved.energy_unit = super::EnergyUnit::Hartree;
            }
        }
        RunBackend::OpenBabel => {
            openbabel::validate_options(&resolved)?;
            if resolved.result_xyz == "input.xyz" {
                resolved.result_xyz = "obabel.xyz".to_string();
            }
            if resolved.command_template.trim().is_empty() {
                resolved.command_template = openbabel::build_command(&resolved)?;
            }
        }
    }

    if resolved.command_template.trim().is_empty() {
        return Err(SayukiError::new(
            "--command is required unless a backend preset supplies one",
        ));
    }
    // `result_xyz` is both a frame-local filesystem path and the value of the
    // structured `{output}` shell placeholder. Validate containment here after
    // backend defaults are applied so CLI, config, scheduler, and library
    // callers all share the same invariant.
    validate_result_xyz_path(&resolved.result_xyz)?;
    if let Some(work_root) = &resolved.work_root {
        let work_root = work_root.to_str().ok_or_else(|| {
            SayukiError::new("--workdir must be valid UTF-8 for shell placeholder rendering")
        })?;
        validate_structured_shell_path(work_root, "--workdir")?;
    }
    let setup = combined_setup(&resolved);
    if !setup.trim().is_empty() {
        resolved.command_template = command_with_setup(&setup, &resolved.command_template);
    }

    Ok(resolved)
}

fn combined_setup(options: &RunOptions) -> String {
    let backend_setup = match options.backend {
        RunBackend::Generic => "",
        RunBackend::Xtb => &options.xtb_setup,
        RunBackend::Orca => &options.orca_setup,
        RunBackend::Gaussian => &options.gaussian_setup,
        RunBackend::Mopac => &options.mopac_setup,
        RunBackend::Ase => &options.ase_setup,
        RunBackend::Maple => &options.maple_setup,
        RunBackend::OpenBabel => &options.openbabel_setup,
    };
    [options.command_setup.as_str(), backend_setup]
        .into_iter()
        .filter_map(|setup| {
            let trimmed = setup.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn command_with_setup(setup: &str, command: &str) -> String {
    let mut text = setup.trim().to_string();
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(command.trim_start());
    text
}

fn fallback_frame(input_frame: &Frame, note: &str) -> Frame {
    let mut frame = input_frame.clone();
    if !frame.comment.contains(note) {
        frame.comment = if frame.comment.trim().is_empty() {
            note.to_string()
        } else {
            format!("{} {}", frame.comment.trim(), note)
        };
    }
    frame
}

pub(crate) fn render_command(
    template: &str,
    frame_dir: &Path,
    index: usize,
    result_xyz: &str,
    spin: FrameSpinState,
) -> String {
    let xtb_open_shell_uhf = if spin.uhf > 0 {
        format!(" --uhf {}", spin.uhf)
    } else {
        String::new()
    };
    let frame_dir_text = frame_dir.to_string_lossy();
    let replacements = [
        ("{input}", CommandReplacement::ShellPath("input.xyz")),
        ("{output}", CommandReplacement::ShellPath(result_xyz)),
        ("{index}", CommandReplacement::Literal(index.to_string())),
        ("{frame}", CommandReplacement::Literal(index.to_string())),
        (
            "{workdir}",
            CommandReplacement::ShellPath(frame_dir_text.as_ref()),
        ),
        (
            "{charge}",
            CommandReplacement::Literal(spin.charge.to_string()),
        ),
        (
            "{multiplicity}",
            CommandReplacement::Literal(spin.multiplicity.to_string()),
        ),
        (
            "{mult}",
            CommandReplacement::Literal(spin.multiplicity.to_string()),
        ),
        ("{uhf}", CommandReplacement::Literal(spin.uhf.to_string())),
        (
            "{xtb_open_shell_uhf}",
            CommandReplacement::Literal(xtb_open_shell_uhf),
        ),
    ];
    render_command_markers_once(template, &replacements)
}

enum CommandReplacement<'a> {
    Literal(String),
    ShellPath(&'a str),
}

#[derive(Clone, Copy)]
enum ShellQuoteContext {
    Unquoted,
    SingleQuoted,
    DoubleQuoted,
}

fn shell_path_in_context(raw: &str, context: ShellQuoteContext) -> String {
    match context {
        ShellQuoteContext::Unquoted => shell_word(raw),
        ShellQuoteContext::SingleQuoted => raw.replace('\'', "'\\''"),
        ShellQuoteContext::DoubleQuoted => {
            let mut escaped = String::with_capacity(raw.len());
            for character in raw.chars() {
                if matches!(character, '\\' | '"' | '$' | '`') {
                    escaped.push('\\');
                }
                escaped.push(character);
            }
            escaped
        }
    }
}

fn update_shell_quote_context(context: &mut ShellQuoteContext, text: &str) {
    let mut escaped = false;
    for character in text.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        match context {
            ShellQuoteContext::Unquoted => match character {
                '\\' => escaped = true,
                '\'' => *context = ShellQuoteContext::SingleQuoted,
                '"' => *context = ShellQuoteContext::DoubleQuoted,
                _ => {}
            },
            ShellQuoteContext::SingleQuoted => {
                if character == '\'' {
                    *context = ShellQuoteContext::Unquoted;
                }
            }
            ShellQuoteContext::DoubleQuoted => match character {
                '\\' => escaped = true,
                '"' => *context = ShellQuoteContext::Unquoted,
                _ => {}
            },
        }
    }
}

fn render_command_markers_once(
    template: &str,
    replacements: &[(&str, CommandReplacement<'_>)],
) -> String {
    // Values may themselves contain text that looks like another placeholder.
    // Scan only the original template so a filename cannot introduce a second
    // substitution stage after it has already been shell-quoted.
    let mut rendered = String::with_capacity(template.len());
    let mut remaining = template;
    let mut quote_context = ShellQuoteContext::Unquoted;
    while !remaining.is_empty() {
        let next = replacements
            .iter()
            .filter_map(|(marker, value)| {
                remaining
                    .find(marker)
                    .map(|offset| (offset, marker.len(), value))
            })
            .min_by_key(|(offset, marker_len, _)| (*offset, std::cmp::Reverse(*marker_len)));
        let Some((offset, marker_len, value)) = next else {
            rendered.push_str(remaining);
            break;
        };
        let prefix = &remaining[..offset];
        rendered.push_str(prefix);
        update_shell_quote_context(&mut quote_context, prefix);
        match value {
            CommandReplacement::Literal(value) => rendered.push_str(value),
            CommandReplacement::ShellPath(value) => {
                rendered.push_str(&shell_path_in_context(value, quote_context))
            }
        }
        remaining = &remaining[offset + marker_len..];
    }
    rendered
}

#[cfg(test)]
mod tests {
    use super::*;
    use sayuki_core::xyz::{parse_float, Atom};

    fn one_atom_frame() -> Frame {
        Frame {
            atoms: vec![Atom {
                symbol: "H".to_string(),
                x: 0.0,
                y: 0.0,
                z: 0.0,
                extra: Vec::new(),
            }],
            comment: String::new(),
            source_index: 1,
            energy_hartree: None,
            energy_key: None,
            charge: None,
            multiplicity: None,
            metadata: Default::default(),
        }
    }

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
        assert_eq!(resolved.energy_regex.as_deref(), Some(xtb::ENERGY_REGEX));
    }

    #[test]
    fn gxtb_method_uses_shared_xtb_lifecycle_and_conditional_uhf() {
        let options = RunOptions {
            backend: RunBackend::Xtb,
            xtb_method: Some("gxtb".to_string()),
            xtb_opt_level: Some("tight".to_string()),
            ..RunOptions::default()
        };
        let resolved = resolve_run_options(&options).unwrap();
        assert_eq!(
            resolved.command_template,
            "xtb input.xyz --gxtb --opt tight --chrg {charge}{xtb_open_shell_uhf}"
        );
        assert_eq!(resolved.result_xyz, "xtbopt.xyz");
        assert_eq!(resolved.energy_regex.as_deref(), Some(xtb::ENERGY_REGEX));

        let closed_shell = render_command(
            &resolved.command_template,
            Path::new("frame"),
            1,
            "xtbopt.xyz",
            FrameSpinState {
                charge: 0,
                multiplicity: 1,
                uhf: 0,
            },
        );
        assert_eq!(closed_shell, "xtb input.xyz --gxtb --opt tight --chrg 0");
        let triplet = render_command(
            &resolved.command_template,
            Path::new("frame"),
            1,
            "xtbopt.xyz",
            FrameSpinState {
                charge: 0,
                multiplicity: 3,
                uhf: 2,
            },
        );
        assert_eq!(triplet, "xtb input.xyz --gxtb --opt tight --chrg 0 --uhf 2");
    }

    #[test]
    fn gxtb_explicit_zero_uhf_forces_unrestricted() {
        let options = RunOptions {
            backend: RunBackend::Xtb,
            xtb_method: Some("g-xtb".to_string()),
            uhf: Some(0),
            ..RunOptions::default()
        };
        let resolved = resolve_run_options(&options).unwrap();
        assert!(resolved.command_template.contains("--uhf {uhf}"));
        assert!(!resolved.command_template.contains("{xtb_open_shell_uhf}"));
    }

    #[test]
    fn gxtb_rejects_gfn_and_structured_solvation() {
        let with_gfn = RunOptions {
            backend: RunBackend::Xtb,
            xtb_method: Some("gxtb".to_string()),
            xtb_gfn: Some("2".to_string()),
            ..RunOptions::default()
        };
        assert!(resolve_run_options(&with_gfn)
            .unwrap_err()
            .to_string()
            .contains("conflicts"));

        let with_solvent = RunOptions {
            backend: RunBackend::Xtb,
            xtb_method: Some("gxtb".to_string()),
            xtb_solvent: Some("water".to_string()),
            ..RunOptions::default()
        };
        assert!(resolve_run_options(&with_solvent)
            .unwrap_err()
            .to_string()
            .contains("gas-phase only"));
    }

    #[test]
    fn orca_backend_supplies_input_command_result_and_energy_regex() {
        let options = RunOptions {
            backend: RunBackend::Orca,
            orca_bin: "orca".to_string(),
            orca_keywords: "PBE0 def2-SVP Opt".to_string(),
            orca_blocks: "%scf\n  maxiter 500\nend".to_string(),
            orca_pal: Some(4),
            charge: Some(-1),
            multiplicity: Some(2),
            ..RunOptions::default()
        };
        let resolved = resolve_run_options(&options).unwrap();
        assert_eq!(
            resolved.command_template,
            "\"$(command -v orca || echo orca)\" orca.inp"
        );
        assert_eq!(resolved.result_xyz, "orca.xyz");
        assert_eq!(resolved.energy_regex.as_deref(), Some(orca::ENERGY_REGEX));
        let input = backend_input_files(
            &resolved,
            FrameSpinState {
                charge: -1,
                multiplicity: 2,
                uhf: 1,
            },
            &one_atom_frame(),
        )
        .unwrap();
        assert_eq!(input[0].0, PathBuf::from("orca.inp"));
        assert!(input[0].1.contains("! PBE0 def2-SVP Opt XYZFILE"));
        assert!(input[0].1.contains("%pal nprocs 4 end"));
        assert!(input[0].1.contains("%scf"));
        assert!(input[0].1.contains("* xyzfile -1 2 input.xyz"));
    }

    #[test]
    fn orca_only_resolves_a_bare_program_name() {
        for (bin, expected) in [
            ("/opt/orca/orca", "/opt/orca/orca orca.inp"),
            ("$ORCA_HOME/orca", "$ORCA_HOME/orca orca.inp"),
            ("srun orca", "srun orca orca.inp"),
        ] {
            let options = RunOptions {
                backend: RunBackend::Orca,
                orca_bin: bin.to_string(),
                ..RunOptions::default()
            };
            let resolved = resolve_run_options(&options).unwrap();
            assert_eq!(resolved.command_template, expected);
        }
    }

    #[test]
    fn gaussian_backend_supplies_route_agnostic_input_and_energy_regex() {
        let options = RunOptions {
            backend: RunBackend::Gaussian,
            gaussian_bin: "g16".to_string(),
            gaussian_route: "MP2/6-31G(d) Opt".to_string(),
            gaussian_mem: Some("2GB".to_string()),
            gaussian_nprocshared: Some(4),
            gaussian_chk: Some("frame.chk".to_string()),
            gaussian_link0: "%NoSave".to_string(),
            gaussian_extra_sections: "1 2 F".to_string(),
            charge: Some(-1),
            multiplicity: Some(2),
            ..RunOptions::default()
        };
        let resolved = resolve_run_options(&options).unwrap();
        assert_eq!(resolved.command_template, "g16 < gaussian.gjf");
        assert_eq!(resolved.result_xyz, "gaussian.xyz");
        assert_eq!(
            resolved.energy_regex.as_deref(),
            Some(gaussian::ENERGY_REGEX)
        );
        let frame = one_atom_frame();
        let input = backend_input_files(
            &resolved,
            FrameSpinState {
                charge: -1,
                multiplicity: 2,
                uhf: 1,
            },
            &frame,
        )
        .unwrap();
        assert_eq!(input[0].0, PathBuf::from("gaussian.gjf"));
        assert!(input[0].1.contains("%Chk=frame.chk"));
        assert!(input[0].1.contains("%Mem=2GB"));
        assert!(input[0].1.contains("%NProcShared=4"));
        assert!(input[0].1.contains("%NoSave"));
        assert!(input[0].1.contains("#P MP2/6-31G(d) Opt"));
        assert!(input[0].1.contains("-1 2"));
        assert!(input[0].1.contains("1 2 F"));
    }

    #[test]
    fn gaussian_backend_can_render_external_template() {
        let template_path = env::temp_dir().join(format!(
            "sayuki-gaussian-template-{}.gjf",
            std::process::id()
        ));
        fs::write(
            &template_path,
            "%mem={mem}\n%nproc={nproc}\n%Chk={chk}\n#p opt freq pbe1pbe genecp em=gd3bj\n\nTemplate\n\n{charge} {multiplicity}\n{coordinates}\n\n{extra_sections}\n",
        )
        .unwrap();
        let options = RunOptions {
            backend: RunBackend::Gaussian,
            gaussian_template: Some(template_path.clone()),
            gaussian_mem: Some("240GB".to_string()),
            gaussian_nprocshared: Some(24),
            gaussian_chk: Some("frame.chk".to_string()),
            gaussian_extra_sections: "C H 0\n6-31G(d,p)\n****".to_string(),
            charge: Some(0),
            multiplicity: Some(1),
            ..RunOptions::default()
        };
        let input = backend_input_files(
            &options,
            FrameSpinState {
                charge: 0,
                multiplicity: 1,
                uhf: 0,
            },
            &one_atom_frame(),
        )
        .unwrap();
        assert!(input[0].1.contains("%mem=240GB"));
        assert!(input[0].1.contains("%nproc=24"));
        assert!(input[0].1.contains("%Chk=frame.chk"));
        assert!(input[0].1.contains("#p opt freq pbe1pbe genecp em=gd3bj"));
        assert!(input[0].1.contains("0 1"));
        assert!(input[0].1.contains("H         0.00000000"));
        assert!(input[0].1.contains("6-31G(d,p)"));

        // Saved without the blank line Gaussian needs after the molecule.
        fs::write(
            &template_path,
            "#p hf/3-21g\n\nT\n\n{charge} {multiplicity}\n{coordinates}\n",
        )
        .unwrap();
        let spin = FrameSpinState {
            charge: 0,
            multiplicity: 1,
            uhf: 0,
        };
        let input = backend_input_files(&options, spin, &one_atom_frame()).unwrap();
        assert!(input[0].1.ends_with("0.00000000\n\n"), "{:?}", input[0].1);
        let _ = fs::remove_file(template_path);
    }

    #[test]
    fn orca_backend_can_render_external_template() {
        let template_path =
            env::temp_dir().join(format!("sayuki-orca-template-{}.inp", std::process::id()));
        fs::write(
            &template_path,
            "! wB97M-V def2-TZVPP TightSCF XYZFILE\n%pal nprocs {pal} end\n%cpcm\n  smd true\n  SMDsolvent \"CH2Cl2\"\nend\n* xyzfile {charge} {multiplicity} {input_xyz}\n",
        )
        .unwrap();
        let options = RunOptions {
            backend: RunBackend::Orca,
            orca_template: Some(template_path.clone()),
            orca_pal: Some(24),
            charge: Some(0),
            multiplicity: Some(1),
            ..RunOptions::default()
        };
        let input = backend_input_files(
            &options,
            FrameSpinState {
                charge: 0,
                multiplicity: 1,
                uhf: 0,
            },
            &one_atom_frame(),
        )
        .unwrap();
        assert!(input[0].1.contains("%pal nprocs 24 end"));
        assert!(input[0].1.contains("SMDsolvent \"CH2Cl2\""));
        assert!(input[0].1.contains("* xyzfile 0 1 input.xyz"));
        let _ = fs::remove_file(template_path);
    }

    #[test]
    fn mopac_backend_supplies_input_command_result_energy_regex_and_unit() {
        let options = RunOptions {
            backend: RunBackend::Mopac,
            mopac_bin: "mopac".to_string(),
            mopac_keywords: "PM6 PRECISE".to_string(),
            mopac_input: "sayuki.mop".to_string(),
            mopac_title: "Sayuki MOPAC".to_string(),
            mopac_extra_lines: "SYMMETRY".to_string(),
            charge: Some(-1),
            multiplicity: Some(2),
            ..RunOptions::default()
        };
        let resolved = resolve_run_options(&options).unwrap();
        assert!(resolved.command_template.starts_with("mopac sayuki.mop"));
        assert!(resolved.command_template.contains("sayuki.out"));
        assert!(resolved.command_template.contains("sayuki.arc"));
        assert_eq!(resolved.result_xyz, "mopac.xyz");
        assert_eq!(resolved.energy_regex.as_deref(), Some(mopac::ENERGY_REGEX));
        assert_eq!(resolved.energy_unit, crate::run::EnergyUnit::KcalMol);

        let frame = one_atom_frame();
        let input = backend_input_files(
            &resolved,
            FrameSpinState {
                charge: -1,
                multiplicity: 2,
                uhf: 1,
            },
            &frame,
        )
        .unwrap();
        assert_eq!(input[0].0, PathBuf::from("sayuki.mop"));
        assert!(input[0].1.contains("PM6 PRECISE CHARGE=-1 MS=0.5 UHF"));
        assert!(input[0].1.contains("Sayuki MOPAC"));
        assert!(input[0].1.contains("H         0.00000000 1"));
        assert!(input[0].1.contains("SYMMETRY"));
    }

    #[test]
    fn openbabel_backend_supplies_conversion_and_minimization_command() {
        let options = RunOptions {
            backend: RunBackend::OpenBabel,
            openbabel_bin: "obabel".to_string(),
            openbabel_gen3d: true,
            openbabel_add_hydrogens: true,
            openbabel_minimize: true,
            openbabel_forcefield: Some("MMFF94".to_string()),
            openbabel_steps: Some(250),
            openbabel_crit: Some("1e-6".to_string()),
            openbabel_sd: true,
            openbabel_log: true,
            openbabel_args: "--partialcharge gasteiger".to_string(),
            ..RunOptions::default()
        };
        let resolved = resolve_run_options(&options).unwrap();
        assert_eq!(
            resolved.command_template,
            "obabel input.xyz -O {output} --gen3d -h --minimize --ff MMFF94 --steps 250 --crit 1e-6 --sd --log --partialcharge gasteiger"
        );
        assert_eq!(resolved.result_xyz, "obabel.xyz");
        assert!(resolved.energy_regex.is_none());
    }

    #[test]
    fn ase_backend_supplies_bridge_command_result_energy_regex_and_unit() {
        let dir =
            std::env::temp_dir().join(format!("sayuki-ase-backend-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let script = dir.join("ase_bridge.py");
        fs::write(&script, "print('ASE_ENERGY=-27.211386245988')\n").unwrap();

        let options = RunOptions {
            backend: RunBackend::Ase,
            ase_python: "python3".to_string(),
            ase_script: Some(script.clone()),
            ase_result: "relaxed.xyz".to_string(),
            charge: Some(-1),
            multiplicity: Some(2),
            ..RunOptions::default()
        };
        let resolved = resolve_run_options(&options).unwrap();
        assert_eq!(resolved.result_xyz, "relaxed.xyz");
        assert_eq!(resolved.energy_regex.as_deref(), Some(ase::ENERGY_REGEX));
        assert_eq!(resolved.energy_unit, crate::run::EnergyUnit::Ev);
        assert!(resolved.command_template.contains("SAYUKICLUS_INPUT"));
        assert!(resolved.command_template.contains("SAYUKICLUS_OUTPUT"));
        assert!(resolved.command_template.contains("SAYUKICLUS_CHARGE"));
        assert!(resolved.command_template.contains("python3 ase_bridge.py"));

        let input = backend_input_files(
            &resolved,
            FrameSpinState {
                charge: -1,
                multiplicity: 2,
                uhf: 1,
            },
            &one_atom_frame(),
        )
        .unwrap();
        assert_eq!(input[0].0, PathBuf::from("ase_bridge.py"));
        assert!(input[0].1.contains("ASE_ENERGY"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn ase_backend_requires_script() {
        let options = RunOptions {
            backend: RunBackend::Ase,
            ..RunOptions::default()
        };
        let err = resolve_run_options(&options).unwrap_err();
        assert!(err.to_string().contains("--ase-script"));
    }

    #[test]
    fn openbabel_backend_rejects_conflicting_hydrogen_options() {
        let options = RunOptions {
            backend: RunBackend::OpenBabel,
            openbabel_add_hydrogens: true,
            openbabel_delete_hydrogens: true,
            ..RunOptions::default()
        };
        let err = resolve_run_options(&options).unwrap_err();
        assert!(err.to_string().contains("hydrogens"));
    }

    #[test]
    fn openbabel_failure_detection_does_not_match_ten_molecules() {
        assert!(!openbabel::log_failed("10 molecules converted"));
        assert!(openbabel::log_failed("0 molecules converted"));
        assert!(openbabel::log_failed("Open Babel Error in conversion"));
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
    fn quotes_structured_path_placeholders_without_recursive_replacement() {
        let spin = FrameSpinState {
            charge: 0,
            multiplicity: 1,
            uhf: 0,
        };
        let rendered = render_command(
            "tool -O {output} --cwd {workdir}",
            Path::new("frame dir"),
            7,
            "result {index}; touch marker.xyz",
            spin,
        );
        assert_eq!(
            rendered,
            "tool -O 'result {index}; touch marker.xyz' --cwd 'frame dir'"
        );

        let already_quoted = render_command(
            "tool -O \"{output}\" --cwd '{workdir}'",
            Path::new("frame dir"),
            7,
            "result file.xyz",
            spin,
        );
        assert_eq!(
            already_quoted,
            "tool -O \"result file.xyz\" --cwd 'frame dir'"
        );
    }

    #[cfg(unix)]
    #[test]
    fn structured_result_path_cannot_add_a_shell_command() {
        use std::process::Command;
        use std::time::{SystemTime, UNIX_EPOCH};

        let root = env::temp_dir().join(format!(
            "sayuki-result-placeholder-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        let result_name = "result.xyz; touch injected.marker";
        let rendered = render_command(
            "printf generated > {output}",
            &root,
            1,
            result_name,
            FrameSpinState {
                charge: 0,
                multiplicity: 1,
                uhf: 0,
            },
        );

        let status = Command::new("sh")
            .arg("-c")
            .arg(rendered)
            .current_dir(&root)
            .status()
            .unwrap();

        assert!(status.success());
        assert!(root.join(result_name).is_file());
        assert!(!root.join("injected.marker").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn double_quoted_path_placeholders_cannot_execute_command_substitution() {
        use std::process::Command;
        use std::time::{SystemTime, UNIX_EPOCH};

        let root = env::temp_dir().join(format!(
            "sayuki-quoted-result-placeholder-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        let result_name = "result$(touch output-injected.marker).txt";
        let frame_dir = root.join("frame$(touch workdir-injected.marker)");
        let rendered = render_command(
            "printf '%s' \"{workdir}\" > \"{output}\"",
            &frame_dir,
            1,
            result_name,
            FrameSpinState {
                charge: 0,
                multiplicity: 1,
                uhf: 0,
            },
        );

        let status = Command::new("sh")
            .arg("-c")
            .arg(rendered)
            .current_dir(&root)
            .status()
            .unwrap();

        assert!(status.success());
        assert!(root.join(result_name).is_file());
        assert_eq!(
            fs::read_to_string(root.join(result_name)).unwrap(),
            frame_dir.to_string_lossy()
        );
        assert!(!root.join("output-injected.marker").exists());
        assert!(!root.join("workdir-injected.marker").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn result_xyz_must_stay_inside_each_frame() {
        for result_xyz in [
            "",
            "../escape.xyz",
            "/tmp/escape.xyz",
            "safe\nnext.xyz",
            "result$(touch marker).xyz",
            "result`touch marker`.xyz",
            "result.xyz; touch marker",
        ] {
            let options = RunOptions {
                command_template: "true".to_string(),
                result_xyz: result_xyz.to_string(),
                ..RunOptions::default()
            };
            let error = resolve_run_options(&options).unwrap_err();
            assert!(
                error.to_string().contains("--result-xyz"),
                "unexpected error for {result_xyz:?}: {error}"
            );
        }

        let nested = RunOptions {
            command_template: "true".to_string(),
            result_xyz: "results/final structure.xyz".to_string(),
            ..RunOptions::default()
        };
        assert_eq!(
            resolve_run_options(&nested).unwrap().result_xyz,
            "results/final structure.xyz"
        );

        let unsafe_workdir = RunOptions {
            command_template: "true".to_string(),
            work_root: Some(PathBuf::from("work$(touch marker)")),
            ..RunOptions::default()
        };
        let error = resolve_run_options(&unsafe_workdir).unwrap_err();
        assert!(error.to_string().contains("--workdir"));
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

    #[test]
    fn rejects_zero_orca_pal() {
        let options = RunOptions {
            backend: RunBackend::Orca,
            orca_pal: Some(0),
            ..RunOptions::default()
        };
        let err = resolve_run_options(&options).unwrap_err();
        assert!(err.to_string().contains("--orca-pal"));
    }

    // `retry --from-last-geometry` for xTB: xTB 6.7.1 leaves the structure an
    // optimization stopped at in xtbopt.xyz, other versions in xtblast.xyz. The newer
    // file wins, so one left by an earlier attempt is never picked over this one.
    #[test]
    fn xtb_last_geometry_takes_the_newest_file() {
        let dir = std::env::temp_dir().join(format!("sayuki-xtb-last-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let options = RunOptions {
            backend: RunBackend::Xtb,
            ..RunOptions::default()
        };
        let input = one_atom_frame();
        assert!(backend_last_geometry(&options, &dir, "", &input).is_none());
        let at = |path: &Path, seconds: u64| {
            let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
            fs::File::options()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(time)
                .unwrap();
        };
        fs::write(dir.join("xtbopt.xyz"), "1\n\nH 0 0 1\n").unwrap();
        at(&dir.join("xtbopt.xyz"), 2_000);
        let last = backend_last_geometry(&options, &dir, "", &input).unwrap();
        assert_eq!(last.atoms[0].z, 1.0);
        // A stale xtblast.xyz from an earlier attempt loses to the newer xtbopt.xyz.
        fs::write(dir.join("xtblast.xyz"), "1\n\nH 0 0 2\n").unwrap();
        at(&dir.join("xtblast.xyz"), 1_000);
        let last = backend_last_geometry(&options, &dir, "", &input).unwrap();
        assert_eq!(last.atoms[0].z, 1.0);
        at(&dir.join("xtblast.xyz"), 3_000);
        let last = backend_last_geometry(&options, &dir, "", &input).unwrap();
        assert_eq!(last.atoms[0].z, 2.0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn detects_orca_error_termination_in_log() {
        let options = RunOptions {
            backend: RunBackend::Orca,
            ..RunOptions::default()
        };
        let reason = backend_log_failure(
            &options,
            Path::new("."),
            "ORCA finished by error termination in Startup\nsh: 1: mpirun: not found",
        )
        .unwrap();
        assert!(reason.contains("ORCA"));
    }

    #[test]
    fn rejects_zero_gaussian_nprocshared() {
        let options = RunOptions {
            backend: RunBackend::Gaussian,
            gaussian_nprocshared: Some(0),
            ..RunOptions::default()
        };
        let err = resolve_run_options(&options).unwrap_err();
        assert!(err.to_string().contains("--gaussian-nprocshared"));
    }

    #[test]
    fn parses_last_gaussian_orientation_with_input_symbols() {
        let input = Frame {
            atoms: vec![
                Atom {
                    symbol: "H".to_string(),
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                    extra: Vec::new(),
                },
                Atom {
                    symbol: "H".to_string(),
                    x: 0.0,
                    y: 0.0,
                    z: 1.0,
                    extra: Vec::new(),
                },
            ],
            comment: "0 1".to_string(),
            source_index: 1,
            energy_hartree: None,
            energy_key: None,
            charge: Some(0),
            multiplicity: Some(1),
            metadata: Default::default(),
        };
        let log = r#"
 Standard orientation:
 ---------------------------------------------------------------------
 Center     Atomic      Atomic             Coordinates (Angstroms)
 Number     Number       Type             X           Y           Z
 ---------------------------------------------------------------------
      1          1           0        0.000000    0.000000    0.100000
      2          1           0        0.000000    0.000000    1.100000
 ---------------------------------------------------------------------
 Standard orientation:
 ---------------------------------------------------------------------
 Center     Atomic      Atomic             Coordinates (Angstroms)
 Number     Number       Type             X           Y           Z
 ---------------------------------------------------------------------
      1          1           0        0.000000    0.000000    0.200000
      2          1           0        0.000000    0.000000    1.250000
 ---------------------------------------------------------------------
"#;
        let frame = gaussian::frame_from_log(log, &input).unwrap();
        assert_eq!(frame.atoms[0].symbol, "H");
        assert_eq!(frame.atoms[1].z, 1.25);
    }

    #[test]
    fn parses_last_mopac_coordinate_block() {
        let input = Frame {
            atoms: vec![
                Atom {
                    symbol: "O".to_string(),
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                    extra: Vec::new(),
                },
                Atom {
                    symbol: "H".to_string(),
                    x: 0.0,
                    y: 0.0,
                    z: 1.0,
                    extra: Vec::new(),
                },
            ],
            comment: "0 1".to_string(),
            source_index: 1,
            energy_hartree: None,
            energy_key: None,
            charge: Some(0),
            multiplicity: Some(1),
            metadata: Default::default(),
        };
        let text = r#"
          CARTESIAN COORDINATES
          NO.       ATOM         X         Y         Z
           1         O        0.0000    0.0000    0.0000
           2         H        0.0000    0.0000    1.0000
        PM7
        archived geometry
        source_index=1
        O      0.100000 1 0.200000 1 0.300000 1
        H      0.400000 1 0.500000 1 1.600000 1
        "#;
        let frame = mopac::frame_from_text(text, &input).unwrap();
        assert_eq!(frame.atoms[0].symbol, "O");
        assert_eq!(frame.atoms[0].x, 0.1);
        assert_eq!(frame.atoms[1].z, 1.6);
    }

    #[test]
    fn gaussian_default_energy_regex_covers_common_correlated_outputs() {
        let regex = regex::Regex::new(gaussian::ENERGY_REGEX).unwrap();
        let last_energy = |text: &str| {
            let caps = regex.captures_iter(text).last().unwrap();
            parse_float(caps.get(1).unwrap().as_str()).unwrap()
        };
        assert_eq!(last_energy(" E3= -0.1D+00 EUMP3= -3.0D+00"), -3.0);
        assert_eq!(
            last_energy(" E4(SDTQ)= -0.1D+00 UMP4(SDTQ)= -4.0D+00"),
            -4.0
        );
        assert_eq!(last_energy(" DEMP5 = -0.1D+00 MP5 = -5.0D+00"), -5.0);
        assert_eq!(last_energy(" DE(CORR)= -0.1D+00 E(CORR)= -6.0D+00"), -6.0);
        assert_eq!(last_energy(" CCSD(T)= -7.0D+00"), -7.0);
        assert_eq!(
            last_energy(" Total Energy, E(TD-HF/TD-DFT) = -8.0D+00"),
            -8.0
        );
    }
}
