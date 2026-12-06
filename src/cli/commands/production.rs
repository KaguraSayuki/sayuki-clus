use crate::cli::commands::doctor::cmd_doctor;
use crate::cli::commands::stage::{cmd_project_status, cmd_stage};
use crate::cli::commands::utility::cmd_inspect;
use crate::cli::commands::workflow::cmd_workflow;
use crate::cli::help::{
    print_archive_help, print_check_help, print_clean_help, print_collect_help, print_failed_help,
    print_final_help, print_go_help, print_log_help, print_new_help, print_plan_help,
    print_retry_help, print_status_help, print_stop_help, print_submit_help,
};
use crate::cli::parse::parse_value;
use sayuki_core::{Result, SayukiError};
use sayuki_engine::project::{
    init_project_directory, project_template_text, ProjectInitOptions, ProjectTemplate,
};
use std::path::{Path, PathBuf};

// Production commands are deliberately thin aliases over the stable lower-level
// commands. They give users short verbs for daily work while keeping all actual
// execution, scheduling, checking, and recovery behavior in `workflow`, `stage`,
// `doctor`, and `project`. If these aliases grow business logic, project and
// task behavior will quietly drift apart.

pub(crate) fn cmd_new(args: &[String]) -> Result<()> {
    if matches_help(args) {
        print_new_help();
        return Ok(());
    }
    let options = parse_new_args(args)?;
    if options.print_stdout {
        print!("{}", project_template_text(options.template));
        return Ok(());
    }
    let result = init_project_directory(&options)?;
    if result.written {
        println!(
            "Wrote {} project to {}",
            result.template.name(),
            result.output_dir.display()
        );
        println!("Wrote {} file(s)", result.files.len());
        println!("Next:");
        println!("  cd {}", result.output_dir.display());
        println!("  # copy your .xyz, .gjf, or .inp coordinate file here");
        println!("  sayukiclus check");
        match result.template {
            ProjectTemplate::LabGaussianOrca => {
                println!("  sayukiclus plan crest");
                println!("  sayukiclus go crest");
                println!("  sayukiclus submit gaussian-optfreq");
                println!("  sayukiclus collect gaussian-optfreq");
                println!("  sayukiclus submit orca-final-sp");
                println!("  sayukiclus collect orca-final-sp");
                println!("  sayukiclus final");
            }
            ProjectTemplate::LabQuick => {
                println!("  sayukiclus plan crest-xtb");
                println!("  sayukiclus go crest-xtb");
            }
        }
    }
    Ok(())
}

pub(crate) fn cmd_check(args: &[String]) -> Result<()> {
    if matches_help(args) {
        print_check_help();
        return Ok(());
    }
    let mut forwarded = remove_flag(args, "--warn-only");
    // Check-specific behavior flags must not suppress the conventional
    // project/task auto-discovery. In particular, `check
    // --probe-executables` still means "check this directory", with only the
    // active-probe policy changed.
    let has_explicit_target = forwarded
        .iter()
        .any(|arg| arg == "--project" || arg == "--config");
    if !has_explicit_target {
        if Path::new("sayuki.project.toml").exists() {
            forwarded.insert(0, "--project".to_string());
        } else {
            forwarded.insert(0, "sayuki.toml".to_string());
            forwarded.insert(0, "--config".to_string());
        }
    }
    if !args.iter().any(|arg| arg == "--warn-only")
        && !forwarded.iter().any(|arg| arg == "--strict")
    {
        forwarded.push("--strict".to_string());
    }
    cmd_doctor(&forwarded)
}

pub(crate) fn cmd_plan(args: &[String]) -> Result<()> {
    if matches_help(args) {
        print_plan_help();
        return Ok(());
    }
    if args.is_empty() && Path::new("sayuki.project.toml").exists() {
        return cmd_stage(&["list".to_string()]);
    }
    if should_use_task_workflow(args) {
        return cmd_workflow(&workflow_task_args(args, true));
    }
    cmd_stage(&prefix_stage_action("dry-run", args))
}

pub(crate) fn cmd_go(args: &[String]) -> Result<()> {
    if matches_help(args) {
        print_go_help();
        return Ok(());
    }
    if args.is_empty() && Path::new("sayuki.project.toml").exists() {
        return Err(SayukiError::new(
            "go requires a stage name inside a project; run 'sayukiclus status' to list stages",
        ));
    }
    if should_use_task_workflow(args) {
        return cmd_workflow(&workflow_task_args(args, false));
    }
    cmd_stage(&prefix_stage_action("run", args))
}

pub(crate) fn cmd_submit(args: &[String]) -> Result<()> {
    if matches_help(args) {
        print_submit_help();
        return Ok(());
    }
    cmd_stage(&prefix_stage_action("submit", args))
}

pub(crate) fn cmd_collect(args: &[String]) -> Result<()> {
    if matches_help(args) {
        print_collect_help();
        return Ok(());
    }
    cmd_stage(&prefix_stage_action("collect", args))
}

pub(crate) fn cmd_status(args: &[String]) -> Result<()> {
    if matches_help(args) {
        print_status_help();
        return Ok(());
    }
    let no_query = args.iter().any(|arg| arg == "--no-query");
    let status_args = args
        .iter()
        .filter(|arg| arg.as_str() != "--no-query")
        .cloned()
        .collect::<Vec<_>>();
    if status_args.is_empty() {
        if Path::new("sayuki.project.toml").exists() {
            return cmd_project_status(PathBuf::from("sayuki.project.toml"), !no_query);
        }
        return cmd_inspect(&[]);
    }
    if status_args.first().is_some_and(|arg| arg.starts_with('-')) {
        return cmd_inspect(&status_args);
    }
    let mut forwarded = prefix_stage_action("status", &status_args);
    if no_query {
        forwarded.push("--no-query".to_string());
    }
    cmd_stage(&forwarded)
}

pub(crate) fn cmd_retry(args: &[String]) -> Result<()> {
    if matches_help(args) {
        print_retry_help();
        return Ok(());
    }
    let mut forwarded = prefix_stage_action("retry", args);
    if !forwarded.iter().any(|arg| arg == "--failed") {
        forwarded.push("--failed".to_string());
    }
    cmd_stage(&forwarded)
}

pub(crate) fn cmd_failed(args: &[String]) -> Result<()> {
    if matches_help(args) {
        print_failed_help();
        return Ok(());
    }
    cmd_stage(&prefix_stage_action("failed", args))
}

pub(crate) fn cmd_log(args: &[String]) -> Result<()> {
    if matches_help(args) {
        print_log_help();
        return Ok(());
    }
    cmd_stage(&prefix_stage_action("log", args))
}

pub(crate) fn cmd_clean(args: &[String]) -> Result<()> {
    if matches_help(args) {
        print_clean_help();
        return Ok(());
    }
    cmd_stage(&prefix_stage_action("clean", args))
}

pub(crate) fn cmd_archive(args: &[String]) -> Result<()> {
    if matches_help(args) {
        print_archive_help();
        return Ok(());
    }
    cmd_stage(&prefix_stage_action("archive", args))
}

pub(crate) fn cmd_stop(args: &[String]) -> Result<()> {
    if matches_help(args) {
        print_stop_help();
        return Ok(());
    }
    cmd_stage(&prefix_stage_action("stop", args))
}

pub(crate) fn cmd_final(args: &[String]) -> Result<()> {
    if matches_help(args) {
        print_final_help();
        return Ok(());
    }
    let dry_run = args.iter().any(|arg| arg == "--dry-run" || arg == "--plan");
    let cleaned = args
        .iter()
        .filter(|arg| !matches!(arg.as_str(), "--dry-run" | "--plan"))
        .cloned()
        .collect::<Vec<_>>();
    let action = if dry_run { "dry-run" } else { "run" };
    let mut forwarded = vec![action.to_string(), "final".to_string()];
    forwarded.extend(cleaned);
    cmd_stage(&forwarded)
}

fn matches_help(args: &[String]) -> bool {
    args.first()
        .is_some_and(|arg| matches!(arg.as_str(), "-h" | "--help"))
}

fn parse_new_args(args: &[String]) -> Result<ProjectInitOptions> {
    let mut options = ProjectInitOptions::default();
    let mut template_was_set = false;
    let mut output_was_set = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "--quick" | "--fast" => {
                options.template = ProjectTemplate::LabQuick;
                if !output_was_set {
                    options.output_dir = PathBuf::from(options.template.default_output_dir());
                }
                template_was_set = true;
            }
            "--standard" | "--full" | "--production" => {
                options.template = ProjectTemplate::LabGaussianOrca;
                if !output_was_set {
                    options.output_dir = PathBuf::from(options.template.default_output_dir());
                }
                template_was_set = true;
            }
            "--template" => {
                options.template =
                    ProjectTemplate::parse(&parse_value(args, &mut index, "--template")?)?;
                if !output_was_set {
                    options.output_dir = PathBuf::from(options.template.default_output_dir());
                }
                template_was_set = true;
            }
            "-o" | "--output" => {
                options.output_dir = PathBuf::from(parse_value(args, &mut index, "--output")?);
                output_was_set = true;
            }
            "--force" => options.force = true,
            "--print" | "--stdout" => options.print_stdout = true,
            other if !other.starts_with('-') => {
                if !template_was_set {
                    if let Ok(template) = ProjectTemplate::parse(other) {
                        options.template = template;
                        if !output_was_set {
                            options.output_dir = PathBuf::from(template.default_output_dir());
                        }
                        template_was_set = true;
                    } else if !output_was_set {
                        options.output_dir = PathBuf::from(other);
                        output_was_set = true;
                    } else {
                        return Err(SayukiError::new(format!("unknown new argument: {}", other)));
                    }
                } else if !output_was_set {
                    options.output_dir = PathBuf::from(other);
                    output_was_set = true;
                } else {
                    return Err(SayukiError::new(format!("unknown new argument: {}", other)));
                }
            }
            other => return Err(SayukiError::new(format!("unknown new option: {}", other))),
        }
        index += 1;
    }
    Ok(options)
}

fn should_use_task_workflow(args: &[String]) -> bool {
    // Production aliases support two modes: project stages and single task
    // files. A bare `plan` outside a project still means `sayuki.toml`, while a
    // bare `plan` inside a project lists stages above. This keeps the common
    // interactive path short without making `workflow --config` disappear for
    // users who prefer one-file task execution.
    args.is_empty()
        || args.first().is_some_and(|arg| {
            arg.starts_with('-')
                || arg.ends_with(".toml")
                || (arg.contains('/') && !Path::new("sayuki.project.toml").exists())
        })
}

fn workflow_task_args(args: &[String], dry_run: bool) -> Vec<String> {
    let mut forwarded = Vec::new();
    if args.is_empty() {
        forwarded.push("--config".to_string());
        forwarded.push("sayuki.toml".to_string());
    } else if args
        .first()
        .is_some_and(|arg| !arg.starts_with('-') && arg.ends_with(".toml"))
    {
        forwarded.push("--config".to_string());
        forwarded.push(args[0].clone());
        forwarded.extend(args[1..].iter().cloned());
    } else {
        forwarded.extend(args.iter().cloned());
    }
    if dry_run && !forwarded.iter().any(|arg| arg == "--dry-run") {
        forwarded.push("--dry-run".to_string());
    }
    forwarded
}

fn prefix_stage_action(action: &str, args: &[String]) -> Vec<String> {
    let mut forwarded = Vec::with_capacity(args.len() + 1);
    forwarded.push(action.to_string());
    forwarded.extend(args.iter().cloned());
    forwarded
}

fn remove_flag(args: &[String], flag: &str) -> Vec<String> {
    args.iter()
        .filter(|arg| arg.as_str() != flag)
        .cloned()
        .collect()
}
