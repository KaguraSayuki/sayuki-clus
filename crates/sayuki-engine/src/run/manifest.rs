use regex::Regex;
use sayuki_core::Result;
use std::fs;
use std::path::{Path, PathBuf};

use super::state_json::{json_escape, json_unescape};

#[derive(Clone, Debug)]
pub struct FrameRun {
    pub index: usize,
    pub workdir: PathBuf,
    pub command: String,
    pub status: i32,
    pub result_xyz: Option<PathBuf>,
    pub reused: bool,
    pub charge: i32,
    pub multiplicity: i32,
    pub uhf: i32,
}

fn json_path(path: Option<&PathBuf>) -> String {
    path.map(|path| format!("\"{}\"", json_escape(&path.to_string_lossy())))
        .unwrap_or_else(|| "null".to_string())
}

pub(crate) fn write_frame_status(path: impl AsRef<Path>, run: &FrameRun) -> Result<()> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let out = format!(
        "{{\n  \"index\":{},\n  \"workdir\":\"{}\",\n  \"command\":\"{}\",\n  \"status\":{},\n  \"result_xyz\":{},\n  \"reused\":{},\n  \"charge\":{},\n  \"multiplicity\":{},\n  \"uhf\":{}\n}}\n",
        run.index,
        json_escape(&run.workdir.to_string_lossy()),
        json_escape(&run.command),
        run.status,
        json_path(run.result_xyz.as_ref()),
        run.reused,
        run.charge,
        run.multiplicity,
        run.uhf
    );
    fs::write(path, out)?;
    Ok(())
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
            "  {{\"index\":{},\"workdir\":\"{}\",\"command\":\"{}\",\"status\":{},\"result_xyz\":{},\"reused\":{},\"charge\":{},\"multiplicity\":{},\"uhf\":{}}}",
            run.index,
            json_escape(&run.workdir.to_string_lossy()),
            json_escape(&run.command),
            run.status,
            json_path(run.result_xyz.as_ref()),
            run.reused,
            run.charge,
            run.multiplicity,
            run.uhf
        ));
    }
    out.push_str("\n]\n");
    fs::write(path, out)?;
    Ok(())
}

fn parse_json_string(text: &str, key: &str) -> Result<Option<String>> {
    let pattern = format!(r#""{}"\s*:\s*"((?:\\.|[^"\\])*)""#, regex::escape(key));
    let re = Regex::new(&pattern)?;
    re.captures(text)
        .and_then(|caps| caps.get(1))
        .map(|matched| json_unescape(matched.as_str()))
        .transpose()
}

fn parse_json_i32(text: &str, key: &str) -> Result<Option<i32>> {
    let pattern = format!(r#""{}"\s*:\s*(-?\d+)"#, regex::escape(key));
    let re = Regex::new(&pattern)?;
    Ok(re
        .captures(text)
        .and_then(|caps| caps.get(1))
        .and_then(|matched| matched.as_str().parse::<i32>().ok()))
}

fn parse_json_usize(text: &str, key: &str) -> Result<Option<usize>> {
    let pattern = format!(r#""{}"\s*:\s*(\d+)"#, regex::escape(key));
    let re = Regex::new(&pattern)?;
    Ok(re
        .captures(text)
        .and_then(|caps| caps.get(1))
        .and_then(|matched| matched.as_str().parse::<usize>().ok()))
}

fn parse_json_bool(text: &str, key: &str) -> Result<Option<bool>> {
    let pattern = format!(r#""{}"\s*:\s*(true|false)"#, regex::escape(key));
    let re = Regex::new(&pattern)?;
    Ok(re
        .captures(text)
        .and_then(|caps| caps.get(1))
        .map(|matched| matched.as_str() == "true"))
}

pub(crate) fn parse_frame_run_json(text: &str) -> Result<Option<FrameRun>> {
    let Some(index) = parse_json_usize(text, "index")? else {
        return Ok(None);
    };
    let status = parse_json_i32(text, "status")?.unwrap_or(-1);
    let result_xyz = parse_json_string(text, "result_xyz")?.map(PathBuf::from);
    let charge = parse_json_i32(text, "charge")?.unwrap_or(0);
    let multiplicity = parse_json_i32(text, "multiplicity")?.unwrap_or(1);
    let uhf = parse_json_i32(text, "uhf")?.unwrap_or_else(|| (multiplicity - 1).max(0));
    Ok(Some(FrameRun {
        index,
        workdir: parse_json_string(text, "workdir")?
            .map(PathBuf::from)
            .unwrap_or_default(),
        command: parse_json_string(text, "command")?.unwrap_or_default(),
        status,
        result_xyz,
        reused: parse_json_bool(text, "reused")?.unwrap_or(false),
        charge,
        multiplicity,
        uhf,
    }))
}

pub(crate) fn parse_manifest(path: &Path) -> Result<Vec<FrameRun>> {
    let text = fs::read_to_string(path)?;
    let mut runs = Vec::new();
    for line in text.lines().filter(|line| line.contains("\"index\"")) {
        if let Some(run) = parse_frame_run_json(line)? {
            runs.push(run);
        }
    }
    runs.sort_by_key(|run| run.index);
    Ok(runs)
}

pub(crate) fn scan_status_files(root: &Path) -> Result<Vec<FrameRun>> {
    let mut runs = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !name.starts_with("frame_") {
            continue;
        }
        let status_path = path.join("status.json");
        if !status_path.exists() {
            continue;
        }
        let text = fs::read_to_string(&status_path)?;
        if let Some(mut run) = parse_frame_run_json(&text)? {
            if run.workdir.as_os_str().is_empty() {
                run.workdir = path;
            }
            runs.push(run);
        }
    }
    runs.sort_by_key(|run| run.index);
    Ok(runs)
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
        std::env::temp_dir().join(format!("sayuki-{label}-{}-{stamp}", std::process::id()))
    }

    #[test]
    fn parses_manifest_line_with_spin_fields() {
        let text = r#"{"index":3,"workdir":"frame_000003","command":"echo \"hi\"","status":0,"result_xyz":"result.xyz","reused":true,"charge":-1,"multiplicity":3,"uhf":2}"#;
        let run = parse_frame_run_json(text).unwrap().unwrap();
        assert_eq!(run.index, 3);
        assert_eq!(run.command, "echo \"hi\"");
        assert_eq!(run.status, 0);
        assert!(run.reused);
        assert_eq!(run.charge, -1);
        assert_eq!(run.multiplicity, 3);
        assert_eq!(run.uhf, 2);
    }

    #[test]
    fn status_and_manifest_round_trip_multiline_commands() {
        let root = unique_temp_root("run-state-json");
        fs::create_dir_all(&root).unwrap();
        let command = "module load \"chemistry\"\nexport PATH='C:\\tools'\nprintf '\\tready\\n'";
        let run = FrameRun {
            index: 7,
            workdir: root.join("frame_000007"),
            command: command.to_string(),
            status: 0,
            result_xyz: Some(root.join("frame_000007/result.xyz")),
            reused: true,
            charge: -1,
            multiplicity: 3,
            uhf: 2,
        };

        let status_path = root.join("status.json");
        write_frame_status(&status_path, &run).unwrap();
        let status_text = fs::read_to_string(&status_path).unwrap();
        assert!(status_text.contains(r#"module load \"chemistry\"\nexport"#));
        assert!(!status_text.contains("chemistry\"\nexport"));
        let parsed_status = parse_frame_run_json(&status_text).unwrap().unwrap();
        assert_eq!(parsed_status.command, command);
        assert_eq!(parsed_status.workdir, run.workdir);
        assert_eq!(parsed_status.result_xyz, run.result_xyz);
        assert_eq!(parsed_status.status, 0);

        let manifest_path = root.join("manifest.json");
        write_manifest(&manifest_path, std::slice::from_ref(&run)).unwrap();
        let manifest_text = fs::read_to_string(&manifest_path).unwrap();
        assert_eq!(
            manifest_text
                .lines()
                .filter(|line| line.contains("\"index\""))
                .count(),
            1
        );
        let parsed_manifest = parse_manifest(&manifest_path).unwrap();
        assert_eq!(parsed_manifest.len(), 1);
        assert_eq!(parsed_manifest[0].command, command);
        assert_eq!(parsed_manifest[0].workdir, run.workdir);
        assert_eq!(parsed_manifest[0].result_xyz, run.result_xyz);
        assert!(parsed_manifest[0].reused);
        let _ = fs::remove_dir_all(root);
    }
}
