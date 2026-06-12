use crate::cli::parse::{
    parse_generate_stage_command, parse_workflow_source, GenerateStageKind, WorkflowSource,
};
use sayuki_clus::config::SayukiConfig;
use sayuki_clus::coordinates::read_coordinate_frames;
use sayuki_clus::generate::GentorOptions;
use sayuki_clus::project::load_project;
use sayuki_clus::run::RunOptions;
use sayuki_clus::sample::SampleOptions;
use sayuki_clus::{Result, SayukiError};
use std::env;
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};

// Config input resolution is deliberately a CLI concern. Library planners and
// executors stay deterministic: they consume concrete paths and never ask
// questions. The interactive layer exists only for config-first user entry
// points, where a new project commonly contains a modelling-program file but
// has not yet had `[sample].input` or `[run].input` edited by hand.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum InitialInputSection {
    Run,
    Sample,
    Gentor,
}

impl InitialInputSection {
    fn section(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Sample => "sample",
            Self::Gentor => "gentor",
        }
    }

    fn default_input(self) -> &'static str {
        match self {
            Self::Run => "traj.xyz",
            Self::Sample | Self::Gentor => "input.xyz",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Run => "run input",
            Self::Sample => "sample input",
            Self::Gentor => "gentor input",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct InputCandidate {
    display_path: PathBuf,
    config_value: String,
    format: String,
    frame_count: usize,
    atom_count: usize,
}

pub(crate) fn resolve_initial_input(
    config_path: Option<&Path>,
    section: InitialInputSection,
    input_path: &mut PathBuf,
    cli_input_override: bool,
) -> Result<()> {
    if cli_input_override {
        return Ok(());
    }
    let Some(config_path) = config_path else {
        return Ok(());
    };
    if input_path.exists() {
        return Ok(());
    }

    let config = SayukiConfig::load(config_path)?;
    let configured = config.get_string_value(section.section(), &["input", "input_path"])?;
    if let Some(raw) = configured.as_deref() {
        let trimmed = raw.trim();
        if !trimmed.is_empty() && trimmed != section.default_input() {
            return Err(SayukiError::new(format!(
                "configured [{}].input was not found: {}; edit {} or pass --input",
                section.section(),
                input_path.display(),
                config_path.display()
            )));
        }
    }

    let candidates = discover_coordinate_candidates(config_path)?;
    if candidates.is_empty() {
        return Err(SayukiError::new(format!(
            "{} is not configured and default {} was not found; place a .xyz, .gjf, or .inp coordinate file next to {} or set [{}].input",
            section.label(),
            input_path.display(),
            config_path.display(),
            section.section()
        )));
    }

    let selected = if io::stdin().is_terminal() && io::stdout().is_terminal() {
        prompt_for_candidate(section, config_path, &candidates)?
    } else {
        return Err(non_interactive_candidate_error(
            section,
            config_path,
            input_path,
            &candidates,
        ));
    };

    write_config_string(
        config_path,
        section.section(),
        &["input", "input_path"],
        "input",
        &selected.config_value,
    )?;
    maybe_update_project_default_input(&selected.config_value)?;
    *input_path = PathBuf::from(&selected.config_value);
    Ok(())
}

pub(crate) fn resolve_project_initial_input(project_path: &Path) -> Result<()> {
    if !project_path.exists() {
        return Ok(());
    }
    let project = load_project(project_path)?;
    let Some(stage) = project.stages.first() else {
        return Ok(());
    };
    let previous_dir = env::current_dir()?;
    env::set_current_dir(&project.root_dir)?;
    let result = resolve_project_stage_initial_input(&stage.command, &stage.config_path);
    let restore = env::set_current_dir(previous_dir);
    match (result, restore) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(err), _) => Err(err),
        (Ok(()), Err(err)) => Err(err.into()),
    }
}

fn resolve_project_stage_initial_input(command: &str, config_path: &Path) -> Result<()> {
    if !config_path.exists() {
        return Ok(());
    }
    let config = SayukiConfig::load(config_path)?;
    let words = command.split_whitespace().collect::<Vec<_>>();
    if let Some(GenerateStageKind::Gentor) = parse_generate_stage_command(&words) {
        let mut options = GentorOptions::default();
        config.apply_gentor(&mut options)?;
        return resolve_initial_input(
            Some(config_path),
            InitialInputSection::Gentor,
            &mut options.input_path,
            false,
        );
    }
    match words.as_slice() {
        ["workflow"] => {
            let source = config
                .workflow_source()?
                .as_deref()
                .map(parse_workflow_source)
                .transpose()?
                .unwrap_or(WorkflowSource::Run);
            match source {
                WorkflowSource::Run => {
                    let mut options = RunOptions::default();
                    config.apply_run(&mut options)?;
                    resolve_initial_input(
                        Some(config_path),
                        InitialInputSection::Run,
                        &mut options.input_path,
                        false,
                    )
                }
                WorkflowSource::Sample => {
                    let mut options = SampleOptions::default();
                    config.apply_sample(&mut options)?;
                    resolve_initial_input(
                        Some(config_path),
                        InitialInputSection::Sample,
                        &mut options.input_path,
                        false,
                    )
                }
                WorkflowSource::Isostat | WorkflowSource::Thermo => Ok(()),
            }
        }
        _ => Ok(()),
    }
}

fn discover_coordinate_candidates(config_path: &Path) -> Result<Vec<InputCandidate>> {
    let dir = config_dir(config_path);
    let mut candidates = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|err| {
        SayukiError::new(format!(
            "failed to scan {} for coordinate inputs: {}",
            dir.display(),
            err
        ))
    })? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let path = entry.path();
        let Some(format) = supported_extension(&path) else {
            continue;
        };
        let Ok(frames) = read_coordinate_frames(&path) else {
            continue;
        };
        let Some(first) = frames.first() else {
            continue;
        };
        candidates.push(InputCandidate {
            display_path: path.clone(),
            config_value: config_value_for_candidate(config_path, &path),
            format,
            frame_count: frames.len(),
            atom_count: first.atom_count(),
        });
    }
    candidates.sort_by(|left, right| left.config_value.cmp(&right.config_value));
    Ok(candidates)
}

fn config_dir(config_path: &Path) -> PathBuf {
    config_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn supported_extension(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    matches!(ext.as_str(), "xyz" | "gjf" | "inp").then_some(ext)
}

fn config_value_for_candidate(config_path: &Path, candidate: &Path) -> String {
    let dir = config_dir(config_path);
    if dir == Path::new(".") {
        if let Some(file_name) = candidate.file_name().and_then(|item| item.to_str()) {
            return file_name.to_string();
        }
    }
    candidate.to_string_lossy().to_string()
}

fn prompt_for_candidate(
    section: InitialInputSection,
    config_path: &Path,
    candidates: &[InputCandidate],
) -> Result<InputCandidate> {
    eprintln!(
        "SayukiClus could not find the default {}. Choose an input file to write into {}:",
        section.label(),
        config_path.display()
    );
    for (idx, candidate) in candidates.iter().enumerate() {
        eprintln!(
            "  {}) {}  [{}; {} frame(s); first frame {} atom(s)]",
            idx + 1,
            candidate.config_value,
            candidate.format,
            candidate.frame_count,
            candidate.atom_count
        );
    }
    eprint!("Input number: ");
    io::stderr().flush()?;
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    let choice = line
        .trim()
        .parse::<usize>()
        .map_err(|_| SayukiError::new("input selection expects a candidate number such as 1"))?;
    candidates
        .get(choice.saturating_sub(1))
        .cloned()
        .ok_or_else(|| SayukiError::new(format!("input selection {} is out of range", choice)))
}

fn non_interactive_candidate_error(
    section: InitialInputSection,
    config_path: &Path,
    input_path: &Path,
    candidates: &[InputCandidate],
) -> SayukiError {
    let suggestions = candidates
        .iter()
        .enumerate()
        .map(|(idx, item)| format!("{}: {}", idx + 1, item.config_value))
        .collect::<Vec<_>>()
        .join(", ");
    SayukiError::new(format!(
        "{} default {} was not found and this is not an interactive terminal; found candidate coordinate input(s): {}. Set [{}].input = \"{}\" in {} or rerun from an interactive terminal.",
        section.label(),
        input_path.display(),
        suggestions,
        section.section(),
        candidates[0].config_value,
        config_path.display()
    ))
}

fn write_config_string(
    path: &Path,
    section: &str,
    replace_keys: &[&str],
    insert_key: &str,
    value: &str,
) -> Result<()> {
    let text = fs::read_to_string(path)?;
    let mut lines = text.lines().map(str::to_string).collect::<Vec<_>>();
    let section_range = find_section_range(&lines, section);
    let replacement = toml_string_line(insert_key, value, "");

    match section_range {
        Some((start, end)) => {
            for line in lines.iter_mut().take(end).skip(start + 1) {
                if let Some((indent, key)) = line_key(line) {
                    if replace_keys.iter().any(|item| normalize_key(item) == key) {
                        *line = toml_string_line(&key, value, &indent);
                        write_lines(path, &lines)?;
                        return Ok(());
                    }
                }
            }
            lines.insert(start + 1, replacement);
        }
        None => {
            if !lines.is_empty() {
                lines.push(String::new());
            }
            lines.push(format!("[{}]", section));
            lines.push(replacement);
        }
    }
    write_lines(path, &lines)
}

fn maybe_update_project_default_input(value: &str) -> Result<()> {
    let path = Path::new("sayuki.project.toml");
    if !path.exists() {
        return Ok(());
    }
    let text = fs::read_to_string(path)?;
    let mut lines = text.lines().map(str::to_string).collect::<Vec<_>>();
    let Some((start, end)) = find_section_range(&lines, "project") else {
        return Ok(());
    };
    for line in lines.iter_mut().take(end).skip(start + 1) {
        let Some((indent, key)) = line_key(line) else {
            continue;
        };
        if key == "default_input" && string_value_is_default(line, "input.xyz") {
            *line = toml_string_line("default_input", value, &indent);
            return write_lines(path, &lines);
        }
    }
    Ok(())
}

fn find_section_range(lines: &[String], section: &str) -> Option<(usize, usize)> {
    let section = section.to_ascii_lowercase();
    let start = lines
        .iter()
        .position(|line| section_header(line).as_deref() == Some(section.as_str()))?;
    let end = lines
        .iter()
        .enumerate()
        .skip(start + 1)
        .find_map(|(idx, line)| section_header(line).map(|_| idx))
        .unwrap_or(lines.len());
    Some((start, end))
}

fn section_header(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if !trimmed.starts_with('[') || !trimmed.ends_with(']') || trimmed.starts_with("[[") {
        return None;
    }
    Some(trimmed[1..trimmed.len() - 1].trim().to_ascii_lowercase())
}

fn line_key(line: &str) -> Option<(String, String)> {
    let (left, _) = line.split_once('=')?;
    let key = normalize_key(left.trim());
    if key.is_empty() {
        return None;
    }
    let indent = left
        .chars()
        .take_while(|ch| ch.is_whitespace())
        .collect::<String>();
    Some((indent, key))
}

fn normalize_key(raw: &str) -> String {
    raw.trim().to_ascii_lowercase().replace('-', "_")
}

fn toml_string_line(key: &str, value: &str, indent: &str) -> String {
    format!("{}{} = \"{}\"", indent, key, escape_toml_string(value))
}

fn escape_toml_string(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn string_value_is_default(line: &str, expected: &str) -> bool {
    let Some((_, value)) = line.split_once('=') else {
        return false;
    };
    value.trim().trim_matches('"').trim_matches('\'').trim() == expected
}

fn write_lines(path: &Path, lines: &[String]) -> Result<()> {
    let mut out = lines.join("\n");
    out.push('\n');
    fs::write(path, out)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = env::temp_dir().join(format!(
            "sayuki-clus-input-resolver-{}-{}-{}",
            std::process::id(),
            stamp,
            name
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn discovers_top_level_coordinate_candidates_only() {
        let dir = temp_dir("discover");
        fs::write(dir.join("sayuki.toml"), "[sample]\n").unwrap();
        fs::write(dir.join("molecule.gjf"), "#p pm6\n\nM\n\n0 1\nH 0 0 0\n\n").unwrap();
        fs::create_dir_all(dir.join("templates")).unwrap();
        fs::write(
            dir.join("templates/template.inp"),
            "! sp\n* xyz 0 1\nH 0 0 0\n*\n",
        )
        .unwrap();
        fs::write(dir.join("notes.inp"), "not coordinates").unwrap();

        let candidates = discover_coordinate_candidates(&dir.join("sayuki.toml")).unwrap();
        assert_eq!(candidates.len(), 1);
        assert_eq!(
            candidates[0].config_value,
            dir.join("molecule.gjf").display().to_string()
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn writes_or_replaces_task_input_key() {
        let dir = temp_dir("write-task");
        let config = dir.join("sayuki.toml");
        fs::write(&config, "[sample]\nengine = \"crest\"\n").unwrap();
        write_config_string(
            &config,
            "sample",
            &["input", "input_path"],
            "input",
            "mol.gjf",
        )
        .unwrap();
        let text = fs::read_to_string(&config).unwrap();
        assert!(text.contains("[sample]\ninput = \"mol.gjf\"\nengine = \"crest\""));

        write_config_string(
            &config,
            "sample",
            &["input", "input_path"],
            "input",
            "mol.inp",
        )
        .unwrap();
        let text = fs::read_to_string(&config).unwrap();
        assert!(text.contains("input = \"mol.inp\""));
        assert!(!text.contains("mol.gjf"));
        let _ = fs::remove_dir_all(dir);
    }
}
