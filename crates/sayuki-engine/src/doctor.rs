use crate::run::{plan_batch, RunBackend, RunOptions};
use crate::sample::{plan_sample, SampleEngine, SampleOptions};
use sayuki_core::{Result, SayukiError};
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const ASE_IMPORT_PROBE: &str =
    "import ase, sys\nsys.stdout.write(str(getattr(ase, '__version__', 'unknown')))\n";
const RDKIT_IMPORT_PROBE: &str =
    "from rdkit import rdBase\nimport sys\nsys.stdout.write(str(getattr(rdBase, 'rdkitVersion', 'unknown')))\n";
const ACTIVE_PROBE_TIMEOUT: Duration = Duration::from_secs(10);
const PROBE_OUTPUT_LIMIT: u64 = 64 * 1024;
static PROBE_CAPTURE_COUNTER: AtomicU64 = AtomicU64::new(0);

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
    /// Permit doctor to execute resolved programs for version, capability, and
    /// import checks. This must remain opt-in: task files can configure program
    /// paths, and ordinary `check`/`doctor` preflight is expected to be safe to
    /// run while deciding whether a newly received project is trustworthy.
    pub probe_executables: bool,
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

    checks.push(check(
        CheckStatus::Ok,
        "active-probes",
        if options.probe_executables {
            "enabled explicitly; resolved external programs may be executed"
        } else {
            "disabled; use --probe-executables to run version/import checks"
        },
    ));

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
        checks.extend(check_run_options(run_options, options.probe_executables));
    } else if options.sample_options.is_none() && options.project_path.is_none() {
        checks.extend(check_program("xtb", false, options.probe_executables));
    }

    if let Some(sample_options) = &options.sample_options {
        checked_ase |= sample_options.engine == SampleEngine::AseMd;
        checked_crest |= sample_options.engine == SampleEngine::Crest;
        checks.extend(check_sample_options(
            sample_options,
            options.probe_executables,
        ));
    }

    if options.check_crest && !checked_crest {
        checks.extend(check_program("crest", false, options.probe_executables));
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
            options.probe_executables,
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
            options.probe_executables,
        ));
    }

    if options.check_rdkit {
        checks.extend(check_rdkit_environment(
            options.rdkit_python.as_deref().unwrap_or("python3"),
            options.probe_executables,
        ));
    }

    DoctorReport { checks }
}

fn check_run_options(options: &RunOptions, probe_executables: bool) -> Vec<DoctorCheck> {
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
            checks.extend(check_program(&options.xtb_bin, true, probe_executables));
            if options.uses_gxtb() && probe_executables {
                checks.push(gxtb_capability_check(&options.xtb_bin));
            }
        }
        RunBackend::Orca => {
            let setup = (!options.orca_setup.trim().is_empty()).then_some("[orca].setup");
            checks.extend(check_stage_program(
                &options.orca_bin,
                setup,
                probe_executables,
            ));
        }
        RunBackend::Gaussian => {
            checks.extend(check_program(
                &options.gaussian_bin,
                true,
                probe_executables,
            ));
        }
        RunBackend::Mopac => {
            checks.extend(check_program(&options.mopac_bin, true, probe_executables));
        }
        RunBackend::Ase => {
            checks.extend(check_ase_environment(
                &options.ase_python,
                options.ase_script.as_deref(),
                true,
                "ase-script",
                probe_executables,
            ));
        }
        RunBackend::Maple => {
            checks.extend(check_program(&options.maple_bin, true, probe_executables));
        }
        RunBackend::OpenBabel => {
            checks.extend(check_program(
                &options.openbabel_bin,
                true,
                probe_executables,
            ));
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

fn check_sample_options(options: &SampleOptions, probe_executables: bool) -> Vec<DoctorCheck> {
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
            checks.extend(check_program(&options.crest_bin, true, probe_executables));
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
                probe_executables,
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
    probe_executables: bool,
) -> Vec<DoctorCheck> {
    let mut checks = check_program(python, required, probe_executables);
    if probe_executables {
        if let Some(check) = check_ase_import(python) {
            checks.push(check);
        }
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

fn check_rdkit_environment(python: &str, probe_executables: bool) -> Vec<DoctorCheck> {
    let mut checks = check_program(python, true, probe_executables);
    if probe_executables {
        if let Some(check) = check_python_import_probe(
            python,
            "rdkit-import",
            "RDKit",
            RDKIT_IMPORT_PROBE,
            CheckStatus::Fail,
        ) {
            checks.push(check);
        }
    }
    checks
}

// Python bridge checks are deliberately conservative and are reached only
// after the user explicitly opts into active probes. `-I` removes the task
// directory and PYTHONPATH/user-site influence from Python's import search,
// while the private capture directory prevents an import from falling back to
// a same-named module beside an untrusted sayuki.toml. Shell snippets,
// module-load wrappers, and non-Python launchers may still be valid for real
// workflows, so doctor reports a warning instead of trying to parse them.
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
    // `current_dir` is changed by the child before resolving a relative
    // executable, so make configured paths absolute before entering the
    // isolated capture directory.
    let executable = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut command = Command::new(executable);
    command.arg("-I").arg("-c").arg(probe);
    match run_probe_command(command, true) {
        Ok(ProbeOutcome::Completed(output)) => {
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
        Ok(ProbeOutcome::TimedOut) => check(
            failure_status,
            label,
            format!(
                "{} import probe timed out after {} seconds",
                package,
                ACTIVE_PROBE_TIMEOUT.as_secs()
            ),
        ),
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

fn check_program(program: &str, required: bool, probe_executables: bool) -> Vec<DoctorCheck> {
    let mut checks = Vec::new();
    match resolve_program(program) {
        ProgramResolution::Path(path) => {
            checks.push(check(
                CheckStatus::Ok,
                program_name(program),
                format!("found {}", path.display()),
            ));
            if probe_executables {
                checks.push(version_check(program, &path));
            }
        }
        ProgramResolution::CustomCommand => checks.push(check(
            CheckStatus::Warn,
            program_name(program),
            "custom command; doctor skipped static PATH checking and active probing",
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

/// Check a program that a project stage will start.
///
/// `runtime_setup` names the config that prepares the environment at run time,
/// such as `[scheduler].prelude`. A program it provides is often absent from the
/// login shell, as with `module load gaussian`, so that case is a warning: the
/// lookup proves nothing either way. With no such config, a missing program is a
/// failure, because the stage cannot start.
pub fn check_stage_program(
    program: &str,
    runtime_setup: Option<&str>,
    probe_executables: bool,
) -> Vec<DoctorCheck> {
    match (resolve_program(program), runtime_setup) {
        (ProgramResolution::Missing, Some(setup)) => vec![check(
            CheckStatus::Warn,
            program_name(program),
            format!(
                "not found in PATH here; expected from {} at run time",
                setup
            ),
        )],
        (ProgramResolution::Path(path), setup) if is_gnome_orca_screen_reader(&path) => {
            let identity = format!(
                "{} is the GNOME screen reader, not the ORCA chemistry program",
                path.display()
            );
            vec![match setup {
                Some(setup) => check(
                    CheckStatus::Warn,
                    program_name(program),
                    format!("{identity}; expected {setup} to put ORCA first at run time"),
                ),
                None => check(CheckStatus::Fail, program_name(program), identity),
            }]
        }
        _ => check_program(program, true, probe_executables),
    }
}

/// True when a stage can start this program as it stands, with nothing loaded first.
pub fn stage_program_ready(program: &str) -> bool {
    matches!(
        resolve_program(program),
        ProgramResolution::Path(path) if !is_gnome_orca_screen_reader(&path)
    )
}

// Environment Modules and Lmod make `module` a shell function, which a PATH lookup
// cannot see, and a non-interactive shell may not have run the script that defines
// it. So this also accepts the variables those tools export and their scripts in
// /etc/profile.d. It answers whether `module` exists at all, not whether a given
// module does: that needs the site's module tree and cannot be told from here.
pub fn module_system_present() -> bool {
    module_system_in(
        |name| env::var_os(name).is_some_and(|value| !value.is_empty()),
        |name| {
            env::var_os("PATH")
                .is_some_and(|paths| env::split_paths(&paths).any(|dir| dir.join(name).is_file()))
        },
        Path::new("/etc/profile.d"),
    )
}

fn module_system_in(
    has_variable: impl Fn(&str) -> bool,
    on_path: impl Fn(&str) -> bool,
    profile_dir: &Path,
) -> bool {
    ["MODULESHOME", "MODULEPATH", "LMOD_CMD", "LMOD_DIR"]
        .iter()
        .any(|name| has_variable(name))
        || ["module", "modulecmd", "lmod"]
            .iter()
            .any(|name| on_path(name))
        || fs::read_dir(profile_dir).is_ok_and(|entries| {
            entries.filter_map(|entry| entry.ok()).any(|entry| {
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                name.contains("module") || name.contains("lmod")
            })
        })
}

/// Lines of a job prelude that call `module` or its Lmod shorthand `ml`.
pub fn prelude_module_lines(prelude: &str) -> Vec<&str> {
    prelude
        .lines()
        .map(str::trim)
        .filter(|line| matches!(line.split_whitespace().next(), Some("module" | "ml")))
        .collect()
}

// Ubuntu desktops install the GNOME screen reader as /usr/bin/orca, so a PATH
// lookup succeeds and the stage then starts the wrong program. `orca --version`
// cannot separate them: the reader can crash without a display, and real ORCA reads
// the flag as an input file and exits non-zero. So this reads the file and never
// runs it. It tests for the reader rather than for ORCA because sites wrap real ORCA
// in scripts of their own, as they do g16.
fn is_gnome_orca_screen_reader(path: &Path) -> bool {
    let mut head = Vec::new();
    let read = File::open(path).and_then(|file| file.take(2048).read_to_end(&mut head));
    let text = String::from_utf8_lossy(&head);
    read.is_ok()
        && text.starts_with("#!")
        && text.contains("python")
        && text.contains("The Orca Team")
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
    let isolated_python = looks_like_python_command(program, path);
    let executable = if isolated_python {
        fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
    } else {
        path.to_path_buf()
    };
    let mut command = Command::new(executable);
    if isolated_python {
        command.arg("-I");
    }
    command.arg("--version");
    match run_probe_command(command, isolated_python) {
        Ok(ProbeOutcome::Completed(output)) => {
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
        Ok(ProbeOutcome::TimedOut) => check(
            CheckStatus::Warn,
            format!("{} version", program_name(program)),
            format!(
                "--version timed out after {} seconds",
                ACTIVE_PROBE_TIMEOUT.as_secs()
            ),
        ),
        Err(err) => check(
            CheckStatus::Warn,
            format!("{} version", program_name(program)),
            format!("could not run --version: {}", err),
        ),
    }
}

// The public g-xTB builds currently report an xTB 6.7.1-derived version, so a
// normal version probe cannot distinguish them from an ordinary xTB install.
// When active probing is explicitly enabled, inspect the help surface instead
// of launching an electronic-structure calculation.
fn gxtb_capability_check(program: &str) -> DoctorCheck {
    match resolve_program(program) {
        ProgramResolution::Path(path) => {
            let mut command = Command::new(&path);
            command.arg("--help");
            match run_probe_command(command, false) {
                Ok(ProbeOutcome::Completed(output)) => {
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
                Ok(ProbeOutcome::TimedOut) => check(
                    CheckStatus::Fail,
                    "g-xTB",
                    format!(
                        "--gxtb capability probe timed out after {} seconds",
                        ACTIVE_PROBE_TIMEOUT.as_secs()
                    ),
                ),
                Err(err) => check(
                    CheckStatus::Fail,
                    "g-xTB",
                    format!("could not probe --gxtb support: {}", err),
                ),
            }
        }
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

#[derive(Debug)]
struct ProbeOutput {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

enum ProbeOutcome {
    Completed(ProbeOutput),
    TimedOut,
}

// Active probes are bounded and capture output through private regular files.
// Using files instead of pipes prevents a verbose or hostile configured
// executable from blocking forever after filling a pipe before the timeout
// loop can observe process completion. Only a bounded prefix is read back.
fn run_probe_command(mut command: Command, isolated_cwd: bool) -> io::Result<ProbeOutcome> {
    run_probe_command_with_timeout(&mut command, isolated_cwd, ACTIVE_PROBE_TIMEOUT)
}

fn run_probe_command_with_timeout(
    command: &mut Command,
    isolated_cwd: bool,
    timeout: Duration,
) -> io::Result<ProbeOutcome> {
    let capture = ProbeCapture::create()?;
    let stdout = OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(&capture.stdout_path)?;
    let stderr = OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(&capture.stderr_path)?;
    command
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr));
    if isolated_cwd {
        command.current_dir(&capture.root);
    }

    let mut child = command.spawn()?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return capture.read_output(status).map(ProbeOutcome::Completed);
            }
            Ok(None) if started.elapsed() < timeout => {
                thread::sleep(Duration::from_millis(20));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(ProbeOutcome::TimedOut);
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(err);
            }
        }
    }
}

struct ProbeCapture {
    root: PathBuf,
    stdout_path: PathBuf,
    stderr_path: PathBuf,
}

impl ProbeCapture {
    fn create() -> io::Result<Self> {
        for _ in 0..32 {
            let sequence = PROBE_CAPTURE_COUNTER.fetch_add(1, Ordering::Relaxed);
            let timestamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let root = env::temp_dir().join(format!(
                "sayuki-clus-doctor-{}-{}-{}",
                std::process::id(),
                timestamp,
                sequence
            ));
            match create_private_probe_directory(&root) {
                Ok(()) => {
                    let stdout_path = root.join("stdout");
                    let stderr_path = root.join("stderr");
                    let capture = Self {
                        root,
                        stdout_path,
                        stderr_path,
                    };
                    // Construct the cleanup guard before creating either file
                    // so a partial setup cannot leave a capture directory.
                    File::create(&capture.stdout_path)?;
                    File::create(&capture.stderr_path)?;
                    return Ok(capture);
                }
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "could not create a unique doctor probe capture directory",
        ))
    }

    fn read_output(&self, status: ExitStatus) -> io::Result<ProbeOutput> {
        Ok(ProbeOutput {
            status,
            stdout: read_probe_output(&self.stdout_path)?,
            stderr: read_probe_output(&self.stderr_path)?,
        })
    }
}

#[cfg(unix)]
fn create_private_probe_directory(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;

    let mut builder = fs::DirBuilder::new();
    builder.mode(0o700);
    builder.create(path)
}

#[cfg(not(unix))]
fn create_private_probe_directory(path: &Path) -> io::Result<()> {
    fs::create_dir(path)
}

impl Drop for ProbeCapture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn read_probe_output(path: &Path) -> io::Result<Vec<u8>> {
    let mut output = Vec::new();
    File::open(path)?
        .take(PROBE_OUTPUT_LIMIT)
        .read_to_end(&mut output)?;
    Ok(output)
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
    use super::{module_system_in, prelude_module_lines};

    #[test]
    fn module_systems_are_seen_through_variables_programs_and_profile_scripts() {
        let empty = std::env::temp_dir().join(format!("sayuki-no-profile-{}", std::process::id()));
        let none = |_: &str| false;
        assert!(!module_system_in(none, none, &empty));
        assert!(module_system_in(|name| name == "LMOD_CMD", none, &empty));
        assert!(module_system_in(none, |name| name == "modulecmd", &empty));

        std::fs::create_dir_all(&empty).unwrap();
        std::fs::write(empty.join("z00_lmod.sh"), "").unwrap();
        assert!(module_system_in(none, none, &empty));
        std::fs::remove_dir_all(&empty).unwrap();
    }

    #[test]
    fn prelude_module_lines_ignore_everything_else() {
        assert_eq!(
            prelude_module_lines("export PATH=/opt/modulefiles:$PATH\n  module load g16\nml orca"),
            ["module load g16", "ml orca"]
        );
        assert!(prelude_module_lines("source /opt/env.sh").is_empty());
    }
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
            "#!/bin/sh\nif [ \"$1\" = \"-I\" ] && [ \"$2\" = \"-c\" ]; then\n  echo 9.9.9\n  exit 0\nfi\nif [ \"$1\" = \"-I\" ] && [ \"$2\" = \"--version\" ]; then\n  echo Python fake\n  exit 0\nfi\nexit 1\n",
        )
        .unwrap();
        make_runnable(&fake_python);

        let checks = check_ase_environment(
            fake_python.to_str().unwrap(),
            None,
            false,
            "ase-script",
            true,
        );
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
            "#!/bin/sh\nif [ \"$1\" = \"-I\" ] && [ \"$2\" = \"-c\" ]; then\n  echo 2024.09.1\n  exit 0\nfi\nif [ \"$1\" = \"-I\" ] && [ \"$2\" = \"--version\" ]; then\n  echo Python fake\n  exit 0\nfi\nexit 1\n",
        )
        .unwrap();
        make_runnable(&fake_python);

        let checks = check_rdkit_environment(fake_python.to_str().unwrap(), true);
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
            "#!/bin/sh\nif [ \"$1\" = \"-I\" ] && [ \"$2\" = \"-c\" ]; then\n  echo 'No module named rdkit' >&2\n  exit 1\nfi\nif [ \"$1\" = \"-I\" ] && [ \"$2\" = \"--version\" ]; then\n  echo Python fake\n  exit 0\nfi\nexit 1\n",
        )
        .unwrap();
        make_runnable(&fake_python);

        let checks = check_rdkit_environment(fake_python.to_str().unwrap(), true);
        let import = checks
            .iter()
            .find(|check| check.name == "rdkit-import")
            .unwrap();
        assert_eq!(import.status, CheckStatus::Fail);
        assert!(import.detail.contains("No module named rdkit"));

        let _ = fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn active_probe_timeout_terminates_a_stalled_program() {
        let mut command = Command::new("sh");
        command.args(["-c", "exec sleep 5"]);
        let started = Instant::now();
        let outcome =
            run_probe_command_with_timeout(&mut command, false, Duration::from_millis(50)).unwrap();
        assert!(matches!(outcome, ProbeOutcome::TimedOut));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    // Make a script just written by `fs::write` executable, and return once it can
    // be run. Tests in this binary run in parallel threads, and a thread that forks
    // while this one still has the file open for writing leaves a child holding that
    // descriptor until the child execs. Running the script in that window fails with
    // ETXTBSY ("Text file busy"), which the probe under test reports as a warning;
    // it happened on an arm64 release runner. The write descriptor is already closed
    // here, so once one run gets past ETXTBSY no process can hold one again. The
    // fake scripts exit 1 without arguments and touch nothing.
    #[cfg(unix)]
    fn make_runnable(path: &Path) {
        let mut permissions = fs::metadata(path).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(path, permissions).unwrap();
        for _ in 0..200 {
            match Command::new(path).output() {
                Err(err) if err.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                    std::thread::sleep(Duration::from_millis(10))
                }
                _ => return,
            }
        }
        panic!("{} stayed busy", path.display());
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
