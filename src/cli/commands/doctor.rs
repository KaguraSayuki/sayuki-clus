use crate::cli::commands::workflow::parse_workflow_args;
use crate::cli::help::print_doctor_help;
use crate::cli::parse::{config_path_arg, parse_value, WorkflowSource};
use sayuki_core::{Result, SayukiError};
use sayuki_engine::doctor::{doctor_table, run_doctor, strict_result, DoctorOptions};
use std::io::{self, Write};

// Doctor parsing is intentionally close to the doctor command wrapper because
// it has one unusual behavior: unless `--no-plan` is used,
// it reuses workflow parsing to build a dry-run plan for backend/sample checks.
// Keeping that compatibility hook here keeps `main.rs` as a pure dispatcher.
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
            "--rdkit" => options.check_rdkit = true,
            "--rdkit-python" => {
                options.rdkit_python = Some(parse_value(args, &mut index, "--rdkit-python")?);
            }
            // Active probes execute paths supplied by the task configuration.
            // Keep that trust boundary explicit instead of making routine
            // `check` or `doctor` execute a repository-controlled program.
            "--probe-executables" => options.probe_executables = true,
            "--strict" => options.strict = true,
            "--no-plan" => no_plan = true,
            "--config" => {
                passthrough.push(args[index].clone());
                passthrough.push(parse_value(args, &mut index, "--config")?);
            }
            _ => passthrough.push(args[index].clone()),
        }
        index += 1;
    }
    if !no_plan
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

// The command wrapper prints the environment and config report; `--strict` turns
// a failed check into a failed command.
pub(crate) fn cmd_doctor(args: &[String]) -> Result<()> {
    let options = parse_doctor_args(args).map_err(SayukiError::into_usage)?;
    let report = run_doctor(&options);
    print!("{}", doctor_table(&report));
    io::stdout().flush()?;
    if options.strict {
        strict_result(&report)?;
    }
    Ok(())
}
