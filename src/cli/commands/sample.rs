use crate::cli::help::print_sample_help;
use crate::cli::input_resolver::{resolve_initial_input, InitialInputSection};
use crate::cli::output::print_sample_split_outputs;
use crate::cli::parse::{
    config_path_arg, load_config_arg, parse_f64, parse_i32, parse_u64, parse_usize, parse_value,
    SampleResourceCliOverrides,
};
use sayuki_core::{Result, SayukiError};
use sayuki_engine::sample::{
    parse_crest_runtype, parse_sample_collect, parse_sample_engine, plan_sample, run_sample,
    sample_plan_table, SampleOptions,
};
use std::path::PathBuf;

// Standalone sampling remains an external-process bridge. The CLI parser may
// assemble CREST/ASE-MD options and dry-run plans, but the Rust core should not
// embed sampler physics, Python environments, model downloads, or GPU setup.
fn parse_sample_args(args: &[String]) -> Result<(SampleOptions, bool)> {
    let mut options = SampleOptions::default();
    let config_path = config_path_arg(args)?;
    // Keep the config-first contract here: sayuki.toml establishes the durable
    // sampling task, and explicit CLI flags are short-lived overrides for smoke
    // tests, wrappers, or one-off corrections. This mirrors workflow parsing so
    // `sample` and `workflow --source sample` do not drift apart.
    let config = load_config_arg(args)?;
    if let Some(config) = config.as_ref() {
        config.apply_sample_without_resources(&mut options)?;
    }
    let mut quiet = false;
    let mut input_overridden = false;
    let mut resource_overrides = SampleResourceCliOverrides::default();
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_sample_help();
                std::process::exit(0);
            }
            "--config" => {
                let _ = parse_value(args, &mut index, "--config")?;
            }
            "-i" | "--input" => {
                options.input_path = PathBuf::from(parse_value(args, &mut index, "--input")?);
                input_overridden = true;
            }
            "-o" | "--output" => {
                options.output_path = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--engine" => {
                options.engine = parse_sample_engine(&parse_value(args, &mut index, "--engine")?)?
            }
            "--crest-bin" => options.crest_bin = parse_value(args, &mut index, "--crest-bin")?,
            "--crest-input" => {
                options.crest_input = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--crest-input",
                )?))
            }
            "--crest-cinp" => {
                options.crest_cinp = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--crest-cinp",
                )?))
            }
            "--crest-fix-atoms" => {
                options.crest_fix_atoms = Some(parse_value(args, &mut index, "--crest-fix-atoms")?)
            }
            "--crest-constrain-atoms" => {
                options.crest_constrain_atoms =
                    Some(parse_value(args, &mut index, "--crest-constrain-atoms")?)
            }
            "--crest-force-constant" | "--crest-constraint-force-constant" => {
                options.crest_constraint_force_constant = Some(parse_f64(
                    &parse_value(args, &mut index, "--crest-force-constant")?,
                    "--crest-force-constant",
                )?)
            }
            "--crest-wall" | "--crest-wall-sphere" => {
                options.crest_wall = Some(parse_value(args, &mut index, "--crest-wall")?)
            }
            "--crest-wall-atoms" => {
                options.crest_wall_atoms =
                    Some(parse_value(args, &mut index, "--crest-wall-atoms")?)
            }
            "--crest-wall-potential" => {
                options.crest_wall_potential =
                    parse_value(args, &mut index, "--crest-wall-potential")?
            }
            "--crest-cma" => options.crest_cma = true,
            "--crest-runtype" => {
                options.crest_runtype = Some(parse_crest_runtype(&parse_value(
                    args,
                    &mut index,
                    "--crest-runtype",
                )?)?)
            }
            "--crest-mtd-routes" | "--crest-routes" => {
                options.crest_mtd_routes = Some(parse_usize(
                    &parse_value(args, &mut index, "--crest-mtd-routes")?,
                    "--crest-mtd-routes",
                )?)
            }
            "--crest-threads-per-route" | "--crest-cores-per-route" | "--crest-cpus-per-route" => {
                options.crest_threads_per_route = Some(parse_usize(
                    &parse_value(args, &mut index, "--crest-threads-per-route")?,
                    "--crest-threads-per-route",
                )?)
            }
            "--crest-args" => options.crest_args = parse_value(args, &mut index, "--crest-args")?,
            "--ase-python" | "--ase-python-bin" => {
                options.ase_python = parse_value(args, &mut index, "--ase-python")?
            }
            "--ase-script" | "--ase-runner" | "--ase-bridge" => {
                options.ase_script = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--ase-script",
                )?))
            }
            "--ase-output" | "--ase-sample-output" | "--ase-sampled-output" => {
                options.ase_sample_output = parse_value(args, &mut index, "--ase-output")?
            }
            "--ase-args" => options.ase_args = parse_value(args, &mut index, "--ase-args")?,
            "--ase-temperature" | "--ase-temperature-k" => {
                options.ase_temperature_kelvin = Some(parse_f64(
                    &parse_value(args, &mut index, "--ase-temperature")?,
                    "--ase-temperature",
                )?)
            }
            "--ase-timestep" | "--ase-timestep-fs" => {
                options.ase_timestep_fs = Some(parse_f64(
                    &parse_value(args, &mut index, "--ase-timestep")?,
                    "--ase-timestep",
                )?)
            }
            "--ase-friction" => {
                options.ase_friction = Some(parse_f64(
                    &parse_value(args, &mut index, "--ase-friction")?,
                    "--ase-friction",
                )?)
            }
            "--ase-model" => {
                options.ase_model = Some(parse_value(args, &mut index, "--ase-model")?)
            }
            "--ase-seed" => {
                options.ase_seed = Some(parse_u64(
                    &parse_value(args, &mut index, "--ase-seed")?,
                    "--ase-seed",
                )?)
            }
            "--ase-device" => {
                options.ase_device = Some(parse_value(args, &mut index, "--ase-device")?)
            }
            "--sample-stride" | "--trajectory-stride" | "--stride" => {
                options.sample_stride = parse_usize(
                    &parse_value(args, &mut index, "--sample-stride")?,
                    "--sample-stride",
                )?
            }
            "--threads" | "-T" => {
                options.threads = Some(parse_usize(
                    &parse_value(args, &mut index, "--threads")?,
                    "--threads",
                )?);
                resource_overrides.threads = true;
            }
            "--charge" => {
                options.charge = Some(parse_i32(
                    &parse_value(args, &mut index, "--charge")?,
                    "--charge",
                )?)
            }
            "--uhf" => {
                options.uhf = Some(parse_i32(
                    &parse_value(args, &mut index, "--uhf")?,
                    "--uhf",
                )?)
            }
            "--collect" => {
                options.collect =
                    parse_sample_collect(&parse_value(args, &mut index, "--collect")?)?
            }
            "--conformers-output" => {
                options.conformers_output_path = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--conformers-output",
                )?))
            }
            "--rotamers-output" => {
                options.rotamers_output_path = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--rotamers-output",
                )?))
            }
            "--workdir" => {
                options.work_root = Some(PathBuf::from(parse_value(args, &mut index, "--workdir")?))
            }
            "--dry-run" => options.dry_run = true,
            "--resume" => options.resume = true,
            "--keepdir" => options.keepdir = true,
            "-q" | "--quiet" => quiet = true,
            other => {
                return Err(SayukiError::new(format!(
                    "unknown sample option: {}",
                    other
                )))
            }
        }
        index += 1;
    }
    if let Some(config) = config.as_ref() {
        resource_overrides.apply(config, &mut options)?;
    }
    resolve_initial_input(
        config_path.as_deref(),
        InitialInputSection::Sample,
        &mut options.input_path,
        input_overridden,
    )?;
    Ok((options, quiet))
}

pub(crate) fn cmd_sample(args: &[String]) -> Result<()> {
    let (options, quiet) = parse_sample_args(args).map_err(SayukiError::into_usage)?;
    if options.dry_run {
        // Dry-run intentionally goes through the same planner used by execution.
        // That keeps CREST/ASE command rendering, copied helper paths, and
        // resource mappings visible without creating work directories or calling
        // external samplers.
        let plan = plan_sample(&options)?;
        print!("{}", sample_plan_table(&plan));
        println!("Dry run only; no sample directory was created and no command was executed.");
        return Ok(());
    }
    let result = run_sample(&options)?;
    if !quiet {
        println!("Sampled {} frame(s)", result.frame_count);
        if result.reused {
            println!(
                "Reused existing CREST output in {}",
                result.workdir.display()
            );
        }
        println!("Workdir {}", result.workdir.display());
        println!("Wrote {}", result.output_path.display());
        print_sample_split_outputs(&result.split_outputs);
    }
    Ok(())
}
