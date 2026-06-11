use crate::generate::{
    parse_bond_spec, parse_genmer_acceptance_quota_spec, parse_genmer_centroid_region_spec,
    parse_genmer_distance_window_spec, parse_genmer_fixed_fragment_spec,
    parse_genmer_fragment_label_spec, parse_genmer_pair_distance_spec,
    parse_genmer_pair_distance_window_spec, parse_genmer_placement_center_spec,
    parse_genmer_placement_centers_spec, parse_genmer_region_label_spec,
    parse_genmer_region_requirement_spec, parse_gentor_atom_spec, parse_gentor_bond_pattern_spec,
    parse_torsion_spec, GenmerDedupMode, GenmerFragment, GenmerOptions, GenmerPlaneSide,
    GentorOptions, RotorMode,
};
use crate::isostat::{
    parse_atom_exclusion, parse_atom_selection, parse_dihedral_selection, parse_isostat_mode,
    IsostatOptions, TopologyMode,
};
use crate::run::{parse_frame_list, parse_run_scheduler, EnergyUnit, RunBackend, RunOptions};
use crate::sample::{
    parse_crest_runtype, parse_sample_collect, parse_sample_engine, SampleEngine, SampleOptions,
};
use crate::thermo::{
    parse_thermo_engine, parse_thermo_model, parse_thermo_standard_state_setting,
    ThermoCombineOptions, ThermoEnsembleOptions, ThermoOptions, ThermoStandardState,
};
use crate::{Result, SayukiError};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
enum ConfigValue {
    String(String),
    Bool(bool),
    Integer(i64),
    Float(f64),
    Array(Vec<ConfigValue>),
}

#[derive(Clone, Debug, Default)]
pub struct SayukiConfig {
    sections: HashMap<String, HashMap<String, ConfigValue>>,
}

#[derive(Clone, Debug, Default)]
struct ResourceDefaults {
    jobs: Option<ResourceValue<usize>>,
    cores_per_job: Option<ResourceValue<usize>>,
    max_queue_jobs: Option<ResourceValue<usize>>,
    memory_per_job: Option<ResourceValue<String>>,
    walltime: Option<ResourceValue<String>>,
}

#[derive(Clone, Debug)]
struct ResourceValue<T> {
    value: T,
    source: String,
}

impl ResourceDefaults {
    fn overlay(&mut self, other: Self) {
        if other.jobs.is_some() {
            self.jobs = other.jobs;
        }
        if other.cores_per_job.is_some() {
            self.cores_per_job = other.cores_per_job;
        }
        if other.max_queue_jobs.is_some() {
            self.max_queue_jobs = other.max_queue_jobs;
        }
        if other.memory_per_job.is_some() {
            self.memory_per_job = other.memory_per_job;
        }
        if other.walltime.is_some() {
            self.walltime = other.walltime;
        }
    }
}

impl SayukiConfig {
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        parse_config(&fs::read_to_string(path.as_ref()).map_err(|err| {
            SayukiError::new(format!(
                "failed to read {}: {}",
                path.as_ref().display(),
                err
            ))
        })?)
    }

    pub fn section_names(&self) -> Vec<String> {
        let mut sections = self.sections.keys().cloned().collect::<Vec<_>>();
        sections.sort();
        sections
    }

    pub fn get_string_value(&self, section: &str, keys: &[&str]) -> Result<Option<String>> {
        self.string(section, keys)
    }

    pub fn get_usize_value(&self, section: &str, keys: &[&str]) -> Result<Option<usize>> {
        self.usize(section, keys)
    }

    pub fn apply_run(&self, options: &mut RunOptions) -> Result<()> {
        if let Some(value) = self.path("run", &["input", "input_path"])? {
            options.input_path = value;
        }
        if let Some(value) = self.path("run", &["output", "output_path"])? {
            options.output_path = value;
        }
        if let Some(value) = self.string("run", &["command", "command_template"])? {
            options.command_template = value;
        }
        if let Some(value) = self.string("run", &["setup", "before_run"])? {
            options.command_setup = value;
        }
        if let Some(value) = self.string("run", &["result_xyz", "result"])? {
            options.result_xyz = value;
        }
        if let Some(value) = self.path("run", &["workdir", "work_root"])? {
            options.work_root = Some(value);
        }
        if let Some(value) = self.usize("run", &["first"])? {
            options.first = Some(value);
            options.frame_indices = None;
        }
        if let Some(value) = self.string("run", &["frames", "frame_indices"])? {
            options.frame_indices = Some(parse_frame_list(&value)?);
            options.first = None;
        }
        if let Some(value) = self.usize("run", &["jobs"])? {
            options.jobs = value;
        }
        if let Some(value) = self.bool("run", &["append"])? {
            options.append = value;
        }
        if let Some(value) = self.bool("run", &["resume"])? {
            options.resume = value;
        }
        if let Some(value) = self.bool("run", &["dry_run", "dry-run"])? {
            options.dry_run = value;
        }
        if let Some(value) = self.string("run", &["energy_regex"])? {
            options.energy_regex = Some(value);
        }
        if let Some(value) = self.string("run", &["energy_unit", "energy_units", "unit"])? {
            options.energy_unit = parse_energy_unit(&value)?;
            options.energy_unit_explicit = true;
        }
        if let Some(value) = self.string("run", &["backend"])? {
            options.backend = parse_backend(&value)?;
        }
        if let Some(value) = self.i32("run", &["charge"])? {
            options.charge = Some(value);
        }
        if let Some(value) = self.i32("run", &["multiplicity", "mult"])? {
            options.multiplicity = Some(value);
        }
        if let Some(value) = self.i32("run", &["uhf"])? {
            options.uhf = Some(value);
        }

        self.apply_resources_to_run(options)?;
        self.apply_scheduler(options)?;
        self.apply_xtb(options)?;
        self.apply_orca(options)?;
        self.apply_gaussian(options)?;
        self.apply_mopac(options)?;
        self.apply_ase(options)?;
        self.apply_maple(options)?;
        self.apply_openbabel(options)?;
        Ok(())
    }

    fn apply_resources_to_run(&self, options: &mut RunOptions) -> Result<()> {
        let resources = self.resource_defaults(run_resource_sections(&options.backend))?;
        if let Some(value) = resources.jobs {
            ensure_positive_resource(&value.source, value.value)?;
            ensure_usize_compatible(self, "run", &["jobs"], &value.source, value.value)?;
            options.jobs = value.value;
        }
        if let Some(value) = resources.cores_per_job {
            ensure_positive_resource(&value.source, value.value)?;
            match &options.backend {
                RunBackend::Xtb => {
                    ensure_usize_compatible(
                        self,
                        "xtb",
                        &["parallel"],
                        &value.source,
                        value.value,
                    )?;
                    options.xtb_parallel = Some(value.value);
                }
                RunBackend::Orca => {
                    ensure_usize_compatible(
                        self,
                        "orca",
                        &["pal", "nprocs", "parallel"],
                        &value.source,
                        value.value,
                    )?;
                    options.orca_pal = Some(value.value);
                }
                RunBackend::Gaussian => {
                    ensure_usize_compatible(
                        self,
                        "gaussian",
                        &["nprocshared", "nproc", "parallel", "threads"],
                        &value.source,
                        value.value,
                    )?;
                    options.gaussian_nprocshared = Some(value.value);
                }
                RunBackend::Generic
                | RunBackend::Mopac
                | RunBackend::Ase
                | RunBackend::Maple
                | RunBackend::OpenBabel => {}
            }
            ensure_usize_compatible(
                self,
                "scheduler",
                &["cpus_per_task", "ncpus", "cores_per_task"],
                &value.source,
                value.value,
            )?;
            options.scheduler_cpus_per_task = Some(value.value);
        }
        if let Some(value) = resources.max_queue_jobs {
            ensure_positive_resource(&value.source, value.value)?;
            ensure_usize_compatible(
                self,
                "scheduler",
                &["array_throttle", "throttle", "max_running"],
                &value.source,
                value.value,
            )?;
            options.scheduler_array_throttle = Some(value.value);
        }
        if let Some(value) = resources.memory_per_job {
            ensure_string_compatible(
                self,
                "scheduler",
                &["mem", "memory"],
                &value.source,
                &value.value,
            )?;
            options.scheduler_mem = Some(value.value);
        }
        if let Some(value) = resources.walltime {
            ensure_string_compatible(
                self,
                "scheduler",
                &["time", "walltime"],
                &value.source,
                &value.value,
            )?;
            options.scheduler_time = Some(value.value);
        }
        Ok(())
    }

    fn apply_scheduler(&self, options: &mut RunOptions) -> Result<()> {
        if let Some(value) = self.string("scheduler", &["kind", "type", "scheduler"])? {
            options.scheduler = parse_run_scheduler(&value)?;
        }
        if let Some(value) = self.bool("scheduler", &["submit"])? {
            options.scheduler_submit = value;
        }
        if let Some(value) = self.bool("scheduler", &["collect"])? {
            options.scheduler_collect = value;
        }
        if let Some(value) =
            self.usize("scheduler", &["array_throttle", "throttle", "max_running"])?
        {
            options.scheduler_array_throttle = Some(value);
        }
        if let Some(value) = self.string("scheduler", &["queue", "partition"])? {
            options.scheduler_queue = Some(value);
        }
        if let Some(value) = self.string("scheduler", &["account", "project"])? {
            options.scheduler_account = Some(value);
        }
        if let Some(value) = self.string("scheduler", &["time", "walltime"])? {
            options.scheduler_time = Some(value);
        }
        if let Some(value) = self.string("scheduler", &["mem", "memory"])? {
            options.scheduler_mem = Some(value);
        }
        if let Some(value) =
            self.usize("scheduler", &["cpus_per_task", "ncpus", "cores_per_task"])?
        {
            options.scheduler_cpus_per_task = Some(value);
        }
        if let Some(value) = self.usize("scheduler", &["nodes"])? {
            options.scheduler_nodes = Some(value);
        }
        if let Some(value) = self.string("scheduler", &["prelude", "module_load"])? {
            options.scheduler_prelude = value;
        }
        if let Some(value) = self.string("scheduler", &["job_name", "name"])? {
            options.scheduler_job_name = Some(value);
        }
        if let Some(value) = self.string("scheduler", &["bin", "sayukiclus_bin"])? {
            options.scheduler_bin = Some(value);
        }
        Ok(())
    }

    fn apply_xtb(&self, options: &mut RunOptions) -> Result<()> {
        if let Some(value) = self.string("xtb", &["bin", "xtb_bin"])? {
            options.xtb_bin = value;
        }
        if let Some(value) = self.string("xtb", &["setup", "before_run"])? {
            options.xtb_setup = value;
        }
        if let Some(value) = self.string("xtb", &["args", "xtb_args"])? {
            options.xtb_args = value;
        }
        if let Some(value) = self.string("xtb", &["gfn"])? {
            options.xtb_gfn = Some(value);
        }
        if let Some(value) = self.string("xtb", &["opt_level", "opt"])? {
            options.xtb_opt_level = Some(value);
        }
        if let Some(value) = self.string("xtb", &["acc"])? {
            options.xtb_acc = Some(value);
        }
        if let Some(value) = self.string("xtb", &["etemp"])? {
            options.xtb_etemp = Some(value);
        }
        if let Some(value) = self.usize("xtb", &["cycles"])? {
            options.xtb_cycles = Some(value);
        }
        if let Some(value) = self.usize("xtb", &["parallel"])? {
            options.xtb_parallel = Some(value);
        }
        if let Some(value) = self.string("xtb", &["solvent_model"])? {
            options.xtb_solvent_model = Some(value);
        }
        if let Some(value) = self.string("xtb", &["solvent"])? {
            options.xtb_solvent = Some(value);
        }
        if let Some(value) = self.string("xtb", &["solvent_reference"])? {
            options.xtb_solvent_reference = Some(value);
        }
        if let Some(value) = self.path("xtb", &["input", "xcontrol"])? {
            options.xtb_input = Some(value);
        }
        if let Some(value) = self.string("xtb", &["namespace"])? {
            options.xtb_namespace = Some(value);
        }
        if let Some(value) = self.bool("xtb", &["strict"])? {
            options.xtb_strict = value;
        }
        if let Some(value) = self.bool("xtb", &["copy_input", "copy"])? {
            options.xtb_copy_input = value;
        }
        if let Some(value) = self.bool("xtb", &["no_restart", "norestart"])? {
            options.xtb_no_restart = value;
        }
        Ok(())
    }

    fn apply_orca(&self, options: &mut RunOptions) -> Result<()> {
        if let Some(value) = self.string("orca", &["bin", "orca_bin"])? {
            options.orca_bin = value;
        }
        if let Some(value) = self.string("orca", &["setup", "before_run"])? {
            options.orca_setup = value;
        }
        if let Some(value) = self.string("orca", &["input", "input_name", "input_file"])? {
            options.orca_input = value;
        }
        if let Some(value) = self.path("orca", &["template", "template_file", "input_template"])? {
            options.orca_template = Some(value);
        }
        if let Some(value) = self.string("orca", &["keywords", "simple_input"])? {
            options.orca_keywords = value;
        }
        if let Some(value) = self.string("orca", &["blocks", "extra_blocks"])? {
            options.orca_blocks = value;
        }
        if let Some(value) = self.usize("orca", &["pal", "nprocs", "parallel"])? {
            options.orca_pal = Some(value);
        }
        Ok(())
    }

    fn apply_gaussian(&self, options: &mut RunOptions) -> Result<()> {
        if let Some(value) = self.string("gaussian", &["bin", "gaussian_bin"])? {
            options.gaussian_bin = value;
        }
        if let Some(value) = self.string("gaussian", &["setup", "before_run"])? {
            options.gaussian_setup = value;
        }
        if let Some(value) =
            self.string("gaussian", &["input", "input_name", "input_file", "gjf"])?
        {
            options.gaussian_input = value;
        }
        if let Some(value) =
            self.path("gaussian", &["template", "template_file", "input_template"])?
        {
            options.gaussian_template = Some(value);
        }
        if let Some(value) = self.string("gaussian", &["route", "keywords"])? {
            options.gaussian_route = value;
        }
        if let Some(value) = self.string("gaussian", &["title"])? {
            options.gaussian_title = value;
        }
        if let Some(value) = self.string("gaussian", &["link0", "link0_lines"])? {
            options.gaussian_link0 = value;
        }
        if let Some(value) =
            self.string("gaussian", &["extra_sections", "extra_section", "sections"])?
        {
            options.gaussian_extra_sections = value;
        }
        if let Some(value) = self.string("gaussian", &["mem", "memory"])? {
            options.gaussian_mem = Some(value);
        }
        if let Some(value) =
            self.usize("gaussian", &["nprocshared", "nproc", "parallel", "threads"])?
        {
            options.gaussian_nprocshared = Some(value);
        }
        if let Some(value) = self.string("gaussian", &["chk", "checkpoint"])? {
            if value.trim().eq_ignore_ascii_case("none") || value.trim().is_empty() {
                options.gaussian_chk = None;
            } else {
                options.gaussian_chk = Some(value);
            }
        }
        if let Some(value) = self.bool("gaussian", &["no_chk", "no_checkpoint"])? {
            if value {
                options.gaussian_chk = None;
            }
        }
        Ok(())
    }

    fn apply_mopac(&self, options: &mut RunOptions) -> Result<()> {
        if let Some(value) = self.string("mopac", &["bin", "mopac_bin"])? {
            options.mopac_bin = value;
        }
        if let Some(value) = self.string("mopac", &["setup", "before_run"])? {
            options.mopac_setup = value;
        }
        if let Some(value) = self.string("mopac", &["input", "input_name", "input_file", "mop"])? {
            options.mopac_input = value;
        }
        if let Some(value) = self.string("mopac", &["keywords", "keyword_line"])? {
            options.mopac_keywords = value;
        }
        if let Some(value) = self.string("mopac", &["title", "comment"])? {
            options.mopac_title = value;
        }
        if let Some(value) =
            self.string("mopac", &["extra_lines", "extra_section", "extra_sections"])?
        {
            options.mopac_extra_lines = value;
        }
        Ok(())
    }

    fn apply_openbabel(&self, options: &mut RunOptions) -> Result<()> {
        if let Some(value) = self.string("openbabel", &["bin", "obabel_bin", "openbabel_bin"])? {
            options.openbabel_bin = value;
        }
        if let Some(value) = self.string("openbabel", &["setup", "before_run"])? {
            options.openbabel_setup = value;
        }
        if let Some(value) = self.string("openbabel", &["args", "obabel_args"])? {
            options.openbabel_args = value;
        }
        if let Some(value) = self.bool("openbabel", &["gen3d"])? {
            options.openbabel_gen3d = value;
        }
        if let Some(value) = self.bool("openbabel", &["add_hydrogens", "hydrogens", "h"])? {
            options.openbabel_add_hydrogens = value;
        }
        if let Some(value) = self.bool("openbabel", &["delete_hydrogens", "delete_h", "d"])? {
            options.openbabel_delete_hydrogens = value;
        }
        if let Some(value) = self.bool("openbabel", &["minimize", "minimise"])? {
            options.openbabel_minimize = value;
        }
        if let Some(value) = self.string("openbabel", &["ff", "forcefield", "force_field"])? {
            options.openbabel_forcefield = Some(value);
        }
        if let Some(value) = self.usize("openbabel", &["steps"])? {
            options.openbabel_steps = Some(value);
        }
        if let Some(value) = self.string("openbabel", &["crit", "criterion"])? {
            options.openbabel_crit = Some(value);
        }
        if let Some(value) = self.bool("openbabel", &["sd", "steepest_descent"])? {
            options.openbabel_sd = value;
        }
        if let Some(value) = self.bool("openbabel", &["newton", "newton2num"])? {
            options.openbabel_newton = value;
        }
        if let Some(value) = self.bool("openbabel", &["log"])? {
            options.openbabel_log = value;
        }
        Ok(())
    }

    fn apply_ase(&self, options: &mut RunOptions) -> Result<()> {
        if let Some(value) = self.string("ase", &["python", "python_bin", "ase_python"])? {
            options.ase_python = value;
        }
        if let Some(value) = self.string("ase", &["setup", "before_run"])? {
            options.ase_setup = value;
        }
        if let Some(value) = self.path("ase", &["script", "runner", "bridge"])? {
            options.ase_script = Some(value);
        }
        if let Some(value) = self.string("ase", &["result", "result_xyz", "output"])? {
            options.ase_result = value;
        }
        if let Some(value) = self.string("ase", &["energy_regex"])? {
            options.ase_energy_regex = Some(value);
        }
        if let Some(value) = self.string("ase", &["energy_unit", "energy_units", "unit"])? {
            options.ase_energy_unit = Some(parse_energy_unit(&value)?);
        }
        Ok(())
    }

    fn apply_maple(&self, options: &mut RunOptions) -> Result<()> {
        if let Some(value) = self.string("maple", &["bin", "maple_bin"])? {
            options.maple_bin = value;
        }
        if let Some(value) = self.string("maple", &["setup", "before_run"])? {
            options.maple_setup = value;
        }
        if let Some(value) = self.string("maple", &["input", "input_name", "input_file", "inp"])? {
            options.maple_input = value;
        }
        if let Some(value) = self.string("maple", &["model"])? {
            options.maple_model = value;
        }
        if let Some(value) = self.string("maple", &["task", "job", "run_type"])? {
            options.maple_task = value;
        }
        if let Some(value) = self.string("maple", &["device"])? {
            options.maple_device = Some(value);
        }
        if let Some(value) = self.string("maple", &["opt_method", "method"])? {
            options.maple_opt_method = Some(value);
        }
        if let Some(value) = self.string("maple", &["opt_level", "level"])? {
            options.maple_opt_level = Some(value);
        }
        if let Some(value) = self.usize("maple", &["opt_max_iter", "max_iter", "cycles"])? {
            options.maple_opt_max_iter = Some(value);
        }
        if let Some(value) = self.string("maple", &["args", "maple_args"])? {
            options.maple_args = value;
        }
        Ok(())
    }

    pub fn apply_sample(&self, options: &mut SampleOptions) -> Result<()> {
        if let Some(value) = self.path("sample", &["input", "input_path"])? {
            options.input_path = value;
        }
        if let Some(value) = self.path("sample", &["output", "output_path"])? {
            options.output_path = value;
        }
        if let Some(value) = self.path("sample", &["workdir", "work_root"])? {
            options.work_root = Some(value);
        }
        if let Some(value) = self.string("sample", &["engine"])? {
            options.engine = parse_sample_engine(&value)?;
        }
        if let Some(value) = self.string("sample", &["setup", "before_run"])? {
            options.sample_setup = value;
        }
        self.apply_resources_to_sample(options)?;
        if let Some(value) =
            self.usize("sample", &["sample_stride", "trajectory_stride", "stride"])?
        {
            options.sample_stride = value;
        }
        if let Some(value) = self.usize("sample", &["threads", "t"])? {
            options.threads = Some(value);
        }
        if let Some(value) = self.i32("sample", &["charge"])? {
            options.charge = Some(value);
        }
        if let Some(value) = self.i32("sample", &["uhf"])? {
            options.uhf = Some(value);
        }
        if let Some(value) = self.string("sample", &["collect"])? {
            options.collect = parse_sample_collect(&value)?;
        }
        self.apply_shared_ase_sample(options)?;
        if let Some(value) = self.string("sample", &["ase_python", "ase_python_bin"])? {
            options.ase_python = value;
        }
        if let Some(value) = self.path("sample", &["ase_script", "ase_runner", "ase_bridge"])? {
            options.ase_script = Some(value);
        }
        if let Some(value) = self.string(
            "sample",
            &["ase_output", "ase_sample_output", "ase_sampled_output"],
        )? {
            options.ase_sample_output = value;
        }
        if let Some(value) = self.string("sample", &["ase_args"])? {
            options.ase_args = value;
        }
        self.apply_ase_sample_metadata(
            "sample",
            &[
                (
                    "ase_temperature",
                    "ase_temperature_k",
                    "temperature",
                    "temperature_k",
                ),
                ("ase_timestep", "ase_timestep_fs", "timestep", "timestep_fs"),
                (
                    "ase_friction",
                    "friction",
                    "thermostat_friction",
                    "langevin_friction",
                ),
                ("ase_model", "model", "model_label", "calculator"),
                ("ase_seed", "seed", "random_seed", "rng_seed"),
                ("ase_device", "device", "accelerator", "backend_device"),
            ],
            options,
        )?;
        if let Some(value) = self.path(
            "sample",
            &["conformers_output", "conformer_output", "conf_output"],
        )? {
            options.conformers_output_path = Some(value);
        }
        if let Some(value) = self.path(
            "sample",
            &["rotamers_output", "rotamer_output", "rot_output"],
        )? {
            options.rotamers_output_path = Some(value);
        }
        if let Some(value) = self.bool("sample", &["dry_run", "dry-run"])? {
            options.dry_run = value;
        }
        if let Some(value) = self.bool("sample", &["resume"])? {
            options.resume = value;
        }
        if let Some(value) = self.bool("sample", &["keepdir", "keep_dir"])? {
            options.keepdir = value;
        }
        if let Some(value) =
            self.path("sample", &["crest_input", "crest_input_path", "input_toml"])?
        {
            options.crest_input = Some(value);
        }
        if let Some(value) = self.path("sample", &["crest_cinp", "cinp", "constraints"])? {
            options.crest_cinp = Some(value);
        }
        if let Some(value) = self.string("sample", &["crest_runtype", "runtype", "run_type"])? {
            options.crest_runtype = Some(parse_crest_runtype(&value)?);
        }

        self.apply_crest(options)?;
        self.apply_ase_sample(options)?;
        Ok(())
    }

    fn apply_resources_to_sample(&self, options: &mut SampleOptions) -> Result<()> {
        let resources = self.resource_defaults(sample_resource_sections(options.engine))?;
        if let Some(value) = resources.cores_per_job {
            ensure_positive_resource(&value.source, value.value)?;
            ensure_usize_compatible(
                self,
                "sample",
                &["threads", "t"],
                &value.source,
                value.value,
            )?;
            options.threads = Some(value.value);
        }
        Ok(())
    }

    fn apply_crest(&self, options: &mut SampleOptions) -> Result<()> {
        if let Some(value) = self.string("crest", &["bin", "crest_bin"])? {
            options.crest_bin = value;
        }
        if let Some(value) = self.string("crest", &["setup", "before_run"])? {
            options.crest_setup = value;
        }
        if let Some(value) = self.string("crest", &["args", "crest_args"])? {
            options.crest_args = value;
        }
        if let Some(value) = self.path("crest", &["input", "input_toml", "toml"])? {
            options.crest_input = Some(value);
        }
        if let Some(value) = self.path("crest", &["cinp", "constraints", "constraint_input"])? {
            options.crest_cinp = Some(value);
        }
        if let Some(value) =
            self.string_list("crest", &["fix_atoms", "fixed_atoms", "crest_fix_atoms"])?
        {
            if !value.is_empty() {
                options.crest_fix_atoms = Some(value.join(","));
            }
        }
        if let Some(value) = self.string_list(
            "crest",
            &[
                "constrain_atoms",
                "constraint_atoms",
                "constrained_atoms",
                "crest_constrain_atoms",
            ],
        )? {
            if !value.is_empty() {
                options.crest_constrain_atoms = Some(value.join(","));
            }
        }
        if let Some(value) = self.f64(
            "crest",
            &[
                "force_constant",
                "constraint_force_constant",
                "constrain_force_constant",
            ],
        )? {
            options.crest_constraint_force_constant = Some(value);
        }
        if let Some(value) =
            self.string("crest", &["wall", "wall_sphere", "sphere", "wall_radius"])?
        {
            options.crest_wall = Some(value);
        }
        if let Some(value) =
            self.string_list("crest", &["wall_atoms", "wall_atom_list", "wall_selection"])?
        {
            if !value.is_empty() {
                options.crest_wall_atoms = Some(value.join(","));
            }
        }
        if let Some(value) = self.string("crest", &["wall_potential", "potential"])? {
            options.crest_wall_potential = value;
        }
        if let Some(value) = self.bool("crest", &["cma", "center_mass", "center_of_mass"])? {
            options.crest_cma = value;
        }
        if let Some(value) = self.string("crest", &["runtype", "run_type"])? {
            options.crest_runtype = Some(parse_crest_runtype(&value)?);
        }
        Ok(())
    }

    fn apply_shared_ase_sample(&self, options: &mut SampleOptions) -> Result<()> {
        if let Some(value) = self.string("ase", &["python", "python_bin", "ase_python"])? {
            options.ase_python = value;
        }
        if let Some(value) = self.string("ase", &["setup", "before_run"])? {
            options.ase_setup = value;
        }
        if let Some(value) = self.path("ase", &["script", "runner", "bridge"])? {
            options.ase_script = Some(value);
        }
        if let Some(value) = self.string("ase", &["args", "sample_args", "ase_args"])? {
            options.ase_args = value;
        }
        if let Some(value) = self.string(
            "ase",
            &["sample_output", "sampled_output", "ase_sample_output"],
        )? {
            options.ase_sample_output = value;
        }
        self.apply_ase_sample_metadata(
            "ase",
            &[
                (
                    "sample_temperature",
                    "sample_temperature_k",
                    "temperature",
                    "temperature_k",
                ),
                (
                    "sample_timestep",
                    "sample_timestep_fs",
                    "timestep",
                    "timestep_fs",
                ),
                (
                    "sample_friction",
                    "friction",
                    "thermostat_friction",
                    "langevin_friction",
                ),
                ("sample_model", "model", "model_label", "calculator"),
                ("sample_seed", "seed", "random_seed", "rng_seed"),
                ("sample_device", "device", "accelerator", "backend_device"),
            ],
            options,
        )?;
        Ok(())
    }

    fn apply_ase_sample(&self, options: &mut SampleOptions) -> Result<()> {
        if let Some(value) = self.string("ase_sample", &["python", "python_bin", "ase_python"])? {
            options.ase_python = value;
        }
        if let Some(value) = self.string("ase_sample", &["setup", "before_run"])? {
            options.ase_sample_setup = value;
        }
        if let Some(value) = self.path("ase_sample", &["script", "runner", "bridge"])? {
            options.ase_script = Some(value);
        }
        if let Some(value) = self.string(
            "ase_sample",
            &["output", "sample_output", "sampled_output", "result"],
        )? {
            options.ase_sample_output = value;
        }
        if let Some(value) = self.string("ase_sample", &["args", "ase_args"])? {
            options.ase_args = value;
        }
        self.apply_ase_sample_metadata(
            "ase_sample",
            &[
                (
                    "temperature",
                    "temperature_k",
                    "sample_temperature",
                    "sample_temperature_k",
                ),
                (
                    "timestep",
                    "timestep_fs",
                    "sample_timestep",
                    "sample_timestep_fs",
                ),
                (
                    "friction",
                    "thermostat_friction",
                    "langevin_friction",
                    "sample_friction",
                ),
                ("model", "model_label", "calculator", "sample_model"),
                ("seed", "random_seed", "rng_seed", "sample_seed"),
                ("device", "accelerator", "backend_device", "sample_device"),
            ],
            options,
        )?;
        Ok(())
    }

    fn apply_ase_sample_metadata(
        &self,
        section: &str,
        keys: &[(&str, &str, &str, &str)],
        options: &mut SampleOptions,
    ) -> Result<()> {
        if let Some(value) = self.f64(section, &[keys[0].0, keys[0].1, keys[0].2, keys[0].3])? {
            options.ase_temperature_kelvin = Some(value);
        }
        if let Some(value) = self.f64(section, &[keys[1].0, keys[1].1, keys[1].2, keys[1].3])? {
            options.ase_timestep_fs = Some(value);
        }
        if let Some(value) = self.f64(section, &[keys[2].0, keys[2].1, keys[2].2, keys[2].3])? {
            options.ase_friction = Some(value);
        }
        if let Some(value) = self.string(section, &[keys[3].0, keys[3].1, keys[3].2, keys[3].3])? {
            options.ase_model = Some(value);
        }
        if let Some(value) = self.u64(section, &[keys[4].0, keys[4].1, keys[4].2, keys[4].3])? {
            options.ase_seed = Some(value);
        }
        if let Some(value) = self.string(section, &[keys[5].0, keys[5].1, keys[5].2, keys[5].3])? {
            options.ase_device = Some(value);
        }
        Ok(())
    }

    pub fn apply_gentor(&self, options: &mut GentorOptions) -> Result<()> {
        if let Some(value) = self.path("generate", &["output", "output_path"])? {
            options.output_path = value;
        }
        if let Some(value) = self.path("generate", &["report", "report_output", "report_path"])? {
            options.report_path = Some(value);
        }
        if let Some(value) = self.usize("generate", &["count", "frames", "n"])? {
            options.count = value;
        }
        if let Some(value) = self.usize("generate", &["seed"])? {
            options.seed = value as u64;
        }
        if let Some(value) = self.bool("generate", &["dry_run", "dry-run"])? {
            options.dry_run = value;
        }

        if let Some(value) = self.path("gentor", &["input", "input_path"])? {
            options.input_path = value;
        }
        if let Some(value) = self.path("gentor", &["output", "output_path"])? {
            options.output_path = value;
        }
        if let Some(value) = self.path("gentor", &["report", "report_output", "report_path"])? {
            options.report_path = Some(value);
        }
        if let Some(values) = self.string_list("gentor", &["torsion", "torsions"])? {
            let mut torsions = Vec::new();
            for value in values {
                torsions.append(&mut parse_torsion_spec(&value)?);
            }
            options.torsions = torsions;
        }
        if let Some(value) = self.bool(
            "gentor",
            &["auto_torsions", "auto_torsion", "auto", "detect_torsions"],
        )? {
            options.auto_torsions = value;
        }
        if let Some(values) = self.string_list(
            "gentor",
            &[
                "auto_include_bonds",
                "include_bonds",
                "only_bonds",
                "auto_only_bonds",
            ],
        )? {
            let mut bonds = Vec::new();
            for value in values {
                bonds.append(&mut parse_bond_spec(&value)?);
            }
            options.auto_include_bonds = bonds;
        }
        if let Some(values) = self.string_list(
            "gentor",
            &[
                "auto_exclude_bonds",
                "exclude_bonds",
                "skip_bonds",
                "auto_skip_bonds",
            ],
        )? {
            let mut bonds = Vec::new();
            for value in values {
                bonds.append(&mut parse_bond_spec(&value)?);
            }
            options.auto_exclude_bonds = bonds;
        }
        if let Some(values) = self.string_list(
            "gentor",
            &[
                "auto_include_patterns",
                "auto_include_pattern",
                "include_patterns",
                "include_pattern",
                "only_patterns",
                "only_pattern",
            ],
        )? {
            let mut patterns = Vec::new();
            for value in values {
                patterns.append(&mut parse_gentor_bond_pattern_spec(&value)?);
            }
            options.auto_include_patterns = patterns;
        }
        if let Some(values) = self.string_list(
            "gentor",
            &[
                "auto_exclude_patterns",
                "auto_exclude_pattern",
                "exclude_patterns",
                "exclude_pattern",
                "skip_patterns",
                "skip_pattern",
            ],
        )? {
            let mut patterns = Vec::new();
            for value in values {
                patterns.append(&mut parse_gentor_bond_pattern_spec(&value)?);
            }
            options.auto_exclude_patterns = patterns;
        }
        if let Some(values) = self.string_list(
            "gentor",
            &["auto_include_atoms", "include_atoms", "only_atoms"],
        )? {
            options.auto_include_atoms = parse_gentor_atom_spec(&values.join(","))?;
        }
        if let Some(values) = self.string_list(
            "gentor",
            &[
                "auto_exclude_atoms",
                "exclude_atoms",
                "skip_atoms",
                "freeze_atoms",
                "frozen_atoms",
            ],
        )? {
            options.auto_exclude_atoms = parse_gentor_atom_spec(&values.join(","))?;
        }
        if let Some(value) = self.string(
            "gentor",
            &["rotor_mode", "auto_torsion_mode", "rotor_perception"],
        )? {
            options.rotor_mode = parse_config_rotor_mode(&value)?;
        }
        if let Some(value) = self.usize("gentor", &["count", "frames", "n"])? {
            options.count = value;
        }
        if let Some(value) = self.usize("gentor", &["seed"])? {
            options.seed = value as u64;
        }
        if let Some(value) = self.f64("gentor", &["angle_step", "step", "grid"])? {
            options.angle_step_deg = value;
        }
        if let Some(value) = self.f64(
            "gentor",
            &["collision_min_distance", "collision", "min_distance"],
        )? {
            options.collision_min_distance = value;
        }
        if let Some(value) = self.f64(
            "gentor",
            &[
                "dedup_thresh",
                "dedup_threshold",
                "fingerprint_thresh",
                "fingerprint_threshold",
            ],
        )? {
            options.dedup_threshold = Some(value);
        }
        if let Some(value) = self.usize("gentor", &["max_attempts", "attempts"])? {
            options.max_attempts = Some(value);
        }
        if let Some(value) = self.bool("gentor", &["dry_run", "dry-run"])? {
            options.dry_run = value;
        }
        Ok(())
    }

    pub fn apply_genmer(&self, options: &mut GenmerOptions) -> Result<()> {
        if let Some(value) = self.path("generate", &["output", "output_path"])? {
            options.output_path = value;
        }
        if let Some(value) = self.path("generate", &["report", "report_output", "report_path"])? {
            options.report_path = Some(value);
        }
        if let Some(value) = self.usize("generate", &["count", "frames", "n"])? {
            options.count = value;
        }
        if let Some(value) = self.usize("generate", &["seed"])? {
            options.seed = value as u64;
        }
        if let Some(value) = self.bool("generate", &["dry_run", "dry-run"])? {
            options.dry_run = value;
        }

        if let Some(value) = self.path("genmer", &["output", "output_path"])? {
            options.output_path = value;
        }
        if let Some(value) = self.path("genmer", &["report", "report_output", "report_path"])? {
            options.report_path = Some(value);
        }
        if let Some(fragment_paths) =
            self.string_list("genmer", &["fragments", "fragment", "frag"])?
        {
            let copies = self
                .string_list("genmer", &["copies", "copy", "fragment_copies"])?
                .unwrap_or_default();
            if !copies.is_empty() && copies.len() != fragment_paths.len() {
                return Err(SayukiError::new(format!(
                    "[genmer].copies has {} value(s), but [genmer].fragments has {}",
                    copies.len(),
                    fragment_paths.len()
                )));
            }
            options.fragments = fragment_paths
                .iter()
                .enumerate()
                .map(|(idx, path)| {
                    let copy_count = copies
                        .get(idx)
                        .map(|raw| {
                            raw.parse::<usize>().map_err(|_| {
                                SayukiError::new(format!(
                                    "[genmer].copies expects positive integers, got {}",
                                    raw
                                ))
                            })
                        })
                        .transpose()?
                        .unwrap_or(1);
                    Ok(GenmerFragment {
                        path: PathBuf::from(path),
                        copies: copy_count,
                    })
                })
                .collect::<Result<Vec<_>>>()?;
        }
        if let Some(value) = self.usize("genmer", &["count", "frames", "n"])? {
            options.count = value;
        }
        if let Some(value) = self.usize("genmer", &["seed"])? {
            options.seed = value as u64;
        }
        if let Some(value) = self.f64("genmer", &["box_size", "box"])? {
            options.box_size = value;
        }
        if let Some(value) = self.f64(
            "genmer",
            &[
                "min_distance",
                "min_dist",
                "collision_min_distance",
                "collision",
            ],
        )? {
            options.min_distance = value;
        }
        if let Some(value) = self.f64(
            "genmer",
            &[
                "dedup_thresh",
                "dedup_threshold",
                "duplicate_thresh",
                "duplicate_threshold",
            ],
        )? {
            options.dedup_threshold = Some(value);
        }
        if let Some(value) = self.string("genmer", &["dedup_mode", "dedup", "dedup_perception"])? {
            options.dedup_mode = GenmerDedupMode::parse(&value)?;
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "fragment_labels",
                "fragment_label",
                "fragment_symmetry_labels",
                "fragment_symmetry_label",
                "symmetry_labels",
                "symmetry_label",
            ],
        )? {
            options.fragment_labels = values
                .iter()
                .map(|value| parse_genmer_fragment_label_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "acceptance_quotas",
                "acceptance_quota",
                "accepted_quotas",
                "accepted_quota",
                "quotas",
                "quota",
            ],
        )? {
            options.acceptance_quotas = values
                .iter()
                .map(|value| parse_genmer_acceptance_quota_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(value) = self.usize(
            "genmer",
            &[
                "fixed_fragment",
                "fixed_fragment_index",
                "host_fragment",
                "host",
            ],
        )? {
            options.fixed_fragment = Some(value);
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "fixed_fragments",
                "fixed_fragment_list",
                "host_fragments",
                "hosts",
                "fixed_hosts",
            ],
        )? {
            options.fixed_fragments = parse_genmer_fixed_fragment_spec(&values.join(","))?;
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "placement_center",
                "center",
                "origin",
                "placement_origin",
                "shell_center",
            ],
        )? {
            options.placement_center = Some(parse_genmer_placement_center_spec(&values.join(","))?);
        }
        if let Some(value) = self.f64(
            "genmer",
            &["min_radius", "placement_min_radius", "shell_min_radius"],
        )? {
            options.placement_min_radius = Some(value);
        }
        if let Some(value) = self.f64(
            "genmer",
            &["max_radius", "placement_max_radius", "shell_max_radius"],
        )? {
            options.placement_max_radius = Some(value);
        }
        if let Some(value) = self.f64(
            "genmer",
            &[
                "host_guest_min_distance",
                "host_guest_min_dist",
                "host_guest_min",
                "host_min_distance",
                "guest_min_distance",
            ],
        )? {
            options.host_guest_min_distance = Some(value);
        }
        if let Some(value) = self.f64(
            "genmer",
            &[
                "host_guest_max_distance",
                "host_guest_max_dist",
                "host_guest_max",
                "host_max_distance",
                "guest_max_distance",
            ],
        )? {
            options.host_guest_max_distance = Some(value);
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "host_guest_distance_windows",
                "host_guest_distance_window",
                "host_guest_windows",
                "host_guest_window",
                "host_windows",
                "host_window",
                "guest_windows",
                "guest_window",
            ],
        )? {
            options.host_guest_distance_windows = values
                .iter()
                .map(|value| parse_genmer_distance_window_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(value) = self.f64(
            "genmer",
            &[
                "host_guest_centroid_min_distance",
                "host_guest_centroid_min_dist",
                "host_guest_centroid_min",
                "host_centroid_min_distance",
                "guest_centroid_min_distance",
            ],
        )? {
            options.host_guest_centroid_min_distance = Some(value);
        }
        if let Some(value) = self.f64(
            "genmer",
            &[
                "host_guest_centroid_max_distance",
                "host_guest_centroid_max_dist",
                "host_guest_centroid_max",
                "host_centroid_max_distance",
                "guest_centroid_max_distance",
            ],
        )? {
            options.host_guest_centroid_max_distance = Some(value);
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "host_guest_centroid_distance_windows",
                "host_guest_centroid_distance_window",
                "host_guest_centroid_windows",
                "host_guest_centroid_window",
                "host_centroid_windows",
                "host_centroid_window",
                "guest_centroid_windows",
                "guest_centroid_window",
            ],
        )? {
            options.host_guest_centroid_distance_windows = values
                .iter()
                .map(|value| parse_genmer_distance_window_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "host_guest_centers",
                "host_guest_center",
                "host_guest_region_centers",
                "host_guest_region_center",
                "guest_centers",
                "guest_center",
                "region_centers",
                "region_center",
            ],
        )? {
            options.host_guest_centers = parse_genmer_placement_centers_spec(&values.join(","))?;
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "host_guest_regions",
                "host_guest_region",
                "host_guest_centroid_regions",
                "host_guest_centroid_region",
                "guest_regions",
                "guest_region",
                "region_windows",
                "region_window",
            ],
        )? {
            options.host_guest_regions = values
                .iter()
                .map(|value| parse_genmer_centroid_region_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "host_guest_region_labels",
                "host_guest_region_label",
                "binding_site_labels",
                "binding_site_label",
                "site_labels",
                "site_label",
                "region_labels",
                "region_label",
            ],
        )? {
            options.host_guest_region_labels = values
                .iter()
                .map(|value| parse_genmer_region_label_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "host_guest_region_requirements",
                "host_guest_region_requirement",
                "host_guest_region_requires",
                "host_guest_region_require",
                "region_requirements",
                "region_requirement",
                "site_requirements",
                "site_requirement",
                "binding_site_requirements",
                "binding_site_requirement",
            ],
        )? {
            options.host_guest_region_requirements = values
                .iter()
                .map(|value| parse_genmer_region_requirement_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "host_guest_axis",
                "host_guest_region_axis",
                "guest_axis",
                "region_axis",
            ],
        )? {
            options.host_guest_axis = Some(parse_genmer_placement_center_spec(&values.join(","))?);
        }
        if let Some(value) = self.f64(
            "genmer",
            &[
                "host_guest_axis_min_projection",
                "host_guest_axis_projection_min",
                "guest_axis_min_projection",
                "axis_min_projection",
            ],
        )? {
            options.host_guest_axis_min_projection = Some(value);
        }
        if let Some(value) = self.f64(
            "genmer",
            &[
                "host_guest_axis_max_projection",
                "host_guest_axis_projection_max",
                "guest_axis_max_projection",
                "axis_max_projection",
            ],
        )? {
            options.host_guest_axis_max_projection = Some(value);
        }
        if let Some(value) = self.f64(
            "genmer",
            &[
                "host_guest_axis_min_radius",
                "host_guest_axis_radius_min",
                "guest_axis_min_radius",
                "axis_min_radius",
            ],
        )? {
            options.host_guest_axis_min_radius = Some(value);
        }
        if let Some(value) = self.f64(
            "genmer",
            &[
                "host_guest_axis_max_radius",
                "host_guest_axis_radius_max",
                "guest_axis_max_radius",
                "axis_max_radius",
            ],
        )? {
            options.host_guest_axis_max_radius = Some(value);
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "host_guest_plane_normal",
                "host_guest_plane",
                "guest_plane_normal",
                "region_plane_normal",
                "plane_normal",
            ],
        )? {
            options.host_guest_plane_normal =
                Some(parse_genmer_placement_center_spec(&values.join(","))?);
        }
        if let Some(value) = self.string(
            "genmer",
            &[
                "host_guest_plane_side",
                "guest_plane_side",
                "region_plane_side",
                "plane_side",
            ],
        )? {
            options.host_guest_plane_side = Some(GenmerPlaneSide::parse(&value)?);
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "host_guest_hosts",
                "host_guest_host",
                "host_guest_host_fragments",
                "host_guest_host_fragment",
            ],
        )? {
            options.host_guest_host_fragments =
                parse_genmer_fixed_fragment_spec(&values.join(","))?;
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "host_guest_guests",
                "host_guest_guest",
                "host_guest_guest_fragments",
                "host_guest_guest_fragment",
            ],
        )? {
            options.host_guest_guest_fragments =
                parse_genmer_fixed_fragment_spec(&values.join(","))?;
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "pair_min_distances",
                "pair_min_distance",
                "fragment_pair_min_distances",
                "fragment_pair_min_distance",
            ],
        )? {
            options.pair_min_distances = values
                .iter()
                .map(|value| parse_genmer_pair_distance_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "pair_max_distances",
                "pair_max_distance",
                "fragment_pair_max_distances",
                "fragment_pair_max_distance",
            ],
        )? {
            options.pair_max_distances = values
                .iter()
                .map(|value| parse_genmer_pair_distance_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "pair_centroid_min_distances",
                "pair_centroid_min_distance",
                "pair_center_min_distances",
                "pair_center_min_distance",
                "fragment_pair_centroid_min_distances",
                "fragment_pair_centroid_min_distance",
            ],
        )? {
            options.pair_centroid_min_distances = values
                .iter()
                .map(|value| parse_genmer_pair_distance_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "pair_centroid_max_distances",
                "pair_centroid_max_distance",
                "pair_center_max_distances",
                "pair_center_max_distance",
                "fragment_pair_centroid_max_distances",
                "fragment_pair_centroid_max_distance",
            ],
        )? {
            options.pair_centroid_max_distances = values
                .iter()
                .map(|value| parse_genmer_pair_distance_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "pair_distance_windows",
                "pair_distance_window",
                "pair_windows",
                "pair_window",
                "fragment_pair_distance_windows",
                "fragment_pair_distance_window",
            ],
        )? {
            options.pair_distance_windows = values
                .iter()
                .map(|value| parse_genmer_pair_distance_window_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(values) = self.string_list(
            "genmer",
            &[
                "pair_centroid_distance_windows",
                "pair_centroid_distance_window",
                "pair_centroid_windows",
                "pair_centroid_window",
                "pair_center_distance_windows",
                "pair_center_distance_window",
                "pair_center_windows",
                "pair_center_window",
                "fragment_pair_centroid_distance_windows",
                "fragment_pair_centroid_distance_window",
            ],
        )? {
            options.pair_centroid_distance_windows = values
                .iter()
                .map(|value| parse_genmer_pair_distance_window_spec(value))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
        }
        if let Some(value) = self.usize("genmer", &["max_attempts", "attempts"])? {
            options.max_attempts = Some(value);
        }
        if let Some(value) = self.bool(
            "genmer",
            &["allow_partial", "partial", "allow_partial_output"],
        )? {
            options.allow_partial = value;
        }
        if let Some(value) = self.bool("genmer", &["dry_run", "dry-run"])? {
            options.dry_run = value;
        }
        Ok(())
    }

    pub fn apply_isostat(&self, options: &mut IsostatOptions) -> Result<()> {
        if let Some(value) = self.string("isostat", &["mode"])? {
            options.mode = parse_isostat_mode(&value)?;
        }
        if let Some(value) = self.f64("isostat", &["geom_thresh", "geom_threshold"])? {
            options.geom_threshold = value;
        }
        if let Some(value) = self.f64(
            "isostat",
            &["energy_thresh", "energy_threshold", "energy_threshold_kcal"],
        )? {
            options.energy_threshold_kcal = value;
        }
        if let Some(value) =
            self.f64("isostat", &["energy_window", "energy_window_kcal", "ewin"])?
        {
            options.energy_window_kcal = Some(value);
        }
        if let Some(value) = self.f64(
            "isostat",
            &["rmsd_thresh", "rmsd_threshold", "rmsd_threshold_angstrom"],
        )? {
            options.rmsd_threshold_angstrom = Some(value);
        }
        if let Some(value) = self.f64(
            "isostat",
            &[
                "rot_thresh",
                "rot_threshold",
                "rotational_threshold",
                "bthr",
            ],
        )? {
            options.rotational_threshold = Some(value);
        }
        if let Some(value) = self.f64(
            "isostat",
            &[
                "boltzmann_thresh",
                "boltzmann_threshold",
                "min_boltzmann_weight",
            ],
        )? {
            options.boltzmann_threshold = Some(value);
        }
        if let Some(value) = self.f64("isostat", &["temperature", "t"])? {
            options.temperature = value;
        }
        if let Some(value) = self.usize("isostat", &["top"])? {
            options.top = Some(value);
        }
        if let Some(value) = self.string_list("isostat", &["energy_key", "energy_keys"])? {
            if !value.is_empty() {
                options.energy_keys = Some(value);
            }
        }
        if let Some(value) = self.string_list(
            "isostat",
            &["subrmsd_atoms", "subrmsd", "rmsd_atoms", "compare_atoms"],
        )? {
            if !value.is_empty() {
                options.subrmsd_atoms = Some(parse_atom_selection(&value.join(","))?);
            }
        }
        if let Some(value) = self.bool("isostat", &["pca", "cluster_analysis"])? {
            options.pca = value;
        }
        if let Some(value) = self.usize("isostat", &["pca_components", "pccap", "pc_cap"])? {
            options.pca_components = value;
        }
        if let Some(value) =
            self.string_list("isostat", &["pca_exclude_atoms", "pcaex", "pca_exclude"])?
        {
            if !value.is_empty() {
                options.pca_exclude_atoms = Some(parse_atom_exclusion(&value.join(","))?);
            }
        }
        if let Some(value) = self.string_list(
            "isostat",
            &[
                "dihedral_pca",
                "dihedral_pca_dihedrals",
                "dihedrals",
                "torsions",
            ],
        )? {
            if !value.is_empty() {
                options.dihedral_pca = Some(parse_dihedral_selection(&value.join(","))?);
            }
        }
        if let Some(value) = self.usize(
            "isostat",
            &["kmeans", "k_means", "dihedral_kmeans", "dihedral_k_means"],
        )? {
            options.dihedral_kmeans = Some(value);
        }
        if let Some(value) =
            self.string("isostat", &["topology", "topology_check", "topology_mode"])?
        {
            options.topology_mode = parse_topology_mode(&value)?;
        }
        if let Some(value) = self.f64("isostat", &["topology_scale", "bond_scale"])? {
            options.topology_scale = value;
        }
        if let Some(value) = self.path(
            "isostat",
            &[
                "topology_reference",
                "reference",
                "reference_topology",
                "origin",
            ],
        )? {
            options.topology_reference_path = Some(value);
            if options.topology_mode == TopologyMode::Off {
                options.topology_mode = TopologyMode::Filter;
            }
        }
        Ok(())
    }

    pub fn apply_thermo(&self, options: &mut ThermoOptions) -> Result<()> {
        if let Some(value) = self.string("thermo", &["engine", "program"])? {
            options.engine = parse_thermo_engine(&value)?;
        }
        if let Some(value) = self.string("thermo", &["model", "thermo_model", "low_freq_model"])? {
            options.model = parse_thermo_model(&value)?;
        }
        if let Some(value) = self.string(
            "thermo",
            &["standard_state", "state", "thermo_standard_state"],
        )? {
            let (standard_state, concentration) = parse_thermo_standard_state_setting(&value)?;
            options.standard_state = standard_state;
            if let Some(concentration) = concentration {
                options.concentration_molar = concentration;
            }
        }
        if let Some(value) = self.path("thermo", &["input", "input_path"])? {
            options.input_path = value;
        }
        if let Some(value) = self.path("thermo", &["output", "output_path"])? {
            options.output_path = value;
        }
        if let Some(value) = self.path("thermo", &["workdir", "work_root"])? {
            options.work_root = value;
        }
        if let Some(value) = self.string("thermo", &["log_pattern"])? {
            options.log_pattern = Some(value);
        }
        if let Some(value) = self.f64("thermo", &["temperature", "t"])? {
            options.temperature = value;
        }
        if let Some(value) = self.f64("thermo", &["pressure", "pressure_atm", "p"])? {
            options.pressure_atm = value;
        }
        if let Some(value) = self.f64(
            "thermo",
            &[
                "concentration",
                "concentration_molar",
                "standard_concentration",
            ],
        )? {
            options.concentration_molar = value;
            options.standard_state = ThermoStandardState::Molar;
        }
        if let Some(value) = self.f64("thermo", &["freq_scale", "frequency_scale", "scale"])? {
            options.set_frequency_scale(value);
        }
        if let Some(value) =
            self.f64("thermo", &["zpe_scale", "scl_zpe", "sclZPE", "zpve_scale"])?
        {
            options.zpe_scale = value;
        }
        if let Some(value) = self.f64(
            "thermo",
            &["heat_scale", "scl_heat", "sclheat", "thermal_scale"],
        )? {
            options.heat_scale = value;
        }
        if let Some(value) = self.f64("thermo", &["entropy_scale", "scl_s", "sclS", "s_scale"])? {
            options.entropy_scale = value;
        }
        if let Some(value) = self.f64("thermo", &["cv_scale", "scl_cv", "sclCV"])? {
            options.cv_scale = value;
        }
        if let Some(value) = self.f64("thermo", &["freq_floor", "frequency_floor", "low_freq"])? {
            options.frequency_floor_cm = value;
        }
        if let Some(value) = self.f64(
            "thermo",
            &["qrrho_cutoff", "qrrho_threshold", "interp_cutoff"],
        )? {
            options.qrrho_cutoff_cm = value;
        }
        if let Some(value) = self.f64("thermo", &["qrrho_alpha", "qrrho_exponent"])? {
            options.qrrho_alpha = value;
        }
        if let Some(value) = self.usize("thermo", &["symmetry", "symmetry_number", "sigma"])? {
            options.symmetry_number = value;
        }
        if let Some(value) = self.bool("thermo", &["dry_run", "dry-run"])? {
            options.dry_run = value;
        }
        Ok(())
    }

    pub fn apply_thermo_combine(&self, options: &mut ThermoCombineOptions) -> Result<()> {
        if let Some(value) = self.path("thermo", &["input", "input_path", "sp_input"])? {
            options.input_path = value;
        }
        if let Some(value) = self.path(
            "thermo",
            &[
                "corrections",
                "correction_path",
                "correction_file",
                "thermo",
            ],
        )? {
            options.correction_path = value;
        }
        if let Some(value) = self.path("thermo", &["output", "output_path"])? {
            options.output_path = value;
        }
        if let Some(value) = self.string("thermo", &["sp_energy_key", "energy_key"])? {
            options.sp_energy_key = value;
        }
        if let Some(value) = self.string("thermo", &["correction_key", "thermal_key"])? {
            options.correction_key = value;
        }
        if let Some(value) = self.string("thermo", &["output_key", "free_energy_key"])? {
            options.output_key = value;
        }
        if let Some(value) = self.string(
            "thermo",
            &[
                "sp_method_label",
                "sp_label",
                "sp_method",
                "high_level_label",
            ],
        )? {
            options.sp_method_label = Some(value);
        }
        if let Some(value) = self.string(
            "thermo",
            &[
                "correction_method_label",
                "correction_label",
                "freq_method_label",
                "low_level_label",
            ],
        )? {
            options.correction_method_label = Some(value);
        }
        if let Some(value) = self.string("thermo", &["align_by", "align_key", "match_key"])? {
            options.align_by = Some(value);
        }
        if self.bool("thermo", &["source_frame"])?.unwrap_or(false) {
            options.align_by = Some("source_frame".to_string());
        }
        if let Some(value) = self.bool("thermo", &["dry_run", "dry-run"])? {
            options.dry_run = value;
        }
        Ok(())
    }

    pub fn apply_thermo_ensemble(&self, options: &mut ThermoEnsembleOptions) -> Result<()> {
        if let Some(value) = self.path("thermo", &["input", "input_path", "ensemble_input"])? {
            options.input_path = value;
        }
        if let Some(value) = self.path(
            "thermo",
            &[
                "ensemble_report",
                "ensemble_report_path",
                "report",
                "report_output",
                "report_path",
            ],
        )? {
            options.report_path = Some(value);
        }
        if let Some(value) = self.string(
            "thermo",
            &["ensemble_energy_key", "energy_key", "free_energy_key"],
        )? {
            options.energy_key = value;
        }
        if let Some(value) = self.f64("thermo", &["temperature", "t"])? {
            options.temperature = value;
        }
        if let Some(value) = self.bool("thermo", &["dry_run", "dry-run"])? {
            options.dry_run = value;
        }
        Ok(())
    }

    pub fn isostat_input(&self) -> Result<Option<PathBuf>> {
        self.path("isostat", &["input", "input_path"])
    }

    pub fn isostat_output(&self) -> Result<Option<PathBuf>> {
        self.path("isostat", &["output", "output_path"])
    }

    pub fn isostat_report_output(&self) -> Result<Option<PathBuf>> {
        self.path("isostat", &["report", "report_output", "report_path"])
    }

    pub fn workflow_output(&self) -> Result<Option<PathBuf>> {
        self.path("workflow", &["output", "cluster_output"])
    }

    pub fn workflow_report_output(&self) -> Result<Option<PathBuf>> {
        self.path("workflow", &["report", "report_output", "report_path"])
    }

    pub fn workflow_isomers_output(&self) -> Result<Option<PathBuf>> {
        self.path("workflow", &["isomers_output", "intermediate_output"])
    }

    pub fn workflow_sample_output(&self) -> Result<Option<PathBuf>> {
        self.path("workflow", &["sample_output", "sampled_output"])
    }

    pub fn workflow_source(&self) -> Result<Option<String>> {
        self.string("workflow", &["source", "pipeline"])
    }

    fn resource_defaults(&self, sections: &[&str]) -> Result<ResourceDefaults> {
        let mut resources = ResourceDefaults::default();
        for section in sections {
            resources.overlay(self.resource_section(section)?);
        }
        Ok(resources)
    }

    fn resource_section(&self, section: &str) -> Result<ResourceDefaults> {
        Ok(ResourceDefaults {
            jobs: self.resource_usize(
                section,
                &["jobs", "local_jobs", "frame_jobs", "workers"],
                "jobs",
            )?,
            cores_per_job: self.resource_usize(
                section,
                &[
                    "cores_per_job",
                    "cores",
                    "cpus_per_job",
                    "threads_per_job",
                    "threads",
                    "nprocs",
                    "parallel",
                ],
                "cores_per_job",
            )?,
            max_queue_jobs: self.resource_usize(
                section,
                &[
                    "max_queue_jobs",
                    "array_throttle",
                    "throttle",
                    "max_running",
                ],
                "max_queue_jobs",
            )?,
            memory_per_job: self.resource_string(
                section,
                &["memory_per_job", "mem_per_job", "mem", "memory"],
                "memory_per_job",
            )?,
            walltime: self.resource_string(
                section,
                &["walltime", "time", "time_per_job", "job_time"],
                "walltime",
            )?,
        })
    }

    fn resource_usize(
        &self,
        section: &str,
        keys: &[&str],
        canonical: &str,
    ) -> Result<Option<ResourceValue<usize>>> {
        Ok(self.usize(section, keys)?.map(|value| ResourceValue {
            value,
            source: format!("[{}].{}", section, canonical),
        }))
    }

    fn resource_string(
        &self,
        section: &str,
        keys: &[&str],
        canonical: &str,
    ) -> Result<Option<ResourceValue<String>>> {
        Ok(self.string(section, keys)?.map(|value| ResourceValue {
            value,
            source: format!("[{}].{}", section, canonical),
        }))
    }

    fn get(&self, section: &str, keys: &[&str]) -> Option<&ConfigValue> {
        let items = self.sections.get(section)?;
        keys.iter().find_map(|key| items.get(*key))
    }

    fn string(&self, section: &str, keys: &[&str]) -> Result<Option<String>> {
        self.get(section, keys)
            .map(config_string)
            .transpose()
            .map_err(|err| typed_error(section, keys, "string", err))
    }

    fn string_list(&self, section: &str, keys: &[&str]) -> Result<Option<Vec<String>>> {
        self.get(section, keys)
            .map(config_string_list)
            .transpose()
            .map_err(|err| typed_error(section, keys, "string list", err))
    }

    fn path(&self, section: &str, keys: &[&str]) -> Result<Option<PathBuf>> {
        Ok(self.string(section, keys)?.map(PathBuf::from))
    }

    fn bool(&self, section: &str, keys: &[&str]) -> Result<Option<bool>> {
        self.get(section, keys)
            .map(config_bool)
            .transpose()
            .map_err(|err| typed_error(section, keys, "boolean", err))
    }

    fn i32(&self, section: &str, keys: &[&str]) -> Result<Option<i32>> {
        self.get(section, keys)
            .map(config_i64)
            .transpose()
            .and_then(|value| {
                value
                    .map(|item| {
                        i32::try_from(item).map_err(|_| "integer is outside i32 range".to_string())
                    })
                    .transpose()
            })
            .map_err(|err| typed_error(section, keys, "integer", err))
    }

    fn usize(&self, section: &str, keys: &[&str]) -> Result<Option<usize>> {
        self.get(section, keys)
            .map(config_i64)
            .transpose()
            .and_then(|value| {
                value
                    .map(|item| {
                        usize::try_from(item)
                            .map_err(|_| "integer must be non-negative".to_string())
                    })
                    .transpose()
            })
            .map_err(|err| typed_error(section, keys, "positive integer", err))
    }

    fn u64(&self, section: &str, keys: &[&str]) -> Result<Option<u64>> {
        self.get(section, keys)
            .map(config_i64)
            .transpose()
            .and_then(|value| {
                value
                    .map(|item| {
                        u64::try_from(item).map_err(|_| "integer must be non-negative".to_string())
                    })
                    .transpose()
            })
            .map_err(|err| typed_error(section, keys, "positive integer", err))
    }

    fn f64(&self, section: &str, keys: &[&str]) -> Result<Option<f64>> {
        self.get(section, keys)
            .map(config_f64)
            .transpose()
            .map_err(|err| typed_error(section, keys, "number", err))
    }
}

fn parse_backend(raw: &str) -> Result<RunBackend> {
    match raw.to_ascii_lowercase().as_str() {
        "generic" => Ok(RunBackend::Generic),
        "xtb" => Ok(RunBackend::Xtb),
        "orca" => Ok(RunBackend::Orca),
        "gaussian" | "g16" | "g09" => Ok(RunBackend::Gaussian),
        "mopac" => Ok(RunBackend::Mopac),
        "ase" => Ok(RunBackend::Ase),
        "maple" => Ok(RunBackend::Maple),
        "openbabel" | "obabel" => Ok(RunBackend::OpenBabel),
        other => Err(SayukiError::new(format!(
            "backend expects generic, xtb, orca, gaussian, mopac, ase, maple, or openbabel, got {}",
            other
        ))),
    }
}

fn parse_energy_unit(raw: &str) -> Result<EnergyUnit> {
    match raw.trim().to_ascii_lowercase().replace('_', "-").as_str() {
        "hartree" | "ha" | "a.u." | "au" => Ok(EnergyUnit::Hartree),
        "kcal" | "kcal/mol" | "kcal-mol" | "kcalmol" => Ok(EnergyUnit::KcalMol),
        "kj" | "kj/mol" | "kj-mol" | "kjmol" => Ok(EnergyUnit::KjMol),
        "ev" | "e-v" => Ok(EnergyUnit::Ev),
        other => Err(SayukiError::new(format!(
            "energy unit expects hartree, kcal/mol, kj/mol, or ev, got {}",
            other
        ))),
    }
}

fn parse_topology_mode(raw: &str) -> Result<TopologyMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "off" | "none" | "false" | "no" => Ok(TopologyMode::Off),
        "filter" | "on" | "true" | "yes" => Ok(TopologyMode::Filter),
        other => Err(SayukiError::new(format!(
            "topology mode expects off or filter, got {}",
            other
        ))),
    }
}

fn parse_config_rotor_mode(raw: &str) -> Result<RotorMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "simple" | "legacy" | "loose" => Ok(RotorMode::Simple),
        "chemical" | "chem" | "strict" => Ok(RotorMode::Chemical),
        other => Err(SayukiError::new(format!(
            "rotor_mode expects simple or chemical, got {}",
            other
        ))),
    }
}

fn typed_error(section: &str, keys: &[&str], expected: &str, message: String) -> SayukiError {
    SayukiError::new(format!(
        "[{}].{} expects {}; {}",
        section,
        keys.first().unwrap_or(&"<unknown>"),
        expected,
        message
    ))
}

fn run_resource_sections(backend: &RunBackend) -> &'static [&'static str] {
    match backend {
        RunBackend::Generic => &["resources", "resources.run"],
        RunBackend::Xtb => &["resources", "resources.run", "resources.xtb"],
        RunBackend::Orca => &["resources", "resources.run", "resources.orca"],
        RunBackend::Gaussian => &[
            "resources",
            "resources.run",
            "resources.gaussian",
            "resources.g16",
        ],
        RunBackend::Mopac => &["resources", "resources.run", "resources.mopac"],
        RunBackend::Ase => &["resources", "resources.run", "resources.ase"],
        RunBackend::Maple => &["resources", "resources.run", "resources.maple"],
        RunBackend::OpenBabel => &[
            "resources",
            "resources.run",
            "resources.openbabel",
            "resources.obabel",
        ],
    }
}

fn sample_resource_sections(engine: SampleEngine) -> &'static [&'static str] {
    match engine {
        SampleEngine::Crest => &["resources", "resources.sample", "resources.crest"],
        SampleEngine::AseMd => &[
            "resources",
            "resources.sample",
            "resources.ase",
            "resources.ase-md",
            "resources.ase_sample",
        ],
    }
}

fn ensure_positive_resource(resource_name: &str, value: usize) -> Result<()> {
    if value == 0 {
        return Err(SayukiError::new(format!(
            "{} must be greater than zero",
            resource_name
        )));
    }
    Ok(())
}

fn ensure_usize_compatible(
    config: &SayukiConfig,
    section: &str,
    keys: &[&str],
    resource_name: &str,
    resource_value: usize,
) -> Result<()> {
    if let Some(existing) = config.usize(section, keys)? {
        if existing != resource_value {
            return Err(SayukiError::new(format!(
                "conflicting resource settings: {} = {} but [{}].{} = {}; remove one setting or make the values equal",
                resource_name,
                resource_value,
                section,
                keys.join("|"),
                existing
            )));
        }
    }
    Ok(())
}

fn ensure_string_compatible(
    config: &SayukiConfig,
    section: &str,
    keys: &[&str],
    resource_name: &str,
    resource_value: &str,
) -> Result<()> {
    if let Some(existing) = config.string(section, keys)? {
        if existing != resource_value {
            return Err(SayukiError::new(format!(
                "conflicting resource settings: {} = {:?} but [{}].{} = {:?}; remove one setting or make the values equal",
                resource_name,
                resource_value,
                section,
                keys.join("|"),
                existing
            )));
        }
    }
    Ok(())
}

fn config_string(value: &ConfigValue) -> std::result::Result<String, String> {
    match value {
        ConfigValue::String(value) => Ok(value.clone()),
        ConfigValue::Integer(value) => Ok(value.to_string()),
        ConfigValue::Float(value) => Ok(value.to_string()),
        ConfigValue::Bool(value) => Ok(value.to_string()),
        ConfigValue::Array(_) => Err("got array".to_string()),
    }
}

fn config_string_list(value: &ConfigValue) -> std::result::Result<Vec<String>, String> {
    match value {
        ConfigValue::Array(items) => items.iter().map(config_string).collect(),
        ConfigValue::String(value) => Ok(value
            .replace(',', " ")
            .split_whitespace()
            .map(|item| item.to_string())
            .collect()),
        _ => Err("got scalar that cannot be used as a string list".to_string()),
    }
}

fn config_bool(value: &ConfigValue) -> std::result::Result<bool, String> {
    match value {
        ConfigValue::Bool(value) => Ok(*value),
        _ => Err("got non-boolean value".to_string()),
    }
}

fn config_i64(value: &ConfigValue) -> std::result::Result<i64, String> {
    match value {
        ConfigValue::Integer(value) => Ok(*value),
        _ => Err("got non-integer value".to_string()),
    }
}

fn config_f64(value: &ConfigValue) -> std::result::Result<f64, String> {
    match value {
        ConfigValue::Integer(value) => Ok(*value as f64),
        ConfigValue::Float(value) => Ok(*value),
        _ => Err("got non-numeric value".to_string()),
    }
}

fn parse_config(text: &str) -> Result<SayukiConfig> {
    let mut config = SayukiConfig::default();
    let mut section = String::new();
    let lines = text.lines().collect::<Vec<_>>();
    let mut line_index = 0usize;
    while line_index < lines.len() {
        let raw_line = lines[line_index];
        let line_no = line_index + 1;
        let line = strip_comment(raw_line).trim().to_string();
        if line.is_empty() {
            line_index += 1;
            continue;
        }
        if line.starts_with('[') {
            if !line.ends_with(']') {
                return Err(SayukiError::new(format!(
                    "{}: malformed section header",
                    line_no
                )));
            }
            section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            if section.is_empty() {
                return Err(SayukiError::new(format!("{}: empty section", line_no)));
            }
            config.sections.entry(section.clone()).or_default();
            line_index += 1;
            continue;
        }
        let Some((key, value)) = split_key_value(&line) else {
            return Err(SayukiError::new(format!(
                "{}: expected key = value",
                line_no
            )));
        };
        if section.is_empty() {
            return Err(SayukiError::new(format!(
                "{}: key appears before any [section]",
                line_no
            )));
        }
        let key = key.trim().to_ascii_lowercase().replace('-', "_");
        if key.is_empty() {
            return Err(SayukiError::new(format!("{}: empty key", line_no)));
        }
        let (value, next_line_index) = collect_multiline_value(&lines, line_index, value.trim())
            .map_err(|err| SayukiError::new(format!("{}: {}", line_no, err)))?;
        let parsed = parse_value(value.trim())
            .map_err(|err| SayukiError::new(format!("{}: {}", line_no, err)))?;
        config
            .sections
            .entry(section.clone())
            .or_default()
            .insert(key, parsed);
        line_index = next_line_index;
    }
    Ok(config)
}

fn collect_multiline_value<'a>(
    lines: &[&'a str],
    start_index: usize,
    value: &'a str,
) -> std::result::Result<(String, usize), String> {
    let Some(delimiter) = multiline_string_delimiter(value) else {
        return Ok((value.to_string(), start_index + 1));
    };
    if value[delimiter.len()..].contains(delimiter) {
        return Ok((value.to_string(), start_index + 1));
    }
    let mut collected = value.to_string();
    let mut index = start_index + 1;
    while index < lines.len() {
        collected.push('\n');
        collected.push_str(lines[index]);
        if collected[delimiter.len()..].contains(delimiter) {
            return Ok((collected, index + 1));
        }
        index += 1;
    }
    Err("unterminated multiline string".to_string())
}

fn multiline_string_delimiter(raw: &str) -> Option<&'static str> {
    if raw.starts_with("\"\"\"") {
        Some("\"\"\"")
    } else if raw.starts_with("'''") {
        Some("'''")
    } else {
        None
    }
}

fn strip_comment(raw: &str) -> String {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut out = String::new();
    for ch in raw.chars() {
        if escaped {
            out.push(ch);
            escaped = false;
            continue;
        }
        if in_double && ch == '\\' {
            out.push(ch);
            escaped = true;
            continue;
        }
        match ch {
            '\'' if !in_double => {
                in_single = !in_single;
                out.push(ch);
            }
            '"' if !in_single => {
                in_double = !in_double;
                out.push(ch);
            }
            '#' if !in_single && !in_double => break,
            _ => out.push(ch),
        }
    }
    out
}

fn split_key_value(line: &str) -> Option<(&str, &str)> {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_double && ch == '\\' {
            escaped = true;
            continue;
        }
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '=' if !in_single && !in_double => return Some((&line[..idx], &line[idx + 1..])),
            _ => {}
        }
    }
    None
}

fn parse_value(raw: &str) -> std::result::Result<ConfigValue, String> {
    if raw.starts_with('"') || raw.starts_with('\'') {
        return parse_string(raw).map(ConfigValue::String);
    }
    if raw.starts_with('[') {
        return parse_array(raw).map(ConfigValue::Array);
    }
    match raw {
        "true" => return Ok(ConfigValue::Bool(true)),
        "false" => return Ok(ConfigValue::Bool(false)),
        _ => {}
    }
    if raw.contains('.') || raw.contains('e') || raw.contains('E') {
        return raw
            .parse::<f64>()
            .map(ConfigValue::Float)
            .map_err(|_| format!("invalid value {:?}", raw));
    }
    raw.parse::<i64>()
        .map(ConfigValue::Integer)
        .map_err(|_| format!("invalid value {:?}", raw))
}

fn parse_string(raw: &str) -> std::result::Result<String, String> {
    if let Some(delimiter) = multiline_string_delimiter(raw) {
        if !raw.ends_with(delimiter) || raw.len() < delimiter.len() * 2 {
            return Err("unterminated multiline string".to_string());
        }
        let mut inner = &raw[delimiter.len()..raw.len() - delimiter.len()];
        if let Some(stripped) = inner.strip_prefix('\n') {
            inner = stripped;
        }
        if delimiter == "'''" {
            return Ok(inner.to_string());
        }
        return parse_escaped_string(inner);
    }
    let quote = raw.chars().next().unwrap_or('"');
    if !matches!(quote, '"' | '\'') {
        return Err("expected string".to_string());
    }
    if !raw.ends_with(quote) || raw.len() < 2 {
        return Err("unterminated string".to_string());
    }
    let inner = &raw[1..raw.len() - 1];
    if quote == '\'' {
        return Ok(inner.to_string());
    }
    parse_escaped_string(inner)
}

fn parse_escaped_string(inner: &str) -> std::result::Result<String, String> {
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    Ok(out)
}

fn parse_array(raw: &str) -> std::result::Result<Vec<ConfigValue>, String> {
    if !raw.ends_with(']') {
        return Err("unterminated array".to_string());
    }
    let inner = &raw[1..raw.len() - 1];
    let mut values = Vec::new();
    for item in split_array_items(inner) {
        let item = item.trim();
        if !item.is_empty() {
            values.push(parse_value(item)?);
        }
    }
    Ok(values)
}

fn split_array_items(raw: &str) -> Vec<&str> {
    let mut items = Vec::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut start = 0usize;
    for (idx, ch) in raw.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_double && ch == '\\' {
            escaped = true;
            continue;
        }
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            ',' if !in_single && !in_double => {
                items.push(&raw[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    items.push(&raw[start..]);
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_applies_run_xtb_and_isostat_sections() {
        let cfg = parse_config(
            r#"
            [run]
            input = "traj.xyz"
            output = "isomers.xyz"
            backend = "xtb"
            jobs = 8
            resume = true
            frames = "1,3-4"
            append = true
            dry_run = true
            energy_unit = "kcal/mol"

            [xtb]
            gfn = "2"
            opt_level = "tight"
            solvent = "water"
            strict = true

            [orca]
            bin = "orca"
            template = "orca-template.inp"
            keywords = "PBE0 def2-SVP Opt"
            blocks = "%scf\n  maxiter 500\nend"
            pal = 4

            [gaussian]
            bin = "g16"
            template = "gaussian-template.gjf"
            route = "MP2/6-31G(d) Opt"
            mem = "2GB"
            nprocshared = 4
            chk = "sayuki.chk"
            extra_sections = "1 2 F"

            [mopac]
            bin = "mopac"
            keywords = "PM6 PRECISE"
            input = "sayuki.mop"
            title = "Sayuki MOPAC frame"
            extra_lines = "SYMMETRY"

            [ase]
            python = "python3"
            setup = "source /opt/conda/etc/profile.d/conda.sh"
            script = "ase_bridge.py"
            result = "ase-result.xyz"
            energy_regex = "ASE_ENERGY=([-+0-9.]+)"
            energy_unit = "ev"

            [openbabel]
            bin = "obabel"
            args = "--partialcharge gasteiger"
            gen3d = true
            add_hydrogens = true
            minimize = true
            ff = "MMFF94"
            steps = 250
            crit = "1e-6"
            sd = true
            log = true

            [isostat]
            mode = "cregen"
            geom_thresh = 0.12
            energy_thresh = 0.3
            energy_window = 6.0
            rmsd_thresh = 0.25
            rot_thresh = 0.01
            boltzmann_thresh = 0.05
            topology_check = "filter"
            topology_scale = 1.30
            topology_reference = "ref.xyz"
            energy_keys = ["E", "Energy"]
            subrmsd_atoms = "2-4,6"
            pca = true
            pca_components = 2
            pca_exclude_atoms = "1"
            dihedral_pca = ["1-2-3-4", "2-3-4-6"]
            kmeans = 2
            report = "isostat-report.txt"

            [thermo]
            engine = "gaussian"
            model = "qrrho"
            input = "freq.xyz"
            corrections = "corr.xyz"
            output = "free.xyz"
            sp_energy_key = "E_ORCA"
            correction_key = "Gcorr_Gaussian"
            output_key = "G"
            ensemble_energy_key = "G"
            ensemble_report = "ensemble.txt"
            sp_method_label = "E_ORCA(wB97M-V/def2-TZVPP/SMD-DCM)"
            correction_method_label = "Gcorr_Gaussian(PBE0-D3BJ/6-31G(d,p)/IEFPCM-DCM)"
            source_frame = true
            workdir = "freq-work"
            log_pattern = "freq-{index:06}.log"
            temperature = 310.0
            pressure = 0.5
            standard_state = "molar"
            concentration = 2.0
            freq_scale = 0.985
            zpe_scale = 0.9806
            entropy_scale = 0.990
            freq_floor = 25.0
            qrrho_cutoff = 120.0
            qrrho_alpha = 4.0
            symmetry = 2
            dry_run = true

            [workflow]
            source = "sample"
            output = "cluster.xyz"
            report = "workflow-report.txt"
            isomers_output = "mid.xyz"
            sample_output = "workflow-sampled.xyz"

            [sample]
            input = "input.xyz"
            output = "sampled.xyz"
            workdir = "sample-work"
            engine = "crest"
            setup = "export SAMPLE_ROOT=/opt/sample"
            threads = 4
            charge = -1
            uhf = 2
            stride = 2
            collect = "both"
            conformers_output = "sample-conformers.xyz"
            rotamers_output = "sample-rotamers.xyz"
            dry_run = true
            resume = true
            keepdir = true

            [ase_sample]
            python = "sh"
            setup = "conda activate ase-sample"
            script = "ase_sampler.sh"
            output = "ase-sampled.xyz"
            args = "--nsteps 20"
            temperature = 300.0
            timestep = 0.5
            friction = 0.01
            model = "mace-small"
            seed = 7
            device = "cpu"

            [crest]
            bin = "crest"
            setup = "export CREST_HOME=/opt/crest"
            args = "--gfn2"
            input = "crest.toml"
            cinp = "constraints.inp"
            fix_atoms = "1-2"
            constrain_atoms = ["3", "4"]
            force_constant = 0.7
            wall = "auto"
            wall_atoms = "all"
            cma = true
            runtype = "v4"
            "#,
        )
        .unwrap();
        let mut run = RunOptions::default();
        cfg.apply_run(&mut run).unwrap();
        assert_eq!(run.input_path, PathBuf::from("traj.xyz"));
        assert_eq!(run.output_path, PathBuf::from("isomers.xyz"));
        assert_eq!(run.backend, RunBackend::Xtb);
        assert_eq!(run.energy_unit, EnergyUnit::KcalMol);
        assert!(run.energy_unit_explicit);
        assert_eq!(run.jobs, 8);
        assert!(run.resume);
        assert_eq!(run.frame_indices, Some(vec![1, 3, 4]));
        assert!(run.append);
        assert!(run.dry_run);
        assert_eq!(run.xtb_gfn.as_deref(), Some("2"));
        assert_eq!(run.xtb_solvent.as_deref(), Some("water"));
        assert!(run.xtb_strict);
        assert_eq!(run.orca_bin, "orca");
        assert_eq!(run.orca_template, Some(PathBuf::from("orca-template.inp")));
        assert_eq!(run.orca_keywords, "PBE0 def2-SVP Opt");
        assert!(run.orca_blocks.contains("maxiter"));
        assert_eq!(run.orca_pal, Some(4));
        assert_eq!(run.gaussian_bin, "g16");
        assert_eq!(
            run.gaussian_template,
            Some(PathBuf::from("gaussian-template.gjf"))
        );
        assert_eq!(run.gaussian_route, "MP2/6-31G(d) Opt");
        assert_eq!(run.gaussian_mem.as_deref(), Some("2GB"));
        assert_eq!(run.gaussian_nprocshared, Some(4));
        assert_eq!(run.gaussian_chk.as_deref(), Some("sayuki.chk"));
        assert_eq!(run.gaussian_extra_sections, "1 2 F");
        assert_eq!(run.mopac_bin, "mopac");
        assert_eq!(run.mopac_keywords, "PM6 PRECISE");
        assert_eq!(run.mopac_input, "sayuki.mop");
        assert_eq!(run.mopac_title, "Sayuki MOPAC frame");
        assert_eq!(run.mopac_extra_lines, "SYMMETRY");
        assert_eq!(run.ase_python, "python3");
        assert_eq!(run.ase_setup, "source /opt/conda/etc/profile.d/conda.sh");
        assert_eq!(run.ase_script, Some(PathBuf::from("ase_bridge.py")));
        assert_eq!(run.ase_result, "ase-result.xyz");
        assert_eq!(
            run.ase_energy_regex.as_deref(),
            Some("ASE_ENERGY=([-+0-9.]+)")
        );
        assert_eq!(run.ase_energy_unit, Some(EnergyUnit::Ev));
        assert_eq!(run.openbabel_bin, "obabel");
        assert_eq!(run.openbabel_args, "--partialcharge gasteiger");
        assert!(run.openbabel_gen3d);
        assert!(run.openbabel_add_hydrogens);
        assert!(run.openbabel_minimize);
        assert_eq!(run.openbabel_forcefield.as_deref(), Some("MMFF94"));
        assert_eq!(run.openbabel_steps, Some(250));
        assert_eq!(run.openbabel_crit.as_deref(), Some("1e-6"));
        assert!(run.openbabel_sd);
        assert!(run.openbabel_log);

        let mut iso = IsostatOptions::default();
        cfg.apply_isostat(&mut iso).unwrap();
        assert_eq!(iso.mode.as_str(), "cregen");
        assert_eq!(iso.geom_threshold, 0.12);
        assert_eq!(iso.energy_threshold_kcal, 0.3);
        assert_eq!(iso.energy_window_kcal, Some(6.0));
        assert_eq!(iso.rmsd_threshold_angstrom, Some(0.25));
        assert_eq!(iso.rotational_threshold, Some(0.01));
        assert_eq!(iso.boltzmann_threshold, Some(0.05));
        assert_eq!(iso.topology_mode, TopologyMode::Filter);
        assert_eq!(iso.topology_scale, 1.30);
        assert_eq!(iso.topology_reference_path, Some(PathBuf::from("ref.xyz")));
        assert_eq!(iso.energy_keys.as_ref().unwrap().len(), 2);
        assert_eq!(iso.subrmsd_atoms, Some(vec![1, 2, 3, 5]));
        assert!(iso.pca);
        assert_eq!(iso.pca_components, 2);
        assert_eq!(iso.pca_exclude_atoms, Some(vec![0]));
        let dihedrals = iso.dihedral_pca.as_ref().unwrap();
        assert_eq!(dihedrals.len(), 2);
        assert_eq!(dihedrals[0].atoms(), [0, 1, 2, 3]);
        assert_eq!(dihedrals[1].atoms(), [1, 2, 3, 5]);
        assert_eq!(iso.dihedral_kmeans, Some(2));
        assert_eq!(
            cfg.workflow_output().unwrap(),
            Some(PathBuf::from("cluster.xyz"))
        );
        assert_eq!(
            cfg.isostat_report_output().unwrap(),
            Some(PathBuf::from("isostat-report.txt"))
        );
        assert_eq!(
            cfg.workflow_report_output().unwrap(),
            Some(PathBuf::from("workflow-report.txt"))
        );
        assert_eq!(
            cfg.workflow_isomers_output().unwrap(),
            Some(PathBuf::from("mid.xyz"))
        );
        assert_eq!(cfg.workflow_source().unwrap().as_deref(), Some("sample"));
        assert_eq!(
            cfg.workflow_sample_output().unwrap(),
            Some(PathBuf::from("workflow-sampled.xyz"))
        );

        let mut thermo = ThermoOptions::default();
        cfg.apply_thermo(&mut thermo).unwrap();
        assert_eq!(thermo.engine.as_str(), "gaussian");
        assert_eq!(thermo.model.as_str(), "qrrho");
        assert_eq!(thermo.input_path, PathBuf::from("freq.xyz"));
        assert_eq!(thermo.output_path, PathBuf::from("free.xyz"));
        assert_eq!(thermo.work_root, PathBuf::from("freq-work"));
        assert_eq!(thermo.log_pattern.as_deref(), Some("freq-{index:06}.log"));
        assert_eq!(thermo.temperature, 310.0);
        assert_eq!(thermo.pressure_atm, 0.5);
        assert_eq!(thermo.standard_state.as_str(), "molar");
        assert_eq!(thermo.concentration_molar, 2.0);
        assert_eq!(thermo.frequency_scale, 0.985);
        assert_eq!(thermo.zpe_scale, 0.9806);
        assert_eq!(thermo.heat_scale, 0.985);
        assert_eq!(thermo.entropy_scale, 0.990);
        assert_eq!(thermo.cv_scale, 0.985);
        assert_eq!(thermo.frequency_floor_cm, 25.0);
        assert_eq!(thermo.qrrho_cutoff_cm, 120.0);
        assert_eq!(thermo.qrrho_alpha, 4.0);
        assert_eq!(thermo.symmetry_number, 2);
        assert!(thermo.dry_run);

        let mut combine = ThermoCombineOptions::default();
        cfg.apply_thermo_combine(&mut combine).unwrap();
        assert_eq!(combine.input_path, PathBuf::from("freq.xyz"));
        assert_eq!(combine.correction_path, PathBuf::from("corr.xyz"));
        assert_eq!(combine.output_path, PathBuf::from("free.xyz"));
        assert_eq!(combine.sp_energy_key, "E_ORCA");
        assert_eq!(combine.correction_key, "Gcorr_Gaussian");
        assert_eq!(combine.output_key, "G");
        assert_eq!(
            combine.sp_method_label.as_deref(),
            Some("E_ORCA(wB97M-V/def2-TZVPP/SMD-DCM)")
        );
        assert_eq!(
            combine.correction_method_label.as_deref(),
            Some("Gcorr_Gaussian(PBE0-D3BJ/6-31G(d,p)/IEFPCM-DCM)")
        );
        assert_eq!(combine.align_by.as_deref(), Some("source_frame"));
        assert!(combine.dry_run);

        let mut ensemble = ThermoEnsembleOptions::default();
        cfg.apply_thermo_ensemble(&mut ensemble).unwrap();
        assert_eq!(ensemble.input_path, PathBuf::from("freq.xyz"));
        assert_eq!(ensemble.report_path, Some(PathBuf::from("ensemble.txt")));
        assert_eq!(ensemble.energy_key, "G");
        assert_eq!(ensemble.temperature, 310.0);
        assert!(ensemble.dry_run);

        let mut sample = SampleOptions::default();
        cfg.apply_sample(&mut sample).unwrap();
        assert_eq!(sample.input_path, PathBuf::from("input.xyz"));
        assert_eq!(sample.output_path, PathBuf::from("sampled.xyz"));
        assert_eq!(sample.work_root, Some(PathBuf::from("sample-work")));
        assert_eq!(sample.sample_setup, "export SAMPLE_ROOT=/opt/sample");
        assert_eq!(sample.threads, Some(4));
        assert_eq!(sample.charge, Some(-1));
        assert_eq!(sample.uhf, Some(2));
        assert_eq!(sample.sample_stride, 2);
        assert!(sample.dry_run);
        assert!(sample.resume);
        assert!(sample.keepdir);
        assert_eq!(
            sample.conformers_output_path,
            Some(PathBuf::from("sample-conformers.xyz"))
        );
        assert_eq!(
            sample.rotamers_output_path,
            Some(PathBuf::from("sample-rotamers.xyz"))
        );
        assert_eq!(sample.crest_bin, "crest");
        assert_eq!(sample.crest_setup, "export CREST_HOME=/opt/crest");
        assert_eq!(sample.crest_args, "--gfn2");
        assert_eq!(sample.crest_input, Some(PathBuf::from("crest.toml")));
        assert_eq!(sample.crest_cinp, Some(PathBuf::from("constraints.inp")));
        assert_eq!(sample.crest_fix_atoms.as_deref(), Some("1-2"));
        assert_eq!(sample.crest_constrain_atoms.as_deref(), Some("3,4"));
        assert_eq!(sample.crest_constraint_force_constant, Some(0.7));
        assert_eq!(sample.crest_wall.as_deref(), Some("auto"));
        assert_eq!(sample.crest_wall_atoms.as_deref(), Some("all"));
        assert!(sample.crest_cma);
        assert_eq!(sample.crest_runtype.unwrap().as_str(), "v4");
        assert_eq!(sample.collect.as_str(), "both");
        assert_eq!(sample.ase_python, "sh");
        assert_eq!(sample.ase_setup, "source /opt/conda/etc/profile.d/conda.sh");
        assert_eq!(sample.ase_sample_setup, "conda activate ase-sample");
        assert_eq!(sample.ase_script, Some(PathBuf::from("ase_sampler.sh")));
        assert_eq!(sample.ase_sample_output, "ase-sampled.xyz");
        assert_eq!(sample.ase_args, "--nsteps 20");
        assert_eq!(sample.ase_temperature_kelvin, Some(300.0));
        assert_eq!(sample.ase_timestep_fs, Some(0.5));
        assert_eq!(sample.ase_friction, Some(0.01));
        assert_eq!(sample.ase_model.as_deref(), Some("mace-small"));
        assert_eq!(sample.ase_seed, Some(7));
        assert_eq!(sample.ase_device.as_deref(), Some("cpu"));
    }

    #[test]
    fn resources_section_maps_to_run_backend_scheduler_and_sample_defaults() {
        let cfg = parse_config(
            r#"
            [resources]
            jobs = 12
            cores_per_job = 6
            max_queue_jobs = 3
            memory_per_job = "10G"
            walltime = "01:30:00"

            [run]
            backend = "orca"

            [sample]
            engine = "crest"
            "#,
        )
        .unwrap();

        let mut run = RunOptions::default();
        cfg.apply_run(&mut run).unwrap();
        assert_eq!(run.jobs, 12);
        assert_eq!(run.xtb_parallel, None);
        assert_eq!(run.orca_pal, Some(6));
        assert_eq!(run.gaussian_nprocshared, None);
        assert_eq!(run.scheduler_cpus_per_task, Some(6));
        assert_eq!(run.scheduler_array_throttle, Some(3));
        assert_eq!(run.scheduler_mem.as_deref(), Some("10G"));
        assert_eq!(run.scheduler_time.as_deref(), Some("01:30:00"));

        let mut sample = SampleOptions::default();
        cfg.apply_sample(&mut sample).unwrap();
        assert_eq!(sample.threads, Some(6));
    }

    #[test]
    fn resources_section_rejects_conflicting_legacy_parallel_keys() {
        let cfg = parse_config(
            r#"
            [resources]
            cores_per_job = 8

            [run]
            backend = "orca"

            [orca]
            pal = 4
            "#,
        )
        .unwrap();

        let mut run = RunOptions::default();
        let error = cfg.apply_run(&mut run).unwrap_err();
        assert!(error.to_string().contains("[resources].cores_per_job"));
        assert!(error.to_string().contains("[orca].pal|nprocs|parallel"));
    }

    #[test]
    fn backend_resource_sections_override_global_defaults() {
        let cfg = parse_config(
            r#"
            [resources]
            jobs = 8
            cores_per_job = 4
            max_queue_jobs = 12
            memory_per_job = "8G"
            walltime = "01:00:00"

            [resources.orca]
            jobs = 2
            cores_per_job = 16
            max_queue_jobs = 3
            memory_per_job = "24G"
            walltime = "06:00:00"

            [xtb]
            parallel = 2

            [run]
            backend = "orca"
            "#,
        )
        .unwrap();

        let mut run = RunOptions::default();
        cfg.apply_run(&mut run).unwrap();
        assert_eq!(run.jobs, 2);
        assert_eq!(run.xtb_parallel, Some(2));
        assert_eq!(run.orca_pal, Some(16));
        assert_eq!(run.gaussian_nprocshared, None);
        assert_eq!(run.scheduler_cpus_per_task, Some(16));
        assert_eq!(run.scheduler_array_throttle, Some(3));
        assert_eq!(run.scheduler_mem.as_deref(), Some("24G"));
        assert_eq!(run.scheduler_time.as_deref(), Some("06:00:00"));
    }

    #[test]
    fn sample_resource_sections_override_global_defaults() {
        let cfg = parse_config(
            r#"
            [resources]
            cores_per_job = 4

            [resources.crest]
            cores_per_job = 10

            [sample]
            engine = "crest"
            "#,
        )
        .unwrap();

        let mut sample = SampleOptions::default();
        cfg.apply_sample(&mut sample).unwrap();
        assert_eq!(sample.threads, Some(10));
    }

    #[test]
    fn strips_comments_outside_strings() {
        let cfg = parse_config(
            r#"
            [run]
            command = "echo # not a comment" # comment
            "#,
        )
        .unwrap();
        assert_eq!(
            cfg.string("run", &["command"]).unwrap(),
            Some("echo # not a comment".to_string())
        );
    }

    #[test]
    fn parses_multiline_setup_strings() {
        let cfg = parse_config(
            r#"
            [run]
            setup = '''
            export SAYUKI_COMMON_HOME=/opt/sayuki-common
            export PATH="$SAYUKI_COMMON_HOME/bin:$PATH"
            '''

            [orca]
            setup = '''
            export ORCA_HOME=/opt/orca-6
            export PATH="$ORCA_HOME:$PATH"
            export LD_LIBRARY_PATH="$ORCA_HOME:$LD_LIBRARY_PATH"
            '''
            bin = "$ORCA_HOME/orca"

            [gaussian]
            before_run = """
            export GAUSSIAN_ROOT=/opt/gaussian
            source "$GAUSSIAN_ROOT/g16/bsd/g16.profile"
            """

            [sample]
            setup = '''
            export SAMPLE_HOME=/opt/sample
            '''

            [crest]
            setup = '''
            export CREST_HOME=/opt/crest
            '''

            [ase_sample]
            setup = '''
            conda activate ase-cpu
            '''
            "#,
        )
        .unwrap();

        let mut run = RunOptions::default();
        cfg.apply_run(&mut run).unwrap();
        assert!(run
            .command_setup
            .trim_start()
            .starts_with("export SAYUKI_COMMON_HOME"));
        assert!(run.command_setup.contains("$SAYUKI_COMMON_HOME/bin:$PATH"));
        assert!(run.orca_setup.trim_start().starts_with("export ORCA_HOME"));
        assert!(run.orca_setup.contains("LD_LIBRARY_PATH"));
        assert_eq!(run.orca_bin, "$ORCA_HOME/orca");
        assert!(run
            .gaussian_setup
            .trim_start()
            .starts_with("export GAUSSIAN_ROOT"));
        assert!(run.gaussian_setup.contains("g16.profile"));

        let mut sample = SampleOptions::default();
        cfg.apply_sample(&mut sample).unwrap();
        assert!(sample
            .sample_setup
            .trim_start()
            .starts_with("export SAMPLE_HOME"));
        assert!(sample
            .crest_setup
            .trim_start()
            .starts_with("export CREST_HOME"));
        assert!(sample
            .ase_sample_setup
            .trim_start()
            .starts_with("conda activate ase-cpu"));
    }
}
