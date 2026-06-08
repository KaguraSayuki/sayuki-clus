use crate::xyz::{parse_float, read_xyz, write_plain_xyz, Frame};
use crate::{Result, SayukiError};
use regex::Regex;
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

const XTB_ENERGY_REGEX: &str = r"(?i)TOTAL ENERGY\s+([-+0-9.EeDd]+)";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunBackend {
    Generic,
    Xtb,
}

#[derive(Clone, Debug)]
pub struct RunOptions {
    pub input_path: PathBuf,
    pub output_path: PathBuf,
    pub command_template: String,
    pub result_xyz: String,
    pub work_root: Option<PathBuf>,
    pub first: Option<usize>,
    pub energy_regex: Option<String>,
    pub jobs: usize,
    pub resume: bool,
    pub backend: RunBackend,
    pub xtb_bin: String,
    pub xtb_args: String,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            input_path: PathBuf::from("traj.xyz"),
            output_path: PathBuf::from("isomers.xyz"),
            command_template: String::new(),
            result_xyz: "input.xyz".to_string(),
            work_root: None,
            first: None,
            energy_regex: None,
            jobs: 1,
            resume: false,
            backend: RunBackend::Generic,
            xtb_bin: "xtb".to_string(),
            xtb_args: String::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct FrameRun {
    pub index: usize,
    pub workdir: PathBuf,
    pub command: String,
    pub status: i32,
    pub result_xyz: Option<PathBuf>,
    pub reused: bool,
}

#[derive(Debug)]
struct FrameJobOutput {
    run: FrameRun,
    frame: Option<Frame>,
    error: Option<String>,
}

fn timestamp() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!("{}-{}", now, std::process::id())
}

fn default_work_root() -> PathBuf {
    PathBuf::from(".sayukiclus").join(format!("run-{}", timestamp()))
}

fn build_xtb_command(xtb_bin: &str, xtb_args: &str) -> String {
    let mut command = format!("{} input.xyz --opt", xtb_bin.trim());
    let args = xtb_args.trim();
    if !args.is_empty() {
        command.push(' ');
        command.push_str(args);
    }
    command
}

fn resolve_run_options(options: &RunOptions) -> Result<RunOptions> {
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

fn render_command(template: &str, frame_dir: &Path, index: usize, result_xyz: &str) -> String {
    template
        .replace("{input}", "input.xyz")
        .replace("{output}", result_xyz)
        .replace("{index}", &index.to_string())
        .replace("{frame}", &index.to_string())
        .replace("{workdir}", &frame_dir.to_string_lossy())
}

fn run_shell_command(command: &str, cwd: &Path) -> Result<(i32, String)> {
    #[cfg(windows)]
    let output = Command::new("cmd")
        .arg("/C")
        .arg(command)
        .current_dir(cwd)
        .output()?;
    #[cfg(not(windows))]
    let output = Command::new("sh")
        .arg("-c")
        .arg(command)
        .current_dir(cwd)
        .output()?;

    let mut log = String::new();
    log.push_str(&String::from_utf8_lossy(&output.stdout));
    log.push_str(&String::from_utf8_lossy(&output.stderr));
    Ok((output.status.code().unwrap_or(-1), log))
}

fn extract_energy(log_text: &str, regex: &Regex) -> Option<f64> {
    let captures = regex.captures(log_text)?;
    let matched = captures.get(1).or_else(|| captures.get(0))?;
    parse_float(matched.as_str()).ok()
}

fn apply_log_energy(frame: &mut Frame, log_text: &str, regex: Option<&Regex>) {
    let Some(regex) = regex else {
        return;
    };
    let Some(energy) = extract_energy(log_text, regex) else {
        return;
    };
    frame.energy_hartree = Some(energy);
    if frame.comment.trim().is_empty() {
        frame.comment = format!("E={:.12}", energy);
    } else if !frame.comment.contains("E=") {
        frame.comment = format!("{} E={:.12}", frame.comment.trim(), energy);
    }
}

fn selected_frames(frames: Vec<Frame>, first: Option<usize>) -> Result<Vec<Frame>> {
    match first {
        Some(0) => Err(SayukiError::new("--first must be positive when provided")),
        Some(count) => Ok(frames.into_iter().take(count).collect()),
        None => Ok(frames),
    }
}

fn read_result_frame(result_path: &Path, input_frame: &Frame) -> Result<Frame> {
    if !result_path.exists() {
        return Ok(input_frame.clone());
    }
    let mut result_frames = read_xyz(result_path, None)?;
    let mut result_frame = result_frames.remove(0);
    result_frame.source_index = input_frame.source_index;
    Ok(result_frame)
}

fn can_reuse(status_path: &Path, result_path: &Path) -> bool {
    result_path.exists()
        && fs::read_to_string(status_path)
            .map(|text| text.contains("\"status\":0"))
            .unwrap_or(false)
}

fn process_frame(
    root: &Path,
    options: &RunOptions,
    energy_regex: Option<&Regex>,
    index: usize,
    frame: Frame,
) -> Result<FrameJobOutput> {
    let frame_dir = root.join(format!("frame_{:06}", index));
    fs::create_dir_all(&frame_dir)?;

    let command = render_command(
        &options.command_template,
        &frame_dir,
        index,
        &options.result_xyz,
    );
    let result_path = frame_dir.join(&options.result_xyz);
    let status_path = frame_dir.join("status.json");

    if options.resume && can_reuse(&status_path, &result_path) {
        let mut result_frame = read_result_frame(&result_path, &frame)?;
        if let Ok(log_text) = fs::read_to_string(frame_dir.join("run.log")) {
            apply_log_energy(&mut result_frame, &log_text, energy_regex);
        }
        let run = FrameRun {
            index,
            workdir: frame_dir,
            command,
            status: 0,
            result_xyz: Some(result_path),
            reused: true,
        };
        return Ok(FrameJobOutput {
            run,
            frame: Some(result_frame),
            error: None,
        });
    }

    write_plain_xyz(frame_dir.join("input.xyz"), std::slice::from_ref(&frame))?;

    let (status, log_text) = run_shell_command(&command, &frame_dir)?;
    fs::write(frame_dir.join("run.log"), &log_text)?;

    let mut result_frame = read_result_frame(&result_path, &frame)?;
    apply_log_energy(&mut result_frame, &log_text, energy_regex);

    let run = FrameRun {
        index,
        workdir: frame_dir.clone(),
        command,
        status,
        result_xyz: result_path.exists().then_some(result_path),
        reused: false,
    };
    write_frame_status(frame_dir.join("status.json"), &run)?;

    if status != 0 {
        let error = format!(
            "frame {} command failed with status {}; see {}",
            index,
            status,
            frame_dir.join("run.log").display()
        );
        return Ok(FrameJobOutput {
            run,
            frame: None,
            error: Some(error),
        });
    }

    Ok(FrameJobOutput {
        run,
        frame: Some(result_frame),
        error: None,
    })
}

fn run_frames_sequential(
    root: &Path,
    options: &RunOptions,
    energy_regex: Option<&Regex>,
    frames: Vec<Frame>,
) -> Result<Vec<FrameJobOutput>> {
    let mut outputs = Vec::with_capacity(frames.len());
    for (offset, frame) in frames.into_iter().enumerate() {
        let output = process_frame(root, options, energy_regex, offset + 1, frame)?;
        let has_error = output.error.is_some();
        outputs.push(output);
        if has_error {
            break;
        }
    }
    Ok(outputs)
}

fn run_frames_parallel(
    root: &Path,
    options: &RunOptions,
    energy_regex: Option<Regex>,
    frames: Vec<Frame>,
) -> Result<Vec<FrameJobOutput>> {
    let worker_count = options.jobs.min(frames.len());
    let queue = frames
        .into_iter()
        .enumerate()
        .map(|(offset, frame)| (offset + 1, frame))
        .collect::<VecDeque<_>>();
    let queue = Arc::new(Mutex::new(queue));
    let root = Arc::new(root.to_path_buf());
    let options = Arc::new(options.clone());
    let energy_regex = Arc::new(energy_regex);

    let mut handles = Vec::with_capacity(worker_count);
    for _ in 0..worker_count {
        let queue = Arc::clone(&queue);
        let root = Arc::clone(&root);
        let options = Arc::clone(&options);
        let energy_regex = Arc::clone(&energy_regex);
        handles.push(thread::spawn(move || {
            let mut outputs = Vec::new();
            loop {
                let next = queue.lock().expect("frame queue poisoned").pop_front();
                let Some((index, frame)) = next else {
                    break;
                };
                let output = process_frame(
                    &root,
                    &options,
                    energy_regex.as_ref().as_ref(),
                    index,
                    frame,
                )?;
                outputs.push(output);
            }
            Ok::<_, SayukiError>(outputs)
        }));
    }

    let mut outputs = Vec::new();
    let mut errors = Vec::new();
    for handle in handles {
        match handle.join() {
            Ok(Ok(mut items)) => outputs.append(&mut items),
            Ok(Err(err)) => errors.push(err.to_string()),
            Err(_) => errors.push("worker thread panicked".to_string()),
        }
    }
    outputs.sort_by_key(|output| output.run.index);

    if !errors.is_empty() {
        return Err(SayukiError::new(errors.join("; ")));
    }
    Ok(outputs)
}

pub fn run_batch(options: &RunOptions) -> Result<Vec<FrameRun>> {
    let options = resolve_run_options(options)?;
    let frames = selected_frames(read_xyz(&options.input_path, None)?, options.first)?;
    if frames.is_empty() {
        return Err(SayukiError::new("no frames selected"));
    }

    let root = options.work_root.clone().unwrap_or_else(default_work_root);
    fs::create_dir_all(&root)?;
    let energy_regex = options
        .energy_regex
        .as_deref()
        .map(Regex::new)
        .transpose()?;

    let outputs = if options.jobs == 1 {
        run_frames_sequential(&root, &options, energy_regex.as_ref(), frames)?
    } else {
        run_frames_parallel(&root, &options, energy_regex, frames)?
    };

    let runs = outputs
        .iter()
        .map(|output| output.run.clone())
        .collect::<Vec<_>>();
    write_manifest(root.join("manifest.json"), &runs)?;

    if let Some(error) = outputs.iter().find_map(|output| output.error.as_ref()) {
        return Err(SayukiError::new(error.clone()));
    }

    let collected = outputs
        .into_iter()
        .filter_map(|output| output.frame)
        .collect::<Vec<_>>();
    write_plain_xyz(&options.output_path, &collected)?;
    Ok(runs)
}

fn json_escape(raw: &str) -> String {
    raw.replace('\\', "\\\\").replace('"', "\\\"")
}

fn json_path(path: Option<&PathBuf>) -> String {
    path.map(|path| format!("\"{}\"", json_escape(&path.to_string_lossy())))
        .unwrap_or_else(|| "null".to_string())
}

fn write_frame_status(path: impl AsRef<Path>, run: &FrameRun) -> Result<()> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let out = format!(
        "{{\n  \"index\":{},\n  \"workdir\":\"{}\",\n  \"command\":\"{}\",\n  \"status\":{},\n  \"result_xyz\":{},\n  \"reused\":{}\n}}\n",
        run.index,
        json_escape(&run.workdir.to_string_lossy()),
        json_escape(&run.command),
        run.status,
        json_path(run.result_xyz.as_ref()),
        run.reused
    );
    fs::write(path, out)?;
    Ok(())
}

pub fn write_manifest(path: impl AsRef<Path>, runs: &[FrameRun]) -> Result<()> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut out = String::from("[\n");
    for (idx, run) in runs.iter().enumerate() {
        if idx > 0 {
            out.push_str(",\n");
        }
        out.push_str(&format!(
            "  {{\"index\":{},\"workdir\":\"{}\",\"command\":\"{}\",\"status\":{},\"result_xyz\":{},\"reused\":{}}}",
            run.index,
            json_escape(&run.workdir.to_string_lossy()),
            json_escape(&run.command),
            run.status,
            json_path(run.result_xyz.as_ref()),
            run.reused
        ));
    }
    out.push_str("\n]\n");
    fs::write(path, out)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xtb_backend_supplies_command_result_and_energy_regex() {
        let options = RunOptions {
            backend: RunBackend::Xtb,
            xtb_args: "--gfn 2 --chrg 0".to_string(),
            ..RunOptions::default()
        };
        let resolved = resolve_run_options(&options).unwrap();
        assert_eq!(
            resolved.command_template,
            "xtb input.xyz --opt --gfn 2 --chrg 0"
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
}
