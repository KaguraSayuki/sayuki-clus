mod backend;
mod inspect;
mod manifest;

use crate::xyz::{parse_float, read_xyz, write_plain_xyz, Frame};
use crate::{Result, SayukiError};
use backend::{
    backend_input_files, backend_log_failure, finalize_backend_result, frame_spin_state,
    render_command, resolve_run_options,
};
use manifest::write_frame_status;
use regex::Regex;
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

pub use backend::RunBackend;
pub use inspect::{inspect_run, inspect_table, RunInspectSummary};
pub use manifest::{write_manifest, FrameRun};

const KCAL_MOL_TO_HARTREE: f64 = 1.0 / 627.5094740631;
const KJ_MOL_TO_HARTREE: f64 = 1.0 / 2625.4996394799;
const EV_TO_HARTREE: f64 = 1.0 / 27.211386245988;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnergyUnit {
    Hartree,
    KcalMol,
    KjMol,
    Ev,
}

impl EnergyUnit {
    pub fn to_hartree_factor(self) -> f64 {
        match self {
            Self::Hartree => 1.0,
            Self::KcalMol => KCAL_MOL_TO_HARTREE,
            Self::KjMol => KJ_MOL_TO_HARTREE,
            Self::Ev => EV_TO_HARTREE,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hartree => "hartree",
            Self::KcalMol => "kcal/mol",
            Self::KjMol => "kj/mol",
            Self::Ev => "ev",
        }
    }
}

#[derive(Clone, Debug)]
pub struct FramePlan {
    pub index: usize,
    pub workdir: PathBuf,
    pub command: String,
    pub result_xyz: PathBuf,
    pub charge: i32,
    pub multiplicity: i32,
    pub uhf: i32,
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
    pub energy_unit: EnergyUnit,
    pub energy_unit_explicit: bool,
    pub jobs: usize,
    pub resume: bool,
    pub dry_run: bool,
    pub backend: RunBackend,
    pub xtb_bin: String,
    pub xtb_args: String,
    pub xtb_gfn: Option<String>,
    pub xtb_opt_level: Option<String>,
    pub xtb_acc: Option<String>,
    pub xtb_etemp: Option<String>,
    pub xtb_cycles: Option<usize>,
    pub xtb_parallel: Option<usize>,
    pub xtb_solvent_model: Option<String>,
    pub xtb_solvent: Option<String>,
    pub xtb_solvent_reference: Option<String>,
    pub xtb_input: Option<PathBuf>,
    pub xtb_namespace: Option<String>,
    pub xtb_strict: bool,
    pub xtb_copy_input: bool,
    pub xtb_no_restart: bool,
    pub orca_bin: String,
    pub orca_input: String,
    pub orca_keywords: String,
    pub orca_blocks: String,
    pub orca_pal: Option<usize>,
    pub gaussian_bin: String,
    pub gaussian_input: String,
    pub gaussian_route: String,
    pub gaussian_title: String,
    pub gaussian_link0: String,
    pub gaussian_extra_sections: String,
    pub gaussian_mem: Option<String>,
    pub gaussian_nprocshared: Option<usize>,
    pub gaussian_chk: Option<String>,
    pub mopac_bin: String,
    pub mopac_input: String,
    pub mopac_keywords: String,
    pub mopac_title: String,
    pub mopac_extra_lines: String,
    pub ase_python: String,
    pub ase_script: Option<PathBuf>,
    pub ase_result: String,
    pub ase_energy_regex: Option<String>,
    pub ase_energy_unit: Option<EnergyUnit>,
    pub openbabel_bin: String,
    pub openbabel_args: String,
    pub openbabel_gen3d: bool,
    pub openbabel_add_hydrogens: bool,
    pub openbabel_delete_hydrogens: bool,
    pub openbabel_minimize: bool,
    pub openbabel_forcefield: Option<String>,
    pub openbabel_steps: Option<usize>,
    pub openbabel_crit: Option<String>,
    pub openbabel_sd: bool,
    pub openbabel_newton: bool,
    pub openbabel_log: bool,
    pub charge: Option<i32>,
    pub multiplicity: Option<i32>,
    pub uhf: Option<i32>,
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
            energy_unit: EnergyUnit::Hartree,
            energy_unit_explicit: false,
            jobs: 1,
            resume: false,
            dry_run: false,
            backend: RunBackend::Generic,
            xtb_bin: "xtb".to_string(),
            xtb_args: String::new(),
            xtb_gfn: None,
            xtb_opt_level: None,
            xtb_acc: None,
            xtb_etemp: None,
            xtb_cycles: None,
            xtb_parallel: None,
            xtb_solvent_model: None,
            xtb_solvent: None,
            xtb_solvent_reference: None,
            xtb_input: None,
            xtb_namespace: None,
            xtb_strict: false,
            xtb_copy_input: false,
            xtb_no_restart: false,
            orca_bin: "orca".to_string(),
            orca_input: "orca.inp".to_string(),
            orca_keywords: "B97-3c Opt XYZFILE".to_string(),
            orca_blocks: String::new(),
            orca_pal: None,
            gaussian_bin: "g16".to_string(),
            gaussian_input: "gaussian.gjf".to_string(),
            gaussian_route: "#P B3LYP/6-31G(d) Opt".to_string(),
            gaussian_title: "SayukiClus frame".to_string(),
            gaussian_link0: String::new(),
            gaussian_extra_sections: String::new(),
            gaussian_mem: None,
            gaussian_nprocshared: None,
            gaussian_chk: Some("gaussian.chk".to_string()),
            mopac_bin: "mopac".to_string(),
            mopac_input: "mopac.mop".to_string(),
            mopac_keywords: "PM7".to_string(),
            mopac_title: "SayukiClus frame".to_string(),
            mopac_extra_lines: String::new(),
            ase_python: "python3".to_string(),
            ase_script: None,
            ase_result: "ase.xyz".to_string(),
            ase_energy_regex: None,
            ase_energy_unit: None,
            openbabel_bin: "obabel".to_string(),
            openbabel_args: String::new(),
            openbabel_gen3d: false,
            openbabel_add_hydrogens: false,
            openbabel_delete_hydrogens: false,
            openbabel_minimize: false,
            openbabel_forcefield: None,
            openbabel_steps: None,
            openbabel_crit: None,
            openbabel_sd: false,
            openbabel_newton: false,
            openbabel_log: false,
            charge: None,
            multiplicity: None,
            uhf: None,
        }
    }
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
    let captures = regex.captures_iter(log_text).last()?;
    let matched = captures.get(1).or_else(|| captures.get(0))?;
    parse_float(matched.as_str()).ok()
}

fn apply_log_energy_with_unit(
    frame: &mut Frame,
    log_text: &str,
    regex: Option<&Regex>,
    unit: EnergyUnit,
) {
    let Some(regex) = regex else {
        return;
    };
    let Some(energy) = extract_energy(log_text, regex) else {
        return;
    };
    let energy_hartree = energy * unit.to_hartree_factor();
    frame.energy_hartree = Some(energy_hartree);
    if frame.comment.trim().is_empty() {
        frame.comment = format!("E={:.12}", energy_hartree);
    } else if !frame.comment.contains("E=") {
        frame.comment = format!("{} E={:.12}", frame.comment.trim(), energy_hartree);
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

fn plan_frame(root: &Path, options: &RunOptions, index: usize, frame: &Frame) -> FramePlan {
    let frame_dir = root.join(format!("frame_{:06}", index));
    let spin = frame_spin_state(options, frame);
    let command = render_command(
        &options.command_template,
        &frame_dir,
        index,
        &options.result_xyz,
        spin,
    );
    FramePlan {
        index,
        workdir: frame_dir.clone(),
        command,
        result_xyz: frame_dir.join(&options.result_xyz),
        charge: spin.charge,
        multiplicity: spin.multiplicity,
        uhf: spin.uhf,
    }
}

pub fn plan_batch(options: &RunOptions) -> Result<Vec<FramePlan>> {
    let options = resolve_run_options(options)?;
    let frames = selected_frames(read_xyz(&options.input_path, None)?, options.first)?;
    if frames.is_empty() {
        return Err(SayukiError::new("no frames selected"));
    }
    let root = options.work_root.clone().unwrap_or_else(default_work_root);
    Ok(frames
        .iter()
        .enumerate()
        .map(|(offset, frame)| plan_frame(&root, &options, offset + 1, frame))
        .collect())
}

pub fn plan_table(plans: &[FramePlan]) -> String {
    let mut out = String::new();
    out.push_str(&format!("Dry run: {} frame job(s)\n", plans.len()));
    out.push_str("INDEX CHG MULT UHF WORKDIR RESULT COMMAND\n");
    for plan in plans {
        out.push_str(&format!(
            "{:>5} {:>3} {:>4} {:>3} {} {} {}\n",
            plan.index,
            plan.charge,
            plan.multiplicity,
            plan.uhf,
            plan.workdir.display(),
            plan.result_xyz.display(),
            plan.command
        ));
    }
    out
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

    let spin = frame_spin_state(options, &frame);
    let command = render_command(
        &options.command_template,
        &frame_dir,
        index,
        &options.result_xyz,
        spin,
    );
    let result_path = frame_dir.join(&options.result_xyz);
    let status_path = frame_dir.join("status.json");

    if options.resume && can_reuse(&status_path, &result_path) {
        let mut result_frame = read_result_frame(&result_path, &frame)?;
        if let Ok(log_text) = fs::read_to_string(frame_dir.join("run.log")) {
            apply_log_energy_with_unit(
                &mut result_frame,
                &log_text,
                energy_regex,
                options.energy_unit,
            );
        }
        let run = FrameRun {
            index,
            workdir: frame_dir,
            command,
            status: 0,
            result_xyz: Some(result_path),
            reused: true,
            charge: spin.charge,
            multiplicity: spin.multiplicity,
            uhf: spin.uhf,
        };
        return Ok(FrameJobOutput {
            run,
            frame: Some(result_frame),
            error: None,
        });
    }

    write_plain_xyz(frame_dir.join("input.xyz"), std::slice::from_ref(&frame))?;
    for (relative_path, contents) in backend_input_files(options, spin, &frame)? {
        let input_path = frame_dir.join(relative_path);
        if let Some(parent) = input_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(input_path, contents)?;
    }

    let (mut status, log_text) = run_shell_command(&command, &frame_dir)?;
    fs::write(frame_dir.join("run.log"), &log_text)?;
    let backend_failure = backend_log_failure(options, &log_text);
    if status == 0 && backend_failure.is_some() {
        status = 1;
    }
    finalize_backend_result(options, &frame_dir, &result_path, &frame, &log_text)?;

    let mut result_frame = read_result_frame(&result_path, &frame)?;
    apply_log_energy_with_unit(
        &mut result_frame,
        &log_text,
        energy_regex,
        options.energy_unit,
    );

    let run = FrameRun {
        index,
        workdir: frame_dir.clone(),
        command,
        status,
        result_xyz: result_path.exists().then_some(result_path),
        reused: false,
        charge: spin.charge,
        multiplicity: spin.multiplicity,
        uhf: spin.uhf,
    };
    write_frame_status(frame_dir.join("status.json"), &run)?;

    if status != 0 {
        let mut error = format!(
            "frame {} command failed with status {}; see {}",
            index,
            status,
            frame_dir.join("run.log").display()
        );
        if let Some(reason) = backend_failure {
            error.push_str(&format!(" ({})", reason));
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_energy_uses_last_match() {
        let regex = Regex::new(r"Energy=\s*([-+0-9.EeDd]+)").unwrap();
        assert_eq!(
            extract_energy("Energy=-1.0\nEnergy=-2.5D+00\n", &regex),
            Some(-2.5)
        );
    }

    #[test]
    fn apply_log_energy_converts_units_to_hartree() {
        let regex = Regex::new(r"Energy=\s*([-+0-9.EeDd]+)").unwrap();
        let mut frame = Frame {
            atoms: Vec::new(),
            comment: String::new(),
            source_index: 1,
            energy_hartree: None,
            charge: None,
            multiplicity: None,
            metadata: Default::default(),
        };
        apply_log_energy_with_unit(
            &mut frame,
            "Energy=627.5094740631",
            Some(&regex),
            EnergyUnit::KcalMol,
        );
        assert!((frame.energy_hartree.unwrap() - 1.0).abs() < 1e-12);
        assert!(frame.comment.contains("E=1.000000000000"));
    }
}
