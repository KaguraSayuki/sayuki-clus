use crate::xyz::{read_xyz, write_plain_xyz, Frame};
use crate::{Result, SayukiError};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SampleEngine {
    Crest,
}

impl SampleEngine {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Crest => "crest",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SampleCollect {
    Conformers,
    Rotamers,
    Both,
}

impl SampleCollect {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Conformers => "conformers",
            Self::Rotamers => "rotamers",
            Self::Both => "both",
        }
    }

    fn files(self) -> &'static [&'static str] {
        match self {
            Self::Conformers => &["crest_conformers.xyz"],
            Self::Rotamers => &["crest_rotamers.xyz"],
            Self::Both => &["crest_conformers.xyz", "crest_rotamers.xyz"],
        }
    }
}

#[derive(Clone, Debug)]
pub struct SampleOptions {
    pub input_path: PathBuf,
    pub output_path: PathBuf,
    pub work_root: Option<PathBuf>,
    pub engine: SampleEngine,
    pub crest_bin: String,
    pub crest_args: String,
    pub threads: Option<usize>,
    pub charge: Option<i32>,
    pub uhf: Option<i32>,
    pub collect: SampleCollect,
    pub dry_run: bool,
    pub resume: bool,
    pub keepdir: bool,
}

impl Default for SampleOptions {
    fn default() -> Self {
        Self {
            input_path: PathBuf::from("input.xyz"),
            output_path: PathBuf::from("sampled.xyz"),
            work_root: None,
            engine: SampleEngine::Crest,
            crest_bin: "crest".to_string(),
            crest_args: String::new(),
            threads: None,
            charge: None,
            uhf: None,
            collect: SampleCollect::Conformers,
            dry_run: false,
            resume: false,
            keepdir: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct SamplePlan {
    pub workdir: PathBuf,
    pub input_path: PathBuf,
    pub input_copy: PathBuf,
    pub output_path: PathBuf,
    pub command: String,
    pub collect: SampleCollect,
    pub collect_paths: Vec<PathBuf>,
}

#[derive(Clone, Debug)]
pub struct SampleResult {
    pub workdir: PathBuf,
    pub output_path: PathBuf,
    pub command: String,
    pub status: i32,
    pub reused: bool,
    pub frame_count: usize,
    pub collected_paths: Vec<PathBuf>,
}

fn timestamp() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!("{}-{}", now, std::process::id())
}

fn default_work_root() -> PathBuf {
    PathBuf::from(".sayukiclus").join(format!("sample-{}", timestamp()))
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

fn push_flag(command: &mut String, flag: &str) {
    command.push(' ');
    command.push_str(flag);
}

fn push_value(command: &mut String, flag: &str, value: impl ToString) {
    push_flag(command, flag);
    command.push(' ');
    command.push_str(&value.to_string());
}

fn build_crest_command(options: &SampleOptions) -> Result<String> {
    let bin = options.crest_bin.trim();
    if bin.is_empty() {
        return Err(SayukiError::new("--crest-bin cannot be empty"));
    }
    if let Some(0) = options.threads {
        return Err(SayukiError::new("--threads must be positive when provided"));
    }

    let mut command = format!("{} input.xyz", bin);
    if let Some(threads) = options.threads {
        push_value(&mut command, "-T", threads);
    }
    if let Some(charge) = options.charge {
        push_value(&mut command, "--chrg", charge);
    }
    if let Some(uhf) = options.uhf {
        push_value(&mut command, "--uhf", uhf);
    }
    if options.keepdir {
        push_flag(&mut command, "--keepdir");
    }
    let args = options.crest_args.trim();
    if !args.is_empty() {
        command.push(' ');
        command.push_str(args);
    }
    Ok(command)
}

pub fn plan_sample(options: &SampleOptions) -> Result<SamplePlan> {
    match options.engine {
        SampleEngine::Crest => {}
    }
    let workdir = options.work_root.clone().unwrap_or_else(default_work_root);
    let command = build_crest_command(options)?;
    let collect_paths = options
        .collect
        .files()
        .iter()
        .map(|name| workdir.join(name))
        .collect::<Vec<_>>();

    Ok(SamplePlan {
        workdir: workdir.clone(),
        input_path: options.input_path.clone(),
        input_copy: workdir.join("input.xyz"),
        output_path: options.output_path.clone(),
        command,
        collect: options.collect,
        collect_paths,
    })
}

pub fn sample_plan_table(plan: &SamplePlan) -> String {
    let collect = plan
        .collect_paths
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "Dry run: CREST sampling\nINPUT {}\nWORKDIR {}\nINPUT_COPY {}\nOUTPUT {}\nCOLLECT {} ({})\nCOMMAND {}\n",
        plan.input_path.display(),
        plan.workdir.display(),
        plan.input_copy.display(),
        plan.output_path.display(),
        plan.collect.as_str(),
        collect,
        plan.command
    )
}

fn collect_frames(plan: &SamplePlan) -> Result<(Vec<Frame>, Vec<PathBuf>)> {
    let mut frames = Vec::new();
    let mut collected = Vec::new();
    for path in &plan.collect_paths {
        if !path.exists() {
            return Err(SayukiError::new(format!(
                "expected CREST output not found: {}",
                path.display()
            )));
        }
        let mut items = read_xyz(path, None)?;
        collected.push(path.clone());
        frames.append(&mut items);
    }
    if frames.is_empty() {
        return Err(SayukiError::new("CREST output contained no frames"));
    }
    for (offset, frame) in frames.iter_mut().enumerate() {
        frame.source_index = offset + 1;
    }
    Ok((frames, collected))
}

fn can_reuse(plan: &SamplePlan) -> bool {
    plan.collect_paths.iter().all(|path| path.exists())
}

pub fn run_sample(options: &SampleOptions) -> Result<SampleResult> {
    let plan = plan_sample(options)?;

    let mut reused = false;
    let status = if options.resume && can_reuse(&plan) {
        reused = true;
        0
    } else {
        if !plan.input_path.exists() {
            return Err(SayukiError::new(format!(
                "sample input not found: {}",
                plan.input_path.display()
            )));
        }
        fs::create_dir_all(&plan.workdir)?;
        fs::copy(&plan.input_path, &plan.input_copy)?;
        let (status, log_text) = run_shell_command(&plan.command, &plan.workdir)?;
        fs::write(plan.workdir.join("sample.log"), &log_text)?;
        if status != 0 {
            return Err(SayukiError::new(format!(
                "sample command failed with status {}; see {}",
                status,
                plan.workdir.join("sample.log").display()
            )));
        }
        status
    };

    let (frames, collected_paths) = collect_frames(&plan)?;
    write_plain_xyz(&plan.output_path, &frames)?;

    Ok(SampleResult {
        workdir: plan.workdir,
        output_path: plan.output_path,
        command: plan.command,
        status,
        reused,
        frame_count: frames.len(),
        collected_paths,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_crest_command_with_structured_options() {
        let options = SampleOptions {
            threads: Some(8),
            charge: Some(-1),
            uhf: Some(2),
            keepdir: true,
            crest_args: "--gfn2 --gbsa h2o".to_string(),
            work_root: Some(PathBuf::from("work")),
            ..SampleOptions::default()
        };
        let plan = plan_sample(&options).unwrap();
        assert_eq!(
            plan.command,
            "crest input.xyz -T 8 --chrg -1 --uhf 2 --keepdir --gfn2 --gbsa h2o"
        );
        assert_eq!(plan.input_copy, PathBuf::from("work/input.xyz"));
        assert_eq!(
            plan.collect_paths,
            vec![PathBuf::from("work/crest_conformers.xyz")]
        );
    }

    #[test]
    fn rejects_zero_threads() {
        let options = SampleOptions {
            threads: Some(0),
            ..SampleOptions::default()
        };
        let err = plan_sample(&options).unwrap_err();
        assert!(err.to_string().contains("--threads"));
    }
}
