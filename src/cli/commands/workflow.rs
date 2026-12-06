use crate::cli::commands::isostat::parse_isostat_output_arg;
use crate::cli::help::{print_workflow_help, print_workflow_help_all};
use crate::cli::input_resolver::{resolve_initial_input, InitialInputSection};
use crate::cli::output::{
    print_isostat_plan, print_isostat_summary, print_run_batch_lines, print_run_batch_result,
    print_sample_split_outputs, print_scheduler_collect_hint, run_isostat_stage,
};
use crate::cli::parse::{
    config_path_arg, load_config_arg, parse_backend, parse_energy_unit, parse_f64, parse_i32,
    parse_on_off, parse_topology_mode, parse_u64, parse_usize, parse_value, parse_workflow_source,
    split_energy_keys, RunResourceCliOverrides, SampleResourceCliOverrides, WorkflowSource,
};
use sayuki_core::{Result, SayukiError};
use sayuki_engine::isostat::{
    check_topology_reference, parse_atom_exclusion, parse_atom_selection, parse_dihedral_selection,
    parse_isostat_mode, IsostatOptions, IsostatOutputs, TopologyMode,
};
use sayuki_engine::run::{
    parse_frame_list, parse_run_scheduler, parse_run_scheduler_mode, plan_batch, plan_table,
    run_batch_detailed, scheduler_plan_table, RunBatchMode, RunOptions, RunScheduler,
};
use sayuki_engine::sample::{
    parse_crest_runtype, parse_sample_collect, parse_sample_engine, plan_sample, run_sample,
    sample_plan_table, SampleOptions,
};
use sayuki_engine::thermo::{
    parse_thermo_engine, parse_thermo_model, parse_thermo_standard_state_setting, run_thermo,
    ThermoOptions, ThermoStandardState,
};
use std::path::{Path, PathBuf};

pub(crate) struct WorkflowArgs {
    pub(crate) source: WorkflowSource,
    pub(crate) run_options: RunOptions,
    pub(crate) sample_options: SampleOptions,
    pub(crate) isostat_input: PathBuf,
    pub(crate) thermo_options: ThermoOptions,
    pub(crate) cluster_output: PathBuf,
    pub(crate) report_output: Option<PathBuf>,
    pub(crate) iso_options: IsostatOptions,
    pub(crate) iso_outputs: IsostatOutputs,
    pub(crate) dry_run: bool,
    pub(crate) quiet: bool,
}

pub(crate) fn parse_workflow_args(args: &[String]) -> Result<WorkflowArgs> {
    let mut source = WorkflowSource::Run;
    let mut run_options = RunOptions::default();
    let mut sample_options = SampleOptions::default();
    let mut isostat_input = PathBuf::from("isomers.xyz");
    let mut thermo_options = ThermoOptions::default();
    let mut cluster_output = PathBuf::from("cluster.xyz");
    let mut report_output = None;
    let mut iso_options = IsostatOptions::default();
    let mut iso_outputs = IsostatOutputs::default();
    let config_path = config_path_arg(args)?;
    // Workflow is the main config-first surface, but it intentionally accepts
    // many long CLI overrides because stage wrappers, smoke tests, and older
    // examples build on those flags. Load config first and then apply overrides
    // to the active source so `workflow --config ... --dry-run` remains the
    // canonical review path.
    let config = load_config_arg(args)?;
    if let Some(config) = config.as_ref() {
        config.apply_run_without_resources(&mut run_options)?;
        config.apply_sample_without_resources(&mut sample_options)?;
        config.apply_isostat(&mut iso_options)?;
        config.apply_isostat_outputs(&mut iso_outputs)?;
        config.apply_thermo(&mut thermo_options)?;
        if let Some(value) = config.workflow_source()? {
            source = parse_workflow_source(&value)?;
        }
        if let Some(value) = config.isostat_input()? {
            isostat_input = value;
        }
        if let Some(value) = config.isostat_output()? {
            cluster_output = value;
        }
        if let Some(value) = config.isostat_report_output()? {
            report_output = Some(value);
        }
        if let Some(value) = config.workflow_output()? {
            cluster_output = value;
        }
        if let Some(value) = config.workflow_report_output()? {
            report_output = Some(value);
        }
        if let Some(value) = config.workflow_isomers_output()? {
            if source == WorkflowSource::Isostat {
                isostat_input = value;
            } else if source == WorkflowSource::Thermo {
                thermo_options.output_path = value;
            } else {
                run_options.output_path = value;
            }
        }
        if let Some(value) = config.workflow_sample_output()? {
            sample_options.output_path = value;
        }
    }
    let mut quiet = false;
    let mut input_override = None;
    let mut workdir_override = None;
    let mut isomers_output_override = None;
    let mut sample_output_override = None;
    let mut dry_run_override = None;
    let mut isostat_dry_run = false;
    let mut resume_override = None;
    let mut charge_override = None;
    let mut uhf_override = None;
    let mut run_resource_overrides = RunResourceCliOverrides::default();
    let mut sample_resource_overrides = SampleResourceCliOverrides::default();
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_workflow_help();
                std::process::exit(0);
            }
            "--help-all" => {
                print_workflow_help_all();
                std::process::exit(0);
            }
            "--config" => {
                let _ = parse_value(args, &mut index, "--config")?;
            }
            "--source" => {
                source = parse_workflow_source(&parse_value(args, &mut index, "--source")?)?
            }
            "-i" | "--input" => {
                input_override = Some(PathBuf::from(parse_value(args, &mut index, "--input")?))
            }
            "-o" | "--output" => {
                cluster_output = PathBuf::from(parse_value(args, &mut index, "--output")?)
            }
            "--report" | "--report-output" => {
                report_output = Some(PathBuf::from(parse_value(args, &mut index, "--report")?))
            }
            "--isomers-output" => {
                isomers_output_override = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--isomers-output",
                )?))
            }
            "--sample-output" => {
                sample_output_override = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--sample-output",
                )?))
            }
            "--thermo-engine" | "--thermo-program" => {
                thermo_options.engine =
                    parse_thermo_engine(&parse_value(args, &mut index, "--thermo-engine")?)?
            }
            "--thermo-model" | "--model" | "--low-freq-model" => {
                thermo_options.model =
                    parse_thermo_model(&parse_value(args, &mut index, "--thermo-model")?)?
            }
            "--standard-state" | "--thermo-standard-state" => {
                let (standard_state, concentration) = parse_thermo_standard_state_setting(
                    &parse_value(args, &mut index, "--standard-state")?,
                )?;
                thermo_options.standard_state = standard_state;
                if let Some(concentration) = concentration {
                    thermo_options.concentration_molar = concentration;
                }
            }
            "--concentration" | "--concentration-molar" | "--standard-concentration" => {
                thermo_options.concentration_molar = parse_f64(
                    &parse_value(args, &mut index, "--concentration")?,
                    "--concentration",
                )?;
                thermo_options.standard_state = ThermoStandardState::Molar;
            }
            "--thermo-output" | "--free-energy-output" => {
                thermo_options.output_path =
                    PathBuf::from(parse_value(args, &mut index, "--thermo-output")?)
            }
            "--log-pattern" => {
                thermo_options.log_pattern = Some(parse_value(args, &mut index, "--log-pattern")?)
            }
            "--dry-run" => dry_run_override = Some(true),
            "--command" => {
                run_options.command_template = parse_value(args, &mut index, "--command")?
            }
            "--backend" => {
                run_options.backend = parse_backend(&parse_value(args, &mut index, "--backend")?)?
            }
            "--xtb-bin" => run_options.xtb_bin = parse_value(args, &mut index, "--xtb-bin")?,
            "--xtb-method" => {
                run_options.xtb_method = Some(parse_value(args, &mut index, "--xtb-method")?)
            }
            "--xtb-gfn" => run_options.xtb_gfn = Some(parse_value(args, &mut index, "--xtb-gfn")?),
            "--xtb-opt-level" | "--xtb-opt" => {
                run_options.xtb_opt_level = Some(parse_value(args, &mut index, "--xtb-opt-level")?)
            }
            "--xtb-acc" => run_options.xtb_acc = Some(parse_value(args, &mut index, "--xtb-acc")?),
            "--xtb-etemp" => {
                run_options.xtb_etemp = Some(parse_value(args, &mut index, "--xtb-etemp")?)
            }
            "--xtb-cycles" => {
                run_options.xtb_cycles = Some(parse_usize(
                    &parse_value(args, &mut index, "--xtb-cycles")?,
                    "--xtb-cycles",
                )?)
            }
            "--xtb-parallel" => {
                run_options.xtb_parallel = Some(parse_usize(
                    &parse_value(args, &mut index, "--xtb-parallel")?,
                    "--xtb-parallel",
                )?);
                run_resource_overrides.xtb_parallel = true;
            }
            "--xtb-solvent" => {
                run_options.xtb_solvent = Some(parse_value(args, &mut index, "--xtb-solvent")?)
            }
            "--xtb-solvent-model" => {
                run_options.xtb_solvent_model =
                    Some(parse_value(args, &mut index, "--xtb-solvent-model")?)
            }
            "--xtb-solvent-reference" => {
                run_options.xtb_solvent_reference =
                    Some(parse_value(args, &mut index, "--xtb-solvent-reference")?)
            }
            "--xtb-input" => {
                run_options.xtb_input =
                    Some(PathBuf::from(parse_value(args, &mut index, "--xtb-input")?))
            }
            "--xtb-namespace" => {
                run_options.xtb_namespace = Some(parse_value(args, &mut index, "--xtb-namespace")?)
            }
            "--xtb-strict" => run_options.xtb_strict = true,
            "--xtb-copy-input" => run_options.xtb_copy_input = true,
            "--xtb-no-restart" => run_options.xtb_no_restart = true,
            "--xtb-args" => run_options.xtb_args = parse_value(args, &mut index, "--xtb-args")?,
            "--orca-bin" => run_options.orca_bin = parse_value(args, &mut index, "--orca-bin")?,
            "--orca-keywords" | "--orca-simple-input" => {
                run_options.orca_keywords = parse_value(args, &mut index, "--orca-keywords")?
            }
            "--orca-blocks" => {
                run_options.orca_blocks = parse_value(args, &mut index, "--orca-blocks")?
            }
            "--orca-pal" => {
                run_options.orca_pal = Some(parse_usize(
                    &parse_value(args, &mut index, "--orca-pal")?,
                    "--orca-pal",
                )?);
                run_resource_overrides.orca_pal = true;
            }
            "--orca-input-name" | "--orca-input-file" => {
                run_options.orca_input = parse_value(args, &mut index, "--orca-input-name")?
            }
            "--gaussian-bin" => {
                run_options.gaussian_bin = parse_value(args, &mut index, "--gaussian-bin")?
            }
            "--gaussian-route" | "--gaussian-keywords" => {
                run_options.gaussian_route = parse_value(args, &mut index, "--gaussian-route")?
            }
            "--gaussian-input-name" | "--gaussian-input-file" => {
                run_options.gaussian_input = parse_value(args, &mut index, "--gaussian-input-name")?
            }
            "--gaussian-title" => {
                run_options.gaussian_title = parse_value(args, &mut index, "--gaussian-title")?
            }
            "--gaussian-link0" => {
                run_options.gaussian_link0 = parse_value(args, &mut index, "--gaussian-link0")?
            }
            "--gaussian-extra-section" | "--gaussian-extra-sections" => {
                run_options.gaussian_extra_sections =
                    parse_value(args, &mut index, "--gaussian-extra-section")?
            }
            "--gaussian-mem" => {
                run_options.gaussian_mem = Some(parse_value(args, &mut index, "--gaussian-mem")?)
            }
            "--gaussian-nprocshared" | "--gaussian-nproc" | "--gaussian-parallel" => {
                run_options.gaussian_nprocshared = Some(parse_usize(
                    &parse_value(args, &mut index, "--gaussian-nprocshared")?,
                    "--gaussian-nprocshared",
                )?);
                run_resource_overrides.gaussian_nprocshared = true;
            }
            "--gaussian-chk" => {
                run_options.gaussian_chk = Some(parse_value(args, &mut index, "--gaussian-chk")?)
            }
            "--gaussian-no-chk" => run_options.gaussian_chk = None,
            "--mopac-bin" => run_options.mopac_bin = parse_value(args, &mut index, "--mopac-bin")?,
            "--mopac-keywords" => {
                run_options.mopac_keywords = parse_value(args, &mut index, "--mopac-keywords")?
            }
            "--mopac-input-name" | "--mopac-input-file" => {
                run_options.mopac_input = parse_value(args, &mut index, "--mopac-input-name")?
            }
            "--mopac-title" => {
                run_options.mopac_title = parse_value(args, &mut index, "--mopac-title")?
            }
            "--mopac-extra-lines" | "--mopac-extra-section" => {
                run_options.mopac_extra_lines =
                    parse_value(args, &mut index, "--mopac-extra-lines")?
            }
            "--ase-python" | "--ase-python-bin" => {
                let value = parse_value(args, &mut index, "--ase-python")?;
                run_options.ase_python = value.clone();
                sample_options.ase_python = value;
            }
            "--ase-script" | "--ase-runner" | "--ase-bridge" => {
                let value = PathBuf::from(parse_value(args, &mut index, "--ase-script")?);
                run_options.ase_script = Some(value.clone());
                sample_options.ase_script = Some(value);
            }
            "--ase-result" | "--ase-result-xyz" => {
                run_options.ase_result = parse_value(args, &mut index, "--ase-result")?
            }
            "--ase-output" | "--ase-sample-output" | "--ase-sampled-output" => {
                sample_options.ase_sample_output = parse_value(args, &mut index, "--ase-output")?
            }
            "--ase-args" => sample_options.ase_args = parse_value(args, &mut index, "--ase-args")?,
            "--ase-temperature" | "--ase-temperature-k" => {
                sample_options.ase_temperature_kelvin = Some(parse_f64(
                    &parse_value(args, &mut index, "--ase-temperature")?,
                    "--ase-temperature",
                )?)
            }
            "--ase-timestep" | "--ase-timestep-fs" => {
                sample_options.ase_timestep_fs = Some(parse_f64(
                    &parse_value(args, &mut index, "--ase-timestep")?,
                    "--ase-timestep",
                )?)
            }
            "--ase-friction" => {
                sample_options.ase_friction = Some(parse_f64(
                    &parse_value(args, &mut index, "--ase-friction")?,
                    "--ase-friction",
                )?)
            }
            "--ase-model" => {
                sample_options.ase_model = Some(parse_value(args, &mut index, "--ase-model")?)
            }
            "--ase-seed" => {
                sample_options.ase_seed = Some(parse_u64(
                    &parse_value(args, &mut index, "--ase-seed")?,
                    "--ase-seed",
                )?)
            }
            "--ase-device" => {
                sample_options.ase_device = Some(parse_value(args, &mut index, "--ase-device")?)
            }
            "--ase-energy-regex" => {
                run_options.ase_energy_regex =
                    Some(parse_value(args, &mut index, "--ase-energy-regex")?)
            }
            "--ase-energy-unit" => {
                run_options.ase_energy_unit = Some(parse_energy_unit(&parse_value(
                    args,
                    &mut index,
                    "--ase-energy-unit",
                )?)?);
            }
            "--maple-bin" => run_options.maple_bin = parse_value(args, &mut index, "--maple-bin")?,
            "--maple-setup" => {
                run_options.maple_setup = parse_value(args, &mut index, "--maple-setup")?
            }
            "--maple-input-name" | "--maple-input-file" => {
                run_options.maple_input = parse_value(args, &mut index, "--maple-input-name")?
            }
            "--maple-model" => {
                run_options.maple_model = parse_value(args, &mut index, "--maple-model")?
            }
            "--maple-task" => {
                run_options.maple_task = parse_value(args, &mut index, "--maple-task")?
            }
            "--maple-device" => {
                run_options.maple_device = Some(parse_value(args, &mut index, "--maple-device")?)
            }
            "--maple-opt-method" | "--maple-method" => {
                run_options.maple_opt_method =
                    Some(parse_value(args, &mut index, "--maple-opt-method")?)
            }
            "--maple-opt-level" | "--maple-level" => {
                run_options.maple_opt_level =
                    Some(parse_value(args, &mut index, "--maple-opt-level")?)
            }
            "--maple-opt-max-iter" | "--maple-max-iter" | "--maple-cycles" => {
                run_options.maple_opt_max_iter = Some(parse_usize(
                    &parse_value(args, &mut index, "--maple-opt-max-iter")?,
                    "--maple-opt-max-iter",
                )?)
            }
            "--maple-args" => {
                run_options.maple_args = parse_value(args, &mut index, "--maple-args")?
            }
            "--obabel-bin" | "--openbabel-bin" => {
                run_options.openbabel_bin = parse_value(args, &mut index, "--obabel-bin")?
            }
            "--obabel-gen3d" | "--openbabel-gen3d" => run_options.openbabel_gen3d = true,
            "--obabel-add-hydrogens" | "--openbabel-add-hydrogens" => {
                run_options.openbabel_add_hydrogens = true
            }
            "--obabel-delete-hydrogens" | "--openbabel-delete-hydrogens" => {
                run_options.openbabel_delete_hydrogens = true
            }
            "--obabel-minimize" | "--openbabel-minimize" => run_options.openbabel_minimize = true,
            "--obabel-ff" | "--obabel-forcefield" | "--openbabel-ff" => {
                run_options.openbabel_forcefield =
                    Some(parse_value(args, &mut index, "--obabel-ff")?)
            }
            "--obabel-steps" | "--openbabel-steps" => {
                run_options.openbabel_steps = Some(parse_usize(
                    &parse_value(args, &mut index, "--obabel-steps")?,
                    "--obabel-steps",
                )?)
            }
            "--obabel-crit" | "--openbabel-crit" => {
                run_options.openbabel_crit = Some(parse_value(args, &mut index, "--obabel-crit")?)
            }
            "--obabel-sd" | "--openbabel-sd" => run_options.openbabel_sd = true,
            "--obabel-newton" | "--openbabel-newton" => run_options.openbabel_newton = true,
            "--obabel-log" | "--openbabel-log" => run_options.openbabel_log = true,
            "--obabel-args" | "--openbabel-args" => {
                run_options.openbabel_args = parse_value(args, &mut index, "--obabel-args")?
            }
            "--charge" => {
                charge_override = Some(parse_i32(
                    &parse_value(args, &mut index, "--charge")?,
                    "--charge",
                )?)
            }
            "--multiplicity" | "--mult" => {
                run_options.multiplicity = Some(parse_i32(
                    &parse_value(args, &mut index, "--multiplicity")?,
                    "--multiplicity",
                )?)
            }
            "--uhf" => {
                uhf_override = Some(parse_i32(
                    &parse_value(args, &mut index, "--uhf")?,
                    "--uhf",
                )?)
            }
            "--result-xyz" => {
                run_options.result_xyz = parse_value(args, &mut index, "--result-xyz")?
            }
            "--workdir" => {
                workdir_override = Some(PathBuf::from(parse_value(args, &mut index, "--workdir")?))
            }
            "--first" => {
                run_options.first = Some(parse_usize(
                    &parse_value(args, &mut index, "--first")?,
                    "--first",
                )?);
                run_options.frame_indices = None;
            }
            "--frames" => {
                run_options.frame_indices = Some(parse_frame_list(&parse_value(
                    args, &mut index, "--frames",
                )?)?);
                run_options.first = None;
            }
            "--append" => run_options.append = true,
            "--jobs" => {
                run_options.jobs =
                    parse_usize(&parse_value(args, &mut index, "--jobs")?, "--jobs")?;
                run_resource_overrides.jobs = true;
            }
            "--scheduler" => {
                run_options.scheduler =
                    parse_run_scheduler(&parse_value(args, &mut index, "--scheduler")?)?
            }
            "--scheduler-mode" | "--scheduler-strategy" => {
                run_options.scheduler_mode =
                    parse_run_scheduler_mode(&parse_value(args, &mut index, "--scheduler-mode")?)?
            }
            "--scheduler-submit" => run_options.scheduler_submit = true,
            // A sample source has no frames to gather: its job wrote the
            // sampler output already, so collect only reads that output back.
            "--scheduler-collect" => {
                run_options.scheduler_collect = true;
                sample_options.collect_only = true;
            }
            "--allow-failed" => run_options.scheduler_allow_failed = true,
            "--scheduler-array-throttle" | "--array-throttle" => {
                run_options.scheduler_array_throttle = Some(parse_usize(
                    &parse_value(args, &mut index, "--scheduler-array-throttle")?,
                    "--scheduler-array-throttle",
                )?);
                run_resource_overrides.scheduler_array_throttle = true;
            }
            "--scheduler-queue" | "--scheduler-partition" => {
                run_options.scheduler_queue =
                    Some(parse_value(args, &mut index, "--scheduler-queue")?)
            }
            "--scheduler-account" => {
                run_options.scheduler_account =
                    Some(parse_value(args, &mut index, "--scheduler-account")?)
            }
            "--scheduler-time" => {
                run_options.scheduler_time =
                    Some(parse_value(args, &mut index, "--scheduler-time")?);
                run_resource_overrides.scheduler_time = true;
            }
            "--scheduler-mem" => {
                run_options.scheduler_mem = Some(parse_value(args, &mut index, "--scheduler-mem")?);
                run_resource_overrides.scheduler_mem = true;
            }
            "--scheduler-cpus-per-task" | "--cpus-per-task" => {
                run_options.scheduler_cpus_per_task = Some(parse_usize(
                    &parse_value(args, &mut index, "--scheduler-cpus-per-task")?,
                    "--scheduler-cpus-per-task",
                )?);
                run_resource_overrides.scheduler_cpus_per_task = true;
            }
            "--scheduler-nodes" => {
                run_options.scheduler_nodes = Some(parse_usize(
                    &parse_value(args, &mut index, "--scheduler-nodes")?,
                    "--scheduler-nodes",
                )?)
            }
            "--scheduler-prelude" => {
                run_options.scheduler_prelude =
                    parse_value(args, &mut index, "--scheduler-prelude")?
            }
            "--scheduler-job-name" => {
                run_options.scheduler_job_name =
                    Some(parse_value(args, &mut index, "--scheduler-job-name")?)
            }
            "--scheduler-bin" => {
                run_options.scheduler_bin = Some(parse_value(args, &mut index, "--scheduler-bin")?)
            }
            "--resume" => resume_override = Some(true),
            "--energy-regex" => {
                run_options.energy_regex = Some(parse_value(args, &mut index, "--energy-regex")?)
            }
            "--energy-unit" => {
                run_options.energy_unit =
                    parse_energy_unit(&parse_value(args, &mut index, "--energy-unit")?)?;
                run_options.energy_unit_explicit = true;
            }
            "--engine" => {
                sample_options.engine =
                    parse_sample_engine(&parse_value(args, &mut index, "--engine")?)?
            }
            "--sample-stride" | "--trajectory-stride" | "--stride" => {
                sample_options.sample_stride = parse_usize(
                    &parse_value(args, &mut index, "--sample-stride")?,
                    "--sample-stride",
                )?
            }
            "--crest-bin" => {
                sample_options.crest_bin = parse_value(args, &mut index, "--crest-bin")?
            }
            "--crest-input" => {
                sample_options.crest_input = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--crest-input",
                )?))
            }
            "--crest-cinp" => {
                sample_options.crest_cinp = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--crest-cinp",
                )?))
            }
            "--crest-fix-atoms" => {
                sample_options.crest_fix_atoms =
                    Some(parse_value(args, &mut index, "--crest-fix-atoms")?)
            }
            "--crest-constrain-atoms" => {
                sample_options.crest_constrain_atoms =
                    Some(parse_value(args, &mut index, "--crest-constrain-atoms")?)
            }
            "--crest-force-constant" | "--crest-constraint-force-constant" => {
                sample_options.crest_constraint_force_constant = Some(parse_f64(
                    &parse_value(args, &mut index, "--crest-force-constant")?,
                    "--crest-force-constant",
                )?)
            }
            "--crest-wall" | "--crest-wall-sphere" => {
                sample_options.crest_wall = Some(parse_value(args, &mut index, "--crest-wall")?)
            }
            "--crest-wall-atoms" => {
                sample_options.crest_wall_atoms =
                    Some(parse_value(args, &mut index, "--crest-wall-atoms")?)
            }
            "--crest-wall-potential" => {
                sample_options.crest_wall_potential =
                    parse_value(args, &mut index, "--crest-wall-potential")?
            }
            "--crest-cma" => sample_options.crest_cma = true,
            "--crest-runtype" => {
                sample_options.crest_runtype = Some(parse_crest_runtype(&parse_value(
                    args,
                    &mut index,
                    "--crest-runtype",
                )?)?)
            }
            "--crest-mtd-routes" | "--crest-routes" => {
                sample_options.crest_mtd_routes = Some(parse_usize(
                    &parse_value(args, &mut index, "--crest-mtd-routes")?,
                    "--crest-mtd-routes",
                )?)
            }
            "--crest-threads-per-route" | "--crest-cores-per-route" | "--crest-cpus-per-route" => {
                sample_options.crest_threads_per_route = Some(parse_usize(
                    &parse_value(args, &mut index, "--crest-threads-per-route")?,
                    "--crest-threads-per-route",
                )?)
            }
            "--crest-args" => {
                sample_options.crest_args = parse_value(args, &mut index, "--crest-args")?
            }
            "--threads" => {
                sample_options.threads = Some(parse_usize(
                    &parse_value(args, &mut index, "--threads")?,
                    "--threads",
                )?);
                sample_resource_overrides.threads = true;
            }
            "--collect" => {
                sample_options.collect =
                    parse_sample_collect(&parse_value(args, &mut index, "--collect")?)?
            }
            "--conformers-output" => {
                sample_options.conformers_output_path = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--conformers-output",
                )?))
            }
            "--rotamers-output" => {
                sample_options.rotamers_output_path = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--rotamers-output",
                )?))
            }
            "--keepdir" => sample_options.keepdir = true,
            "--mode" => {
                iso_options.mode = parse_isostat_mode(&parse_value(args, &mut index, "--mode")?)?
            }
            "--geom-thresh" => {
                iso_options.geom_threshold = parse_f64(
                    &parse_value(args, &mut index, "--geom-thresh")?,
                    "--geom-thresh",
                )?
            }
            "--energy-thresh" => {
                iso_options.energy_threshold_kcal = Some(parse_f64(
                    &parse_value(args, &mut index, "--energy-thresh")?,
                    "--energy-thresh",
                )?)
            }
            "--energy-window" | "--ewin" => {
                iso_options.energy_window_kcal = Some(parse_f64(
                    &parse_value(args, &mut index, "--energy-window")?,
                    "--energy-window",
                )?)
            }
            "--rmsd-thresh" | "--rmsd-threshold" | "--rmsd" => {
                iso_options.rmsd_threshold_angstrom = Some(parse_f64(
                    &parse_value(args, &mut index, "--rmsd-thresh")?,
                    "--rmsd-thresh",
                )?)
            }
            "--subrmsd-atoms" | "--subrmsd" => {
                iso_options.subrmsd_atoms = Some(parse_atom_selection(&parse_value(
                    args,
                    &mut index,
                    "--subrmsd-atoms",
                )?)?)
            }
            "--pca" | "--cluster-analysis" => iso_options.pca = true,
            "--pca-components" | "--pccap" | "--pc-cap" => {
                iso_options.pca_components = parse_usize(
                    &parse_value(args, &mut index, "--pca-components")?,
                    "--pca-components",
                )?
            }
            "--pca-exclude-atoms" | "--pcaex" | "--pca-exclude" => {
                iso_options.pca_exclude_atoms = Some(parse_atom_exclusion(&parse_value(
                    args,
                    &mut index,
                    "--pca-exclude-atoms",
                )?)?)
            }
            "--dihedral-pca" | "--dihedral-pca-dihedrals" | "--dihedrals" => {
                iso_options.dihedral_pca = Some(parse_dihedral_selection(&parse_value(
                    args,
                    &mut index,
                    "--dihedral-pca",
                )?)?)
            }
            "--kmeans" | "--k-means" | "--dihedral-kmeans" | "--dihedral-k-means" => {
                iso_options.dihedral_kmeans = Some(parse_usize(
                    &parse_value(args, &mut index, "--kmeans")?,
                    "--kmeans",
                )?)
            }
            "--rot-thresh" | "--rot-threshold" | "--bthr" => {
                iso_options.rotational_threshold = Some(parse_f64(
                    &parse_value(args, &mut index, "--rot-thresh")?,
                    "--rot-thresh",
                )?)
            }
            "--boltzmann-thresh" | "--boltzmann-threshold" | "--min-weight" => {
                iso_options.boltzmann_threshold = Some(parse_f64(
                    &parse_value(args, &mut index, "--boltzmann-thresh")?,
                    "--boltzmann-thresh",
                )?)
            }
            "--cumulative-population" | "--cum-pop" => {
                iso_options.cumulative_population = Some(parse_f64(
                    &parse_value(args, &mut index, "--cumulative-population")?,
                    "--cumulative-population",
                )?)
            }
            "--mirror-degeneracy" => {
                iso_options.mirror_degeneracy = parse_on_off(
                    &parse_value(args, &mut index, "--mirror-degeneracy")?,
                    "--mirror-degeneracy",
                )?
            }
            "--topology-check" | "--topology" => {
                iso_options.topology_mode =
                    parse_topology_mode(&parse_value(args, &mut index, "--topology-check")?)?
            }
            "--topology-scale" | "--bond-scale" => {
                iso_options.topology_scale = parse_f64(
                    &parse_value(args, &mut index, "--topology-scale")?,
                    "--topology-scale",
                )?
            }
            "--topology-reference" | "--reference" | "--origin" => {
                iso_options.topology_reference_path = Some(PathBuf::from(parse_value(
                    args,
                    &mut index,
                    "--topology-reference",
                )?));
                if iso_options.topology_mode == TopologyMode::Off {
                    iso_options.topology_mode = TopologyMode::Filter;
                }
            }
            "-T" | "--temperature" => {
                let value = parse_f64(&parse_value(args, &mut index, "-T")?, "-T")?;
                iso_options.temperature = Some(value);
                thermo_options.temperature = value;
            }
            "--pressure" => {
                thermo_options.pressure_atm =
                    parse_f64(&parse_value(args, &mut index, "--pressure")?, "--pressure")?
            }
            "--freq-scale" | "--frequency-scale" => {
                let scale = parse_f64(
                    &parse_value(args, &mut index, "--freq-scale")?,
                    "--freq-scale",
                )?;
                thermo_options.set_frequency_scale(scale);
            }
            "--zpe-scale" | "--sclZPE" | "--scl-zpe" => {
                thermo_options.zpe_scale = parse_f64(
                    &parse_value(args, &mut index, "--zpe-scale")?,
                    "--zpe-scale",
                )?
            }
            "--heat-scale" | "--sclheat" | "--scl-heat" => {
                thermo_options.heat_scale = parse_f64(
                    &parse_value(args, &mut index, "--heat-scale")?,
                    "--heat-scale",
                )?
            }
            "--entropy-scale" | "--sclS" | "--scl-s" => {
                thermo_options.entropy_scale = parse_f64(
                    &parse_value(args, &mut index, "--entropy-scale")?,
                    "--entropy-scale",
                )?
            }
            "--cv-scale" | "--sclCV" | "--scl-cv" => {
                thermo_options.cv_scale =
                    parse_f64(&parse_value(args, &mut index, "--cv-scale")?, "--cv-scale")?
            }
            "--freq-floor" | "--frequency-floor" | "--low-freq" => {
                thermo_options.frequency_floor_cm = parse_f64(
                    &parse_value(args, &mut index, "--freq-floor")?,
                    "--freq-floor",
                )?
            }
            "--qrrho-cutoff" | "--qrrho-threshold" | "--interp-cutoff" => {
                thermo_options.qrrho_cutoff_cm = parse_f64(
                    &parse_value(args, &mut index, "--qrrho-cutoff")?,
                    "--qrrho-cutoff",
                )?
            }
            "--qrrho-alpha" | "--qrrho-exponent" => {
                thermo_options.qrrho_alpha = parse_f64(
                    &parse_value(args, &mut index, "--qrrho-alpha")?,
                    "--qrrho-alpha",
                )?
            }
            "--symmetry" | "--symmetry-number" => {
                thermo_options.symmetry_number = Some(parse_usize(
                    &parse_value(args, &mut index, "--symmetry")?,
                    "--symmetry",
                )?)
            }
            "--top" => {
                iso_options.top = Some(parse_usize(
                    &parse_value(args, &mut index, "--top")?,
                    "--top",
                )?)
            }
            "--energy-key" => {
                let keys = split_energy_keys(&parse_value(args, &mut index, "--energy-key")?);
                if !keys.is_empty() {
                    iso_options.energy_keys = Some(keys);
                }
            }
            "-q" | "--quiet" => quiet = true,
            other => {
                if !parse_isostat_output_arg(args, &mut index, &mut iso_outputs)? {
                    return Err(SayukiError::new(format!(
                        "unknown workflow option: {}",
                        other
                    )));
                }
            }
        }
        index += 1;
    }

    if let Some(config) = config.as_ref() {
        run_resource_overrides.apply(config, &mut run_options)?;
        sample_resource_overrides.apply(config, &mut sample_options)?;
    }

    if let Some(path) = isomers_output_override.clone() {
        run_options.output_path = path.clone();
        if source == WorkflowSource::Sample && sample_output_override.is_none() {
            sample_options.output_path = path;
        } else if source == WorkflowSource::Isostat {
            isostat_input = path;
        } else if source == WorkflowSource::Thermo {
            thermo_options.output_path = path;
        }
    }
    if let Some(path) = sample_output_override {
        sample_options.output_path = path;
    }
    let input_was_overridden = input_override.is_some();
    if let Some(path) = input_override {
        match source {
            WorkflowSource::Run => run_options.input_path = path,
            WorkflowSource::Sample => sample_options.input_path = path,
            WorkflowSource::Isostat => isostat_input = path,
            WorkflowSource::Thermo => thermo_options.input_path = path,
        }
    }
    if let Some(path) = workdir_override {
        match source {
            WorkflowSource::Run => run_options.work_root = Some(path),
            WorkflowSource::Sample => sample_options.work_root = Some(path),
            WorkflowSource::Isostat => {}
            WorkflowSource::Thermo => thermo_options.work_root = path,
        }
    }
    if let Some(value) = dry_run_override {
        match source {
            WorkflowSource::Run => run_options.dry_run = value,
            WorkflowSource::Sample => sample_options.dry_run = value,
            WorkflowSource::Isostat => isostat_dry_run = value,
            WorkflowSource::Thermo => thermo_options.dry_run = value,
        }
    }
    if let Some(value) = resume_override {
        match source {
            WorkflowSource::Run => run_options.resume = value,
            WorkflowSource::Sample => sample_options.resume = value,
            WorkflowSource::Isostat => {}
            WorkflowSource::Thermo => {}
        }
    }
    if let Some(value) = charge_override {
        match source {
            WorkflowSource::Run => run_options.charge = Some(value),
            WorkflowSource::Sample => sample_options.charge = Some(value),
            WorkflowSource::Isostat => {}
            WorkflowSource::Thermo => {}
        }
    }
    if let Some(value) = uhf_override {
        match source {
            WorkflowSource::Run => run_options.uhf = Some(value),
            WorkflowSource::Sample => sample_options.uhf = Some(value),
            WorkflowSource::Isostat => {}
            WorkflowSource::Thermo => {}
        }
    }
    let dry_run = match source {
        WorkflowSource::Run => run_options.dry_run,
        WorkflowSource::Sample => sample_options.dry_run,
        WorkflowSource::Isostat => isostat_dry_run,
        WorkflowSource::Thermo => thermo_options.dry_run,
    };
    match source {
        WorkflowSource::Run => resolve_initial_input(
            config_path.as_deref(),
            InitialInputSection::Run,
            &mut run_options.input_path,
            input_was_overridden,
        )?,
        WorkflowSource::Sample => resolve_initial_input(
            config_path.as_deref(),
            InitialInputSection::Sample,
            &mut sample_options.input_path,
            input_was_overridden,
        )?,
        WorkflowSource::Isostat | WorkflowSource::Thermo => {}
    }

    Ok(WorkflowArgs {
        source,
        run_options,
        sample_options,
        isostat_input,
        thermo_options,
        cluster_output,
        report_output,
        iso_options,
        iso_outputs,
        dry_run,
        quiet,
    })
}

fn check_isostat_outputs(workflow: &WorkflowArgs, input: &Path) -> Result<()> {
    workflow.iso_outputs.preflight(
        input,
        &workflow.cluster_output,
        workflow.report_output.as_deref(),
        &workflow.iso_options,
    )
}

// Who started a workflow. The `workflow` command, and `go` or `plan` in a
// single-task directory, keep naming workflow's own long flags in hints and
// errors: those flags are the only way to collect such a task, and scripts built
// on `workflow` read that text. A project stage names `submit`, `status` and
// `collect` instead, the commands its users are taught; the long flags would
// send them down to a layer they never needed to learn.
#[derive(Clone, Copy)]
pub(crate) enum WorkflowCaller<'a> {
    Command,
    Stage(&'a str),
}

// Workflow is the config-first orchestration command. It deliberately composes
// the public run/sample/thermo/isostat planners and executors instead of owning
// backend chemistry or file-format logic itself. That keeps the standalone
// commands and workflow dry-runs reviewing the same planned operations.
pub(crate) fn cmd_workflow(args: &[String]) -> Result<()> {
    run_workflow(args, WorkflowCaller::Command)
}

pub(crate) fn run_workflow(args: &[String], caller: WorkflowCaller) -> Result<()> {
    let workflow = parse_workflow_args(args)?;
    match workflow.source {
        WorkflowSource::Run => {
            if workflow.run_options.dry_run {
                let plans = plan_batch(&workflow.run_options)?;
                print!("{}", plan_table(&plans));
                print!("{}", scheduler_plan_table(&workflow.run_options, &plans)?);
                print_isostat_plan(
                    &workflow.run_options.output_path,
                    &workflow.cluster_output,
                    workflow.report_output.as_deref(),
                    &workflow.iso_options,
                    &workflow.iso_outputs,
                )?;
                println!(
                    "Dry run only; no frame directories were created and no commands were executed."
                );
                return Ok(());
            }
            // Slurm/PBS workflows are asynchronous. Once jobs are prepared or
            // submitted, the user must collect completed frame directories
            // before final isostat can run; otherwise workflow would sort an
            // incomplete or non-existent `isomers.xyz`.
            if workflow.run_options.scheduler != RunScheduler::Local
                && !workflow.run_options.scheduler_submit
                && !workflow.run_options.scheduler_collect
            {
                return Err(SayukiError::new(match caller {
                    WorkflowCaller::Command => "workflow with slurm/pbs scheduler cannot continue to isostat until jobs are collected; run scheduler submit first, then rerun workflow with --scheduler-collect".to_string(),
                    WorkflowCaller::Stage(stage) => format!(
                        "stage {stage} runs its frames as {} jobs, so 'go' cannot run it here; submit them with 'sayukiclus submit {stage}', then run 'sayukiclus collect {stage}' once they finish",
                        workflow.run_options.scheduler.as_str()
                    ),
                }));
            }
            // Isostat runs after the frame jobs, so a bad reference must stop the
            // stage here instead of after the jobs have spent their queue time.
            // Collect is exempt: those jobs are already finished, and collecting
            // them must not be blocked on a reference the user can still fix.
            if !workflow.run_options.scheduler_collect {
                check_topology_reference(&workflow.iso_options)?;
                check_isostat_outputs(&workflow, &workflow.run_options.output_path)?;
            }
            let run_result = run_batch_detailed(&workflow.run_options)?;
            if matches!(
                run_result.mode,
                RunBatchMode::SchedulerPrepared | RunBatchMode::SchedulerSubmitted
            ) {
                if !workflow.quiet {
                    print_run_batch_lines(&run_result, &workflow.run_options);
                    match caller {
                        WorkflowCaller::Command => {
                            print_scheduler_collect_hint(&run_result, &workflow.run_options);
                            println!(
                                "Collect with --scheduler-collect after scheduler jobs finish."
                            );
                        }
                        WorkflowCaller::Stage(stage) => {
                            if run_result.mode == RunBatchMode::SchedulerSubmitted {
                                println!("Check it with: sayukiclus status");
                                println!(
                                    "Once the jobs finish, collect them with: sayukiclus collect {}",
                                    stage
                                );
                            } else {
                                println!("Submit them with: sayukiclus submit {}", stage);
                            }
                        }
                    }
                }
                return Ok(());
            }
            let run = run_isostat_stage(
                &workflow.run_options.output_path,
                &workflow.cluster_output,
                &workflow.report_output,
                &workflow.iso_options,
                &workflow.iso_outputs,
                workflow.quiet,
            )?;
            if !workflow.quiet {
                print_run_batch_result(&run_result, &workflow.run_options);
                print_isostat_summary(&run, &workflow.cluster_output);
            }
        }
        WorkflowSource::Sample => {
            if workflow.sample_options.dry_run {
                let plan = plan_sample(&workflow.sample_options)?;
                print!("{}", sample_plan_table(&plan));
                println!("Workflow source: {}", workflow.source.as_str());
                print_isostat_plan(
                    &workflow.sample_options.output_path,
                    &workflow.cluster_output,
                    workflow.report_output.as_deref(),
                    &workflow.iso_options,
                    &workflow.iso_outputs,
                )?;
                println!(
                    "Dry run only; no sample directory was created and no command was executed."
                );
                return Ok(());
            }
            check_isostat_outputs(&workflow, &workflow.sample_options.output_path)?;
            let sample = run_sample(&workflow.sample_options)?;
            let run = run_isostat_stage(
                &workflow.sample_options.output_path,
                &workflow.cluster_output,
                &workflow.report_output,
                &workflow.iso_options,
                &workflow.iso_outputs,
                workflow.quiet,
            )?;
            if !workflow.quiet {
                println!("Workflow source: {}", workflow.source.as_str());
                println!("Sampled {} frame(s)", sample.frame_count);
                if sample.reused {
                    println!(
                        "Reused existing CREST output in {}",
                        sample.workdir.display()
                    );
                }
                println!("Workdir {}", sample.workdir.display());
                println!("Wrote {}", sample.output_path.display());
                print_sample_split_outputs(&sample.split_outputs);
                print_isostat_summary(&run, &workflow.cluster_output);
            }
        }
        WorkflowSource::Isostat => {
            if workflow.dry_run {
                println!("Workflow source: {}", workflow.source.as_str());
                print_isostat_plan(
                    &workflow.isostat_input,
                    &workflow.cluster_output,
                    workflow.report_output.as_deref(),
                    &workflow.iso_options,
                    &workflow.iso_outputs,
                )?;
                println!("Dry run only; no isostat output was written.");
                return Ok(());
            }
            let run = run_isostat_stage(
                &workflow.isostat_input,
                &workflow.cluster_output,
                &workflow.report_output,
                &workflow.iso_options,
                &workflow.iso_outputs,
                workflow.quiet,
            )?;
            if !workflow.quiet {
                println!("Workflow source: {}", workflow.source.as_str());
                print_isostat_summary(&run, &workflow.cluster_output);
            }
        }
        WorkflowSource::Thermo => {
            if workflow.thermo_options.dry_run {
                println!("Workflow source: {}", workflow.source.as_str());
                println!(
                    "Workflow dry run: thermo would read {} and write {}",
                    workflow.thermo_options.input_path.display(),
                    workflow.thermo_options.output_path.display()
                );
                print_isostat_plan(
                    &workflow.thermo_options.output_path,
                    &workflow.cluster_output,
                    workflow.report_output.as_deref(),
                    &workflow.iso_options,
                    &workflow.iso_outputs,
                )?;
                println!("Dry run only; no thermo or isostat output was written.");
                return Ok(());
            }
            check_isostat_outputs(&workflow, &workflow.thermo_options.output_path)?;
            let thermo = run_thermo(&workflow.thermo_options)?;
            let run = run_isostat_stage(
                &workflow.thermo_options.output_path,
                &workflow.cluster_output,
                &workflow.report_output,
                &workflow.iso_options,
                &workflow.iso_outputs,
                workflow.quiet,
            )?;
            if !workflow.quiet {
                println!("Workflow source: {}", workflow.source.as_str());
                println!("Thermo wrote {} frame(s)", thermo.frame_count);
                println!("Wrote {}", workflow.thermo_options.output_path.display());
                print_isostat_summary(&run, &workflow.cluster_output);
            }
        }
    }
    Ok(())
}
