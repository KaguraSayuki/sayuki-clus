use crate::cli::commands::generate::cmd_generate;
use crate::cli::commands::isostat::cmd_isostat;
use crate::cli::commands::thermo::cmd_thermo;
use crate::cli::commands::workflow::{cmd_workflow, parse_workflow_args, WorkflowArgs};
use crate::cli::help::print_stage_help;
use crate::cli::output::format_frame_indices;
use crate::cli::parse::{parse_value, WorkflowSource};
use sayuki_clus::project::{load_project, ProjectDefinition, ProjectStage};
use sayuki_clus::run::{inspect_run, inspect_table, RunScheduler};
use sayuki_clus::{Result, SayukiError};
use std::env;
use std::path::PathBuf;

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
    Failed,
    Retry,
}

const STANDARD_FINAL_STAGE_CHAIN: &[&str] =
    &["gaussian-thermo", "combine-free-energy", "final-isostat"];

#[derive(Clone, Debug)]
struct StageOptions {
    action: StageAction,
    stage_name: Option<String>,
    project_path: PathBuf,
    retry_failed: bool,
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
        "failed" | "failures" => StageAction::Failed,
        "retry" | "rerun" => StageAction::Retry,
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
    let mut index = 1usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_stage_help();
                std::process::exit(0);
            }
            "-p" | "--project" => {
                project_path = PathBuf::from(parse_value(args, &mut index, "--project")?);
            }
            "--failed" => retry_failed = true,
            other if !other.starts_with('-') && stage_name.is_none() => {
                stage_name = Some(other.to_string());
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

    Ok(StageOptions {
        action,
        stage_name,
        project_path,
        retry_failed,
    })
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
        Ok(stage) => run_project_stage(&stage, options.action, options.retry_failed),
        Err(err) => {
            if let Some(chain) = project_stage_chain(stage_name) {
                run_project_stage_chain(
                    &project,
                    stage_name,
                    chain,
                    options.action,
                    options.retry_failed,
                )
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
    action: StageAction,
    retry_failed: bool,
) -> Result<()> {
    if !matches!(action, StageAction::DryRun | StageAction::Run) {
        return Err(SayukiError::new(format!(
            "stage {} is a local chain; use stage dry-run {} or stage run {}",
            chain_name, chain_name, chain_name
        )));
    }
    if retry_failed {
        return Err(SayukiError::new(format!(
            "stage {} does not support --failed; retry failed frames on the scheduler stage first",
            chain_name
        )));
    }
    println!("Stage chain {}: {}", chain_name, stage_names.join(" -> "));
    for stage_name in stage_names {
        let stage = project.stage(stage_name)?;
        run_project_stage(stage, action, false)?;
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

fn run_project_stage(stage: &ProjectStage, action: StageAction, retry_failed: bool) -> Result<()> {
    println!(
        "Stage {}: {} --config {}",
        stage.name,
        stage.command,
        stage.config_path.display()
    );
    let config = stage.config_path.to_string_lossy().to_string();
    let command = stage.command.split_whitespace().collect::<Vec<_>>();
    match command.as_slice() {
        ["workflow"] => {
            let mut args = vec!["--config".to_string(), config.clone()];
            match action {
                StageAction::List => unreachable!("list handled before dispatch"),
                StageAction::DryRun => args.push("--dry-run".to_string()),
                StageAction::Run => {}
                StageAction::Submit => args.push("--scheduler-submit".to_string()),
                StageAction::Collect => args.push("--scheduler-collect".to_string()),
                StageAction::Failed => return stage_failed(stage, &config),
                StageAction::Retry => return stage_retry(stage, &config, retry_failed),
            }
            cmd_workflow(&args)
        }
        ["thermo", engine] | ["shermo", engine] => {
            if matches!(
                action,
                StageAction::Submit
                    | StageAction::Collect
                    | StageAction::Failed
                    | StageAction::Retry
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
                    | StageAction::Failed
                    | StageAction::Retry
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
        ["generate", subcommand] => {
            if matches!(
                action,
                StageAction::Submit
                    | StageAction::Collect
                    | StageAction::Failed
                    | StageAction::Retry
            ) {
                return Err(SayukiError::new(format!(
                    "stage {} uses {}; this action only applies to workflow run stages",
                    stage.name, stage.command
                )));
            }
            let mut args = vec![(*subcommand).to_string(), "--config".to_string(), config];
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

fn workflow_run_args_for_stage(stage: &ProjectStage, config: &str) -> Result<WorkflowArgs> {
    let args = vec!["--config".to_string(), config.to_string()];
    let workflow = parse_workflow_args(&args)?;
    if workflow.source != WorkflowSource::Run {
        return Err(SayukiError::new(format!(
            "stage {} uses workflow source {}; failed/retry only apply to source = \"run\"",
            stage.name,
            workflow.source.as_str()
        )));
    }
    if workflow.run_options.work_root.is_none() {
        return Err(SayukiError::new(format!(
            "stage {} needs [run].workdir for failed/retry recovery",
            stage.name
        )));
    }
    Ok(workflow)
}

fn failed_frame_indices(summary: &sayuki_clus::run::RunInspectSummary) -> Vec<usize> {
    summary
        .runs
        .iter()
        .filter(|run| run.status != 0)
        .map(|run| run.index)
        .collect()
}

fn stage_failed(stage: &ProjectStage, config: &str) -> Result<()> {
    let workflow = workflow_run_args_for_stage(stage, config)?;
    let work_root = workflow
        .run_options
        .work_root
        .as_ref()
        .expect("work root checked above");
    let summary = inspect_run(work_root)?;
    let failed = failed_frame_indices(&summary);
    print!("{}", inspect_table(&summary, true));
    if failed.is_empty() {
        println!("No failed frame jobs.");
    } else {
        println!("Retry with: sayukiclus stage retry {} --failed", stage.name);
    }
    Ok(())
}

fn stage_retry(stage: &ProjectStage, config: &str, retry_failed: bool) -> Result<()> {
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
    let failed = failed_frame_indices(&summary);
    if failed.is_empty() {
        println!("No failed frame jobs to retry.");
        return Ok(());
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
    cmd_workflow(&args)
}
