use super::manifest::{parse_manifest, scan_status_files, FrameRun};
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
    pub fn succeeded(&self) -> usize {
        self.runs.iter().filter(|run| run.status == 0).count()
    }

    pub fn failed(&self) -> usize {
        self.runs.iter().filter(|run| run.status != 0).count()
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
    Ok(RunInspectSummary { root, runs })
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
        if failed_only && run.status == 0 {
            continue;
        }
        let status = if run.status == 0 { "ok" } else { "failed" };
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
