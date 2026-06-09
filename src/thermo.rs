use crate::xyz::{parse_float, read_xyz, write_xyz, Frame};
use crate::{Result, SayukiError};
use regex::Regex;
use std::cmp::Ordering;
use std::f64::consts::PI;
use std::fs;
use std::path::PathBuf;

const ATM_TO_PA: f64 = 101_325.0;
const AMU_TO_KG: f64 = 1.660_539_066_60e-27;
const AMU_A2_TO_KG_M2: f64 = 1.660_539_066_60e-47;
const BOLTZMANN: f64 = 1.380_649e-23;
const PLANCK: f64 = 6.626_070_15e-34;
const GAS_CONSTANT: f64 = 8.314_462_618_153_24;
const HARTREE_J_MOL: f64 = 2_625_499.639_479_9;
const WAVENUMBER_TO_KELVIN: f64 = 1.438_776_877_503_933_8;
const SPEED_OF_LIGHT: f64 = 299_792_458.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThermoEngine {
    Orca,
    Gaussian,
}

impl ThermoEngine {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Orca => "orca",
            Self::Gaussian => "gaussian",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Orca => "ORCA",
            Self::Gaussian => "Gaussian",
        }
    }
}

pub fn parse_thermo_engine(raw: &str) -> Result<ThermoEngine> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "orca" | "orca-freq" | "orca-frequency" => Ok(ThermoEngine::Orca),
        "gaussian" | "g16" | "g09" | "gaussian-freq" | "gaussian-frequency" => {
            Ok(ThermoEngine::Gaussian)
        }
        _ => Err(SayukiError::new(format!(
            "unknown thermo engine {}; supported engines: orca, gaussian",
            raw
        ))),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThermoModel {
    Rrho,
    Qrrho,
}

impl ThermoModel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rrho => "rrho",
            Self::Qrrho => "qrrho",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Rrho => "RRHO",
            Self::Qrrho => "qRRHO-Grimme",
        }
    }
}

pub fn parse_thermo_model(raw: &str) -> Result<ThermoModel> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "rrho" | "harmonic" | "standard" => Ok(ThermoModel::Rrho),
        "qrrho" | "quasi-rrho" | "quasirrho" | "grimme" | "grimme-qrrho" => Ok(ThermoModel::Qrrho),
        _ => Err(SayukiError::new(format!(
            "unknown thermo model {}; supported models: rrho, qrrho",
            raw
        ))),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThermoStandardState {
    Gas,
    Molar,
}

impl ThermoStandardState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Gas => "gas",
            Self::Molar => "molar",
        }
    }
}

pub fn parse_thermo_standard_state(raw: &str) -> Result<ThermoStandardState> {
    match raw.trim().to_ascii_lowercase().replace('_', "-").as_str() {
        "gas" | "atm" | "1atm" | "1-atm" | "pressure" | "pressure-standard" => {
            Ok(ThermoStandardState::Gas)
        }
        "molar" | "solution" | "concentration" | "1m" | "1-m" | "1mol/l" | "1mol-l" => {
            Ok(ThermoStandardState::Molar)
        }
        _ => Err(SayukiError::new(format!(
            "unknown thermo standard state {}; supported states: gas, molar",
            raw
        ))),
    }
}

#[derive(Clone, Debug)]
pub struct ThermoOptions {
    pub engine: ThermoEngine,
    pub model: ThermoModel,
    pub standard_state: ThermoStandardState,
    pub input_path: PathBuf,
    pub output_path: PathBuf,
    pub work_root: PathBuf,
    pub log_pattern: Option<String>,
    pub temperature: f64,
    pub pressure_atm: f64,
    pub frequency_scale: f64,
    pub frequency_floor_cm: f64,
    pub qrrho_cutoff_cm: f64,
    pub qrrho_alpha: f64,
    pub concentration_molar: f64,
    pub symmetry_number: usize,
    pub dry_run: bool,
}

impl Default for ThermoOptions {
    fn default() -> Self {
        Self {
            engine: ThermoEngine::Orca,
            model: ThermoModel::Rrho,
            standard_state: ThermoStandardState::Gas,
            input_path: PathBuf::from("outputs/isomers.orca-freq.xyz"),
            output_path: PathBuf::from("outputs/isomers.free-energy.xyz"),
            work_root: PathBuf::from(".sayukiclus/orca-freq"),
            log_pattern: None,
            temperature: 298.15,
            pressure_atm: 1.0,
            frequency_scale: 1.0,
            frequency_floor_cm: 0.0,
            qrrho_cutoff_cm: 100.0,
            qrrho_alpha: 4.0,
            concentration_molar: 1.0,
            symmetry_number: 1,
            dry_run: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThermoLogData {
    pub electronic_energy_hartree: Option<f64>,
    pub frequencies_cm: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThermoProperties {
    pub electronic_energy_hartree: f64,
    pub zpe_hartree: f64,
    pub u_correction_hartree: f64,
    pub h_correction_hartree: f64,
    pub g_correction_hartree: f64,
    pub u_hartree: f64,
    pub h_hartree: f64,
    pub g_hartree: f64,
    pub standard_state_correction_hartree: f64,
    pub entropy_j_mol_k: f64,
    pub total_frequency_count: usize,
    pub imaginary_frequency_count: usize,
    pub positive_frequency_count: usize,
    pub used_frequency_count: usize,
    pub qrrho_frequency_count: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThermoFrameResult {
    pub index: usize,
    pub log_path: PathBuf,
    pub properties: ThermoProperties,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThermoRunResult {
    pub input_path: PathBuf,
    pub output_path: PathBuf,
    pub frame_count: usize,
    pub dry_run: bool,
    pub frames: Vec<ThermoFrameResult>,
}

pub fn run_thermo(options: &ThermoOptions) -> Result<ThermoRunResult> {
    validate_options(options)?;
    let frames = read_xyz(&options.input_path, None)?;
    let mut outputs = Vec::with_capacity(frames.len());
    let mut results = Vec::with_capacity(frames.len());

    for frame in frames {
        let log_index = log_index_for_frame(&frame);
        let log_path = resolve_log_path(options, log_index)?;
        let log_text = fs::read_to_string(&log_path).map_err(|err| {
            SayukiError::new(format!("failed to read {}: {}", log_path.display(), err))
        })?;
        let log = parse_thermo_log(options.engine, &log_text)?;
        let properties = calculate_rrho(&frame, &log, options)?;
        let mut output_frame = frame.clone();
        output_frame.energy_hartree = Some(properties.g_hartree);
        output_frame.comment = thermo_comment(&frame.comment, &properties, options);
        results.push(ThermoFrameResult {
            index: log_index,
            log_path,
            properties,
        });
        outputs.push((output_frame, None));
    }

    if !options.dry_run {
        write_xyz(&options.output_path, &outputs)?;
    }

    Ok(ThermoRunResult {
        input_path: options.input_path.clone(),
        output_path: options.output_path.clone(),
        frame_count: outputs.len(),
        dry_run: options.dry_run,
        frames: results,
    })
}

pub fn run_orca_thermo(options: &ThermoOptions) -> Result<ThermoRunResult> {
    let mut options = options.clone();
    options.engine = ThermoEngine::Orca;
    run_thermo(&options)
}

fn validate_options(options: &ThermoOptions) -> Result<()> {
    if options.temperature <= 0.0 {
        return Err(SayukiError::new("thermo temperature must be positive"));
    }
    if options.pressure_atm <= 0.0 {
        return Err(SayukiError::new("thermo pressure must be positive"));
    }
    if options.frequency_scale <= 0.0 {
        return Err(SayukiError::new("thermo frequency scale must be positive"));
    }
    if options.frequency_floor_cm < 0.0 {
        return Err(SayukiError::new(
            "thermo frequency floor cannot be negative",
        ));
    }
    if options.qrrho_cutoff_cm < 0.0 {
        return Err(SayukiError::new("thermo qRRHO cutoff cannot be negative"));
    }
    if options.qrrho_alpha <= 0.0 {
        return Err(SayukiError::new("thermo qRRHO alpha must be positive"));
    }
    if options.concentration_molar <= 0.0 {
        return Err(SayukiError::new("thermo concentration must be positive"));
    }
    if options.symmetry_number == 0 {
        return Err(SayukiError::new("thermo symmetry number must be positive"));
    }
    Ok(())
}

pub fn parse_thermo_log(engine: ThermoEngine, text: &str) -> Result<ThermoLogData> {
    match engine {
        ThermoEngine::Orca => parse_orca_thermo_log(text),
        ThermoEngine::Gaussian => parse_gaussian_thermo_log(text),
    }
}

pub fn parse_orca_thermo_log(text: &str) -> Result<ThermoLogData> {
    let energy_re = Regex::new(&format!(
        r"FINAL\s+SINGLE\s+POINT\s+ENERGY\s+({})",
        crate::xyz::FLOAT_PATTERN
    ))?;
    let electronic_energy_hartree = energy_re
        .captures_iter(text)
        .filter_map(|caps| caps.get(1))
        .filter_map(|matched| parse_float(matched.as_str()).ok())
        .last();

    let freq_re = Regex::new(&format!(
        r"^\s*\d+\s*:\s*({})\s*cm\*\*-1",
        crate::xyz::FLOAT_PATTERN
    ))?;
    let mut frequencies_cm = Vec::new();
    let mut in_vibrational_block = false;
    for line in text.lines() {
        if line.contains("VIBRATIONAL FREQUENCIES") {
            in_vibrational_block = true;
            continue;
        }
        if in_vibrational_block
            && (line.contains("NORMAL MODES")
                || line.contains("THERMOCHEMISTRY")
                || line.contains("IR SPECTRUM"))
        {
            break;
        }
        if !in_vibrational_block {
            continue;
        }
        if let Some(caps) = freq_re.captures(line) {
            frequencies_cm.push(parse_float(caps.get(1).unwrap().as_str())?);
        }
    }

    if frequencies_cm.is_empty() {
        for caps in freq_re.captures_iter(text) {
            frequencies_cm.push(parse_float(caps.get(1).unwrap().as_str())?);
        }
    }

    if frequencies_cm.is_empty() {
        return Err(SayukiError::new(
            "ORCA thermo log has no vibrational frequencies",
        ));
    }

    Ok(ThermoLogData {
        electronic_energy_hartree,
        frequencies_cm,
    })
}

pub fn parse_gaussian_thermo_log(text: &str) -> Result<ThermoLogData> {
    let energy_re = Regex::new(&format!(
        r"(?i)(?:SCF\s+Done:\s+E\([^)]+\)\s*=|EUMP[23]\s*=|UMP4\([^)]*\)\s*=|\bMP5\s*=|E\(CORR\)\s*=|CCSD\(T\)\s*=|Total\s+Energy,\s*E\(TD-HF/TD-DFT\)\s*=)\s*({})",
        crate::xyz::FLOAT_PATTERN
    ))?;
    let electronic_energy_hartree = energy_re
        .captures_iter(text)
        .filter_map(|caps| caps.get(1))
        .filter_map(|matched| parse_float(matched.as_str()).ok())
        .last();

    let frequency_line_re = Regex::new(r"(?i)^\s*Frequencies\s+--\s+(.+)$")?;
    let value_re = Regex::new(crate::xyz::FLOAT_PATTERN)?;
    let mut frequencies_cm = Vec::new();
    for line in text.lines() {
        let Some(caps) = frequency_line_re.captures(line) else {
            continue;
        };
        let values = caps.get(1).map(|matched| matched.as_str()).unwrap_or("");
        for value in value_re.find_iter(values) {
            frequencies_cm.push(parse_float(value.as_str())?);
        }
    }

    if frequencies_cm.is_empty() {
        return Err(SayukiError::new(
            "Gaussian thermo log has no vibrational frequencies",
        ));
    }

    Ok(ThermoLogData {
        electronic_energy_hartree,
        frequencies_cm,
    })
}

pub fn calculate_rrho(
    frame: &Frame,
    log: &ThermoLogData,
    options: &ThermoOptions,
) -> Result<ThermoProperties> {
    let electronic_energy_hartree = log
        .electronic_energy_hartree
        .or(frame.energy_hartree)
        .ok_or_else(|| {
            SayukiError::new("thermo requires electronic energy from frequency log or XYZ")
        })?;
    let mass_amu = molecular_mass_amu(frame)?;
    let moments = principal_moments_amu_a2(frame)?;
    let t = options.temperature;
    let pressure_pa = options.pressure_atm * ATM_TO_PA;

    let (u_rot, s_rot) = rotational_terms(t, options.symmetry_number, &moments);
    let mean_moment = mean_positive_moment_amu_a2(&moments);
    let u_trans = 1.5 * GAS_CONSTANT * t;
    let h_trans = u_trans + GAS_CONSTANT * t;
    let s_trans = translational_entropy(mass_amu, t, pressure_pa);

    let positive = log
        .frequencies_cm
        .iter()
        .copied()
        .filter(|freq| *freq > 0.0)
        .collect::<Vec<_>>();
    let imaginary_frequency_count = log
        .frequencies_cm
        .iter()
        .filter(|freq| **freq < 0.0)
        .count();
    if positive.is_empty() {
        return Err(SayukiError::new(
            "thermo requires at least one positive vibrational frequency",
        ));
    }

    let mut zpe = 0.0;
    let mut u_vib = 0.0;
    let mut s_vib = 0.0;
    let mut qrrho_frequency_count = 0usize;
    for raw_freq in &positive {
        let effective_freq = (raw_freq * options.frequency_scale).max(options.frequency_floor_cm);
        let theta = WAVENUMBER_TO_KELVIN * effective_freq;
        let x = theta / t;
        zpe += 0.5 * GAS_CONSTANT * theta;
        u_vib += GAS_CONSTANT * theta / expm1_safe(x);
        let harmonic_entropy = GAS_CONSTANT * (x / expm1_safe(x) - ln_one_minus_exp_neg(x));
        s_vib += match options.model {
            ThermoModel::Rrho => harmonic_entropy,
            ThermoModel::Qrrho => {
                let weight = qrrho_harmonic_weight(
                    effective_freq,
                    options.qrrho_cutoff_cm,
                    options.qrrho_alpha,
                );
                if weight < 0.999 {
                    qrrho_frequency_count += 1;
                }
                let rotor_entropy = qrrho_free_rotor_entropy(effective_freq, t, mean_moment);
                weight * harmonic_entropy + (1.0 - weight) * rotor_entropy
            }
        };
    }

    let u_corr_j_mol = u_trans + u_rot + zpe + u_vib;
    let h_corr_j_mol = h_trans + u_rot + zpe + u_vib;
    let entropy = s_trans + s_rot + s_vib;
    let standard_state_correction_j_mol = standard_state_correction_j_mol(options);
    let g_corr_j_mol = h_corr_j_mol - t * entropy + standard_state_correction_j_mol;

    Ok(ThermoProperties {
        electronic_energy_hartree,
        zpe_hartree: zpe / HARTREE_J_MOL,
        u_correction_hartree: u_corr_j_mol / HARTREE_J_MOL,
        h_correction_hartree: h_corr_j_mol / HARTREE_J_MOL,
        g_correction_hartree: g_corr_j_mol / HARTREE_J_MOL,
        u_hartree: electronic_energy_hartree + u_corr_j_mol / HARTREE_J_MOL,
        h_hartree: electronic_energy_hartree + h_corr_j_mol / HARTREE_J_MOL,
        g_hartree: electronic_energy_hartree + g_corr_j_mol / HARTREE_J_MOL,
        standard_state_correction_hartree: standard_state_correction_j_mol / HARTREE_J_MOL,
        entropy_j_mol_k: entropy,
        total_frequency_count: log.frequencies_cm.len(),
        imaginary_frequency_count,
        positive_frequency_count: positive.len(),
        used_frequency_count: positive.len(),
        qrrho_frequency_count,
    })
}

fn log_index_for_frame(frame: &Frame) -> usize {
    frame
        .metadata
        .get("source_frame")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(frame.source_index)
}

fn resolve_log_path(options: &ThermoOptions, index: usize) -> Result<PathBuf> {
    if let Some(pattern) = &options.log_pattern {
        return Ok(PathBuf::from(render_log_pattern(pattern, index)));
    }
    Ok(options
        .work_root
        .join(format!("frame_{index:06}"))
        .join("run.log"))
}

fn render_log_pattern(pattern: &str, index: usize) -> String {
    pattern
        .replace("{index:06}", &format!("{index:06}"))
        .replace("{source_index:06}", &format!("{index:06}"))
        .replace("{frame:06}", &format!("{index:06}"))
        .replace("{index}", &index.to_string())
        .replace("{source_index}", &index.to_string())
        .replace("{frame}", &index.to_string())
}

fn thermo_comment(comment: &str, properties: &ThermoProperties, options: &ThermoOptions) -> String {
    let remove_keys = [
        "ZPE=",
        "Ucorr=",
        "Hcorr=",
        "Gcorr=",
        "U=",
        "H=",
        "G=",
        "Gstdcorr=",
        "S=",
        "T=",
        "P=",
        "standard_state=",
        "concentration_m=",
        "freq_scale=",
        "freq_floor=",
        "freq_total=",
        "freq_positive=",
        "freq_used=",
        "imag_freqs=",
        "qrrho_freqs=",
        "qrrho_cutoff=",
        "qrrho_alpha=",
        "thermo_source=",
        "thermo_engine=",
        "thermo_model=",
    ];
    let mut tokens = comment
        .split_whitespace()
        .filter(|token| !remove_keys.iter().any(|key| token.starts_with(key)))
        .map(|item| item.to_string())
        .collect::<Vec<_>>();
    tokens.extend([
        format!("ZPE={:.12}", properties.zpe_hartree),
        format!("Ucorr={:.12}", properties.u_correction_hartree),
        format!("Hcorr={:.12}", properties.h_correction_hartree),
        format!("Gcorr={:.12}", properties.g_correction_hartree),
        format!("U={:.12}", properties.u_hartree),
        format!("H={:.12}", properties.h_hartree),
        format!("G={:.12}", properties.g_hartree),
        format!(
            "Gstdcorr={:.12}",
            properties.standard_state_correction_hartree
        ),
        format!("S={:.6}", properties.entropy_j_mol_k),
        format!("T={:.2}", options.temperature),
        format!("P={:.6}", options.pressure_atm),
        format!("standard_state={}", options.standard_state.as_str()),
        format!("concentration_m={:.6}", options.concentration_molar),
        format!("freq_scale={:.6}", options.frequency_scale),
        format!("freq_floor={:.3}", options.frequency_floor_cm),
        format!("freq_total={}", properties.total_frequency_count),
        format!("freq_positive={}", properties.positive_frequency_count),
        format!("freq_used={}", properties.used_frequency_count),
        format!("imag_freqs={}", properties.imaginary_frequency_count),
    ]);
    if options.model == ThermoModel::Qrrho {
        tokens.push(format!("qrrho_freqs={}", properties.qrrho_frequency_count));
        tokens.push(format!("qrrho_cutoff={:.3}", options.qrrho_cutoff_cm));
        tokens.push(format!("qrrho_alpha={:.3}", options.qrrho_alpha));
    }
    tokens.extend([
        "thermo_source=sayukiclus-thermo".to_string(),
        format!("thermo_engine={}", options.engine.as_str()),
        format!("thermo_model={}", options.model.as_str()),
    ]);
    tokens.join(" ")
}

fn translational_entropy(mass_amu: f64, temperature: f64, pressure_pa: f64) -> f64 {
    let mass_kg = mass_amu * AMU_TO_KG;
    let factor = ((2.0 * PI * mass_kg * BOLTZMANN * temperature) / (PLANCK * PLANCK)).powf(1.5)
        * BOLTZMANN
        * temperature
        / pressure_pa;
    GAS_CONSTANT * (factor.ln() + 2.5)
}

fn standard_state_correction_j_mol(options: &ThermoOptions) -> f64 {
    match options.standard_state {
        ThermoStandardState::Gas => 0.0,
        ThermoStandardState::Molar => {
            let concentration_mol_m3 = options.concentration_molar * 1000.0;
            let pressure_pa = options.pressure_atm * ATM_TO_PA;
            GAS_CONSTANT
                * options.temperature
                * (concentration_mol_m3 * GAS_CONSTANT * options.temperature / pressure_pa).ln()
        }
    }
}

fn rotational_terms(
    temperature: f64,
    symmetry_number: usize,
    moments_amu_a2: &[f64; 3],
) -> (f64, f64) {
    let sigma = symmetry_number as f64;
    if moments_amu_a2.iter().all(|moment| *moment <= 1.0e-8) {
        return (0.0, 0.0);
    }
    let largest = moments_amu_a2[2].max(1.0e-12);
    let linear = moments_amu_a2[0] / largest < 1.0e-4;
    if linear {
        let moment = moments_amu_a2[2] * AMU_A2_TO_KG_M2;
        let theta = PLANCK * PLANCK / (8.0 * PI * PI * BOLTZMANN * moment);
        let entropy = GAS_CONSTANT * ((temperature / (sigma * theta)).ln() + 1.0);
        (GAS_CONSTANT * temperature, entropy)
    } else {
        let theta_product = moments_amu_a2
            .iter()
            .map(|moment| {
                let moment = moment * AMU_A2_TO_KG_M2;
                PLANCK * PLANCK / (8.0 * PI * PI * BOLTZMANN * moment)
            })
            .product::<f64>();
        let entropy = GAS_CONSTANT
            * ((PI.sqrt() * temperature.powf(1.5) / (sigma * theta_product.sqrt())).ln() + 1.5);
        (1.5 * GAS_CONSTANT * temperature, entropy)
    }
}

fn mean_positive_moment_amu_a2(moments_amu_a2: &[f64; 3]) -> f64 {
    let mut sum = 0.0;
    let mut count = 0usize;
    for moment in moments_amu_a2 {
        if *moment > 1.0e-8 {
            sum += moment;
            count += 1;
        }
    }
    if count == 0 {
        return 1.0;
    }
    sum / count as f64
}

fn qrrho_harmonic_weight(freq_cm: f64, cutoff_cm: f64, alpha: f64) -> f64 {
    if cutoff_cm <= 0.0 {
        return 1.0;
    }
    if freq_cm <= 0.0 {
        return 0.0;
    }
    1.0 / (1.0 + (cutoff_cm / freq_cm).powf(alpha))
}

fn qrrho_free_rotor_entropy(freq_cm: f64, temperature: f64, mean_moment_amu_a2: f64) -> f64 {
    let freq_hz = (freq_cm * 100.0 * SPEED_OF_LIGHT).max(1.0e-12);
    let mode_moment = PLANCK / (8.0 * PI * PI * freq_hz);
    let molecular_moment = mean_moment_amu_a2.max(1.0e-12) * AMU_A2_TO_KG_M2;
    let reduced_moment = mode_moment * molecular_moment / (mode_moment + molecular_moment);
    let argument =
        (8.0 * PI * PI * PI * reduced_moment * BOLTZMANN * temperature) / (PLANCK * PLANCK);
    GAS_CONSTANT * (0.5 + argument.max(1.0e-300).sqrt().ln())
}

fn expm1_safe(x: f64) -> f64 {
    if x > 700.0 {
        f64::INFINITY
    } else {
        x.exp_m1()
    }
}

fn ln_one_minus_exp_neg(x: f64) -> f64 {
    if x > 700.0 {
        0.0
    } else {
        (1.0 - (-x).exp()).ln()
    }
}

fn molecular_mass_amu(frame: &Frame) -> Result<f64> {
    frame
        .atoms
        .iter()
        .map(|atom| atomic_mass_amu(&atom.symbol))
        .try_fold(0.0, |acc, mass| Ok(acc + mass?))
}

fn principal_moments_amu_a2(frame: &Frame) -> Result<[f64; 3]> {
    let masses = frame
        .atoms
        .iter()
        .map(|atom| atomic_mass_amu(&atom.symbol))
        .collect::<Result<Vec<_>>>()?;
    let total_mass = masses.iter().sum::<f64>();
    if total_mass <= 0.0 {
        return Err(SayukiError::new("thermo frame has zero mass"));
    }
    let mut center = [0.0; 3];
    for (atom, mass) in frame.atoms.iter().zip(&masses) {
        center[0] += mass * atom.x;
        center[1] += mass * atom.y;
        center[2] += mass * atom.z;
    }
    center[0] /= total_mass;
    center[1] /= total_mass;
    center[2] /= total_mass;

    let mut tensor = [[0.0; 3]; 3];
    for (atom, mass) in frame.atoms.iter().zip(&masses) {
        let x = atom.x - center[0];
        let y = atom.y - center[1];
        let z = atom.z - center[2];
        tensor[0][0] += mass * (y * y + z * z);
        tensor[1][1] += mass * (x * x + z * z);
        tensor[2][2] += mass * (x * x + y * y);
        tensor[0][1] -= mass * x * y;
        tensor[0][2] -= mass * x * z;
        tensor[1][2] -= mass * y * z;
    }
    tensor[1][0] = tensor[0][1];
    tensor[2][0] = tensor[0][2];
    tensor[2][1] = tensor[1][2];
    symmetric_eigenvalues_3x3(tensor)
}

fn symmetric_eigenvalues_3x3(mut matrix: [[f64; 3]; 3]) -> Result<[f64; 3]> {
    for _ in 0..64 {
        let mut p = 0usize;
        let mut q = 1usize;
        let mut max = matrix[0][1].abs();
        for &(i, j) in &[(0usize, 2usize), (1usize, 2usize)] {
            if matrix[i][j].abs() > max {
                max = matrix[i][j].abs();
                p = i;
                q = j;
            }
        }
        if max < 1.0e-12 {
            let mut values = [matrix[0][0], matrix[1][1], matrix[2][2]];
            values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
            for value in &mut values {
                if value.abs() < 1.0e-10 {
                    *value = 0.0;
                }
            }
            return Ok(values);
        }
        let app = matrix[p][p];
        let aqq = matrix[q][q];
        let apq = matrix[p][q];
        let tau = (aqq - app) / (2.0 * apq);
        let sign = if tau >= 0.0 { 1.0 } else { -1.0 };
        let t = sign / (tau.abs() + (1.0 + tau * tau).sqrt());
        let c = 1.0 / (1.0 + t * t).sqrt();
        let s = t * c;

        matrix[p][p] = app - t * apq;
        matrix[q][q] = aqq + t * apq;
        matrix[p][q] = 0.0;
        matrix[q][p] = 0.0;
        for r in [0usize, 1, 2] {
            if r == p || r == q {
                continue;
            }
            let arp = matrix[r][p];
            let arq = matrix[r][q];
            matrix[r][p] = c * arp - s * arq;
            matrix[p][r] = matrix[r][p];
            matrix[r][q] = s * arp + c * arq;
            matrix[q][r] = matrix[r][q];
        }
    }
    Err(SayukiError::new("failed to diagonalize inertia tensor"))
}

fn normalize_symbol(raw: &str) -> String {
    let mut chars = raw.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out = first.to_ascii_uppercase().to_string();
    for ch in chars {
        out.push(ch.to_ascii_lowercase());
    }
    out
}

fn atomic_mass_amu(symbol: &str) -> Result<f64> {
    let symbol = normalize_symbol(symbol);
    let mass = match symbol.as_str() {
        "H" => 1.007_84,
        "He" => 4.002_602,
        "Li" => 6.94,
        "Be" => 9.012_183_1,
        "B" => 10.81,
        "C" => 12.011,
        "N" => 14.007,
        "O" => 15.999,
        "F" => 18.998_403_163,
        "Ne" => 20.179_7,
        "Na" => 22.989_769_28,
        "Mg" => 24.305,
        "Al" => 26.981_538_5,
        "Si" => 28.085,
        "P" => 30.973_761_998,
        "S" => 32.06,
        "Cl" => 35.45,
        "Ar" => 39.948,
        "K" => 39.098_3,
        "Ca" => 40.078,
        "Sc" => 44.955_908,
        "Ti" => 47.867,
        "V" => 50.941_5,
        "Cr" => 51.996_1,
        "Mn" => 54.938_044,
        "Fe" => 55.845,
        "Co" => 58.933_194,
        "Ni" => 58.693_4,
        "Cu" => 63.546,
        "Zn" => 65.38,
        "Ga" => 69.723,
        "Ge" => 72.630,
        "As" => 74.921_595,
        "Se" => 78.971,
        "Br" => 79.904,
        "Kr" => 83.798,
        "Rb" => 85.467_8,
        "Sr" => 87.62,
        "Y" => 88.905_84,
        "Zr" => 91.224,
        "Nb" => 92.906_37,
        "Mo" => 95.95,
        "Tc" => 98.0,
        "Ru" => 101.07,
        "Rh" => 102.905_50,
        "Pd" => 106.42,
        "Ag" => 107.868_2,
        "Cd" => 112.414,
        "In" => 114.818,
        "Sn" => 118.710,
        "Sb" => 121.760,
        "Te" => 127.60,
        "I" => 126.904_47,
        "Xe" => 131.293,
        "Cs" => 132.905_451_96,
        "Ba" => 137.327,
        "La" => 138.905_47,
        "Ce" => 140.116,
        "Pr" => 140.907_66,
        "Nd" => 144.242,
        "Sm" => 150.36,
        "Eu" => 151.964,
        "Gd" => 157.25,
        "Tb" => 158.925_35,
        "Dy" => 162.500,
        "Ho" => 164.930_33,
        "Er" => 167.259,
        "Tm" => 168.934_22,
        "Yb" => 173.045,
        "Lu" => 174.966_8,
        "Hf" => 178.49,
        "Ta" => 180.947_88,
        "W" => 183.84,
        "Re" => 186.207,
        "Os" => 190.23,
        "Ir" => 192.217,
        "Pt" => 195.084,
        "Au" => 196.966_569,
        "Hg" => 200.592,
        "Tl" => 204.38,
        "Pb" => 207.2,
        "Bi" => 208.980_40,
        _ => {
            return Err(SayukiError::new(format!(
                "thermo has no atomic mass for element {}",
                symbol
            )))
        }
    };
    Ok(mass)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xyz::Atom;

    fn water_frame() -> Frame {
        Frame {
            atoms: vec![
                Atom {
                    symbol: "O".to_string(),
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                    extra: Vec::new(),
                },
                Atom {
                    symbol: "H".to_string(),
                    x: 0.0,
                    y: 0.757,
                    z: 0.586,
                    extra: Vec::new(),
                },
                Atom {
                    symbol: "H".to_string(),
                    x: 0.0,
                    y: -0.757,
                    z: 0.586,
                    extra: Vec::new(),
                },
            ],
            comment: "E=-76.0".to_string(),
            source_index: 1,
            energy_hartree: Some(-76.0),
            charge: Some(0),
            multiplicity: Some(1),
            metadata: Default::default(),
        }
    }

    #[test]
    fn parses_orca_frequency_block() {
        let text = "\
FINAL SINGLE POINT ENERGY     -76.123456
VIBRATIONAL FREQUENCIES
-----------------------
   0:        0.00 cm**-1
   1:     1595.00 cm**-1
   2:     3657.00 cm**-1
   3:     3756.00 cm**-1
NORMAL MODES
";
        let parsed = parse_orca_thermo_log(text).unwrap();
        assert_eq!(parsed.electronic_energy_hartree, Some(-76.123456));
        assert_eq!(parsed.frequencies_cm.len(), 4);
    }

    #[test]
    fn parses_gaussian_frequency_block() {
        let text = "\
 SCF Done:  E(RB3LYP) =  -76.123456789     A.U. after   10 cycles
 Harmonic frequencies (cm**-1)
 Frequencies --   -12.34   1595.00   3657.00
 Red. masses --     1.00      1.10      1.20
 Frequencies --   3756.00
";
        let parsed = parse_gaussian_thermo_log(text).unwrap();
        assert_eq!(parsed.electronic_energy_hartree, Some(-76.123456789));
        assert_eq!(parsed.frequencies_cm, vec![-12.34, 1595.0, 3657.0, 3756.0]);
    }

    #[test]
    fn rrho_returns_finite_free_energy() {
        let frame = water_frame();
        let log = ThermoLogData {
            electronic_energy_hartree: Some(-76.1),
            frequencies_cm: vec![0.0, 1595.0, 3657.0, 3756.0],
        };
        let options = ThermoOptions::default();
        let props = calculate_rrho(&frame, &log, &options).unwrap();
        assert!(props.zpe_hartree > 0.0);
        assert!(props.u_correction_hartree > props.zpe_hartree);
        assert!(props.h_correction_hartree > props.u_correction_hartree);
        assert!(
            (props.g_hartree - props.electronic_energy_hartree - props.g_correction_hartree).abs()
                < 1.0e-12
        );
        assert!(props.entropy_j_mol_k > 0.0);
        assert!(props.g_hartree < props.h_hartree);
        assert_eq!(props.total_frequency_count, 4);
        assert_eq!(props.imaginary_frequency_count, 0);
        assert_eq!(props.positive_frequency_count, 3);
    }

    #[test]
    fn qrrho_damps_low_frequency_entropy() {
        let frame = water_frame();
        let log = ThermoLogData {
            electronic_energy_hartree: Some(-76.1),
            frequencies_cm: vec![20.0, 35.0, 1595.0],
        };
        let rrho = calculate_rrho(&frame, &log, &ThermoOptions::default()).unwrap();
        let qrrho_options = ThermoOptions {
            model: ThermoModel::Qrrho,
            ..ThermoOptions::default()
        };
        let qrrho = calculate_rrho(&frame, &log, &qrrho_options).unwrap();
        assert!(qrrho.qrrho_frequency_count >= 2);
        assert_eq!(qrrho.total_frequency_count, 3);
        assert_eq!(qrrho.imaginary_frequency_count, 0);
        assert!(qrrho.entropy_j_mol_k < rrho.entropy_j_mol_k);
        assert!(qrrho.g_hartree > rrho.g_hartree);
    }

    #[test]
    fn tracks_imaginary_frequency_count() {
        let frame = water_frame();
        let log = ThermoLogData {
            electronic_energy_hartree: Some(-76.1),
            frequencies_cm: vec![-12.0, 0.0, 1595.0, 3657.0],
        };
        let props = calculate_rrho(&frame, &log, &ThermoOptions::default()).unwrap();
        assert_eq!(props.total_frequency_count, 4);
        assert_eq!(props.imaginary_frequency_count, 1);
        assert_eq!(props.positive_frequency_count, 2);
        assert_eq!(props.used_frequency_count, 2);
    }

    #[test]
    fn molar_standard_state_adds_gibbs_correction() {
        let frame = water_frame();
        let log = ThermoLogData {
            electronic_energy_hartree: Some(-76.1),
            frequencies_cm: vec![1595.0, 3657.0, 3756.0],
        };
        let gas = calculate_rrho(&frame, &log, &ThermoOptions::default()).unwrap();
        let molar_options = ThermoOptions {
            standard_state: ThermoStandardState::Molar,
            ..ThermoOptions::default()
        };
        let molar = calculate_rrho(&frame, &log, &molar_options).unwrap();
        let expected = GAS_CONSTANT
            * molar_options.temperature
            * (1000.0 * GAS_CONSTANT * molar_options.temperature / ATM_TO_PA).ln()
            / HARTREE_J_MOL;
        assert!((molar.standard_state_correction_hartree - expected).abs() < 1.0e-12);
        assert!((molar.g_hartree - gas.g_hartree - expected).abs() < 1.0e-12);
        assert!(molar.g_hartree > gas.g_hartree);
    }
}
