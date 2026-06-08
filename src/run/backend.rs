use super::RunOptions;
use crate::xyz::{parse_float, write_plain_xyz, Atom, Frame};
use crate::{Result, SayukiError};
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};

const XTB_ENERGY_REGEX: &str = r"(?i)TOTAL ENERGY\s+([-+0-9.EeDd]+)";
const ORCA_ENERGY_REGEX: &str = r"(?i)FINAL SINGLE POINT ENERGY\s+([-+0-9.EeDd]+)";
const GAUSSIAN_ENERGY_REGEX: &str = r"(?i)(?:SCF Done:\s+E\([^)]+\)\s*=|EUMP[23]\s*=|UMP4\([^)]*\)\s*=|\bMP5\s*=|E\(CORR\)\s*=|CCSD\(T\)\s*=|Total Energy,\s*E\(TD-HF/TD-DFT\)\s*=)\s*([-+0-9.EeDd]+)";
const MOPAC_ENERGY_REGEX: &str = r"(?i)FINAL HEAT OF FORMATION\s*=\s*([-+0-9.EeDd]+)\s*KCAL";
const ASE_ENERGY_REGEX: &str = r"(?i)\bASE_ENERGY\s*[:=]\s*([-+0-9.EeDd]+)";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunBackend {
    Generic,
    Xtb,
    Orca,
    Gaussian,
    Mopac,
    Ase,
    OpenBabel,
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

fn build_orca_input(options: &RunOptions, spin: FrameSpinState) -> Result<String> {
    generated_input_path(&options.orca_input, "--orca-input-name")?;
    if matches!(options.orca_pal, Some(0)) {
        return Err(SayukiError::new("--orca-pal must be positive"));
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

fn build_orca_command(options: &RunOptions) -> Result<String> {
    let input = generated_input_path(&options.orca_input, "--orca-input-name")?;
    let mut command = options.orca_bin.trim().to_string();
    if command.is_empty() {
        return Err(SayukiError::new("--orca-bin cannot be empty"));
    }
    command.push(' ');
    command.push_str(&shell_word(&input.to_string_lossy()));
    Ok(command)
}

fn gaussian_route(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(SayukiError::new("--gaussian-route cannot be empty"));
    }
    if trimmed.starts_with('#') {
        Ok(trimmed.to_string())
    } else {
        Ok(format!("#P {}", trimmed))
    }
}

fn push_link0_line(text: &mut String, name: &str, value: &str) -> Result<()> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(SayukiError::new(format!("{} cannot be empty", name)));
    }
    text.push('%');
    text.push_str(name);
    text.push('=');
    text.push_str(trimmed);
    text.push('\n');
    Ok(())
}

fn build_gaussian_input(
    options: &RunOptions,
    frame: &Frame,
    spin: FrameSpinState,
) -> Result<String> {
    generated_input_path(&options.gaussian_input, "--gaussian-input-name")?;
    if matches!(options.gaussian_nprocshared, Some(0)) {
        return Err(SayukiError::new("--gaussian-nprocshared must be positive"));
    }

    let mut text = String::new();
    if let Some(chk) = &options.gaussian_chk {
        push_link0_line(&mut text, "Chk", chk)?;
    }
    if let Some(mem) = &options.gaussian_mem {
        push_link0_line(&mut text, "Mem", mem)?;
    }
    if let Some(nproc) = options.gaussian_nprocshared {
        text.push_str(&format!("%NProcShared={}\n", nproc));
    }
    let link0 = options.gaussian_link0.trim();
    if !link0.is_empty() {
        text.push_str(link0);
        if !link0.ends_with('\n') {
            text.push('\n');
        }
    }

    text.push_str(&gaussian_route(&options.gaussian_route)?);
    text.push_str("\n\n");
    let title = options.gaussian_title.trim();
    if title.is_empty() {
        text.push_str("SayukiClus frame\n\n");
    } else {
        text.push_str(title);
        text.push_str("\n\n");
    }
    text.push_str(&format!("{} {}\n", spin.charge, spin.multiplicity));
    for atom in &frame.atoms {
        text.push_str(&format!(
            "{:<3} {:>16.8} {:>16.8} {:>16.8}\n",
            atom.symbol, atom.x, atom.y, atom.z
        ));
    }
    text.push('\n');

    let sections = options.gaussian_extra_sections.trim();
    if !sections.is_empty() {
        text.push_str(sections);
        if !sections.ends_with('\n') {
            text.push('\n');
        }
        text.push('\n');
    }
    Ok(text)
}

fn build_gaussian_command(options: &RunOptions) -> Result<String> {
    let input = generated_input_path(&options.gaussian_input, "--gaussian-input-name")?;
    let mut command = options.gaussian_bin.trim().to_string();
    if command.is_empty() {
        return Err(SayukiError::new("--gaussian-bin cannot be empty"));
    }
    command.push_str(" < ");
    command.push_str(&shell_word(&input.to_string_lossy()));
    Ok(command)
}

fn keyword_present(keywords: &str, wanted: &str) -> bool {
    keywords.split_whitespace().any(|item| {
        let name = item
            .split_once('=')
            .map(|(name, _)| name)
            .unwrap_or(item)
            .trim_matches(|ch: char| !ch.is_ascii_alphanumeric());
        name.eq_ignore_ascii_case(wanted)
    })
}

fn mopac_spin_keyword(multiplicity: i32) -> String {
    let spin_twice = multiplicity - 1;
    if spin_twice % 2 == 0 {
        format!("MS={}", spin_twice / 2)
    } else {
        format!("MS={}.5", spin_twice / 2)
    }
}

fn build_mopac_keywords(options: &RunOptions, spin: FrameSpinState) -> Result<String> {
    let trimmed = options.mopac_keywords.trim();
    if trimmed.is_empty() {
        return Err(SayukiError::new("--mopac-keywords cannot be empty"));
    }
    if spin.multiplicity < 1 {
        return Err(SayukiError::new("--multiplicity must be positive"));
    }

    let mut keywords = trimmed.to_string();
    if spin.charge != 0 && !keyword_present(&keywords, "CHARGE") {
        keywords.push_str(&format!(" CHARGE={}", spin.charge));
    }
    if spin.multiplicity > 1 && !keyword_present(&keywords, "MS") {
        keywords.push(' ');
        keywords.push_str(&mopac_spin_keyword(spin.multiplicity));
    }
    if (spin.uhf > 0 || spin.multiplicity > 1) && !keyword_present(&keywords, "UHF") {
        keywords.push_str(" UHF");
    }
    Ok(keywords)
}

fn build_mopac_input(options: &RunOptions, frame: &Frame, spin: FrameSpinState) -> Result<String> {
    generated_input_path(&options.mopac_input, "--mopac-input-name")?;

    let mut text = String::new();
    text.push_str(&build_mopac_keywords(options, spin)?);
    text.push('\n');
    let title = options.mopac_title.trim();
    text.push_str(if title.is_empty() {
        "SayukiClus frame"
    } else {
        title
    });
    text.push('\n');
    text.push_str(&format!("source_index={}\n", frame.source_index));
    for atom in &frame.atoms {
        text.push_str(&format!(
            "{:<3} {:>16.8} 1 {:>16.8} 1 {:>16.8} 1\n",
            atom.symbol, atom.x, atom.y, atom.z
        ));
    }

    let extra = options.mopac_extra_lines.trim();
    if !extra.is_empty() {
        text.push_str(extra);
        if !extra.ends_with('\n') {
            text.push('\n');
        }
    }
    Ok(text)
}

fn mopac_output_stem(input: &Path) -> PathBuf {
    let mut output = input.to_path_buf();
    if matches!(
        input.extension().and_then(|ext| ext.to_str()),
        Some(ext) if ext.eq_ignore_ascii_case("mop")
            || ext.eq_ignore_ascii_case("dat")
            || ext.eq_ignore_ascii_case("arc")
    ) {
        output.set_extension("");
    }
    output
}

fn build_mopac_command(options: &RunOptions) -> Result<String> {
    let input = generated_input_path(&options.mopac_input, "--mopac-input-name")?;
    let mut command = options.mopac_bin.trim().to_string();
    if command.is_empty() {
        return Err(SayukiError::new("--mopac-bin cannot be empty"));
    }
    command.push(' ');
    command.push_str(&shell_word(&input.to_string_lossy()));
    let stem = mopac_output_stem(&input);
    let out = stem.with_extension("out").to_string_lossy().to_string();
    let arc = stem.with_extension("arc").to_string_lossy().to_string();
    command.push_str(" && if test -f ");
    command.push_str(&shell_word(&out));
    command.push_str("; then cat ");
    command.push_str(&shell_word(&out));
    command.push_str("; fi && if test -f ");
    command.push_str(&shell_word(&arc));
    command.push_str("; then cat ");
    command.push_str(&shell_word(&arc));
    command.push_str("; fi");
    Ok(command)
}

fn openbabel_minimize_enabled(options: &RunOptions) -> bool {
    options.openbabel_minimize
        || options.openbabel_forcefield.is_some()
        || options.openbabel_steps.is_some()
        || options.openbabel_crit.is_some()
        || options.openbabel_sd
        || options.openbabel_newton
        || options.openbabel_log
}

fn validate_openbabel_options(options: &RunOptions) -> Result<()> {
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

fn build_openbabel_command(options: &RunOptions) -> Result<String> {
    validate_openbabel_options(options)?;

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
    if openbabel_minimize_enabled(options) {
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

fn ase_script_frame_name(options: &RunOptions) -> Result<PathBuf> {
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

fn validate_ase_options(options: &RunOptions) -> Result<()> {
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
    ase_script_frame_name(options)?;
    Ok(())
}

fn build_ase_command(options: &RunOptions) -> Result<String> {
    validate_ase_options(options)?;
    let script_name = ase_script_frame_name(options)?;
    let mut command = String::new();
    command.push_str("SAYUKICLUS_INPUT='input.xyz'");
    command.push_str(" SAYUKICLUS_OUTPUT='{output}'");
    command.push_str(" SAYUKICLUS_CHARGE='{charge}'");
    command.push_str(" SAYUKICLUS_MULTIPLICITY='{multiplicity}'");
    command.push_str(" SAYUKICLUS_UHF='{uhf}'");
    command.push_str(" SAYUKICLUS_FRAME_INDEX='{index}' ");
    command.push_str(options.ase_python.trim());
    command.push(' ');
    command.push_str(&shell_word(&script_name.to_string_lossy()));
    Ok(command)
}

pub(crate) fn backend_input_files(
    options: &RunOptions,
    spin: FrameSpinState,
    frame: &Frame,
) -> Result<Vec<(PathBuf, String)>> {
    match options.backend {
        RunBackend::Generic | RunBackend::Xtb | RunBackend::OpenBabel => Ok(Vec::new()),
        RunBackend::Orca => Ok(vec![(
            generated_input_path(&options.orca_input, "--orca-input-name")?,
            build_orca_input(options, spin)?,
        )]),
        RunBackend::Gaussian => Ok(vec![(
            generated_input_path(&options.gaussian_input, "--gaussian-input-name")?,
            build_gaussian_input(options, frame, spin)?,
        )]),
        RunBackend::Mopac => Ok(vec![(
            generated_input_path(&options.mopac_input, "--mopac-input-name")?,
            build_mopac_input(options, frame, spin)?,
        )]),
        RunBackend::Ase => {
            validate_ase_options(options)?;
            let script = options
                .ase_script
                .as_ref()
                .expect("ASE script validated by validate_ase_options");
            Ok(vec![(
                ase_script_frame_name(options)?,
                fs::read_to_string(script).map_err(|err| {
                    SayukiError::new(format!(
                        "failed to read --ase-script {}: {}",
                        script.display(),
                        err
                    ))
                })?,
            )])
        }
    }
}

pub(crate) fn backend_log_failure(options: &RunOptions, log_text: &str) -> Option<String> {
    match options.backend {
        RunBackend::Gaussian if log_text.contains("Error termination") => {
            Some("Gaussian reported Error termination".to_string())
        }
        RunBackend::Mopac
            if log_text.contains("CALCULATION ABANDONED")
                || log_text.contains("UNABLE TO ACHIEVE SCF")
                || log_text.contains("NOT ENOUGH TIME FOR ANOTHER CYCLE") =>
        {
            Some("MOPAC reported an unsuccessful calculation".to_string())
        }
        RunBackend::OpenBabel if openbabel_log_failed(log_text) => {
            Some("Open Babel reported no converted molecule".to_string())
        }
        RunBackend::Ase
            if log_text.contains("Traceback (most recent call last)")
                || log_text.contains("ASE_BRIDGE_ERROR") =>
        {
            Some("ASE bridge reported an unsuccessful calculation".to_string())
        }
        _ => None,
    }
}

fn openbabel_log_failed(log_text: &str) -> bool {
    log_text.contains("Open Babel Error")
        || log_text.lines().any(|line| {
            let line = line.trim();
            line.starts_with("0 molecule converted") || line.starts_with("0 molecules converted")
        })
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
        RunBackend::Gaussian => {
            let mut result_frame =
                gaussian_frame_from_log(log_text, input_frame).unwrap_or_else(|| {
                    fallback_frame(input_frame, "Gaussian single-point fallback geometry")
                });
            result_frame.source_index = input_frame.source_index;
            write_plain_xyz(result_path, &[result_frame])
        }
        RunBackend::Mopac => {
            let mut output_text = log_text.to_string();
            let stem = mopac_output_stem(&generated_input_path(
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
            let mut result_frame = mopac_frame_from_text(&output_text, input_frame)
                .unwrap_or_else(|| fallback_frame(input_frame, "MOPAC fallback geometry"));
            result_frame.source_index = input_frame.source_index;
            write_plain_xyz(result_path, &[result_frame])
        }
        RunBackend::Ase => Ok(()),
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
                resolved.command_template = build_xtb_command(&resolved)?;
            }
            if resolved.result_xyz == "input.xyz" {
                resolved.result_xyz = "xtbopt.xyz".to_string();
            }
            if resolved.energy_regex.is_none() {
                resolved.energy_regex = Some(XTB_ENERGY_REGEX.to_string());
            }
        }
        RunBackend::Orca => {
            if matches!(resolved.orca_pal, Some(0)) {
                return Err(SayukiError::new("--orca-pal must be positive"));
            }
            generated_input_path(&resolved.orca_input, "--orca-input-name")?;
            if resolved.command_template.trim().is_empty() {
                resolved.command_template = build_orca_command(&resolved)?;
            }
            if resolved.result_xyz == "input.xyz" {
                resolved.result_xyz = "orca.xyz".to_string();
            }
            if resolved.energy_regex.is_none() {
                resolved.energy_regex = Some(ORCA_ENERGY_REGEX.to_string());
            }
        }
        RunBackend::Gaussian => {
            if matches!(resolved.gaussian_nprocshared, Some(0)) {
                return Err(SayukiError::new("--gaussian-nprocshared must be positive"));
            }
            generated_input_path(&resolved.gaussian_input, "--gaussian-input-name")?;
            gaussian_route(&resolved.gaussian_route)?;
            if resolved.command_template.trim().is_empty() {
                resolved.command_template = build_gaussian_command(&resolved)?;
            }
            if resolved.result_xyz == "input.xyz" {
                resolved.result_xyz = "gaussian.xyz".to_string();
            }
            if resolved.energy_regex.is_none() {
                resolved.energy_regex = Some(GAUSSIAN_ENERGY_REGEX.to_string());
            }
        }
        RunBackend::Mopac => {
            generated_input_path(&resolved.mopac_input, "--mopac-input-name")?;
            build_mopac_keywords(
                &resolved,
                FrameSpinState {
                    charge: resolved.charge.unwrap_or(0),
                    multiplicity: resolved.multiplicity.unwrap_or(1),
                    uhf: resolved.uhf.unwrap_or(0),
                },
            )?;
            if resolved.command_template.trim().is_empty() {
                resolved.command_template = build_mopac_command(&resolved)?;
            }
            if resolved.result_xyz == "input.xyz" {
                resolved.result_xyz = "mopac.xyz".to_string();
            }
            if resolved.energy_regex.is_none() {
                resolved.energy_regex = Some(MOPAC_ENERGY_REGEX.to_string());
            }
            if !resolved.energy_unit_explicit {
                resolved.energy_unit = super::EnergyUnit::KcalMol;
            }
        }
        RunBackend::Ase => {
            validate_ase_options(&resolved)?;
            if resolved.result_xyz == "input.xyz" {
                resolved.result_xyz = resolved.ase_result.clone();
            }
            if resolved.command_template.trim().is_empty() {
                resolved.command_template = build_ase_command(&resolved)?;
            }
            if resolved.energy_regex.is_none() {
                resolved.energy_regex = Some(
                    resolved
                        .ase_energy_regex
                        .clone()
                        .unwrap_or_else(|| ASE_ENERGY_REGEX.to_string()),
                );
            }
            if !resolved.energy_unit_explicit {
                resolved.energy_unit = resolved.ase_energy_unit.unwrap_or(super::EnergyUnit::Ev);
            }
        }
        RunBackend::OpenBabel => {
            validate_openbabel_options(&resolved)?;
            if resolved.result_xyz == "input.xyz" {
                resolved.result_xyz = "obabel.xyz".to_string();
            }
            if resolved.command_template.trim().is_empty() {
                resolved.command_template = build_openbabel_command(&resolved)?;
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

fn gaussian_frame_from_log(log_text: &str, input_frame: &Frame) -> Option<Frame> {
    let atoms = last_gaussian_orientation(log_text, input_frame)?;
    let mut frame = input_frame.clone();
    frame.atoms = atoms;
    Some(frame)
}

fn last_gaussian_orientation(log_text: &str, input_frame: &Frame) -> Option<Vec<Atom>> {
    let lines = log_text.lines().collect::<Vec<_>>();
    let mut last = None;
    for (index, line) in lines.iter().enumerate() {
        if line.contains("Standard orientation:") || line.contains("Input orientation:") {
            if let Some(atoms) = parse_gaussian_orientation_block(&lines, index, input_frame) {
                last = Some(atoms);
            }
        }
    }
    last
}

fn parse_gaussian_orientation_block(
    lines: &[&str],
    header_index: usize,
    input_frame: &Frame,
) -> Option<Vec<Atom>> {
    let mut rows = Vec::new();
    let mut dash_count = 0usize;
    let mut in_rows = false;
    for line in lines.iter().skip(header_index + 1) {
        if line.trim_start().starts_with("-----") {
            dash_count += 1;
            if dash_count == 2 {
                in_rows = true;
                continue;
            }
            if dash_count >= 3 {
                break;
            }
            continue;
        }
        if !in_rows {
            continue;
        }
        let parts = line.split_whitespace().collect::<Vec<_>>();
        if parts.len() < 6 {
            continue;
        }
        let atomic_number = parts[1].parse::<usize>().ok()?;
        let x = parse_float(parts[3]).ok()?;
        let y = parse_float(parts[4]).ok()?;
        let z = parse_float(parts[5]).ok()?;
        rows.push((atomic_number, x, y, z));
    }
    if rows.is_empty() {
        return None;
    }

    let use_input_symbols = rows.len() == input_frame.atoms.len();
    rows.into_iter()
        .enumerate()
        .map(|(index, (atomic_number, x, y, z))| {
            let symbol = if use_input_symbols {
                input_frame.atoms[index].symbol.clone()
            } else {
                atomic_number_symbol(atomic_number)
                    .unwrap_or("X")
                    .to_string()
            };
            Atom {
                symbol,
                x,
                y,
                z,
                extra: Vec::new(),
            }
        })
        .collect::<Vec<_>>()
        .into()
}

fn mopac_frame_from_text(text: &str, input_frame: &Frame) -> Option<Frame> {
    let atoms = last_mopac_coordinate_block(text, input_frame)?;
    let mut frame = input_frame.clone();
    frame.atoms = atoms;
    Some(frame)
}

fn last_mopac_coordinate_block(text: &str, input_frame: &Frame) -> Option<Vec<Atom>> {
    let mut last = None;
    let mut current = Vec::new();
    let expected = input_frame.atoms.len();
    for line in text.lines() {
        if let Some(atom) = parse_mopac_atom_line(line) {
            current.push(atom);
            if current.len() == expected {
                last = Some(symbols_from_input(current.clone(), input_frame));
                current.clear();
            }
        } else if !current.is_empty() {
            current.clear();
        }
    }
    last
}

fn symbols_from_input(mut atoms: Vec<Atom>, input_frame: &Frame) -> Vec<Atom> {
    if atoms.len() == input_frame.atoms.len() {
        for (atom, input) in atoms.iter_mut().zip(&input_frame.atoms) {
            if atom.symbol == "X" {
                atom.symbol = input.symbol.clone();
            }
        }
    }
    atoms
}

fn parse_mopac_atom_line(line: &str) -> Option<Atom> {
    let parts = line.split_whitespace().collect::<Vec<_>>();
    if parts.len() < 4 {
        return None;
    }

    if let Some(symbol) = parse_atom_symbol(parts[0]) {
        if let Some((x, y, z)) = parse_coordinate_triplet(&parts, 1, 3, 5) {
            return Some(atom(symbol, x, y, z));
        }
        if let Some((x, y, z)) = parse_coordinate_triplet(&parts, 1, 2, 3) {
            return Some(atom(symbol, x, y, z));
        }
    }

    if parts[0].parse::<usize>().is_ok() && parts.len() >= 5 {
        if let Some(symbol) = parse_atom_symbol(parts[1]) {
            if let Some((x, y, z)) = parse_coordinate_triplet(&parts, 2, 4, 6) {
                return Some(atom(symbol, x, y, z));
            }
            if let Some((x, y, z)) = parse_coordinate_triplet(&parts, 2, 3, 4) {
                return Some(atom(symbol, x, y, z));
            }
        }
    }

    None
}

fn parse_atom_symbol(raw: &str) -> Option<String> {
    if let Ok(number) = raw.parse::<usize>() {
        return atomic_number_symbol(number).map(|symbol| symbol.to_string());
    }
    let symbol = raw
        .trim_matches(|ch: char| !ch.is_ascii_alphabetic())
        .split_once('(')
        .map(|(symbol, _)| symbol)
        .unwrap_or(raw);
    if symbol.is_empty() || symbol.len() > 3 || !symbol.chars().all(|ch| ch.is_ascii_alphabetic()) {
        return None;
    }
    Some(symbol.to_string())
}

fn parse_coordinate_triplet(
    parts: &[&str],
    x_index: usize,
    y_index: usize,
    z_index: usize,
) -> Option<(f64, f64, f64)> {
    let x = parse_float(parts.get(x_index)?).ok()?;
    let y = parse_float(parts.get(y_index)?).ok()?;
    let z = parse_float(parts.get(z_index)?).ok()?;
    Some((x, y, z))
}

fn atom(symbol: String, x: f64, y: f64, z: f64) -> Atom {
    Atom {
        symbol,
        x,
        y,
        z,
        extra: Vec::new(),
    }
}

fn atomic_number_symbol(number: usize) -> Option<&'static str> {
    const SYMBOLS: [&str; 119] = [
        "", "H", "He", "Li", "Be", "B", "C", "N", "O", "F", "Ne", "Na", "Mg", "Al", "Si", "P", "S",
        "Cl", "Ar", "K", "Ca", "Sc", "Ti", "V", "Cr", "Mn", "Fe", "Co", "Ni", "Cu", "Zn", "Ga",
        "Ge", "As", "Se", "Br", "Kr", "Rb", "Sr", "Y", "Zr", "Nb", "Mo", "Tc", "Ru", "Rh", "Pd",
        "Ag", "Cd", "In", "Sn", "Sb", "Te", "I", "Xe", "Cs", "Ba", "La", "Ce", "Pr", "Nd", "Pm",
        "Sm", "Eu", "Gd", "Tb", "Dy", "Ho", "Er", "Tm", "Yb", "Lu", "Hf", "Ta", "W", "Re", "Os",
        "Ir", "Pt", "Au", "Hg", "Tl", "Pb", "Bi", "Po", "At", "Rn", "Fr", "Ra", "Ac", "Th", "Pa",
        "U", "Np", "Pu", "Am", "Cm", "Bk", "Cf", "Es", "Fm", "Md", "No", "Lr", "Rf", "Db", "Sg",
        "Bh", "Hs", "Mt", "Ds", "Rg", "Cn", "Nh", "Fl", "Mc", "Lv", "Ts", "Og",
    ];
    SYMBOLS
        .get(number)
        .copied()
        .filter(|symbol| !symbol.is_empty())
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
        assert_eq!(resolved.energy_regex.as_deref(), Some(XTB_ENERGY_REGEX));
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
        assert_eq!(resolved.command_template, "orca orca.inp");
        assert_eq!(resolved.result_xyz, "orca.xyz");
        assert_eq!(resolved.energy_regex.as_deref(), Some(ORCA_ENERGY_REGEX));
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
            Some(GAUSSIAN_ENERGY_REGEX)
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
        assert_eq!(resolved.energy_regex.as_deref(), Some(MOPAC_ENERGY_REGEX));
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
        assert_eq!(resolved.energy_regex.as_deref(), Some(ASE_ENERGY_REGEX));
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
        assert!(!openbabel_log_failed("10 molecules converted"));
        assert!(openbabel_log_failed("0 molecules converted"));
        assert!(openbabel_log_failed("Open Babel Error in conversion"));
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
        let frame = gaussian_frame_from_log(log, &input).unwrap();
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
        let frame = mopac_frame_from_text(text, &input).unwrap();
        assert_eq!(frame.atoms[0].symbol, "O");
        assert_eq!(frame.atoms[0].x, 0.1);
        assert_eq!(frame.atoms[1].z, 1.6);
    }

    #[test]
    fn gaussian_default_energy_regex_covers_common_correlated_outputs() {
        let regex = regex::Regex::new(GAUSSIAN_ENERGY_REGEX).unwrap();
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
