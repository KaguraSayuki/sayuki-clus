use super::backend::{diagnose_log, FailureDiagnosis, RunBackend};
use super::manifest::{parse_manifest, scan_status_files, FrameRun};
use super::{
    CANCELLED_STATUS, CANCEL_FILE_NAME, HEARTBEAT_FILE_NAME, LOST_STATUS, PENDING_STATUS,
    RUNNING_STATUS,
};
use crate::{Result, SayukiError};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub struct RunInspectSummary {
    pub root: PathBuf,
    pub runs: Vec<FrameRun>,
}

impl RunInspectSummary {
    // Older manifests may not record a frame's directory.
    pub fn frame_dir(&self, run: &FrameRun) -> PathBuf {
        if run.workdir.as_os_str().is_empty() {
            self.root.join(format!("frame_{:06}", run.index))
        } else {
            run.workdir.clone()
        }
    }

    pub fn succeeded(&self) -> usize {
        self.runs.iter().filter(|run| run.status == 0).count()
    }

    pub fn failed(&self) -> usize {
        self.runs
            .iter()
            .filter(|run| is_failed_status(run.status))
            .count()
    }

    pub fn reused(&self) -> usize {
        self.runs.iter().filter(|run| run.reused).count()
    }

    pub fn missing_results(&self) -> usize {
        self.runs
            .iter()
            .filter(|run| {
                run.status == 0
                    && run
                        .result_xyz
                        .as_ref()
                        .map(|path| !path.exists())
                        .unwrap_or(true)
            })
            .count()
    }
}

// Failed frames grouped by the reason in their logs, so a hundred frames that broke
// the same way read as one line. Still offline: this reads run.log and nothing else.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FrameFailureGroup {
    pub frames: Vec<usize>,
    pub diagnosis: Option<FailureDiagnosis>,
}

pub fn frame_failures(summary: &RunInspectSummary, backend: &RunBackend) -> Vec<FrameFailureGroup> {
    let mut groups: Vec<FrameFailureGroup> = Vec::new();
    for run in summary
        .runs
        .iter()
        .filter(|run| is_failed_status(run.status))
    {
        // Lossy, because a crash can leave bytes in a log that are not text.
        let log = fs::read(summary.frame_dir(run).join("run.log")).unwrap_or_default();
        let diagnosis = diagnose_log(backend, &String::from_utf8_lossy(&log));
        match groups.iter_mut().find(|group| group.diagnosis == diagnosis) {
            Some(group) => group.frames.push(run.index),
            None => groups.push(FrameFailureGroup {
                frames: vec![run.index],
                diagnosis,
            }),
        }
    }
    groups
}

pub fn is_failed_status(status: i32) -> bool {
    status != 0 && status != PENDING_STATUS && status != RUNNING_STATUS
}

pub fn status_label(status: i32) -> &'static str {
    match status {
        0 => "ok",
        PENDING_STATUS => "pending",
        RUNNING_STATUS => "running",
        CANCELLED_STATUS => "cancelled",
        LOST_STATUS => "lost",
        _ => "failed",
    }
}

fn resolve_inspect_root(path: &Path) -> Result<PathBuf> {
    if path.is_file()
        && path
            .file_name()
            .and_then(|name| name.to_str())
            .map(|name| name == "manifest.json")
            .unwrap_or(false)
    {
        return path
            .parent()
            .map(|parent| parent.to_path_buf())
            .ok_or_else(|| SayukiError::new("manifest.json has no parent directory"));
    }

    if path.join("manifest.json").exists() {
        return Ok(path.to_path_buf());
    }

    let mut newest: Option<(SystemTime, PathBuf)> = None;
    if path.is_dir() {
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            let child = entry.path();
            if !child.is_dir() || !child.join("manifest.json").exists() {
                continue;
            }
            let modified = entry
                .metadata()
                .and_then(|metadata| metadata.modified())
                .unwrap_or(UNIX_EPOCH);
            if newest
                .as_ref()
                .map(|(seen, _)| modified > *seen)
                .unwrap_or(true)
            {
                newest = Some((modified, child));
            }
        }
    }

    newest.map(|(_, root)| root).ok_or_else(|| {
        SayukiError::new(format!(
            "could not find manifest.json under {}",
            path.display()
        ))
    })
}

pub fn inspect_run(path: impl AsRef<Path>) -> Result<RunInspectSummary> {
    let root = resolve_inspect_root(path.as_ref())?;
    let manifest = root.join("manifest.json");
    let mut runs = if manifest.exists() {
        parse_manifest(&manifest)?
    } else {
        scan_status_files(&root)?
    };
    if runs.is_empty() {
        runs = scan_status_files(&root)?;
    }
    if runs.is_empty() {
        return Err(SayukiError::new(format!(
            "no frame status records found under {}",
            root.display()
        )));
    }
    merge_runtime_status(&root, &mut runs)?;
    Ok(RunInspectSummary { root, runs })
}

fn merge_runtime_status(root: &Path, runs: &mut [FrameRun]) -> Result<()> {
    for run in runs {
        let frame_dir = if run.workdir.as_os_str().is_empty() {
            root.join(format!("frame_{:06}", run.index))
        } else {
            run.workdir.clone()
        };
        let status_path = frame_dir.join("status.json");
        if status_path.exists() {
            let text = fs::read_to_string(&status_path)?;
            if let Some(status_run) = super::manifest::parse_frame_run_json(&text)? {
                *run = status_run;
                continue;
            }
        }
        if run.status == PENDING_STATUS {
            if frame_dir.join(CANCEL_FILE_NAME).exists() {
                run.status = CANCELLED_STATUS;
            } else {
                let heartbeat_path = frame_dir.join(HEARTBEAT_FILE_NAME);
                if heartbeat_path.exists() {
                    run.status = if super::heartbeat_is_stale(&heartbeat_path) {
                        LOST_STATUS
                    } else {
                        RUNNING_STATUS
                    };
                }
            }
        }
    }
    Ok(())
}

pub fn inspect_table(summary: &RunInspectSummary, failed_only: bool) -> String {
    let mut out = String::new();
    out.push_str(&format!("Run root: {}\n", summary.root.display()));
    out.push_str(&format!(
        "Total: {}  ok: {}  failed: {}  reused: {}  missing-result: {}\n",
        summary.runs.len(),
        summary.succeeded(),
        summary.failed(),
        summary.reused(),
        summary.missing_results()
    ));
    out.push_str("INDEX STATUS REUSED CHG MULT UHF RESULT\n");
    for run in &summary.runs {
        if failed_only && !is_failed_status(run.status) {
            continue;
        }
        let status = status_label(run.status);
        let reused = if run.reused { "yes" } else { "no" };
        let result = run
            .result_xyz
            .as_ref()
            .map(|path| path.to_string_lossy().to_string())
            .unwrap_or_else(|| "-".to_string());
        out.push_str(&format!(
            "{:>5} {:<6} {:<6} {:>3} {:>4} {:>3} {}\n",
            run.index, status, reused, run.charge, run.multiplicity, run.uhf, result
        ));
    }
    out
}
