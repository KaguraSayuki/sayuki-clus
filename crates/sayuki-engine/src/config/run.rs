use super::{resources, SayukiConfig};
use crate::run::{
    parse_frame_list, parse_run_scheduler, parse_run_scheduler_mode, EnergyUnit, RunBackend,
    RunOptions,
};
use sayuki_core::{Result, SayukiError};

// The run section application code stays hand-written because SayukiClus has
// a compatibility contract around legacy aliases and config-first precedence.
// Keep backend-specific option mapping here; command construction and execution
// remain in run/backend modules.
impl SayukiConfig {
    pub fn apply_run(&self, options: &mut RunOptions) -> Result<()> {
        self.apply_run_config(options, true)
    }

    // CLI commands use a two-stage application: ordinary and backend-native
    // config first, then their one normal CLI parse, then active resources.
    // Delaying only resources lets the normal parser determine the final
    // backend without scanning raw argument tokens or weakening config-first
    // precedence for any other setting.
    pub fn apply_run_without_resources(&self, options: &mut RunOptions) -> Result<()> {
        self.apply_run_config(options, false)
    }

    pub fn apply_run_active_resources(&self, options: &mut RunOptions) -> Result<()> {
        resources::apply_to_run(self, options)
    }

    fn apply_run_config(&self, options: &mut RunOptions, include_resources: bool) -> Result<()> {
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
        if let Some(value) = self.path("run", &["work_dir", "workdir", "work_root"])? {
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

        self.apply_scheduler(options)?;
        if include_resources {
            resources::apply_to_run(self, options)?;
        }
        self.apply_xtb(options)?;
        self.apply_orca(options)?;
        self.apply_gaussian(options)?;
        self.apply_mopac(options)?;
        self.apply_ase(options)?;
        self.apply_maple(options)?;
        self.apply_openbabel(options)?;
        Ok(())
    }

    fn apply_scheduler(&self, options: &mut RunOptions) -> Result<()> {
        if let Some(value) = self.string("scheduler", &["kind", "type", "scheduler"])? {
            options.scheduler = parse_run_scheduler(&value)?;
        }
        if let Some(value) = self.string("scheduler", &["mode", "strategy", "execution_mode"])? {
            options.scheduler_mode = parse_run_scheduler_mode(&value)?;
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
        if let Some(value) = self.string("xtb", &["method", "model"])? {
            options.xtb_method = Some(value);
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
