mod cli;

use crate::cli::commands::doctor::cmd_doctor;
use crate::cli::commands::generate::cmd_generate;
use crate::cli::commands::isostat::cmd_isostat;
use crate::cli::commands::run::cmd_run;
use crate::cli::commands::sample::cmd_sample;
use crate::cli::commands::stage::cmd_stage;
use crate::cli::commands::thermo::cmd_thermo;
use crate::cli::commands::utility::{cmd_inspect, cmd_run_worker};
use crate::cli::commands::workflow::{cmd_workflow, parse_workflow_args};
use crate::cli::commands::writers::{cmd_init, cmd_project, cmd_recipe, cmd_script};
use crate::cli::help::{print_doctor_help, print_help, print_version};
use crate::cli::parse::{config_path_arg, parse_value, WorkflowSource};
use sayuki_clus::doctor::DoctorOptions;
use sayuki_clus::{Result, SayukiError};
use std::env;
use std::path::PathBuf;

pub(crate) fn parse_doctor_args(args: &[String]) -> Result<DoctorOptions> {
    let mut options = DoctorOptions {
        config_path: config_path_arg(args)?,
        ..DoctorOptions::default()
    };
    let mut no_plan = false;
    let mut passthrough = Vec::new();
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_doctor_help();
                std::process::exit(0);
            }
            "--crest" => options.check_crest = true,
            "--ase" => options.check_ase = true,
            "--maple" => options.check_maple = true,
            "--strict" => options.strict = true,
            "--no-plan" => no_plan = true,
            "--project" => {
                let next_is_value = args
                    .get(index + 1)
                    .map(|value| !value.starts_with('-'))
                    .unwrap_or(false);
                if next_is_value {
                    index += 1;
                    options.project_path = Some(PathBuf::from(args[index].clone()));
                } else {
                    options.project_path = Some(PathBuf::from("sayuki.project.toml"));
                }
            }
            "--config" => {
                passthrough.push(args[index].clone());
                passthrough.push(parse_value(args, &mut index, "--config")?);
            }
            _ => passthrough.push(args[index].clone()),
        }
        index += 1;
    }
    let project_only = options.project_path.is_some() && options.config_path.is_none();
    if !(no_plan || project_only)
        && options
            .config_path
            .as_ref()
            .map(|path| path.exists())
            .unwrap_or(true)
    {
        let workflow = parse_workflow_args(&passthrough)?;
        match workflow.source {
            WorkflowSource::Run => {
                let mut run_options = workflow.run_options;
                run_options.dry_run = true;
                options.run_options = Some(run_options);
            }
            WorkflowSource::Sample => {
                let mut sample_options = workflow.sample_options;
                sample_options.dry_run = true;
                options.sample_options = Some(sample_options);
            }
            WorkflowSource::Isostat => {}
            WorkflowSource::Thermo => {}
        }
    }
    Ok(options)
}

fn run() -> Result<()> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        print_help();
        return Ok(());
    }
    if matches!(args[0].as_str(), "-V" | "--version" | "version") {
        print_version();
        return Ok(());
    }
    match args[0].as_str() {
        "project" => cmd_project(&args[1..]),
        "stage" => cmd_stage(&args[1..]),
        "init" => cmd_init(&args[1..]),
        "recipe" => cmd_recipe(&args[1..]),
        "script" => cmd_script(&args[1..]),
        "generate" | "gen" => cmd_generate(&args[1..]),
        "isostat" => cmd_isostat(&args[1..]),
        "thermo" | "shermo" => cmd_thermo(&args[1..]),
        "run" => cmd_run(&args[1..]),
        "sample" => cmd_sample(&args[1..]),
        "workflow" => cmd_workflow(&args[1..]),
        "inspect" => cmd_inspect(&args[1..]),
        "doctor" => cmd_doctor(&args[1..]),
        "run-worker" => cmd_run_worker(&args[1..]),
        other => Err(SayukiError::new(format!("unknown command: {}", other))),
    }
}

fn main() {
    if let Err(err) = run() {
        eprintln!("sayukiclus: {}", err);
        std::process::exit(1);
    }
}
