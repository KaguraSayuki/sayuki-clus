use crate::cli::parse::{parse_generate_stage_command, parse_workflow_source, WorkflowSource};
use sayuki_core::Result;
use sayuki_engine::config::SayukiConfig;
use sayuki_engine::coordinates::read_coordinate_frames;
use sayuki_engine::doctor::{
    check_stage_program, module_system_present, prelude_module_lines, CheckStatus, DoctorCheck,
};
use sayuki_engine::generate::{GenmerOptions, GentorOptions};
use sayuki_engine::isostat::IsostatOptions;
use sayuki_engine::project::{load_project, ProjectDefinition, ProjectStage};
use sayuki_engine::run::{
    effective_cpus_per_task, parse_run_scheduler, query_slurm_partitions, RunBackend, RunOptions,
    RunScheduler, SlurmPartition,
};
use sayuki_engine::sample::{SampleEngine, SampleOptions};
use sayuki_engine::text_file::read_user_text;
use sayuki_engine::thermo::{parse_thermo_engine, ThermoCombineOptions, ThermoOptions};
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

// Project doctor validates the project-level wiring that ordinary command
// parsers cannot see: stage ordering, produced-file flow, cross-stage spin
// consistency, backend template/resource compatibility, and staged free-energy
// routes. Keep these checks side-effect free; they should inspect config files
// and referenced inputs, and look programs up in PATH, without running external
// chemistry programs unless the user passed --probe-executables. The one query they
// always make is the read-only `sinfo` in `check_slurm_stage_limits`.

fn doctor_check(
    status: CheckStatus,
    name: impl Into<String>,
    detail: impl Into<String>,
) -> DoctorCheck {
    DoctorCheck {
        status,
        name: name.into(),
        detail: detail.into(),
    }
}

fn normalize_project_path(path: PathBuf) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => normalized.push(".."),
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

fn project_resolve_path(root: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        normalize_project_path(path.to_path_buf())
    } else {
        normalize_project_path(root.join(path))
    }
}

fn stage_check_name(stage: &ProjectStage) -> String {
    format!("stage:{}", stage.name)
}

#[derive(Clone, Debug)]
struct ProjectSpinSnapshot {
    stage: String,
    source: String,
    charge: Option<i32>,
    multiplicity: Option<i32>,
    uhf: Option<i32>,
}

impl ProjectSpinSnapshot {
    fn label(&self) -> String {
        format!("{} {}", self.stage, self.source)
    }

    fn effective_multiplicity(&self) -> Option<i32> {
        // CREST/xTB-style UHF values are "number of unpaired electrons"; most
        // quantum chemistry inputs expose the equivalent spin state as
        // multiplicity = UHF + 1. Keep both views comparable so staged
        // workflows can mix CREST sampling and Gaussian/ORCA optimization
        // without hiding an inconsistent spin state.
        self.multiplicity.or_else(|| self.uhf.map(|uhf| uhf + 1))
    }

    fn effective_uhf(&self) -> Option<i32> {
        self.uhf.or_else(|| {
            self.multiplicity
                .map(|multiplicity| (multiplicity - 1).max(0))
        })
    }
}

#[derive(Clone, Debug)]
struct ProjectProducedInfo {
    path: PathBuf,
    stage: String,
    source: String,
    optfreq_backend: Option<String>,
}

// What earlier stages declared they will write, walked in project order.
#[derive(Clone, Copy)]
struct ProducedLedger<'a> {
    paths: &'a BTreeSet<PathBuf>,
    infos: &'a [ProjectProducedInfo],
}

#[derive(Clone, Debug)]
struct ProjectOutputContext {
    source: String,
    optfreq_backend: Option<String>,
}

pub(crate) fn project_doctor_checks(
    project_path: &Path,
    probe_executables: bool,
) -> Vec<DoctorCheck> {
    let mut checks = Vec::new();
    let project = match load_project(project_path) {
        Ok(project) => {
            checks.push(doctor_check(
                CheckStatus::Ok,
                "project",
                format!(
                    "loaded {} with {} stage(s)",
                    project.path.display(),
                    project.stages.len()
                ),
            ));
            project
        }
        Err(err) => {
            checks.push(doctor_check(
                CheckStatus::Fail,
                "project",
                format!("could not load {}: {}", project_path.display(), err),
            ));
            return checks;
        }
    };

    // Walk stages in project order and build a lightweight "produced files"
    // ledger. Inputs may be absent on disk when a previous stage is supposed
    // to create them, so the doctor cannot rely on filesystem existence alone.
    let mut produced = BTreeSet::new();
    let mut produced_infos = Vec::new();
    let mut spin_snapshots = Vec::new();
    for stage in &project.stages {
        let config_path = project_resolve_path(&project.root_dir, &stage.config_path);
        if !config_path.is_file() {
            checks.push(doctor_check(
                CheckStatus::Fail,
                stage_check_name(stage),
                format!("config not found: {}", config_path.display()),
            ));
            continue;
        }
        checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!("config {}", config_path.display()),
        ));
        let config = match SayukiConfig::load(&config_path) {
            Ok(config) => config,
            Err(err) => {
                checks.push(doctor_check(
                    CheckStatus::Fail,
                    stage_check_name(stage),
                    format!("config parse failed: {}", err),
                ));
                continue;
            }
        };
        let mut stage_outputs = Vec::new();
        if let Err(err) = project_stage_doctor_checks(
            &project.root_dir,
            stage,
            &config,
            ProducedLedger {
                paths: &produced,
                infos: &produced_infos,
            },
            probe_executables,
            &mut stage_outputs,
            &mut checks,
        ) {
            checks.push(doctor_check(
                CheckStatus::Fail,
                stage_check_name(stage),
                err.to_string(),
            ));
        }
        match project_stage_spin_snapshot(&project.root_dir, stage, &config) {
            Ok(Some(snapshot)) => spin_snapshots.push(snapshot),
            Ok(None) => {}
            Err(err) => checks.push(doctor_check(
                CheckStatus::Fail,
                stage_check_name(stage),
                err.to_string(),
            )),
        }
        let output_context = match project_stage_output_context(&project.root_dir, stage, &config) {
            Ok(context) => context,
            Err(err) => {
                checks.push(doctor_check(
                    CheckStatus::Fail,
                    stage_check_name(stage),
                    err.to_string(),
                ));
                ProjectOutputContext {
                    source: stage.command.clone(),
                    optfreq_backend: None,
                }
            }
        };
        for output in stage_outputs {
            produced.insert(output.clone());
            produced_infos.push(ProjectProducedInfo {
                path: output,
                stage: stage.name.clone(),
                source: output_context.source.clone(),
                optfreq_backend: output_context.optfreq_backend.clone(),
            });
        }
    }
    if let Some(snapshot) = project_input_spin_snapshot(&project) {
        spin_snapshots.insert(0, snapshot);
    }
    check_project_spin_consistency(&spin_snapshots, &mut checks);
    checks
}

// Explain a missing stage input by naming the earlier stage that writes it.
// Without this the user sees a bare "file not found" and is told to edit the
// config, when the real problem is a skipped step. Uses the same output ledger
// as the doctor, so it stays quiet about inputs the user is meant to supply.
pub(crate) fn missing_stage_input_hint(
    project: &ProjectDefinition,
    stage: &ProjectStage,
) -> Result<Option<String>> {
    let root = &project.root_dir;
    let config_path = project_resolve_path(root, &stage.config_path);
    let config = SayukiConfig::load(&config_path)?;
    let missing = stage_declared_inputs(stage, &config)?
        .into_iter()
        .filter(|path| !project_resolve_path(root, path).exists())
        .collect::<Vec<_>>();
    if missing.is_empty() {
        return Ok(None);
    }
    for earlier in project
        .stages
        .iter()
        .take_while(|item| item.name != stage.name)
    {
        let earlier_path = project_resolve_path(root, &earlier.config_path);
        let Ok(earlier_config) = SayukiConfig::load(&earlier_path) else {
            continue;
        };
        let mut outputs = Vec::new();
        let _ = project_stage_doctor_checks(
            root,
            earlier,
            &earlier_config,
            ProducedLedger {
                paths: &BTreeSet::new(),
                infos: &[],
            },
            false,
            &mut outputs,
            &mut Vec::new(),
        );
        let found = missing
            .iter()
            .find(|path| outputs.contains(&project_resolve_path(root, path)));
        if let Some(path) = found {
            let scheduler = earlier_config
                .get_string_value("scheduler", &["kind", "scheduler"])?
                .or_else(|| earlier.scheduler.clone())
                .filter(|kind| !kind.eq_ignore_ascii_case("local"));
            let action = if scheduler.is_some() {
                format!(
                    "run 'sayukiclus submit {0}' and 'sayukiclus collect {0}' first",
                    earlier.name
                )
            } else {
                format!("run 'sayukiclus go {}' first", earlier.name)
            };
            return Ok(Some(format!(
                "stage {} needs {}, which stage {} writes; {}",
                stage.name,
                path.display(),
                earlier.name,
                action
            )));
        }
    }
    Ok(None)
}

// Files a stage reads, as far as the output ledger can vouch for them. `sample`
// inputs are left out because they are the user's own starting structures.
fn stage_declared_inputs(stage: &ProjectStage, config: &SayukiConfig) -> Result<Vec<PathBuf>> {
    let command = stage.command.split_whitespace().collect::<Vec<_>>();
    let mut iso_options = IsostatOptions::default();
    config.apply_isostat(&mut iso_options)?;
    let mut inputs = Vec::new();
    match command.as_slice() {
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
                    inputs.push(options.input_path);
                }
                WorkflowSource::Thermo => {
                    let mut options = ThermoOptions::default();
                    config.apply_thermo(&mut options)?;
                    inputs.push(options.input_path);
                }
                WorkflowSource::Isostat => inputs.extend(config.isostat_input()?),
                WorkflowSource::Sample => {}
            }
            inputs.extend(iso_options.topology_reference_path);
        }
        ["thermo", "combine"] | ["shermo", "combine"] => {
            let mut options = ThermoCombineOptions::default();
            config.apply_thermo_combine(&mut options)?;
            inputs.push(options.input_path);
            inputs.push(options.correction_path);
        }
        ["thermo", _] | ["shermo", _] => {
            let mut options = ThermoOptions::default();
            config.apply_thermo(&mut options)?;
            inputs.push(options.input_path);
        }
        ["isostat"] => {
            inputs.extend(config.isostat_input()?);
            inputs.extend(iso_options.topology_reference_path);
        }
        _ => {}
    }
    Ok(inputs)
}

// The starting file states the charge the user actually means, and every later
// stage repeats it by hand, so compare them. Only .gjf and .inp count: their
// charge line is part of the format, while an XYZ comment such as `1 2 3` is free
// text. An unreadable file is left to the input check.
fn project_input_spin_snapshot(project: &ProjectDefinition) -> Option<ProjectSpinSnapshot> {
    let stage = project.stages.first()?;
    if stage.command.trim() != "workflow" {
        return None;
    }
    let config_path = project_resolve_path(&project.root_dir, &stage.config_path);
    let config = SayukiConfig::load(&config_path).ok()?;
    let source = config
        .workflow_source()
        .ok()?
        .as_deref()
        .map(parse_workflow_source)
        .transpose()
        .ok()?
        .unwrap_or(WorkflowSource::Run);
    let input = match source {
        WorkflowSource::Run => {
            let mut options = RunOptions::default();
            config.apply_run(&mut options).ok()?;
            options.input_path
        }
        WorkflowSource::Sample => {
            let mut options = SampleOptions::default();
            config.apply_sample(&mut options).ok()?;
            options.input_path
        }
        WorkflowSource::Thermo | WorkflowSource::Isostat => return None,
    };
    let extension = input.extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(extension.as_str(), "gjf" | "inp") {
        return None;
    }
    let resolved = project_resolve_path(&project.root_dir, &input);
    let frames = read_coordinate_frames(resolved).ok()?;
    let frame = frames.first()?;
    Some(ProjectSpinSnapshot {
        stage: "input".to_string(),
        source: input.display().to_string(),
        charge: frame.charge,
        multiplicity: frame.multiplicity,
        uhf: None,
    })
}

fn project_stage_output_context(
    root: &Path,
    stage: &ProjectStage,
    config: &SayukiConfig,
) -> Result<ProjectOutputContext> {
    // Output provenance is used by later stages that need to know more than
    // just "some earlier stage wrote this path". The ORCA final-SP route, for
    // example, should read an opt/freq geometry rather than arbitrary sampled
    // or sorted structures.
    let command = stage.command.split_whitespace().collect::<Vec<_>>();
    if command.as_slice() != ["workflow"] {
        return Ok(ProjectOutputContext {
            source: stage.command.clone(),
            optfreq_backend: None,
        });
    }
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
            let optfreq_backend = run_optfreq_backend(root, stage, &options);
            Ok(ProjectOutputContext {
                source: format!("workflow run.{}", options.backend.as_str()),
                optfreq_backend,
            })
        }
        WorkflowSource::Sample => Ok(ProjectOutputContext {
            source: "workflow sample".to_string(),
            optfreq_backend: None,
        }),
        WorkflowSource::Thermo => Ok(ProjectOutputContext {
            source: "workflow thermo".to_string(),
            optfreq_backend: None,
        }),
        WorkflowSource::Isostat => Ok(ProjectOutputContext {
            source: "workflow isostat".to_string(),
            optfreq_backend: None,
        }),
    }
}

fn project_stage_spin_snapshot(
    root: &Path,
    stage: &ProjectStage,
    config: &SayukiConfig,
) -> Result<Option<ProjectSpinSnapshot>> {
    // Only workflow stages participate in cross-stage spin checks right now:
    // direct `thermo`/`isostat` stages transform existing labels, while
    // `workflow run` and `workflow sample` are the places that introduce
    // charge/UHF/multiplicity settings for external programs.
    if stage
        .command
        .split_whitespace()
        .collect::<Vec<_>>()
        .as_slice()
        != ["workflow"]
    {
        return Ok(None);
    }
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
            if options.charge.is_none() && options.multiplicity.is_none() && options.uhf.is_none() {
                return Ok(None);
            }
            Ok(Some(ProjectSpinSnapshot {
                stage: stage.name.clone(),
                source: format!("run.{}", options.backend.as_str()),
                charge: options.charge,
                multiplicity: options.multiplicity,
                uhf: options.uhf,
            }))
        }
        WorkflowSource::Sample => {
            let mut options = SampleOptions::default();
            config.apply_sample(&mut options)?;
            let mut charge = options.charge;
            let mut uhf = options.uhf;
            let mut source = format!("sample.{}", options.engine.as_str());
            if options.engine == SampleEngine::Crest {
                if let Some(path) = options.crest_input.as_deref() {
                    let resolved = project_resolve_path(root, path);
                    if let Ok(text) = read_project_text(&resolved) {
                        if charge.is_none() {
                            charge = crest_toml_i32_value(&text, &["chrg", "charge"]);
                        }
                        if uhf.is_none() {
                            uhf = crest_toml_i32_value(&text, &["uhf"]);
                        }
                        if charge.is_some() || uhf.is_some() {
                            source = "sample.crest TOML".to_string();
                        }
                    }
                }
            }
            if charge.is_none() && uhf.is_none() {
                return Ok(None);
            }
            Ok(Some(ProjectSpinSnapshot {
                stage: stage.name.clone(),
                source,
                charge,
                multiplicity: None,
                uhf,
            }))
        }
        WorkflowSource::Thermo | WorkflowSource::Isostat => Ok(None),
    }
}

fn check_project_spin_consistency(
    snapshots: &[ProjectSpinSnapshot],
    checks: &mut Vec<DoctorCheck>,
) {
    // Report charge, multiplicity, and UHF independently. That gives users a
    // precise diagnostic when a staged route mixes CREST TOML, sample options,
    // and backend-native run settings.
    check_project_spin_key(
        "charge",
        snapshots
            .iter()
            .filter_map(|snapshot| snapshot.charge.map(|value| (snapshot.label(), value)))
            .collect(),
        checks,
    );
    check_project_spin_key(
        "multiplicity",
        snapshots
            .iter()
            .filter_map(|snapshot| {
                snapshot
                    .effective_multiplicity()
                    .map(|value| (snapshot.label(), value))
            })
            .collect(),
        checks,
    );
    check_project_spin_key(
        "uhf",
        snapshots
            .iter()
            .filter_map(|snapshot| {
                snapshot
                    .effective_uhf()
                    .map(|value| (snapshot.label(), value))
            })
            .collect(),
        checks,
    );
}

fn check_project_spin_key(key: &str, values: Vec<(String, i32)>, checks: &mut Vec<DoctorCheck>) {
    if values.len() < 2 {
        return;
    }
    let first = values[0].1;
    let detail = values
        .iter()
        .map(|(label, value)| format!("{}={}", label, value))
        .collect::<Vec<_>>()
        .join(", ");
    if values.iter().all(|(_, value)| *value == first) {
        checks.push(doctor_check(
            CheckStatus::Ok,
            "project-spin",
            format!("{} consistent: {}", key, detail),
        ));
    } else {
        checks.push(doctor_check(
            CheckStatus::Fail,
            "project-spin",
            format!(
                "{} mismatch across stages: {}; set the same value in the coordinate file, CREST TOML, and each stage's [run] section",
                key, detail
            ),
        ));
    }
}

fn project_stage_doctor_checks(
    root: &Path,
    stage: &ProjectStage,
    config: &SayukiConfig,
    ledger: ProducedLedger,
    probe_executables: bool,
    outputs: &mut Vec<PathBuf>,
    checks: &mut Vec<DoctorCheck>,
) -> Result<()> {
    let produced = ledger.paths;
    let command = stage.command.split_whitespace().collect::<Vec<_>>();
    if parse_generate_stage_command(&command).is_some() {
        return check_project_generate_stage(
            root, stage, command[1], config, produced, outputs, checks,
        );
    }
    match command.as_slice() {
        ["workflow"] => check_project_workflow_stage(
            root,
            stage,
            config,
            ledger,
            probe_executables,
            outputs,
            checks,
        ),
        ["thermo", "combine"] | ["shermo", "combine"] => {
            check_project_thermo_combine_stage(root, stage, config, produced, outputs, checks)
        }
        ["thermo", engine] | ["shermo", engine] => {
            parse_thermo_engine(engine)?;
            check_project_thermo_stage(root, stage, config, produced, outputs, checks)
        }
        ["isostat"] => check_project_isostat_stage(root, stage, config, produced, outputs, checks),
        _ => {
            checks.push(doctor_check(
                CheckStatus::Fail,
                stage_check_name(stage),
                format!("unsupported stage command '{}'", stage.command),
            ));
            Ok(())
        }
    }
}

fn check_project_generate_stage(
    root: &Path,
    stage: &ProjectStage,
    subcommand: &str,
    config: &SayukiConfig,
    produced: &BTreeSet<PathBuf>,
    outputs: &mut Vec<PathBuf>,
    checks: &mut Vec<DoctorCheck>,
) -> Result<()> {
    match subcommand {
        "gentor" | "torsion" | "torsions" => {
            let mut options = GentorOptions::default();
            config.apply_gentor(&mut options)?;
            check_project_input(
                root,
                stage,
                "gentor input",
                &options.input_path,
                produced,
                checks,
            );
            if options.torsions.is_empty() && !options.auto_torsions {
                checks.push(doctor_check(
                    CheckStatus::Fail,
                    stage_check_name(stage),
                    "gentor needs [gentor].torsions or auto_torsions = true",
                ));
            } else {
                checks.push(doctor_check(
                    CheckStatus::Ok,
                    stage_check_name(stage),
                    "gentor torsion source is configured",
                ));
            }
            add_project_output(
                root,
                stage,
                "generator_output",
                options.output_path,
                outputs,
                checks,
            );
            if let Some(path) = options.report_path {
                add_project_output(root, stage, "generator_report", path, outputs, checks);
            }
        }
        "genmer" | "cluster" | "assemble" => {
            let mut options = GenmerOptions::default();
            config.apply_genmer(&mut options)?;
            if options.fragments.is_empty() {
                checks.push(doctor_check(
                    CheckStatus::Fail,
                    stage_check_name(stage),
                    "genmer needs at least one [genmer].fragments entry",
                ));
            }
            for (idx, fragment) in options.fragments.iter().enumerate() {
                check_project_input(
                    root,
                    stage,
                    &format!("genmer fragment {}", idx + 1),
                    &fragment.path,
                    produced,
                    checks,
                );
            }
            add_project_output(
                root,
                stage,
                "generator_output",
                options.output_path,
                outputs,
                checks,
            );
            if let Some(path) = options.report_path {
                add_project_output(root, stage, "generator_report", path, outputs, checks);
            }
        }
        other => checks.push(doctor_check(
            CheckStatus::Fail,
            stage_check_name(stage),
            format!("unsupported generate subcommand '{}'", other),
        )),
    }
    Ok(())
}

fn check_project_workflow_stage(
    root: &Path,
    stage: &ProjectStage,
    config: &SayukiConfig,
    ledger: ProducedLedger,
    probe_executables: bool,
    outputs: &mut Vec<PathBuf>,
    checks: &mut Vec<DoctorCheck>,
) -> Result<()> {
    let ProducedLedger {
        paths: produced,
        infos: produced_infos,
    } = ledger;
    let source = config
        .workflow_source()?
        .as_deref()
        .map(parse_workflow_source)
        .transpose()?
        .unwrap_or(WorkflowSource::Run);
    let mut iso_options = IsostatOptions::default();
    config.apply_isostat(&mut iso_options)?;
    if let Some(path) = iso_options.topology_reference_path.as_deref() {
        check_project_topology_reference(root, stage, path, produced, checks);
    }
    match source {
        WorkflowSource::Run => {
            let mut run_options = RunOptions::default();
            config.apply_run(&mut run_options)?;
            check_project_input(
                root,
                stage,
                "input",
                &run_options.input_path,
                produced,
                checks,
            );
            check_run_auxiliary_files(root, stage, &run_options, checks);
            check_run_stage_programs(stage, &run_options, probe_executables, checks)?;
            check_orca_single_point_input(root, stage, &run_options, produced_infos, checks);
            add_project_output(
                root,
                stage,
                "ensemble_output",
                workflow_isomers_output(config, run_options.output_path)?,
                outputs,
                checks,
            );
            add_project_output(
                root,
                stage,
                "cluster_output",
                workflow_cluster_output(config)?,
                outputs,
                checks,
            );
            if let Some(work_root) = run_options.work_root {
                add_project_output(root, stage, "workdir", work_root, outputs, checks);
            }
        }
        WorkflowSource::Sample => {
            let mut sample_options = SampleOptions::default();
            config.apply_sample(&mut sample_options)?;
            check_project_input(
                root,
                stage,
                "sample input",
                &sample_options.input_path,
                produced,
                checks,
            );
            check_sample_auxiliary_files(root, stage, &sample_options, checks);
            check_sample_stage_programs(stage, config, &sample_options, probe_executables, checks);
            add_project_output(
                root,
                stage,
                "sample_output",
                workflow_sample_output(config, sample_options.output_path)?,
                outputs,
                checks,
            );
            add_project_output(
                root,
                stage,
                "cluster_output",
                workflow_cluster_output(config)?,
                outputs,
                checks,
            );
            if let Some(path) = sample_options.conformers_output_path {
                add_project_output(root, stage, "conformers_output", path, outputs, checks);
            }
            if let Some(path) = sample_options.rotamers_output_path {
                add_project_output(root, stage, "rotamers_output", path, outputs, checks);
            }
            if let Some(work_root) = sample_options.work_root {
                // The sample stage always writes this XYZ copy of its input, so
                // later stages can use it as a topology reference regardless of
                // whether the project started from .xyz, .gjf, or .inp.
                add_project_output(
                    root,
                    stage,
                    "input_copy",
                    work_root.join("input.xyz"),
                    outputs,
                    checks,
                );
                add_project_output(root, stage, "workdir", work_root, outputs, checks);
            }
        }
        WorkflowSource::Thermo => {
            let mut thermo_options = ThermoOptions::default();
            config.apply_thermo(&mut thermo_options)?;
            check_project_input(
                root,
                stage,
                "thermo input",
                &thermo_options.input_path,
                produced,
                checks,
            );
            check_project_input(
                root,
                stage,
                "thermo workdir",
                &thermo_options.work_root,
                produced,
                checks,
            );
            add_project_output(
                root,
                stage,
                "thermo_output",
                workflow_isomers_output(config, thermo_options.output_path)?,
                outputs,
                checks,
            );
            add_project_output(
                root,
                stage,
                "cluster_output",
                workflow_cluster_output(config)?,
                outputs,
                checks,
            );
        }
        WorkflowSource::Isostat => {
            let input = config
                .workflow_isomers_output()?
                .or(config.isostat_input()?)
                .unwrap_or_else(|| PathBuf::from("isomers.xyz"));
            check_project_input(root, stage, "isostat input", &input, produced, checks);
            add_project_output(
                root,
                stage,
                "cluster_output",
                workflow_cluster_output(config)?,
                outputs,
                checks,
            );
        }
    }
    Ok(())
}

fn check_project_thermo_stage(
    root: &Path,
    stage: &ProjectStage,
    config: &SayukiConfig,
    produced: &BTreeSet<PathBuf>,
    outputs: &mut Vec<PathBuf>,
    checks: &mut Vec<DoctorCheck>,
) -> Result<()> {
    let mut thermo_options = ThermoOptions::default();
    config.apply_thermo(&mut thermo_options)?;
    check_project_input(
        root,
        stage,
        "thermo input",
        &thermo_options.input_path,
        produced,
        checks,
    );
    check_project_input(
        root,
        stage,
        "thermo workdir",
        &thermo_options.work_root,
        produced,
        checks,
    );
    add_project_output(
        root,
        stage,
        "thermo_output",
        thermo_options.output_path,
        outputs,
        checks,
    );
    Ok(())
}

fn check_project_thermo_combine_stage(
    root: &Path,
    stage: &ProjectStage,
    config: &SayukiConfig,
    produced: &BTreeSet<PathBuf>,
    outputs: &mut Vec<PathBuf>,
    checks: &mut Vec<DoctorCheck>,
) -> Result<()> {
    let mut options = ThermoCombineOptions::default();
    config.apply_thermo_combine(&mut options)?;
    check_project_input(
        root,
        stage,
        "sp input",
        &options.input_path,
        produced,
        checks,
    );
    check_project_input(
        root,
        stage,
        "corrections",
        &options.correction_path,
        produced,
        checks,
    );
    add_project_output(
        root,
        stage,
        "combine_output",
        options.output_path,
        outputs,
        checks,
    );
    Ok(())
}

fn check_project_isostat_stage(
    root: &Path,
    stage: &ProjectStage,
    config: &SayukiConfig,
    produced: &BTreeSet<PathBuf>,
    outputs: &mut Vec<PathBuf>,
    checks: &mut Vec<DoctorCheck>,
) -> Result<()> {
    let mut options = IsostatOptions::default();
    config.apply_isostat(&mut options)?;
    let input = config
        .isostat_input()?
        .unwrap_or_else(|| PathBuf::from("isomers.xyz"));
    check_project_input(root, stage, "isostat input", &input, produced, checks);
    if let Some(path) = options.topology_reference_path.as_deref() {
        check_project_topology_reference(root, stage, path, produced, checks);
    }
    add_project_output(
        root,
        stage,
        "isostat output",
        config
            .isostat_output()?
            .unwrap_or_else(|| PathBuf::from("cluster.xyz")),
        outputs,
        checks,
    );
    Ok(())
}

fn workflow_cluster_output(config: &SayukiConfig) -> Result<PathBuf> {
    Ok(config
        .workflow_output()?
        .or(config.isostat_output()?)
        .unwrap_or_else(|| PathBuf::from("cluster.xyz")))
}

fn workflow_isomers_output(config: &SayukiConfig, default: PathBuf) -> Result<PathBuf> {
    Ok(config.workflow_isomers_output()?.unwrap_or(default))
}

fn workflow_sample_output(config: &SayukiConfig, default: PathBuf) -> Result<PathBuf> {
    Ok(config.workflow_sample_output()?.unwrap_or(default))
}

fn check_project_input(
    root: &Path,
    stage: &ProjectStage,
    label: &str,
    path: &Path,
    produced: &BTreeSet<PathBuf>,
    checks: &mut Vec<DoctorCheck>,
) {
    // A project input is valid if it exists now or if an earlier stage declares
    // it as an output. This is intentionally declarative: doctor should support
    // dry project review before any expensive backend stage has run.
    let resolved = project_resolve_path(root, path);
    if resolved.exists() {
        checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!("{} exists: {}", label, resolved.display()),
        ));
    } else if produced.contains(&resolved) {
        checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!(
                "{} linked from earlier stage: {}",
                label,
                resolved.display()
            ),
        ));
    } else {
        checks.push(doctor_check(
            CheckStatus::Fail,
            stage_check_name(stage),
            format!(
                "{} not found and no earlier stage produces it: {}",
                label,
                resolved.display()
            ),
        ));
    }
}

fn check_project_existing_file(
    root: &Path,
    stage: &ProjectStage,
    label: &str,
    path: &Path,
    checks: &mut Vec<DoctorCheck>,
) {
    let resolved = project_resolve_path(root, path);
    if resolved.is_file() {
        checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!("{} file: {}", label, resolved.display()),
        ));
    } else {
        checks.push(doctor_check(
            CheckStatus::Fail,
            stage_check_name(stage),
            format!("{} file not found: {}", label, resolved.display()),
        ));
    }
}

// A reference may come from an earlier stage, so it follows the input rule. Files
// that already exist are also parsed: isostat reads them last, and a bad one would
// otherwise surface only after every frame job had finished.
fn check_project_topology_reference(
    root: &Path,
    stage: &ProjectStage,
    path: &Path,
    produced: &BTreeSet<PathBuf>,
    checks: &mut Vec<DoctorCheck>,
) {
    check_project_input(root, stage, "topology_reference", path, produced, checks);
    let resolved = project_resolve_path(root, path);
    if !resolved.exists() {
        return;
    }
    if let Err(err) = read_coordinate_frames(&resolved) {
        checks.push(doctor_check(
            CheckStatus::Fail,
            stage_check_name(stage),
            format!("topology_reference cannot be read: {}", err),
        ));
    }
}

// Report a stage's program under the stage name, so one table row says which
// stage cannot start. See `check_stage_program` for the warn/fail rule.
fn check_project_stage_program(
    stage: &ProjectStage,
    fix: &str,
    program: &str,
    runtime_setup: Option<&str>,
    probe_executables: bool,
    checks: &mut Vec<DoctorCheck>,
) {
    for found in check_stage_program(program, runtime_setup, probe_executables) {
        let detail = if found.status == CheckStatus::Fail {
            format!("{}: {}; {}", found.name, found.detail, fix)
        } else {
            format!("{}: {}", found.name, found.detail)
        };
        checks.push(doctor_check(found.status, stage_check_name(stage), detail));
    }
}

// Generated job scripts stop at the first failed line, so a `module` call on a machine
// with no module system ends the job before any work, with nothing `status` could
// have warned about. The prelude then provides nothing, and returning false lets the
// program check say so instead of expecting it from the prelude.
fn check_stage_prelude(stage: &ProjectStage, prelude: &str, checks: &mut Vec<DoctorCheck>) -> bool {
    let lines = prelude_module_lines(prelude);
    if lines.is_empty() || module_system_present() {
        return true;
    }
    checks.push(doctor_check(
        CheckStatus::Fail,
        stage_check_name(stage),
        format!(
            "[scheduler].prelude runs '{}', but this machine has no module system, so the job would stop at that line; remove it or use the lines from a job script that works here",
            lines[0]
        ),
    ));
    false
}

fn check_run_stage_programs(
    stage: &ProjectStage,
    options: &RunOptions,
    probe_executables: bool,
    checks: &mut Vec<DoctorCheck>,
) -> Result<()> {
    let scheduler = match (options.scheduler, stage.scheduler.as_deref()) {
        (RunScheduler::Local, Some(raw)) => parse_run_scheduler(raw)?,
        (scheduler, _) => scheduler,
    };
    let backend = match options.backend {
        RunBackend::Generic => None,
        RunBackend::Xtb => Some(("xtb", "bin", &options.xtb_bin, &options.xtb_setup)),
        RunBackend::Orca => Some(("orca", "bin", &options.orca_bin, &options.orca_setup)),
        RunBackend::Gaussian => Some((
            "gaussian",
            "bin",
            &options.gaussian_bin,
            &options.gaussian_setup,
        )),
        RunBackend::Mopac => Some(("mopac", "bin", &options.mopac_bin, &options.mopac_setup)),
        RunBackend::Ase => Some(("ase", "python", &options.ase_python, &options.ase_setup)),
        RunBackend::Maple => Some(("maple", "bin", &options.maple_bin, &options.maple_setup)),
        RunBackend::OpenBabel => Some((
            "openbabel",
            "bin",
            &options.openbabel_bin,
            &options.openbabel_setup,
        )),
    };
    let queued = scheduler != RunScheduler::Local;
    let prelude_usable = !queued || check_stage_prelude(stage, &options.scheduler_prelude, checks);
    if let Some((section, program_key, program, setup)) = backend {
        let section_setup = format!("[{}].setup", section);
        let runtime_setup = if !setup.trim().is_empty() {
            Some(section_setup.as_str())
        } else if !options.command_setup.trim().is_empty() {
            Some("[run].setup")
        } else if queued && prelude_usable && !options.scheduler_prelude.trim().is_empty() {
            Some("[scheduler].prelude")
        } else {
            None
        };
        check_project_stage_program(
            stage,
            &program_fix(section, program_key),
            program,
            runtime_setup,
            probe_executables,
            checks,
        );
    }
    // The submit command runs here, not on a compute node, so no prelude can
    // provide it. Its version is not probed: `sbatch --version` tells a user
    // nothing a failed lookup would not.
    if let Some(submit) = scheduler.submit_program() {
        let fix = format!("submit this stage from a machine that has {}", submit);
        check_project_stage_program(stage, &fix, submit, None, false, checks);
    }
    if queued {
        check_job_limits_set(
            stage,
            options.scheduler_mem.as_deref(),
            options.scheduler_time.as_deref(),
            "[resources]",
            checks,
        );
    }
    if scheduler == RunScheduler::Slurm {
        check_slurm_stage_limits(
            stage,
            &SlurmRequest {
                queue: options.scheduler_queue.as_deref(),
                memory: options.scheduler_mem.as_deref(),
                cpus: effective_cpus_per_task(options)?,
                nodes: options.scheduler_nodes.unwrap_or(1),
            },
            checks,
        );
    }
    Ok(())
}

// A sample stage with a scheduler runs as a stage job, so its prelude prepares the
// program the same way it does for a run stage, and the submit command has to be
// here for the same reason.
fn check_sample_stage_programs(
    stage: &ProjectStage,
    config: &SayukiConfig,
    options: &SampleOptions,
    probe_executables: bool,
    checks: &mut Vec<DoctorCheck>,
) {
    let scheduler = config
        .get_string_value("scheduler", &["kind", "type", "scheduler"])
        .ok()
        .flatten()
        .or_else(|| stage.scheduler.clone())
        .and_then(|name| parse_run_scheduler(&name).ok())
        .unwrap_or(RunScheduler::Local);
    let prelude = config
        .get_string_value("scheduler", &["prelude", "module_load"])
        .ok()
        .flatten()
        .filter(|prelude| scheduler != RunScheduler::Local && !prelude.trim().is_empty())
        .filter(|prelude| check_stage_prelude(stage, prelude, checks));
    let (fix, program, setups) = match options.engine {
        SampleEngine::Crest => (
            program_fix("crest", "bin"),
            &options.crest_bin,
            vec![(&options.crest_setup, "[crest].setup")],
        ),
        SampleEngine::AseMd => (
            program_fix("ase_sample", "python"),
            &options.ase_python,
            vec![
                (&options.ase_sample_setup, "[ase_sample].setup"),
                (&options.ase_setup, "[ase].setup"),
            ],
        ),
    };
    let runtime_setup = setups
        .into_iter()
        .chain([(&options.sample_setup, "[sample].setup")])
        .find(|(setup, _)| !setup.trim().is_empty())
        .map(|(_, label)| label)
        .or(prelude.map(|_| "[scheduler].prelude"));
    check_project_stage_program(
        stage,
        &fix,
        program,
        runtime_setup,
        probe_executables,
        checks,
    );
    if let Some(submit) = scheduler.submit_program() {
        let fix = format!("submit this stage from a machine that has {}", submit);
        check_project_stage_program(stage, &fix, submit, None, false, checks);
    }
    let (memory, time) = config
        .sample_job_limits(options.engine)
        .unwrap_or((None, None));
    if scheduler != RunScheduler::Local {
        let section = match options.engine {
            SampleEngine::Crest => "[resources.crest]",
            SampleEngine::AseMd => "[resources.ase]",
        };
        check_job_limits_set(stage, memory.as_deref(), time.as_deref(), section, checks);
    }
    if scheduler == RunScheduler::Slurm {
        let queue = config
            .get_string_value("scheduler", &["queue", "partition"])
            .ok()
            .flatten();
        check_slurm_stage_limits(
            stage,
            &SlurmRequest {
                queue: queue.as_deref(),
                memory: memory.as_deref(),
                cpus: options.threads.unwrap_or(1),
                nodes: 1,
            },
            checks,
        );
    }
}

// A queued stage with no memory or time limit is submitted without that line, so
// the queue's own default applies, which `check` cannot see and which is often
// small. Nothing else shows that an agreed limit never reached the job script: in
// the first agent usability round the CREST template set only cores_per_job, and
// one model approved 8G and two hours that its scripts never asked for. A warning,
// not a failure, because some sites set sensible defaults per partition.
fn check_job_limits_set(
    stage: &ProjectStage,
    memory: Option<&str>,
    time: Option<&str>,
    section: &str,
    checks: &mut Vec<DoctorCheck>,
) {
    let missing = [(memory, "memory_per_job"), (time, "walltime")]
        .into_iter()
        .filter(|(value, _)| value.is_none_or(|value| value.trim().is_empty()))
        .map(|(_, key)| key)
        .collect::<Vec<_>>();
    if missing.is_empty() {
        return;
    }
    checks.push(doctor_check(
        CheckStatus::Warn,
        stage_check_name(stage),
        format!(
            "the job script sets no {} limit, so the queue's default applies; set {} in {}",
            if missing.len() == 2 {
                "memory or time"
            } else if missing[0] == "walltime" {
                "time"
            } else {
                "memory"
            },
            missing.join(" and "),
            section
        ),
    ));
}

// What one submitted job asks of Slurm. A pool job is compared per worker, because
// its total depends on the frame count; `sbatch` still judges the whole request.
struct SlurmRequest<'a> {
    queue: Option<&'a str>,
    memory: Option<&'a str>,
    cpus: usize,
    nodes: usize,
}

// `sbatch` refuses a missing partition or a job larger than any node, but only at
// submit time, after a whole earlier stage may have run. Template defaults describe
// another cluster, so this is the mistake a new project is most likely to carry.
// `sinfo` is read-only, so it runs without --probe-executables. Without it the check
// warns instead of failing, because a login node may simply not have it. RealMemory
// left unset shows as 1 MB, which says nothing about the node, so that is skipped.
fn check_slurm_stage_limits(
    stage: &ProjectStage,
    request: &SlurmRequest,
    checks: &mut Vec<DoctorCheck>,
) {
    let mut report = |status, detail: String| {
        checks.push(doctor_check(status, stage_check_name(stage), detail));
    };
    let Some(partitions) = query_slurm_partitions() else {
        report(
            CheckStatus::Warn,
            "Slurm limits not checked: sinfo gave no partitions here".to_string(),
        );
        return;
    };
    // `--partition` accepts a comma-separated list, and Slurm uses whichever fits.
    let candidates = partitions
        .iter()
        .filter(|partition| match request.queue {
            Some(queue) => queue.split(',').any(|name| name == partition.name),
            None => partition.is_default,
        })
        .collect::<Vec<_>>();
    if candidates.is_empty() {
        let known = partitions
            .iter()
            .map(|partition| partition.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let (status, detail) = match request.queue {
            Some(queue) => (
                CheckStatus::Fail,
                format!(
                    "partition {} does not exist here; set [scheduler].queue to one of: {}",
                    queue, known
                ),
            ),
            None => (
                CheckStatus::Warn,
                format!(
                    "Slurm has no default partition; set [scheduler].queue to one of: {}",
                    known
                ),
            ),
        };
        report(status, detail);
        // The size is still worth judging, against the largest node of any
        // partition: the queue name is often not the only template default left,
        // and reporting one fault per `check` makes the user go round twice. A job
        // that fits some partition says nothing here, because the queue the user
        // picks decides the real limit.
        let every = partitions.iter().collect::<Vec<_>>();
        for detail in slurm_size_failures(request, &every, None) {
            report(CheckStatus::Fail, detail);
        }
        return;
    }
    let names = candidates
        .iter()
        .map(|partition| partition.name.as_str())
        .collect::<Vec<_>>()
        .join(",");
    let failures = slurm_size_failures(request, &candidates, Some(&names));
    if failures.is_empty() {
        let max_cpus = candidates.iter().map(|p| p.max_cpus).max().unwrap_or(0);
        let max_memory_mb = candidates
            .iter()
            .map(|p| p.max_memory_mb)
            .max()
            .unwrap_or(0);
        report(
            CheckStatus::Ok,
            format!(
                "Slurm partition {} fits {} CPUs (node limit {}, {} MB)",
                names, request.cpus, max_cpus, max_memory_mb
            ),
        );
    }
    for detail in failures {
        report(CheckStatus::Fail, detail);
    }
}

// Compares one job with the largest node among `partitions`: the ones it names
// when `names` is given, else every partition on the machine. A multi-node job is
// only judged on memory, which Slurm counts per node.
fn slurm_size_failures(
    request: &SlurmRequest,
    partitions: &[&SlurmPartition],
    names: Option<&str>,
) -> Vec<String> {
    let max_cpus = partitions.iter().map(|p| p.max_cpus).max().unwrap_or(0);
    let max_memory_mb = partitions
        .iter()
        .map(|p| p.max_memory_mb)
        .max()
        .unwrap_or(0);
    let limit = |amount: String| match names {
        Some(names) => format!("partition {} has at most {} on a node", names, amount),
        None => format!("no partition here has a node with more than {}", amount),
    };
    let mut failures = Vec::new();
    if request.nodes <= 1 && request.cpus > max_cpus {
        failures.push(format!(
            "job asks for {} CPUs, but {}; lower cores_per_job in [resources]",
            request.cpus,
            limit(max_cpus.to_string())
        ));
    }
    if let Some((memory, wanted_mb)) = request
        .memory
        .and_then(|memory| Some((memory, parse_memory_mb(memory)?)))
    {
        if max_memory_mb > 1 && wanted_mb > max_memory_mb as f64 {
            failures.push(format!(
                "job asks for {} of memory, but {}; lower memory_per_job in [resources]",
                memory,
                limit(format!("{} MB", max_memory_mb))
            ));
        }
    }
    failures
}

fn program_fix(section: &str, program_key: &str) -> String {
    format!(
        "install it, add it to PATH, or set [{0}].{1} or [{0}].setup",
        section, program_key
    )
}

fn add_project_output(
    root: &Path,
    stage: &ProjectStage,
    label: &str,
    path: PathBuf,
    outputs: &mut Vec<PathBuf>,
    checks: &mut Vec<DoctorCheck>,
) {
    let resolved = project_resolve_path(root, &path);
    checks.push(doctor_check(
        CheckStatus::Ok,
        stage_check_name(stage),
        format!("{} will write: {}", label, resolved.display()),
    ));
    outputs.push(resolved);
}

fn check_run_auxiliary_files(
    root: &Path,
    stage: &ProjectStage,
    options: &RunOptions,
    checks: &mut Vec<DoctorCheck>,
) {
    if let Some(path) = options.xtb_input.as_deref() {
        check_project_existing_file(root, stage, "xtb input", path, checks);
    }
    if let Some(path) = options.orca_template.as_deref() {
        check_project_existing_file(root, stage, "orca template", path, checks);
    }
    if let Some(path) = options.gaussian_template.as_deref() {
        check_project_existing_file(root, stage, "gaussian template", path, checks);
    }
    if let Some(path) = options.ase_script.as_deref() {
        check_project_existing_file(root, stage, "ase script", path, checks);
    }
    check_run_resource_settings(root, stage, options, checks);
}

fn check_sample_auxiliary_files(
    root: &Path,
    stage: &ProjectStage,
    options: &SampleOptions,
    checks: &mut Vec<DoctorCheck>,
) {
    if let Some(path) = options.crest_input.as_deref() {
        check_project_existing_file(root, stage, "crest input", path, checks);
    }
    if let Some(path) = options.crest_cinp.as_deref() {
        check_project_existing_file(root, stage, "crest constraint", path, checks);
    }
    if let Some(path) = options.ase_script.as_deref() {
        check_project_existing_file(root, stage, "ase sample script", path, checks);
    }
    check_sample_crest_overrides(root, stage, options, checks);
}

fn check_sample_crest_overrides(
    root: &Path,
    stage: &ProjectStage,
    options: &SampleOptions,
    checks: &mut Vec<DoctorCheck>,
) {
    // CREST TOML files can carry their own charge/UHF. When SayukiClus also
    // supplies [sample] overrides, warn instead of failing; the runtime already
    // has a deterministic precedence rule, but the project author should see
    // that two sources disagree.
    if options.engine != SampleEngine::Crest {
        return;
    }
    let Some(path) = options.crest_input.as_deref() else {
        if options.charge.is_some() || options.uhf.is_some() {
            checks.push(doctor_check(
                CheckStatus::Ok,
                stage_check_name(stage),
                "CREST charge/uhf are supplied by [sample] command-line options",
            ));
        }
        return;
    };
    let resolved = project_resolve_path(root, path);
    let Ok(text) = read_project_text(&resolved) else {
        return;
    };
    let crest_chrg = crest_toml_i32_value(&text, &["chrg", "charge"]);
    let crest_uhf = crest_toml_i32_value(&text, &["uhf"]);
    check_crest_override_value(stage, "chrg", options.charge, crest_chrg, checks);
    check_crest_override_value(stage, "uhf", options.uhf, crest_uhf, checks);
}

fn check_crest_override_value(
    stage: &ProjectStage,
    key: &str,
    sample_value: Option<i32>,
    crest_value: Option<i32>,
    checks: &mut Vec<DoctorCheck>,
) {
    match (sample_value, crest_value) {
        (Some(sample), Some(crest)) if sample == crest => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!("CREST TOML {}={} matches [sample] override", key, crest),
        )),
        (Some(sample), Some(crest)) => checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            format!(
                "[sample].{}={} overrides CREST TOML {}={}",
                if key == "chrg" { "charge" } else { key },
                sample,
                key,
                crest
            ),
        )),
        (Some(sample), None) => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!(
                "CREST {}={} is supplied by [sample]",
                if key == "chrg" { "charge" } else { key },
                sample
            ),
        )),
        (None, Some(crest)) => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!("CREST TOML {}={} is used", key, crest),
        )),
        (None, None) => {}
    }
}

fn crest_toml_i32_value(text: &str, keys: &[&str]) -> Option<i32> {
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if !keys
            .iter()
            .any(|candidate| key.eq_ignore_ascii_case(candidate))
        {
            continue;
        }
        let value = value.trim().trim_matches('"').trim_matches('\'');
        if let Ok(parsed) = value.parse::<i32>() {
            return Some(parsed);
        }
    }
    None
}

fn check_run_resource_settings(
    root: &Path,
    stage: &ProjectStage,
    options: &RunOptions,
    checks: &mut Vec<DoctorCheck>,
) {
    match options.backend {
        RunBackend::Gaussian => check_gaussian_resource_settings(root, stage, options, checks),
        RunBackend::Orca => check_orca_resource_settings(root, stage, options, checks),
        _ => {}
    }
}

fn check_orca_single_point_input(
    root: &Path,
    stage: &ProjectStage,
    options: &RunOptions,
    produced_infos: &[ProjectProducedInfo],
    checks: &mut Vec<DoctorCheck>,
) {
    // The recommended high-accuracy route is a geometry/frequency stage followed
    // by ORCA single points. This check protects that convention by tracing the
    // ORCA input path back through the produced-file ledger.
    if options.backend != RunBackend::Orca || !orca_stage_looks_like_single_point(root, options) {
        return;
    }
    let input = project_resolve_path(root, &options.input_path);
    let Some(producer) = produced_infos.iter().find(|info| info.path == input) else {
        checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            format!(
                "ORCA single-point input is not produced by an earlier optfreq stage: {}",
                input.display()
            ),
        ));
        return;
    };
    if let Some(backend) = producer.optfreq_backend.as_deref() {
        checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!(
                "ORCA single-point input comes from {} optfreq stage {}: {}",
                backend,
                producer.stage,
                input.display()
            ),
        ));
    } else {
        checks.push(doctor_check(
            CheckStatus::Fail,
            stage_check_name(stage),
            format!(
                "ORCA single-point input comes from {} ({}) instead of optfreq geometry: {}",
                producer.stage,
                producer.source,
                input.display()
            ),
        ));
    }
}

fn run_optfreq_backend(root: &Path, stage: &ProjectStage, options: &RunOptions) -> Option<String> {
    // This is a heuristic rather than a parser for every Gaussian/ORCA dialect.
    // It deliberately reads route keywords plus optional templates and looks
    // only for opt/freq signals that are stable across the recipes SayukiClus
    // writes today.
    let text = match options.backend {
        RunBackend::Gaussian => gaussian_stage_text(root, stage, options),
        RunBackend::Orca => orca_stage_text(root, options),
        _ => return None,
    };
    if stage_text_looks_like_optfreq(&text) {
        Some(options.backend.as_str().to_string())
    } else {
        None
    }
}

fn gaussian_stage_text(root: &Path, stage: &ProjectStage, options: &RunOptions) -> String {
    let mut text = format!(
        "{} {} {}",
        stage.name,
        stage.config_path.display(),
        options.gaussian_route
    );
    if let Some(template_path) = options.gaussian_template.as_deref() {
        let resolved = project_resolve_path(root, template_path);
        if let Ok(template) = read_project_text(&resolved) {
            text.push('\n');
            text.push_str(&template);
        }
    }
    text
}

fn orca_stage_text(root: &Path, options: &RunOptions) -> String {
    if let Some(template_path) = options.orca_template.as_deref() {
        let resolved = project_resolve_path(root, template_path);
        if let Ok(template) = read_project_text(&resolved) {
            return template;
        }
    }
    format!("{}\n{}", options.orca_keywords, options.orca_blocks)
}

fn stage_text_looks_like_optfreq(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("optfreq") || (stage_text_has_opt(&lower) && stage_text_has_freq(&lower))
}

fn orca_stage_looks_like_single_point(root: &Path, options: &RunOptions) -> bool {
    let text = orca_stage_text(root, options).to_ascii_lowercase();
    !stage_text_has_opt(&text) && !stage_text_has_freq(&text)
}

fn stage_text_has_opt(lower_text: &str) -> bool {
    lower_text.contains("opt")
}

fn stage_text_has_freq(lower_text: &str) -> bool {
    lower_text.contains("freq")
}

fn check_gaussian_resource_settings(
    root: &Path,
    stage: &ProjectStage,
    options: &RunOptions,
    checks: &mut Vec<DoctorCheck>,
) {
    // Templates are user-owned, so resource validation has to compare three
    // possible sources: SayukiClus config, placeholders that will be rendered,
    // and literal Link 0 directives already present in the template.
    let template = options
        .gaussian_template
        .as_deref()
        .and_then(|path| read_project_template(root, path, stage, "gaussian template", checks));
    if let Some(template) = template.as_deref() {
        check_gaussian_nproc_template(stage, options, template, checks);
        check_gaussian_mem_template(stage, options, template, checks);
        check_gaussian_scheduler_memory(
            stage,
            options,
            gaussian_link0_value(template, &["mem"]).as_deref(),
            checks,
        );
    } else {
        if let Some(nproc) = options.gaussian_nprocshared {
            checks.push(doctor_check(
                CheckStatus::Ok,
                stage_check_name(stage),
                format!("generated Gaussian input writes %NProcShared={}", nproc),
            ));
        }
        if let Some(mem) = options.gaussian_mem.as_deref() {
            checks.push(doctor_check(
                CheckStatus::Ok,
                stage_check_name(stage),
                format!("generated Gaussian input writes %Mem={}", mem),
            ));
        }
        check_gaussian_scheduler_memory(stage, options, None, checks);
    }
    check_gaussian_genecp_template(stage, options, template.as_deref(), checks);
}

fn check_gaussian_nproc_template(
    stage: &ProjectStage,
    options: &RunOptions,
    template: &str,
    checks: &mut Vec<DoctorCheck>,
) {
    let marker = template_contains_marker(template, "nprocshared")
        || template_contains_marker(template, "nproc");
    let literal = gaussian_link0_value(template, &["nprocshared", "nproc"]);
    match (options.gaussian_nprocshared, marker, literal.as_deref()) {
        (Some(nproc), true, _) => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!("Gaussian %NProc uses template core placeholder = {}", nproc),
        )),
        (Some(nproc), false, Some(raw)) => match raw.trim().parse::<usize>() {
            Ok(literal) if literal == nproc => checks.push(doctor_check(
                CheckStatus::Ok,
                stage_check_name(stage),
                format!("Gaussian template literal %NProc={} matches config", literal),
            )),
            Ok(_) => checks.push(doctor_check(
                CheckStatus::Fail,
                stage_check_name(stage),
                format!(
                    "Gaussian template literal %NProc={} differs from configured {}; use {{nproc}}/{{nprocshared}} or make them equal",
                    raw.trim(),
                    nproc
                ),
            )),
            Err(_) => checks.push(doctor_check(
                CheckStatus::Fail,
                stage_check_name(stage),
                format!(
                    "Gaussian template literal %NProc={} is not a valid core count",
                    raw.trim()
                ),
            )),
        },
        (Some(nproc), false, None) => checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            format!(
                "Gaussian nprocshared={} is configured, but template has no {{nproc}}/{{nprocshared}} or %NProc/%NProcShared",
                nproc
            ),
        )),
        (None, true, _) => checks.push(doctor_check(
            CheckStatus::Fail,
            stage_check_name(stage),
            "Gaussian template uses {nproc}/{nprocshared}, but no cores_per_job or gaussian.nprocshared is configured",
        )),
        (None, false, Some(raw)) => match raw.trim().parse::<usize>() {
            Ok(_) => checks.push(doctor_check(
                CheckStatus::Ok,
                stage_check_name(stage),
                format!("Gaussian template uses literal %NProc={}", raw.trim()),
            )),
            Err(_) => checks.push(doctor_check(
                CheckStatus::Fail,
                stage_check_name(stage),
                format!(
                    "Gaussian template literal %NProc={} is not a valid core count",
                    raw.trim()
                ),
            )),
        },
        (None, false, None) => checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            "Gaussian input has no %NProc/%NProcShared; it will use Gaussian defaults",
        )),
    }
}

fn check_gaussian_mem_template(
    stage: &ProjectStage,
    options: &RunOptions,
    template: &str,
    checks: &mut Vec<DoctorCheck>,
) {
    let marker = template_contains_marker(template, "mem");
    let literal = gaussian_link0_value(template, &["mem"]);
    match (options.gaussian_mem.as_deref(), marker, literal) {
        (Some(mem), true, _) => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!("Gaussian %Mem uses {{mem}} = {}", mem),
        )),
        (Some(mem), false, Some(literal)) if memory_values_match(mem, &literal) => {
            checks.push(doctor_check(
                CheckStatus::Ok,
                stage_check_name(stage),
                format!("Gaussian template literal %Mem={} matches config", literal.trim()),
            ))
        }
        (Some(mem), false, Some(literal)) => checks.push(doctor_check(
            CheckStatus::Fail,
            stage_check_name(stage),
            format!(
                "Gaussian template literal %Mem={} differs from gaussian.mem={}; use {{mem}} or make them equal",
                literal.trim(),
                mem
            ),
        )),
        (Some(mem), false, None) => checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            format!(
                "gaussian.mem={} is configured, but template has no {{mem}} or %Mem",
                mem
            ),
        )),
        (None, true, _) => checks.push(doctor_check(
            CheckStatus::Fail,
            stage_check_name(stage),
            "Gaussian template uses {mem}, but gaussian.mem is not configured",
        )),
        (None, false, Some(literal)) => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!("Gaussian template uses literal %Mem={}", literal.trim()),
        )),
        (None, false, None) => checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            "Gaussian input has no %Mem; it will use Gaussian defaults",
        )),
    }
}

fn check_gaussian_scheduler_memory(
    stage: &ProjectStage,
    options: &RunOptions,
    template_mem: Option<&str>,
    checks: &mut Vec<DoctorCheck>,
) {
    let Some(scheduler_mem) = options.scheduler_mem.as_deref() else {
        return;
    };
    let Some(gaussian_mem) = options.gaussian_mem.as_deref().or(template_mem) else {
        checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            format!(
                "scheduler memory is {}, but Gaussian %Mem is not configured",
                scheduler_mem
            ),
        ));
        return;
    };
    match (
        parse_memory_mb(gaussian_mem),
        parse_memory_mb(scheduler_mem),
    ) {
        (Some(gmem), Some(smem)) if gmem > smem => checks.push(doctor_check(
            CheckStatus::Fail,
            stage_check_name(stage),
            format!(
                "Gaussian %Mem={} exceeds scheduler memory {}",
                gaussian_mem, scheduler_mem
            ),
        )),
        (Some(_), Some(_)) => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!(
                "Gaussian %Mem={} is within scheduler memory {}",
                gaussian_mem, scheduler_mem
            ),
        )),
        _ => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!(
                "Gaussian memory configured as %Mem={} with scheduler memory {}",
                gaussian_mem, scheduler_mem
            ),
        )),
    }
}

fn check_gaussian_genecp_template(
    stage: &ProjectStage,
    options: &RunOptions,
    template: Option<&str>,
    checks: &mut Vec<DoctorCheck>,
) {
    // Gaussian GenECP mistakes are easy to miss before submitting a long job.
    // The project doctor catches the common anti-pattern where SDD/ECP is
    // accidentally assigned to light elements while checking staged configs.
    if !gaussian_uses_genecp(options, template) {
        return;
    }
    let section_text = gaussian_genecp_section_text(options, template);
    if section_text.trim().is_empty() {
        checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            "Gaussian GenECP route detected, but no extra_sections or static basis/ECP section was found",
        ));
        return;
    }
    let groups = gaussian_sdd_or_ecp_groups(&section_text);
    if groups.is_empty() {
        checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            "Gaussian GenECP route detected, but no SDD/ECP element group was recognized",
        ));
        return;
    }
    let mut light = BTreeSet::new();
    for group in groups {
        for symbol in group {
            if is_period_1_to_3(&symbol) {
                light.insert(symbol);
            }
        }
    }
    if light.is_empty() {
        checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            "Gaussian GenECP SDD/ECP groups contain only period >= 4 elements",
        ));
    } else {
        checks.push(doctor_check(
            CheckStatus::Fail,
            stage_check_name(stage),
            format!(
                "Gaussian GenECP SDD/ECP group includes 1-3 period element(s): {}",
                light.into_iter().collect::<Vec<_>>().join(", ")
            ),
        ));
    }
}

fn gaussian_uses_genecp(options: &RunOptions, template: Option<&str>) -> bool {
    options
        .gaussian_route
        .to_ascii_lowercase()
        .contains("genecp")
        || template
            .map(|text| text.to_ascii_lowercase().contains("genecp"))
            .unwrap_or(false)
}

fn gaussian_genecp_section_text(options: &RunOptions, template: Option<&str>) -> String {
    let mut text = String::new();
    let extra_sections = options.gaussian_extra_sections.trim();
    if !extra_sections.is_empty() {
        text.push_str(extra_sections);
        text.push('\n');
    }
    if let Some(template) = template {
        if let Some((_, after_coordinates)) = template.split_once("{coordinates}") {
            let static_sections = after_coordinates.replace("{extra_sections}", "");
            let static_sections = static_sections.trim();
            if !static_sections.is_empty() {
                text.push_str(static_sections);
                text.push('\n');
            }
        }
    }
    text
}

fn gaussian_sdd_or_ecp_groups(text: &str) -> Vec<Vec<String>> {
    // Gaussian basis/ECP sections are free-form enough that a full parser would
    // be heavy for doctor. This small scanner recognizes element group headers
    // like "C H O 0" and records the group only when the following block refers
    // to SDD or ECP.
    let mut groups = Vec::new();
    let mut current_symbols: Option<Vec<String>> = None;
    let mut current_block = Vec::new();
    for line in text.lines() {
        if let Some(symbols) = gaussian_element_group_header(line) {
            flush_gaussian_genecp_group(&mut groups, &mut current_symbols, &mut current_block);
            current_symbols = Some(symbols);
        } else if current_symbols.is_some() {
            current_block.push(line.to_string());
        }
    }
    flush_gaussian_genecp_group(&mut groups, &mut current_symbols, &mut current_block);
    groups
}

fn flush_gaussian_genecp_group(
    groups: &mut Vec<Vec<String>>,
    current_symbols: &mut Option<Vec<String>>,
    current_block: &mut Vec<String>,
) {
    let Some(symbols) = current_symbols.take() else {
        return;
    };
    if gaussian_block_uses_sdd_or_ecp(current_block) {
        groups.push(symbols);
    }
    current_block.clear();
}

fn gaussian_block_uses_sdd_or_ecp(lines: &[String]) -> bool {
    let joined = lines.join(" ");
    joined
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .any(|token| token.eq_ignore_ascii_case("sdd") || token.eq_ignore_ascii_case("ecp"))
}

fn gaussian_element_group_header(line: &str) -> Option<Vec<String>> {
    let tokens = line.split_whitespace().collect::<Vec<_>>();
    if tokens.len() < 2 || tokens.last().copied() != Some("0") {
        return None;
    }
    let mut symbols = Vec::new();
    for token in &tokens[..tokens.len() - 1] {
        let symbol = normalize_known_element_symbol(token)?;
        symbols.push(symbol);
    }
    Some(symbols)
}

fn normalize_known_element_symbol(raw: &str) -> Option<String> {
    let cleaned = raw.trim_matches(|ch: char| ch == ',' || ch == ';');
    if cleaned.is_empty() || !cleaned.chars().all(|ch| ch.is_ascii_alphabetic()) {
        return None;
    }
    let mut chars = cleaned.chars();
    let first = chars.next()?.to_ascii_uppercase();
    let rest = chars.as_str().to_ascii_lowercase();
    let symbol = format!("{}{}", first, rest);
    if is_known_element(&symbol) {
        Some(symbol)
    } else {
        None
    }
}

// Templates and task files are hand-edited, so these reads must tolerate what
// Notepad saves, or a check would silently skip a file that runs fine.
fn read_project_text(path: &Path) -> std::io::Result<String> {
    read_user_text(path).map(|decoded| decoded.text)
}

fn is_period_1_to_3(symbol: &str) -> bool {
    const PERIOD_1_TO_3: &str = "H He Li Be B C N O F Ne Na Mg Al Si P S Cl Ar";
    PERIOD_1_TO_3
        .split_whitespace()
        .any(|known| known == symbol)
}

fn is_known_element(symbol: &str) -> bool {
    const ELEMENTS: &str = "H He Li Be B C N O F Ne Na Mg Al Si P S Cl Ar K Ca Sc Ti V Cr Mn Fe Co Ni Cu Zn Ga Ge As Se Br Kr Rb Sr Y Zr Nb Mo Tc Ru Rh Pd Ag Cd In Sn Sb Te I Xe Cs Ba La Ce Pr Nd Pm Sm Eu Gd Tb Dy Ho Er Tm Yb Lu Hf Ta W Re Os Ir Pt Au Hg Tl Pb Bi Po At Rn Fr Ra Ac Th Pa U Np Pu Am Cm Bk Cf Es Fm Md No Lr Rf Db Sg Bh Hs Mt Ds Rg Cn Nh Fl Mc Lv Ts Og";
    ELEMENTS.split_whitespace().any(|known| known == symbol)
}

fn check_orca_resource_settings(
    root: &Path,
    stage: &ProjectStage,
    options: &RunOptions,
    checks: &mut Vec<DoctorCheck>,
) {
    // ORCA memory is per-core via %maxcore, while schedulers usually reserve a
    // total memory value. Keep the comparison close to the template checks so
    // collaborators can update resource semantics in one place.
    let template = options
        .orca_template
        .as_deref()
        .and_then(|path| read_project_template(root, path, stage, "orca template", checks));
    if let Some(template) = template.as_deref() {
        check_orca_pal_template(stage, options, template, checks);
        check_orca_maxcore(stage, options, template, checks);
    } else {
        if let Some(pal) = options.orca_pal {
            checks.push(doctor_check(
                CheckStatus::Ok,
                stage_check_name(stage),
                format!("generated ORCA input writes %pal nprocs {}", pal),
            ));
        }
        check_orca_maxcore(stage, options, &options.orca_blocks, checks);
    }
}

fn check_orca_pal_template(
    stage: &ProjectStage,
    options: &RunOptions,
    template: &str,
    checks: &mut Vec<DoctorCheck>,
) {
    let marker = template_contains_marker(template, "pal");
    let literal = orca_pal_nprocs(template);
    match (options.orca_pal, marker, literal) {
        (Some(pal), true, _) => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!("ORCA %pal uses {{pal}} = {}", pal),
        )),
        (Some(pal), false, Some(literal)) if literal == pal => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!("ORCA template literal %pal nprocs {} matches config", literal),
        )),
        (Some(pal), false, Some(literal)) => checks.push(doctor_check(
            CheckStatus::Fail,
            stage_check_name(stage),
            format!(
                "ORCA template literal %pal nprocs {} differs from configured {}; use {{pal}} or make them equal",
                literal,
                pal
            ),
        )),
        (Some(pal), false, None) => checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            format!(
                "ORCA pal={} is configured, but template has no {{pal}} or %pal nprocs",
                pal
            ),
        )),
        (None, true, _) => checks.push(doctor_check(
            CheckStatus::Fail,
            stage_check_name(stage),
            "ORCA template uses {pal}, but no cores_per_job or orca.pal is configured",
        )),
        (None, false, Some(literal)) => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!("ORCA template uses literal %pal nprocs {}", literal),
        )),
        (None, false, None) => checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            "ORCA input has no %pal nprocs; it will use ORCA defaults",
        )),
    }
}

fn check_orca_maxcore(
    stage: &ProjectStage,
    options: &RunOptions,
    text: &str,
    checks: &mut Vec<DoctorCheck>,
) {
    let maxcore = orca_maxcore_mb(text).or_else(|| orca_maxcore_mb(&options.orca_blocks));
    let Some(scheduler_mem) = options.scheduler_mem.as_deref() else {
        if let Some(maxcore) = maxcore {
            checks.push(doctor_check(
                CheckStatus::Ok,
                stage_check_name(stage),
                format!("ORCA %maxcore {} MB is set", maxcore),
            ));
        }
        return;
    };
    let Some(maxcore) = maxcore else {
        checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            format!(
                "scheduler memory is {}, but ORCA input has no %maxcore",
                scheduler_mem
            ),
        ));
        return;
    };
    let Some(pal) = options.orca_pal else {
        checks.push(doctor_check(
            CheckStatus::Warn,
            stage_check_name(stage),
            format!(
                "ORCA %maxcore {} MB is set, but pal/nprocs is unknown for scheduler memory comparison",
                maxcore
            ),
        ));
        return;
    };
    match parse_memory_mb(scheduler_mem) {
        Some(scheduler_mb) if (maxcore as f64) * (pal as f64) > scheduler_mb => {
            checks.push(doctor_check(
                CheckStatus::Fail,
                stage_check_name(stage),
                format!(
                    "ORCA %maxcore {} MB * pal {} exceeds scheduler memory {}",
                    maxcore, pal, scheduler_mem
                ),
            ))
        }
        Some(_) => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!(
                "ORCA %maxcore {} MB * pal {} fits scheduler memory {}",
                maxcore, pal, scheduler_mem
            ),
        )),
        None => checks.push(doctor_check(
            CheckStatus::Ok,
            stage_check_name(stage),
            format!(
                "ORCA %maxcore {} MB with pal {} and scheduler memory {}",
                maxcore, pal, scheduler_mem
            ),
        )),
    }
}

fn read_project_template(
    root: &Path,
    path: &Path,
    stage: &ProjectStage,
    label: &str,
    checks: &mut Vec<DoctorCheck>,
) -> Option<String> {
    let resolved = project_resolve_path(root, path);
    match read_project_text(&resolved) {
        Ok(text) => Some(text),
        Err(err) => {
            checks.push(doctor_check(
                CheckStatus::Fail,
                stage_check_name(stage),
                format!("failed to read {} {}: {}", label, resolved.display(), err),
            ));
            None
        }
    }
}

fn template_contains_marker(template: &str, marker: &str) -> bool {
    template.contains(&format!("{{{}}}", marker))
}

fn gaussian_link0_value(template: &str, keys: &[&str]) -> Option<String> {
    for line in template.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix('%') else {
            continue;
        };
        let rest = rest.trim_start();
        let (seen_key, value) = match rest.split_once('=') {
            Some((seen_key, value)) => (seen_key.trim(), value.trim()),
            None => {
                let mut parts = rest.splitn(2, char::is_whitespace);
                let seen_key = parts.next().unwrap_or("").trim();
                let value = parts.next().unwrap_or("").trim();
                (seen_key, value)
            }
        };
        if keys.iter().any(|key| seen_key.eq_ignore_ascii_case(key)) {
            return Some(value.to_string());
        }
    }
    None
}

fn orca_pal_nprocs(template: &str) -> Option<usize> {
    for line in template.lines() {
        let tokens = line.split_whitespace().collect::<Vec<_>>();
        if tokens
            .first()
            .map(|token| token.eq_ignore_ascii_case("%pal"))
            .unwrap_or(false)
        {
            for pair in tokens.windows(2) {
                if pair[0].eq_ignore_ascii_case("nprocs") {
                    if let Ok(value) = pair[1].parse::<usize>() {
                        return Some(value);
                    }
                }
            }
        }
    }
    None
}

fn orca_maxcore_mb(template: &str) -> Option<usize> {
    for line in template.lines() {
        let tokens = line.split_whitespace().collect::<Vec<_>>();
        if tokens
            .first()
            .map(|token| token.eq_ignore_ascii_case("%maxcore"))
            .unwrap_or(false)
            && tokens.len() >= 2
        {
            if let Ok(value) = tokens[1].parse::<usize>() {
                return Some(value);
            }
        }
    }
    None
}

fn memory_values_match(left: &str, right: &str) -> bool {
    match (parse_memory_mb(left), parse_memory_mb(right)) {
        (Some(lhs), Some(rhs)) => (lhs - rhs).abs() < 1e-6,
        _ => left.trim().eq_ignore_ascii_case(right.trim()),
    }
}

fn parse_memory_mb(raw: &str) -> Option<f64> {
    // Accept the small unit vocabulary used by Gaussian, ORCA, and scheduler
    // recipes here. Unknown units return None so the doctor can still report
    // the raw values without pretending to compare incompatible quantities.
    let compact = raw
        .trim()
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .collect::<String>();
    if compact.is_empty() {
        return None;
    }
    let split_at = compact
        .find(|ch: char| !(ch.is_ascii_digit() || ch == '.'))
        .unwrap_or(compact.len());
    let value = compact[..split_at].parse::<f64>().ok()?;
    let unit = compact[split_at..].trim().to_ascii_uppercase();
    let factor = match unit.as_str() {
        "" | "M" | "MB" => 1.0,
        "G" | "GB" => 1024.0,
        "K" | "KB" => 1.0 / 1024.0,
        "T" | "TB" => 1024.0 * 1024.0,
        _ => return None,
    };
    Some(value * factor)
}
