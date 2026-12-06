use super::{SampleCollect, SampleCollectPath, SampleOptions, SampleOutputKind};
use sayuki_core::{Result, SayukiError};
use std::path::{Component, Path, PathBuf};

pub(super) fn script_copy_name(options: &SampleOptions) -> Result<PathBuf> {
    let Some(script) = &options.ase_script else {
        return Err(SayukiError::new(
            "--ase-script is required for --engine ase-md",
        ));
    };
    let Some(name) = script.file_name().and_then(|name| name.to_str()) else {
        return Err(SayukiError::new("--ase-script must point to a file"));
    };
    relative_path(name, "--ase-script")
}

pub(super) fn validate_options(options: &SampleOptions) -> Result<()> {
    if options.ase_python.trim().is_empty() {
        return Err(SayukiError::new("--ase-python cannot be empty"));
    }
    let Some(script) = &options.ase_script else {
        return Err(SayukiError::new(
            "--ase-script is required for --engine ase-md",
        ));
    };
    if !script.is_file() {
        return Err(SayukiError::new(format!(
            "--ase-script not found or not a file: {}",
            script.display()
        )));
    }
    if let Some(0) = options.threads {
        return Err(SayukiError::new("--threads must be positive when provided"));
    }
    if options.collect != SampleCollect::Conformers {
        return Err(SayukiError::new(
            "--engine ase-md currently supports --collect conformers only",
        ));
    }
    relative_path(&options.ase_sample_output, "--ase-output")?;
    script_copy_name(options)?;
    Ok(())
}

pub(super) fn collect_paths(
    options: &SampleOptions,
    workdir: &Path,
) -> Result<Vec<SampleCollectPath>> {
    validate_options(options)?;
    Ok(vec![SampleCollectPath {
        kind: SampleOutputKind::Conformers,
        path: workdir.join(relative_path(&options.ase_sample_output, "--ase-output")?),
    }])
}

pub(super) fn build_command(options: &SampleOptions) -> Result<String> {
    validate_options(options)?;
    let script_name = script_copy_name(options)?;
    let mut command = String::new();
    push_env(&mut command, "SAYUKICLUS_ENGINE", "ase-md");
    push_env(&mut command, "SAYUKICLUS_INPUT", "input.xyz");
    push_env(
        &mut command,
        "SAYUKICLUS_OUTPUT",
        options.ase_sample_output.trim(),
    );
    push_env(
        &mut command,
        "SAYUKICLUS_CHARGE",
        &options
            .charge
            .map(|value| value.to_string())
            .unwrap_or_else(|| "0".to_string()),
    );
    push_env(
        &mut command,
        "SAYUKICLUS_UHF",
        &options
            .uhf
            .map(|value| value.to_string())
            .unwrap_or_else(|| "0".to_string()),
    );
    if let Some(threads) = options.threads {
        push_env(&mut command, "SAYUKICLUS_THREADS", &threads.to_string());
    }
    if let Some(value) = options.ase_temperature_kelvin {
        push_env(
            &mut command,
            "SAYUKICLUS_TEMPERATURE_K",
            &format!("{:.6}", value),
        );
    }
    if let Some(value) = options.ase_timestep_fs {
        push_env(
            &mut command,
            "SAYUKICLUS_TIMESTEP_FS",
            &format!("{:.6}", value),
        );
    }
    if let Some(value) = options.ase_friction {
        push_env(
            &mut command,
            "SAYUKICLUS_FRICTION",
            &format!("{:.6}", value),
        );
    }
    if let Some(value) = options.ase_model.as_ref() {
        push_env(&mut command, "SAYUKICLUS_MODEL", value);
    }
    if let Some(value) = options.ase_seed {
        push_env(&mut command, "SAYUKICLUS_SEED", &value.to_string());
    }
    if let Some(value) = options.ase_device.as_ref() {
        push_env(&mut command, "SAYUKICLUS_DEVICE", value);
    }
    command.push(' ');
    command.push_str(options.ase_python.trim());
    command.push(' ');
    command.push_str(&shell_word(&script_name.to_string_lossy()));
    let args = options.ase_args.trim();
    if !args.is_empty() {
        command.push(' ');
        command.push_str(args);
    }
    Ok(command)
}

fn push_env(command: &mut String, key: &str, value: &str) {
    if !command.is_empty() {
        command.push(' ');
    }
    command.push_str(key);
    command.push('=');
    command.push_str(&shell_word(value));
}

fn relative_path(raw: &str, flag: &str) -> Result<PathBuf> {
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
            "{} must be a relative path inside the sample work directory",
            flag
        )));
    }
    Ok(path)
}

fn shell_word(raw: &str) -> String {
    if raw.chars().all(|ch| {
        ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | '/' | ':' | '+' | '=' | ',')
    }) {
        return raw.to_string();
    }
    format!("'{}'", raw.replace('\'', "'\\''"))
}
