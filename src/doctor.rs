use crate::run::{plan_batch, RunBackend, RunOptions};
use crate::sample::{plan_sample, SampleEngine, SampleOptions};
use crate::{Result, SayukiError};
use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckStatus {
    Ok,
    Warn,
    Fail,
}

#[derive(Clone, Debug)]
pub struct DoctorCheck {
    pub status: CheckStatus,
    pub name: String,
    pub detail: String,
}

#[derive(Clone, Debug, Default)]
pub struct DoctorOptions {
    pub config_path: Option<PathBuf>,
    pub project_path: Option<PathBuf>,
    pub run_options: Option<RunOptions>,
    pub sample_options: Option<SampleOptions>,
    pub check_crest: bool,
    pub check_ase: bool,
    pub check_maple: bool,
    pub strict: bool,
}

#[derive(Clone, Debug)]
pub struct DoctorReport {
    pub checks: Vec<DoctorCheck>,
}

impl DoctorReport {
    pub fn has_failures(&self) -> bool {
        self.checks
            .iter()
            .any(|check| check.status == CheckStatus::Fail)
    }
}

fn check(status: CheckStatus, name: impl Into<String>, detail: impl Into<String>) -> DoctorCheck {
    DoctorCheck {
        status,
        name: name.into(),
        detail: detail.into(),
    }
}

pub fn run_doctor(options: &DoctorOptions) -> DoctorReport {
    let mut checks = Vec::new();
    checks.push(check(
        CheckStatus::Ok,
        "platform",
        format!("{}-{}", env::consts::OS, env::consts::ARCH),
    ));

    match env::current_exe() {
        Ok(path) => checks.push(check(
            CheckStatus::Ok,
            "sayukiclus",
            path.display().to_string(),
        )),
        Err(err) => checks.push(check(
            CheckStatus::Warn,
            "sayukiclus",
            format!("could not determine current executable: {}", err),
        )),
    }

    match env::current_dir() {
        Ok(path) => checks.push(check(
            CheckStatus::Ok,
            "current-dir",
            path.display().to_string(),
        )),
        Err(err) => checks.push(check(
            CheckStatus::Fail,
            "current-dir",
            format!("could not read current directory: {}", err),
        )),
    }

    if let Some(path) = &options.config_path {
        if path.exists() {
            checks.push(check(
                CheckStatus::Ok,
                "config",
                format!("loaded {}", path.display()),
            ));
        } else {
            checks.push(check(
                CheckStatus::Fail,
                "config",
                format!("not found: {}", path.display()),
            ));
        }
    }

    let mut checked_ase = false;
    let mut checked_maple = false;
    let mut checked_crest = false;
    if let Some(run_options) = &options.run_options {
        checked_ase |= run_options.backend == RunBackend::Ase;
        checked_maple |= run_options.backend == RunBackend::Maple;
        checks.extend(check_run_options(run_options));
    } else if options.sample_options.is_none() && options.project_path.is_none() {
        checks.extend(check_program("xtb", false));
    }

    if let Some(sample_options) = &options.sample_options {
        checked_ase |= sample_options.engine == SampleEngine::AseMd;
        checked_crest |= sample_options.engine == SampleEngine::Crest;
        checks.extend(check_sample_options(sample_options));
    }

    if options.check_crest && !checked_crest {
        checks.extend(check_program("crest", false));
    }

    if options.check_ase && !checked_ase {
        checks.extend(check_ase_environment(
            options
                .run_options
                .as_ref()
                .map(|run_options| run_options.ase_python.as_str())
                .or_else(|| {
                    options
                        .sample_options
                        .as_ref()
                        .map(|sample_options| sample_options.ase_python.as_str())
                })
                .unwrap_or("python3"),
            options
                .run_options
                .as_ref()
                .and_then(|run_options| run_options.ase_script.as_deref())
                .or_else(|| {
                    options
                        .sample_options
                        .as_ref()
                        .and_then(|sample_options| sample_options.ase_script.as_deref())
                }),
            false,
            "ase-script",
        ));
    }

    if options.check_maple && !checked_maple {
        checks.extend(check_program(
            options
                .run_options
                .as_ref()
                .map(|run_options| run_options.maple_bin.as_str())
                .unwrap_or("maple"),
            false,
        ));
    }

    DoctorReport { checks }
}

fn check_run_options(options: &RunOptions) -> Vec<DoctorCheck> {
    let mut checks = Vec::new();
    if options.input_path.exists() {
        checks.push(check(
            CheckStatus::Ok,
            "input",
            options.input_path.display().to_string(),
        ));
    } else {
        checks.push(check(
            CheckStatus::Fail,
            "input",
            format!("not found: {}", options.input_path.display()),
        ));
    }

    match &options.work_root {
        Some(path) => checks.push(check(
            CheckStatus::Ok,
            "workdir",
            format!("configured: {}", path.display()),
        )),
        None => checks.push(check(
            CheckStatus::Ok,
            "workdir",
            "default: .sayukiclus/run-<timestamp>",
        )),
    }

    if options.jobs == 0 {
        checks.push(check(CheckStatus::Fail, "jobs", "--jobs must be positive"));
    } else {
        checks.push(check(CheckStatus::Ok, "jobs", options.jobs.to_string()));
    }

    if options.dry_run {
        checks.push(check(
            CheckStatus::Ok,
            "dry-run",
            "enabled by config or CLI",
        ));
    }

    match options.backend {
        RunBackend::Generic => {
            if options.command_template.trim().is_empty() {
                checks.push(check(
                    CheckStatus::Fail,
                    "command",
                    "generic backend needs --command",
                ));
            } else {
                checks.push(check(
                    CheckStatus::Ok,
                    "command",
                    options.command_template.clone(),
                ));
            }
        }
        RunBackend::Xtb => {
            checks.extend(check_program(&options.xtb_bin, true));
        }
        RunBackend::Orca => {
            checks.extend(check_program(&options.orca_bin, true));
        }
        RunBackend::Gaussian => {
            checks.extend(check_program(&options.gaussian_bin, true));
        }
        RunBackend::Mopac => {
            checks.extend(check_program(&options.mopac_bin, true));
        }
        RunBackend::Ase => {
            checks.extend(check_ase_environment(
                &options.ase_python,
                options.ase_script.as_deref(),
                true,
                "ase-script",
            ));
        }
        RunBackend::Maple => {
            checks.extend(check_program(&options.maple_bin, true));
        }
        RunBackend::OpenBabel => {
            checks.extend(check_program(&options.openbabel_bin, true));
        }
    }

    match plan_batch(options) {
        Ok(plans) => checks.push(check(
            CheckStatus::Ok,
            "plan",
            format!("{} frame job(s) can be planned", plans.len()),
        )),
        Err(err) => checks.push(check(CheckStatus::Fail, "plan", err.to_string())),
    }

    checks
}

fn check_sample_options(options: &SampleOptions) -> Vec<DoctorCheck> {
    let mut checks = Vec::new();
    if options.input_path.exists() {
        checks.push(check(
            CheckStatus::Ok,
            "sample-input",
            options.input_path.display().to_string(),
        ));
    } else {
        checks.push(check(
            CheckStatus::Fail,
            "sample-input",
            format!("not found: {}", options.input_path.display()),
        ));
    }

    match &options.work_root {
        Some(path) => checks.push(check(
            CheckStatus::Ok,
            "sample-workdir",
            format!("configured: {}", path.display()),
        )),
        None => checks.push(check(
            CheckStatus::Ok,
            "sample-workdir",
            "default: .sayukiclus/sample-<timestamp>",
        )),
    }

    match options.engine {
        SampleEngine::Crest => {
            checks.extend(check_program(&options.crest_bin, true));
            checks.extend(check_optional_file(
                options.crest_input.as_deref(),
                "crest-input",
            ));
            checks.extend(check_optional_file(
                options.crest_cinp.as_deref(),
                "crest-cinp",
            ));
        }
        SampleEngine::AseMd => {
            checks.extend(check_ase_environment(
                &options.ase_python,
                options.ase_script.as_deref(),
                true,
                "ase-sample-script",
            ));
        }
    }

    match plan_sample(options) {
        Ok(plan) => checks.push(check(
            CheckStatus::Ok,
            "sample-plan",
            format!("{} sampling command can be planned", plan.engine.as_str()),
        )),
        Err(err) => checks.push(check(CheckStatus::Fail, "sample-plan", err.to_string())),
    }

    checks
}

fn check_ase_environment(
    python: &str,
    script: Option<&Path>,
    required: bool,
    script_label: &'static str,
) -> Vec<DoctorCheck> {
    let mut checks = check_program(python, required);
    match script {
        Some(path) if path.is_file() => checks.push(check(
            CheckStatus::Ok,
            script_label,
            path.display().to_string(),
        )),
        Some(path) => checks.push(check(
            CheckStatus::Fail,
            script_label,
            format!("not found or not a file: {}", path.display()),
        )),
        None => checks.push(check(
            if required {
                CheckStatus::Fail
            } else {
                CheckStatus::Warn
            },
            script_label,
            "no ASE script configured",
        )),
    }
    checks
}

fn check_optional_file(path: Option<&Path>, label: &'static str) -> Vec<DoctorCheck> {
    match path {
        Some(path) if path.is_file() => {
            vec![check(CheckStatus::Ok, label, path.display().to_string())]
        }
        Some(path) => vec![check(
            CheckStatus::Fail,
            label,
            format!("not found or not a file: {}", path.display()),
        )],
        None => Vec::new(),
    }
}

fn check_program(program: &str, required: bool) -> Vec<DoctorCheck> {
    let mut checks = Vec::new();
    match resolve_program(program) {
        ProgramResolution::Path(path) => {
            checks.push(check(
                CheckStatus::Ok,
                program_name(program),
                format!("found {}", path.display()),
            ));
            checks.push(version_check(program, &path));
        }
        ProgramResolution::CustomCommand => checks.push(check(
            CheckStatus::Warn,
            program_name(program),
            "custom command; doctor skipped PATH/version probing",
        )),
        ProgramResolution::Missing => checks.push(check(
            if required {
                CheckStatus::Fail
            } else {
                CheckStatus::Warn
            },
            program_name(program),
            "not found in PATH",
        )),
    }
    checks
}

enum ProgramResolution {
    Path(PathBuf),
    CustomCommand,
    Missing,
}

fn program_name(raw: &str) -> String {
    Path::new(raw)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(raw)
        .to_string()
}

fn resolve_program(raw: &str) -> ProgramResolution {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return ProgramResolution::Missing;
    }
    if trimmed.chars().any(char::is_whitespace) {
        return ProgramResolution::CustomCommand;
    }
    let path = Path::new(trimmed);
    if path.components().count() > 1 {
        return if path.exists() {
            ProgramResolution::Path(path.to_path_buf())
        } else {
            ProgramResolution::Missing
        };
    }
    let Some(paths) = env::var_os("PATH") else {
        return ProgramResolution::Missing;
    };
    for dir in env::split_paths(&paths) {
        let candidate = dir.join(trimmed);
        if candidate.is_file() {
            return ProgramResolution::Path(candidate);
        }
    }
    ProgramResolution::Missing
}

fn version_check(program: &str, path: &Path) -> DoctorCheck {
    match Command::new(path).arg("--version").output() {
        Ok(output) => {
            let mut text = String::new();
            text.push_str(&String::from_utf8_lossy(&output.stdout));
            text.push_str(&String::from_utf8_lossy(&output.stderr));
            let first = text
                .lines()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("<no version output>")
                .trim()
                .to_string();
            if output.status.success() {
                check(
                    CheckStatus::Ok,
                    format!("{} version", program_name(program)),
                    first,
                )
            } else {
                check(
                    CheckStatus::Warn,
                    format!("{} version", program_name(program)),
                    format!("--version exited with {}; {}", output.status, first),
                )
            }
        }
        Err(err) => check(
            CheckStatus::Warn,
            format!("{} version", program_name(program)),
            format!("could not run --version: {}", err),
        ),
    }
}

pub fn doctor_table(report: &DoctorReport) -> String {
    let mut out = String::new();
    out.push_str("STATUS CHECK DETAIL\n");
    for check in &report.checks {
        out.push_str(&format!(
            "{:<6} {:<14} {}\n",
            status_label(&check.status),
            check.name,
            check.detail
        ));
    }
    out
}

fn status_label(status: &CheckStatus) -> &'static str {
    match status {
        CheckStatus::Ok => "OK",
        CheckStatus::Warn => "WARN",
        CheckStatus::Fail => "FAIL",
    }
}

pub fn strict_result(report: &DoctorReport) -> Result<()> {
    if report.has_failures() {
        Err(SayukiError::new("doctor found failing checks"))
    } else {
        Ok(())
    }
}
