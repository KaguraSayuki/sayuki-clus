use crate::xyz::{parse_float, read_xyz, write_plain_xyz, Frame};
use crate::{Result, SayukiError};
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub struct RunOptions {
    pub input_path: PathBuf,
    pub output_path: PathBuf,
    pub command_template: String,
    pub result_xyz: String,
    pub work_root: Option<PathBuf>,
    pub first: Option<usize>,
    pub energy_regex: Option<String>,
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

fn selected_frames(frames: Vec<Frame>, first: Option<usize>) -> Result<Vec<Frame>> {
    match first {
        Some(0) => Err(SayukiError::new("--first must be positive when provided")),
        Some(count) => Ok(frames.into_iter().take(count).collect()),
        None => Ok(frames),
    }
}

pub fn run_batch(options: &RunOptions) -> Result<Vec<FrameRun>> {
    if options.command_template.trim().is_empty() {
        return Err(SayukiError::new("--command is required"));
    }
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

    let mut collected = Vec::with_capacity(frames.len());
    let mut runs = Vec::with_capacity(frames.len());

    for (offset, frame) in frames.into_iter().enumerate() {
        let index = offset + 1;
        let frame_dir = root.join(format!("frame_{:06}", index));
        fs::create_dir_all(&frame_dir)?;
        write_plain_xyz(frame_dir.join("input.xyz"), std::slice::from_ref(&frame))?;

        let command = render_command(
            &options.command_template,
            &frame_dir,
            index,
            &options.result_xyz,
        );
        let (status, log_text) = run_shell_command(&command, &frame_dir)?;
        fs::write(frame_dir.join("run.log"), &log_text)?;

        let result_path = frame_dir.join(&options.result_xyz);
        let mut result_frame = if result_path.exists() {
            let mut result_frames = read_xyz(&result_path, None)?;
            if result_frames.is_empty() {
                frame.clone()
            } else {
                let mut result_frame = result_frames.remove(0);
                result_frame.source_index = frame.source_index;
                result_frame
            }
        } else {
            frame.clone()
        };

        if let Some(regex) = &energy_regex {
            if let Some(energy) = extract_energy(&log_text, regex) {
                result_frame.energy_hartree = Some(energy);
                if result_frame.comment.trim().is_empty() {
                    result_frame.comment = format!("E={:.12}", energy);
                } else if !result_frame.comment.contains("E=") {
                    result_frame.comment =
                        format!("{} E={:.12}", result_frame.comment.trim(), energy);
                }
            }
        }

        runs.push(FrameRun {
            index,
            workdir: frame_dir.clone(),
            command,
            status,
            result_xyz: result_path.exists().then_some(result_path),
        });

        if status != 0 {
            write_manifest(root.join("manifest.json"), &runs)?;
            return Err(SayukiError::new(format!(
                "frame {} command failed with status {}; see {}",
                index,
                status,
                frame_dir.join("run.log").display()
            )));
        }

        collected.push(result_frame);
    }

    write_plain_xyz(&options.output_path, &collected)?;
    write_manifest(root.join("manifest.json"), &runs)?;
    Ok(runs)
}

fn json_escape(raw: &str) -> String {
    raw.replace('\\', "\\\\").replace('"', "\\\"")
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
            "  {{\"index\":{},\"workdir\":\"{}\",\"command\":\"{}\",\"status\":{},\"result_xyz\":{}}}",
            run.index,
            json_escape(&run.workdir.to_string_lossy()),
            json_escape(&run.command),
            run.status,
            run.result_xyz
                .as_ref()
                .map(|path| format!("\"{}\"", json_escape(&path.to_string_lossy())))
                .unwrap_or_else(|| "null".to_string())
        ));
    }
    out.push_str("\n]\n");
    fs::write(path, out)?;
    Ok(())
}
