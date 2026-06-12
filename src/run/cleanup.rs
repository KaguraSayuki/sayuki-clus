use super::inspect::RunInspectSummary;
use super::{CANCELLED_STATUS, LOST_STATUS, PENDING_STATUS, RUNNING_STATUS};
use crate::{Result, SayukiError};
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

// Work-directory cleanup belongs in the run layer because only the run layer
// knows which directories are generated frame sandboxes and which status codes
// represent live scheduler work. Project/stage commands may ask for cleanup,
// but they must not duplicate the safety boundary that prevents deleting an
// arbitrary path from a stale or hand-edited manifest.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RunCleanupAction {
    Remove,
    Archive,
}

impl RunCleanupAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Remove => "remove",
            Self::Archive => "archive",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum RunCleanupStatus {
    Ok,
    Failed,
    Cancelled,
    Lost,
    MissingResult,
    Pending,
    Running,
}

impl RunCleanupStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Lost => "lost",
            Self::MissingResult => "missing-result",
            Self::Pending => "pending",
            Self::Running => "running",
        }
    }

    fn parse(raw: &str) -> Result<Vec<Self>> {
        match raw.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "ok" | "done" | "success" | "succeeded" => Ok(vec![Self::Ok]),
            "failed" | "failure" | "failures" => Ok(vec![Self::Failed]),
            "cancelled" | "canceled" | "cancel" => Ok(vec![Self::Cancelled]),
            "lost" | "stale" => Ok(vec![Self::Lost]),
            "missing-result" | "missing" => Ok(vec![Self::MissingResult]),
            "pending" | "queued" => Ok(vec![Self::Pending]),
            "running" | "active" => Ok(vec![Self::Running]),
            "bad" | "abnormal" => Ok(vec![Self::Failed, Self::Cancelled, Self::Lost]),
            "all" => Ok(vec![
                Self::Ok,
                Self::Failed,
                Self::Cancelled,
                Self::Lost,
                Self::MissingResult,
                Self::Pending,
                Self::Running,
            ]),
            other => Err(SayukiError::new(format!(
                "cleanup status expects failed, cancelled, lost, missing-result, ok, pending, running, bad, or all; got {}",
                other
            ))),
        }
    }
}

#[derive(Clone, Debug)]
pub struct RunCleanupOptions {
    pub action: RunCleanupAction,
    pub statuses: BTreeSet<RunCleanupStatus>,
    pub archive_root: Option<PathBuf>,
    pub older_than: Option<Duration>,
    pub include_active: bool,
    pub force: bool,
}

#[derive(Clone, Debug)]
pub struct RunCleanupEntry {
    pub index: usize,
    pub status: RunCleanupStatus,
    pub workdir: PathBuf,
    pub target: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub struct RunCleanupReport {
    pub action: RunCleanupAction,
    pub force: bool,
    pub root: PathBuf,
    pub entries: Vec<RunCleanupEntry>,
    pub skipped_active: usize,
    pub skipped_missing_dirs: usize,
    pub skipped_newer: usize,
}

pub fn default_cleanup_statuses() -> BTreeSet<RunCleanupStatus> {
    BTreeSet::from([
        RunCleanupStatus::Failed,
        RunCleanupStatus::Cancelled,
        RunCleanupStatus::Lost,
    ])
}

pub fn parse_cleanup_status_list(raw: &str) -> Result<BTreeSet<RunCleanupStatus>> {
    let mut statuses = BTreeSet::new();
    for token in raw
        .split(|ch: char| ch == ',' || ch.is_whitespace())
        .filter(|token| !token.trim().is_empty())
    {
        for status in RunCleanupStatus::parse(token)? {
            statuses.insert(status);
        }
    }
    if statuses.is_empty() {
        return Err(SayukiError::new("--status must select at least one status"));
    }
    Ok(statuses)
}

fn status_from_run(status: i32, missing_result: bool) -> RunCleanupStatus {
    match status {
        0 if missing_result => RunCleanupStatus::MissingResult,
        0 => RunCleanupStatus::Ok,
        PENDING_STATUS => RunCleanupStatus::Pending,
        RUNNING_STATUS => RunCleanupStatus::Running,
        CANCELLED_STATUS => RunCleanupStatus::Cancelled,
        LOST_STATUS => RunCleanupStatus::Lost,
        _ => RunCleanupStatus::Failed,
    }
}

fn absolute_path(path: &Path) -> Result<PathBuf> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Ok(env::current_dir()?.join(path))
    }
}

fn frame_dir_for_run(root: &Path, index: usize, workdir: &Path) -> PathBuf {
    if workdir.as_os_str().is_empty() {
        root.join(format!("frame_{:06}", index))
    } else {
        workdir.to_path_buf()
    }
}

fn validate_frame_dir(root: &Path, index: usize, frame_dir: &Path) -> Result<()> {
    let expected_name = format!("frame_{:06}", index);
    let Some(name) = frame_dir.file_name().and_then(|name| name.to_str()) else {
        return Err(SayukiError::new(format!(
            "refusing cleanup for frame {} because its workdir has no final path component",
            index
        )));
    };
    if name != expected_name {
        return Err(SayukiError::new(format!(
            "refusing cleanup for frame {} because workdir {} is not named {}",
            index,
            frame_dir.display(),
            expected_name
        )));
    }
    if !frame_dir.starts_with(root) {
        return Err(SayukiError::new(format!(
            "refusing cleanup for frame {} because workdir {} is outside run root {}",
            index,
            frame_dir.display(),
            root.display()
        )));
    }
    Ok(())
}

fn missing_result(run: &super::FrameRun) -> bool {
    run.status == 0
        && run
            .result_xyz
            .as_ref()
            .map(|path| !path.exists())
            .unwrap_or(true)
}

fn is_active(status: RunCleanupStatus) -> bool {
    matches!(
        status,
        RunCleanupStatus::Pending | RunCleanupStatus::Running
    )
}

fn older_than(frame_dir: &Path, age: Duration) -> bool {
    fs::metadata(frame_dir)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok())
        .map(|elapsed| elapsed >= age)
        .unwrap_or(false)
}

// Cleanup intentionally does not rewrite `manifest.json` or per-frame
// `status.json`. Those files are provenance records of what happened in the
// stage. Removing or archiving a sandbox should free disk space or quarantine
// broken inputs, but it should not pretend the frame succeeded or erase the
// evidence that `status` and `retry` use to guide the next action.
pub fn cleanup_run_workdirs(
    summary: &RunInspectSummary,
    options: &RunCleanupOptions,
) -> Result<RunCleanupReport> {
    let root = absolute_path(&summary.root)?;
    if options.statuses.iter().any(|status| is_active(*status)) && !options.include_active {
        return Err(SayukiError::new(
            "cleanup of pending/running frames requires --include-active",
        ));
    }
    let archive_root = if options.action == RunCleanupAction::Archive {
        Some(absolute_path(options.archive_root.as_ref().ok_or_else(
            || SayukiError::new("archive cleanup requires an archive root"),
        )?)?)
    } else {
        None
    };

    let mut report = RunCleanupReport {
        action: options.action,
        force: options.force,
        root: root.clone(),
        entries: Vec::new(),
        skipped_active: 0,
        skipped_missing_dirs: 0,
        skipped_newer: 0,
    };

    for run in &summary.runs {
        let status = status_from_run(run.status, missing_result(run));
        if !options.statuses.contains(&status) {
            continue;
        }
        if is_active(status) && !options.include_active {
            report.skipped_active += 1;
            continue;
        }
        let frame_dir = absolute_path(&frame_dir_for_run(&summary.root, run.index, &run.workdir))?;
        validate_frame_dir(&root, run.index, &frame_dir)?;
        if !frame_dir.exists() {
            report.skipped_missing_dirs += 1;
            continue;
        }
        if let Some(age) = options.older_than {
            if !older_than(&frame_dir, age) {
                report.skipped_newer += 1;
                continue;
            }
        }
        let target = archive_root
            .as_ref()
            .map(|archive_root| archive_root.join(frame_dir.file_name().unwrap()));
        report.entries.push(RunCleanupEntry {
            index: run.index,
            status,
            workdir: frame_dir,
            target,
        });
    }

    if options.force {
        if let Some(archive_root) = archive_root.as_ref() {
            fs::create_dir_all(archive_root)?;
        }
        for entry in &report.entries {
            match options.action {
                RunCleanupAction::Remove => fs::remove_dir_all(&entry.workdir)?,
                RunCleanupAction::Archive => {
                    let target = entry
                        .target
                        .as_ref()
                        .expect("archive entries always have targets");
                    if target.exists() {
                        return Err(SayukiError::new(format!(
                            "archive target already exists: {}",
                            target.display()
                        )));
                    }
                    fs::rename(&entry.workdir, target)?;
                }
            }
        }
    }

    Ok(report)
}
