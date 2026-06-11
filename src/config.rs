use crate::isostat::{
    parse_atom_exclusion, parse_atom_selection, parse_dihedral_selection, parse_isostat_mode,
    IsostatOptions, TopologyMode,
};
use crate::thermo::{
    parse_thermo_engine, parse_thermo_model, parse_thermo_standard_state_setting,
    ThermoCombineOptions, ThermoEnsembleOptions, ThermoOptions, ThermoStandardState,
};
use crate::{Result, SayukiError};
use parser::{parse_config, ConfigValue};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

mod generate;
mod parser;
mod resources;
mod run;
mod sample;

#[derive(Clone, Debug, Default)]
pub struct SayukiConfig {
    sections: HashMap<String, HashMap<String, ConfigValue>>,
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

fn typed_error(section: &str, keys: &[&str], expected: &str, message: String) -> SayukiError {
    SayukiError::new(format!(
        "[{}].{} expects {}; {}",
        section,
        keys.first().unwrap_or(&"<unknown>"),
        expected,
        message
    ))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::{EnergyUnit, RunBackend, RunOptions};
    use crate::sample::SampleOptions;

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
