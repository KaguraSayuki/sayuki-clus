use super::SayukiConfig;
use crate::thermo::{
    parse_thermo_engine, parse_thermo_model, parse_thermo_standard_state_setting,
    ThermoCombineOptions, ThermoEnsembleOptions, ThermoOptions, ThermoStandardState,
};
use sayuki_core::Result;

// Thermochemistry config keeps the normal RRHO/qRRHO, high-level correction
// combine, and ensemble report paths together because they share the [thermo]
// section and several aliases. Keep source-frame alignment and standard-state
// shortcuts here so the thermo engines receive explicit, already-normalized
// options.
impl SayukiConfig {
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
        if let Some(value) = self.path("thermo", &["work_dir", "workdir", "work_root"])? {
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
            options.symmetry_number = Some(value);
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
            options.temperature = Some(value);
        }
        if let Some(value) = self.bool("thermo", &["dry_run", "dry-run"])? {
            options.dry_run = value;
        }
        Ok(())
    }
}
