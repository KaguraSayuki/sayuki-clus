use super::{generated_input_path, shell_word, FrameSpinState};
use crate::run::RunOptions;
use crate::xyz::Frame;
use crate::{Result, SayukiError};
use std::path::{Path, PathBuf};

pub(super) const ENERGY_REGEX: &str = r"(?i)\bEnergy\s*:\s*([-+0-9.EeDd]+)";

pub(super) fn task_label(options: &RunOptions) -> Result<String> {
    match options
        .maple_task
        .trim()
        .to_ascii_lowercase()
        .replace(['_', '-'], "")
        .as_str()
    {
        "sp" | "singlepoint" | "single" => Ok("sp".to_string()),
        "opt" | "optimization" | "optimisation" | "optimize" | "optimise" => Ok("opt".to_string()),
        "freq" | "frequency" | "frequencies" => Ok("freq".to_string()),
        "ts" | "transitionstate" => Ok("ts".to_string()),
        "irc" => Ok("irc".to_string()),
        "scan" | "pesscan" => Ok("scan".to_string()),
        other => Err(SayukiError::new(format!(
            "--maple-task expects sp, opt, freq, ts, irc, or scan, got {}",
            other
        ))),
    }
}

pub(super) fn is_single_point(options: &RunOptions) -> Result<bool> {
    Ok(task_label(options)? == "sp")
}

fn input_path(options: &RunOptions) -> Result<PathBuf> {
    generated_input_path(&options.maple_input, "--maple-input-name")
}

fn input_stem(input: &Path) -> Result<String> {
    input
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .map(|stem| stem.to_string())
        .ok_or_else(|| {
            SayukiError::new(format!(
                "--maple-input-name must have a valid file stem, got {}",
                input.display()
            ))
        })
}

fn sibling_output(input: &Path, suffix: &str) -> Result<PathBuf> {
    let mut output = input.to_path_buf();
    output.set_file_name(format!("{}{}", input_stem(input)?, suffix));
    Ok(output)
}

fn out_path(input: &Path) -> Result<PathBuf> {
    sibling_output(input, ".out")
}

fn opt_result_path(input: &Path) -> Result<PathBuf> {
    sibling_output(input, "_opt.xyz")
}

fn sp_result_path(input: &Path) -> Result<PathBuf> {
    sibling_output(input, ".xyz")
}

pub(super) fn default_result_xyz(options: &RunOptions) -> Result<String> {
    let input = input_path(options)?;
    match task_label(options)?.as_str() {
        "sp" => Ok(sp_result_path(&input)?.to_string_lossy().to_string()),
        "opt" => Ok(opt_result_path(&input)?.to_string_lossy().to_string()),
        task => Err(SayukiError::new(format!(
            "--backend maple currently collects only --maple-task sp or opt; got {}",
            task
        ))),
    }
}

fn validate_optional_nonempty(value: Option<&String>, flag: &str) -> Result<()> {
    if matches!(value, Some(item) if item.trim().is_empty()) {
        return Err(SayukiError::new(format!("{} cannot be empty", flag)));
    }
    Ok(())
}

pub(super) fn validate_options(options: &RunOptions) -> Result<()> {
    if options.maple_bin.trim().is_empty() {
        return Err(SayukiError::new("--maple-bin cannot be empty"));
    }
    if options.maple_model.trim().is_empty() {
        return Err(SayukiError::new("--maple-model cannot be empty"));
    }
    input_path(options)?;
    validate_optional_nonempty(options.maple_device.as_ref(), "--maple-device")?;
    validate_optional_nonempty(options.maple_opt_method.as_ref(), "--maple-opt-method")?;
    validate_optional_nonempty(options.maple_opt_level.as_ref(), "--maple-opt-level")?;
    if matches!(options.maple_opt_max_iter, Some(0)) {
        return Err(SayukiError::new("--maple-opt-max-iter must be positive"));
    }
    match task_label(options)?.as_str() {
        "sp" | "opt" => Ok(()),
        _ if options.result_xyz_explicit => Ok(()),
        task => Err(SayukiError::new(format!(
            "--backend maple needs explicit --result-xyz or [run].result_xyz for --maple-task {}; default collection supports sp and opt",
            task
        ))),
    }
}

fn push_task_param(params: &mut Vec<String>, key: &str, value: Option<&String>) {
    if let Some(value) = value {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            params.push(format!("{}={}", key, trimmed));
        }
    }
}

fn task_header(options: &RunOptions) -> Result<String> {
    match task_label(options)?.as_str() {
        "sp" => Ok("#sp".to_string()),
        "opt" => {
            let mut params = Vec::new();
            push_task_param(&mut params, "method", options.maple_opt_method.as_ref());
            push_task_param(&mut params, "level", options.maple_opt_level.as_ref());
            if let Some(max_iter) = options.maple_opt_max_iter {
                params.push(format!("max_iter={}", max_iter));
            }
            if params.is_empty() {
                Ok("#opt".to_string())
            } else {
                Ok(format!("#opt({})", params.join(",")))
            }
        }
        "freq" => Ok("#freq".to_string()),
        "ts" => Ok("#ts".to_string()),
        "irc" => Ok("#irc".to_string()),
        "scan" => Ok("#scan".to_string()),
        task => Err(SayukiError::new(format!(
            "--maple-task expects sp, opt, freq, ts, irc, or scan, got {}",
            task
        ))),
    }
}

fn build_input(options: &RunOptions) -> Result<String> {
    let mut text = String::new();
    text.push_str(&format!("#model={}\n", options.maple_model.trim()));
    if let Some(device) = &options.maple_device {
        let trimmed = device.trim();
        if !trimmed.is_empty() {
            text.push_str(&format!("#device={}\n", trimmed));
        }
    }
    text.push_str(&task_header(options)?);
    text.push_str("\n\nXYZ input.xyz\n");
    Ok(text)
}

pub(super) fn input_files(
    options: &RunOptions,
    _frame: &Frame,
    _spin: FrameSpinState,
) -> Result<Vec<(PathBuf, String)>> {
    validate_options(options)?;
    Ok(vec![(input_path(options)?, build_input(options)?)])
}

pub(super) fn build_command(options: &RunOptions) -> Result<String> {
    validate_options(options)?;
    let input = input_path(options)?;
    let mut command = options.maple_bin.trim().to_string();
    command.push(' ');
    command.push_str(&shell_word(&input.to_string_lossy()));
    let args = options.maple_args.trim();
    if !args.is_empty() {
        command.push(' ');
        command.push_str(args);
    }
    let out = out_path(&input)?.to_string_lossy().to_string();
    command.push_str(" && if test -f ");
    command.push_str(&shell_word(&out));
    command.push_str("; then cat ");
    command.push_str(&shell_word(&out));
    command.push_str("; fi");
    Ok(command)
}

pub(super) fn log_failure(log_text: &str) -> Option<String> {
    let lower = log_text.to_ascii_lowercase();
    if lower.contains("traceback")
        || lower.contains("maple_error")
        || lower.contains("exception")
        || lower.contains("error:")
    {
        return Some("MAPLE reported an unsuccessful calculation".to_string());
    }
    if !regex::Regex::new(ENERGY_REGEX)
        .map(|regex| regex.is_match(log_text))
        .unwrap_or(false)
    {
        return Some("MAPLE did not report an Energy: line".to_string());
    }
    None
}
