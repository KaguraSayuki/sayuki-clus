use crate::run::{plan_batch, RunBackend, RunOptions};
use crate::sample::{plan_sample, SampleEngine, SampleOptions};
use crate::{Result, SayukiError};
use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

const ASE_IMPORT_PROBE: &str =
    "import ase, sys\nsys.stdout.write(str(getattr(ase, '__version__', 'unknown')))\n";
const RDKIT_IMPORT_PROBE: &str =
    "from rdkit import rdBase\nimport sys\nsys.stdout.write(str(getattr(rdBase, 'rdkitVersion', 'unknown')))\n";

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
    pub check_rdkit: bool,
    pub rdkit_python: Option<String>,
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

    if options.check_rdkit {
        checks.extend(check_rdkit_environment(
            options.rdkit_python.as_deref().unwrap_or("python3"),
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
            if options.uses_gxtb() {
                checks.push(gxtb_capability_check(&options.xtb_bin));
            }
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
    if let Some(check) = check_ase_import(python) {
        checks.push(check);
    }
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

fn check_ase_import(python: &str) -> Option<DoctorCheck> {
    check_python_import_probe(
        python,
        "ase-import",
        "ASE",
        ASE_IMPORT_PROBE,
        CheckStatus::Warn,
    )
}

fn check_rdkit_environment(python: &str) -> Vec<DoctorCheck> {
    let mut checks = check_program(python, true);
    if let Some(check) = check_python_import_probe(
        python,
        "rdkit-import",
        "RDKit",
        RDKIT_IMPORT_PROBE,
        CheckStatus::Fail,
    ) {
        checks.push(check);
    }
    checks
}

// Python bridge checks are deliberately conservative. SayukiClus can reliably
// run `python -c <probe>` only when the configured value resolves to a direct
// Python executable. Shell snippets, module-load wrappers, and non-Python
// launchers may still be valid for real workflows, so doctor reports a warning
// instead of trying to parse or execute arbitrary command text here.
fn check_python_import_probe(
    python: &str,
    label: &'static str,
    package: &'static str,
    probe: &'static str,
    failure_status: CheckStatus,
) -> Option<DoctorCheck> {
    match resolve_program(python) {
        ProgramResolution::Path(path) => {
            if !looks_like_python_command(python, &path) {
                return Some(check(
                    CheckStatus::Warn,
                    label,
                    format!(
                        "skipped {} import probe for non-Python command {}",
                        package,
                        program_name(python)
                    ),
                ));
            }
            Some(run_python_import_probe(
                &path,
                label,
                package,
                probe,
                failure_status,
            ))
        }
        ProgramResolution::CustomCommand => Some(check(
            CheckStatus::Warn,
            label,
            format!(
                "custom Python command; doctor skipped {} import probing",
                package
            ),
        )),
        ProgramResolution::Missing => None,
    }
}

fn looks_like_python_command(raw: &str, path: &Path) -> bool {
    let raw_name = program_name(raw).to_ascii_lowercase();
    let path_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    [raw_name, path_name]
        .iter()
        .any(|name| name.contains("python") || name.contains("pypy"))
}

fn run_python_import_probe(
    path: &Path,
    label: &'static str,
    package: &'static str,
    probe: &'static str,
    failure_status: CheckStatus,
) -> DoctorCheck {
    match Command::new(path).arg("-c").arg(probe).output() {
        Ok(output) => {
            let first = first_nonempty_output(&output.stdout, &output.stderr);
            if output.status.success() {
                check(
                    CheckStatus::Ok,
                    label,
                    format!("{} import ok, version {}", package, first),
                )
            } else {
                check(
                    failure_status,
                    label,
                    format!(
                        "{} import failed with {}; {}",
                        package, output.status, first
                    ),
                )
            }
        }
        Err(err) => check(
            CheckStatus::Warn,
            label,
            format!("could not run {} import probe: {}", package, err),
        ),
    }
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
            let first = first_nonempty_output(&output.stdout, &output.stderr);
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

// The public g-xTB builds currently report an xTB 6.7.1-derived version, so a
// normal version probe cannot distinguish them from an ordinary xTB install.
// Probe the help surface instead; this is read-only and avoids launching even
// a tiny electronic-structure calculation during strict project preflight.
fn gxtb_capability_check(program: &str) -> DoctorCheck {
    match resolve_program(program) {
        ProgramResolution::Path(path) => match Command::new(&path).arg("--help").output() {
            Ok(output) => {
                let mut text = String::from_utf8_lossy(&output.stdout).to_string();
                text.push_str(&String::from_utf8_lossy(&output.stderr));
                if text.to_ascii_lowercase().contains("--gxtb") {
                    check(
                        CheckStatus::Ok,
                        "g-xTB",
                        format!("{} advertises --gxtb", path.display()),
                    )
                } else {
                    check(
                        CheckStatus::Fail,
                        "g-xTB",
                        format!("{} does not advertise --gxtb", path.display()),
                    )
                }
            }
            Err(err) => check(
                CheckStatus::Fail,
                "g-xTB",
                format!("could not probe --gxtb support: {}", err),
            ),
        },
        ProgramResolution::CustomCommand => check(
            CheckStatus::Warn,
            "g-xTB",
            "custom xTB command; doctor skipped --gxtb capability probing",
        ),
        ProgramResolution::Missing => check(
            CheckStatus::Fail,
            "g-xTB",
            "xTB executable is unavailable, so --gxtb support cannot be verified",
        ),
    }
}

fn first_nonempty_output(stdout: &[u8], stderr: &[u8]) -> String {
    let mut text = String::new();
    text.push_str(&String::from_utf8_lossy(stdout));
    text.push_str(&String::from_utf8_lossy(stderr));
    text.lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("<no output>")
        .trim()
        .to_string()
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[cfg(unix)]
    #[test]
    fn ase_import_probe_reports_version_for_python_like_executable() {
        let dir = temp_dir("doctor-ase-import");
        let fake_python = dir.join("python-fake");
        fs::write(
            &fake_python,
            "#!/bin/sh\nif [ \"$1\" = \"-c\" ]; then\n  echo 9.9.9\n  exit 0\nfi\nif [ \"$1\" = \"--version\" ]; then\n  echo Python fake\n  exit 0\nfi\nexit 1\n",
        )
        .unwrap();
        let mut permissions = fs::metadata(&fake_python).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&fake_python, permissions).unwrap();

        let checks =
            check_ase_environment(fake_python.to_str().unwrap(), None, false, "ase-script");
        let import = checks
            .iter()
            .find(|check| check.name == "ase-import")
            .unwrap();
        assert_eq!(import.status, CheckStatus::Ok);
        assert!(import.detail.contains("9.9.9"));

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn ase_import_probe_skips_custom_command() {
        let import = check_ase_import("python3 -u").unwrap();
        assert_eq!(import.status, CheckStatus::Warn);
        assert!(import.detail.contains("skipped ASE import probing"));
    }

    #[test]
    fn ase_import_probe_skips_non_python_commands() {
        if let Some(import) = check_ase_import("sh") {
            assert_eq!(import.status, CheckStatus::Warn);
            assert!(import.detail.contains("non-Python command"));
        }
    }

    #[cfg(unix)]
    #[test]
    fn rdkit_import_probe_reports_version_for_python_like_executable() {
        let dir = temp_dir("doctor-rdkit-import");
        let fake_python = dir.join("python-rdkit-fake");
        fs::write(
            &fake_python,
            "#!/bin/sh\nif [ \"$1\" = \"-c\" ]; then\n  echo 2024.09.1\n  exit 0\nfi\nif [ \"$1\" = \"--version\" ]; then\n  echo Python fake\n  exit 0\nfi\nexit 1\n",
        )
        .unwrap();
        let mut permissions = fs::metadata(&fake_python).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&fake_python, permissions).unwrap();

        let checks = check_rdkit_environment(fake_python.to_str().unwrap());
        let import = checks
            .iter()
            .find(|check| check.name == "rdkit-import")
            .unwrap();
        assert_eq!(import.status, CheckStatus::Ok);
        assert!(import.detail.contains("2024.09.1"));

        let _ = fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn rdkit_import_probe_fails_for_missing_package() {
        let dir = temp_dir("doctor-rdkit-import-missing");
        let fake_python = dir.join("python-rdkit-missing");
        fs::write(
            &fake_python,
            "#!/bin/sh\nif [ \"$1\" = \"-c\" ]; then\n  echo 'No module named rdkit' >&2\n  exit 1\nfi\nif [ \"$1\" = \"--version\" ]; then\n  echo Python fake\n  exit 0\nfi\nexit 1\n",
        )
        .unwrap();
        let mut permissions = fs::metadata(&fake_python).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&fake_python, permissions).unwrap();

        let checks = check_rdkit_environment(fake_python.to_str().unwrap());
        let import = checks
            .iter()
            .find(|check| check.name == "rdkit-import")
            .unwrap();
        assert_eq!(import.status, CheckStatus::Fail);
        assert!(import.detail.contains("No module named rdkit"));

        let _ = fs::remove_dir_all(dir);
    }

    fn temp_dir(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = env::temp_dir().join(format!(
            "sayuki-clus-{}-{}-{}",
            std::process::id(),
            stamp,
            name
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }
}
