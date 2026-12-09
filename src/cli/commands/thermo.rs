use crate::cli::help::{
    print_thermo_combine_help, print_thermo_ensemble_help, print_thermo_help,
    print_thermo_import_help,
};
use crate::cli::output::format_frame_indices;
use crate::cli::parse::{load_config_arg, parse_f64, parse_usize, parse_value};
use sayuki_core::{Result, SayukiError};
use sayuki_engine::thermo::{
    combine_sp_thermo, imaginary_frequency_warning, import_thermo_table, parse_thermo_engine,
    parse_thermo_model, parse_thermo_standard_state_setting, run_thermo, run_thermo_ensemble,
    thermo_ensemble_report_text, ThermoCombineOptions, ThermoEnsembleOptions, ThermoImportOptions,
    ThermoOptions, ThermoStandardState,
};
use std::path::PathBuf;

// Keep the hand-written thermo parser beside the thermo command wrapper. The
// subcommands share many option names but feed different option structs, so the
// parser remains explicit until a later CLI parser migration has snapshot
// coverage for help text and diagnostics.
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
                options.temperature = Some(parse_f64(
                    &parse_value(args, &mut index, "-T")?,
                    "--temperature",
                )?)
            }
            "--degeneracy" => {
                options.recorded_degeneracy =
                    match parse_value(args, &mut index, "--degeneracy")?.as_str() {
                        "unit" => false,
                        "recorded" => true,
                        other => {
                            return Err(SayukiError::new(format!(
                                "unknown degeneracy {other}; expected unit or recorded"
                            )))
                        }
                    };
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
                options.symmetry_number = Some(parse_usize(
                    &parse_value(args, &mut index, "--symmetry")?,
                    "--symmetry",
                )?)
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

// Thermochemistry calculations, table import, SP+correction combination, and
// ensemble statistics stay in the library. This wrapper owns the stable CLI
// subcommand dispatch and printed summaries so future formula changes do not
// accidentally reshape user-facing diagnostics or smoke-test output.
pub(crate) fn cmd_thermo(args: &[String]) -> Result<()> {
    let (command, quiet) = parse_thermo_args(args).map_err(SayukiError::into_usage)?;
    match command {
        ThermoCommand::Compute(options) => {
            let result = run_thermo(&options)?;
            if !quiet {
                let standard_state = match options.standard_state {
                    ThermoStandardState::Gas => "gas".to_string(),
                    ThermoStandardState::Molar => {
                        format!("{:.6} M", options.concentration_molar)
                    }
                };
                println!(
                    "Thermo source: {} {}, frames={}, T={} K, P={} atm, standard_state={}",
                    options.engine.label(),
                    options.model.label(),
                    result.frame_count,
                    options.temperature,
                    options.pressure_atm,
                    standard_state
                );
                for frame in &result.frames {
                    println!(
                        "Frame {}: G={:.12} H={:.12} Gcorr={:.12} ZPE={:.12} S={:.6} imag_freqs={} from {}",
                        frame.index,
                        frame.properties.g_hartree,
                        frame.properties.h_hartree,
                        frame.properties.g_correction_hartree,
                        frame.properties.zpe_hartree,
                        frame.properties.entropy_j_mol_k,
                        frame.properties.imaginary_frequency_count,
                        frame.log_path.display()
                    );
                }
                let saddle_points = result
                    .frames
                    .iter()
                    .filter(|frame| frame.properties.imaginary_frequency_count > 0)
                    .map(|frame| frame.index)
                    .collect::<Vec<_>>();
                if !saddle_points.is_empty() {
                    println!(
                        "{}",
                        imaginary_frequency_warning(&format_frame_indices(&saddle_points))
                    );
                }
                if result.dry_run {
                    println!(
                        "Dry run only; thermo output would write {}",
                        result.output_path.display()
                    );
                } else {
                    println!("Wrote {}", result.output_path.display());
                }
            }
        }
        ThermoCommand::Import(options) => {
            let result = import_thermo_table(&options)?;
            if !quiet {
                println!(
                    "Thermo import: table={}, frames={}, energy_key={}",
                    result.table_path.display(),
                    result.frame_count,
                    result.energy_key
                );
                if let Some(key) = &result.align_by {
                    println!("Alignment: {key}");
                }
                for frame in &result.frames {
                    if let Some(id) = &frame.alignment_id {
                        println!(
                            "Frame {} [{}]: {}={:.12}",
                            frame.index, id, result.energy_key, frame.value_hartree
                        );
                    } else {
                        println!(
                            "Frame {}: {}={:.12}",
                            frame.index, result.energy_key, frame.value_hartree
                        );
                    }
                }
                if result.dry_run {
                    println!(
                        "Dry run only; thermo import output would write {}",
                        result.output_path.display()
                    );
                } else {
                    println!("Wrote {}", result.output_path.display());
                }
            }
        }
        ThermoCommand::Combine(options) => {
            let result = combine_sp_thermo(&options)?;
            if !quiet {
                println!(
                    "Thermo combine: input={}, corrections={}, frames={}, {}={}+{}",
                    result.input_path.display(),
                    result.correction_path.display(),
                    result.frame_count,
                    result.output_key,
                    result.sp_energy_key,
                    result.correction_key
                );
                if let Some(key) = &result.align_by {
                    println!("Alignment: {key}");
                }
                for frame in &result.frames {
                    if let Some(id) = &frame.alignment_id {
                        println!(
                            "Frame {} [{} <- {}]: {}={:.12} {}={:.12} {}={:.12}",
                            frame.index,
                            id,
                            frame.correction_index,
                            result.sp_energy_key,
                            frame.sp_energy_hartree,
                            result.correction_key,
                            frame.correction_hartree,
                            result.output_key,
                            frame.value_hartree
                        );
                    } else {
                        println!(
                            "Frame {}: {}={:.12} {}={:.12} {}={:.12}",
                            frame.index,
                            result.sp_energy_key,
                            frame.sp_energy_hartree,
                            result.correction_key,
                            frame.correction_hartree,
                            result.output_key,
                            frame.value_hartree
                        );
                    }
                }
                if result.dry_run {
                    println!(
                        "Dry run only; thermo combine output would write {}",
                        result.output_path.display()
                    );
                } else {
                    println!("Wrote {}", result.output_path.display());
                }
            }
        }
        ThermoCommand::Ensemble(options) => {
            let result = run_thermo_ensemble(&options)?;
            if !quiet {
                if result.dry_run {
                    println!(
                        "Thermo ensemble: input={}, energy_key={}, T={} K",
                        result.input_path.display(),
                        result.energy_key,
                        result.temperature
                    );
                    if let Some(report_path) = &result.report_path {
                        println!(
                            "Dry run only; ensemble report would write {}",
                            report_path.display()
                        );
                    } else {
                        println!("Dry run only; ensemble report would print to stdout");
                    }
                } else if let Some(report_path) = &result.report_path {
                    println!(
                        "Thermo ensemble: input={}, frames={}, energy_key={}, T={} K",
                        result.input_path.display(),
                        result.frame_count,
                        result.energy_key,
                        result.temperature
                    );
                    if let (Some(index), Some(energy)) =
                        (result.min_frame_index, result.min_energy_hartree)
                    {
                        println!(
                            "Minimum: frame {} {}={:.12}",
                            index, result.energy_key, energy
                        );
                    }
                    if let Some(value) = result.ensemble_free_energy_hartree {
                        println!("Ensemble free energy: {:.12}", value);
                    }
                    println!("Wrote {}", report_path.display());
                } else {
                    println!("{}", thermo_ensemble_report_text(&result));
                }
            }
        }
    }
    Ok(())
}
