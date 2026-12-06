use super::scheduler_state::{parse_scheduler_job_id, write_scheduler_state, SchedulerState};
use super::{FramePlan, RunBackend, RunOptions};
use sayuki_core::{Result, SayukiError};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

// Scheduler support is intentionally a planning layer around the same per-frame
// worker path used by local execution. Generated Slurm/PBS scripts should only
// set resources and call `sayukiclus run-worker`; backend chemistry, input
// rendering, energy parsing, resume, and collection stay in the normal run
// machinery so local, prepare/submit, and collect flows cannot drift apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunScheduler {
    Local,
    Slurm,
    Pbs,
}

impl RunScheduler {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Slurm => "slurm",
            Self::Pbs => "pbs",
        }
    }

    pub fn submit_program(self) -> Option<&'static str> {
        match self {
            Self::Local => None,
            Self::Slurm => Some("sbatch"),
            Self::Pbs => Some("qsub"),
        }
    }

    fn script_name(self) -> &'static str {
        match self {
            Self::Local => "submit.sh",
            Self::Slurm => "submit.slurm",
            Self::Pbs => "submit.pbs",
        }
    }

    fn stage_script_name(self) -> &'static str {
        match self {
            Self::Local => "stage-job.sh",
            Self::Slurm => "stage-job.slurm",
            Self::Pbs => "stage-job.pbs",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunSchedulerMode {
    Array,
    Pool,
}

impl RunSchedulerMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Array => "array",
            Self::Pool => "pool",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct SchedulerScript {
    pub path: PathBuf,
    pub submit_command: Option<String>,
    submit_program: Option<&'static str>,
}

#[derive(Clone, Debug)]
pub(crate) struct SchedulerSubmission {
    pub script: SchedulerScript,
    pub stdout: String,
}

pub fn parse_run_scheduler(raw: &str) -> Result<RunScheduler> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "local" | "none" => Ok(RunScheduler::Local),
        "slurm" | "sbatch" => Ok(RunScheduler::Slurm),
        "pbs" | "qsub" => Ok(RunScheduler::Pbs),
        other => Err(SayukiError::new(format!(
            "--scheduler expects local, slurm, or pbs, got {}",
            other
        ))),
    }
}

pub fn parse_run_scheduler_mode(raw: &str) -> Result<RunSchedulerMode> {
    match raw.trim().to_ascii_lowercase().replace('_', "-").as_str() {
        "array" | "arrays" | "scheduler-array" => Ok(RunSchedulerMode::Array),
        "pool" | "supervisor" | "stage-pool" => Ok(RunSchedulerMode::Pool),
        other => Err(SayukiError::new(format!(
            "--scheduler-mode expects array or pool, got {}",
            other
        ))),
    }
}

fn shell_quote(raw: &str) -> String {
    if raw.chars().all(|ch| {
        ch.is_ascii_alphanumeric()
            || matches!(ch, '_' | '-' | '.' | '/' | ':' | '+' | '=' | ',' | '@')
    }) {
        return raw.to_string();
    }
    format!("'{}'", raw.replace('\'', "'\\''"))
}

fn absolute_path(path: &Path) -> Result<PathBuf> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Ok(std::env::current_dir()?.join(path))
    }
}

pub(crate) fn backend_parallelism(options: &RunOptions) -> usize {
    match options.backend {
        RunBackend::Xtb => options.xtb_parallel.unwrap_or(1),
        RunBackend::Gaussian => options.gaussian_nprocshared.unwrap_or(1),
        RunBackend::Orca => options.orca_pal.unwrap_or(1),
        _ => 1,
    }
}

// `cpus_per_task` defaults to backend parallelism because most backends expose
// their own thread/process knob (xTB --parallel, Gaussian %NProcShared, ORCA
// %pal). If the user sets scheduler CPUs explicitly, it must be at least the
// backend parallelism; otherwise a submitted job would ask the scheduler for
// fewer CPUs than the generated backend input intends to consume.
pub fn effective_cpus_per_task(options: &RunOptions) -> Result<usize> {
    let inferred = backend_parallelism(options);
    let cpus = options.scheduler_cpus_per_task.unwrap_or(inferred).max(1);
    if let Some(explicit) = options.scheduler_cpus_per_task {
        if explicit == 0 {
            return Err(SayukiError::new(
                "--scheduler-cpus-per-task must be positive",
            ));
        }
        if explicit < inferred {
            return Err(SayukiError::new(format!(
                "--scheduler-cpus-per-task ({}) is smaller than backend parallelism ({})",
                explicit, inferred
            )));
        }
    }
    Ok(cpus)
}

pub(crate) fn pool_worker_count(options: &RunOptions) -> Result<usize> {
    if options.jobs == 0 {
        return Err(SayukiError::new("--jobs must be positive"));
    }
    Ok(options.jobs)
}

// ORCA starts its parallel modules with `mpirun -np <%pal>`, and Open MPI counts
// slots from the Slurm task count, not from CPUs. `--cpus-per-task=N` alone leaves
// one slot, so mpirun stops with prte-rmaps-base:alloc-error although the CPUs are
// allocated. Thread-based backends need the opposite shape: one process with every
// CPU on its one task. MPI jobs stay on one node unless the user asks otherwise,
// because all ranks work in the frame directory this job started in.
//
// PBS still requests plain `ncpus`. Its `mpiprocs` lives in a `select` chunk, which
// cannot be mixed with the `-l mem` and `-l ncpus` lines these scripts write, and no
// real PBS has been available to check a change.
fn slurm_uses_mpi_slots(options: &RunOptions) -> bool {
    matches!(options.backend, RunBackend::Orca)
}

fn push_slurm_cpu_directives(out: &mut String, options: &RunOptions, cpus: usize) {
    if slurm_uses_mpi_slots(options) {
        if options.scheduler_nodes.is_none() {
            out.push_str("#SBATCH --nodes=1\n");
        }
        out.push_str(&format!("#SBATCH --ntasks={}\n", cpus));
        out.push_str("#SBATCH --cpus-per-task=1\n");
    } else {
        out.push_str(&format!("#SBATCH --cpus-per-task={}\n", cpus));
    }
}

// A job can die before `run-worker` starts, in the prelude for example, and then
// this file is the only record of why, so `status` reads it from the work directory.
// Directive lines are not shell-quoted, so a path with spaces falls back to the
// scheduler's default location, which `status` also searches.
fn push_slurm_log_directive(out: &mut String, root: &Path, file_pattern: &str) {
    let root = root.to_string_lossy();
    if !root.chars().any(char::is_whitespace) {
        out.push_str(&format!("#SBATCH --output={}/{}\n", root, file_pattern));
    }
}

// The variable that holds what `push_slurm_cpu_directives` asked for.
fn slurm_cpu_count_variable(options: &RunOptions) -> &'static str {
    if slurm_uses_mpi_slots(options) {
        "SLURM_NTASKS"
    } else {
        "SLURM_CPUS_PER_TASK"
    }
}

pub(crate) fn omp_threads_for_backend(options: &RunOptions) -> Option<usize> {
    match options.backend {
        RunBackend::Xtb => Some(options.xtb_parallel.unwrap_or(1)),
        RunBackend::Gaussian => Some(options.gaussian_nprocshared.unwrap_or(1)),
        RunBackend::Orca => Some(1),
        _ => None,
    }
}

pub(crate) fn worker_binary(options: &RunOptions) -> Result<String> {
    if let Some(bin) = &options.scheduler_bin {
        if !bin.trim().is_empty() {
            return Ok(bin.trim().to_string());
        }
    }
    Ok(std::env::current_exe()?.to_string_lossy().to_string())
}

fn push_optional_directive(out: &mut String, prefix: &str, key: &str, value: Option<&String>) {
    if let Some(value) = value {
        if !value.trim().is_empty() {
            out.push_str(prefix);
            out.push_str(key);
            out.push_str(value.trim());
            out.push('\n');
        }
    }
}

fn validate_scheduler_token(
    flag: &str,
    value: &str,
    max_len: usize,
    allowed_punctuation: &str,
) -> Result<()> {
    if value != value.trim() {
        return Err(SayukiError::new(format!(
            "{flag} must not have leading or trailing whitespace"
        )));
    }
    if value.is_empty() {
        return Err(SayukiError::new(format!("{flag} must not be empty")));
    }
    if value.len() > max_len {
        return Err(SayukiError::new(format!(
            "{flag} must be at most {max_len} bytes"
        )));
    }
    if value.starts_with('-') {
        return Err(SayukiError::new(format!("{flag} must not start with '-'")));
    }
    if let Some(ch) = value
        .chars()
        .find(|ch| !ch.is_ascii_alphanumeric() && !allowed_punctuation.contains(*ch))
    {
        let detail = if ch.is_control() {
            "a control character".to_string()
        } else if ch.is_whitespace() {
            "whitespace".to_string()
        } else {
            format!("unsupported character {ch:?}")
        };
        return Err(SayukiError::new(format!("{flag} contains {detail}")));
    }
    Ok(())
}

fn validate_scheduler_directives(options: &RunOptions) -> Result<()> {
    // Structured scheduler fields are emitted inside `#SBATCH`/`#PBS` lines,
    // not shell-quoted arguments. Keep each value to one scheduler token so a
    // newline cannot become an executable script line and whitespace cannot
    // smuggle a second PBS/Slurm option. `scheduler_prelude` remains the
    // explicit user-controlled shell surface for sites that need custom setup.
    validate_directive_values(
        options
            .scheduler_job_name
            .as_deref()
            .unwrap_or("sayukiclus"),
        options.scheduler_queue.as_deref(),
        options.scheduler_account.as_deref(),
        options.scheduler_time.as_deref(),
        options.scheduler_mem.as_deref(),
    )
}

fn validate_directive_values(
    job_name: &str,
    queue: Option<&str>,
    account: Option<&str>,
    time: Option<&str>,
    mem: Option<&str>,
) -> Result<()> {
    validate_scheduler_token("--scheduler-job-name", job_name, 128, "._+@-")?;
    for (flag, value) in [
        ("--scheduler-queue", queue),
        ("--scheduler-account", account),
    ] {
        if let Some(value) = value.filter(|value| !value.trim().is_empty()) {
            validate_scheduler_token(flag, value, 256, "._+,:@/-")?;
        }
    }
    for (flag, value) in [("--scheduler-time", time), ("--scheduler-mem", mem)] {
        if let Some(value) = value.filter(|value| !value.trim().is_empty()) {
            validate_scheduler_token(flag, value, 64, "._+:-")?;
        }
    }
    Ok(())
}

fn array_spec(frame_indices: &[usize], throttle: Option<usize>) -> String {
    let mut sorted = frame_indices.to_vec();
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
        push_array_range(&mut parts, start, end);
        start = value;
        end = value;
    }
    push_array_range(&mut parts, start, end);
    let mut spec = parts.join(",");
    if let Some(throttle) = throttle {
        spec.push_str(&format!("%{}", throttle));
    }
    spec
}

fn push_array_range(parts: &mut Vec<String>, start: usize, end: usize) {
    if start == end {
        parts.push(start.to_string());
    } else {
        parts.push(format!("{}-{}", start, end));
    }
}

fn slurm_script(root: &Path, options: &RunOptions, frame_indices: &[usize]) -> Result<String> {
    let root = absolute_path(root)?;
    let bin = worker_binary(options)?;
    let cpus_per_task = effective_cpus_per_task(options)?;
    let array = array_spec(frame_indices, options.scheduler_array_throttle);
    let job_name = options
        .scheduler_job_name
        .clone()
        .unwrap_or_else(|| "sayukiclus".to_string());
    let mut out = String::new();
    out.push_str("#!/bin/sh\n");
    out.push_str(&format!("#SBATCH --job-name={}\n", job_name));
    out.push_str(&format!("#SBATCH --array={}\n", array));
    push_optional_directive(
        &mut out,
        "#SBATCH --partition=",
        "",
        options.scheduler_queue.as_ref(),
    );
    push_optional_directive(
        &mut out,
        "#SBATCH --account=",
        "",
        options.scheduler_account.as_ref(),
    );
    push_optional_directive(
        &mut out,
        "#SBATCH --time=",
        "",
        options.scheduler_time.as_ref(),
    );
    push_optional_directive(
        &mut out,
        "#SBATCH --mem=",
        "",
        options.scheduler_mem.as_ref(),
    );
    push_slurm_cpu_directives(&mut out, options, cpus_per_task);
    if let Some(nodes) = options.scheduler_nodes {
        out.push_str(&format!("#SBATCH --nodes={}\n", nodes));
    }
    push_slurm_log_directive(&mut out, &root, "slurm-%A_%a.out");
    out.push_str("set -eu\n");
    let prelude = options.scheduler_prelude.trim();
    if !prelude.is_empty() {
        out.push_str(prelude);
        if !prelude.ends_with('\n') {
            out.push('\n');
        }
    }
    out.push_str(&format!("ROOT={}\n", shell_quote(&root.to_string_lossy())));
    out.push_str(&format!("SAYUKICLUS_BIN={}\n", shell_quote(&bin)));
    out.push_str(&format!(
        "export SAYUKICLUS_CPUS_PER_TASK=${{{}:-{}}}\n",
        slurm_cpu_count_variable(options),
        cpus_per_task
    ));
    out.push_str("TASK_ID=${SLURM_ARRAY_TASK_ID:?SLURM_ARRAY_TASK_ID is not set}\n");
    out.push_str("FRAME_DIR=$(printf \"%s/frame_%06d\" \"$ROOT\" \"$TASK_ID\")\n");
    out.push_str("exec \"$SAYUKICLUS_BIN\" run-worker --frame-dir \"$FRAME_DIR\"\n");
    Ok(out)
}

fn slurm_pool_script(root: &Path, options: &RunOptions, frame_indices: &[usize]) -> Result<String> {
    let root = absolute_path(root)?;
    let bin = worker_binary(options)?;
    let cpus_per_worker = effective_cpus_per_task(options)?;
    let workers = pool_worker_count(options)?.min(frame_indices.len()).max(1);
    let total_cpus = workers.checked_mul(cpus_per_worker).ok_or_else(|| {
        SayukiError::new("pool CPU request overflowed; reduce jobs or scheduler CPUs")
    })?;
    let job_name = options
        .scheduler_job_name
        .clone()
        .unwrap_or_else(|| "sayukiclus".to_string());
    let mut out = String::new();
    out.push_str("#!/bin/sh\n");
    out.push_str(&format!("#SBATCH --job-name={}\n", job_name));
    push_optional_directive(
        &mut out,
        "#SBATCH --partition=",
        "",
        options.scheduler_queue.as_ref(),
    );
    push_optional_directive(
        &mut out,
        "#SBATCH --account=",
        "",
        options.scheduler_account.as_ref(),
    );
    push_optional_directive(
        &mut out,
        "#SBATCH --time=",
        "",
        options.scheduler_time.as_ref(),
    );
    push_optional_directive(
        &mut out,
        "#SBATCH --mem=",
        "",
        options.scheduler_mem.as_ref(),
    );
    push_slurm_cpu_directives(&mut out, options, total_cpus);
    if let Some(nodes) = options.scheduler_nodes {
        out.push_str(&format!("#SBATCH --nodes={}\n", nodes));
    }
    push_slurm_log_directive(&mut out, &root, "slurm-%j.out");
    out.push_str("set -eu\n");
    let prelude = options.scheduler_prelude.trim();
    if !prelude.is_empty() {
        out.push_str(prelude);
        if !prelude.ends_with('\n') {
            out.push('\n');
        }
    }
    out.push_str(&format!("ROOT={}\n", shell_quote(&root.to_string_lossy())));
    out.push_str(&format!("SAYUKICLUS_BIN={}\n", shell_quote(&bin)));
    out.push_str(&format!("export SAYUKICLUS_POOL_WORKERS={}\n", workers));
    out.push_str(&format!(
        "export SAYUKICLUS_POOL_TOTAL_CPUS=${{{}:-{}}}\n",
        slurm_cpu_count_variable(options),
        total_cpus
    ));
    out.push_str(&format!(
        "export SAYUKICLUS_CPUS_PER_TASK={}\n",
        cpus_per_worker
    ));
    out.push_str("export SAYUKICLUS_POOL_BIND=${SAYUKICLUS_POOL_BIND:-split}\n");
    out.push_str("exec \"$SAYUKICLUS_BIN\" run-pool --workdir \"$ROOT\"\n");
    Ok(out)
}

fn pbs_script(root: &Path, options: &RunOptions, frame_indices: &[usize]) -> Result<String> {
    let root = absolute_path(root)?;
    let bin = worker_binary(options)?;
    let cpus_per_task = effective_cpus_per_task(options)?;
    let array = array_spec(frame_indices, options.scheduler_array_throttle);
    let job_name = options
        .scheduler_job_name
        .clone()
        .unwrap_or_else(|| "sayukiclus".to_string());
    let mut out = String::new();
    out.push_str("#!/bin/sh\n");
    out.push_str(&format!("#PBS -N {}\n", job_name));
    out.push_str(&format!("#PBS -J {}\n", array));
    push_optional_directive(&mut out, "#PBS -q ", "", options.scheduler_queue.as_ref());
    push_optional_directive(&mut out, "#PBS -A ", "", options.scheduler_account.as_ref());
    push_optional_directive(
        &mut out,
        "#PBS -l walltime=",
        "",
        options.scheduler_time.as_ref(),
    );
    push_optional_directive(&mut out, "#PBS -l mem=", "", options.scheduler_mem.as_ref());
    out.push_str(&format!("#PBS -l ncpus={}\n", cpus_per_task));
    if let Some(nodes) = options.scheduler_nodes {
        out.push_str(&format!("#PBS -l select={}\n", nodes));
    }
    out.push_str("set -eu\n");
    let prelude = options.scheduler_prelude.trim();
    if !prelude.is_empty() {
        out.push_str(prelude);
        if !prelude.ends_with('\n') {
            out.push('\n');
        }
    }
    out.push_str(&format!("ROOT={}\n", shell_quote(&root.to_string_lossy())));
    out.push_str(&format!("SAYUKICLUS_BIN={}\n", shell_quote(&bin)));
    out.push_str(&format!(
        "export SAYUKICLUS_CPUS_PER_TASK=${{NCPUS:-{}}}\n",
        cpus_per_task
    ));
    out.push_str("TASK_ID=${PBS_ARRAY_INDEX:-${PBS_ARRAYID:-${PBS_TASKNUM:-}}}\n");
    out.push_str(
        "if test -z \"$TASK_ID\"; then echo \"PBS array index is not set\" >&2; exit 2; fi\n",
    );
    out.push_str("FRAME_DIR=$(printf \"%s/frame_%06d\" \"$ROOT\" \"$TASK_ID\")\n");
    out.push_str("exec \"$SAYUKICLUS_BIN\" run-worker --frame-dir \"$FRAME_DIR\"\n");
    Ok(out)
}

fn pbs_pool_script(root: &Path, options: &RunOptions, frame_indices: &[usize]) -> Result<String> {
    let root = absolute_path(root)?;
    let bin = worker_binary(options)?;
    let cpus_per_worker = effective_cpus_per_task(options)?;
    let workers = pool_worker_count(options)?.min(frame_indices.len()).max(1);
    let total_cpus = workers.checked_mul(cpus_per_worker).ok_or_else(|| {
        SayukiError::new("pool CPU request overflowed; reduce jobs or scheduler CPUs")
    })?;
    let job_name = options
        .scheduler_job_name
        .clone()
        .unwrap_or_else(|| "sayukiclus".to_string());
    let mut out = String::new();
    out.push_str("#!/bin/sh\n");
    out.push_str(&format!("#PBS -N {}\n", job_name));
    push_optional_directive(&mut out, "#PBS -q ", "", options.scheduler_queue.as_ref());
    push_optional_directive(&mut out, "#PBS -A ", "", options.scheduler_account.as_ref());
    push_optional_directive(
        &mut out,
        "#PBS -l walltime=",
        "",
        options.scheduler_time.as_ref(),
    );
    push_optional_directive(&mut out, "#PBS -l mem=", "", options.scheduler_mem.as_ref());
    out.push_str(&format!("#PBS -l ncpus={}\n", total_cpus));
    if let Some(nodes) = options.scheduler_nodes {
        out.push_str(&format!("#PBS -l select={}\n", nodes));
    }
    out.push_str("set -eu\n");
    let prelude = options.scheduler_prelude.trim();
    if !prelude.is_empty() {
        out.push_str(prelude);
        if !prelude.ends_with('\n') {
            out.push('\n');
        }
    }
    out.push_str(&format!("ROOT={}\n", shell_quote(&root.to_string_lossy())));
    out.push_str(&format!("SAYUKICLUS_BIN={}\n", shell_quote(&bin)));
    out.push_str(&format!("export SAYUKICLUS_POOL_WORKERS={}\n", workers));
    out.push_str(&format!(
        "export SAYUKICLUS_POOL_TOTAL_CPUS=${{NCPUS:-{}}}\n",
        total_cpus
    ));
    out.push_str(&format!(
        "export SAYUKICLUS_CPUS_PER_TASK={}\n",
        cpus_per_worker
    ));
    out.push_str("export SAYUKICLUS_POOL_BIND=${SAYUKICLUS_POOL_BIND:-split}\n");
    out.push_str("exec \"$SAYUKICLUS_BIN\" run-pool --workdir \"$ROOT\"\n");
    Ok(out)
}

pub(crate) fn render_submit_script(
    root: &Path,
    options: &RunOptions,
    frame_indices: &[usize],
) -> Result<String> {
    if frame_indices.is_empty() {
        return Err(SayukiError::new(
            "scheduler script needs at least one frame",
        ));
    }
    if matches!(options.scheduler, RunScheduler::Local) {
        return Err(SayukiError::new(
            "local scheduler does not use submit scripts",
        ));
    }
    if matches!(options.scheduler_array_throttle, Some(0)) {
        return Err(SayukiError::new(
            "--scheduler-array-throttle must be positive",
        ));
    }
    validate_scheduler_directives(options)?;
    match (options.scheduler, options.scheduler_mode) {
        (RunScheduler::Local, _) => unreachable!(),
        (RunScheduler::Slurm, RunSchedulerMode::Array) => {
            slurm_script(root, options, frame_indices)
        }
        (RunScheduler::Slurm, RunSchedulerMode::Pool) => {
            slurm_pool_script(root, options, frame_indices)
        }
        (RunScheduler::Pbs, RunSchedulerMode::Array) => pbs_script(root, options, frame_indices),
        (RunScheduler::Pbs, RunSchedulerMode::Pool) => {
            pbs_pool_script(root, options, frame_indices)
        }
    }
}

pub(crate) fn write_submit_script(
    root: &Path,
    options: &RunOptions,
    frame_indices: &[usize],
) -> Result<SchedulerScript> {
    fs::create_dir_all(root)?;
    let path = root.join(options.scheduler.script_name());
    let script = render_submit_script(root, options, frame_indices)?;
    fs::write(&path, script)?;
    let submit_command = options
        .scheduler
        .submit_program()
        .map(|program| format!("{} {}", program, shell_quote(&path.to_string_lossy())));
    Ok(SchedulerScript {
        path,
        submit_command,
        submit_program: options.scheduler.submit_program(),
    })
}

pub fn scheduler_plan_table(options: &RunOptions, plans: &[FramePlan]) -> Result<String> {
    if plans.is_empty() || matches!(options.scheduler, RunScheduler::Local) {
        return Ok(String::new());
    }
    let Some(root) = plans[0].workdir.parent() else {
        return Ok(String::new());
    };
    let frame_indices = plans.iter().map(|plan| plan.index).collect::<Vec<_>>();
    let script = render_submit_script(root, options, &frame_indices)?;
    let script_name = options.scheduler.script_name();
    let mut out = String::new();
    out.push_str(&format!(
        "Scheduler: {} {} with {} frame task(s)\n",
        options.scheduler.as_str(),
        options.scheduler_mode.as_str(),
        plans.len()
    ));
    out.push_str(&format!(
        "Submit script: {}/{}\n",
        root.display(),
        script_name
    ));
    if let Some(program) = options.scheduler.submit_program() {
        out.push_str(&format!(
            "Submit command: {} {}/{}\n",
            program,
            root.display(),
            script_name
        ));
    }
    out.push_str("Submit script preview:\n");
    out.push_str("```sh\n");
    out.push_str(&script);
    out.push_str("```\n");
    Ok(out)
}

pub(crate) fn submit_scheduler_script(script: SchedulerScript) -> Result<SchedulerSubmission> {
    let Some(program) = script.submit_program else {
        return Err(SayukiError::new("cannot infer scheduler submit program"));
    };
    let output = Command::new(program).arg(&script.path).output()?;
    let mut stdout = String::new();
    stdout.push_str(&String::from_utf8_lossy(&output.stdout));
    stdout.push_str(&String::from_utf8_lossy(&output.stderr));
    if !output.status.success() {
        return Err(SayukiError::new(format!(
            "{} failed with status {}; output: {}",
            program,
            output.status.code().unwrap_or(-1),
            stdout.trim()
        )));
    }
    Ok(SchedulerSubmission { script, stdout })
}

// A stage job runs one whole project stage on a compute node. CREST cannot be
// split into frame tasks, so it has no array script, yet running it from a login
// node takes that node's cores and dies with the SSH session. The script only sets
// resources and calls `sayukiclus go`, so the stage runs exactly as it does from a
// terminal and no chemistry enters the script. The job is recorded in the work
// directory's `scheduler.json` with mode "stage", where `status` finds it.
#[derive(Clone, Debug)]
pub struct StageJobOptions {
    pub scheduler: RunScheduler,
    pub project_dir: PathBuf,
    pub stage: String,
    pub job_name: String,
    pub queue: Option<String>,
    pub account: Option<String>,
    pub time: Option<String>,
    pub mem: Option<String>,
    pub cpus: usize,
    pub prelude: String,
    pub bin: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageJobSubmission {
    pub script: PathBuf,
    pub job_id: Option<String>,
    pub output: String,
}

pub fn render_stage_job_script(root: &Path, options: &StageJobOptions) -> Result<String> {
    if options.cpus == 0 {
        return Err(SayukiError::new("a stage job needs at least one CPU"));
    }
    validate_directive_values(
        &options.job_name,
        options.queue.as_deref(),
        options.account.as_deref(),
        options.time.as_deref(),
        options.mem.as_deref(),
    )?;
    let project = absolute_path(&options.project_dir)?;
    let bin = match options.bin.as_deref().map(str::trim) {
        Some(bin) if !bin.is_empty() => bin.to_string(),
        _ => std::env::current_exe()?.to_string_lossy().to_string(),
    };
    // Directive lines are not shell-quoted, so a path with spaces falls back to
    // the scheduler's default log location instead of splitting the directive.
    let log_dir = Some(root.to_string_lossy().to_string())
        .filter(|path| !path.chars().any(char::is_whitespace));
    let mut out = String::from("#!/bin/sh\n");
    match options.scheduler {
        RunScheduler::Local => {
            return Err(SayukiError::new("local scheduler does not use stage jobs"));
        }
        RunScheduler::Slurm => {
            out.push_str(&format!("#SBATCH --job-name={}\n", options.job_name));
            push_optional_directive(&mut out, "#SBATCH --partition=", "", options.queue.as_ref());
            push_optional_directive(&mut out, "#SBATCH --account=", "", options.account.as_ref());
            push_optional_directive(&mut out, "#SBATCH --time=", "", options.time.as_ref());
            push_optional_directive(&mut out, "#SBATCH --mem=", "", options.mem.as_ref());
            out.push_str("#SBATCH --nodes=1\n#SBATCH --ntasks=1\n");
            out.push_str(&format!("#SBATCH --cpus-per-task={}\n", options.cpus));
            if let Some(dir) = &log_dir {
                out.push_str(&format!("#SBATCH --output={}/stage-%j.out\n", dir));
            }
        }
        RunScheduler::Pbs => {
            out.push_str(&format!("#PBS -N {}\n", options.job_name));
            push_optional_directive(&mut out, "#PBS -q ", "", options.queue.as_ref());
            push_optional_directive(&mut out, "#PBS -A ", "", options.account.as_ref());
            push_optional_directive(&mut out, "#PBS -l walltime=", "", options.time.as_ref());
            push_optional_directive(&mut out, "#PBS -l mem=", "", options.mem.as_ref());
            out.push_str(&format!("#PBS -l ncpus={}\n", options.cpus));
            out.push_str("#PBS -j oe\n");
            if let Some(dir) = &log_dir {
                out.push_str(&format!("#PBS -o {}/stage.out\n", dir));
            }
        }
    }
    out.push_str("set -eu\n");
    let prelude = options.prelude.trim();
    if !prelude.is_empty() {
        out.push_str(prelude);
        out.push('\n');
    }
    out.push_str(&format!("cd {}\n", shell_quote(&project.to_string_lossy())));
    out.push_str(&format!(
        "exec {} go {}\n",
        shell_quote(&bin),
        shell_quote(&options.stage)
    ));
    Ok(out)
}

pub fn submit_stage_job(root: &Path, options: &StageJobOptions) -> Result<StageJobSubmission> {
    let script_text = render_stage_job_script(root, options)?;
    fs::create_dir_all(root)?;
    let path = root.join(options.scheduler.stage_script_name());
    fs::write(&path, script_text)?;
    let submit_command = options
        .scheduler
        .submit_program()
        .map(|program| format!("{} {}", program, shell_quote(&path.to_string_lossy())));
    let submission = submit_scheduler_script(SchedulerScript {
        path: path.clone(),
        submit_command: submit_command.clone(),
        submit_program: options.scheduler.submit_program(),
    })?;
    let job_id = parse_scheduler_job_id(options.scheduler, &submission.stdout);
    let now = super::unix_timestamp();
    write_scheduler_state(
        root,
        &SchedulerState {
            scheduler: options.scheduler.as_str().to_string(),
            mode: "stage".to_string(),
            submit_script: Some(path.clone()),
            submit_command,
            created_at: Some(now),
            submitted_at: Some(now),
            job_id: job_id.clone(),
            submit_output: Some(submission.stdout.clone()),
            ..SchedulerState::default()
        },
    )?;
    Ok(StageJobSubmission {
        script: path,
        job_id,
        output: submission.stdout,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stage_job_options(scheduler: RunScheduler) -> StageJobOptions {
        StageJobOptions {
            scheduler,
            project_dir: PathBuf::from("/data/my project"),
            stage: "crest".to_string(),
            job_name: "sayuki-crest".to_string(),
            queue: Some("cpu".to_string()),
            account: None,
            time: Some("48:00:00".to_string()),
            mem: Some("240G".to_string()),
            cpus: 24,
            prelude: "module load crest".to_string(),
            bin: Some("/opt/bin/sayukiclus".to_string()),
        }
    }

    #[test]
    fn slurm_stage_job_runs_the_stage_on_one_node() {
        let script = render_stage_job_script(
            Path::new(".sayukiclus/crest"),
            &stage_job_options(RunScheduler::Slurm),
        )
        .unwrap();
        for line in [
            "#SBATCH --partition=cpu",
            "#SBATCH --nodes=1",
            "#SBATCH --cpus-per-task=24",
            "#SBATCH --time=48:00:00",
            "#SBATCH --mem=240G",
            "#SBATCH --output=.sayukiclus/crest/stage-%j.out",
            "module load crest",
            "cd '/data/my project'",
            "exec /opt/bin/sayukiclus go crest",
        ] {
            assert!(script.lines().any(|item| item == line), "{line}\n{script}");
        }
    }

    #[test]
    fn pbs_stage_job_names_the_queue_and_log() {
        let script = render_stage_job_script(
            Path::new(".sayukiclus/crest"),
            &stage_job_options(RunScheduler::Pbs),
        )
        .unwrap();
        assert!(script.contains("#PBS -q cpu\n"));
        assert!(script.contains("#PBS -l ncpus=24\n"));
        assert!(script.contains("#PBS -o .sayukiclus/crest/stage.out\n"));
    }

    #[test]
    fn stage_jobs_refuse_directive_injection_and_unsplittable_log_paths() {
        let mut options = stage_job_options(RunScheduler::Slurm);
        options.queue = Some("cpu\nrm -rf x".to_string());
        assert!(render_stage_job_script(Path::new("work"), &options).is_err());

        let options = stage_job_options(RunScheduler::Slurm);
        let script = render_stage_job_script(Path::new("my work"), &options).unwrap();
        assert!(!script.contains("--output="));
    }

    #[test]
    fn slurm_script_uses_array_throttle_and_worker() {
        let options = RunOptions {
            scheduler: RunScheduler::Slurm,
            scheduler_array_throttle: Some(8),
            scheduler_bin: Some("sayukiclus".to_string()),
            scheduler_queue: Some("cpu".to_string()),
            scheduler_cpus_per_task: Some(4),
            ..RunOptions::default()
        };
        let script =
            render_submit_script(Path::new("work"), &options, &[1, 2, 3, 5, 8, 9]).unwrap();
        assert!(script.contains("#SBATCH --array=1-3,5,8-9%8"));
        assert!(script.contains("/work/slurm-%A_%a.out\n"), "{script}");
        assert!(script.contains("#SBATCH --partition=cpu"));
        assert!(script.contains("#SBATCH --cpus-per-task=4"));
        assert!(script.contains("run-worker --frame-dir"));
        assert!(script.contains("SLURM_ARRAY_TASK_ID"));
    }

    #[test]
    fn slurm_orca_requests_mpi_task_slots_on_one_node() {
        let options = RunOptions {
            backend: RunBackend::Orca,
            orca_pal: Some(8),
            scheduler: RunScheduler::Slurm,
            scheduler_bin: Some("sayukiclus".to_string()),
            ..RunOptions::default()
        };
        let script = render_submit_script(Path::new("work"), &options, &[1, 2]).unwrap();
        for line in [
            "#SBATCH --nodes=1",
            "#SBATCH --ntasks=8",
            "#SBATCH --cpus-per-task=1",
            "export SAYUKICLUS_CPUS_PER_TASK=${SLURM_NTASKS:-8}",
        ] {
            assert!(script.lines().any(|item| item == line), "{line}\n{script}");
        }

        let options = RunOptions {
            scheduler_nodes: Some(2),
            ..options
        };
        let script = render_submit_script(Path::new("work"), &options, &[1]).unwrap();
        assert_eq!(script.matches("#SBATCH --nodes=").count(), 1, "{script}");
        assert!(script.contains("#SBATCH --nodes=2\n"), "{script}");
    }

    #[test]
    fn slurm_orca_pool_requests_every_worker_slot() {
        let options = RunOptions {
            backend: RunBackend::Orca,
            orca_pal: Some(4),
            jobs: 3,
            scheduler: RunScheduler::Slurm,
            scheduler_mode: RunSchedulerMode::Pool,
            scheduler_bin: Some("sayukiclus".to_string()),
            ..RunOptions::default()
        };
        let script = render_submit_script(Path::new("work"), &options, &[1, 2, 3]).unwrap();
        for line in [
            "#SBATCH --ntasks=12",
            "#SBATCH --cpus-per-task=1",
            "export SAYUKICLUS_POOL_TOTAL_CPUS=${SLURM_NTASKS:-12}",
            "export SAYUKICLUS_CPUS_PER_TASK=4",
        ] {
            assert!(script.lines().any(|item| item == line), "{line}\n{script}");
        }
    }

    #[test]
    fn slurm_thread_backends_keep_every_cpu_on_one_task() {
        let options = RunOptions {
            backend: RunBackend::Gaussian,
            gaussian_nprocshared: Some(8),
            scheduler: RunScheduler::Slurm,
            scheduler_bin: Some("sayukiclus".to_string()),
            ..RunOptions::default()
        };
        let script = render_submit_script(Path::new("work"), &options, &[1]).unwrap();
        assert!(script.contains("#SBATCH --cpus-per-task=8\n"), "{script}");
        assert!(!script.contains("--ntasks"), "{script}");
        assert!(
            script.contains("SAYUKICLUS_CPUS_PER_TASK=${SLURM_CPUS_PER_TASK:-8}"),
            "{script}"
        );
    }

    #[test]
    fn pbs_script_uses_array_throttle_and_worker() {
        let options = RunOptions {
            scheduler: RunScheduler::Pbs,
            scheduler_array_throttle: Some(3),
            scheduler_bin: Some("sayukiclus".to_string()),
            scheduler_queue: Some("batch".to_string()),
            scheduler_cpus_per_task: Some(2),
            ..RunOptions::default()
        };
        let script = render_submit_script(Path::new("work"), &options, &[2, 4, 5, 6]).unwrap();
        assert!(script.contains("#PBS -J 2,4-6%3"));
        assert!(script.contains("#PBS -q batch"));
        assert!(script.contains("#PBS -l ncpus=2"));
        assert!(script.contains("run-worker --frame-dir"));
        assert!(script.contains("PBS_ARRAY_INDEX"));
    }

    #[test]
    fn slurm_pool_script_uses_one_supervisor_job() {
        let options = RunOptions {
            scheduler: RunScheduler::Slurm,
            scheduler_mode: RunSchedulerMode::Pool,
            jobs: 3,
            scheduler_bin: Some("sayukiclus".to_string()),
            scheduler_cpus_per_task: Some(4),
            ..RunOptions::default()
        };
        let script = render_submit_script(Path::new("work"), &options, &[1, 2, 3, 4]).unwrap();
        assert!(!script.contains("#SBATCH --array"));
        assert!(script.contains("#SBATCH --cpus-per-task=12"));
        assert!(script.contains("/work/slurm-%j.out\n"), "{script}");
        assert!(script.contains("SAYUKICLUS_POOL_WORKERS=3"));
        assert!(script.contains("SAYUKICLUS_CPUS_PER_TASK=4"));
        assert!(script.contains("SAYUKICLUS_POOL_BIND=${SAYUKICLUS_POOL_BIND:-split}"));
        assert!(script.contains("run-pool --workdir"));
    }

    #[test]
    fn pbs_pool_script_uses_one_supervisor_job() {
        let options = RunOptions {
            scheduler: RunScheduler::Pbs,
            scheduler_mode: RunSchedulerMode::Pool,
            jobs: 2,
            scheduler_bin: Some("sayukiclus".to_string()),
            scheduler_cpus_per_task: Some(8),
            ..RunOptions::default()
        };
        let script = render_submit_script(Path::new("work"), &options, &[1, 2, 3]).unwrap();
        assert!(!script.contains("#PBS -J"));
        assert!(script.contains("#PBS -l ncpus=16"));
        assert!(script.contains("SAYUKICLUS_POOL_WORKERS=2"));
        assert!(script.contains("SAYUKICLUS_CPUS_PER_TASK=8"));
        assert!(script.contains("SAYUKICLUS_POOL_BIND=${SAYUKICLUS_POOL_BIND:-split}"));
        assert!(script.contains("run-pool --workdir"));
    }

    #[test]
    fn scheduler_directives_reject_line_and_option_injection() {
        for (field, value) in [
            ("job name", "safe\nprintf injected"),
            ("job name", "\nprintf-injected"),
            ("queue", "cpu\r\n#PBS -o stolen"),
            ("account", "project\0other"),
            ("time", "02:00:00 --output=stolen"),
            ("memory", "-o"),
        ] {
            let mut options = RunOptions {
                scheduler: RunScheduler::Slurm,
                ..RunOptions::default()
            };
            match field {
                "job name" => options.scheduler_job_name = Some(value.to_string()),
                "queue" => options.scheduler_queue = Some(value.to_string()),
                "account" => options.scheduler_account = Some(value.to_string()),
                "time" => options.scheduler_time = Some(value.to_string()),
                "memory" => options.scheduler_mem = Some(value.to_string()),
                _ => unreachable!(),
            }
            let error = render_submit_script(Path::new("work"), &options, &[1]).unwrap_err();
            assert!(
                error.to_string().contains("--scheduler-"),
                "unexpected {field} error: {error}"
            );
        }
    }

    #[test]
    fn scheduler_directives_accept_common_site_tokens() {
        let options = RunOptions {
            scheduler: RunScheduler::Pbs,
            scheduler_job_name: Some("sayuki.opt-1".to_string()),
            scheduler_queue: Some("gpu-a100,preempt".to_string()),
            scheduler_account: Some("chemistry:project/subgroup".to_string()),
            scheduler_time: Some("2-12:30:00".to_string()),
            scheduler_mem: Some("16GiB".to_string()),
            ..RunOptions::default()
        };
        let script = render_submit_script(Path::new("work"), &options, &[1]).unwrap();
        assert!(script.contains("#PBS -N sayuki.opt-1"));
        assert!(script.contains("#PBS -q gpu-a100,preempt"));
        assert!(script.contains("#PBS -A chemistry:project/subgroup"));
        assert!(script.contains("#PBS -l walltime=2-12:30:00"));
        assert!(script.contains("#PBS -l mem=16GiB"));
    }
}
