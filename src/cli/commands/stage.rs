use crate::cli::commands::generate::cmd_generate;
use crate::cli::commands::isostat::cmd_isostat;
use crate::cli::commands::thermo::cmd_thermo;
use crate::cli::commands::workflow::{
    parse_workflow_args, run_workflow, WorkflowArgs, WorkflowCaller,
};
use crate::cli::help::print_stage_help;
use crate::cli::output::format_frame_indices;
use crate::cli::parse::{
    parse_generate_stage_command, parse_value, parse_workflow_source, GenerateStageKind,
    WorkflowSource,
};
use crate::cli::project_doctor::missing_stage_input_hint;
use sayuki_core::{Result, SayukiError};
use sayuki_engine::config::SayukiConfig;
use sayuki_engine::generate::{GenmerOptions, GentorOptions};
use sayuki_engine::project::{load_project, ProjectDefinition, ProjectStage};
use sayuki_engine::run::{
    cleanup_run_workdirs, default_cleanup_statuses, diagnose_log, frame_failures, inspect_run,
    inspect_table, is_failed_status, parse_cleanup_status_list, parse_frame_list,
    parse_run_scheduler, query_scheduler_queue_state, read_scheduler_state,
    request_frame_cancellation, submit_stage_job, write_restart_geometry, FailureRemedy,
    FrameFailureGroup, RunBackend, RunCleanupAction, RunCleanupOptions, RunCleanupStatus,
    RunInspectSummary, RunScheduler, StageJobOptions, CANCELLED_STATUS, LOST_STATUS,
    PENDING_STATUS, RUNNING_STATUS,
};
use sayuki_engine::sample::SampleOptions;
use sayuki_engine::thermo::{
    imaginary_frequency_warning, parse_thermo_log, ThermoEngine, ThermoOptions,
};
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

// Stage commands are a project-file orchestration layer. They translate
// `sayuki.project.toml` stage entries into existing command wrappers, but they
// must not duplicate workflow/run/generate/thermo behavior. Keeping this module
// as a thin dispatcher makes project execution easier to reason about and keeps
// failed/retry handling tied to the same workflow parser used by normal users.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum StageAction {
    List,
    DryRun,
    Run,
    Submit,
    Collect,
    Status,
    Failed,
    Log,
    Retry,
    Stop,
    Clean,
    Archive,
}

impl StageAction {
    fn name(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::DryRun => "dry-run",
            Self::Run => "run",
            Self::Submit => "submit",
            Self::Collect => "collect",
            Self::Status => "status",
            Self::Failed => "failed",
            Self::Log => "log",
            Self::Retry => "retry",
            Self::Stop => "stop",
            Self::Clean => "clean",
            Self::Archive => "archive",
        }
    }
}

const STANDARD_FINAL_STAGE_CHAIN: &[&str] =
    &["gaussian-thermo", "combine-free-energy", "final-isostat"];

#[derive(Clone, Debug)]
struct StageOptions {
    action: StageAction,
    stage_name: Option<String>,
    project_path: PathBuf,
    retry_failed: bool,
    retry_from_last_geometry: bool,
    log_frame: Option<usize>,
    log_lines: usize,
    log_path_only: bool,
    collect_allow_failed: bool,
    stop_frames: Vec<usize>,
    query_scheduler: bool,
    cleanup_force: bool,
    cleanup_statuses: BTreeSet<RunCleanupStatus>,
    cleanup_archive_dir: Option<PathBuf>,
    cleanup_older_than: Option<Duration>,
    cleanup_include_active: bool,
}

fn is_cleanup_action(action: StageAction) -> bool {
    matches!(action, StageAction::Clean | StageAction::Archive)
}

fn is_action_specific_option(option: &str) -> bool {
    matches!(
        option,
        "--no-query"
            | "--allow-failed"
            | "--path-only"
            | "--lines"
            | "--force"
            | "--dry-run"
            | "--preview"
            | "--include-active"
            | "--status"
            | "--statuses"
            | "--failed"
            | "--from-last-geometry"
            | "--cancelled"
            | "--canceled"
            | "--lost"
            | "--missing-result"
            | "--missing"
            | "--ok"
            | "--done"
            | "--all"
            | "--bad"
            | "--abnormal"
            | "--archive-dir"
            | "--older-than"
            | "--frame"
            | "--frames"
    )
}

fn invalid_action_option(action: StageAction, option: &str) -> SayukiError {
    if matches!(option, "--dry-run" | "--preview")
        && matches!(action, StageAction::Run | StageAction::Submit)
    {
        return SayukiError::new(format!(
            "{} is not valid with stage {}; use `sayukiclus plan <stage>` to preview without executing",
            option,
            action.name()
        ));
    }
    SayukiError::new(format!(
        "{} is not valid with stage {}",
        option,
        action.name()
    ))
}

fn parse_stage_args(args: &[String]) -> Result<StageOptions> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        print_stage_help();
        std::process::exit(0);
    }
    let action = match args[0].as_str() {
        "list" | "ls" => StageAction::List,
        "plan" | "dry-run" | "dryrun" => StageAction::DryRun,
        "run" => StageAction::Run,
        "submit" => StageAction::Submit,
        "collect" => StageAction::Collect,
        "status" | "inspect" => StageAction::Status,
        "failed" | "failures" => StageAction::Failed,
        "log" | "logs" => StageAction::Log,
        "retry" | "rerun" => StageAction::Retry,
        "stop" | "cancel" => StageAction::Stop,
        "clean" | "cleanup" => StageAction::Clean,
        "archive" => StageAction::Archive,
        other => {
            return Err(SayukiError::new(format!(
                "unknown stage subcommand: {}",
                other
            )))
        }
    };

    let mut project_path = PathBuf::from("sayuki.project.toml");
    let mut stage_name = None;
    let mut retry_failed = false;
    let mut retry_from_last_geometry = false;
    let mut log_frame = None;
    let mut log_lines = 80usize;
    let mut log_path_only = false;
    let mut collect_allow_failed = false;
    let mut stop_frames = Vec::new();
    let mut query_scheduler = true;
    let mut cleanup_force = false;
    let mut cleanup_statuses = default_cleanup_statuses();
    let mut cleanup_statuses_explicit = false;
    let mut cleanup_archive_dir = None;
    let mut cleanup_older_than = None;
    let mut cleanup_include_active = false;
    let mut index = 1usize;
    // Each action-specific option is accepted only in its guarded match arm.
    // The recognized-option fallback below is intentional: silently retaining
    // an unrelated flag can turn a requested preview into real stage execution.
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_stage_help();
                std::process::exit(0);
            }
            "-p" | "--project" => {
                project_path = PathBuf::from(parse_value(args, &mut index, "--project")?);
            }
            "--no-query" if matches!(action, StageAction::Status | StageAction::Failed) => {
                query_scheduler = false;
            }
            "--path-only" if action == StageAction::Log => log_path_only = true,
            "--allow-failed" if action == StageAction::Collect => collect_allow_failed = true,
            "--lines" if action == StageAction::Log => {
                let raw = parse_value(args, &mut index, "--lines")?;
                log_lines = raw.parse::<usize>().map_err(|_| {
                    SayukiError::new(format!(
                        "--lines expects a positive line count, got {}",
                        raw
                    ))
                })?;
                if log_lines == 0 {
                    return Err(SayukiError::new("--lines expects at least 1 line"));
                }
            }
            "--force" if is_cleanup_action(action) => cleanup_force = true,
            "--dry-run" | "--preview" if is_cleanup_action(action) => cleanup_force = false,
            "--include-active" if is_cleanup_action(action) => cleanup_include_active = true,
            "--status" | "--statuses" if is_cleanup_action(action) => {
                set_cleanup_statuses(
                    &mut cleanup_statuses,
                    &mut cleanup_statuses_explicit,
                    parse_cleanup_status_list(&parse_value(args, &mut index, "--status")?)?,
                );
            }
            "--failed" if is_cleanup_action(action) => {
                set_cleanup_status(
                    &mut cleanup_statuses,
                    &mut cleanup_statuses_explicit,
                    RunCleanupStatus::Failed,
                );
            }
            "--cancelled" | "--canceled"
                if matches!(action, StageAction::Clean | StageAction::Archive) =>
            {
                set_cleanup_status(
                    &mut cleanup_statuses,
                    &mut cleanup_statuses_explicit,
                    RunCleanupStatus::Cancelled,
                );
            }
            "--lost" if matches!(action, StageAction::Clean | StageAction::Archive) => {
                set_cleanup_status(
                    &mut cleanup_statuses,
                    &mut cleanup_statuses_explicit,
                    RunCleanupStatus::Lost,
                );
            }
            "--missing-result" | "--missing"
                if matches!(action, StageAction::Clean | StageAction::Archive) =>
            {
                set_cleanup_status(
                    &mut cleanup_statuses,
                    &mut cleanup_statuses_explicit,
                    RunCleanupStatus::MissingResult,
                );
            }
            "--ok" | "--done" if matches!(action, StageAction::Clean | StageAction::Archive) => {
                set_cleanup_status(
                    &mut cleanup_statuses,
                    &mut cleanup_statuses_explicit,
                    RunCleanupStatus::Ok,
                );
            }
            "--all" if matches!(action, StageAction::Clean | StageAction::Archive) => {
                set_cleanup_statuses(
                    &mut cleanup_statuses,
                    &mut cleanup_statuses_explicit,
                    parse_cleanup_status_list("all")?,
                );
            }
            "--bad" | "--abnormal"
                if matches!(action, StageAction::Clean | StageAction::Archive) =>
            {
                set_cleanup_statuses(
                    &mut cleanup_statuses,
                    &mut cleanup_statuses_explicit,
                    parse_cleanup_status_list("bad")?,
                );
            }
            "--archive-dir" if action == StageAction::Archive => {
                cleanup_archive_dir = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--archive-dir",
                )?));
            }
            "--older-than" if is_cleanup_action(action) => {
                let raw = parse_value(args, &mut index, "--older-than")?;
                let days = raw.parse::<u64>().map_err(|_| {
                    SayukiError::new(format!(
                        "--older-than expects a positive day count, got {}",
                        raw
                    ))
                })?;
                if days == 0 {
                    return Err(SayukiError::new("--older-than expects at least 1 day"));
                }
                cleanup_older_than = Some(Duration::from_secs(days.saturating_mul(24 * 60 * 60)));
            }
            "--failed" if action == StageAction::Retry => retry_failed = true,
            "--from-last-geometry" if action == StageAction::Retry => {
                retry_from_last_geometry = true;
            }
            "--frame" if action == StageAction::Stop => {
                let raw = parse_value(args, &mut index, "--frame")?;
                let value = raw.parse::<usize>().map_err(|_| {
                    SayukiError::new(format!(
                        "--frame expects a 1-based frame number, got {}",
                        raw
                    ))
                })?;
                if value == 0 {
                    return Err(SayukiError::new("--frame uses 1-based frame numbers"));
                }
                stop_frames.push(value);
            }
            "--frames" if action == StageAction::Stop => {
                stop_frames.extend(parse_frame_list(&parse_value(
                    args, &mut index, "--frames",
                )?)?);
            }
            option if is_action_specific_option(option) => {
                return Err(invalid_action_option(action, option));
            }
            other if !other.starts_with('-') && stage_name.is_none() => {
                stage_name = Some(other.to_string());
            }
            other
                if action == StageAction::Log && !other.starts_with('-') && log_frame.is_none() =>
            {
                let frame = other.parse::<usize>().map_err(|_| {
                    SayukiError::new(format!(
                        "stage log expects a 1-based frame number after the stage name, got {}",
                        other
                    ))
                })?;
                if frame == 0 {
                    return Err(SayukiError::new("stage log uses 1-based frame numbers"));
                }
                log_frame = Some(frame);
            }
            other => return Err(SayukiError::new(format!("unknown stage option: {}", other))),
        }
        index += 1;
    }

    if action != StageAction::List && stage_name.is_none() {
        return Err(SayukiError::new(format!(
            "stage {} requires a stage name",
            args[0]
        )));
    }
    if action == StageAction::Retry && !retry_failed {
        return Err(SayukiError::new(
            "stage retry currently requires --failed so the selected frame set is explicit",
        ));
    }
    if action == StageAction::Stop && stop_frames.is_empty() {
        return Err(SayukiError::new(
            "stage stop requires --frame N or --frames LIST",
        ));
    }
    if action == StageAction::Log && log_frame.is_none() {
        return Err(SayukiError::new(
            "stage log requires a frame number, for example: sayukiclus stage log gaussian-optfreq 37",
        ));
    }

    Ok(StageOptions {
        action,
        stage_name,
        project_path,
        retry_failed,
        retry_from_last_geometry,
        log_frame,
        log_lines,
        log_path_only,
        collect_allow_failed,
        stop_frames,
        query_scheduler,
        cleanup_force,
        cleanup_statuses,
        cleanup_archive_dir,
        cleanup_older_than,
        cleanup_include_active,
    })
}

fn set_cleanup_status(
    statuses: &mut BTreeSet<RunCleanupStatus>,
    explicit: &mut bool,
    status: RunCleanupStatus,
) {
    if !*explicit {
        statuses.clear();
        *explicit = true;
    }
    statuses.insert(status);
}

fn set_cleanup_statuses(
    statuses: &mut BTreeSet<RunCleanupStatus>,
    explicit: &mut bool,
    new_statuses: BTreeSet<RunCleanupStatus>,
) {
    if !*explicit {
        statuses.clear();
        *explicit = true;
    }
    statuses.extend(new_statuses);
}

pub(crate) fn cmd_stage(args: &[String]) -> Result<()> {
    let options = parse_stage_args(args)?;
    let project = load_project(&options.project_path)?;
    if options.action == StageAction::List {
        print_stage_list(&project.stages);
        return Ok(());
    }

    let stage_name = options
        .stage_name
        .as_deref()
        .expect("stage name is required for non-list actions");
    let stage = project.stage(stage_name).cloned();
    let previous_dir = env::current_dir()?;
    env::set_current_dir(&project.root_dir)?;
    let result = match stage {
        Ok(stage) => run_project_stage(&project, &stage, &options),
        Err(err) => {
            if let Some(chain) = project_stage_chain(stage_name) {
                run_project_stage_chain(&project, stage_name, chain, &options)
            } else {
                Err(err)
            }
        }
    };
    let restore = env::set_current_dir(previous_dir);
    match (result, restore) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(err), _) => Err(err),
        (Ok(()), Err(err)) => Err(err.into()),
    }
}

fn project_stage_chain(name: &str) -> Option<&'static [&'static str]> {
    match name {
        "final" | "standard-free-energy" | "free-energy" => Some(STANDARD_FINAL_STAGE_CHAIN),
        _ => None,
    }
}

fn run_project_stage_chain(
    project: &ProjectDefinition,
    chain_name: &str,
    stage_names: &[&str],
    options: &StageOptions,
) -> Result<()> {
    let action = options.action;
    if !matches!(action, StageAction::DryRun | StageAction::Run) {
        return Err(SayukiError::new(format!(
            "stage {} is a local chain; use stage dry-run {} or stage run {}",
            chain_name, chain_name, chain_name
        )));
    }
    if options.retry_failed {
        return Err(SayukiError::new(format!(
            "stage {} does not support --failed; retry failed frames on the scheduler stage first",
            chain_name
        )));
    }
    println!("Stage chain {}: {}", chain_name, stage_names.join(" -> "));
    for stage_name in stage_names {
        let stage = project.stage(stage_name)?;
        run_project_stage(project, stage, options)?;
    }
    Ok(())
}

fn print_stage_list(stages: &[ProjectStage]) {
    println!("NAME CONFIG COMMAND SCHEDULER SUMMARY");
    for stage in stages {
        println!(
            "{} {} {} {} {}",
            stage.name,
            stage.config_path.display(),
            stage.command,
            stage.scheduler.as_deref().unwrap_or("-"),
            stage.summary
        );
    }
}

#[derive(Clone, Debug)]
pub(crate) struct ProjectStatusRow {
    pub(crate) stage: String,
    pub(crate) command: String,
    pub(crate) scheduler: String,
    pub(crate) job: String,
    pub(crate) queue: String,
    pub(crate) frames: String,
    pub(crate) output: String,
    pub(crate) next: String,
    pub(crate) counts: Option<StageFrameCounts>,
    // True when the stage runs a chemistry program, as opposed to post-processing
    // that finishes in moments.
    pub(crate) computes: bool,
    // Why the stage stopped, when its job ended without doing its work.
    pub(crate) notice: Option<String>,
}

// The `frames` column is display text. The guided menu has to compare these
// numbers, so they travel beside it instead of being parsed back out.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct StageFrameCounts {
    pub(crate) total: usize,
    pub(crate) ok: usize,
    pub(crate) failed: usize,
    pub(crate) active: usize,
}

// Project status is the production overview surface. It intentionally reads
// durable project/task files plus local run records, but it does not execute
// stages and it does not require users to know the nested `.sayukiclus/...`
// layout. `stage list` remains the plain index; this view answers "what should
// I do next?" for every stage in one screen.
pub(crate) fn cmd_project_status(project_path: PathBuf, query_scheduler: bool) -> Result<()> {
    let project = load_project(&project_path)?;
    let previous_dir = env::current_dir()?;
    env::set_current_dir(&project.root_dir)?;
    let result = {
        print_project_status(&project, query_scheduler);
        Ok(())
    };
    let restore = env::set_current_dir(previous_dir);
    match (result, restore) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(err), _) => Err(err),
        (Ok(()), Err(err)) => Err(err.into()),
    }
}

// Callers must already be in the project root: stage paths are relative to it.
pub(crate) fn project_status_rows(
    project: &ProjectDefinition,
    query_scheduler: bool,
) -> Vec<ProjectStatusRow> {
    project
        .stages
        .iter()
        .map(|stage| project_status_row(stage, query_scheduler))
        .collect()
}

fn print_project_status(project: &ProjectDefinition, query_scheduler: bool) {
    println!("STAGE COMMAND SCHED JOB QUEUE FRAMES OUTPUT NEXT");
    let rows = project_status_rows(project, query_scheduler);
    for row in &rows {
        println!(
            "{:<22} {:<16} {:<7} {:<12} {:<8} {:<42} {:<8} {}",
            row.stage,
            row.command,
            row.scheduler,
            row.job,
            row.queue,
            row.frames,
            row.output,
            row.next
        );
    }
    // These lines follow the table, whose columns wrappers may parse, and appear
    // only for a stage whose job ended without doing its work.
    for notice in rows.iter().filter_map(|row| row.notice.as_ref()) {
        println!("{}", notice);
    }
}

fn project_status_row(stage: &ProjectStage, query_scheduler: bool) -> ProjectStatusRow {
    match project_status_row_inner(stage, query_scheduler) {
        Ok(row) => row,
        Err(_) => ProjectStatusRow {
            stage: stage.name.clone(),
            command: stage.command.clone(),
            scheduler: stage.scheduler.clone().unwrap_or_else(|| "-".to_string()),
            job: "-".to_string(),
            queue: "-".to_string(),
            frames: "unknown".to_string(),
            output: "unknown".to_string(),
            next: "inspect".to_string(),
            counts: None,
            computes: false,
            notice: None,
        },
    }
}

fn project_status_row_inner(
    stage: &ProjectStage,
    query_scheduler: bool,
) -> Result<ProjectStatusRow> {
    let config = SayukiConfig::load(&stage.config_path)?;
    let command = stage.command.split_whitespace().collect::<Vec<_>>();
    let source = if command.as_slice() == ["workflow"] {
        parse_workflow_source(
            &config
                .workflow_source()?
                .unwrap_or_else(|| "run".to_string()),
        )?
    } else {
        WorkflowSource::Isostat
    };
    if command.as_slice() == ["workflow"] && source == WorkflowSource::Run {
        return workflow_run_project_status(stage, &config, query_scheduler);
    }
    if command.as_slice() == ["workflow"] && source == WorkflowSource::Sample {
        return workflow_sample_project_status(stage, &config, query_scheduler);
    }

    let output_path = primary_output_path(stage, &config, source)?;
    let output = output_state(output_path.as_deref()).to_string();
    let next = if output == "ok" { "done" } else { "plan" };
    Ok(ProjectStatusRow {
        stage: stage.name.clone(),
        command: stage.command.clone(),
        scheduler: configured_scheduler(stage, &config)?.unwrap_or_else(|| "-".to_string()),
        job: "-".to_string(),
        queue: "-".to_string(),
        frames: "-".to_string(),
        output,
        next: next.to_string(),
        counts: None,
        computes: false,
        notice: None,
    })
}

// A sample stage has no frames to count, so the job record and the output file
// are all there is to read. Only a queue state that says the job has ended turns
// a missing output into a problem: when the queue cannot be asked, the job may
// well still be running, and offering to start it again would race it.
fn workflow_sample_project_status(
    stage: &ProjectStage,
    config: &SayukiConfig,
    query_scheduler: bool,
) -> Result<ProjectStatusRow> {
    let configured = configured_scheduler(stage, config)?;
    let output_path = primary_output_path(stage, config, WorkflowSource::Sample)?;
    let output = output_state(output_path.as_deref()).to_string();
    let work_root = config_path_value(config, "sample", &["work_dir", "workdir", "work_root"])?;
    let job_status = scheduler_job_status(
        work_root.as_deref(),
        configured.as_deref().unwrap_or("-"),
        query_scheduler,
    )?;
    let schedulable = configured
        .as_deref()
        .and_then(|name| parse_run_scheduler(name).ok())
        .is_some_and(|scheduler| scheduler != RunScheduler::Local);
    let job_ended = output != "ok" && job_status.job != "-" && queue_has_ended(&job_status.queue);
    let notice = work_root
        .as_deref()
        .filter(|_| job_ended)
        .map(|root| job_ended_notice(&stage.name, root, &job_status.job, "wrote no output"));
    let next = if output == "ok" {
        "done"
    } else if job_ended {
        "inspect"
    } else if job_status.job != "-" {
        "wait"
    } else if schedulable {
        "submit"
    } else {
        "plan"
    };
    Ok(ProjectStatusRow {
        stage: stage.name.clone(),
        command: stage.command.clone(),
        scheduler: job_status.scheduler,
        job: job_status.job,
        queue: job_status.queue,
        frames: "-".to_string(),
        output,
        next: next.to_string(),
        counts: None,
        computes: true,
        notice,
    })
}

fn workflow_run_project_status(
    stage: &ProjectStage,
    config: &SayukiConfig,
    query_scheduler: bool,
) -> Result<ProjectStatusRow> {
    let scheduler = configured_scheduler(stage, config)?.unwrap_or_else(|| "local".to_string());
    let output_path = primary_output_path(stage, config, WorkflowSource::Run)?;
    let work_root = config_path_value(config, "run", &["work_dir", "workdir", "work_root"])?;
    let Some(work_root) = work_root else {
        return Ok(ProjectStatusRow {
            stage: stage.name.clone(),
            command: stage.command.clone(),
            scheduler,
            job: "-".to_string(),
            queue: "-".to_string(),
            frames: "not-started".to_string(),
            output: output_state(output_path.as_deref()).to_string(),
            next: "plan".to_string(),
            counts: None,
            computes: true,
            notice: None,
        });
    };

    let job_status = scheduler_job_status(Some(&work_root), &scheduler, query_scheduler)?;
    let output = output_state(output_path.as_deref()).to_string();
    let uncollected = submitted_since_last_collect(&work_root);

    let Ok(summary) = inspect_run(&work_root) else {
        let next = if job_status.scheduler == "local" {
            "plan"
        } else {
            "submit"
        };
        return Ok(ProjectStatusRow {
            stage: stage.name.clone(),
            command: stage.command.clone(),
            scheduler: job_status.scheduler,
            job: job_status.job,
            queue: job_status.queue,
            frames: "not-started".to_string(),
            output,
            next: next.to_string(),
            counts: None,
            computes: true,
            notice: None,
        });
    };
    let mut counts = frame_status_counts(&summary);
    let unstarted = unstarted_frame_indices(&summary, &job_status.queue).len();
    counts.pending -= unstarted;
    counts.never_started = unstarted;
    let notice = (unstarted > 0).then(|| {
        job_ended_notice(
            &stage.name,
            &work_root,
            &job_status.job,
            &format!("ended before {} frame(s) started", unstarted),
        )
    });
    Ok(ProjectStatusRow {
        stage: stage.name.clone(),
        command: stage.command.clone(),
        scheduler: job_status.scheduler,
        job: job_status.job,
        queue: job_status.queue,
        frames: frame_counts_text(&counts),
        output: output.clone(),
        next: next_for_run_stage(&counts, &output, uncollected),
        counts: Some(StageFrameCounts {
            total: counts.total,
            ok: counts.ok,
            failed: counts.failed + counts.cancelled + counts.lost + counts.never_started,
            active: counts.running + counts.pending,
        }),
        computes: true,
        notice,
    })
}

pub(crate) fn queue_has_ended(queue: &str) -> bool {
    matches!(queue, "completed" | "failed" | "cancelled" | "not-in-queue")
}

// A pending frame has no status file and no heartbeat, so its worker never ran. While
// the job is queued that is normal; once the job has left the queue nothing will
// start it, and the usual cause is a failure before the worker, such as a prelude
// command this machine lacks. This reading depends on the queue, which `inspect` must
// never ask, so it is made here and written nowhere. A queue that cannot be asked
// proves nothing, and those frames stay pending.
fn unstarted_frame_indices(summary: &RunInspectSummary, queue: &str) -> Vec<usize> {
    if !queue_has_ended(queue) {
        return Vec::new();
    }
    summary
        .runs
        .iter()
        .filter(|run| run.status == PENDING_STATUS)
        .map(|run| run.index)
        .collect()
}

fn job_ended_notice(stage: &str, work_root: &Path, job: &str, what_happened: &str) -> String {
    let mut text = format!("{}: job {} {}", stage, job, what_happened);
    if let Some((log, line)) = last_job_log_line(work_root, job) {
        text.push_str(&format!("\n  {}: {}", log.display(), line));
    }
    text
}

// Scripts send these logs to the work directory, except when its path has spaces and
// for jobs submitted by older versions, which leave them where they were submitted.
// Status runs from the project root, so that is the second place to look. Reading a
// file is all this does: a missing log only shortens the notice.
fn last_job_log_line(work_root: &Path, job: &str) -> Option<(PathBuf, String)> {
    let prefixes = [
        format!("slurm-{job}_"),
        format!("slurm-{job}."),
        format!("stage-{job}."),
    ];
    for dir in [work_root, Path::new(".")] {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        let mut logs = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| prefixes.iter().any(|prefix| name.starts_with(prefix)))
            })
            .collect::<Vec<_>>();
        logs.sort();
        for log in logs {
            let text = fs::read(&log).unwrap_or_default();
            let text = String::from_utf8_lossy(&text);
            if let Some(line) = text.lines().rev().find(|line| !line.trim().is_empty()) {
                return Some((log, line.trim().chars().take(200).collect()));
            }
        }
    }
    None
}

#[derive(Clone, Debug, Default)]
struct FrameStatusCounts {
    total: usize,
    ok: usize,
    failed: usize,
    running: usize,
    pending: usize,
    cancelled: usize,
    lost: usize,
    never_started: usize,
    missing_result: usize,
}

fn frame_status_counts(summary: &RunInspectSummary) -> FrameStatusCounts {
    let mut counts = FrameStatusCounts {
        total: summary.runs.len(),
        ..FrameStatusCounts::default()
    };
    for run in &summary.runs {
        match run.status {
            0 => counts.ok += 1,
            PENDING_STATUS => counts.pending += 1,
            RUNNING_STATUS => counts.running += 1,
            CANCELLED_STATUS => counts.cancelled += 1,
            LOST_STATUS => counts.lost += 1,
            _ => counts.failed += 1,
        }
    }
    counts.missing_result = summary.missing_results();
    counts
}

fn frame_counts_text(counts: &FrameStatusCounts) -> String {
    if counts.total == 0 {
        return "unknown".to_string();
    }
    let mut parts = vec![format!("ok={}/{}", counts.ok, counts.total)];
    push_nonzero_count(&mut parts, "failed", counts.failed);
    push_nonzero_count(&mut parts, "running", counts.running);
    push_nonzero_count(&mut parts, "pending", counts.pending);
    push_nonzero_count(&mut parts, "cancelled", counts.cancelled);
    push_nonzero_count(&mut parts, "lost", counts.lost);
    push_nonzero_count(&mut parts, "never-started", counts.never_started);
    push_nonzero_count(&mut parts, "missing-result", counts.missing_result);
    parts.join(",")
}

fn push_nonzero_count(parts: &mut Vec<String>, label: &str, value: usize) {
    if value > 0 {
        parts.push(format!("{}={}", label, value));
    }
}

// An output file can exist and still miss frames. `collect` writes the frames that
// worked even when it stops on a failed one, and `collect --allow-failed` does so on
// purpose; `retry` then submits the failed frames as a new job. Once that job ends
// every frame is ok and the output exists, but the retried frames are only in their
// frame directories until the stage is collected again. `scheduler.json` tells the
// two apart: `submit` and `retry` write a fresh record with `submitted_at` and no
// `last_collect_at`, and `collect` sets `last_collect_at`. The timestamps are whole
// seconds, so a missing `last_collect_at` is the main signal and the comparison only
// covers records written some other way. The record is read from disk only, so this
// holds with `--no-query` too.
fn submitted_since_last_collect(work_root: &Path) -> bool {
    let Ok(Some(state)) = read_scheduler_state(work_root) else {
        return false;
    };
    match (state.submitted_at, state.last_collect_at) {
        (Some(submitted), Some(collected)) => collected < submitted,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

fn next_for_run_stage(counts: &FrameStatusCounts, output: &str, uncollected: bool) -> String {
    if counts.failed + counts.cancelled + counts.lost + counts.never_started > 0 {
        return "retry".to_string();
    }
    if counts.missing_result > 0 {
        return "inspect".to_string();
    }
    if counts.running + counts.pending > 0 {
        return "collect".to_string();
    }
    if counts.total > 0 && counts.ok == counts.total && output == "ok" && !uncollected {
        return "done".to_string();
    }
    if counts.total > 0 && counts.ok == counts.total {
        return "collect".to_string();
    }
    "inspect".to_string()
}

fn output_state(path: Option<&Path>) -> &'static str {
    match path {
        Some(path) if path.exists() => "ok",
        Some(_) => "missing",
        None => "unknown",
    }
}

fn primary_output_path(
    stage: &ProjectStage,
    config: &SayukiConfig,
    workflow_source: WorkflowSource,
) -> Result<Option<PathBuf>> {
    let command = stage.command.split_whitespace().collect::<Vec<_>>();
    if let Some(kind) = parse_generate_stage_command(&command) {
        return match kind {
            GenerateStageKind::Gentor => {
                let mut options = GentorOptions::default();
                config.apply_gentor(&mut options)?;
                Ok(Some(options.output_path))
            }
            GenerateStageKind::Genmer => {
                let mut options = GenmerOptions::default();
                config.apply_genmer(&mut options)?;
                Ok(Some(options.output_path))
            }
        };
    }
    match command.as_slice() {
        ["workflow"] => workflow_primary_output_path(config, workflow_source),
        ["isostat"] => Ok(config
            .isostat_output()?
            .or_else(|| Some(PathBuf::from("cluster.xyz")))),
        ["thermo", _] | ["shermo", _] => {
            let mut options = ThermoOptions::default();
            config.apply_thermo(&mut options)?;
            Ok(Some(options.output_path))
        }
        _ => Ok(None),
    }
}

fn workflow_primary_output_path(
    config: &SayukiConfig,
    source: WorkflowSource,
) -> Result<Option<PathBuf>> {
    if let Some(path) = config.workflow_output()? {
        return Ok(Some(path));
    }
    if let Some(path) = config.isostat_output()? {
        return Ok(Some(path));
    }
    match source {
        WorkflowSource::Run | WorkflowSource::Sample | WorkflowSource::Thermo => {
            Ok(Some(PathBuf::from("cluster.xyz")))
        }
        WorkflowSource::Isostat => Ok(config
            .isostat_output()?
            .or_else(|| Some(PathBuf::from("cluster.xyz")))),
    }
}

fn configured_scheduler(stage: &ProjectStage, config: &SayukiConfig) -> Result<Option<String>> {
    Ok(config
        .get_string_value("scheduler", &["kind", "scheduler"])?
        .or_else(|| stage.scheduler.clone()))
}

#[derive(Clone, Debug)]
struct SchedulerJobStatus {
    scheduler: String,
    job: String,
    queue: String,
}

fn scheduler_job_status(
    work_root: Option<&Path>,
    configured_scheduler: &str,
    query_scheduler: bool,
) -> Result<SchedulerJobStatus> {
    let scheduler_state = work_root.map(read_scheduler_state).transpose()?.flatten();
    let scheduler = scheduler_state
        .as_ref()
        .map(|state| state.scheduler.trim())
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| configured_scheduler.to_string());
    let job = scheduler_state
        .as_ref()
        .and_then(|state| state.job_id.clone())
        .unwrap_or_else(|| "-".to_string());
    let queue = if query_scheduler && job != "-" {
        parse_run_scheduler(&scheduler)
            .ok()
            .filter(|scheduler| *scheduler != RunScheduler::Local)
            .map(|scheduler| {
                query_scheduler_queue_state(scheduler, &job)
                    .as_str()
                    .to_string()
            })
            .unwrap_or_else(|| "-".to_string())
    } else {
        "-".to_string()
    };
    Ok(SchedulerJobStatus {
        scheduler,
        job,
        queue,
    })
}

fn config_path_value(
    config: &SayukiConfig,
    section: &str,
    keys: &[&str],
) -> Result<Option<PathBuf>> {
    Ok(config.get_string_value(section, keys)?.map(PathBuf::from))
}

fn run_project_stage(
    project: &ProjectDefinition,
    stage: &ProjectStage,
    options: &StageOptions,
) -> Result<()> {
    println!(
        "Stage {}: {} --config {}",
        stage.name,
        stage.command,
        stage.config_path.display()
    );
    let config = stage.config_path.to_string_lossy().to_string();
    let command = stage.command.split_whitespace().collect::<Vec<_>>();
    let action = options.action;
    let generate_stage = parse_generate_stage_command(&command);
    // Stages are run by hand, so skipping one is the common mistake. Dry runs
    // stay exempt: reviewing a later stage before earlier ones ran is their point.
    if matches!(
        action,
        StageAction::Run | StageAction::Submit | StageAction::Collect
    ) {
        if let Some(hint) = missing_stage_input_hint(project, stage)? {
            return Err(SayukiError::new(hint));
        }
    }
    match command.as_slice() {
        ["workflow"] => {
            let mut args = vec!["--config".to_string(), config.clone()];
            match action {
                StageAction::List => unreachable!("list handled before dispatch"),
                StageAction::DryRun => args.push("--dry-run".to_string()),
                StageAction::Run => {}
                StageAction::Submit if is_sample_stage(stage)? => {
                    return submit_sample_stage(stage);
                }
                StageAction::Submit => args.push("--scheduler-submit".to_string()),
                StageAction::Collect => {
                    if is_sample_stage(stage)? {
                        refuse_queued_sample_stage(stage)?;
                    }
                    args.push("--scheduler-collect".to_string());
                    if options.collect_allow_failed {
                        args.push("--allow-failed".to_string());
                    }
                }
                StageAction::Status => {
                    return stage_status(stage, &config, false, options.query_scheduler);
                }
                StageAction::Failed => {
                    return stage_status(stage, &config, true, options.query_scheduler);
                }
                StageAction::Log => return stage_log(stage, &config, options),
                StageAction::Retry => {
                    return stage_retry(
                        stage,
                        &config,
                        options.retry_failed,
                        options.retry_from_last_geometry,
                    );
                }
                StageAction::Stop => return stage_stop(stage, &config, &options.stop_frames),
                StageAction::Clean => {
                    return stage_cleanup(stage, &config, RunCleanupAction::Remove, options);
                }
                StageAction::Archive => {
                    return stage_cleanup(stage, &config, RunCleanupAction::Archive, options);
                }
            }
            run_workflow(&args, WorkflowCaller::Stage(&stage.name))?;
            if action == StageAction::Collect {
                for line in collected_frequency_report(stage, &config) {
                    println!("{}", line);
                }
            }
            Ok(())
        }
        ["thermo", engine] | ["shermo", engine] => {
            if matches!(
                action,
                StageAction::Submit
                    | StageAction::Collect
                    | StageAction::Status
                    | StageAction::Failed
                    | StageAction::Log
                    | StageAction::Retry
                    | StageAction::Stop
                    | StageAction::Clean
                    | StageAction::Archive
            ) {
                return Err(SayukiError::new(format!(
                    "stage {} uses {}; this action only applies to workflow run stages",
                    stage.name, stage.command
                )));
            }
            let mut args = vec![(*engine).to_string(), "--config".to_string(), config];
            if action == StageAction::DryRun {
                args.push("--dry-run".to_string());
            }
            cmd_thermo(&args)
        }
        ["isostat"] => {
            if matches!(
                action,
                StageAction::Submit
                    | StageAction::Collect
                    | StageAction::Status
                    | StageAction::Failed
                    | StageAction::Log
                    | StageAction::Retry
                    | StageAction::Stop
                    | StageAction::Clean
                    | StageAction::Archive
            ) {
                return Err(SayukiError::new(format!(
                    "stage {} uses isostat; this action only applies to workflow run stages",
                    stage.name
                )));
            }
            let mut args = vec!["--config".to_string(), config];
            if action == StageAction::DryRun {
                args.push("--dry-run".to_string());
            }
            cmd_isostat(&args)
        }
        _ if generate_stage.is_some() => {
            if matches!(
                action,
                StageAction::Submit
                    | StageAction::Collect
                    | StageAction::Status
                    | StageAction::Failed
                    | StageAction::Log
                    | StageAction::Retry
                    | StageAction::Stop
                    | StageAction::Clean
                    | StageAction::Archive
            ) {
                return Err(SayukiError::new(format!(
                    "stage {} uses {}; this action only applies to workflow run stages",
                    stage.name, stage.command
                )));
            }
            let subcommand = command[1];
            let mut args = vec![subcommand.to_string(), "--config".to_string(), config];
            if action == StageAction::DryRun {
                args.push("--dry-run".to_string());
            }
            cmd_generate(&args)
        }
        _ => Err(SayukiError::new(format!(
            "stage {} has unsupported command '{}'",
            stage.name, stage.command
        ))),
    }
}

fn is_sample_stage(stage: &ProjectStage) -> Result<bool> {
    let source = SayukiConfig::load(&stage.config_path)?.workflow_source()?;
    Ok(source.as_deref().map(parse_workflow_source).transpose()? == Some(WorkflowSource::Sample))
}

// `submit` promises the work leaves this machine. A sample stage used to ignore
// that and run here in the foreground, so with no scheduler configured this now
// refuses and names `go` instead of quietly starting CREST on a login node.
fn submit_sample_stage(stage: &ProjectStage) -> Result<()> {
    let config = SayukiConfig::load(&stage.config_path)?;
    let scheduler = configured_scheduler(stage, &config)?
        .as_deref()
        .map(parse_run_scheduler)
        .transpose()?
        .filter(|scheduler| *scheduler != RunScheduler::Local)
        .ok_or_else(|| {
            SayukiError::new(format!(
                "stage {} has no scheduler; add [scheduler] kind = \"slurm\" or \"pbs\" to {}, or run it on this machine with: sayukiclus go {}",
                stage.name,
                stage.config_path.display(),
                stage.name
            ))
        })?;
    let work_root = sample_stage_work_root(stage, &config)?;

    // A second job would race the first in the same work directory.
    let job = scheduler_job_status(Some(&work_root), scheduler.as_str(), true)?;
    if matches!(job.queue.as_str(), "running" | "pending" | "suspended") {
        return Err(SayukiError::new(format!(
            "stage {} is already in the queue as job {} ({})",
            stage.name, job.job, job.queue
        )));
    }

    let mut sample = SampleOptions::default();
    config.apply_sample(&mut sample)?;
    let (mem, time) = config.sample_job_limits(sample.engine)?;
    let submission = submit_stage_job(
        &work_root,
        &StageJobOptions {
            scheduler,
            project_dir: env::current_dir()?,
            stage: stage.name.clone(),
            job_name: config
                .get_string_value("scheduler", &["job_name", "name"])?
                .unwrap_or_else(|| format!("sayuki-{}", stage.name)),
            queue: config.get_string_value("scheduler", &["queue", "partition"])?,
            account: config.get_string_value("scheduler", &["account", "project"])?,
            time,
            mem,
            cpus: sample.threads.unwrap_or(1),
            prelude: config
                .get_string_value("scheduler", &["prelude", "module_load"])?
                .unwrap_or_default(),
            bin: config.get_string_value("scheduler", &["bin", "sayukiclus_bin"])?,
        },
    )?;
    println!("Stage job script: {}", submission.script.display());
    print!("{}", submission.output);
    if !submission.output.ends_with('\n') {
        println!();
    }
    println!("Check it with: sayukiclus status");
    Ok(())
}

fn sample_stage_work_root(stage: &ProjectStage, config: &SayukiConfig) -> Result<PathBuf> {
    Ok(
        config_path_value(config, "sample", &["work_dir", "workdir", "work_root"])?
            .unwrap_or_else(|| PathBuf::from(".sayukiclus").join(&stage.name)),
    )
}

// `collect` on a sample stage reads back what its job wrote and never starts the
// sampler (see `SampleOptions::collect_only`). A job still in the queue has not
// written its ensemble yet, and CREST may be partway through writing it, so
// collect waits for the job rather than read a file that is still changing.
// Queue lookups stay best-effort: when the queue cannot be asked, collect goes on
// and fails only if the output is missing.
fn refuse_queued_sample_stage(stage: &ProjectStage) -> Result<()> {
    let config = SayukiConfig::load(&stage.config_path)?;
    let Some(scheduler) = configured_scheduler(stage, &config)? else {
        return Ok(());
    };
    let work_root = sample_stage_work_root(stage, &config)?;
    let job = scheduler_job_status(Some(&work_root), &scheduler, true)?;
    if matches!(job.queue.as_str(), "running" | "pending" | "suspended") {
        return Err(SayukiError::new(format!(
            "stage {} is still in the queue as job {} ({}); collect it once the job finishes, and check it with: sayukiclus status",
            stage.name, job.job, job.queue
        )));
    }
    Ok(())
}

fn workflow_run_args_for_stage(stage: &ProjectStage, config: &str) -> Result<WorkflowArgs> {
    let args = vec!["--config".to_string(), config.to_string()];
    let workflow = parse_workflow_args(&args)?;
    if workflow.source != WorkflowSource::Run {
        return Err(SayukiError::new(format!(
            "stage {} uses workflow source {}; status/failed/log/retry/stop/clean/archive only apply to source = \"run\"",
            stage.name,
            workflow.source.as_str()
        )));
    }
    if workflow.run_options.work_root.is_none() {
        return Err(SayukiError::new(format!(
            "stage {} needs [run].workdir for status/failed/log/retry/stop/clean/archive recovery",
            stage.name
        )));
    }
    Ok(workflow)
}

fn failed_frame_indices(summary: &sayuki_engine::run::RunInspectSummary) -> Vec<usize> {
    summary
        .runs
        .iter()
        .filter(|run| is_failed_status(run.status))
        .map(|run| run.index)
        .collect()
}

// Printed after the frame table, which wrappers may parse, and only when frames
// failed. The menu shows these same lines, so a reason reads the same in both.
fn failure_lines(stage: &str, groups: &[FrameFailureGroup]) -> Vec<String> {
    let mut lines = Vec::new();
    if groups.is_empty() {
        return lines;
    }
    lines.push("Why they failed:".to_string());
    for group in groups {
        let frames = format!("  Frame(s) {}:", format_frame_indices(&group.frames));
        match &group.diagnosis {
            Some(found) => {
                lines.push(format!("{} {}", frames, found.reason));
                if let Some(advice) = found.advice {
                    lines.push(format!("    {}", advice));
                }
            }
            None => lines.push(format!(
                "{} no reason found in run.log; read it with: sayukiclus log {} {}",
                frames, stage, group.frames[0]
            )),
        }
    }
    lines
}

pub(crate) struct StageFailureReport {
    pub(crate) lines: Vec<String>,
    // At least one failed frame stopped partway and left a geometry to continue from.
    pub(crate) can_continue: bool,
}

pub(crate) fn stage_failure_report(stage: &ProjectStage) -> Result<StageFailureReport> {
    let config = stage.config_path.display().to_string();
    let workflow = workflow_run_args_for_stage(stage, &config)?;
    let work_root = workflow
        .run_options
        .work_root
        .as_ref()
        .expect("work root checked above");
    let groups = frame_failures(&inspect_run(work_root)?, &workflow.run_options.backend);
    Ok(StageFailureReport {
        lines: failure_lines(&stage.name, &groups),
        can_continue: groups.iter().any(|group| {
            group.diagnosis.as_ref().map(|found| found.remedy)
                == Some(FailureRemedy::ContinueFromLastGeometry)
        }),
    })
}

// Frequencies sit in each frame's log and nothing reads them until the thermo stage,
// which in the standard route comes after the expensive single points. Collecting is
// the first moment a saddle point can be pointed out, and it happens once, so reading
// every log here is fine where it would not be for `status`.
//
// The report names every frame it read, also when none has an imaginary mode. Agents
// in the first usability rounds, given silence, read the logs themselves and took
// Gaussian's "Low frequencies ---" line for the count: that line also lists the six
// rotations and translations, which are slightly negative in many true minima, and
// two of three models dropped good structures as saddle points. The count here comes
// from the frequency table only, the same values the thermo stage uses, and has no
// threshold: any negative frequency counts. A frame whose log has no frequencies, as
// in a single-point stage, is left out, so such a stage prints nothing.
fn collected_frequency_report(stage: &ProjectStage, config: &str) -> Vec<String> {
    let Ok(workflow) = workflow_run_args_for_stage(stage, config) else {
        return Vec::new();
    };
    let (engine, table) = match workflow.run_options.backend {
        RunBackend::Gaussian => (
            ThermoEngine::Gaussian,
            "the \"Frequencies --\" table (the \"Low frequencies ---\" line also lists rotations and translations and is not a count)",
        ),
        RunBackend::Orca => (ThermoEngine::Orca, "the VIBRATIONAL FREQUENCIES table"),
        _ => return Vec::new(),
    };
    let Some(summary) = workflow
        .run_options
        .work_root
        .as_ref()
        .and_then(|root| inspect_run(root).ok())
    else {
        return Vec::new();
    };
    let mut checked = 0usize;
    let mut saddles = Vec::new();
    for run in summary.runs.iter().filter(|run| run.status == 0) {
        let log = fs::read(summary.frame_dir(run).join("run.log")).unwrap_or_default();
        let Ok(data) = parse_thermo_log(engine, &String::from_utf8_lossy(&log)) else {
            continue;
        };
        checked += 1;
        let imaginary = data
            .frequencies_cm
            .iter()
            .copied()
            .filter(|freq| *freq < 0.0)
            .collect::<Vec<_>>();
        if let Some(lowest) = imaginary.iter().copied().reduce(f64::min) {
            saddles.push((run.index, imaginary.len(), lowest));
        }
    }
    if checked == 0 {
        return Vec::new();
    }
    if saddles.is_empty() {
        return vec![format!(
            "Frequencies: read {} frame(s) from {}; none has an imaginary frequency.",
            checked, table
        )];
    }
    let found = saddles
        .iter()
        .map(|(index, count, lowest)| {
            format!(
                "frame {} has {} imaginary, lowest {:.1} cm^-1",
                index, count, lowest
            )
        })
        .collect::<Vec<_>>()
        .join("; ");
    let frames = saddles
        .iter()
        .map(|(index, _, _)| *index)
        .collect::<Vec<_>>();
    vec![
        format!(
            "Frequencies: read {} frame(s) from {}; {}.",
            checked, table, found
        ),
        imaginary_frequency_warning(&format_frame_indices(&frames)),
    ]
}

fn stage_status(
    stage: &ProjectStage,
    config: &str,
    failed_only: bool,
    query_scheduler: bool,
) -> Result<()> {
    let workflow = workflow_run_args_for_stage(stage, config)?;
    let work_root = workflow
        .run_options
        .work_root
        .as_ref()
        .expect("work root checked above");
    let summary = inspect_run(work_root)?;
    let failed = failed_frame_indices(&summary);
    let configured_scheduler = workflow.run_options.scheduler.as_str();
    let scheduler = scheduler_job_status(Some(work_root), configured_scheduler, query_scheduler)?;
    println!(
        "Scheduler: {}  Job: {}  Queue: {}",
        scheduler.scheduler, scheduler.job, scheduler.queue
    );
    print!("{}", inspect_table(&summary, failed_only));
    for line in failure_lines(
        &stage.name,
        &frame_failures(&summary, &workflow.run_options.backend),
    ) {
        println!("{}", line);
    }
    let unstarted = unstarted_frame_indices(&summary, &scheduler.queue);
    if !unstarted.is_empty() {
        println!(
            "{}",
            job_ended_notice(
                &stage.name,
                work_root,
                &scheduler.job,
                &format!(
                    "ended before frame(s) {} started",
                    format_frame_indices(&unstarted)
                ),
            )
        );
    }
    if failed.is_empty() && unstarted.is_empty() {
        if failed_only {
            println!("No failed frame jobs.");
        }
    } else {
        println!("Retry with: sayukiclus stage retry {} --failed", stage.name);
    }
    Ok(())
}

fn stage_log(stage: &ProjectStage, config: &str, options: &StageOptions) -> Result<()> {
    let workflow = workflow_run_args_for_stage(stage, config)?;
    let work_root = workflow
        .run_options
        .work_root
        .as_ref()
        .expect("work root checked above");
    let summary = inspect_run(work_root)?;
    let frame = options
        .log_frame
        .expect("frame number checked by stage parser");
    let run = summary
        .runs
        .iter()
        .find(|run| run.index == frame)
        .ok_or_else(|| {
            SayukiError::new(format!(
                "stage {} has no recorded frame {}; run 'sayukiclus status {}' to list frames",
                stage.name, frame, stage.name
            ))
        })?;
    let log_path = summary.frame_dir(run).join("run.log");
    if options.log_path_only {
        println!("{}", log_path.display());
        return Ok(());
    }
    let text = fs::read_to_string(&log_path).map_err(|err| {
        SayukiError::new(format!(
            "failed to read log for stage {} frame {} at {}: {}",
            stage.name,
            frame,
            log_path.display(),
            err
        ))
    })?;
    println!("Log: {}", log_path.display());
    println!(
        "Frame: {}  Status: {}",
        frame,
        sayuki_engine::run::status_label(run.status)
    );
    // Above the tail, because the tail of a crashed program is often a crash dump.
    if is_failed_status(run.status) {
        if let Some(found) = diagnose_log(&workflow.run_options.backend, &text) {
            println!("Reason: {}", found.reason);
            if let Some(advice) = found.advice {
                println!("Advice: {}", advice);
            }
        }
    }
    print!("{}", tail_lines(&text, options.log_lines));
    Ok(())
}

fn tail_lines(text: &str, limit: usize) -> String {
    let lines = text.lines().collect::<Vec<_>>();
    let start = lines.len().saturating_sub(limit);
    let mut out = lines[start..].join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

fn stage_cleanup(
    stage: &ProjectStage,
    config: &str,
    action: RunCleanupAction,
    stage_options: &StageOptions,
) -> Result<()> {
    let workflow = workflow_run_args_for_stage(stage, config)?;
    let work_root = workflow
        .run_options
        .work_root
        .as_ref()
        .expect("work root checked above");
    let summary = inspect_run(work_root)?;
    let options = RunCleanupOptions {
        action,
        statuses: stage_options.cleanup_statuses.clone(),
        archive_root: match action {
            RunCleanupAction::Remove => None,
            RunCleanupAction::Archive => Some(
                stage_options
                    .cleanup_archive_dir
                    .as_deref()
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| default_stage_archive_dir(&stage.name)),
            ),
        },
        older_than: stage_options.cleanup_older_than,
        include_active: stage_options.cleanup_include_active,
        force: stage_options.cleanup_force,
    };
    let report = cleanup_run_workdirs(&summary, &options)?;
    print_cleanup_report(&report);
    Ok(())
}

fn default_stage_archive_dir(stage_name: &str) -> PathBuf {
    PathBuf::from(".sayukiclus").join("archive").join(format!(
        "{}-{}",
        stage_name,
        archive_timestamp()
    ))
}

fn archive_timestamp() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!("{}-{}", seconds, std::process::id())
}

fn print_cleanup_report(report: &sayuki_engine::run::RunCleanupReport) {
    let mode = if report.force { "apply" } else { "dry-run" };
    println!("Cleanup action: {} ({})", report.action.as_str(), mode);
    println!("Run root: {}", report.root.display());
    if !report.force {
        println!("Preview only; add --force to apply changes.");
    }
    println!("Selected frame dirs: {}", report.entries.len());
    if report.skipped_active + report.skipped_missing_dirs + report.skipped_newer > 0 {
        println!(
            "Skipped: active={} missing-dir={} newer-than-filter={}",
            report.skipped_active, report.skipped_missing_dirs, report.skipped_newer
        );
    }
    println!("ACTION INDEX STATUS WORKDIR TARGET");
    for entry in &report.entries {
        println!(
            "{:<7} {:>5} {:<14} {} {}",
            report.action.as_str(),
            entry.index,
            entry.status.as_str(),
            entry.workdir.display(),
            entry
                .target
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "-".to_string())
        );
    }
}

fn stage_retry(
    stage: &ProjectStage,
    config: &str,
    retry_failed: bool,
    from_last_geometry: bool,
) -> Result<()> {
    if !retry_failed {
        return Err(SayukiError::new(
            "stage retry currently requires --failed so the selected frame set is explicit",
        ));
    }
    let workflow = workflow_run_args_for_stage(stage, config)?;
    if workflow.run_options.scheduler_collect {
        return Err(SayukiError::new(
            "stage retry --failed cannot use a config with scheduler collect=true; collect after the retry jobs finish",
        ));
    }
    let work_root = workflow
        .run_options
        .work_root
        .as_ref()
        .expect("work root checked above");
    let summary = inspect_run(work_root)?;
    let job = scheduler_job_status(
        Some(work_root),
        workflow.run_options.scheduler.as_str(),
        true,
    )?;
    let mut failed = failed_frame_indices(&summary);
    failed.extend(unstarted_frame_indices(&summary, &job.queue));
    failed.sort_unstable();
    if failed.is_empty() {
        println!("No failed frame jobs to retry.");
        return Ok(());
    }

    let backend = &workflow.run_options.backend;
    let groups = frame_failures(&summary, backend);
    for line in failure_lines(&stage.name, &groups) {
        println!("{}", line);
    }
    // Rerunning stays allowed: the log still shows the old failure after a user has
    // corrected the setting that caused it, so this can only warn.
    let repeats = groups.iter().any(|group| {
        group.diagnosis.as_ref().map(|found| found.remedy) == Some(FailureRemedy::ChangeSettings)
    });
    if repeats {
        println!("Unless a setting has changed, these frames will fail the same way.");
    }
    if from_last_geometry {
        for run in summary
            .runs
            .iter()
            .filter(|run| failed.contains(&run.index))
        {
            if !write_restart_geometry(&summary.frame_dir(run), &workflow.run_options)? {
                println!(
                    "Frame {} recorded no geometry, so it starts from its original structure.",
                    run.index
                );
            }
        }
    }

    let frame_list = format_frame_indices(&failed);
    println!("Retrying failed frame(s): {}", frame_list);
    let mut args = vec![
        "--config".to_string(),
        config.to_string(),
        "--frames".to_string(),
        frame_list,
        "--append".to_string(),
        "--resume".to_string(),
    ];
    if workflow.run_options.scheduler != RunScheduler::Local {
        args.push("--scheduler-submit".to_string());
    }
    run_workflow(&args, WorkflowCaller::Stage(&stage.name))
}

fn stage_stop(stage: &ProjectStage, config: &str, frames: &[usize]) -> Result<()> {
    let workflow = workflow_run_args_for_stage(stage, config)?;
    let work_root = workflow
        .run_options
        .work_root
        .as_ref()
        .expect("work root checked above");
    let written = request_frame_cancellation(work_root, frames)?;
    println!(
        "Requested stop for frame(s): {}",
        format_frame_indices(frames)
    );
    for path in written {
        println!("  wrote {}", path.display());
    }
    println!("Status: sayukiclus status {}", stage.name);
    Ok(())
}
