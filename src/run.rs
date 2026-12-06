mod backend;
mod cleanup;
mod inspect;
mod manifest;
mod scheduler;
mod scheduler_query;
mod scheduler_state;
mod state_json;

use crate::coordinates::read_coordinate_frames;
use crate::xyz::{parse_float, read_xyz, write_plain_xyz, Frame};
use crate::{Result, SayukiError};
use backend::{
    backend_input_files, backend_last_geometry, backend_log_failure, finalize_backend_result,
    frame_spin_state, render_command, resolve_run_options, validate_result_xyz_path,
};
use manifest::write_frame_status;
use regex::Regex;
use scheduler_state::{
    collect_summary_from_runs, parse_scheduler_job_id, write_scheduler_state, SchedulerState,
};
pub(crate) use state_json::json_escape;
use state_json::json_unescape;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};

pub use backend::{diagnose_log, FailureDiagnosis, FailureRemedy, RunBackend};
pub use cleanup::{
    cleanup_run_workdirs, default_cleanup_statuses, parse_cleanup_status_list, RunCleanupAction,
    RunCleanupEntry, RunCleanupOptions, RunCleanupReport, RunCleanupStatus,
};
pub use inspect::{
    frame_failures, inspect_run, inspect_table, is_failed_status, status_label, FrameFailureGroup,
    RunInspectSummary,
};
pub(crate) use manifest::parse_frame_run_json;
pub use manifest::{write_manifest, FrameRun};
use scheduler::{backend_parallelism, omp_threads_for_backend};
pub use scheduler::{
    effective_cpus_per_task, parse_run_scheduler, parse_run_scheduler_mode,
    render_stage_job_script, scheduler_plan_table, submit_stage_job, RunScheduler,
    RunSchedulerMode, StageJobOptions, StageJobSubmission,
};
pub use scheduler_query::{
    normalize_scheduler_queue_state, query_scheduler_queue_state, query_slurm_partitions,
    SchedulerQueueState, SlurmPartition,
};
pub use scheduler_state::{
    read_scheduler_state, scheduler_state_path, SchedulerCollectSummary,
    SchedulerState as RunSchedulerState,
};

pub use crate::xyz::EnergyUnit;

pub fn parse_frame_list(raw: &str) -> Result<Vec<usize>> {
    let mut frames = BTreeSet::new();
    for token in raw
        .split(|ch: char| ch == ',' || ch.is_whitespace())
        .filter(|item| !item.trim().is_empty())
    {
        let token = token.trim();
        if let Some((start, end)) = token.split_once('-') {
            if start.trim().is_empty() || end.trim().is_empty() || end.contains('-') {
                return Err(SayukiError::new(format!(
                    "--frames contains invalid range '{}'",
                    token
                )));
            }
            let start = parse_frame_index(start, token)?;
            let end = parse_frame_index(end, token)?;
            if end < start {
                return Err(SayukiError::new(format!(
                    "--frames range '{}' is reversed",
                    token
                )));
            }
            frames.extend(start..=end);
        } else {
            frames.insert(parse_frame_index(token, token)?);
        }
    }
    if frames.is_empty() {
        return Err(SayukiError::new("--frames must select at least one frame"));
    }
    Ok(frames.into_iter().collect())
}

fn parse_frame_index(raw: &str, context: &str) -> Result<usize> {
    let value = raw.trim().parse::<usize>().map_err(|_| {
        SayukiError::new(format!(
            "--frames contains invalid frame index '{}'",
            context
        ))
    })?;
    if value == 0 {
        return Err(SayukiError::new("--frames uses 1-based frame numbers"));
    }
    Ok(value)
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
    pub command_setup: String,
    pub result_xyz: String,
    pub work_root: Option<PathBuf>,
    pub first: Option<usize>,
    pub frame_indices: Option<Vec<usize>>,
    pub append: bool,
    pub energy_regex: Option<String>,
    pub energy_unit: EnergyUnit,
    pub energy_unit_explicit: bool,
    pub jobs: usize,
    pub resume: bool,
    pub dry_run: bool,
    pub scheduler: RunScheduler,
    pub scheduler_mode: RunSchedulerMode,
    pub scheduler_submit: bool,
    pub scheduler_collect: bool,
    pub scheduler_allow_failed: bool,
    pub scheduler_array_throttle: Option<usize>,
    pub scheduler_queue: Option<String>,
    pub scheduler_account: Option<String>,
    pub scheduler_time: Option<String>,
    pub scheduler_mem: Option<String>,
    pub scheduler_cpus_per_task: Option<usize>,
    pub scheduler_nodes: Option<usize>,
    pub scheduler_prelude: String,
    pub scheduler_job_name: Option<String>,
    pub scheduler_bin: Option<String>,
    pub backend: RunBackend,
    pub xtb_bin: String,
    pub xtb_setup: String,
    pub xtb_args: String,
    pub xtb_method: Option<String>,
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
    pub orca_setup: String,
    pub orca_input: String,
    pub orca_template: Option<PathBuf>,
    pub orca_keywords: String,
    pub orca_blocks: String,
    pub orca_pal: Option<usize>,
    pub gaussian_bin: String,
    pub gaussian_setup: String,
    pub gaussian_input: String,
    pub gaussian_template: Option<PathBuf>,
    pub gaussian_route: String,
    pub gaussian_title: String,
    pub gaussian_link0: String,
    pub gaussian_extra_sections: String,
    pub gaussian_mem: Option<String>,
    pub gaussian_nprocshared: Option<usize>,
    pub gaussian_chk: Option<String>,
    pub mopac_bin: String,
    pub mopac_setup: String,
    pub mopac_input: String,
    pub mopac_keywords: String,
    pub mopac_title: String,
    pub mopac_extra_lines: String,
    pub ase_python: String,
    pub ase_setup: String,
    pub ase_script: Option<PathBuf>,
    pub ase_result: String,
    pub ase_energy_regex: Option<String>,
    pub ase_energy_unit: Option<EnergyUnit>,
    pub maple_bin: String,
    pub maple_setup: String,
    pub maple_input: String,
    pub maple_model: String,
    pub maple_task: String,
    pub maple_device: Option<String>,
    pub maple_opt_method: Option<String>,
    pub maple_opt_level: Option<String>,
    pub maple_opt_max_iter: Option<usize>,
    pub maple_args: String,
    pub openbabel_bin: String,
    pub openbabel_setup: String,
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

impl RunOptions {
    /// Returns whether the xTB adapter was explicitly switched to g-xTB.
    ///
    /// Keep the alias normalization here because config loading, doctor
    /// probing, worker provenance, and command construction all need to agree
    /// on the method before the private backend adapter validates it.
    pub fn uses_gxtb(&self) -> bool {
        self.xtb_method
            .as_deref()
            .map(|value| {
                matches!(
                    value.trim().to_ascii_lowercase().replace('_', "-").as_str(),
                    "gxtb" | "g-xtb"
                )
            })
            .unwrap_or(false)
    }
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            input_path: PathBuf::from("traj.xyz"),
            output_path: PathBuf::from("isomers.xyz"),
            command_template: String::new(),
            command_setup: String::new(),
            result_xyz: "input.xyz".to_string(),
            work_root: None,
            first: None,
            frame_indices: None,
            append: false,
            energy_regex: None,
            energy_unit: EnergyUnit::Hartree,
            energy_unit_explicit: false,
            jobs: 1,
            resume: false,
            dry_run: false,
            scheduler: RunScheduler::Local,
            scheduler_mode: RunSchedulerMode::Array,
            scheduler_submit: false,
            scheduler_collect: false,
            scheduler_allow_failed: false,
            scheduler_array_throttle: None,
            scheduler_queue: None,
            scheduler_account: None,
            scheduler_time: None,
            scheduler_mem: None,
            scheduler_cpus_per_task: None,
            scheduler_nodes: None,
            scheduler_prelude: String::new(),
            scheduler_job_name: None,
            scheduler_bin: None,
            backend: RunBackend::Generic,
            xtb_bin: "xtb".to_string(),
            xtb_setup: String::new(),
            xtb_args: String::new(),
            xtb_method: None,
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
            orca_setup: String::new(),
            orca_input: "orca.inp".to_string(),
            orca_template: None,
            orca_keywords: "B97-3c Opt XYZFILE".to_string(),
            orca_blocks: String::new(),
            orca_pal: None,
            gaussian_bin: "g16".to_string(),
            gaussian_setup: String::new(),
            gaussian_input: "gaussian.gjf".to_string(),
            gaussian_template: None,
            gaussian_route: "#P B3LYP/6-31G(d) Opt".to_string(),
            gaussian_title: "SayukiClus frame".to_string(),
            gaussian_link0: String::new(),
            gaussian_extra_sections: String::new(),
            gaussian_mem: None,
            gaussian_nprocshared: None,
            gaussian_chk: Some("gaussian.chk".to_string()),
            mopac_bin: "mopac".to_string(),
            mopac_setup: String::new(),
            mopac_input: "mopac.mop".to_string(),
            mopac_keywords: "PM7".to_string(),
            mopac_title: "SayukiClus frame".to_string(),
            mopac_extra_lines: String::new(),
            ase_python: "python3".to_string(),
            ase_setup: String::new(),
            ase_script: None,
            ase_result: "ase.xyz".to_string(),
            ase_energy_regex: None,
            ase_energy_unit: None,
            maple_bin: "maple".to_string(),
            maple_setup: String::new(),
            maple_input: "maple.inp".to_string(),
            maple_model: "ani2x".to_string(),
            maple_task: "opt".to_string(),
            maple_device: None,
            maple_opt_method: None,
            maple_opt_level: None,
            maple_opt_max_iter: None,
            maple_args: String::new(),
            openbabel_bin: "obabel".to_string(),
            openbabel_setup: String::new(),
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

const WORKER_SPEC_NAME: &str = "worker.json";
const CANCEL_FILE_NAME: &str = "cancel";
const HEARTBEAT_FILE_NAME: &str = "heartbeat.json";
const MAX_WORKER_SPEC_BYTES: u64 = 1024 * 1024;
const MAX_RUN_MANIFEST_BYTES: u64 = 64 * 1024 * 1024;
pub const PENDING_STATUS: i32 = -100;
pub const RUNNING_STATUS: i32 = -101;
pub const CANCELLED_STATUS: i32 = 130;
pub const LOST_STATUS: i32 = 124;

fn ensure_private_directory(path: &Path) -> Result<()> {
    // Permission checks below are Unix-only; Windows has no group/other mode bits.
    #[cfg(unix)]
    let existed = path.exists();
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    builder.mode(0o700);
    builder.create(path)?;
    let metadata = fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(SayukiError::new(format!(
            "refusing run directory {} because it is not a real directory",
            path.display()
        )));
    }
    #[cfg(unix)]
    {
        if existed && metadata.mode() & 0o022 != 0 {
            return Err(SayukiError::new(format!(
                "refusing group/other-writable run directory {} (mode {:04o}); use chmod go-w before retrying",
                path.display(),
                metadata.mode() & 0o7777
            )));
        }
        if !existed {
            let mut permissions = metadata.permissions();
            permissions.set_mode(0o700);
            fs::set_permissions(path, permissions)?;
        }
    }
    Ok(())
}

fn set_private_file_permissions(path: &Path) -> Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(SayukiError::new(format!(
            "refusing run state path {} because it is not a regular file",
            path.display()
        )));
    }
    #[cfg(unix)]
    {
        let mut permissions = metadata.permissions();
        permissions.set_mode(0o600);
        fs::set_permissions(path, permissions)?;
    }
    Ok(())
}

fn write_private_file_atomic(path: &Path, contents: &[u8]) -> Result<()> {
    let parent = path.parent().ok_or_else(|| {
        SayukiError::new(format!(
            "run state path {} has no parent directory",
            path.display()
        ))
    })?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| SayukiError::new("run state filename is not valid UTF-8"))?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temporary = parent.join(format!(".{name}.tmp-{}-{nonce}", std::process::id()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let write_result = (|| -> std::io::Result<()> {
        let mut file = options.open(&temporary)?;
        file.write_all(contents)?;
        file.sync_all()?;
        fs::rename(&temporary, path)
    })();
    if write_result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    write_result?;
    set_private_file_permissions(path)
}

#[cfg(unix)]
fn validate_unix_state_metadata(path: &Path, metadata: &fs::Metadata) -> Result<()> {
    if metadata.mode() & 0o022 != 0 {
        return Err(SayukiError::new(format!(
            "refusing group/other-writable scheduler state {} (mode {:04o})",
            path.display(),
            metadata.mode() & 0o7777
        )));
    }
    Ok(())
}

#[cfg(not(unix))]
fn validate_unix_state_metadata(_path: &Path, _metadata: &fs::Metadata) -> Result<()> {
    Ok(())
}

fn read_protected_state_file(path: &Path, max_bytes: u64) -> Result<String> {
    let before = fs::symlink_metadata(path)?;
    if before.file_type().is_symlink() || !before.is_file() {
        return Err(SayukiError::new(format!(
            "refusing scheduler state {} because it is not a regular file",
            path.display()
        )));
    }
    validate_unix_state_metadata(path, &before)?;
    if before.len() > max_bytes {
        return Err(SayukiError::new(format!(
            "scheduler state {} exceeds the {} byte safety limit",
            path.display(),
            max_bytes
        )));
    }
    let parent = path
        .parent()
        .ok_or_else(|| SayukiError::new("scheduler state path has no parent directory"))?;
    let parent_metadata = fs::symlink_metadata(parent)?;
    if parent_metadata.file_type().is_symlink() || !parent_metadata.is_dir() {
        return Err(SayukiError::new(format!(
            "refusing scheduler state {} because its parent is not a real directory",
            path.display()
        )));
    }
    validate_unix_state_metadata(parent, &parent_metadata)?;

    let file = OpenOptions::new().read(true).open(path)?;
    let opened = file.metadata()?;
    #[cfg(unix)]
    {
        if before.dev() != opened.dev() || before.ino() != opened.ino() {
            return Err(SayukiError::new(format!(
                "scheduler state {} changed while it was being opened",
                path.display()
            )));
        }
        if before.uid() != opened.uid() || opened.uid() != parent_metadata.uid() {
            return Err(SayukiError::new(format!(
                "scheduler state {} is not owned by its frame/run directory owner",
                path.display()
            )));
        }
    }
    validate_unix_state_metadata(path, &opened)?;
    let mut text = String::new();
    file.take(max_bytes + 1).read_to_string(&mut text)?;
    if text.len() as u64 > max_bytes {
        return Err(SayukiError::new(format!(
            "scheduler state {} exceeds the {} byte safety limit",
            path.display(),
            max_bytes
        )));
    }
    Ok(text)
}

#[cfg(unix)]
fn prove_current_process_owns_directory(path: &Path, expected_uid: u32) -> Result<()> {
    // Rust exposes file ownership but not the effective uid. A create-new
    // probe inside an already mode-checked directory proves that this process
    // is its owner without platform FFI; workers need write access to their
    // run directories anyway for logs and status records.
    let probe = path.join(format!(
        ".sayukiclus-owner-check-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true).mode(0o600);
    let file = options.open(&probe).map_err(|error| {
        SayukiError::new(format!(
            "cannot prove ownership of scheduler directory {}: {}",
            path.display(),
            error
        ))
    })?;
    let probe_metadata = file.metadata()?;
    drop(file);
    let remove_result = fs::remove_file(&probe);
    if probe_metadata.uid() != expected_uid {
        let _ = remove_result;
        return Err(SayukiError::new(format!(
            "scheduler directory {} is not owned by the current process user",
            path.display()
        )));
    }
    remove_result?;
    Ok(())
}

fn validate_worker_root(root: &Path) -> Result<PathBuf> {
    let metadata = fs::symlink_metadata(root)?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(SayukiError::new(format!(
            "refusing worker root {} because it is not a real directory",
            root.display()
        )));
    }
    validate_unix_state_metadata(root, &metadata)?;
    let canonical = fs::canonicalize(root)?;
    #[cfg(unix)]
    prove_current_process_owns_directory(&canonical, metadata.uid())?;
    Ok(canonical)
}

fn validate_worker_frame_dir(frame_dir: &Path) -> Result<PathBuf> {
    let frame_metadata = fs::symlink_metadata(frame_dir)?;
    if frame_metadata.file_type().is_symlink() || !frame_metadata.is_dir() {
        return Err(SayukiError::new(format!(
            "refusing worker directory {} because it is not a real directory",
            frame_dir.display()
        )));
    }
    validate_unix_state_metadata(frame_dir, &frame_metadata)?;
    let root = frame_dir
        .parent()
        .ok_or_else(|| SayukiError::new("worker frame directory has no run root"))?;
    let root_metadata = fs::symlink_metadata(root)?;
    if root_metadata.file_type().is_symlink() || !root_metadata.is_dir() {
        return Err(SayukiError::new(format!(
            "refusing worker root {} because it is not a real directory",
            root.display()
        )));
    }
    validate_unix_state_metadata(root, &root_metadata)?;
    #[cfg(unix)]
    if root_metadata.uid() != frame_metadata.uid() {
        return Err(SayukiError::new(format!(
            "worker directory {} and run root {} have different owners",
            frame_dir.display(),
            root.display()
        )));
    }

    let canonical_root = fs::canonicalize(root)?;
    let canonical_frame = fs::canonicalize(frame_dir)?;
    if canonical_frame.parent() != Some(canonical_root.as_path()) {
        return Err(SayukiError::new(format!(
            "worker directory {} is not a direct child of run root {}",
            canonical_frame.display(),
            canonical_root.display()
        )));
    }

    #[cfg(unix)]
    prove_current_process_owns_directory(&canonical_frame, frame_metadata.uid())?;
    Ok(canonical_frame)
}

#[derive(Clone, Debug)]
struct WorkerSpec {
    index: usize,
    command: String,
    result_xyz: String,
    energy_regex: Option<String>,
    energy_unit: EnergyUnit,
    backend: RunBackend,
    xtb_method: Option<String>,
    mopac_input: String,
    maple_input: String,
    maple_task: String,
    cpus_per_task: usize,
    omp_threads: Option<usize>,
    charge: i32,
    multiplicity: i32,
    uhf: i32,
}

fn json_string_field(text: &str, key: &str) -> Result<Option<String>> {
    let pattern = format!(r#""{}"\s*:\s*"((?:\\.|[^"\\])*)""#, regex::escape(key));
    let re = Regex::new(&pattern)?;
    re.captures(text)
        .and_then(|caps| caps.get(1))
        .map(|matched| json_unescape(matched.as_str()))
        .transpose()
}

fn json_usize_field(text: &str, key: &str) -> Result<Option<usize>> {
    let pattern = format!(r#""{}"\s*:\s*(\d+)"#, regex::escape(key));
    let re = Regex::new(&pattern)?;
    Ok(re
        .captures(text)
        .and_then(|caps| caps.get(1))
        .and_then(|matched| matched.as_str().parse::<usize>().ok()))
}

fn json_i32_field(text: &str, key: &str) -> Result<Option<i32>> {
    let pattern = format!(r#""{}"\s*:\s*(-?\d+)"#, regex::escape(key));
    let re = Regex::new(&pattern)?;
    Ok(re
        .captures(text)
        .and_then(|caps| caps.get(1))
        .and_then(|matched| matched.as_str().parse::<i32>().ok()))
}

fn spec_json_string(value: Option<&str>) -> String {
    value
        .map(|value| format!("\"{}\"", json_escape(value)))
        .unwrap_or_else(|| "null".to_string())
}

fn write_worker_spec(path: impl AsRef<Path>, spec: &WorkerSpec) -> Result<()> {
    let path = path.as_ref();
    let out = format!(
        "{{\n  \"index\":{},\n  \"command\":\"{}\",\n  \"result_xyz\":\"{}\",\n  \"energy_regex\":{},\n  \"energy_unit\":\"{}\",\n  \"backend\":\"{}\",\n  \"xtb_method\":{},\n  \"mopac_input\":\"{}\",\n  \"maple_input\":\"{}\",\n  \"maple_task\":\"{}\",\n  \"cpus_per_task\":{},\n  \"omp_threads\":{},\n  \"charge\":{},\n  \"multiplicity\":{},\n  \"uhf\":{}\n}}\n",
        spec.index,
        json_escape(&spec.command),
        json_escape(&spec.result_xyz),
        spec_json_string(spec.energy_regex.as_deref()),
        spec.energy_unit.as_str(),
        spec.backend.as_str(),
        spec_json_string(spec.xtb_method.as_deref()),
        json_escape(&spec.mopac_input),
        json_escape(&spec.maple_input),
        json_escape(&spec.maple_task),
        spec.cpus_per_task,
        spec.omp_threads
            .map(|value| value.to_string())
            .unwrap_or_else(|| "null".to_string()),
        spec.charge,
        spec.multiplicity,
        spec.uhf
    );
    write_private_file_atomic(path, out.as_bytes())
}

fn read_worker_spec(path: impl AsRef<Path>) -> Result<WorkerSpec> {
    let path = path.as_ref();
    let text = read_protected_state_file(path, MAX_WORKER_SPEC_BYTES)?;
    let index = json_usize_field(&text, "index")?
        .ok_or_else(|| SayukiError::new(format!("{} missing index", path.display())))?;
    let command = json_string_field(&text, "command")?
        .ok_or_else(|| SayukiError::new(format!("{} missing command", path.display())))?;
    let result_xyz = json_string_field(&text, "result_xyz")?
        .ok_or_else(|| SayukiError::new(format!("{} missing result_xyz", path.display())))?;
    let energy_regex = json_string_field(&text, "energy_regex")?;
    let energy_unit = EnergyUnit::parse_label(
        &json_string_field(&text, "energy_unit")?
            .ok_or_else(|| SayukiError::new(format!("{} missing energy_unit", path.display())))?,
    )?;
    let backend = RunBackend::parse_name(
        &json_string_field(&text, "backend")?
            .ok_or_else(|| SayukiError::new(format!("{} missing backend", path.display())))?,
    )?;
    let xtb_method = json_string_field(&text, "xtb_method")?;
    let mopac_input =
        json_string_field(&text, "mopac_input")?.unwrap_or_else(|| "mopac.mop".into());
    let maple_input =
        json_string_field(&text, "maple_input")?.unwrap_or_else(|| "maple.inp".into());
    let maple_task = json_string_field(&text, "maple_task")?.unwrap_or_else(|| "opt".into());
    let cpus_per_task = json_usize_field(&text, "cpus_per_task")?.unwrap_or(1);
    let omp_threads = json_usize_field(&text, "omp_threads")?;
    let charge = json_i32_field(&text, "charge")?.unwrap_or(0);
    let multiplicity = json_i32_field(&text, "multiplicity")?.unwrap_or(1);
    let uhf = json_i32_field(&text, "uhf")?.unwrap_or_else(|| (multiplicity - 1).max(0));
    Ok(WorkerSpec {
        index,
        command,
        result_xyz,
        energy_regex,
        energy_unit,
        backend,
        xtb_method,
        mopac_input,
        maple_input,
        maple_task,
        cpus_per_task,
        omp_threads,
        charge,
        multiplicity,
        uhf,
    })
}

fn validate_worker_spec_binding(frame_dir: &Path, spec: &WorkerSpec) -> Result<()> {
    validate_result_xyz_path(&spec.result_xyz)?;
    let expected_name = format!("frame_{:06}", spec.index);
    if frame_dir.file_name().and_then(|name| name.to_str()) != Some(expected_name.as_str()) {
        return Err(SayukiError::new(format!(
            "{} claims frame {}, but the directory is not named {}",
            frame_dir.join(WORKER_SPEC_NAME).display(),
            spec.index,
            expected_name
        )));
    }

    let root = frame_dir
        .parent()
        .ok_or_else(|| SayukiError::new("worker frame directory has no run root"))?;
    let manifest_path = root.join("manifest.json");
    let manifest_text = read_protected_state_file(&manifest_path, MAX_RUN_MANIFEST_BYTES)?;
    let mut bound_run = None;
    for line in manifest_text
        .lines()
        .filter(|line| line.contains("\"index\""))
    {
        if let Some(run) = manifest::parse_frame_run_json(line)? {
            if run.index == spec.index {
                bound_run = Some(run);
                break;
            }
        }
    }
    let run = bound_run.ok_or_else(|| {
        SayukiError::new(format!(
            "{} has no entry binding frame {}",
            manifest_path.display(),
            spec.index
        ))
    })?;
    let expected_result = run.workdir.join(&spec.result_xyz);
    if run.command != spec.command
        || run.result_xyz.as_ref() != Some(&expected_result)
        || run.charge != spec.charge
        || run.multiplicity != spec.multiplicity
        || run.uhf != spec.uhf
    {
        return Err(SayukiError::new(format!(
            "{} does not match the protected manifest entry for frame {}; re-prepare the scheduler stage",
            frame_dir.join(WORKER_SPEC_NAME).display(),
            spec.index
        )));
    }
    Ok(())
}

impl WorkerSpec {
    fn to_options(&self) -> RunOptions {
        RunOptions {
            command_template: self.command.clone(),
            result_xyz: self.result_xyz.clone(),
            energy_regex: self.energy_regex.clone(),
            energy_unit: self.energy_unit,
            backend: self.backend.clone(),
            xtb_method: self.xtb_method.clone(),
            mopac_input: self.mopac_input.clone(),
            maple_input: self.maple_input.clone(),
            maple_task: self.maple_task.clone(),
            scheduler_cpus_per_task: Some(self.cpus_per_task),
            charge: Some(self.charge),
            multiplicity: Some(self.multiplicity),
            uhf: Some(self.uhf),
            ..RunOptions::default()
        }
    }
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

fn thread_env_from_values(
    cpus_per_task: usize,
    omp_threads: Option<usize>,
) -> Vec<(String, String)> {
    let mut envs = vec![(
        "SAYUKICLUS_CPUS_PER_TASK".to_string(),
        cpus_per_task.max(1).to_string(),
    )];
    if let Some(threads) = omp_threads {
        let threads = threads.max(1).to_string();
        envs.push(("OMP_NUM_THREADS".to_string(), threads.clone()));
        envs.push(("MKL_NUM_THREADS".to_string(), threads.clone()));
        envs.push(("OPENBLAS_NUM_THREADS".to_string(), threads));
    }
    envs
}

fn command_thread_env(options: &RunOptions) -> Result<Vec<(String, String)>> {
    Ok(thread_env_from_values(
        options
            .scheduler_cpus_per_task
            .unwrap_or_else(|| backend_parallelism(options))
            .max(1),
        omp_threads_for_backend(options),
    ))
}

fn worker_thread_env(spec: &WorkerSpec) -> Vec<(String, String)> {
    thread_env_from_values(spec.cpus_per_task, spec.omp_threads)
}

fn cancel_poll_interval() -> Duration {
    let seconds = std::env::var("SAYUKICLUS_CANCEL_POLL_SECONDS")
        .ok()
        .and_then(|raw| raw.trim().parse::<u64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(30);
    Duration::from_secs(seconds)
}

fn unix_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn log_file_size(path: &Path) -> u64 {
    fs::metadata(path)
        .map(|metadata| metadata.len())
        .unwrap_or(0)
}

fn heartbeat_is_stale(path: &Path) -> bool {
    let stale_after = cancel_poll_interval()
        .checked_mul(3)
        .unwrap_or_else(|| Duration::from_secs(90));
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok())
        .map(|age| age > stale_after)
        .unwrap_or(false)
}

fn write_heartbeat(
    frame_dir: &Path,
    index: usize,
    command: &str,
    worker_pid: u32,
    child_pid: Option<u32>,
    started_at: u64,
    log_path: &Path,
) -> Result<()> {
    // Heartbeats are an observation surface for long scheduler jobs. They make
    // `status` useful without requiring users to know deep frame directory
    // names, and they give stop/recovery commands enough process metadata to
    // reason about the currently running frame.
    let out = format!(
        "{{\n  \"index\":{},\n  \"worker_pid\":{},\n  \"child_pid\":{},\n  \"started_at\":{},\n  \"updated_at\":{},\n  \"log_bytes\":{},\n  \"command\":\"{}\"\n}}\n",
        index,
        worker_pid,
        child_pid
            .map(|pid| pid.to_string())
            .unwrap_or_else(|| "null".to_string()),
        started_at,
        unix_timestamp(),
        log_file_size(log_path),
        json_escape(command)
    );
    fs::write(frame_dir.join(HEARTBEAT_FILE_NAME), out)?;
    Ok(())
}

fn append_log(path: &Path, message: &str) -> Result<()> {
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(message.as_bytes())?;
    Ok(())
}

#[cfg(unix)]
fn put_child_in_own_process_group(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

#[cfg(not(unix))]
fn put_child_in_own_process_group(_command: &mut Command) {}

#[cfg(unix)]
fn terminate_child_process_group(child: &mut std::process::Child) {
    let pgid = format!("-{}", child.id());
    let _ = Command::new("kill").args(["-TERM", &pgid]).status();
    for _ in 0..20 {
        if child.try_wait().ok().flatten().is_some() {
            return;
        }
        thread::sleep(Duration::from_millis(250));
    }
    let _ = Command::new("kill").args(["-KILL", &pgid]).status();
}

#[cfg(not(unix))]
fn terminate_child_process_group(child: &mut std::process::Child) {
    let _ = child.kill();
}

fn run_shell_command(
    command: &str,
    cwd: &Path,
    envs: &[(String, String)],
    index: usize,
    log_path: &Path,
) -> Result<(i32, String)> {
    let cancel_path = cwd.join(CANCEL_FILE_NAME);
    if cancel_path.exists() {
        fs::write(
            log_path,
            "SayukiClus: frame cancellation requested before command start.\n",
        )?;
        return Ok((CANCELLED_STATUS, fs::read_to_string(log_path)?));
    }

    #[cfg(windows)]
    let mut cmd = {
        let mut command_builder = Command::new("cmd");
        command_builder.arg("/C").arg(command);
        command_builder
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut command_builder = Command::new("sh");
        command_builder.arg("-c").arg(command);
        command_builder
    };

    let log_file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(log_path)?;
    let stdout = log_file.try_clone()?;
    let stderr = log_file;
    let started_at = unix_timestamp();
    put_child_in_own_process_group(&mut cmd);
    let mut child = cmd
        .current_dir(cwd)
        .envs(envs.iter().cloned())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .spawn()?;
    write_heartbeat(
        cwd,
        index,
        command,
        std::process::id(),
        Some(child.id()),
        started_at,
        log_path,
    )?;

    let control_poll = cancel_poll_interval();
    let child_poll = Duration::from_millis(250);
    let mut next_control_check = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status.code().unwrap_or(-1);
        }
        let now = Instant::now();
        if now >= next_control_check {
            if cancel_path.exists() {
                append_log(
                    log_path,
                    "SayukiClus: frame cancellation requested; terminating external command.\n",
                )?;
                terminate_child_process_group(&mut child);
                let _ = child.wait();
                break CANCELLED_STATUS;
            }
            write_heartbeat(
                cwd,
                index,
                command,
                std::process::id(),
                Some(child.id()),
                started_at,
                log_path,
            )?;
            next_control_check = now + control_poll;
        }
        let until_control = next_control_check.saturating_duration_since(Instant::now());
        thread::sleep(child_poll.min(until_control));
    };

    let log = fs::read_to_string(log_path).unwrap_or_default();
    Ok((status, log))
}

fn extract_energy(log_text: &str, regex: &Regex) -> Option<f64> {
    let captures = regex.captures_iter(log_text).last()?;
    let matched = captures.get(1).or_else(|| captures.get(0))?;
    parse_float(matched.as_str()).ok()
}

// Writes the collected comment: the energy, then two frame numbers that mean
// different things. `source_frame` is where the structure came from. A value the
// input already carries is kept, so it survives every later stage and is what
// `thermo combine` aligns the high-level and frequency results by; only a frame
// that arrives without one gets its run number. `run_frame` is always this run's
// own frame number, the `frame_NNNNNN` directory that holds the log. The two
// differ as soon as anything renumbers the structures before the run, which the
// standard route always does: `isostat` after CREST writes `source_frame` as the
// position in the sampled ensemble and drops duplicates, so the Gaussian stage's
// eighth frame can carry `source_frame=9`. `thermo` finds logs by `run_frame`.
fn apply_log_energy_with_unit(
    frame: &mut Frame,
    log_text: &str,
    regex: Option<&Regex>,
    unit: EnergyUnit,
    method: Option<&str>,
    run_frame: usize,
) {
    let Some(regex) = regex else {
        return;
    };
    let Some(energy) = extract_energy(log_text, regex) else {
        return;
    };
    let energy_hartree = energy * unit.to_hartree_factor();
    frame.energy_hartree = Some(energy_hartree);
    let previous_comment = frame.comment.trim();
    let source_frame = frame
        .metadata
        .get("source_frame")
        .map(String::as_str)
        .unwrap_or_else(|| "")
        .trim();
    let source_frame = if source_frame.is_empty() {
        frame.source_index.to_string()
    } else {
        source_frame.to_string()
    };
    let method = method
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| format!(" method={}", value))
        .unwrap_or_default();
    if previous_comment.is_empty() {
        frame.comment = format!(
            "E={:.12} source_frame={} run_frame={}{}",
            energy_hartree, source_frame, run_frame, method
        );
    } else {
        frame.comment = format!(
            "E={:.12} source_frame={} run_frame={}{} original_comment='{}'",
            energy_hartree,
            source_frame,
            run_frame,
            method,
            previous_comment.replace('\'', "\\'")
        );
    }
}

fn energy_method_label(options: &RunOptions) -> Option<&'static str> {
    (options.backend == RunBackend::Xtb && options.uses_gxtb()).then_some("gxtb")
}

#[derive(Clone, Debug)]
struct SelectedFrame {
    index: usize,
    frame: Frame,
}

fn selected_frames(options: &RunOptions, frames: Vec<Frame>) -> Result<Vec<SelectedFrame>> {
    if let Some(indices) = &options.frame_indices {
        let mut selected = Vec::with_capacity(indices.len());
        for index in indices {
            let frame = frames.get(index - 1).cloned().ok_or_else(|| {
                SayukiError::new(format!(
                    "--frames references frame {} but input contains {} frame(s)",
                    index,
                    frames.len()
                ))
            })?;
            selected.push(SelectedFrame {
                index: *index,
                frame,
            });
        }
        return Ok(selected);
    }

    let limit = match options.first {
        Some(0) => return Err(SayukiError::new("--first must be positive when provided")),
        Some(count) => count,
        None => frames.len(),
    };

    Ok(frames
        .into_iter()
        .take(limit)
        .enumerate()
        .map(|(offset, frame)| SelectedFrame {
            index: offset + 1,
            frame,
        })
        .collect())
}

fn write_private_manifest(path: &Path, runs: &[FrameRun]) -> Result<()> {
    if let Ok(metadata) = fs::symlink_metadata(path) {
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(SayukiError::new(format!(
                "refusing manifest path {} because it is not a regular file",
                path.display()
            )));
        }
    }
    write_manifest(path, runs)?;
    set_private_file_permissions(path)
}

fn merge_manifest_runs(path: impl AsRef<Path>, runs: &[FrameRun]) -> Result<()> {
    let path = path.as_ref();
    let mut merged = BTreeMap::new();
    if path.exists() {
        for run in manifest::parse_manifest(path)? {
            merged.insert(run.index, run);
        }
    }
    for run in runs {
        merged.insert(run.index, run.clone());
    }
    write_private_manifest(path, &merged.into_values().collect::<Vec<_>>())
}

fn write_run_manifest(root: &Path, options: &RunOptions, runs: &[FrameRun]) -> Result<()> {
    let path = root.join("manifest.json");
    if options.frame_indices.is_some() || options.append {
        merge_manifest_runs(&path, runs)
    } else {
        write_private_manifest(&path, runs)
    }
}

fn write_run_output(path: &Path, frames: Vec<Frame>, append: bool) -> Result<()> {
    if append && path.exists() {
        let mut existing = read_xyz(path, None)?;
        existing.extend(frames);
        write_plain_xyz(path, &existing)
    } else {
        write_plain_xyz(path, &frames)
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

fn can_reuse(status_path: &Path, result_path: &Path, expected_command: &str) -> bool {
    if !result_path.exists() {
        return false;
    }
    // Resume is allowed only when the exact rendered command still matches.
    // This prevents completed GFN frames from being silently mixed with a new
    // g-xTB stage (and protects the same invariant for every other backend).
    fs::read_to_string(status_path)
        .ok()
        .and_then(|text| manifest::parse_frame_run_json(&text).ok().flatten())
        .map(|run| run.status == 0 && run.command == expected_command)
        .unwrap_or(false)
}

// A frame that passed under an older, looser rule is run again rather than reused,
// so resume never carries a structure today's convergence check would hold.
fn passes_log_check(options: &RunOptions, frame_dir: &Path) -> bool {
    let log = fs::read(frame_dir.join("run.log")).unwrap_or_default();
    backend_log_failure(options, frame_dir, &String::from_utf8_lossy(&log)).is_none()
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
    let frames = selected_frames(&options, read_coordinate_frames(&options.input_path)?)?;
    if frames.is_empty() {
        return Err(SayukiError::new("no frames selected"));
    }
    let root = options.work_root.clone().unwrap_or_else(default_work_root);
    Ok(frames
        .iter()
        .map(|selected| plan_frame(&root, &options, selected.index, &selected.frame))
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

// What a frame's error message says after the exit status. A backend's own verdict
// comes first; otherwise the log may still name a cause, such as a missing program.
fn failure_detail(
    options: &RunOptions,
    backend_failure: Option<String>,
    log_text: &str,
) -> Option<String> {
    backend_failure.or_else(|| diagnose_log(&options.backend, log_text).map(|found| found.reason))
}

// `retry --from-last-geometry` leaves the geometry a failed job reached here. The
// next preparation of the frame starts from it once and renames it, so a later plain
// retry goes back to the original structure instead of silently keeping this one.
// Only coordinates change: labels such as source_frame stay with the original frame.
const RESTART_XYZ: &str = "restart.xyz";
const RESTART_USED_XYZ: &str = "restart.used.xyz";

fn take_restart_frame(frame_dir: &Path, frame: &Frame) -> Result<Option<Frame>> {
    let path = frame_dir.join(RESTART_XYZ);
    if !path.exists() {
        return Ok(None);
    }
    let restart = read_xyz(&path, None)?.pop();
    fs::rename(&path, frame_dir.join(RESTART_USED_XYZ))?;
    Ok(restart
        .filter(|restart| restart.atoms.len() == frame.atoms.len())
        .map(|restart| Frame {
            atoms: restart.atoms,
            ..frame.clone()
        }))
}

/// Saves the geometry a failed frame reached, for its next retry to start from.
/// Returns false when the program recorded none.
pub fn write_restart_geometry(frame_dir: &Path, options: &RunOptions) -> Result<bool> {
    let log = fs::read(frame_dir.join("run.log")).unwrap_or_default();
    let input = read_xyz(frame_dir.join("input.xyz"), None)?
        .pop()
        .ok_or_else(|| SayukiError::new("a frame's input.xyz has no structure"))?;
    let last = backend_last_geometry(options, frame_dir, &String::from_utf8_lossy(&log), &input);
    let Some(last) = last else {
        return Ok(false);
    };
    write_plain_xyz(frame_dir.join(RESTART_XYZ), std::slice::from_ref(&last))?;
    Ok(true)
}

fn prepare_frame_inputs(
    root: &Path,
    options: &RunOptions,
    index: usize,
    frame: &Frame,
) -> Result<(FramePlan, PathBuf)> {
    let frame_dir = root.join(format!("frame_{:06}", index));
    ensure_private_directory(&frame_dir)?;
    let restarted = take_restart_frame(&frame_dir, frame)?;
    let frame = restarted.as_ref().unwrap_or(frame);
    write_plain_xyz(frame_dir.join("input.xyz"), std::slice::from_ref(frame))?;
    let spin = frame_spin_state(options, frame);
    for (relative_path, contents) in backend_input_files(options, spin, frame)? {
        let input_path = frame_dir.join(relative_path);
        if let Some(parent) = input_path.parent() {
            ensure_private_directory(parent)?;
        }
        fs::write(input_path, contents)?;
    }
    let plan = plan_frame(root, options, index, frame);
    Ok((plan, frame_dir))
}

fn process_frame(
    root: &Path,
    options: &RunOptions,
    energy_regex: Option<&Regex>,
    index: usize,
    frame: Frame,
) -> Result<FrameJobOutput> {
    let frame_dir = root.join(format!("frame_{:06}", index));
    ensure_private_directory(&frame_dir)?;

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

    if options.resume
        && can_reuse(&status_path, &result_path, &command)
        && passes_log_check(options, &frame_dir)
    {
        let mut result_frame = read_result_frame(&result_path, &frame)?;
        if let Ok(log_text) = fs::read_to_string(frame_dir.join("run.log")) {
            apply_log_energy_with_unit(
                &mut result_frame,
                &log_text,
                energy_regex,
                options.energy_unit,
                energy_method_label(options),
                index,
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
        // Resume leaves chemistry artifacts untouched, but reuse is still the
        // latest operational state. Persist that marker because `inspect`
        // deliberately lets per-frame status override the batch manifest; a
        // stale `reused=false` record would otherwise hide a successful reuse.
        write_frame_status(&status_path, &run)?;
        return Ok(FrameJobOutput {
            run,
            frame: Some(result_frame),
            error: None,
        });
    }

    prepare_frame_inputs(root, options, index, &frame)?;

    let envs = command_thread_env(options)?;
    let log_path = frame_dir.join("run.log");
    let (mut status, log_text) = run_shell_command(&command, &frame_dir, &envs, index, &log_path)?;
    let backend_failure = if status == CANCELLED_STATUS {
        None
    } else {
        backend_log_failure(options, &frame_dir, &log_text)
    };
    if status == 0 && backend_failure.is_some() {
        status = 1;
    }
    if status == 0 {
        finalize_backend_result(options, &frame_dir, &result_path, &frame, &log_text)?;
    }
    let run = FrameRun {
        index,
        workdir: frame_dir.clone(),
        command,
        status,
        result_xyz: result_path.exists().then_some(result_path.clone()),
        reused: false,
        charge: spin.charge,
        multiplicity: spin.multiplicity,
        uhf: spin.uhf,
    };
    write_frame_status(frame_dir.join("status.json"), &run)?;

    if status != 0 {
        let mut error = if status == CANCELLED_STATUS {
            format!(
                "frame {} was cancelled; see {}",
                index,
                frame_dir.join("run.log").display()
            )
        } else {
            format!(
                "frame {} command failed with status {}; see {}",
                index,
                status,
                frame_dir.join("run.log").display()
            )
        };
        if status != CANCELLED_STATUS {
            if let Some(reason) = failure_detail(options, backend_failure, &log_text) {
                error.push_str(&format!(" ({})", reason));
            }
        }
        return Ok(FrameJobOutput {
            run,
            frame: None,
            error: Some(error),
        });
    }

    let mut result_frame = read_result_frame(&result_path, &frame)?;
    apply_log_energy_with_unit(
        &mut result_frame,
        &log_text,
        energy_regex,
        options.energy_unit,
        energy_method_label(options),
        index,
    );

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
    frames: Vec<SelectedFrame>,
) -> Result<Vec<FrameJobOutput>> {
    let mut outputs = Vec::with_capacity(frames.len());
    for selected in frames {
        let output = process_frame(root, options, energy_regex, selected.index, selected.frame)?;
        outputs.push(output);
    }
    Ok(outputs)
}

fn run_frames_parallel(
    root: &Path,
    options: &RunOptions,
    energy_regex: Option<Regex>,
    frames: Vec<SelectedFrame>,
) -> Result<Vec<FrameJobOutput>> {
    let worker_count = options.jobs.min(frames.len());
    let queue = frames.into_iter().collect::<VecDeque<_>>();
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
                let Some(selected) = next else {
                    break;
                };
                let output = process_frame(
                    &root,
                    &options,
                    energy_regex.as_ref().as_ref(),
                    selected.index,
                    selected.frame,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunBatchMode {
    LocalCompleted,
    SchedulerPrepared,
    SchedulerSubmitted,
    SchedulerCollected,
}

#[derive(Clone, Debug)]
pub struct RunBatchResult {
    pub runs: Vec<FrameRun>,
    pub mode: RunBatchMode,
    pub work_root: PathBuf,
    pub submit_script: Option<PathBuf>,
    pub submit_command: Option<String>,
    pub submit_output: Option<String>,
}

fn pending_run_from_plan(plan: &FramePlan) -> FrameRun {
    FrameRun {
        index: plan.index,
        workdir: plan.workdir.clone(),
        command: plan.command.clone(),
        status: PENDING_STATUS,
        result_xyz: Some(plan.result_xyz.clone()),
        reused: false,
        charge: plan.charge,
        multiplicity: plan.multiplicity,
        uhf: plan.uhf,
    }
}

fn worker_spec_from_plan(plan: &FramePlan, options: &RunOptions) -> Result<WorkerSpec> {
    Ok(WorkerSpec {
        index: plan.index,
        command: plan.command.clone(),
        result_xyz: options.result_xyz.clone(),
        energy_regex: options.energy_regex.clone(),
        energy_unit: options.energy_unit,
        backend: options.backend.clone(),
        xtb_method: options.xtb_method.clone(),
        mopac_input: options.mopac_input.clone(),
        maple_input: options.maple_input.clone(),
        maple_task: options.maple_task.clone(),
        cpus_per_task: effective_cpus_per_task(options)?,
        omp_threads: omp_threads_for_backend(options),
        charge: plan.charge,
        multiplicity: plan.multiplicity,
        uhf: plan.uhf,
    })
}

// A frame being submitted again is waiting for its job. Per-frame status overrides
// the manifest, so an old failure left here would make the frame look failed until
// the job starts, and pressing Enter in the menu during that gap would submit it
// twice. Finished frames keep their record: `--resume` still reuses them.
fn clear_failed_status(frame_dir: &Path) -> Result<()> {
    let path = frame_dir.join("status.json");
    let Ok(text) = fs::read_to_string(&path) else {
        return Ok(());
    };
    if manifest::parse_frame_run_json(&text)?.is_some_and(|run| is_failed_status(run.status)) {
        fs::remove_file(&path)?;
    }
    Ok(())
}

fn prepare_scheduler_run(
    root: &Path,
    options: &RunOptions,
    frames: Vec<SelectedFrame>,
) -> Result<RunBatchResult> {
    ensure_private_directory(root)?;
    let mut runs = Vec::with_capacity(frames.len());
    for selected in &frames {
        let (plan, frame_dir) =
            prepare_frame_inputs(root, options, selected.index, &selected.frame)?;
        clear_failed_status(&frame_dir)?;
        write_worker_spec(
            frame_dir.join(WORKER_SPEC_NAME),
            &worker_spec_from_plan(&plan, options)?,
        )?;
        runs.push(pending_run_from_plan(&plan));
    }
    write_run_manifest(root, options, &runs)?;
    let frame_indices = runs.iter().map(|run| run.index).collect::<Vec<_>>();
    let script = scheduler::write_submit_script(root, options, &frame_indices)?;
    let mut scheduler_state = SchedulerState::prepared(
        options.scheduler,
        options.scheduler_mode,
        script.path.clone(),
        script.submit_command.clone(),
        runs.len(),
        unix_timestamp(),
    );
    write_scheduler_state(root, &scheduler_state)?;
    let mut result = RunBatchResult {
        runs,
        mode: RunBatchMode::SchedulerPrepared,
        work_root: root.to_path_buf(),
        submit_script: Some(script.path.clone()),
        submit_command: script.submit_command.clone(),
        submit_output: None,
    };
    if options.scheduler_submit {
        let submission = scheduler::submit_scheduler_script(script)?;
        let submit_output = submission.stdout;
        scheduler_state.submitted_at = Some(unix_timestamp());
        scheduler_state.job_id = parse_scheduler_job_id(options.scheduler, &submit_output);
        scheduler_state.submit_output = Some(submit_output.clone());
        write_scheduler_state(root, &scheduler_state)?;
        result.mode = RunBatchMode::SchedulerSubmitted;
        result.submit_script = Some(submission.script.path);
        result.submit_command = submission.script.submit_command;
        result.submit_output = Some(submit_output);
    }
    Ok(result)
}

fn write_scheduler_collect_state(
    root: &Path,
    options: &RunOptions,
    runs: &[FrameRun],
) -> Result<()> {
    let mut state = scheduler_state::read_scheduler_state(root)?.unwrap_or_else(|| {
        SchedulerState::collect_only(options.scheduler, options.scheduler_mode, runs.len())
    });
    if state.scheduler.is_empty() {
        state.scheduler = options.scheduler.as_str().to_string();
    }
    if state.mode.is_empty() {
        state.mode = options.scheduler_mode.as_str().to_string();
    }
    if state.frame_count == 0 {
        state.frame_count = runs.len();
    }
    state.last_collect_at = Some(unix_timestamp());
    state.collect_summary = Some(collect_summary_from_runs(runs));
    write_scheduler_state(root, &state)
}

fn collect_scheduler_outputs(
    root: &Path,
    options: &RunOptions,
    frames: Vec<SelectedFrame>,
) -> Result<RunBatchResult> {
    let mut outputs = Vec::with_capacity(frames.len());
    for selected in frames {
        let index = selected.index;
        let frame = selected.frame;
        let frame_dir = root.join(format!("frame_{:06}", index));
        let status_path = frame_dir.join("status.json");
        let spec_path = frame_dir.join(WORKER_SPEC_NAME);
        if !status_path.exists() {
            let plan = plan_frame(root, options, index, &frame);
            if frame_dir.join(CANCEL_FILE_NAME).exists() {
                let run = FrameRun {
                    status: CANCELLED_STATUS,
                    result_xyz: None,
                    reused: false,
                    ..pending_run_from_plan(&plan)
                };
                write_frame_status(&status_path, &run)?;
                outputs.push(FrameJobOutput {
                    run,
                    frame: None,
                    error: Some(format!("frame {} was cancelled", index)),
                });
                continue;
            }
            let heartbeat_path = frame_dir.join(HEARTBEAT_FILE_NAME);
            if heartbeat_path.exists() {
                let status = if heartbeat_is_stale(&heartbeat_path) {
                    LOST_STATUS
                } else {
                    RUNNING_STATUS
                };
                let run = FrameRun {
                    status,
                    result_xyz: None,
                    reused: false,
                    ..pending_run_from_plan(&plan)
                };
                if status == LOST_STATUS {
                    write_frame_status(&status_path, &run)?;
                }
                let error = if status == LOST_STATUS {
                    format!(
                        "frame {} appears interrupted; inspect {}",
                        index,
                        frame_dir.display()
                    )
                } else {
                    format!(
                        "frame {} appears to still be running; collect after the scheduler job finishes",
                        index
                    )
                };
                outputs.push(FrameJobOutput {
                    run,
                    frame: None,
                    error: Some(error),
                });
                continue;
            }
            outputs.push(FrameJobOutput {
                run: pending_run_from_plan(&plan),
                frame: None,
                error: Some(format!(
                    "frame {} has no status.json yet; see {}",
                    index,
                    frame_dir.display()
                )),
            });
            continue;
        }
        let status_text = fs::read_to_string(&status_path)?;
        let mut run = manifest::parse_frame_run_json(&status_text)?.unwrap_or_else(|| {
            let plan = plan_frame(root, options, index, &frame);
            pending_run_from_plan(&plan)
        });
        let worker_options = if spec_path.exists() {
            read_worker_spec(&spec_path)?.to_options()
        } else {
            options.clone()
        };
        let energy_regex = worker_options
            .energy_regex
            .as_deref()
            .map(Regex::new)
            .transpose()?;
        let result_path = frame_dir.join(&worker_options.result_xyz);
        let log_text = fs::read_to_string(frame_dir.join("run.log")).unwrap_or_default();
        if run.status == 0 {
            if let Some(reason) = backend_log_failure(&worker_options, &frame_dir, &log_text) {
                run.status = 1;
                write_frame_status(&status_path, &run)?;
                outputs.push(FrameJobOutput {
                    run,
                    frame: None,
                    error: Some(format!(
                        "frame {} failed during collect ({})",
                        index, reason
                    )),
                });
                continue;
            }
            finalize_backend_result(&worker_options, &frame_dir, &result_path, &frame, &log_text)?;
            let mut result_frame = read_result_frame(&result_path, &frame)?;
            apply_log_energy_with_unit(
                &mut result_frame,
                &log_text,
                energy_regex.as_ref(),
                worker_options.energy_unit,
                energy_method_label(&worker_options),
                index,
            );
            run.result_xyz = Some(result_path);
            write_frame_status(&status_path, &run)?;
            outputs.push(FrameJobOutput {
                run,
                frame: Some(result_frame),
                error: None,
            });
        } else {
            let message = match run.status {
                CANCELLED_STATUS => format!(
                    "frame {} was cancelled; see {}",
                    index,
                    frame_dir.join("run.log").display()
                ),
                LOST_STATUS => format!(
                    "frame {} appears interrupted; inspect {}",
                    index,
                    frame_dir.display()
                ),
                _ => {
                    let mut message = format!(
                        "frame {} command failed with status {}; see {}",
                        index,
                        run.status,
                        frame_dir.join("run.log").display()
                    );
                    let failure = backend_log_failure(&worker_options, &frame_dir, &log_text);
                    if let Some(reason) = failure_detail(&worker_options, failure, &log_text) {
                        message.push_str(&format!(" ({})", reason));
                    }
                    message
                }
            };
            outputs.push(FrameJobOutput {
                error: Some(message),
                run,
                frame: None,
            });
        }
    }

    let runs = outputs
        .iter()
        .map(|output| output.run.clone())
        .collect::<Vec<_>>();
    write_run_manifest(root, options, &runs)?;
    write_scheduler_collect_state(root, options, &runs)?;
    let first_error = outputs
        .iter()
        .find_map(|output| output.error.as_ref())
        .cloned();
    let collected = outputs
        .into_iter()
        .filter_map(|output| output.frame)
        .collect::<Vec<_>>();
    // Scheduler collection is a recovery boundary: successful frames remain
    // useful even when another task is failed, pending, or lost. Persist them
    // before reporting the first incomplete frame, but leave an existing
    // output untouched when nothing was collectable.
    let any_collected = !collected.is_empty();
    if any_collected {
        write_run_output(&options.output_path, collected, options.append)?;
    }
    // A conformer that never converges should not hold the rest of a project back,
    // but leaving it out changes the ensemble, so that takes an explicit request.
    // With nothing collected there is nothing to continue with either way.
    match first_error {
        Some(error) if options.scheduler_allow_failed && any_collected => {
            eprintln!("warning: continuing without failed frames: {}", error);
        }
        Some(error) => return Err(SayukiError::new(error)),
        None => {}
    }
    Ok(RunBatchResult {
        runs,
        mode: RunBatchMode::SchedulerCollected,
        work_root: root.to_path_buf(),
        submit_script: None,
        submit_command: None,
        submit_output: None,
    })
}

fn run_worker_inner(frame_dir: impl AsRef<Path>) -> Result<FrameRun> {
    let frame_dir = validate_worker_frame_dir(frame_dir.as_ref())?;
    let spec = read_worker_spec(frame_dir.join(WORKER_SPEC_NAME))?;
    validate_worker_spec_binding(&frame_dir, &spec)?;
    let options = spec.to_options();
    let mut frames = read_xyz(frame_dir.join("input.xyz"), None)?;
    let frame = frames.remove(0);
    let result_path = frame_dir.join(&spec.result_xyz);
    let log_path = frame_dir.join("run.log");
    let (mut status, log_text) = run_shell_command(
        &spec.command,
        &frame_dir,
        &worker_thread_env(&spec),
        spec.index,
        &log_path,
    )?;
    let backend_failure = if status == CANCELLED_STATUS {
        None
    } else {
        backend_log_failure(&options, &frame_dir, &log_text)
    };
    if status == 0 && backend_failure.is_some() {
        status = 1;
    }
    if status == 0 {
        finalize_backend_result(&options, &frame_dir, &result_path, &frame, &log_text)?;
    }

    let run = FrameRun {
        index: spec.index,
        workdir: frame_dir.clone(),
        command: spec.command,
        status,
        result_xyz: result_path.exists().then_some(result_path),
        reused: false,
        charge: spec.charge,
        multiplicity: spec.multiplicity,
        uhf: spec.uhf,
    };
    write_frame_status(frame_dir.join("status.json"), &run)?;
    Ok(run)
}

pub fn run_worker(frame_dir: impl AsRef<Path>) -> Result<FrameRun> {
    let frame_dir = frame_dir.as_ref();
    let run = run_worker_inner(frame_dir)?;
    if run.status != 0 {
        let mut error = format!(
            "frame {} command failed with status {}; see {}",
            run.index,
            run.status,
            frame_dir.join("run.log").display()
        );
        if run.status == CANCELLED_STATUS {
            error = format!(
                "frame {} was cancelled; see {}",
                run.index,
                frame_dir.join("run.log").display()
            );
        } else if let Ok(spec) = read_worker_spec(frame_dir.join(WORKER_SPEC_NAME)) {
            let options = spec.to_options();
            let log_text = fs::read_to_string(frame_dir.join("run.log")).unwrap_or_default();
            let failure = backend_log_failure(&options, frame_dir, &log_text);
            if let Some(reason) = failure_detail(&options, failure, &log_text) {
                error.push_str(&format!(" ({})", reason));
            }
        }
        return Err(SayukiError::new(error));
    }
    Ok(run)
}

fn prepared_frame_dirs(root: &Path) -> Result<Vec<PathBuf>> {
    let mut dirs = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        if !entry.file_type()?.is_dir() || !path.join(WORKER_SPEC_NAME).exists() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if name.starts_with("frame_") {
            dirs.push(path);
        }
    }
    dirs.sort();
    Ok(dirs)
}

fn status_is_complete(status: i32) -> bool {
    status != PENDING_STATUS && status != RUNNING_STATUS
}

fn should_pool_run_frame(frame_dir: &Path) -> bool {
    let status_path = frame_dir.join("status.json");
    if let Ok(text) = fs::read_to_string(status_path) {
        if let Ok(Some(run)) = manifest::parse_frame_run_json(&text) {
            return !status_is_complete(run.status);
        }
    }
    true
}

fn pool_worker_count_from_env() -> usize {
    std::env::var("SAYUKICLUS_POOL_WORKERS")
        .ok()
        .and_then(|raw| raw.trim().parse::<usize>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(1)
}

fn pool_usize_env(name: &str) -> Option<usize> {
    std::env::var(name)
        .ok()
        .and_then(|raw| raw.trim().parse::<usize>().ok())
        .filter(|value| *value > 0)
}

fn pool_bind_enabled() -> bool {
    matches!(
        std::env::var("SAYUKICLUS_POOL_BIND")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str(),
        "split" | "core" | "cores" | "affinity"
    )
}

fn parse_cpu_list(raw: &str) -> Vec<usize> {
    let mut cpus = Vec::new();
    for token in raw
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
    {
        if let Some((start, end)) = token.split_once('-') {
            let Ok(start) = start.trim().parse::<usize>() else {
                continue;
            };
            let Ok(end) = end.trim().parse::<usize>() else {
                continue;
            };
            if start <= end {
                cpus.extend(start..=end);
            }
        } else if let Ok(cpu) = token.parse::<usize>() {
            cpus.push(cpu);
        }
    }
    cpus.sort_unstable();
    cpus.dedup();
    cpus
}

fn format_cpu_list(cpus: &[usize]) -> String {
    if cpus.is_empty() {
        return String::new();
    }
    let mut sorted = cpus.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let mut parts = Vec::new();
    let mut start = sorted[0];
    let mut end = sorted[0];
    for value in sorted.into_iter().skip(1) {
        if value == end + 1 {
            end = value;
            continue;
        }
        if start == end {
            parts.push(start.to_string());
        } else {
            parts.push(format!("{}-{}", start, end));
        }
        start = value;
        end = value;
    }
    if start == end {
        parts.push(start.to_string());
    } else {
        parts.push(format!("{}-{}", start, end));
    }
    parts.join(",")
}

fn allowed_cpus_from_status_text(text: &str) -> Option<Vec<usize>> {
    text.lines()
        .find_map(|line| line.strip_prefix("Cpus_allowed_list:"))
        .map(|raw| parse_cpu_list(raw.trim()))
        .filter(|cpus| !cpus.is_empty())
}

fn current_allowed_cpus() -> Option<Vec<usize>> {
    if let Ok(raw) = std::env::var("SAYUKICLUS_POOL_ALLOWED_CPUS") {
        let cpus = parse_cpu_list(&raw);
        if !cpus.is_empty() {
            return Some(cpus);
        }
    }
    fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|text| allowed_cpus_from_status_text(&text))
}

fn split_pool_cpus(
    allowed: &[usize],
    worker_count: usize,
    cpus_per_worker: usize,
    total_scheduler_cpus: usize,
) -> Vec<Vec<usize>> {
    if worker_count == 0 || allowed.is_empty() {
        return Vec::new();
    }
    let mut allowed = allowed.to_vec();
    allowed.sort_unstable();
    allowed.dedup();
    let cpus_per_worker = cpus_per_worker.max(1);
    let total_scheduler_cpus = total_scheduler_cpus.max(worker_count * cpus_per_worker);
    if total_scheduler_cpus > 0 && allowed.len().is_multiple_of(total_scheduler_cpus) {
        let sibling_blocks = allowed.len() / total_scheduler_cpus;
        let mut chunks = Vec::with_capacity(worker_count);
        for worker in 0..worker_count {
            let start = worker * cpus_per_worker;
            let end = start + cpus_per_worker;
            if end > total_scheduler_cpus {
                break;
            }
            let mut chunk = Vec::with_capacity(cpus_per_worker * sibling_blocks);
            for block in 0..sibling_blocks {
                let offset = block * total_scheduler_cpus;
                chunk.extend_from_slice(&allowed[offset + start..offset + end]);
            }
            chunk.sort_unstable();
            chunks.push(chunk);
        }
        if chunks.len() == worker_count {
            return chunks;
        }
    }

    let chunk_size = (allowed.len() / worker_count).max(1);
    (0..worker_count)
        .map(|worker| {
            let start = worker * chunk_size;
            let end = if worker + 1 == worker_count {
                allowed.len()
            } else {
                ((worker + 1) * chunk_size).min(allowed.len())
            };
            allowed.get(start..end).unwrap_or(&[]).to_vec()
        })
        .collect()
}

fn pool_worker_cpu_lists(
    worker_count: usize,
    first_frame_dir: &Path,
) -> Result<Option<Vec<String>>> {
    if !pool_bind_enabled() {
        return Ok(None);
    }
    let cpus_per_worker = if let Some(cpus) = pool_usize_env("SAYUKICLUS_CPUS_PER_TASK") {
        cpus
    } else {
        let first_frame_dir = validate_worker_frame_dir(first_frame_dir)?;
        let spec = read_worker_spec(first_frame_dir.join(WORKER_SPEC_NAME))?;
        validate_worker_spec_binding(&first_frame_dir, &spec)?;
        spec.cpus_per_task.max(1)
    };
    let total_scheduler_cpus =
        pool_usize_env("SAYUKICLUS_POOL_TOTAL_CPUS").unwrap_or(worker_count * cpus_per_worker);
    let Some(allowed) = current_allowed_cpus() else {
        return Err(SayukiError::new(
            "SAYUKICLUS_POOL_BIND=split needs /proc/self/status or SAYUKICLUS_POOL_ALLOWED_CPUS",
        ));
    };
    let chunks = split_pool_cpus(
        &allowed,
        worker_count,
        cpus_per_worker,
        total_scheduler_cpus,
    );
    if chunks.iter().any(|chunk| chunk.is_empty()) {
        return Err(SayukiError::new(
            "could not split scheduler CPU affinity among pool workers",
        ));
    }
    Ok(Some(
        chunks
            .into_iter()
            .map(|chunk| format_cpu_list(&chunk))
            .collect(),
    ))
}

fn ensure_taskset_available() -> Result<()> {
    let available = Command::new("taskset")
        .arg("--help")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false);
    if !available {
        return Err(SayukiError::new(
            "SAYUKICLUS_POOL_BIND=split requires the Linux taskset command",
        ));
    }
    Ok(())
}

fn frame_run_from_worker_status(frame_dir: &Path, status: i32) -> Result<FrameRun> {
    let frame_dir = validate_worker_frame_dir(frame_dir)?;
    let spec = read_worker_spec(frame_dir.join(WORKER_SPEC_NAME))?;
    validate_worker_spec_binding(&frame_dir, &spec)?;
    let result_path = frame_dir.join(&spec.result_xyz);
    Ok(FrameRun {
        index: spec.index,
        workdir: frame_dir,
        command: spec.command,
        status,
        result_xyz: result_path.exists().then_some(result_path),
        reused: false,
        charge: spec.charge,
        multiplicity: spec.multiplicity,
        uhf: spec.uhf,
    })
}

fn run_worker_with_affinity(frame_dir: &Path, cpu_list: &str) -> Result<FrameRun> {
    let exe = std::env::current_exe()?;
    let status = Command::new("taskset")
        .arg("-c")
        .arg(cpu_list)
        .arg(exe)
        .arg("run-worker")
        .arg("--frame-dir")
        .arg(frame_dir)
        .status()?;
    let status_path = frame_dir.join("status.json");
    if let Ok(text) = fs::read_to_string(&status_path) {
        if let Some(run) = manifest::parse_frame_run_json(&text)? {
            return Ok(run);
        }
    }
    let code = status.code().unwrap_or(1);
    let run = frame_run_from_worker_status(frame_dir, code)?;
    append_log(
        &frame_dir.join("run.log"),
        &format!(
            "SayukiClus: pool taskset launcher exited with status {} for CPU list {}.\n",
            code, cpu_list
        ),
    )?;
    write_frame_status(status_path, &run)?;
    Ok(run)
}

fn run_pool_frame(frame_dir: &Path, cpu_list: Option<&str>) -> Result<FrameRun> {
    if let Some(cpu_list) = cpu_list {
        run_worker_with_affinity(frame_dir, cpu_list)
    } else {
        run_worker_inner(frame_dir)
    }
}

pub fn run_pool(root: impl AsRef<Path>) -> Result<Vec<FrameRun>> {
    let root = validate_worker_root(root.as_ref())?;
    let frame_dirs = prepared_frame_dirs(&root)?
        .into_iter()
        .filter(|frame_dir| should_pool_run_frame(frame_dir))
        .collect::<Vec<_>>();
    if frame_dirs.is_empty() {
        let runs = manifest::scan_status_files(&root)?;
        write_private_manifest(&root.join("manifest.json"), &runs)?;
        return Ok(runs);
    }

    // Pool mode is a stage-level allocation supervisor. It must never consume
    // more concurrently running frames than the scheduler job asked for, because
    // the scheduler, not SayukiClus, owns core isolation on a shared cluster.
    // Each frame still receives the backend's own `%pal`/`%NProcShared`/OMP
    // budget through the worker spec; the pool only controls how many such
    // budgets are active inside the already allocated cgroup/cpuset.
    let worker_count = pool_worker_count_from_env().min(frame_dirs.len()).max(1);
    let cpu_lists = pool_worker_cpu_lists(worker_count, &frame_dirs[0])?;
    if cpu_lists.is_some() {
        ensure_taskset_available()?;
    }
    let queue = Arc::new(Mutex::new(VecDeque::from(frame_dirs)));
    let mut handles = Vec::with_capacity(worker_count);
    for worker_index in 0..worker_count {
        let queue = Arc::clone(&queue);
        let cpu_list = cpu_lists
            .as_ref()
            .and_then(|items| items.get(worker_index).cloned());
        handles.push(thread::spawn(move || {
            let mut runs = Vec::new();
            loop {
                let next = queue.lock().expect("pool frame queue poisoned").pop_front();
                let Some(frame_dir) = next else {
                    break;
                };
                match run_pool_frame(&frame_dir, cpu_list.as_deref()) {
                    Ok(run) => runs.push(run),
                    Err(_) => {
                        if let Ok(text) = fs::read_to_string(frame_dir.join("status.json")) {
                            if let Ok(Some(run)) = manifest::parse_frame_run_json(&text) {
                                runs.push(run);
                            }
                        }
                    }
                }
            }
            runs
        }));
    }

    let mut runs = Vec::new();
    for handle in handles {
        runs.extend(
            handle
                .join()
                .map_err(|_| SayukiError::new("pool worker thread panicked"))?,
        );
    }
    let mut scanned = manifest::scan_status_files(&root)?;
    scanned.extend(runs);
    scanned.sort_by_key(|run| run.index);
    scanned.dedup_by_key(|run| run.index);
    write_private_manifest(&root.join("manifest.json"), &scanned)?;
    Ok(scanned)
}

pub fn request_frame_cancellation(
    root: impl AsRef<Path>,
    frame_indices: &[usize],
) -> Result<Vec<PathBuf>> {
    let root = validate_worker_root(root.as_ref())?;
    if frame_indices.is_empty() {
        return Err(SayukiError::new("stop requires at least one frame"));
    }
    let mut written = Vec::with_capacity(frame_indices.len());
    for index in frame_indices {
        if *index == 0 {
            return Err(SayukiError::new("frame numbers are 1-based"));
        }
        let frame_dir = root.join(format!("frame_{:06}", index));
        if fs::symlink_metadata(&frame_dir).is_err() {
            return Err(SayukiError::new(format!(
                "frame {} has no prepared directory at {}",
                index,
                frame_dir.display()
            )));
        }
        let frame_dir = validate_worker_frame_dir(&frame_dir)?;
        let cancel_path = frame_dir.join(CANCEL_FILE_NAME);
        let contents = format!(
            "cancelled_at={}\nrequested_by=sayukiclus\n",
            unix_timestamp()
        );
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(0o600);
        match options.open(&cancel_path) {
            Ok(mut file) => {
                file.write_all(contents.as_bytes())?;
                file.sync_all()?;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                let metadata = fs::symlink_metadata(&cancel_path)?;
                if metadata.file_type().is_symlink() || !metadata.is_file() {
                    return Err(SayukiError::new(format!(
                        "refusing cancellation marker {} because it is not a regular file",
                        cancel_path.display()
                    )));
                }
                validate_unix_state_metadata(&cancel_path, &metadata)?;
                #[cfg(unix)]
                {
                    let frame_metadata = fs::symlink_metadata(&frame_dir)?;
                    if metadata.uid() != frame_metadata.uid() {
                        return Err(SayukiError::new(format!(
                            "cancellation marker {} has a different owner than its frame directory",
                            cancel_path.display()
                        )));
                    }
                }
                // Repeated stop requests are intentionally idempotent. Keep
                // the first timestamp instead of reopening a predictable path
                // after another process has already installed the marker.
            }
            Err(error) => return Err(error.into()),
        }
        written.push(cancel_path);
    }
    Ok(written)
}

pub fn run_batch_detailed(options: &RunOptions) -> Result<RunBatchResult> {
    let options = resolve_run_options(options)?;
    let frames = selected_frames(&options, read_coordinate_frames(&options.input_path)?)?;
    if frames.is_empty() {
        return Err(SayukiError::new("no frames selected"));
    }

    let root = options.work_root.clone().unwrap_or_else(default_work_root);
    if options.scheduler != RunScheduler::Local {
        if options.scheduler_collect && options.work_root.is_none() {
            return Err(SayukiError::new(
                "--scheduler-collect requires --workdir or [run].workdir",
            ));
        }
        return if options.scheduler_collect {
            collect_scheduler_outputs(&root, &options, frames)
        } else {
            prepare_scheduler_run(&root, &options, frames)
        };
    }

    ensure_private_directory(&root)?;
    ensure_local_parallel_safe(&options)?;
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
    write_run_manifest(&root, &options, &runs)?;
    let first_error = outputs
        .iter()
        .find_map(|output| output.error.as_ref())
        .cloned();
    let collected = outputs
        .into_iter()
        .filter_map(|output| output.frame)
        .collect::<Vec<_>>();
    // A command failure is terminal for the batch result, not for unrelated
    // frame work. Sequential execution therefore attempts every selected
    // frame, and both sequential and parallel modes persist all successes
    // before returning the first frame error. Avoid rewriting the destination
    // when every frame failed so recovery never turns a previous output into
    // an empty file.
    if !collected.is_empty() {
        write_run_output(&options.output_path, collected, options.append)?;
    }
    if let Some(error) = first_error {
        return Err(SayukiError::new(error));
    }
    Ok(RunBatchResult {
        runs,
        mode: RunBatchMode::LocalCompleted,
        work_root: root,
        submit_script: None,
        submit_command: None,
        submit_output: None,
    })
}

pub fn run_batch(options: &RunOptions) -> Result<Vec<FrameRun>> {
    Ok(run_batch_detailed(options)?.runs)
}

fn inside_scheduler_allocation() -> bool {
    std::env::var_os("SLURM_JOB_ID").is_some()
        || std::env::var_os("SLURM_JOBID").is_some()
        || std::env::var_os("PBS_JOBID").is_some()
}

fn ensure_local_parallel_safe(options: &RunOptions) -> Result<()> {
    if options.backend == RunBackend::Orca && options.jobs > 1 && inside_scheduler_allocation() {
        return Err(SayukiError::new(
            "refusing local ORCA --jobs > 1 inside a scheduler allocation; submit scheduler array tasks instead so Slurm/PBS assigns a separate cpuset to each ORCA frame",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn security_test_root(label: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("sayukiclus-{label}-{}-{nonce}", std::process::id()))
    }

    #[test]
    fn worker_spec_round_trips_multiline_commands() {
        let root = std::env::temp_dir().join(format!("sayukiclus-worker-json-{}", timestamp()));
        fs::create_dir_all(&root).unwrap();
        let command = "module load \"chemistry\"\nexport TOOL='C:\\bin'\nprintf '\\tready\\n'";
        let spec = WorkerSpec {
            index: 4,
            command: command.to_string(),
            result_xyz: "results/final.xyz".to_string(),
            energy_regex: Some("E=\"([-+0-9.]+)\"\\s+".to_string()),
            energy_unit: EnergyUnit::KcalMol,
            backend: RunBackend::Generic,
            xtb_method: None,
            mopac_input: "mopac.mop".to_string(),
            maple_input: "maple.inp".to_string(),
            maple_task: "opt".to_string(),
            cpus_per_task: 8,
            omp_threads: Some(4),
            charge: -1,
            multiplicity: 3,
            uhf: 2,
        };

        let path = root.join(WORKER_SPEC_NAME);
        write_worker_spec(&path, &spec).unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        assert!(raw.contains(r#"module load \"chemistry\"\nexport"#));
        assert!(!raw.contains("chemistry\"\nexport"));
        let parsed = read_worker_spec(&path).unwrap();
        assert_eq!(parsed.index, spec.index);
        assert_eq!(parsed.command, command);
        assert_eq!(parsed.result_xyz, spec.result_xyz);
        assert_eq!(parsed.energy_regex, spec.energy_regex);
        assert_eq!(parsed.energy_unit, spec.energy_unit);
        assert_eq!(parsed.backend, spec.backend);
        assert_eq!(parsed.cpus_per_task, 8);
        assert_eq!(parsed.omp_threads, Some(4));
        assert_eq!(parsed.charge, -1);
        assert_eq!(parsed.multiplicity, 3);
        assert_eq!(parsed.uhf, 2);
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[test]
    fn worker_state_is_private_and_bound_to_the_manifest() {
        let root = security_test_root("worker-security");
        let frame_dir = root.join("frame_000001");
        ensure_private_directory(&root).unwrap();
        ensure_private_directory(&frame_dir).unwrap();
        let marker = root.join("tampered-command-ran");
        let tampered_command = format!("touch {}", marker.display());
        let spec = WorkerSpec {
            index: 1,
            command: tampered_command,
            result_xyz: "result.xyz".to_string(),
            energy_regex: None,
            energy_unit: EnergyUnit::Hartree,
            backend: RunBackend::Generic,
            xtb_method: None,
            mopac_input: "mopac.mop".to_string(),
            maple_input: "maple.inp".to_string(),
            maple_task: "opt".to_string(),
            cpus_per_task: 1,
            omp_threads: None,
            charge: 0,
            multiplicity: 1,
            uhf: 0,
        };
        let worker_path = frame_dir.join(WORKER_SPEC_NAME);
        write_worker_spec(&worker_path, &spec).unwrap();
        let trusted_run = FrameRun {
            index: 1,
            workdir: frame_dir.clone(),
            command: "true".to_string(),
            status: PENDING_STATUS,
            result_xyz: Some(frame_dir.join("result.xyz")),
            reused: false,
            charge: 0,
            multiplicity: 1,
            uhf: 0,
        };
        let manifest_path = root.join("manifest.json");
        write_private_manifest(&manifest_path, &[trusted_run]).unwrap();

        assert_eq!(fs::metadata(&root).unwrap().mode() & 0o777, 0o700);
        assert_eq!(fs::metadata(&frame_dir).unwrap().mode() & 0o777, 0o700);
        assert_eq!(fs::metadata(&worker_path).unwrap().mode() & 0o777, 0o600);
        assert_eq!(fs::metadata(&manifest_path).unwrap().mode() & 0o777, 0o600);

        let error = run_worker_inner(&frame_dir).unwrap_err();
        assert!(error.to_string().contains("protected manifest entry"));
        assert!(!marker.exists());

        let mut permissions = fs::metadata(&worker_path).unwrap().permissions();
        permissions.set_mode(0o660);
        fs::set_permissions(&worker_path, permissions).unwrap();
        let error = read_worker_spec(&worker_path).unwrap_err();
        assert!(error.to_string().contains("group/other-writable"));

        fs::remove_file(&worker_path).unwrap();
        std::os::unix::fs::symlink(&manifest_path, &worker_path).unwrap();
        let error = read_worker_spec(&worker_path).unwrap_err();
        assert!(error.to_string().contains("not a regular file"));

        fs::remove_file(&worker_path).unwrap();
        let mut invalid_path_spec = spec;
        invalid_path_spec.command = "true".to_string();
        invalid_path_spec.result_xyz = "../victim.xyz".to_string();
        write_worker_spec(&worker_path, &invalid_path_spec).unwrap();
        let error = run_worker_inner(&frame_dir).unwrap_err();
        assert!(error.to_string().contains("--result-xyz"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn cancellation_marker_is_idempotent() {
        let root = security_test_root("cancel-idempotent");
        let frame_dir = root.join("frame_000001");
        ensure_private_directory(&root).unwrap();
        ensure_private_directory(&frame_dir).unwrap();

        let first = request_frame_cancellation(&root, &[1]).unwrap();
        let first_contents = fs::read_to_string(&first[0]).unwrap();
        let second = request_frame_cancellation(&root, &[1]).unwrap();
        assert_eq!(first, second);
        assert_eq!(fs::read_to_string(&second[0]).unwrap(), first_contents);
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[test]
    fn cancellation_marker_rejects_a_symbolic_link() {
        use std::os::unix::fs::symlink;

        let root = security_test_root("cancel-symlink");
        let frame_dir = root.join("frame_000001");
        ensure_private_directory(&root).unwrap();
        ensure_private_directory(&frame_dir).unwrap();
        let victim = root.join("victim.txt");
        fs::write(&victim, "keep me").unwrap();
        symlink(&victim, frame_dir.join(CANCEL_FILE_NAME)).unwrap();

        let error = request_frame_cancellation(&root, &[1]).unwrap_err();
        assert!(error.to_string().contains("not a regular file"));
        assert_eq!(fs::read_to_string(&victim).unwrap(), "keep me");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn parses_frame_lists_with_ranges_and_deduplication() {
        assert_eq!(
            parse_frame_list("1,5,9-12").unwrap(),
            vec![1, 5, 9, 10, 11, 12]
        );
        assert_eq!(parse_frame_list("4 2,3-4").unwrap(), vec![2, 3, 4]);
    }

    #[test]
    fn rejects_invalid_frame_lists() {
        assert!(parse_frame_list("0").is_err());
        assert!(parse_frame_list("5-3").is_err());
        assert!(parse_frame_list("abc").is_err());
        assert!(parse_frame_list("").is_err());
    }

    #[test]
    fn pool_cpu_split_preserves_hyperthread_sibling_blocks() {
        let cpus = parse_cpu_list("0-47,96-143");
        let chunks = split_pool_cpus(&cpus, 2, 24, 48);
        assert_eq!(chunks.len(), 2);
        assert_eq!(format_cpu_list(&chunks[0]), "0-23,96-119");
        assert_eq!(format_cpu_list(&chunks[1]), "24-47,120-143");
    }

    #[test]
    fn pool_cpu_split_handles_single_thread_cpu_ranges() {
        let cpus = parse_cpu_list("0-47");
        let chunks = split_pool_cpus(&cpus, 2, 24, 48);
        assert_eq!(chunks.len(), 2);
        assert_eq!(format_cpu_list(&chunks[0]), "0-23");
        assert_eq!(format_cpu_list(&chunks[1]), "24-47");
    }

    #[test]
    fn selected_frames_rejects_out_of_range_indices() {
        let options = RunOptions {
            frame_indices: Some(vec![2]),
            ..RunOptions::default()
        };
        let frame = Frame {
            atoms: Vec::new(),
            comment: String::new(),
            source_index: 1,
            energy_hartree: None,
            energy_key: None,
            charge: None,
            multiplicity: None,
            metadata: Default::default(),
        };
        let err = selected_frames(&options, vec![frame]).unwrap_err();
        assert!(err.to_string().contains("input contains 1 frame"));
    }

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
            energy_key: None,
            charge: None,
            multiplicity: None,
            metadata: Default::default(),
        };
        apply_log_energy_with_unit(
            &mut frame,
            "Energy=627.5094740631",
            Some(&regex),
            EnergyUnit::KcalMol,
            None,
            1,
        );
        assert!((frame.energy_hartree.unwrap() - 1.0).abs() < 1e-12);
        assert!(frame.comment.contains("E=1.000000000000"));
        assert!(frame.comment.contains("source_frame=1"));
    }

    #[test]
    fn apply_log_energy_places_new_energy_first() {
        let regex = Regex::new(r"SCF Done:.*=\s*([-+0-9.EeDd]+)").unwrap();
        let mut frame = Frame {
            atoms: Vec::new(),
            comment: "Energy = -1.0 original_comment='old E=-2.0'".to_string(),
            source_index: 1,
            energy_hartree: Some(-1.0),
            energy_key: None,
            charge: None,
            multiplicity: None,
            metadata: Default::default(),
        };
        apply_log_energy_with_unit(
            &mut frame,
            "SCF Done:  E(RB3LYP) =  -3.0 A.U.",
            Some(&regex),
            EnergyUnit::Hartree,
            Some("gxtb"),
            3,
        );
        assert_eq!(frame.energy_hartree, Some(-3.0));
        assert!(frame.comment.starts_with("E=-3.000000000000 "));
        assert!(frame.comment.contains("method=gxtb"));
        // The run's own number is written beside the inherited one, not over it.
        assert!(frame.comment.contains("source_frame=1 run_frame=3"));
        assert!(frame.comment.contains("old E=-2.0"));
    }

    #[test]
    fn resume_requires_the_same_rendered_command() {
        let root = std::env::temp_dir().join(format!("sayukiclus-resume-command-{}", timestamp()));
        fs::create_dir_all(&root).unwrap();
        let status_path = root.join("status.json");
        let result_path = root.join("xtbopt.xyz");
        fs::write(&result_path, "1\nresult\nH 0 0 0\n").unwrap();
        let run = FrameRun {
            index: 1,
            workdir: root.clone(),
            command: "xtb input.xyz --gfn 2 --opt".to_string(),
            status: 0,
            result_xyz: Some(result_path.clone()),
            reused: false,
            charge: 0,
            multiplicity: 1,
            uhf: 0,
        };
        write_frame_status(&status_path, &run).unwrap();
        assert!(can_reuse(
            &status_path,
            &result_path,
            "xtb input.xyz --gfn 2 --opt"
        ));
        assert!(!can_reuse(
            &status_path,
            &result_path,
            "xtb input.xyz --gxtb --opt"
        ));
        let _ = fs::remove_dir_all(root);
    }
}
