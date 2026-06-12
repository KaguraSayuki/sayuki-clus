use super::{
    FrameRun, RunScheduler, RunSchedulerMode, CANCELLED_STATUS, LOST_STATUS, PENDING_STATUS,
    RUNNING_STATUS,
};
use crate::Result;
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

pub const SCHEDULER_STATE_FILE: &str = "scheduler.json";

// `scheduler.json` is operational state, not user-authored configuration. It
// records the relationship between a prepared run directory and a site
// scheduler submission so `status` can answer practical questions such as
// "which job owns these frame directories?" without overloading
// `manifest.json` or the per-frame `status.json` records. Keep this file
// additive and missing-field tolerant: older work roots should still inspect
// and collect correctly when this state file is absent or incomplete.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SchedulerState {
    pub scheduler: String,
    pub mode: String,
    pub submit_script: Option<PathBuf>,
    pub submit_command: Option<String>,
    pub frame_count: usize,
    pub created_at: Option<u64>,
    pub submitted_at: Option<u64>,
    pub job_id: Option<String>,
    pub submit_output: Option<String>,
    pub last_collect_at: Option<u64>,
    pub collect_summary: Option<SchedulerCollectSummary>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SchedulerCollectSummary {
    pub ok: usize,
    pub failed: usize,
    pub running: usize,
    pub pending: usize,
    pub cancelled: usize,
    pub lost: usize,
    pub missing_result: usize,
}

impl SchedulerState {
    pub(crate) fn prepared(
        scheduler: RunScheduler,
        mode: RunSchedulerMode,
        submit_script: PathBuf,
        submit_command: Option<String>,
        frame_count: usize,
        created_at: u64,
    ) -> Self {
        Self {
            scheduler: scheduler.as_str().to_string(),
            mode: mode.as_str().to_string(),
            submit_script: Some(submit_script),
            submit_command,
            frame_count,
            created_at: Some(created_at),
            ..Self::default()
        }
    }

    pub(crate) fn collect_only(
        scheduler: RunScheduler,
        mode: RunSchedulerMode,
        frame_count: usize,
    ) -> Self {
        Self {
            scheduler: scheduler.as_str().to_string(),
            mode: mode.as_str().to_string(),
            frame_count,
            ..Self::default()
        }
    }
}

pub fn scheduler_state_path(root: impl AsRef<Path>) -> PathBuf {
    root.as_ref().join(SCHEDULER_STATE_FILE)
}

pub(crate) fn write_scheduler_state(root: impl AsRef<Path>, state: &SchedulerState) -> Result<()> {
    let path = scheduler_state_path(root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, scheduler_state_json(state))?;
    Ok(())
}

pub fn read_scheduler_state(root: impl AsRef<Path>) -> Result<Option<SchedulerState>> {
    let path = scheduler_state_path(root);
    if !path.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(path)?;
    parse_scheduler_state_json(&text).map(Some)
}

pub(crate) fn parse_scheduler_job_id(scheduler: RunScheduler, output: &str) -> Option<String> {
    match scheduler {
        RunScheduler::Local => None,
        RunScheduler::Slurm => {
            let re = Regex::new(r"Submitted\s+batch\s+job\s+(\S+)").ok()?;
            re.captures(output)
                .and_then(|caps| caps.get(1))
                .map(|matched| matched.as_str().to_string())
        }
        RunScheduler::Pbs => output
            .split_whitespace()
            .find(|token| !token.trim().is_empty())
            .map(|token| token.to_string()),
    }
}

pub(crate) fn collect_summary_from_runs(runs: &[FrameRun]) -> SchedulerCollectSummary {
    let mut summary = SchedulerCollectSummary::default();
    for run in runs {
        match run.status {
            0 => {
                summary.ok += 1;
                if run
                    .result_xyz
                    .as_ref()
                    .map(|path| !path.exists())
                    .unwrap_or(true)
                {
                    summary.missing_result += 1;
                }
            }
            PENDING_STATUS => summary.pending += 1,
            RUNNING_STATUS => summary.running += 1,
            CANCELLED_STATUS => summary.cancelled += 1,
            LOST_STATUS => summary.lost += 1,
            _ => summary.failed += 1,
        }
    }
    summary
}

fn scheduler_state_json(state: &SchedulerState) -> String {
    let mut out = String::new();
    out.push_str("{\n");
    out.push_str(&format!(
        "  \"scheduler\":\"{}\",\n",
        json_escape(&state.scheduler)
    ));
    out.push_str(&format!("  \"mode\":\"{}\",\n", json_escape(&state.mode)));
    out.push_str(&format!(
        "  \"submit_script\":{},\n",
        json_option_path(state.submit_script.as_ref())
    ));
    out.push_str(&format!(
        "  \"submit_command\":{},\n",
        json_option_string(state.submit_command.as_deref())
    ));
    out.push_str(&format!("  \"frame_count\":{},\n", state.frame_count));
    out.push_str(&format!(
        "  \"created_at\":{},\n",
        json_option_u64(state.created_at)
    ));
    out.push_str(&format!(
        "  \"submitted_at\":{},\n",
        json_option_u64(state.submitted_at)
    ));
    out.push_str(&format!(
        "  \"job_id\":{},\n",
        json_option_string(state.job_id.as_deref())
    ));
    out.push_str(&format!(
        "  \"submit_output\":{},\n",
        json_option_string(state.submit_output.as_deref())
    ));
    out.push_str(&format!(
        "  \"last_collect_at\":{},\n",
        json_option_u64(state.last_collect_at)
    ));
    if let Some(summary) = &state.collect_summary {
        out.push_str(&format!("  \"collect_ok\":{},\n", summary.ok));
        out.push_str(&format!("  \"collect_failed\":{},\n", summary.failed));
        out.push_str(&format!("  \"collect_running\":{},\n", summary.running));
        out.push_str(&format!("  \"collect_pending\":{},\n", summary.pending));
        out.push_str(&format!("  \"collect_cancelled\":{},\n", summary.cancelled));
        out.push_str(&format!("  \"collect_lost\":{},\n", summary.lost));
        out.push_str(&format!(
            "  \"collect_missing_result\":{}\n",
            summary.missing_result
        ));
    } else {
        out.push_str("  \"collect_ok\":null,\n");
        out.push_str("  \"collect_failed\":null,\n");
        out.push_str("  \"collect_running\":null,\n");
        out.push_str("  \"collect_pending\":null,\n");
        out.push_str("  \"collect_cancelled\":null,\n");
        out.push_str("  \"collect_lost\":null,\n");
        out.push_str("  \"collect_missing_result\":null\n");
    }
    out.push_str("}\n");
    out
}

fn parse_scheduler_state_json(text: &str) -> Result<SchedulerState> {
    let collect_summary = parse_collect_summary(text)?;
    Ok(SchedulerState {
        scheduler: parse_json_string(text, "scheduler")?.unwrap_or_default(),
        mode: parse_json_string(text, "mode")?.unwrap_or_default(),
        submit_script: parse_json_string(text, "submit_script")?.map(PathBuf::from),
        submit_command: parse_json_string(text, "submit_command")?,
        frame_count: parse_json_usize(text, "frame_count")?.unwrap_or(0),
        created_at: parse_json_u64(text, "created_at")?,
        submitted_at: parse_json_u64(text, "submitted_at")?,
        job_id: parse_json_string(text, "job_id")?,
        submit_output: parse_json_string(text, "submit_output")?,
        last_collect_at: parse_json_u64(text, "last_collect_at")?,
        collect_summary,
    })
}

fn parse_collect_summary(text: &str) -> Result<Option<SchedulerCollectSummary>> {
    let fields = [
        parse_json_usize(text, "collect_ok")?,
        parse_json_usize(text, "collect_failed")?,
        parse_json_usize(text, "collect_running")?,
        parse_json_usize(text, "collect_pending")?,
        parse_json_usize(text, "collect_cancelled")?,
        parse_json_usize(text, "collect_lost")?,
        parse_json_usize(text, "collect_missing_result")?,
    ];
    if fields.iter().all(Option::is_none) {
        return Ok(None);
    }
    Ok(Some(SchedulerCollectSummary {
        ok: fields[0].unwrap_or(0),
        failed: fields[1].unwrap_or(0),
        running: fields[2].unwrap_or(0),
        pending: fields[3].unwrap_or(0),
        cancelled: fields[4].unwrap_or(0),
        lost: fields[5].unwrap_or(0),
        missing_result: fields[6].unwrap_or(0),
    }))
}

fn json_escape(raw: &str) -> String {
    raw.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}

fn json_unescape(raw: &str) -> String {
    let mut out = String::new();
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

fn json_option_string(raw: Option<&str>) -> String {
    raw.map(|value| format!("\"{}\"", json_escape(value)))
        .unwrap_or_else(|| "null".to_string())
}

fn json_option_path(raw: Option<&PathBuf>) -> String {
    json_option_string(raw.map(|path| path.to_string_lossy()).as_deref())
}

fn json_option_u64(raw: Option<u64>) -> String {
    raw.map(|value| value.to_string())
        .unwrap_or_else(|| "null".to_string())
}

fn parse_json_string(text: &str, key: &str) -> Result<Option<String>> {
    let pattern = format!(r#""{}"\s*:\s*"((?:\\.|[^"\\])*)""#, regex::escape(key));
    let re = Regex::new(&pattern)?;
    Ok(re
        .captures(text)
        .and_then(|caps| caps.get(1))
        .map(|matched| json_unescape(matched.as_str())))
}

fn parse_json_u64(text: &str, key: &str) -> Result<Option<u64>> {
    let pattern = format!(r#""{}"\s*:\s*(\d+)"#, regex::escape(key));
    let re = Regex::new(&pattern)?;
    Ok(re
        .captures(text)
        .and_then(|caps| caps.get(1))
        .and_then(|matched| matched.as_str().parse::<u64>().ok()))
}

fn parse_json_usize(text: &str, key: &str) -> Result<Option<usize>> {
    let pattern = format!(r#""{}"\s*:\s*(\d+)"#, regex::escape(key));
    let re = Regex::new(&pattern)?;
    Ok(re
        .captures(text)
        .and_then(|caps| caps.get(1))
        .and_then(|matched| matched.as_str().parse::<usize>().ok()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_root(label: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("sayuki-{}-{}-{}", label, std::process::id(), stamp))
    }

    #[test]
    fn parses_slurm_submit_output_job_id() {
        assert_eq!(
            parse_scheduler_job_id(RunScheduler::Slurm, "Submitted batch job 4242\n"),
            Some("4242".to_string())
        );
        assert_eq!(parse_scheduler_job_id(RunScheduler::Slurm, "queued"), None);
    }

    #[test]
    fn parses_pbs_submit_output_job_id() {
        assert_eq!(
            parse_scheduler_job_id(RunScheduler::Pbs, "\n12345.server more text\n"),
            Some("12345.server".to_string())
        );
        assert_eq!(parse_scheduler_job_id(RunScheduler::Pbs, "   \n\t"), None);
    }

    #[test]
    fn scheduler_state_round_trips_and_tolerates_missing_fields() {
        let root = unique_temp_root("scheduler-state");
        let state = SchedulerState {
            scheduler: "slurm".to_string(),
            mode: "array".to_string(),
            submit_script: Some(PathBuf::from("submit.slurm")),
            submit_command: Some("sbatch submit.slurm".to_string()),
            frame_count: 3,
            created_at: Some(100),
            submitted_at: Some(101),
            job_id: Some("4242".to_string()),
            submit_output: Some("Submitted batch job 4242\n".to_string()),
            last_collect_at: Some(120),
            collect_summary: Some(SchedulerCollectSummary {
                ok: 1,
                failed: 1,
                running: 0,
                pending: 1,
                cancelled: 0,
                lost: 0,
                missing_result: 1,
            }),
        };
        write_scheduler_state(&root, &state).unwrap();
        assert_eq!(read_scheduler_state(&root).unwrap(), Some(state));

        fs::write(scheduler_state_path(&root), "{\"scheduler\":\"pbs\"}\n").unwrap();
        let partial = read_scheduler_state(&root).unwrap().unwrap();
        assert_eq!(partial.scheduler, "pbs");
        assert_eq!(partial.frame_count, 0);
        assert!(partial.job_id.is_none());
        assert!(partial.collect_summary.is_none());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn collect_summary_splits_scheduler_frame_states() {
        let root = unique_temp_root("scheduler-summary");
        let ok_result = root.join("ok.xyz");
        fs::create_dir_all(&root).unwrap();
        fs::write(&ok_result, "1\n\nH 0 0 0\n").unwrap();
        let runs = vec![
            FrameRun {
                index: 1,
                workdir: root.join("frame_000001"),
                command: "true".to_string(),
                status: 0,
                result_xyz: Some(ok_result),
                reused: false,
                charge: 0,
                multiplicity: 1,
                uhf: 0,
            },
            FrameRun {
                index: 2,
                workdir: root.join("frame_000002"),
                command: "false".to_string(),
                status: 1,
                result_xyz: None,
                reused: false,
                charge: 0,
                multiplicity: 1,
                uhf: 0,
            },
            FrameRun {
                index: 3,
                workdir: root.join("frame_000003"),
                command: "wait".to_string(),
                status: PENDING_STATUS,
                result_xyz: None,
                reused: false,
                charge: 0,
                multiplicity: 1,
                uhf: 0,
            },
            FrameRun {
                index: 4,
                workdir: root.join("frame_000004"),
                command: "lost".to_string(),
                status: LOST_STATUS,
                result_xyz: None,
                reused: false,
                charge: 0,
                multiplicity: 1,
                uhf: 0,
            },
            FrameRun {
                index: 5,
                workdir: root.join("frame_000005"),
                command: "missing".to_string(),
                status: 0,
                result_xyz: Some(root.join("missing.xyz")),
                reused: false,
                charge: 0,
                multiplicity: 1,
                uhf: 0,
            },
        ];
        let summary = collect_summary_from_runs(&runs);
        assert_eq!(summary.ok, 2);
        assert_eq!(summary.failed, 1);
        assert_eq!(summary.pending, 1);
        assert_eq!(summary.lost, 1);
        assert_eq!(summary.missing_result, 1);
        let _ = fs::remove_dir_all(root);
    }
}
