use super::{resources, SayukiConfig};
use crate::sample::{
    parse_crest_runtype, parse_sample_collect, parse_sample_engine, SampleEngine, SampleOptions,
};
use sayuki_core::Result;

// Sampling config has three intentionally overlapping layers: generic
// [sample] values, shared [ase] bridge defaults, and ASE-MD-specific
// [ase_sample] overrides. Keep the order in this module stable so old task
// files continue to resolve aliases and bridge metadata the same way.
impl SayukiConfig {
    /// Memory and walltime for a stage job, as (memory, walltime).
    pub fn sample_job_limits(
        &self,
        engine: SampleEngine,
    ) -> Result<(Option<String>, Option<String>)> {
        resources::sample_job_limits(self, engine)
    }

    pub fn apply_sample(&self, options: &mut SampleOptions) -> Result<()> {
        self.apply_sample_config(options, true)
    }

    // Sampling uses the same staged resource application as run commands. All
    // normal and engine-native config remains config-first; only the resource
    // overlay waits until the regular CLI parser has selected the final engine.
    pub fn apply_sample_without_resources(&self, options: &mut SampleOptions) -> Result<()> {
        self.apply_sample_config(options, false)
    }

    pub fn apply_sample_active_resources(&self, options: &mut SampleOptions) -> Result<()> {
        resources::apply_to_sample(self, options)
    }

    fn apply_sample_config(
        &self,
        options: &mut SampleOptions,
        include_resources: bool,
    ) -> Result<()> {
        if let Some(value) = self.path("sample", &["input", "input_path"])? {
            options.input_path = value;
        }
        if let Some(value) = self.path("sample", &["output", "output_path"])? {
            options.output_path = value;
        }
        if let Some(value) = self.path("sample", &["work_dir", "workdir", "work_root"])? {
            options.work_root = Some(value);
        }
        if let Some(value) = self.string("sample", &["engine"])? {
            options.engine = parse_sample_engine(&value)?;
        }
        if let Some(value) = self.string("sample", &["setup", "before_run"])? {
            options.sample_setup = value;
        }
        if include_resources {
            resources::apply_to_sample(self, options)?;
        }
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
        if let Some(value) = self.usize(
            "crest",
            &[
                "mtd_routes",
                "routes",
                "mtd_runs",
                "mtd_trajectories",
                "trajectories",
            ],
        )? {
            options.crest_mtd_routes = Some(value);
        }
        if let Some(value) = self.usize(
            "crest",
            &[
                "threads_per_route",
                "cores_per_route",
                "cpus_per_route",
                "mtd_threads",
                "mtd_cores",
            ],
        )? {
            options.crest_threads_per_route = Some(value);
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
}
