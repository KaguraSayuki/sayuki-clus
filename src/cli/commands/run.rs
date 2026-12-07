use crate::cli::help::{print_run_help, print_run_help_all};
use crate::cli::input_resolver::{resolve_initial_input, InitialInputSection};
use crate::cli::output::print_run_batch_result;
use crate::cli::parse::{
    config_path_arg, load_config_arg, parse_backend, parse_energy_unit, parse_i32, parse_usize,
    parse_value, RunResourceCliOverrides,
};
use sayuki_core::{Result, SayukiError};
use sayuki_engine::run::{
    parse_frame_list, parse_run_scheduler, parse_run_scheduler_mode, plan_batch, plan_table,
    run_batch_detailed, scheduler_plan_table, RunOptions,
};
use std::path::PathBuf;

// The standalone `run` command owns only the CLI surface for frame execution.
// Backend-specific chemistry, scheduler script generation, manifest handling,
// and worker execution stay in the library modules under `sayuki_engine::run`.
// Keeping that split visible matters because workflow, scheduler arrays, and
// future wrappers all need to share the same lower-level planner/executor.
fn parse_run_args(args: &[String]) -> Result<(RunOptions, bool)> {
    let mut options = RunOptions::default();
    let config_path = config_path_arg(args)?;
    // Config values are loaded first and CLI flags override them. This is the
    // user-facing config-first contract: `sayuki.toml` is the durable task file,
    // while long CLI forms remain useful for smoke tests, wrappers, and one-off
    // debugging without becoming a separate source of truth.
    let config = load_config_arg(args)?;
    if let Some(config) = config.as_ref() {
        config.apply_run_without_resources(&mut options)?;
    }
    let mut quiet = false;
    let mut input_overridden = false;
    let mut resource_overrides = RunResourceCliOverrides::default();
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_run_help();
                std::process::exit(0);
            }
            "--help-all" => {
                print_run_help_all();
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
            "--dry-run" => options.dry_run = true,
            "--command" => options.command_template = parse_value(args, &mut index, "--command")?,
            "--backend" => {
                options.backend = parse_backend(&parse_value(args, &mut index, "--backend")?)?
            }
            "--xtb-bin" => options.xtb_bin = parse_value(args, &mut index, "--xtb-bin")?,
            "--xtb-method" => {
                options.xtb_method = Some(parse_value(args, &mut index, "--xtb-method")?)
            }
            "--xtb-gfn" => options.xtb_gfn = Some(parse_value(args, &mut index, "--xtb-gfn")?),
            "--xtb-opt-level" | "--xtb-opt" => {
                options.xtb_opt_level = Some(parse_value(args, &mut index, "--xtb-opt-level")?)
            }
            "--xtb-acc" => options.xtb_acc = Some(parse_value(args, &mut index, "--xtb-acc")?),
            "--xtb-etemp" => {
                options.xtb_etemp = Some(parse_value(args, &mut index, "--xtb-etemp")?)
            }
            "--xtb-cycles" => {
                options.xtb_cycles = Some(parse_usize(
                    &parse_value(args, &mut index, "--xtb-cycles")?,
                    "--xtb-cycles",
                )?)
            }
            "--xtb-parallel" => {
                options.xtb_parallel = Some(parse_usize(
                    &parse_value(args, &mut index, "--xtb-parallel")?,
                    "--xtb-parallel",
                )?);
                resource_overrides.xtb_parallel = true;
            }
            "--xtb-solvent" => {
                options.xtb_solvent = Some(parse_value(args, &mut index, "--xtb-solvent")?)
            }
            "--xtb-solvent-model" => {
                options.xtb_solvent_model =
                    Some(parse_value(args, &mut index, "--xtb-solvent-model")?)
            }
            "--xtb-solvent-reference" => {
                options.xtb_solvent_reference =
                    Some(parse_value(args, &mut index, "--xtb-solvent-reference")?)
            }
            "--xtb-input" => {
                options.xtb_input =
                    Some(PathBuf::from(parse_value(args, &mut index, "--xtb-input")?))
            }
            "--xtb-namespace" => {
                options.xtb_namespace = Some(parse_value(args, &mut index, "--xtb-namespace")?)
            }
            "--xtb-strict" => options.xtb_strict = true,
            "--xtb-copy-input" => options.xtb_copy_input = true,
            "--xtb-no-restart" => options.xtb_no_restart = true,
            "--xtb-args" => options.xtb_args = parse_value(args, &mut index, "--xtb-args")?,
            "--orca-bin" => options.orca_bin = parse_value(args, &mut index, "--orca-bin")?,
            "--orca-keywords" | "--orca-simple-input" => {
                options.orca_keywords = parse_value(args, &mut index, "--orca-keywords")?
            }
            "--orca-blocks" => {
                options.orca_blocks = parse_value(args, &mut index, "--orca-blocks")?
            }
            "--orca-pal" => {
                options.orca_pal = Some(parse_usize(
                    &parse_value(args, &mut index, "--orca-pal")?,
                    "--orca-pal",
                )?);
                resource_overrides.orca_pal = true;
            }
            "--orca-input-name" | "--orca-input-file" => {
                options.orca_input = parse_value(args, &mut index, "--orca-input-name")?
            }
            "--gaussian-bin" => {
                options.gaussian_bin = parse_value(args, &mut index, "--gaussian-bin")?
            }
            "--gaussian-route" | "--gaussian-keywords" => {
                options.gaussian_route = parse_value(args, &mut index, "--gaussian-route")?
            }
            "--gaussian-input-name" | "--gaussian-input-file" => {
                options.gaussian_input = parse_value(args, &mut index, "--gaussian-input-name")?
            }
            "--gaussian-title" => {
                options.gaussian_title = parse_value(args, &mut index, "--gaussian-title")?
            }
            "--gaussian-link0" => {
                options.gaussian_link0 = parse_value(args, &mut index, "--gaussian-link0")?
            }
            "--gaussian-extra-section" | "--gaussian-extra-sections" => {
                options.gaussian_extra_sections =
                    parse_value(args, &mut index, "--gaussian-extra-section")?
            }
            "--gaussian-mem" => {
                options.gaussian_mem = Some(parse_value(args, &mut index, "--gaussian-mem")?)
            }
            "--gaussian-nprocshared" | "--gaussian-nproc" | "--gaussian-parallel" => {
                options.gaussian_nprocshared = Some(parse_usize(
                    &parse_value(args, &mut index, "--gaussian-nprocshared")?,
                    "--gaussian-nprocshared",
                )?);
                resource_overrides.gaussian_nprocshared = true;
            }
            "--gaussian-chk" => {
                options.gaussian_chk = Some(parse_value(args, &mut index, "--gaussian-chk")?)
            }
            "--gaussian-no-chk" => options.gaussian_chk = None,
            "--mopac-bin" => options.mopac_bin = parse_value(args, &mut index, "--mopac-bin")?,
            "--mopac-keywords" => {
                options.mopac_keywords = parse_value(args, &mut index, "--mopac-keywords")?
            }
            "--mopac-input-name" | "--mopac-input-file" => {
                options.mopac_input = parse_value(args, &mut index, "--mopac-input-name")?
            }
            "--mopac-title" => {
                options.mopac_title = parse_value(args, &mut index, "--mopac-title")?
            }
            "--mopac-extra-lines" | "--mopac-extra-section" => {
                options.mopac_extra_lines = parse_value(args, &mut index, "--mopac-extra-lines")?
            }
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
            "--ase-result" | "--ase-result-xyz" => {
                options.ase_result = parse_value(args, &mut index, "--ase-result")?
            }
            "--ase-energy-regex" => {
                options.ase_energy_regex =
                    Some(parse_value(args, &mut index, "--ase-energy-regex")?)
            }
            "--ase-energy-unit" => {
                options.ase_energy_unit = Some(parse_energy_unit(&parse_value(
                    args,
                    &mut index,
                    "--ase-energy-unit",
                )?)?);
            }
            "--maple-bin" => options.maple_bin = parse_value(args, &mut index, "--maple-bin")?,
            "--maple-setup" => {
                options.maple_setup = parse_value(args, &mut index, "--maple-setup")?
            }
            "--maple-input-name" | "--maple-input-file" => {
                options.maple_input = parse_value(args, &mut index, "--maple-input-name")?
            }
            "--maple-model" => {
                options.maple_model = parse_value(args, &mut index, "--maple-model")?
            }
            "--maple-task" => options.maple_task = parse_value(args, &mut index, "--maple-task")?,
            "--maple-device" => {
                options.maple_device = Some(parse_value(args, &mut index, "--maple-device")?)
            }
            "--maple-opt-method" | "--maple-method" => {
                options.maple_opt_method =
                    Some(parse_value(args, &mut index, "--maple-opt-method")?)
            }
            "--maple-opt-level" | "--maple-level" => {
                options.maple_opt_level = Some(parse_value(args, &mut index, "--maple-opt-level")?)
            }
            "--maple-opt-max-iter" | "--maple-max-iter" | "--maple-cycles" => {
                options.maple_opt_max_iter = Some(parse_usize(
                    &parse_value(args, &mut index, "--maple-opt-max-iter")?,
                    "--maple-opt-max-iter",
                )?)
            }
            "--maple-args" => options.maple_args = parse_value(args, &mut index, "--maple-args")?,
            "--obabel-bin" | "--openbabel-bin" => {
                options.openbabel_bin = parse_value(args, &mut index, "--obabel-bin")?
            }
            "--obabel-gen3d" | "--openbabel-gen3d" => options.openbabel_gen3d = true,
            "--obabel-add-hydrogens" | "--openbabel-add-hydrogens" => {
                options.openbabel_add_hydrogens = true
            }
            "--obabel-delete-hydrogens" | "--openbabel-delete-hydrogens" => {
                options.openbabel_delete_hydrogens = true
            }
            "--obabel-minimize" | "--openbabel-minimize" => options.openbabel_minimize = true,
            "--obabel-ff" | "--obabel-forcefield" | "--openbabel-ff" => {
                options.openbabel_forcefield = Some(parse_value(args, &mut index, "--obabel-ff")?)
            }
            "--obabel-steps" | "--openbabel-steps" => {
                options.openbabel_steps = Some(parse_usize(
                    &parse_value(args, &mut index, "--obabel-steps")?,
                    "--obabel-steps",
                )?)
            }
            "--obabel-crit" | "--openbabel-crit" => {
                options.openbabel_crit = Some(parse_value(args, &mut index, "--obabel-crit")?)
            }
            "--obabel-sd" | "--openbabel-sd" => options.openbabel_sd = true,
            "--obabel-newton" | "--openbabel-newton" => options.openbabel_newton = true,
            "--obabel-log" | "--openbabel-log" => options.openbabel_log = true,
            "--obabel-args" | "--openbabel-args" => {
                options.openbabel_args = parse_value(args, &mut index, "--obabel-args")?
            }
            "--charge" => {
                options.charge = Some(parse_i32(
                    &parse_value(args, &mut index, "--charge")?,
                    "--charge",
                )?)
            }
            "--multiplicity" | "--mult" => {
                options.multiplicity = Some(parse_i32(
                    &parse_value(args, &mut index, "--multiplicity")?,
                    "--multiplicity",
                )?)
            }
            "--uhf" => {
                options.uhf = Some(parse_i32(
                    &parse_value(args, &mut index, "--uhf")?,
                    "--uhf",
                )?)
            }
            "--result-xyz" => options.result_xyz = parse_value(args, &mut index, "--result-xyz")?,
            "--workdir" => {
                options.work_root = Some(PathBuf::from(parse_value(args, &mut index, "--workdir")?))
            }
            "--first" => {
                options.first = Some(parse_usize(
                    &parse_value(args, &mut index, "--first")?,
                    "--first",
                )?);
                options.frame_indices = None;
            }
            "--frames" => {
                options.frame_indices = Some(parse_frame_list(&parse_value(
                    args, &mut index, "--frames",
                )?)?);
                options.first = None;
            }
            "--append" => options.append = true,
            "--jobs" => {
                options.jobs = parse_usize(&parse_value(args, &mut index, "--jobs")?, "--jobs")?;
                resource_overrides.jobs = true;
            }
            "--scheduler" => {
                options.scheduler =
                    parse_run_scheduler(&parse_value(args, &mut index, "--scheduler")?)?
            }
            "--scheduler-mode" | "--scheduler-strategy" => {
                options.scheduler_mode =
                    parse_run_scheduler_mode(&parse_value(args, &mut index, "--scheduler-mode")?)?
            }
            "--scheduler-submit" => options.scheduler_submit = true,
            "--scheduler-collect" => options.scheduler_collect = true,
            "--scheduler-array-throttle" | "--array-throttle" => {
                options.scheduler_array_throttle = Some(parse_usize(
                    &parse_value(args, &mut index, "--scheduler-array-throttle")?,
                    "--scheduler-array-throttle",
                )?);
                resource_overrides.scheduler_array_throttle = true;
            }
            "--scheduler-queue" | "--scheduler-partition" => {
                options.scheduler_queue = Some(parse_value(args, &mut index, "--scheduler-queue")?)
            }
            "--scheduler-account" => {
                options.scheduler_account =
                    Some(parse_value(args, &mut index, "--scheduler-account")?)
            }
            "--scheduler-time" => {
                options.scheduler_time = Some(parse_value(args, &mut index, "--scheduler-time")?);
                resource_overrides.scheduler_time = true;
            }
            "--scheduler-mem" => {
                options.scheduler_mem = Some(parse_value(args, &mut index, "--scheduler-mem")?);
                resource_overrides.scheduler_mem = true;
            }
            "--scheduler-cpus-per-task" | "--cpus-per-task" => {
                options.scheduler_cpus_per_task = Some(parse_usize(
                    &parse_value(args, &mut index, "--scheduler-cpus-per-task")?,
                    "--scheduler-cpus-per-task",
                )?);
                resource_overrides.scheduler_cpus_per_task = true;
            }
            "--scheduler-nodes" => {
                options.scheduler_nodes = Some(parse_usize(
                    &parse_value(args, &mut index, "--scheduler-nodes")?,
                    "--scheduler-nodes",
                )?)
            }
            "--scheduler-prelude" => {
                options.scheduler_prelude = parse_value(args, &mut index, "--scheduler-prelude")?
            }
            "--scheduler-job-name" => {
                options.scheduler_job_name =
                    Some(parse_value(args, &mut index, "--scheduler-job-name")?)
            }
            "--scheduler-bin" => {
                options.scheduler_bin = Some(parse_value(args, &mut index, "--scheduler-bin")?)
            }
            "--resume" => options.resume = true,
            "--energy-regex" => {
                options.energy_regex = Some(parse_value(args, &mut index, "--energy-regex")?)
            }
            "--energy-unit" => {
                options.energy_unit =
                    parse_energy_unit(&parse_value(args, &mut index, "--energy-unit")?)?;
                options.energy_unit_explicit = true;
            }
            "-q" | "--quiet" => quiet = true,
            other => return Err(SayukiError::new(format!("unknown run option: {}", other))),
        }
        index += 1;
    }
    if let Some(config) = config.as_ref() {
        resource_overrides.apply(config, &mut options)?;
    }
    resolve_initial_input(
        config_path.as_deref(),
        InitialInputSection::Run,
        &mut options.input_path,
        input_overridden,
    )?;
    Ok((options, quiet))
}

pub(crate) fn cmd_run(args: &[String]) -> Result<()> {
    let (options, quiet) = parse_run_args(args).map_err(SayukiError::into_usage)?;
    if options.dry_run {
        // Dry-run must use the real batch planner instead of a lighter preview.
        // That exposes frame selection, scheduler-array scripts, backend command
        // rendering, and resource mapping without creating frame directories or
        // launching external chemistry programs.
        let plans = plan_batch(&options)?;
        print!("{}", plan_table(&plans));
        print!("{}", scheduler_plan_table(&options, &plans)?);
        println!("Dry run only; no frame directories were created and no commands were executed.");
        return Ok(());
    }
    let result = run_batch_detailed(&options)?;
    if !quiet {
        print_run_batch_result(&result, &options);
    }
    Ok(())
}
