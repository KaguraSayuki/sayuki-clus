//! Slurm and PBS for the job model (docs/v1-overhaul.zh.md, sections 7.2 and 7.3).
//!
//! A batch goes to the scheduler as two jobs. The array job's task N runs the N-th
//! calculation's `run.sh`, the file `go` runs on this machine, and writes `started`
//! and `exit_code` beside it as the local executor does; it does nothing else, so
//! chemistry, the gate, and the selection stay in the wrap-up, which reads the logs.
//! The wrap-up job takes one core, depends on the array with `afterany`, and runs
//! `sayukiclus dev wrapup <job> --batch <array job>`. When the scheduler refuses
//! the dependency there is no wrap-up job, and `status` or `go` wraps the batch up
//! once its calculations have ended. Any of the three may do it: the wrap-up holds
//! the job's lock and acts only on the batch it names, so a second one finds
//! nothing to do.
//!
//! In review mode the wrap-up stops there. In auto mode it submits the next batch
//! itself, which needs a compute node that may submit jobs; when it cannot, the
//! batch stays recorded and unsubmitted and the next `go` submits it.
//!
//! A batch has ended when every calculation wrote `exit_code`, or when its array
//! job has left the queue. Queue lookups are best effort: a missing `squeue` or
//! `qstat`, a purged job, or unfamiliar output becomes a state to show, never an
//! error. A calculation without `exit_code` was stopped by the scheduler, and the
//! wrap-up never counts it as converged (`executor::unfinished`).
//!
//! The scripts, the list of IDs, and the scheduler's output files go to
//! `.sayuki/jobs/<step>-<n>/`. Their shape follows the 0.4 scheduler scripts
//! without using those modules, which M4 retires: ORCA asks Slurm for task slots
//! because `%pal` starts `mpirun`, and PBS reads the array index from
//! `PBS_ARRAY_INDEX`. PBS has not been tried on a real server yet; the tests run
//! it against a fake PBS Pro (`fake_pbs` in tests/cli_job.rs).

use super::executor::{EXIT_CODE_FILE, SCRIPT_FILE, STARTED_FILE};
use super::site::SchedulerKind;
use super::spec::Step;
use super::state::{Submission, STATE_DIR};
use super::Job;
use sayuki_core::evidence::Program;
use sayuki_core::{Result, SayukiError};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const JOBS_DIR: &str = "jobs";
pub const IDS_FILE: &str = "ids";
pub const ARRAY_SCRIPT: &str = "array.sh";
pub const WRAPUP_SCRIPT: &str = "wrapup.sh";
pub const WRAPUP_OUTPUT: &str = "wrapup.out";

// The wrap-up reads logs and runs isostat on the step's structures: one core and a
// little memory, and an hour covers thousands of conformers.
const WRAPUP_WALLTIME: &str = "01:00:00";
const WRAPUP_MEMORY_GB: u32 = 2;

pub fn label(kind: SchedulerKind) -> &'static str {
    match kind {
        SchedulerKind::Local => "local",
        SchedulerKind::Slurm => "Slurm",
        SchedulerKind::Pbs => "PBS",
    }
}

/// The command that takes jobs: `sbatch` or `qsub`.
pub fn submit_program(kind: SchedulerKind) -> Option<&'static str> {
    match kind {
        SchedulerKind::Local => None,
        SchedulerKind::Slurm => Some("sbatch"),
        SchedulerKind::Pbs => Some("qsub"),
    }
}

/// What `[scheduler] notify` asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mail {
    Off,
    /// Mail to the user the scheduler knows.
    Default,
    To(String),
}

pub fn mail_setting(notify: Option<&str>) -> std::result::Result<Mail, String> {
    match notify.map(str::trim) {
        None | Some("") | Some("none") | Some("off") => Ok(Mail::Off),
        Some("mail") => Ok(Mail::Default),
        Some(address) if address.contains('@') && !address.chars().any(char::is_whitespace) => {
            Ok(Mail::To(address.to_string()))
        }
        Some(other) => Err(format!(
            "[scheduler] notify = {other:?}: use \"mail\", an e-mail address, or \"none\""
        )),
    }
}

/// The resources of one batch's calculations.
pub(super) struct BatchSettings<'a> {
    pub kind: SchedulerKind,
    pub step: &'a Step,
    pub cores: u32,
    pub memory_gb: u32,
    pub walltime: Option<String>,
}

// Job names reach `#SBATCH`/`#PBS` lines unquoted. PBS also wants at most 15
// characters starting with a letter.
fn job_name(kind: SchedulerKind, raw: &str) -> String {
    let mut name = raw
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
                ch
            } else {
                '_'
            }
        })
        .collect::<String>();
    if kind == SchedulerKind::Pbs {
        if !name.starts_with(|ch: char| ch.is_ascii_alphabetic()) {
            name.insert(0, 's');
        }
        name.truncate(15);
    }
    name
}

pub(super) fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// The directive lines of one scheduler job. Every job SayukiClus submits starts
/// with these: the array, the wrap-up, and `site init`'s probe and dependency jobs,
/// so the probe asks the queue for what real jobs will ask.
pub(super) struct Header<'a> {
    pub kind: SchedulerKind,
    pub name: &'a str,
    /// Tasks of an array job; 1 for a single job.
    pub tasks: usize,
    pub throttle: Option<u32>,
    pub cores: u32,
    /// ORCA: one task slot per core, because `%pal` starts `mpirun`, and Open MPI
    /// counts slots from Slurm's task count. Thread-based programs take one task
    /// with every core.
    pub mpi_slots: bool,
    pub memory_gb: u32,
    pub walltime: Option<&'a str>,
    pub queue: Option<&'a str>,
    pub account: Option<&'a str>,
    /// Where the scheduler writes the job's output: a path, or for Slurm a pattern
    /// such as `dir/array-%A_%a.out`. Directive lines are not shell-quoted, so a
    /// path with spaces is left out and the output goes where the scheduler puts it
    /// by default.
    pub output: Option<String>,
    pub mail: &'a Mail,
}

pub(super) fn header(header: &Header<'_>) -> String {
    let mut out = String::from("#!/bin/sh\n");
    let output = header
        .output
        .as_deref()
        .filter(|output| !output.chars().any(char::is_whitespace));
    match header.kind {
        SchedulerKind::Pbs => {
            out.push_str(&format!("#PBS -N {}\n", header.name));
            // PBS versions disagree on a throttle syntax, so none is written.
            if header.tasks > 1 {
                out.push_str(&format!("#PBS -J 1-{}\n", header.tasks));
            }
            out.push_str(&format!("#PBS -l ncpus={}\n", header.cores));
            out.push_str(&format!("#PBS -l mem={}gb\n", header.memory_gb));
            if let Some(walltime) = header.walltime {
                out.push_str(&format!("#PBS -l walltime={walltime}\n"));
            }
            if let Some(queue) = header.queue {
                out.push_str(&format!("#PBS -q {queue}\n"));
            }
            if let Some(account) = header.account {
                out.push_str(&format!("#PBS -A {account}\n"));
            }
            // PBS starts a job with a fresh login environment; -V carries over the
            // one that found the programs at submission, as Slurm does by default.
            out.push_str("#PBS -j oe\n#PBS -V\n");
            if let Some(output) = output {
                out.push_str(&format!("#PBS -o {output}\n"));
            }
            match header.mail {
                Mail::Off => {}
                Mail::Default => out.push_str("#PBS -m ae\n"),
                Mail::To(address) => out.push_str(&format!("#PBS -m ae\n#PBS -M {address}\n")),
            }
        }
        _ => {
            out.push_str(&format!("#SBATCH --job-name={}\n", header.name));
            if header.tasks > 1 {
                out.push_str(&format!("#SBATCH --array=1-{}", header.tasks));
                if let Some(throttle) = header.throttle {
                    out.push_str(&format!("%{throttle}"));
                }
                out.push('\n');
            }
            out.push_str("#SBATCH --nodes=1\n");
            if header.mpi_slots {
                out.push_str(&format!(
                    "#SBATCH --ntasks={}\n#SBATCH --cpus-per-task=1\n",
                    header.cores
                ));
            } else {
                out.push_str(&format!(
                    "#SBATCH --ntasks=1\n#SBATCH --cpus-per-task={}\n",
                    header.cores
                ));
            }
            out.push_str(&format!("#SBATCH --mem={}G\n", header.memory_gb));
            if let Some(walltime) = header.walltime {
                out.push_str(&format!("#SBATCH --time={walltime}\n"));
            }
            if let Some(queue) = header.queue {
                out.push_str(&format!("#SBATCH --partition={queue}\n"));
            }
            if let Some(account) = header.account {
                out.push_str(&format!("#SBATCH --account={account}\n"));
            }
            if let Some(output) = output {
                out.push_str(&format!("#SBATCH --output={output}\n"));
            }
            match header.mail {
                Mail::Off => {}
                Mail::Default => out.push_str("#SBATCH --mail-type=END,FAIL\n"),
                Mail::To(address) => out.push_str(&format!(
                    "#SBATCH --mail-type=END,FAIL\n#SBATCH --mail-user={address}\n"
                )),
            }
        }
    }
    out
}

/// The array job's script.
struct ArrayScript<'a> {
    kind: SchedulerKind,
    name: &'a str,
    tasks: usize,
    throttle: Option<u32>,
    cores: u32,
    memory_gb: u32,
    mpi_slots: bool,
    walltime: Option<&'a str>,
    queue: Option<&'a str>,
    account: Option<&'a str>,
    dir: &'a Path,
    step_dir: &'a Path,
}

fn array_script(script: &ArrayScript<'_>) -> String {
    // A Slurm array names each task's output; PBS keeps its own names for arrays.
    let output = (script.kind != SchedulerKind::Pbs).then(|| {
        let pattern = if script.tasks > 1 { "%A_%a" } else { "%j" };
        format!("{}/array-{pattern}.out", script.dir.display())
    });
    let mut out = header(&Header {
        kind: script.kind,
        name: script.name,
        tasks: script.tasks,
        throttle: script.throttle,
        cores: script.cores,
        mpi_slots: script.mpi_slots,
        memory_gb: script.memory_gb,
        walltime: script.walltime,
        queue: script.queue,
        account: script.account,
        output,
        mail: &Mail::Off,
    });
    out.push_str(match script.kind {
        SchedulerKind::Pbs => "TASK_ID=${PBS_ARRAY_INDEX:-${PBS_ARRAYID:-1}}\n",
        _ => "TASK_ID=${SLURM_ARRAY_TASK_ID:-1}\n",
    });
    // The task runs on a compute node, perhaps hours after `go`, from files on
    // shared storage. It reads the list of IDs and runs `run.sh` only while each
    // file and directory it uses is the submitting user's and no other user may
    // change it, which `hand_over` made true at submission; anything else stops
    // the task before it runs a line, and the wrap-up fails that calculation.
    // `find -prune -user -perm` is POSIX, so this needs nothing on the node.
    out.push_str(
        "me=$(id -u)\nmine() { [ -n \"$(find \"$1\" -prune -user \"$me\" ! -perm -020 ! -perm -002 2>/dev/null)\" ]; }\n",
    );
    let ids = quote(&script.dir.join(IDS_FILE).to_string_lossy());
    out.push_str(&format!(
        "mine {ids} || {{ echo \"refusing {IDS_FILE}: it is not yours, or other users may change it\" >&2; exit 2; }}\n"
    ));
    out.push_str(&format!("ID=$(sed -n \"${{TASK_ID}}p\" {ids})\n"));
    out.push_str(
        "case \"$ID\" in \"\"|*[!a-z0-9]*) echo \"no calculation for task $TASK_ID\" >&2; exit 2 ;; esac\n",
    );
    out.push_str(&format!(
        "cd {}/\"$ID\" || exit 1\n",
        quote(&script.step_dir.to_string_lossy())
    ));
    out.push_str(&format!(
        "for f in .. . {SCRIPT_FILE}; do mine \"$f\" || {{ echo \"refusing $PWD/$f: it is not yours, or other users may change it\" >&2; exit 2; }}; done\n"
    ));
    out.push_str(&format!(
        ": > {STARTED_FILE}\nsh {SCRIPT_FILE}\necho $? > {EXIT_CODE_FILE}\n"
    ));
    out
}

// What a scheduler job reads or runs must stay as `go` wrote it until the job
// runs, on storage other users may share. Each such file and directory must be
// the submitting user's, not a link, and writable by no one else; SayukiClus
// takes group and other write permission away from its own files here, and
// refuses anything another user owns. The array task checks the same again before
// it reads or runs anything (`array_script`). The job directory itself is the
// user's to share: the checks hold at the files themselves.
#[cfg(unix)]
fn hand_over(path: &Path, owner: u32) -> Result<()> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Err(SayukiError::new(format!(
            "{} is a link; SayukiClus hands the scheduler only files it made",
            path.display()
        )));
    }
    if meta.uid() != owner {
        return Err(SayukiError::new(format!(
            "{} belongs to another user; a scheduler job runs only files of the user who submits it",
            path.display()
        )));
    }
    if meta.mode() & 0o022 != 0 {
        fs::set_permissions(path, fs::Permissions::from_mode(meta.mode() & 0o7755))?;
        let mode = fs::symlink_metadata(path)?.mode();
        if mode & 0o022 != 0 {
            return Err(SayukiError::new(format!(
                "{} stays writable by other users (mode {:04o}) on this file system, so a scheduler job could run what someone else wrote there; run the job from a directory on storage with Unix permissions",
                path.display(),
                mode & 0o7777
            )));
        }
    }
    Ok(())
}

#[cfg(unix)]
fn owner_of(path: &Path) -> Result<u32> {
    use std::os::unix::fs::MetadataExt;
    Ok(fs::symlink_metadata(path)?.uid())
}

#[cfg(not(unix))]
fn hand_over(_path: &Path, _owner: u32) -> Result<()> {
    Ok(())
}

#[cfg(not(unix))]
fn owner_of(_path: &Path) -> Result<u32> {
    Ok(0)
}

/// The wrap-up job's script.
struct WrapupScript<'a> {
    kind: SchedulerKind,
    name: &'a str,
    queue: Option<&'a str>,
    account: Option<&'a str>,
    mail: &'a Mail,
    dir: &'a Path,
    job_dir: &'a Path,
    bin: &'a Path,
    array_job: &'a str,
    /// `SAYUKICLUS_HOME` and `SAYUKICLUS_SITE` as set at submission, so the
    /// wrap-up reads the same site settings.
    env: &'a [(&'static str, String)],
}

/// The resources of a wrap-up job, which `site init` also asks for to learn
/// whether the queue takes it.
pub(super) fn wrapup_header<'a>(
    kind: SchedulerKind,
    name: &'a str,
    queue: Option<&'a str>,
    account: Option<&'a str>,
    output: &Path,
    mail: &'a Mail,
) -> Header<'a> {
    Header {
        kind,
        name,
        tasks: 1,
        throttle: None,
        cores: 1,
        mpi_slots: false,
        memory_gb: WRAPUP_MEMORY_GB,
        walltime: Some(WRAPUP_WALLTIME),
        queue,
        account,
        output: Some(output.display().to_string()),
        mail,
    }
}

fn wrapup_script(script: &WrapupScript<'_>) -> String {
    let mut out = header(&wrapup_header(
        script.kind,
        script.name,
        script.queue,
        script.account,
        &script.dir.join(WRAPUP_OUTPUT),
        script.mail,
    ));
    for (name, value) in script.env {
        out.push_str(&format!("export {name}={}\n", quote(value)));
    }
    out.push_str(&format!(
        "exec {} dev wrapup {} --batch {}\n",
        quote(&script.bin.to_string_lossy()),
        quote(&script.job_dir.to_string_lossy()),
        quote(script.array_job)
    ));
    out
}

fn first_line(text: &str) -> Option<&str> {
    text.lines().map(str::trim).find(|line| !line.is_empty())
}

// `sbatch --parsable` prints `ID` or `ID;cluster`; without it, `Submitted batch job
// ID`. `qsub` prints the whole ID, such as `123.server` or `123[].server`, which is
// what later PBS commands take.
fn parse_job_id(kind: SchedulerKind, stdout: &str) -> Option<String> {
    let line = first_line(stdout)?;
    let id = match kind {
        SchedulerKind::Pbs => line,
        _ => line
            .strip_prefix("Submitted batch job")
            .unwrap_or(line)
            .trim()
            .split(';')
            .next()?
            .trim(),
    };
    (!id.is_empty()).then(|| id.to_string())
}

pub(super) fn submit_script(
    kind: SchedulerKind,
    dir: &Path,
    script: &str,
    after: Option<&str>,
) -> std::result::Result<String, String> {
    let program = submit_program(kind).ok_or("this site runs jobs on this machine")?;
    let mut command = Command::new(program);
    match kind {
        SchedulerKind::Pbs => {
            if let Some(after) = after {
                command.arg("-W").arg(format!("depend=afterany:{after}"));
            }
        }
        _ => {
            command.arg("--parsable");
            if let Some(after) = after {
                command.arg(format!("--dependency=afterany:{after}"));
            }
        }
    }
    let output = command
        .arg(script)
        .current_dir(dir)
        .output()
        .map_err(|error| format!("could not start {program}: {error}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "{program} said: {}",
            first_line(&stderr)
                .or_else(|| first_line(&stdout))
                .unwrap_or("nothing")
        ));
    }
    parse_job_id(kind, &stdout)
        .ok_or_else(|| format!("{program} printed no job ID: {:?}", stdout.trim()))
}

fn next_dir(jobs: &Path, step: &str) -> PathBuf {
    (1..)
        .map(|number| jobs.join(format!("{step}-{number}")))
        .find(|dir| !dir.exists())
        .expect("a free directory name")
}

/// Submits the array job of a batch's prepared calculations, and returns its
/// record, without a wrap-up job yet. The caller saves it in the state before it
/// asks for the wrap-up job (`submit_wrapup`): once the array is in the queue, a
/// `go` that finds the batch unsubmitted would clear the directories its tasks run
/// in and submit it again, so nothing that can fail comes between the two.
pub(super) fn submit_array(
    job: &Job,
    settings: &BatchSettings<'_>,
    pending: &[(String, PathBuf)],
) -> Result<Submission> {
    let kind = settings.kind;
    let step = &settings.step.name;
    let site = job.site.scheduler();
    let job_dir = fs::canonicalize(&job.dir)?;
    let state_dir = job_dir.join(STATE_DIR);
    let jobs_dir = state_dir.join(JOBS_DIR);
    let dir = next_dir(&jobs_dir, step);
    fs::create_dir_all(&dir)?;
    let ids = pending
        .iter()
        .map(|(id, _)| id.as_str())
        .collect::<Vec<_>>();
    fs::write(dir.join(IDS_FILE), format!("{}\n", ids.join("\n")))?;
    let name = job_name(kind, &format!("{}-{step}", job.name));
    let step_dir = state_dir.join(step);
    fs::write(
        dir.join(ARRAY_SCRIPT),
        array_script(&ArrayScript {
            kind,
            name: &name,
            tasks: ids.len(),
            throttle: site.max_queued_jobs,
            cores: settings.cores,
            memory_gb: settings.memory_gb,
            mpi_slots: settings.step.program == Program::Orca,
            walltime: settings.walltime.as_deref(),
            queue: site.queue.as_deref(),
            account: site.account.as_deref(),
            dir: &dir,
            step_dir: &step_dir,
        }),
    )?;
    let owner = owner_of(&dir.join(IDS_FILE))?;
    let mut handed = vec![
        state_dir.clone(),
        jobs_dir,
        dir.clone(),
        dir.join(IDS_FILE),
        dir.join(ARRAY_SCRIPT),
        step_dir,
    ];
    for (_, workdir) in pending {
        handed.push(workdir.clone());
        handed.push(workdir.join(SCRIPT_FILE));
    }
    for path in &handed {
        hand_over(path, owner)
            .map_err(|error| SayukiError::new(format!("step {step} was not submitted: {error}")))?;
    }
    let array_job = submit_script(kind, &dir, ARRAY_SCRIPT, None)
        .map_err(|error| SayukiError::new(format!("could not submit step {step}: {error}")))?;
    Ok(Submission {
        scheduler: kind,
        array_job,
        wrapup_job: None,
        dir: dir
            .strip_prefix(&job_dir)
            .unwrap_or(&dir)
            .to_string_lossy()
            .into_owned(),
    })
}

/// Submits the wrap-up job of a batch whose array `submission` names, records it
/// there, and returns the line that tells a person what happened. A wrap-up job
/// that cannot be written or submitted leaves the wrap-up to `status` or `go`,
/// which is said, not an error: the array is in the queue either way.
pub(super) fn submit_wrapup(
    job: &Job,
    settings: &BatchSettings<'_>,
    submission: &mut Submission,
    count: usize,
) -> String {
    let kind = settings.kind;
    let step = &settings.step.name;
    let wrapup = write_wrapup(job, settings, submission)
        .and_then(|dir| submit_script(kind, &dir, WRAPUP_SCRIPT, Some(&submission.array_job)));
    let label = label(kind);
    let array_job = &submission.array_job;
    let count = format!("{count} calculation{}", if count == 1 { "" } else { "s" });
    let line = match &wrapup {
        Ok(wrapup_job) => format!(
            "Submitted step {step}: {count} as {label} job {array_job}, and wrap-up job {wrapup_job} after it. `sayukiclus status` follows them."
        ),
        Err(error) => format!(
            "Submitted step {step}: {count} as {label} job {array_job}. The scheduler took no wrap-up job that waits for it ({error}), so `sayukiclus status` or `go` wraps the step up once the calculations end."
        ),
    };
    submission.wrapup_job = wrapup.ok();
    line
}

// Writes the wrap-up job's script beside the array's and returns their directory.
fn write_wrapup(
    job: &Job,
    settings: &BatchSettings<'_>,
    submission: &Submission,
) -> std::result::Result<PathBuf, String> {
    let kind = settings.kind;
    let step = &settings.step.name;
    let site = job.site.scheduler();
    let mail = mail_setting(site.notify.as_deref())?;
    let job_dir = fs::canonicalize(&job.dir).map_err(|error| error.to_string())?;
    let dir = job_dir.join(&submission.dir);
    let bin = std::env::current_exe()
        .and_then(fs::canonicalize)
        .map_err(|error| format!("cannot find this sayukiclus: {error}"))?;
    let env = ["SAYUKICLUS_HOME", "SAYUKICLUS_SITE"]
        .into_iter()
        .filter_map(|name| Some((name, std::env::var(name).ok()?)))
        .collect::<Vec<_>>();
    let path = dir.join(WRAPUP_SCRIPT);
    fs::write(
        &path,
        wrapup_script(&WrapupScript {
            kind,
            name: &job_name(kind, &format!("{}-{step}-wrapup", job.name)),
            queue: site.queue.as_deref(),
            account: site.account.as_deref(),
            mail: &mail,
            dir: &dir,
            job_dir: &job_dir,
            bin: &bin,
            array_job: &submission.array_job,
            env: &env,
        }),
    )
    .map_err(|error| error.to_string())?;
    let owner = owner_of(&dir.join(IDS_FILE)).map_err(|error| error.to_string())?;
    hand_over(&path, owner).map_err(|error| error.to_string())?;
    Ok(dir)
}

/// Where a scheduler job is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Queue {
    /// In the queue, with the scheduler's word for its state.
    Waiting(String),
    /// No longer in the queue, or ended.
    Gone,
    /// The queue could not be read here, and why.
    Unknown(String),
}

// The Slurm states of a job that has ended; any other state is still in the queue.
const SLURM_ENDED: &[&str] = &[
    "COMPLETED",
    "CANCELLED",
    "FAILED",
    "TIMEOUT",
    "NODE_FAIL",
    "PREEMPTED",
    "BOOT_FAIL",
    "DEADLINE",
    "OUT_OF_MEMORY",
];

// `squeue -h -o %T` prints one state per line, one line per array task still known.
fn slurm_queue(stdout: &str) -> Queue {
    let states = stdout
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .filter(|state| !SLURM_ENDED.iter().any(|ended| state.starts_with(ended)))
        .collect::<Vec<_>>();
    match states.as_slice() {
        [] => Queue::Gone,
        _ if states.contains(&"RUNNING") => Queue::Waiting("RUNNING".to_string()),
        [first, ..] => Queue::Waiting(first.to_string()),
    }
}

// `qstat <id>` prints a header and `Job id  Name  User  Time Use  S  Queue`; the
// state letter is the fifth column, and F (finished) appears only with -x.
fn pbs_queue(stdout: &str, id: &str) -> Queue {
    let short = id.split('.').next().unwrap_or(id);
    let state = stdout.lines().find_map(|line| {
        let fields = line.split_whitespace().collect::<Vec<_>>();
        (fields.first()?.starts_with(short) && fields.len() >= 5).then(|| fields[4].to_string())
    });
    match state.as_deref() {
        Some("F") => Queue::Gone,
        Some("Q") => Queue::Waiting("queued".to_string()),
        Some("R" | "B") => Queue::Waiting("running".to_string()),
        Some("H") => Queue::Waiting("held".to_string()),
        Some(other) => Queue::Waiting(other.to_string()),
        None => Queue::Waiting("in the queue".to_string()),
    }
}

/// Looks a job up in the queue, best effort.
pub fn queue_state(kind: SchedulerKind, id: &str) -> Queue {
    let (program, args) = match kind {
        SchedulerKind::Local => return Queue::Gone,
        SchedulerKind::Slurm => ("squeue", vec!["-h", "-j", id, "-o", "%T"]),
        SchedulerKind::Pbs => ("qstat", vec![id]),
    };
    let output = match Command::new(program).args(&args).output() {
        Ok(output) => output,
        Err(error) => return Queue::Unknown(format!("{program} could not start: {error}")),
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if output.status.success() {
        return match kind {
            SchedulerKind::Pbs => pbs_queue(&stdout, id),
            _ => slurm_queue(&stdout),
        };
    }
    // A job the scheduler has forgotten: Slurm's "Invalid job id specified", PBS's
    // "Unknown Job Id" or "Job has finished".
    let lower = stderr.to_ascii_lowercase();
    if lower.contains("invalid job id")
        || lower.contains("unknown job id")
        || lower.contains("has finished")
    {
        return Queue::Gone;
    }
    Queue::Unknown(format!(
        "{program} said: {}",
        first_line(&stderr).unwrap_or("nothing")
    ))
}

/// Cancels jobs, best effort per job: one the scheduler has already forgotten
/// counts as cancelled. Returns an error with the scheduler's words when it refuses.
pub(super) fn cancel(kind: SchedulerKind, ids: &[&str]) -> Result<()> {
    let program = match kind {
        SchedulerKind::Local => return Ok(()),
        SchedulerKind::Slurm => "scancel",
        SchedulerKind::Pbs => "qdel",
    };
    for id in ids {
        let output = Command::new(program)
            .arg(id)
            .output()
            .map_err(|error| SayukiError::new(format!("{program} could not start: {error}")))?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        let lower = stderr.to_ascii_lowercase();
        let gone = lower.contains("invalid job id")
            || lower.contains("unknown job id")
            || lower.contains("has finished")
            || lower.contains("already completing or completed");
        if !output.status.success() && !gone {
            return Err(SayukiError::new(format!(
                "{program} {id} failed: {}",
                first_line(&stderr).unwrap_or("no message")
            )));
        }
    }
    Ok(())
}

/// Whether a submitted batch has ended: `Ok` when it has, else the line that says
/// why it has not, or why that cannot be told here.
pub(super) fn check_ended<'a>(
    step: &str,
    workdirs: impl Iterator<Item = &'a Path>,
    submission: &Submission,
) -> std::result::Result<(), String> {
    let (mut finished, mut total) = (0usize, 0usize);
    for workdir in workdirs {
        total += 1;
        if workdir.join(EXIT_CODE_FILE).exists() {
            finished += 1;
        }
    }
    if finished == total {
        return Ok(());
    }
    let label = label(submission.scheduler);
    let id = &submission.array_job;
    match queue_state(submission.scheduler, id) {
        Queue::Gone => Ok(()),
        Queue::Waiting(state) => Err(format!(
            "Step {step} is still running: {label} job {id} is {state}; {finished} of {total} calculations finished."
        )),
        Queue::Unknown(why) => Err(format!(
            "Step {step} may still be running: {finished} of {total} calculations finished, and {label} job {id} cannot be looked up here ({why})."
        )),
    }
}

/// Puts the wrap-up's one-line summary into the wrap-up job's name, which Slurm's
/// end-of-job mail carries in its subject (section 7.2). Best effort: only under
/// Slurm, only when the site asks for mail, and a failure changes nothing else.
/// PBS mail keeps the name the job was submitted with.
pub(super) fn notify(job: &Job, summary: &str) {
    let site = job.site.scheduler();
    if site.kind != Some(SchedulerKind::Slurm)
        || matches!(mail_setting(site.notify.as_deref()), Ok(Mail::Off) | Err(_))
    {
        return;
    }
    let Ok(id) = std::env::var("SLURM_JOB_ID") else {
        return;
    };
    let _ = Command::new("scontrol")
        .arg("update")
        .arg(format!("JobId={id}"))
        .arg(format!("JobName={summary}"))
        .output();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn array(kind: SchedulerKind, tasks: usize, mpi_slots: bool) -> String {
        array_script(&ArrayScript {
            kind,
            name: &job_name(kind, "tm-int-dft"),
            tasks,
            throttle: Some(8),
            cores: 16,
            memory_gb: 32,
            mpi_slots,
            walltime: Some("24:00:00"),
            queue: Some("chem"),
            account: None,
            dir: Path::new("/work/tm-int/.sayuki/jobs/dft-1"),
            step_dir: Path::new("/work/tm-int/.sayuki/dft"),
        })
    }

    #[test]
    fn slurm_arrays_run_each_calculation_and_record_its_end() {
        let script = array(SchedulerKind::Slurm, 40, false);
        assert!(script.starts_with("#!/bin/sh\n#SBATCH --job-name=tm-int-dft\n#SBATCH --array=1-40%8\n#SBATCH --nodes=1\n#SBATCH --ntasks=1\n#SBATCH --cpus-per-task=16\n#SBATCH --mem=32G\n#SBATCH --time=24:00:00\n#SBATCH --partition=chem\n#SBATCH --output=/work/tm-int/.sayuki/jobs/dft-1/array-%A_%a.out\n"), "{script}");
        assert!(script.ends_with("TASK_ID=${SLURM_ARRAY_TASK_ID:-1}\nme=$(id -u)\nmine() { [ -n \"$(find \"$1\" -prune -user \"$me\" ! -perm -020 ! -perm -002 2>/dev/null)\" ]; }\nmine '/work/tm-int/.sayuki/jobs/dft-1/ids' || { echo \"refusing ids: it is not yours, or other users may change it\" >&2; exit 2; }\nID=$(sed -n \"${TASK_ID}p\" '/work/tm-int/.sayuki/jobs/dft-1/ids')\ncase \"$ID\" in \"\"|*[!a-z0-9]*) echo \"no calculation for task $TASK_ID\" >&2; exit 2 ;; esac\ncd '/work/tm-int/.sayuki/dft'/\"$ID\" || exit 1\nfor f in .. . run.sh; do mine \"$f\" || { echo \"refusing $PWD/$f: it is not yours, or other users may change it\" >&2; exit 2; }; done\n: > started\nsh run.sh\necho $? > exit_code\n"), "{script}");
        let orca = array(SchedulerKind::Slurm, 1, true);
        assert!(orca.contains("#SBATCH --ntasks=16\n#SBATCH --cpus-per-task=1\n"));
        assert!(!orca.contains("--array"));
        assert!(orca.contains("array-%j.out"));
    }

    #[test]
    fn pbs_arrays_read_their_index_and_keep_the_environment() {
        let script = array(SchedulerKind::Pbs, 3, false);
        assert!(script.starts_with("#!/bin/sh\n#PBS -N tm-int-dft\n#PBS -J 1-3\n#PBS -l ncpus=16\n#PBS -l mem=32gb\n#PBS -l walltime=24:00:00\n#PBS -q chem\n#PBS -j oe\n#PBS -V\nTASK_ID=${PBS_ARRAY_INDEX:-${PBS_ARRAYID:-1}}\n"), "{script}");
        assert_eq!(
            job_name(SchedulerKind::Pbs, "2-dopamine-dft-wrapup"),
            "s2-dopamine-dft"
        );
        assert_eq!(job_name(SchedulerKind::Slurm, "my job/dft"), "my_job_dft");
    }

    #[test]
    fn wrap_up_jobs_ask_for_mail_and_name_the_batch() {
        let env = [("SAYUKICLUS_HOME", "/home/u/.sayukiclus".to_string())];
        let mail = Mail::To("someone@example.org".to_string());
        let script = wrapup_script(&WrapupScript {
            kind: SchedulerKind::Slurm,
            name: "tm-int-dft-wrapup",
            queue: Some("chem"),
            account: Some("grp"),
            mail: &mail,
            dir: Path::new("/work/tm-int/.sayuki/jobs/dft-1"),
            job_dir: Path::new("/work/tm-int"),
            bin: Path::new("/home/u/bin/sayukiclus"),
            array_job: "4242",
            env: &env,
        });
        assert_eq!(
            script,
            "#!/bin/sh\n#SBATCH --job-name=tm-int-dft-wrapup\n#SBATCH --nodes=1\n#SBATCH --ntasks=1\n#SBATCH --cpus-per-task=1\n#SBATCH --mem=2G\n#SBATCH --time=01:00:00\n#SBATCH --partition=chem\n#SBATCH --account=grp\n#SBATCH --output=/work/tm-int/.sayuki/jobs/dft-1/wrapup.out\n#SBATCH --mail-type=END,FAIL\n#SBATCH --mail-user=someone@example.org\nexport SAYUKICLUS_HOME='/home/u/.sayukiclus'\nexec '/home/u/bin/sayukiclus' dev wrapup '/work/tm-int' --batch '4242'\n"
        );
        assert_eq!(mail_setting(Some("mail")), Ok(Mail::Default));
        assert_eq!(mail_setting(None), Ok(Mail::Off));
        assert!(mail_setting(Some("yes")).is_err());
    }

    #[test]
    fn job_ids_and_queue_states_are_read_from_scheduler_output() {
        assert_eq!(
            parse_job_id(SchedulerKind::Slurm, "4242\n").as_deref(),
            Some("4242")
        );
        assert_eq!(
            parse_job_id(SchedulerKind::Slurm, "4242;cluster\n").as_deref(),
            Some("4242")
        );
        assert_eq!(
            parse_job_id(SchedulerKind::Slurm, "Submitted batch job 4242\n").as_deref(),
            Some("4242")
        );
        assert_eq!(
            parse_job_id(SchedulerKind::Pbs, "1234[].pbs01\n").as_deref(),
            Some("1234[].pbs01")
        );
        assert_eq!(parse_job_id(SchedulerKind::Slurm, "\n"), None);

        assert_eq!(
            slurm_queue("PENDING\nRUNNING\n"),
            Queue::Waiting("RUNNING".to_string())
        );
        assert_eq!(
            slurm_queue("PENDING\n"),
            Queue::Waiting("PENDING".to_string())
        );
        assert_eq!(slurm_queue("COMPLETED\nCANCELLED by 1000\n"), Queue::Gone);
        assert_eq!(slurm_queue(""), Queue::Gone);
        let qstat = "Job id            Name             User              Time Use S Queue\n----------------  ---------------- ----------------  -------- - -----\n1234[].pbs01      tm-int-dft       user                     0 B workq\n";
        assert_eq!(
            pbs_queue(qstat, "1234[].pbs01"),
            Queue::Waiting("running".to_string())
        );
    }
}
