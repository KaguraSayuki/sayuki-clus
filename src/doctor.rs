use crate::run::{plan_batch, RunBackend, RunOptions};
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
    pub run_options: Option<RunOptions>,
    pub check_crest: bool,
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

    if let Some(run_options) = &options.run_options {
        checks.extend(check_run_options(run_options));
    } else {
        checks.extend(check_program("xtb", false));
    }

    if options.check_crest {
        checks.extend(check_program("crest", false));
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
            checks.extend(check_program(&options.ase_python, true));
            match &options.ase_script {
                Some(path) if path.is_file() => checks.push(check(
                    CheckStatus::Ok,
                    "ase-script",
                    path.display().to_string(),
                )),
                Some(path) => checks.push(check(
                    CheckStatus::Fail,
                    "ase-script",
                    format!("not found or not a file: {}", path.display()),
                )),
                None => checks.push(check(
                    CheckStatus::Fail,
                    "ase-script",
                    "--ase-script is required for --backend ase",
                )),
            }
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
