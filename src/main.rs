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
use crate::cli::help::{
    print_doctor_help, print_help, print_thermo_combine_help, print_thermo_ensemble_help,
    print_thermo_help, print_thermo_import_help, print_version,
};
use crate::cli::parse::{
    config_path_arg, load_config_arg, parse_f64, parse_usize, parse_value, WorkflowSource,
};
use sayuki_clus::doctor::DoctorOptions;
use sayuki_clus::thermo::{
    parse_thermo_engine, parse_thermo_model, parse_thermo_standard_state_setting,
    ThermoCombineOptions, ThermoEnsembleOptions, ThermoImportOptions, ThermoOptions,
    ThermoStandardState,
};
use sayuki_clus::{Result, SayukiError};
use std::env;
use std::path::PathBuf;

pub(crate) enum ThermoCommand {
    Compute(ThermoOptions),
    Import(ThermoImportOptions),
    Combine(ThermoCombineOptions),
    Ensemble(ThermoEnsembleOptions),
}

fn parse_thermo_import_args(args: &[String]) -> Result<(ThermoImportOptions, bool)> {
    let mut options = ThermoImportOptions::default();
    let mut quiet = false;
    let mut saw_table = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_thermo_import_help();
                std::process::exit(0);
            }
            "-i" | "--input" => {
                options.input_path = PathBuf::from(parse_value(args, &mut index, "--input")?)
            }
            "-o" | "--output" => {
                options.output_path = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--table" | "--csv" | "--tsv" => {
                options.table_path = PathBuf::from(parse_value(args, &mut index, "--table")?);
                saw_table = true;
            }
            "--energy-key" | "--key" => {
                options.energy_key = parse_value(args, &mut index, "--energy-key")?
            }
            "--align-by" | "--align-key" | "--match-key" => {
                options.align_by = Some(parse_value(args, &mut index, "--align-by")?)
            }
            "--source-frame" => options.align_by = Some("source_frame".to_string()),
            "--dry-run" => options.dry_run = true,
            "-q" | "--quiet" => quiet = true,
            other => {
                return Err(SayukiError::new(format!(
                    "unknown thermo import option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    if !saw_table {
        return Err(SayukiError::new(
            "thermo import requires --table <CSV-or-TSV>",
        ));
    }
    Ok((options, quiet))
}

fn parse_thermo_combine_args(args: &[String]) -> Result<(ThermoCombineOptions, bool)> {
    let mut options = ThermoCombineOptions::default();
    if let Some(config) = load_config_arg(args)? {
        config.apply_thermo_combine(&mut options)?;
    }
    let mut quiet = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_thermo_combine_help();
                std::process::exit(0);
            }
            "-i" | "--input" => {
                options.input_path = PathBuf::from(parse_value(args, &mut index, "--input")?)
            }
            "--corrections" | "--thermo" | "--correction-file" => {
                options.correction_path =
                    PathBuf::from(parse_value(args, &mut index, "--corrections")?)
            }
            "-o" | "--output" => {
                options.output_path = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--sp-energy-key" | "--energy-key" => {
                options.sp_energy_key = parse_value(args, &mut index, "--sp-energy-key")?
            }
            "--correction-key" | "--thermal-key" => {
                options.correction_key = parse_value(args, &mut index, "--correction-key")?
            }
            "--output-key" | "--free-energy-key" => {
                options.output_key = parse_value(args, &mut index, "--output-key")?
            }
            "--sp-method-label" | "--sp-label" | "--sp-method" => {
                options.sp_method_label = Some(parse_value(args, &mut index, "--sp-method-label")?)
            }
            "--correction-method-label" | "--correction-label" | "--freq-method-label" => {
                options.correction_method_label =
                    Some(parse_value(args, &mut index, "--correction-method-label")?)
            }
            "--align-by" | "--align-key" | "--match-key" => {
                options.align_by = Some(parse_value(args, &mut index, "--align-by")?)
            }
            "--source-frame" => options.align_by = Some("source_frame".to_string()),
            "--dry-run" => options.dry_run = true,
            "-q" | "--quiet" => quiet = true,
            "--config" => {
                let _ = parse_value(args, &mut index, "--config")?;
            }
            other => {
                return Err(SayukiError::new(format!(
                    "unknown thermo combine option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    Ok((options, quiet))
}

fn parse_thermo_ensemble_args(args: &[String]) -> Result<(ThermoEnsembleOptions, bool)> {
    let mut options = ThermoEnsembleOptions::default();
    if let Some(config) = load_config_arg(args)? {
        config.apply_thermo_ensemble(&mut options)?;
    }
    let mut quiet = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_thermo_ensemble_help();
                std::process::exit(0);
            }
            "--config" => {
                let _ = parse_value(args, &mut index, "--config")?;
            }
            "-i" | "--input" => {
                options.input_path = PathBuf::from(parse_value(args, &mut index, "--input")?)
            }
            "--energy-key" | "--key" => {
                options.energy_key = parse_value(args, &mut index, "--energy-key")?
            }
            "-T" | "--temperature" => {
                options.temperature =
                    parse_f64(&parse_value(args, &mut index, "-T")?, "--temperature")?
            }
            "--report" | "--report-output" => {
                options.report_path =
                    Some(PathBuf::from(parse_value(args, &mut index, "--report")?))
            }
            "--dry-run" => options.dry_run = true,
            "-q" | "--quiet" => quiet = true,
            other => {
                return Err(SayukiError::new(format!(
                    "unknown thermo ensemble option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    Ok((options, quiet))
}

pub(crate) fn parse_thermo_args(args: &[String]) -> Result<(ThermoCommand, bool)> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        print_thermo_help();
        std::process::exit(0);
    }
    if args[0].eq_ignore_ascii_case("import") {
        let (options, quiet) = parse_thermo_import_args(&args[1..])?;
        return Ok((ThermoCommand::Import(options), quiet));
    }
    if args[0].eq_ignore_ascii_case("combine") {
        let (options, quiet) = parse_thermo_combine_args(&args[1..])?;
        return Ok((ThermoCommand::Combine(options), quiet));
    }
    if args[0].eq_ignore_ascii_case("ensemble") || args[0].eq_ignore_ascii_case("boltzmann") {
        let (options, quiet) = parse_thermo_ensemble_args(&args[1..])?;
        return Ok((ThermoCommand::Ensemble(options), quiet));
    }
    let positional_engine = parse_thermo_engine(&args[0])?;
    let mut options = ThermoOptions {
        engine: positional_engine,
        ..ThermoOptions::default()
    };
    if let Some(config) = load_config_arg(&args[1..])? {
        config.apply_thermo(&mut options)?;
        options.engine = positional_engine;
    }
    let mut quiet = false;
    let mut index = 1usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_thermo_help();
                std::process::exit(0);
            }
            "--config" => {
                let _ = parse_value(args, &mut index, "--config")?;
            }
            "-i" | "--input" => {
                options.input_path = PathBuf::from(parse_value(args, &mut index, "--input")?)
            }
            "-o" | "--output" => {
                options.output_path = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--workdir" => {
                options.work_root = PathBuf::from(parse_value(args, &mut index, "--workdir")?)
            }
            "--log-pattern" => {
                options.log_pattern = Some(parse_value(args, &mut index, "--log-pattern")?)
            }
            "--thermo-engine" | "--thermo-program" => {
                options.engine =
                    parse_thermo_engine(&parse_value(args, &mut index, "--thermo-engine")?)?
            }
            "--thermo-model" | "--model" | "--low-freq-model" => {
                options.model =
                    parse_thermo_model(&parse_value(args, &mut index, "--thermo-model")?)?
            }
            "--standard-state" | "--thermo-standard-state" => {
                let (standard_state, concentration) = parse_thermo_standard_state_setting(
                    &parse_value(args, &mut index, "--standard-state")?,
                )?;
                options.standard_state = standard_state;
                if let Some(concentration) = concentration {
                    options.concentration_molar = concentration;
                }
            }
            "--concentration" | "--concentration-molar" | "--standard-concentration" => {
                options.concentration_molar = parse_f64(
                    &parse_value(args, &mut index, "--concentration")?,
                    "--concentration",
                )?;
                options.standard_state = ThermoStandardState::Molar;
            }
            "-T" | "--temperature" => {
                options.temperature =
                    parse_f64(&parse_value(args, &mut index, "-T")?, "--temperature")?
            }
            "--pressure" => {
                options.pressure_atm =
                    parse_f64(&parse_value(args, &mut index, "--pressure")?, "--pressure")?
            }
            "--freq-scale" | "--frequency-scale" => {
                let scale = parse_f64(
                    &parse_value(args, &mut index, "--freq-scale")?,
                    "--freq-scale",
                )?;
                options.set_frequency_scale(scale);
            }
            "--zpe-scale" | "--sclZPE" | "--scl-zpe" => {
                options.zpe_scale = parse_f64(
                    &parse_value(args, &mut index, "--zpe-scale")?,
                    "--zpe-scale",
                )?
            }
            "--heat-scale" | "--sclheat" | "--scl-heat" => {
                options.heat_scale = parse_f64(
                    &parse_value(args, &mut index, "--heat-scale")?,
                    "--heat-scale",
                )?
            }
            "--entropy-scale" | "--sclS" | "--scl-s" => {
                options.entropy_scale = parse_f64(
                    &parse_value(args, &mut index, "--entropy-scale")?,
                    "--entropy-scale",
                )?
            }
            "--cv-scale" | "--sclCV" | "--scl-cv" => {
                options.cv_scale =
                    parse_f64(&parse_value(args, &mut index, "--cv-scale")?, "--cv-scale")?
            }
            "--freq-floor" | "--frequency-floor" | "--low-freq" => {
                options.frequency_floor_cm = parse_f64(
                    &parse_value(args, &mut index, "--freq-floor")?,
                    "--freq-floor",
                )?
            }
            "--qrrho-cutoff" | "--qrrho-threshold" | "--interp-cutoff" => {
                options.qrrho_cutoff_cm = parse_f64(
                    &parse_value(args, &mut index, "--qrrho-cutoff")?,
                    "--qrrho-cutoff",
                )?
            }
            "--qrrho-alpha" | "--qrrho-exponent" => {
                options.qrrho_alpha = parse_f64(
                    &parse_value(args, &mut index, "--qrrho-alpha")?,
                    "--qrrho-alpha",
                )?
            }
            "--symmetry" | "--symmetry-number" => {
                options.symmetry_number =
                    parse_usize(&parse_value(args, &mut index, "--symmetry")?, "--symmetry")?
            }
            "--dry-run" => options.dry_run = true,
            "-q" | "--quiet" => quiet = true,
            other => {
                return Err(SayukiError::new(format!(
                    "unknown thermo option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    Ok((ThermoCommand::Compute(options), quiet))
}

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
