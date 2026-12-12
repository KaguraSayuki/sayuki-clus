//! Thermochemistry from frequency logs: Gaussian and ORCA log parsing, RRHO and
//! qRRHO free energies, single-point combination, external tables, and
//! Boltzmann ensembles.
//!
//! Everything here takes text and frames. The engine's `thermo` module finds
//! each frame's log in the run directories, reads the files, and writes the
//! results; parsing logs here is what lets a report page read a log in the
//! browser later (docs/v1-overhaul.zh.md, 10.1).

use crate::xyz::{
    energy_kind, is_valid_metadata_key, labelled_energy_hartree, parse_comment, parse_float,
    validate_finite_coordinates, without_metadata, EnergyKind, EnergyUnit, Frame,
};
use crate::{Result, SayukiError};
use regex::Regex;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::path::{Path, PathBuf};

const ATM_TO_PA: f64 = 101_325.0;
const AMU_TO_KG: f64 = 1.660_539_066_60e-27;
const AMU_A2_TO_KG_M2: f64 = 1.660_539_066_60e-47;
const BOLTZMANN: f64 = 1.380_649e-23;
const PLANCK: f64 = 6.626_070_15e-34;
const GAS_CONSTANT: f64 = 8.314_462_618_153_24;
const HARTREE_J_MOL: f64 = 2_625_499.639_479_9;
const HARTREE_KCAL_MOL: f64 = 627.509_474_063_1;
const WAVENUMBER_TO_KELVIN: f64 = 1.438_776_877_503_933_8;
const SPEED_OF_LIGHT: f64 = 299_792_458.0;

// The thermo module is a first independent RRHO/qRRHO subset, not a full
// Shermo clone. It owns log parsing, low-frequency damping, scale factors,
// standard-state corrections, and XYZ comment provenance; backend runners only
// provide staged frequency logs and geometries. Keep new engines explicit
// here so final `G=` labels remain traceable by `isostat --energy-key G`.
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
    parse_thermo_standard_state_setting(raw).map(|(state, _)| state)
}

pub fn parse_thermo_standard_state_setting(
    raw: &str,
) -> Result<(ThermoStandardState, Option<f64>)> {
    // Accept compact aliases because config files are often copied between gas
    // and solution workflows. Returning concentration separately keeps the
    // selected standard-state semantic explicit while still supporting
    // one-token forms such as `1M` or `0.1M`.
    let normalized = raw
        .trim()
        .to_ascii_lowercase()
        .replace('_', "-")
        .replace(char::is_whitespace, "");
    match normalized.as_str() {
        "gas" | "atm" | "1atm" | "1-atm" | "pressure" | "pressure-standard" => {
            Ok((ThermoStandardState::Gas, None))
        }
        "molar" | "solution" | "concentration" | "1m" | "1-m" | "1mol/l" | "1mol-l" => {
            Ok((ThermoStandardState::Molar, None))
        }
        value => {
            if let Some(concentration) = parse_concentration_standard_state(value)? {
                return Ok((ThermoStandardState::Molar, Some(concentration)));
            }
            Err(SayukiError::new(format!(
                "unknown thermo standard state {}; supported states: gas, molar, or a concentration such as 1M or 0.1mol/L",
                raw
            )))
        }
    }
}

fn parse_concentration_standard_state(raw: &str) -> Result<Option<f64>> {
    let suffixes = ["mol/l", "mol-l", "m"];
    for suffix in suffixes {
        let Some(number) = raw.strip_suffix(suffix) else {
            continue;
        };
        let number = number.trim_end_matches('-');
        if number.is_empty() {
            return Ok(None);
        }
        let concentration = parse_float(number).map_err(|_| {
            SayukiError::new(format!(
                "invalid thermo concentration standard state {}; expected a number before {}",
                raw, suffix
            ))
        })?;
        return Ok(Some(concentration));
    }
    Ok(None)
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
    pub zpe_scale: f64,
    pub heat_scale: f64,
    pub entropy_scale: f64,
    pub cv_scale: f64,
    pub frequency_floor_cm: f64,
    pub qrrho_cutoff_cm: f64,
    pub qrrho_alpha: f64,
    pub concentration_molar: f64,
    // None reads each frame's value from its own frequency log. Set, it applies to
    // every frame, so `symmetry_number = 1` keeps the older fixed behavior.
    pub symmetry_number: Option<usize>,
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
            zpe_scale: 1.0,
            heat_scale: 1.0,
            entropy_scale: 1.0,
            cv_scale: 1.0,
            frequency_floor_cm: 0.0,
            qrrho_cutoff_cm: 100.0,
            qrrho_alpha: 4.0,
            concentration_molar: 1.0,
            symmetry_number: None,
            dry_run: false,
        }
    }
}

impl ThermoOptions {
    pub fn set_frequency_scale(&mut self, scale: f64) {
        self.frequency_scale = scale;
        self.zpe_scale = scale;
        self.heat_scale = scale;
        self.entropy_scale = scale;
        self.cv_scale = scale;
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThermoLogData {
    pub electronic_energy_hartree: Option<f64>,
    pub frequencies_cm: Vec<f64>,
    pub rotational_symmetry_number: Option<usize>,
    /// The spin multiplicity the log states, for the electronic entropy. Gaussian
    /// prints it as `Charge = 0 Multiplicity = 3`; ORCA's is not read, so an ORCA
    /// frame takes the one its XYZ comment or the job states.
    pub multiplicity: Option<u32>,
    /// The atomic number and mass in amu of each atom, in order, when the log
    /// states the masses its frequencies were computed with: Gaussian prints
    /// `Atom 1 has atomic number 1 and mass 2.01410` before its thermochemistry,
    /// with the isotopes of the job. `None` takes standard atomic weights.
    pub atom_masses: Option<Vec<(usize, f64)>>,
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
    /// The spin multiplicity M of the electronic entropy R ln M in `entropy_j_mol_k`.
    pub spin_multiplicity: u32,
    pub rotational_symmetry_number: usize,
    pub rotational_symmetry_source: &'static str,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThermoImportOptions {
    pub input_path: PathBuf,
    pub output_path: PathBuf,
    pub table_path: PathBuf,
    pub energy_key: String,
    pub align_by: Option<String>,
    pub dry_run: bool,
}

impl Default for ThermoImportOptions {
    fn default() -> Self {
        Self {
            input_path: PathBuf::from("isomers.xyz"),
            output_path: PathBuf::from("isomers.gibbs.xyz"),
            table_path: PathBuf::from("thermo.csv"),
            energy_key: "G".to_string(),
            align_by: None,
            dry_run: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThermoImportFrameResult {
    pub index: usize,
    pub alignment_id: Option<String>,
    pub value_hartree: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThermoImportResult {
    pub input_path: PathBuf,
    pub output_path: PathBuf,
    pub table_path: PathBuf,
    pub energy_key: String,
    pub align_by: Option<String>,
    pub frame_count: usize,
    pub dry_run: bool,
    pub frames: Vec<ThermoImportFrameResult>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThermoCombineOptions {
    pub input_path: PathBuf,
    pub correction_path: PathBuf,
    pub output_path: PathBuf,
    pub sp_energy_key: String,
    pub correction_key: String,
    pub output_key: String,
    pub sp_method_label: Option<String>,
    pub correction_method_label: Option<String>,
    pub align_by: Option<String>,
    pub dry_run: bool,
}

impl Default for ThermoCombineOptions {
    fn default() -> Self {
        Self {
            input_path: PathBuf::from("outputs/isomers.orca-sp.xyz"),
            correction_path: PathBuf::from("outputs/isomers.gaussian-thermo.xyz"),
            output_path: PathBuf::from("outputs/isomers.final-free-energy.xyz"),
            sp_energy_key: "E".to_string(),
            correction_key: "Gcorr".to_string(),
            output_key: "G".to_string(),
            sp_method_label: None,
            correction_method_label: None,
            align_by: None,
            dry_run: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThermoCombineFrameResult {
    pub index: usize,
    pub correction_index: usize,
    pub alignment_id: Option<String>,
    pub sp_energy_hartree: f64,
    pub correction_hartree: f64,
    pub value_hartree: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThermoCombineResult {
    pub input_path: PathBuf,
    pub correction_path: PathBuf,
    pub output_path: PathBuf,
    pub sp_energy_key: String,
    pub correction_key: String,
    pub output_key: String,
    pub align_by: Option<String>,
    pub frame_count: usize,
    pub dry_run: bool,
    pub frames: Vec<ThermoCombineFrameResult>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThermoEnsembleOptions {
    pub input_path: PathBuf,
    pub report_path: Option<PathBuf>,
    pub energy_key: String,
    pub recorded_degeneracy: bool,
    /// The Boltzmann temperature, `-T`. `None` takes the `T=` the free energies
    /// were computed at, else 298.15 K; see `isostat::boltzmann_temperature`.
    pub temperature: Option<f64>,
    pub dry_run: bool,
}

impl Default for ThermoEnsembleOptions {
    fn default() -> Self {
        Self {
            input_path: PathBuf::from("isomers.xyz"),
            report_path: None,
            energy_key: "G".to_string(),
            temperature: None,
            recorded_degeneracy: false,
            dry_run: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThermoEnsembleFrameResult {
    pub index: usize,
    pub degeneracy: usize,
    pub energy_hartree: f64,
    pub relative_kcal_mol: f64,
    pub weight: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThermoEnsembleResult {
    pub input_path: PathBuf,
    pub report_path: Option<PathBuf>,
    pub energy_key: String,
    pub recorded_degeneracy: bool,
    pub temperature: f64,
    pub frame_count: usize,
    pub min_frame_index: Option<usize>,
    pub min_energy_hartree: Option<f64>,
    pub ensemble_average_hartree: Option<f64>,
    pub ensemble_free_energy_hartree: Option<f64>,
    pub partition_sum: Option<f64>,
    pub dry_run: bool,
    pub frames: Vec<ThermoEnsembleFrameResult>,
}

/// The warning every surface shows for frames that are not minima. RRHO assumes a
/// minimum, and a mode with an imaginary frequency is left out of the partition
/// function, so such a frame's G looks normal and sorts like any other. Only a
/// warning: a transition-state search wants exactly these frames.
pub fn imaginary_frequency_warning(frames: &str) -> String {
    format!(
        "Warning: frame(s) {} have imaginary frequencies. They are saddle points, not minima, so their free energies are unreliable. Reoptimize them unless a transition state is intended.",
        frames
    )
}

/// Rows of a thermo run, one per frame: the frame to write and what was computed.
pub type ThermoFrameOutputs<R> = (Vec<(Frame, Option<String>)>, Vec<R>);

/// Thermochemistry of one frame from the text of its frequency log. The frame
/// comes back with `G` as its energy and the thermo labels in its comment; the
/// engine pairs it with the log and writes the output file.
pub fn thermo_frame(
    frame: &Frame,
    log_text: &str,
    options: &ThermoOptions,
) -> Result<(Frame, ThermoProperties)> {
    let log = parse_thermo_log(options.engine, log_text)?;
    let properties = thermo_properties(frame, &log, options)?;
    let comment = thermo_comment(&frame.comment, &properties, options);
    let output_frame = labelled_frame(frame.clone(), comment, "G", properties.g_hartree)?;
    Ok((output_frame, properties))
}

/// A checked frequency analysis without writing XYZ labels. The job engine can
/// replay one parsed log at both the recorded and the requested settings.
pub fn thermo_properties(
    frame: &Frame,
    log: &ThermoLogData,
    options: &ThermoOptions,
) -> Result<ThermoProperties> {
    if let Some((found, expected)) = missing_modes(frame.atoms.len(), &log.frequencies_cm) {
        return Err(SayukiError::new(missing_modes_message(
            frame.atoms.len(),
            found,
            expected,
        )));
    }
    calculate_rrho(frame, log, options)
}

// All three writers also return in-memory frames. Re-read the labels just as
// the next XYZ consumer will, keeping full precision for the computed value.
// This also rejects a result hidden by an unterminated quote in the input.
fn labelled_frame(mut frame: Frame, comment: String, key: &str, energy: f64) -> Result<Frame> {
    let parsed = parse_comment(&comment, Some(&[key.to_string()]))?;
    if parsed
        .energy_hartree
        .is_none_or(|e| (e - energy).abs() > 1e-10)
    {
        return Err(SayukiError::new(format!(
            "frame {}: cannot read back the new {key} from its XYZ comment",
            frame.source_index
        )));
    }
    frame.comment = comment;
    frame.energy_key = parsed.energy_key;
    frame.energy_hartree = Some(energy);
    frame.metadata = parsed.metadata;
    Ok(frame)
}

/// Label frames with energies from an external table. `table_text` is the text
/// of `options.table_path`. Rows pair with frames by order, or by
/// `options.align_by` when it is set.
pub fn import_thermo_frames(
    frames: Vec<Frame>,
    table_text: &str,
    options: &ThermoImportOptions,
) -> Result<ThermoFrameOutputs<ThermoImportFrameResult>> {
    let table = parse_thermo_import_table(
        table_text,
        &options.table_path,
        &options.energy_key,
        options.align_by.as_deref(),
    )?;
    if options.align_by.is_none() && frames.len() != table.len() {
        return Err(SayukiError::new(format!(
            "thermo import table has {} row(s), but XYZ has {} frame(s)",
            table.len(),
            frames.len()
        )));
    }

    let table_by_alignment = if let Some(key) = options.align_by.as_deref() {
        Some(table_rows_by_alignment(&table, key, &options.table_path)?)
    } else {
        None
    };

    let mut outputs = Vec::with_capacity(frames.len());
    let mut results = Vec::with_capacity(frames.len());
    for (offset, frame) in frames.into_iter().enumerate() {
        let (value_hartree, alignment_id) = if let Some(key) = options.align_by.as_deref() {
            let id = frame_alignment_id(&frame, key, &options.input_path)?;
            let row_index = table_by_alignment
                .as_ref()
                .and_then(|rows| rows.get(&id))
                .ok_or_else(|| {
                    SayukiError::new(format!(
                        "{}: no table row with {}='{}' for input frame {}",
                        options.table_path.display(),
                        key,
                        id,
                        frame.source_index
                    ))
                })?;
            (table[*row_index].value_hartree, Some(id))
        } else {
            (table[offset].value_hartree, None)
        };
        let comment = thermo_import_comment(&frame.comment, &options.energy_key, value_hartree);
        results.push(ThermoImportFrameResult {
            index: frame.source_index,
            alignment_id,
            value_hartree,
        });
        outputs.push((
            labelled_frame(frame, comment, &options.energy_key, value_hartree)?,
            None,
        ));
    }

    Ok((outputs, results))
}

/// Add a lower-level thermochemistry correction to high-level single-point
/// energies: `output_key = sp_energy_key + correction_key`, frame by frame. The
/// two lists pair by order, or by `options.align_by` when it is set.
pub fn combine_thermo_frames(
    sp_frames: Vec<Frame>,
    correction_frames: &[Frame],
    options: &ThermoCombineOptions,
) -> Result<ThermoFrameOutputs<ThermoCombineFrameResult>> {
    if options.align_by.is_none() && sp_frames.len() != correction_frames.len() {
        return Err(SayukiError::new(format!(
            "thermo combine input has {} frame(s), but corrections have {} frame(s)",
            sp_frames.len(),
            correction_frames.len()
        )));
    }

    let correction_by_alignment = if let Some(key) = options.align_by.as_deref() {
        Some(frames_by_alignment(
            correction_frames,
            key,
            &options.correction_path,
        )?)
    } else {
        None
    };
    let mut outputs = Vec::with_capacity(sp_frames.len());
    let mut results = Vec::with_capacity(sp_frames.len());
    for (offset, sp_frame) in sp_frames.into_iter().enumerate() {
        let (correction_frame, alignment_id) = if let Some(key) = options.align_by.as_deref() {
            let id = frame_alignment_id(&sp_frame, key, &options.input_path)?;
            let frame_index = correction_by_alignment
                .as_ref()
                .and_then(|frames| frames.get(&id))
                .ok_or_else(|| {
                    SayukiError::new(format!(
                        "{}: no correction frame with {}='{}' for input frame {}",
                        options.correction_path.display(),
                        key,
                        id,
                        sp_frame.source_index
                    ))
                })?;
            (&correction_frames[*frame_index], Some(id))
        } else {
            (&correction_frames[offset], None)
        };
        same_species(
            &sp_frame,
            correction_frame,
            alignment_id.as_deref(),
            options,
        )?;
        let sp_energy =
            frame_value_for_key(&sp_frame, &options.sp_energy_key).ok_or_else(|| {
                SayukiError::new(format!(
                    "{}: frame {} has no numeric '{}' high-level single-point energy",
                    options.input_path.display(),
                    sp_frame.source_index,
                    options.sp_energy_key
                ))
            })?;
        let correction = frame_value_for_key(correction_frame, &options.correction_key)
            .ok_or_else(|| {
                SayukiError::new(format!(
                    "{}: frame {} has no numeric '{}' thermochemistry correction",
                    options.correction_path.display(),
                    correction_frame.source_index,
                    options.correction_key
                ))
            })?;
        let value = sp_energy + correction;
        let comment = thermo_combine_comment(
            &sp_frame,
            options,
            sp_energy,
            correction,
            value,
            correction_frame,
        );
        results.push(ThermoCombineFrameResult {
            index: sp_frame.source_index,
            correction_index: correction_frame.source_index,
            alignment_id,
            sp_energy_hartree: sp_energy,
            correction_hartree: correction,
            value_hartree: value,
        });
        outputs.push((
            labelled_frame(sp_frame, comment, &options.output_key, value)?,
            None,
        ));
    }

    Ok((outputs, results))
}

// A correction belongs to the species whose frequencies gave it, so a pair whose
// formulas differ, or whose stated charge or multiplicity differ, is refused
// rather than summed (issue #39): an alignment ID names a row, not a molecule.
// Atom order and coordinates may differ, since the two calculations optimized
// separately; a charge or multiplicity only one side states is not compared.
fn same_species(
    sp_frame: &Frame,
    correction_frame: &Frame,
    alignment_id: Option<&str>,
    options: &ThermoCombineOptions,
) -> Result<()> {
    let formula = |frame: &Frame| crate::xyz::formula(&frame.atoms);
    let pair = match alignment_id {
        Some(id) => format!(
            "the frames with {}='{id}'",
            options.align_by.as_deref().unwrap_or("")
        ),
        None => format!(
            "input frame {} and correction frame {}",
            sp_frame.source_index, correction_frame.source_index
        ),
    };
    let (sp_formula, correction_formula) = (formula(sp_frame), formula(correction_frame));
    if sp_formula != correction_formula {
        return Err(SayukiError::new(format!(
            "thermo combine: {pair} are different molecules ({sp_formula} in {}, {correction_formula} in {}); a correction belongs to the structure whose frequencies gave it",
            options.input_path.display(),
            options.correction_path.display()
        )));
    }
    for (name, sp_value, correction_value) in [
        ("charge", sp_frame.charge, correction_frame.charge),
        (
            "multiplicity",
            sp_frame.multiplicity,
            correction_frame.multiplicity,
        ),
    ] {
        if let (Some(sp_value), Some(correction_value)) = (sp_value, correction_value) {
            if sp_value != correction_value {
                return Err(SayukiError::new(format!(
                    "thermo combine: {pair} state {name} {sp_value} in {} and {correction_value} in {}; a correction belongs to one electronic state",
                    options.input_path.display(),
                    options.correction_path.display()
                )));
            }
        }
    }
    Ok(())
}

/// Boltzmann weights, ensemble average, and conformational free energy of the
/// frames' `options.energy_key` energies. Writing the report is the engine's.
pub fn thermo_ensemble(
    frames: &[Frame],
    options: &ThermoEnsembleOptions,
) -> Result<ThermoEnsembleResult> {
    let mut ensemble_frames = Vec::with_capacity(frames.len());
    for frame in frames {
        let energy = frame_value_for_key(frame, &options.energy_key).ok_or_else(|| {
            SayukiError::new(format!(
                "{}: frame {} has no numeric '{}' ensemble energy",
                options.input_path.display(),
                frame.source_index,
                options.energy_key
            ))
        })?;
        if !energy.is_finite() {
            return Err(SayukiError::new(format!(
                "{}: frame {} has non-finite '{}' ensemble energy",
                options.input_path.display(),
                frame.source_index,
                options.energy_key
            )));
        }
        // isostat writes mirror degeneracy separately from cluster size. An
        // unlabelled representative counts once in either convention.
        let degeneracy = if options.recorded_degeneracy {
            match frame.metadata.get("degeneracy") {
                None => 1,
                Some(raw) => raw
                    .parse::<usize>()
                    .ok()
                    .filter(|&g| g > 0)
                    .ok_or_else(|| {
                        SayukiError::new(format!(
                            "frame {} has invalid degeneracy {raw}; expected a positive integer",
                            frame.source_index
                        ))
                    })?,
            }
        } else {
            1
        };
        ensemble_frames.push(ThermoEnsembleFrameResult {
            degeneracy,
            index: frame.source_index,
            energy_hartree: energy,
            relative_kcal_mol: 0.0,
            weight: 0.0,
        });
    }

    ensemble_frames.sort_by(|left, right| {
        left.energy_hartree
            .partial_cmp(&right.energy_hartree)
            .unwrap_or(Ordering::Equal)
            .then_with(|| left.index.cmp(&right.index))
    });
    let kind = energy_kind(&options.energy_key);
    let temperature = crate::isostat::boltzmann_temperature(frames, options.temperature, kind)?;
    crate::isostat::same_standard_state(frames, kind)?;
    let min_energy = ensemble_frames[0].energy_hartree;
    let rt_j_mol = GAS_CONSTANT * temperature;
    let mut partition_sum = 0.0;
    for frame in &mut ensemble_frames {
        frame.relative_kcal_mol = hartree_to_kcal_mol(frame.energy_hartree - min_energy);
        let delta_j_mol = (frame.energy_hartree - min_energy) * HARTREE_J_MOL;
        let factor = frame.degeneracy as f64 * (-delta_j_mol / rt_j_mol).exp();
        frame.weight = factor;
        partition_sum += factor;
    }
    for frame in &mut ensemble_frames {
        frame.weight /= partition_sum;
    }
    let ensemble_average = ensemble_frames
        .iter()
        .map(|frame| frame.weight * frame.energy_hartree)
        .sum::<f64>();
    let ensemble_free_energy = min_energy - (rt_j_mol * partition_sum.ln() / HARTREE_J_MOL);

    let result = ThermoEnsembleResult {
        input_path: options.input_path.clone(),
        report_path: options.report_path.clone(),
        energy_key: options.energy_key.clone(),
        recorded_degeneracy: options.recorded_degeneracy,
        temperature,
        frame_count: ensemble_frames.len(),
        min_frame_index: ensemble_frames.first().map(|frame| frame.index),
        min_energy_hartree: Some(min_energy),
        ensemble_average_hartree: Some(ensemble_average),
        ensemble_free_energy_hartree: Some(ensemble_free_energy),
        partition_sum: Some(partition_sum),
        dry_run: false,
        frames: ensemble_frames,
    };
    Ok(result)
}

pub fn thermo_ensemble_report_text(result: &ThermoEnsembleResult) -> String {
    let mut lines = Vec::new();
    lines.push("SayukiClus Thermo Ensemble Report".to_string());
    lines.push(format!("input: {}", result.input_path.display()));
    lines.push(format!("energy_key: {}", result.energy_key));
    lines.push(format!(
        "degeneracy: {}",
        if result.recorded_degeneracy {
            "recorded"
        } else {
            "unit"
        }
    ));
    lines.push(format!("temperature_K: {:.2}", result.temperature));
    lines.push(format!("frames: {}", result.frame_count));
    if result.dry_run {
        lines.push("dry_run: true".to_string());
        if let Some(report_path) = &result.report_path {
            lines.push(format!("report: {}", report_path.display()));
        }
        return lines.join("\n");
    }

    if let Some(index) = result.min_frame_index {
        lines.push(format!("minimum_frame: {}", index));
    }
    if let Some(value) = result.min_energy_hartree {
        lines.push(format!("minimum_energy_hartree: {:.12}", value));
    }
    if let Some(value) = result.ensemble_average_hartree {
        lines.push(format!("ensemble_average_hartree: {:.12}", value));
    }
    if let Some(value) = result.ensemble_free_energy_hartree {
        lines.push(format!("ensemble_free_energy_hartree: {:.12}", value));
        if let Some(minimum) = result.min_energy_hartree {
            lines.push(format!(
                "ensemble_free_energy_delta_kcal_mol: {:.6}",
                hartree_to_kcal_mol(value - minimum)
            ));
        }
    }
    if let Some(value) = result.partition_sum {
        lines.push(format!("relative_partition_sum: {:.12}", value));
    }
    lines.push(String::new());
    lines.push(
        "frame energy_hartree relative_kcal_mol boltzmann_weight population_percent".to_string(),
    );
    for frame in &result.frames {
        lines.push(format!(
            "{} {:.12} {:.6} {:.8} {:.4}",
            frame.index,
            frame.energy_hartree,
            frame.relative_kcal_mol,
            frame.weight,
            frame.weight * 100.0
        ));
    }
    lines.join("\n")
}

pub fn validate_thermo_options(options: &ThermoOptions) -> Result<()> {
    if !options.temperature.is_finite() || options.temperature <= 0.0 {
        return Err(SayukiError::new("thermo temperature must be positive"));
    }
    if !options.pressure_atm.is_finite() || options.pressure_atm <= 0.0 {
        return Err(SayukiError::new("thermo pressure must be positive"));
    }
    if !options.frequency_scale.is_finite() || options.frequency_scale <= 0.0 {
        return Err(SayukiError::new("thermo frequency scale must be positive"));
    }
    if !options.zpe_scale.is_finite() || options.zpe_scale <= 0.0 {
        return Err(SayukiError::new("thermo ZPE scale must be positive"));
    }
    if !options.heat_scale.is_finite() || options.heat_scale <= 0.0 {
        return Err(SayukiError::new("thermo heat scale must be positive"));
    }
    if !options.entropy_scale.is_finite() || options.entropy_scale <= 0.0 {
        return Err(SayukiError::new("thermo entropy scale must be positive"));
    }
    if !options.cv_scale.is_finite() || options.cv_scale <= 0.0 {
        return Err(SayukiError::new("thermo CV scale must be positive"));
    }
    if !options.frequency_floor_cm.is_finite() || options.frequency_floor_cm < 0.0 {
        return Err(SayukiError::new(
            "thermo frequency floor cannot be negative",
        ));
    }
    if !options.qrrho_cutoff_cm.is_finite() || options.qrrho_cutoff_cm < 0.0 {
        return Err(SayukiError::new("thermo qRRHO cutoff cannot be negative"));
    }
    if !options.qrrho_alpha.is_finite() || options.qrrho_alpha <= 0.0 {
        return Err(SayukiError::new("thermo qRRHO alpha must be positive"));
    }
    if !options.concentration_molar.is_finite() || options.concentration_molar <= 0.0 {
        return Err(SayukiError::new("thermo concentration must be positive"));
    }
    if options.symmetry_number == Some(0) {
        return Err(SayukiError::new("thermo symmetry number must be positive"));
    }
    Ok(())
}

pub fn validate_import_options(options: &ThermoImportOptions) -> Result<()> {
    validate_comment_key("thermo import --energy-key", &options.energy_key)?;
    let lower = options.energy_key.to_ascii_lowercase();
    if lower == "e" || lower == "energy" {
        return Err(SayukiError::new(
            "thermo import --energy-key must not overwrite electronic energy; use a new key such as G or H",
        ));
    }
    Ok(())
}

pub fn validate_combine_options(options: &ThermoCombineOptions) -> Result<()> {
    validate_comment_key("thermo combine --sp-energy-key", &options.sp_energy_key)?;
    validate_comment_key("thermo combine --correction-key", &options.correction_key)?;
    validate_comment_key("thermo combine --output-key", &options.output_key)?;
    if options.output_key == options.correction_key
        || options.correction_key == options.sp_energy_key
        || options.output_key == options.sp_energy_key
    {
        return Err(SayukiError::new(
            "thermo combine needs distinct keys for the single point, correction and output",
        ));
    }
    let lower = options.output_key.to_ascii_lowercase();
    if lower == "e" || lower == "energy" {
        return Err(SayukiError::new(
            "thermo combine --output-key must not overwrite electronic energy; use a key such as G",
        ));
    }
    Ok(())
}

pub fn validate_ensemble_options(options: &ThermoEnsembleOptions) -> Result<()> {
    validate_comment_key("thermo ensemble --energy-key", &options.energy_key)?;
    if options
        .temperature
        .is_some_and(|value| !value.is_finite() || value <= 0.0)
    {
        return Err(SayukiError::new(
            "thermo ensemble temperature must be positive",
        ));
    }
    Ok(())
}

fn validate_comment_key(label: &str, key: &str) -> Result<()> {
    // Generated thermo labels must use the same grammar that the shared XYZ
    // comment parser can read back; otherwise a successful write can create an
    // energy key that silently disappears in the next workflow stage.
    if !is_valid_metadata_key(key) {
        return Err(SayukiError::new(format!(
            "{label} must start with an ASCII letter or '_' and contain only letters, digits, '_', '.', or '-'"
        )));
    }
    Ok(())
}

pub fn parse_thermo_log(engine: ThermoEngine, text: &str) -> Result<ThermoLogData> {
    match engine {
        ThermoEngine::Orca => parse_orca_thermo_log(text),
        ThermoEngine::Gaussian => parse_gaussian_thermo_log(text),
    }
}

/// Reads the last frequency analysis of an ORCA log. A log can hold several, as a
/// compound job or `$new_job` writes them, and the energy, the frequencies, and
/// the symmetry number must all belong to the same one (issue #22): the
/// frequencies come from the last `VIBRATIONAL FREQUENCIES` block, the symmetry
/// number from the thermochemistry after it, and the energy is the last `FINAL
/// SINGLE POINT ENERGY` before it, the SCF the frequencies were computed on, or
/// the energy after the table in that calculation when none precedes it.
pub fn parse_orca_thermo_log(text: &str) -> Result<ThermoLogData> {
    let energy_re = Regex::new(&format!(
        r"FINAL\s+SINGLE\s+POINT\s+ENERGY\s+({})",
        crate::xyz::FLOAT_PATTERN
    ))?;
    let last_energy = |text: &str| {
        energy_re
            .captures_iter(text)
            .filter_map(|caps| caps.get(1))
            .filter_map(|matched| parse_float(matched.as_str()).ok())
            .last()
    };
    let analysis = text.rfind(ORCA_FREQUENCY_HEADER).unwrap_or(0);
    // An appended run may print its single-point energy after its frequency
    // table. Bound both searches by the termination lines of this calculation.
    let boundary = |line: &str| {
        line.contains("ORCA TERMINATED NORMALLY")
            || line.contains("ORCA finished by error termination")
            || line
                .trim_start_matches(|c: char| c.is_whitespace() || c == '*')
                .starts_with("JOB NUMBER ")
    };
    let mut start = 0;
    let mut end = text.len();
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        if boundary(line) {
            if offset >= analysis {
                end = offset;
                break;
            }
            start = offset + line.len();
        }
        offset += line.len();
    }
    let before = &text[start.min(analysis)..analysis];
    let after = &text[analysis..end];
    let electronic_energy_hartree = last_energy(before).or_else(|| last_energy(after));

    let freq_re = Regex::new(&format!(
        r"^\s*\d+\s*:\s*({})\s*cm\*\*-1",
        crate::xyz::FLOAT_PATTERN
    ))?;
    let mut frequencies_cm = Vec::new();
    let mut in_vibrational_block = false;
    for line in after.lines() {
        if line.contains(ORCA_FREQUENCY_HEADER) {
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
        for caps in freq_re.captures_iter(after) {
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
        rotational_symmetry_number: last_symmetry_number(after, r"Symmetry\s+Number:\s*(\d+)")?,
        multiplicity: None,
        atom_masses: None,
    })
}

const ORCA_FREQUENCY_HEADER: &str = "VIBRATIONAL FREQUENCIES";
const GAUSSIAN_NORMAL_TERMINATION: &str = "Normal termination of Gaussian";

// Both programs perceive the point group of the geometry they ran and print the
// number they used, on the optimized geometry in an Opt Freq job, so the last value
// is the one that belongs to the frequencies. The text the tables after it print for
// other values of sn does not match this pattern. A log without it, or with 0, gives
// None: the caller then falls back rather than dividing by zero.
fn last_symmetry_number(text: &str, pattern: &str) -> Result<Option<usize>> {
    Ok(Regex::new(pattern)?
        .captures_iter(text)
        .filter_map(|caps| caps[1].parse::<usize>().ok())
        .last()
        .filter(|number| *number > 0))
}

/// The last electronic energy in a Gaussian log: SCF, MP2–MP5, CC, or TD-DFT,
/// whichever the job printed last. Job checks in `evidence` use the same reading.
pub fn gaussian_electronic_energy(text: &str) -> Result<Option<f64>> {
    Ok(last_gaussian_energy(&gaussian_energy_pattern()?, text))
}

// The lines `gaussian_electronic_energy` reads, compiled once by a caller that
// reads many parts of one log, such as each geometry of an optimization's path.
pub(crate) fn gaussian_energy_pattern() -> Result<Regex> {
    Ok(Regex::new(&format!(
        r"(?i)(?:SCF\s+Done:\s+E\([^)]+\)\s*=|EUMP[23]\s*=|UMP4\([^)]*\)\s*=|\bMP5\s*=|E\(CORR\)\s*=|CCSD\(T\)\s*=|Total\s+Energy,\s*E\(TD-HF/TD-DFT\)\s*=)\s*({})",
        crate::xyz::FLOAT_PATTERN
    ))?)
}

pub(crate) fn last_gaussian_energy(pattern: &Regex, text: &str) -> Option<f64> {
    pattern
        .captures_iter(text)
        .filter_map(|caps| caps.get(1))
        .filter_map(|matched| parse_float(matched.as_str()).ok())
        .last()
}

/// Reads the last frequency analysis of a Gaussian log: the job step, from one
/// `Normal termination` line to the next, with the last frequency table. An `Opt
/// Freq` job prints its frequencies in the second step, after `Link1`; a log of
/// several frequency jobs, or one run again into the same file, must not add the
/// modes of two analyses together (issue #22). The energy is the last one up to
/// the end of that step and the symmetry number the one in it, so all three
/// belong to the same calculation. `Freq=HPModes` prints its high-precision table
/// with `Frequencies ---`, which the pattern below does not match, so the modes
/// are not counted twice.
pub fn parse_gaussian_thermo_log(text: &str) -> Result<ThermoLogData> {
    let frequency_line_re = Regex::new(r"(?i)^\s*Frequencies\s+--\s+(.+)$")?;
    let (start, end) = gaussian_last_analysis(text, &frequency_line_re);
    let section = &text[start..end];
    let electronic_energy_hartree = gaussian_electronic_energy(&text[..end])?;

    let value_re = Regex::new(crate::xyz::FLOAT_PATTERN)?;
    let mut frequencies_cm = Vec::new();
    for line in section.lines() {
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
        rotational_symmetry_number: last_symmetry_number(
            section,
            r"(?i)Rotational\s+symmetry\s+number\s+(\d+)",
        )?,
        multiplicity: gaussian_multiplicity(&text[..end])?,
        atom_masses: gaussian_atom_masses(section)?,
    })
}

// The masses Gaussian's thermochemistry used, one line per atom, numbered from 1
// (issue #38). They are the isotopes the frequencies were computed with, the most
// abundant by default and others under `Iso=`, so the translational and rotational
// terms use the same masses as the vibrations. A set without every atom from 1 up
// is not used.
fn gaussian_atom_masses(section: &str) -> Result<Option<Vec<(usize, f64)>>> {
    let re = Regex::new(&format!(
        r"(?m)^\s*Atom\s+(\d+)\s+has\s+atomic\s+number\s+(\d+)\s+and\s+mass\s+({})",
        crate::xyz::FLOAT_PATTERN
    ))?;
    let mut masses = BTreeMap::new();
    for caps in re.captures_iter(section) {
        let (Ok(index), Ok(number), Ok(mass)) = (
            caps[1].parse::<usize>(),
            caps[2].parse::<usize>(),
            parse_float(&caps[3]),
        ) else {
            continue;
        };
        masses.insert(index, (number, mass));
    }
    let complete = masses.keys().copied().eq(1..=masses.len());
    Ok((complete && !masses.is_empty()).then(|| masses.into_values().collect()))
}

// The multiplicity of the last `Charge = C Multiplicity = M` line up to the end of
// the analysis, which Gaussian prints for every job step. ONIOM prints one such
// line per layer, ending in `for ... system.`; those are not the molecule's state
// and are not matched.
fn gaussian_multiplicity(text: &str) -> Result<Option<u32>> {
    Ok(
        Regex::new(r"(?m)^\s*Charge\s*=\s*-?\d+\s+Multiplicity\s*=\s*(\d+)\s*$")?
            .captures_iter(text)
            .filter_map(|caps| caps[1].parse::<u32>().ok())
            .last()
            .filter(|multiplicity| *multiplicity > 0),
    )
}

// The byte range of the last job step of a Gaussian log that prints a frequency
// table, or the whole log when none does.
fn gaussian_last_analysis(text: &str, frequency_line_re: &Regex) -> (usize, usize) {
    let mut found = (0, text.len());
    let mut step_start = 0;
    let mut has_frequencies = false;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        offset += line.len();
        if frequency_line_re.is_match(line.trim_end_matches(['\r', '\n'])) {
            has_frequencies = true;
        }
        if line.contains(GAUSSIAN_NORMAL_TERMINATION) {
            if has_frequencies {
                found = (step_start, offset);
            }
            step_start = offset;
            has_frequencies = false;
        }
    }
    if has_frequencies {
        found = (step_start, text.len());
    }
    found
}

/// The vibrational modes a frequency table lacks: `Some((found, expected))` when
/// it lists fewer modes than a molecule of `atom_count` atoms has. A nonlinear
/// molecule has 3N-6 and a linear one 3N-5; asking for at least 3N-6 (one for a
/// diatomic) needs no judgment of linearity, which programs make with their own
/// tolerances, and misses only a linear molecule short of exactly one mode.
/// Imaginary modes count, being modes of the Hessian; the zeros ORCA prints for
/// translations and rotations do not. Too few modes means a partial Hessian or a
/// log cut short, and the thermochemistry would leave out their zero-point
/// energy (issue #34).
pub fn missing_modes(atom_count: usize, frequencies_cm: &[f64]) -> Option<(usize, usize)> {
    let expected = match atom_count {
        0 | 1 => 0,
        2 => 1,
        atoms => 3 * atoms - 6,
    };
    let found = frequencies_cm.iter().filter(|value| **value != 0.0).count();
    (found < expected).then_some((found, expected))
}

/// The sentence for `missing_modes`, shared by `thermo` and the job gate.
pub fn missing_modes_message(atom_count: usize, found: usize, expected: usize) -> String {
    format!(
        "the frequency table has {found} vibrational mode{}, but a molecule of {atom_count} atoms has {expected}{}; a partial Hessian or a log cut short leaves out the zero-point energy of the others",
        if found == 1 { "" } else { "s" },
        if atom_count > 2 { " (3N-6)" } else { "" }
    )
}

pub fn calculate_rrho(
    frame: &Frame,
    log: &ThermoLogData,
    options: &ThermoOptions,
) -> Result<ThermoProperties> {
    validate_thermo_options(options)?;
    validate_finite_coordinates(frame)?;
    // The log's own electronic energy, else the frame's electronic one. The
    // frame's energy is the first key of `DEFAULT_ENERGY_KEYS` it carries, which
    // puts `G` first, so a frame labelled `E=... G=...` would otherwise add the
    // correction to an earlier free energy (issue #37): only `E` or `Energy`
    // count here, and a frame with nothing else says so.
    let electronic_energy_hartree = log
        .electronic_energy_hartree
        .or_else(|| {
            ["E", "Energy", "energy"]
                .iter()
                .find_map(|key| frame_value_for_key(frame, key))
        })
        .ok_or_else(|| {
            SayukiError::new(
                "thermo requires an electronic energy, from the frequency log or as E= in the XYZ comment; a free energy G= is not one",
            )
        })?;
    if !electronic_energy_hartree.is_finite() {
        return Err(SayukiError::new(
            "thermo electronic energy must be a finite number",
        ));
    }
    if log.frequencies_cm.iter().any(|value| !value.is_finite()) {
        return Err(SayukiError::new(
            "thermo vibrational frequencies must be finite numbers",
        ));
    }
    let masses = atom_masses_amu(frame, log)?;
    let mass_amu = masses.iter().sum::<f64>();
    let moments = principal_moments_amu_a2(frame, &masses)?;
    let t = options.temperature;
    let pressure_pa = options.pressure_atm * ATM_TO_PA;

    // The rotational entropy carries -R ln(sigma), which is RT ln 2 or 0.41 kcal/mol
    // of G at 298 K for a C2v conformer. Mirror degeneracy is separate and belongs
    // to isostat. An explicit setting beats the log so a user can hold sigma fixed.
    let (symmetry_number, symmetry_source) =
        match (options.symmetry_number, log.rotational_symmetry_number) {
            (Some(number), _) => (number, "config"),
            (None, Some(number)) => (number, "log"),
            (None, None) => (1, "default"),
        };
    let (u_rot, s_rot) = rotational_terms(t, symmetry_number, &moments);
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
        let zpe_freq = scaled_frequency(*raw_freq, options.zpe_scale, options.frequency_floor_cm);
        let heat_freq = scaled_frequency(*raw_freq, options.heat_scale, options.frequency_floor_cm);
        let entropy_freq =
            scaled_frequency(*raw_freq, options.entropy_scale, options.frequency_floor_cm);
        let zpe_theta = WAVENUMBER_TO_KELVIN * zpe_freq;
        let heat_theta = WAVENUMBER_TO_KELVIN * heat_freq;
        let entropy_theta = WAVENUMBER_TO_KELVIN * entropy_freq;
        let heat_x = heat_theta / t;
        let entropy_x = entropy_theta / t;
        zpe += 0.5 * GAS_CONSTANT * zpe_theta;
        u_vib += GAS_CONSTANT * heat_theta / expm1_safe(heat_x);
        let harmonic_entropy =
            GAS_CONSTANT * (entropy_x / expm1_safe(entropy_x) - ln_one_minus_exp_neg(entropy_x));
        s_vib += match options.model {
            ThermoModel::Rrho => harmonic_entropy,
            ThermoModel::Qrrho => {
                let weight = qrrho_harmonic_weight(
                    entropy_freq,
                    options.qrrho_cutoff_cm,
                    options.qrrho_alpha,
                );
                if weight < 0.999 {
                    qrrho_frequency_count += 1;
                }
                let rotor_entropy = qrrho_free_rotor_entropy(entropy_freq, t, mean_moment);
                weight * harmonic_entropy + (1.0 - weight) * rotor_entropy
            }
        };
    }

    // Electronic entropy (issue #24): one electronic state, its 2S+1 spin states
    // degenerate, gives q_elec = M and S_elec = R ln M, with no energy term, so U
    // and H keep their values and G moves by -RT ln M. Excited electronic states
    // are not counted, as in Gaussian's and ORCA's own thermochemistry.
    let spin_multiplicity = spin_multiplicity(frame, log)?;
    let s_elec = GAS_CONSTANT * f64::from(spin_multiplicity).ln();

    let u_corr_j_mol = u_trans + u_rot + zpe + u_vib;
    let h_corr_j_mol = h_trans + u_rot + zpe + u_vib;
    let entropy = s_trans + s_rot + s_vib + s_elec;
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
        spin_multiplicity,
        rotational_symmetry_number: symmetry_number,
        rotational_symmetry_source: symmetry_source,
        total_frequency_count: log.frequencies_cm.len(),
        imaginary_frequency_count,
        positive_frequency_count: positive.len(),
        used_frequency_count: positive.len(),
        qrrho_frequency_count,
    })
}

// The spin multiplicity of a frame's electronic entropy: the one its XYZ comment
// or the job states, else the log's, else a singlet. A frame and a log that
// disagree describe two states, and which the frequencies belong to is unknown.
fn spin_multiplicity(frame: &Frame, log: &ThermoLogData) -> Result<u32> {
    let stated = match frame.multiplicity {
        Some(value) if value >= 1 => Some(value as u32),
        Some(value) => {
            return Err(SayukiError::new(format!(
                "thermo: multiplicity {value} is not a spin multiplicity; it must be at least 1"
            )))
        }
        None => None,
    };
    match (stated, log.multiplicity) {
        (Some(stated), Some(logged)) if stated != logged => Err(SayukiError::new(format!(
            "thermo: the structure states multiplicity {stated}, but its frequency log was computed with multiplicity {logged}"
        ))),
        (Some(value), _) | (None, Some(value)) => Ok(value),
        (None, None) => Ok(1),
    }
}

fn scaled_frequency(raw_freq_cm: f64, scale: f64, floor_cm: f64) -> f64 {
    (raw_freq_cm * scale).max(floor_cm)
}

// The correction owns every condition below. Removing and copying from the
// same list prevents an absent value (e.g. gas pressure for a molar correction)
// from surviving on the single-point side. Keep quoted provenance opaque.
const CONDITION_KEYS: &[&str] = &[
    "T",
    "P",
    "Gstdcorr",
    "symmetry_number",
    "symmetry_source",
    "spin_multiplicity",
    "standard_state",
    "concentration_m",
    "standard_state_reference",
    "standard_state_correction_model",
    "standard_pressure_atm",
    "standard_concentration_m",
    "standard_state_correction_hartree",
    "standard_state_correction_kcal_mol",
    "freq_scale",
    "zpe_scale",
    "heat_scale",
    "entropy_scale",
    "cv_scale",
    "freq_floor",
    "freq_total",
    "freq_positive",
    "freq_used",
    "imag_freqs",
    "qrrho_freqs",
    "qrrho_cutoff",
    "qrrho_alpha",
];

const SOURCE_KEYS: &[&str] = &[
    "thermo_source",
    "thermo_engine",
    "thermo_model",
    "thermo_output_key",
    "thermo_formula",
    "thermo_formula_detail",
    "thermo_sp_label",
    "thermo_correction_label",
    "thermo_sp_key",
    "thermo_correction_key",
    "thermo_correction_source",
    "thermo_correction_engine",
    "thermo_correction_model",
];

// A replacement energy invalidates the old ranking. Structure identifiers,
// alignment fields and mirror degeneracy still describe the same frame.
fn comment_prefix(comment: &str, replace: impl Fn(&str) -> bool) -> Vec<String> {
    let kept = without_metadata(comment, |key| {
        SOURCE_KEYS.contains(&key)
            || matches!(
                key,
                "DE" | "Boltzmann_w" | "dE_kcal" | "dG_kcal" | "population" | "rank"
            )
            || replace(key)
    });
    if kept.is_empty() {
        Vec::new()
    } else {
        vec![kept]
    }
}

fn thermo_comment(comment: &str, properties: &ThermoProperties, options: &ThermoOptions) -> String {
    let mut tokens = comment_prefix(comment, |key| {
        CONDITION_KEYS.contains(&key)
            || matches!(key, "ZPE" | "Ucorr" | "Hcorr" | "Gcorr" | "U" | "H" | "S")
            || matches!(energy_kind(key), EnergyKind::Free | EnergyKind::Electronic)
    });
    // The log's reference E can differ from an energy supplied with the input
    // geometry. Publish the one used to calculate H and G alongside the corrections.
    tokens.extend([
        format!("E={:.12}", properties.electronic_energy_hartree),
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
        format!("symmetry_number={}", properties.rotational_symmetry_number),
        format!("symmetry_source={}", properties.rotational_symmetry_source),
        format!("spin_multiplicity={}", properties.spin_multiplicity),
        format!("T={:.2}", options.temperature),
        format!("P={:.6}", options.pressure_atm),
        format!("standard_state={}", options.standard_state.as_str()),
        format!("concentration_m={:.6}", options.concentration_molar),
        "standard_state_reference=ideal-gas".to_string(),
        format!(
            "standard_state_correction_model={}",
            standard_state_correction_model(options.standard_state)
        ),
        format!("standard_pressure_atm={:.6}", options.pressure_atm),
        format!(
            "standard_concentration_m={:.6}",
            options.concentration_molar
        ),
        format!(
            "standard_state_correction_hartree={:.12}",
            properties.standard_state_correction_hartree
        ),
        format!(
            "standard_state_correction_kcal_mol={:.6}",
            properties.standard_state_correction_hartree * HARTREE_KCAL_MOL
        ),
        format!("freq_scale={}", frequency_scale_label(options)),
        format!("zpe_scale={:.6}", options.zpe_scale),
        format!("heat_scale={:.6}", options.heat_scale),
        format!("entropy_scale={:.6}", options.entropy_scale),
        format!("cv_scale={:.6}", options.cv_scale),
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

fn standard_state_correction_model(state: ThermoStandardState) -> &'static str {
    match state {
        ThermoStandardState::Gas => "none",
        ThermoStandardState::Molar => "ideal-gas-pressure-to-concentration",
    }
}

fn frequency_scale_label(options: &ThermoOptions) -> String {
    if all_scales_equal(options) {
        format!("{:.6}", options.zpe_scale)
    } else {
        "mixed".to_string()
    }
}

fn all_scales_equal(options: &ThermoOptions) -> bool {
    let tolerance = 1.0e-12;
    (options.zpe_scale - options.heat_scale).abs() < tolerance
        && (options.zpe_scale - options.entropy_scale).abs() < tolerance
        && (options.zpe_scale - options.cv_scale).abs() < tolerance
}

#[derive(Clone, Debug, PartialEq)]
struct ThermoImportTableRow {
    alignment_id: Option<String>,
    value_hartree: f64,
}

// `path` is where `text` was read from: a .tsv extension selects tabs, and
// every error names it.
fn parse_thermo_import_table(
    text: &str,
    path: &Path,
    energy_key: &str,
    align_by: Option<&str>,
) -> Result<Vec<ThermoImportTableRow>> {
    let delimiter = table_delimiter(path, text);
    let mut header: Option<Vec<String>> = None;
    let mut values = Vec::new();
    let mut energy_column = None;
    let mut alignment_column = None;

    for (line_index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let fields = parse_table_line(line, delimiter).map_err(|err| {
            SayukiError::new(format!("{}:{}: {}", path.display(), line_index + 1, err))
        })?;
        if header.is_none() {
            let normalized = fields
                .into_iter()
                .map(|field| field.trim_start_matches('\u{feff}').trim().to_string())
                .collect::<Vec<_>>();
            energy_column = normalized.iter().position(|field| field == energy_key);
            if energy_column.is_none() {
                return Err(SayukiError::new(format!(
                    "{}: table header has no '{}' column",
                    path.display(),
                    energy_key
                )));
            }
            alignment_column = match align_by {
                Some(key) => Some(table_alignment_column(&normalized, key).ok_or_else(|| {
                    SayukiError::new(format!(
                        "{}: table header has no '{}' alignment column",
                        path.display(),
                        key
                    ))
                })?),
                None => None,
            };
            header = Some(normalized);
            continue;
        }

        let column = energy_column.expect("energy column is set after header");
        let raw_value = fields.get(column).ok_or_else(|| {
            SayukiError::new(format!(
                "{}:{}: row has no '{}' column",
                path.display(),
                line_index + 1,
                energy_key
            ))
        })?;
        let value = parse_float(raw_value).map_err(|_| {
            SayukiError::new(format!(
                "{}:{}: '{}' value is not a number",
                path.display(),
                line_index + 1,
                energy_key
            ))
        })?;
        let alignment_id = match (align_by, alignment_column) {
            (Some(key), Some(column)) => {
                let raw_id = fields.get(column).ok_or_else(|| {
                    SayukiError::new(format!(
                        "{}:{}: row has no '{}' alignment column",
                        path.display(),
                        line_index + 1,
                        key
                    ))
                })?;
                Some(normalize_alignment_id(key, raw_id).map_err(|err| {
                    SayukiError::new(format!("{}:{}: {}", path.display(), line_index + 1, err))
                })?)
            }
            _ => None,
        };
        values.push(ThermoImportTableRow {
            alignment_id,
            value_hartree: value,
        });
    }

    if header.is_none() {
        return Err(SayukiError::new(format!(
            "{}: thermo import table is empty",
            path.display()
        )));
    }
    if values.is_empty() {
        return Err(SayukiError::new(format!(
            "{}: thermo import table has no data rows",
            path.display()
        )));
    }
    Ok(values)
}

fn table_alignment_column(header: &[String], key: &str) -> Option<usize> {
    alignment_key_candidates(key)
        .iter()
        .find_map(|candidate| header.iter().position(|field| field == candidate))
}

fn table_rows_by_alignment(
    rows: &[ThermoImportTableRow],
    key: &str,
    path: &Path,
) -> Result<BTreeMap<String, usize>> {
    let mut by_id = BTreeMap::new();
    for (index, row) in rows.iter().enumerate() {
        let id = row.alignment_id.clone().ok_or_else(|| {
            SayukiError::new(format!(
                "{}: table row is missing '{}' alignment id",
                path.display(),
                key
            ))
        })?;
        if by_id.insert(id.clone(), index).is_some() {
            return Err(SayukiError::new(format!(
                "{}: duplicate {}='{}' in thermo import table",
                path.display(),
                key,
                id
            )));
        }
    }
    Ok(by_id)
}

fn frames_by_alignment(
    frames: &[Frame],
    key: &str,
    path: &Path,
) -> Result<BTreeMap<String, usize>> {
    let mut by_id = BTreeMap::new();
    for (index, frame) in frames.iter().enumerate() {
        let id = frame_alignment_id(frame, key, path)?;
        if by_id.insert(id.clone(), index).is_some() {
            return Err(SayukiError::new(format!(
                "{}: duplicate {}='{}' in XYZ frames",
                path.display(),
                key,
                id
            )));
        }
    }
    Ok(by_id)
}

fn frame_alignment_id(frame: &Frame, key: &str, path: &Path) -> Result<String> {
    if is_frame_index_alignment_key(key) {
        let raw = frame
            .metadata
            .get("source_frame")
            .map(String::as_str)
            .unwrap_or_else(|| "");
        if raw.trim().is_empty() {
            return Ok(frame.source_index.to_string());
        }
        return normalize_alignment_id(key, raw).map_err(|err| {
            SayukiError::new(format!(
                "{}: frame {} has invalid {} metadata: {}",
                path.display(),
                frame.source_index,
                key,
                err
            ))
        });
    }
    let raw = frame.metadata.get(key).ok_or_else(|| {
        SayukiError::new(format!(
            "{}: frame {} has no '{}' alignment metadata",
            path.display(),
            frame.source_index,
            key
        ))
    })?;
    normalize_alignment_id(key, raw).map_err(|err| {
        SayukiError::new(format!(
            "{}: frame {} has invalid {} metadata: {}",
            path.display(),
            frame.source_index,
            key,
            err
        ))
    })
}

fn alignment_key_candidates(key: &str) -> Vec<String> {
    if is_frame_index_alignment_key(key) {
        vec![
            "source_frame".to_string(),
            "source_index".to_string(),
            "frame".to_string(),
            "index".to_string(),
        ]
    } else {
        vec![key.to_string()]
    }
}

fn is_frame_index_alignment_key(key: &str) -> bool {
    matches!(
        key.to_ascii_lowercase().replace('-', "_").as_str(),
        "source_frame" | "source_index" | "frame" | "index"
    )
}

fn normalize_alignment_id(key: &str, raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(SayukiError::new("alignment id is empty"));
    }
    if is_frame_index_alignment_key(key) {
        let value = trimmed.parse::<usize>().map_err(|_| {
            SayukiError::new(format!(
                "frame alignment id '{}' is not a positive integer",
                trimmed
            ))
        })?;
        if value == 0 {
            return Err(SayukiError::new("frame alignment id must be positive"));
        }
        Ok(value.to_string())
    } else {
        Ok(trimmed.to_string())
    }
}

fn table_delimiter(path: &Path, text: &str) -> char {
    if path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("tsv"))
        .unwrap_or(false)
    {
        return '\t';
    }
    let first = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("");
    if first.contains('\t') {
        '\t'
    } else {
        ','
    }
}

fn parse_table_line(line: &str, delimiter: char) -> Result<Vec<String>> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '"' {
            if in_quotes && chars.peek() == Some(&'"') {
                current.push('"');
                chars.next();
            } else {
                in_quotes = !in_quotes;
            }
        } else if ch == delimiter && !in_quotes {
            fields.push(current.trim().to_string());
            current.clear();
        } else {
            current.push(ch);
        }
    }
    if in_quotes {
        return Err(SayukiError::new("unterminated quoted field"));
    }
    fields.push(current.trim().to_string());
    Ok(fields)
}

// G takes priority over Gibbs and FreeEnergy on a default read. Replacing
// any of these labels must not leave an earlier alias ahead of it.
fn replaces_energy(key: &str, target: &str) -> bool {
    key == target
        || (energy_kind(target) == EnergyKind::Free && energy_kind(key) == EnergyKind::Free)
}

fn thermo_import_comment(comment: &str, energy_key: &str, value_hartree: f64) -> String {
    let mut tokens = comment_prefix(comment, |key| replaces_energy(key, energy_key));
    tokens.push(format!("{energy_key}={value_hartree:.12}"));
    tokens.push("thermo_source=external-import".to_string());
    tokens.join(" ")
}

// The energy of `key` in a frame's comment, in Hartree, with the unit written
// beside it (issue #21). An electronic key the comment does not carry as
// `key=value` falls back to the frame's own energy only when that energy is
// electronic too, as the bare number of CREST or ORCA's `E` is: a frame read by
// its `G` must not lend a free energy where an electronic energy is asked for.
fn frame_value_for_key(frame: &Frame, key: &str) -> Option<f64> {
    labelled_energy_hartree(frame, key, EnergyUnit::Hartree).or_else(|| {
        let electronic = |key: &str| energy_kind(key) == EnergyKind::Electronic;
        if electronic(key) && frame.energy_key.as_deref().is_none_or(electronic) {
            frame.energy_hartree
        } else {
            None
        }
    })
}

fn hartree_to_kcal_mol(value: f64) -> f64 {
    value * HARTREE_J_MOL / 4184.0
}

fn thermo_combine_comment(
    sp: &Frame,
    options: &ThermoCombineOptions,
    sp_energy_hartree: f64,
    correction_hartree: f64,
    value_hartree: f64,
    correction_frame: &Frame,
) -> String {
    let mut tokens = comment_prefix(&sp.comment, |key| {
        replaces_energy(key, &options.output_key)
            || key == options.correction_key
            || CONDITION_KEYS.contains(&key)
    });
    if !sp.metadata.contains_key(&options.sp_energy_key) {
        tokens.push(format!("{}={sp_energy_hartree:.12}", options.sp_energy_key));
    }
    tokens.push(format!(
        "{}={correction_hartree:.12}",
        options.correction_key
    ));
    tokens.push(format!("{}={value_hartree:.12}", options.output_key));
    tokens.push("thermo_source=sp-thermo-combine".to_string());
    tokens.push("thermo_engine=combined".to_string());
    tokens.push("thermo_model=sp-plus-correction".to_string());
    tokens.push(format!("thermo_output_key={}", options.output_key));
    tokens.push(format!(
        "thermo_formula={}={}+{}",
        options.output_key, options.sp_energy_key, options.correction_key
    ));
    let sp_label = options
        .sp_method_label
        .as_deref()
        .map(metadata_safe_label)
        .filter(|label| !label.is_empty());
    let correction_label = options
        .correction_method_label
        .as_deref()
        .map(metadata_safe_label)
        .filter(|label| !label.is_empty());
    if let Some(label) = sp_label.as_deref() {
        tokens.push(format!("thermo_sp_label={label}"));
    }
    if let Some(label) = correction_label.as_deref() {
        tokens.push(format!("thermo_correction_label={label}"));
    }
    if sp_label.is_some() || correction_label.is_some() {
        tokens.push(format!(
            "thermo_formula_detail={}={}+{}",
            options.output_key,
            sp_label.as_deref().unwrap_or(&options.sp_energy_key),
            correction_label
                .as_deref()
                .unwrap_or(&options.correction_key)
        ));
    }
    tokens.push(format!("thermo_sp_key={}", options.sp_energy_key));
    tokens.push(format!("thermo_correction_key={}", options.correction_key));
    tokens.push("thermo_correction_source=frequency".to_string());
    if let Some(engine) = correction_frame.metadata.get("thermo_engine") {
        tokens.push(format!("thermo_correction_engine={engine}"));
    }
    if let Some(model) = correction_frame.metadata.get("thermo_model") {
        tokens.push(format!("thermo_correction_model={model}"));
    }
    for &key in CONDITION_KEYS {
        if let Some(value) = correction_frame.metadata.get(key) {
            tokens.push(format!("{key}={value}"));
        }
    }
    tokens.join(" ")
}

fn metadata_safe_label(label: &str) -> String {
    label.split_whitespace().collect::<Vec<_>>().join("_")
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

// Each atom's mass: the log's, when it states them for exactly these atoms, else
// the standard atomic weight. A log's masses for another number of atoms, or for
// another element at some position, belong to another structure and are refused.
fn atom_masses_amu(frame: &Frame, log: &ThermoLogData) -> Result<Vec<f64>> {
    let Some(stated) = &log.atom_masses else {
        return frame
            .atoms
            .iter()
            .map(|atom| atomic_mass_amu(&atom.symbol))
            .collect();
    };
    if stated.len() != frame.atoms.len() {
        return Err(SayukiError::new(format!(
            "thermo: the frequency log gives masses for {} atoms, but the structure has {}",
            stated.len(),
            frame.atoms.len()
        )));
    }
    frame
        .atoms
        .iter()
        .zip(stated)
        .enumerate()
        .map(|(index, (atom, &(number, mass)))| {
            let symbol = normalize_symbol(&atom.symbol);
            if crate::coordinates::atomic_number(&symbol) != Some(number) {
                return Err(SayukiError::new(format!(
                    "thermo: atom {} is {symbol} in the structure, but atomic number {number} in the frequency log",
                    index + 1
                )));
            }
            if !mass.is_finite() || mass <= 0.0 {
                return Err(SayukiError::new(format!(
                    "thermo: the frequency log gives atom {} the mass {mass}",
                    index + 1
                )));
            }
            Ok(mass)
        })
        .collect()
}

fn principal_moments_amu_a2(frame: &Frame, masses: &[f64]) -> Result<[f64; 3]> {
    let total_mass = masses.iter().sum::<f64>();
    if total_mass <= 0.0 {
        return Err(SayukiError::new("thermo frame has zero mass"));
    }
    let mut center = [0.0; 3];
    for (atom, mass) in frame.atoms.iter().zip(masses) {
        center[0] += mass * atom.x;
        center[1] += mass * atom.y;
        center[2] += mass * atom.z;
    }
    center[0] /= total_mass;
    center[1] /= total_mass;
    center[2] /= total_mass;

    let mut tensor = [[0.0; 3]; 3];
    for (atom, mass) in frame.atoms.iter().zip(masses) {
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
            energy_key: None,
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
            rotational_symmetry_number: None,
            multiplicity: None,
            atom_masses: None,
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
    fn rrho_rejects_non_finite_inputs() {
        let frame = water_frame();
        let log = ThermoLogData {
            electronic_energy_hartree: Some(-76.1),
            frequencies_cm: vec![1595.0, f64::NAN],
            rotational_symmetry_number: None,
            multiplicity: None,
            atom_masses: None,
        };
        let error = calculate_rrho(&frame, &log, &ThermoOptions::default()).unwrap_err();
        assert!(error.to_string().contains("frequencies must be finite"));

        let options = ThermoOptions {
            temperature: f64::NAN,
            ..ThermoOptions::default()
        };
        let error = calculate_rrho(
            &frame,
            &ThermoLogData {
                electronic_energy_hartree: Some(-76.1),
                frequencies_cm: vec![1595.0],
                rotational_symmetry_number: None,
                multiplicity: None,
                atom_masses: None,
            },
            &options,
        )
        .unwrap_err();
        assert!(error.to_string().contains("temperature"));
    }

    #[test]
    fn rotational_symmetry_comes_from_the_log_unless_it_is_set() {
        let gaussian = "SCF Done:  E(RHF) =  -1.0 A.U.\n Rotational symmetry number  1.\n \
            Rotational symmetry number  2.\n Frequencies --   4453.0738\n";
        let orca = "VIBRATIONAL FREQUENCIES\n   6:      1640.00 cm**-1\nNORMAL MODES\n\
            Point Group:  C2v, Symmetry Number:   2\n|  sn= 1 | S(rot)= 0.005 Eh|\n\
            FINAL SINGLE POINT ENERGY -76.0\n";
        assert_eq!(
            parse_gaussian_thermo_log(gaussian)
                .unwrap()
                .rotational_symmetry_number,
            Some(2)
        );
        assert_eq!(
            parse_orca_thermo_log(orca)
                .unwrap()
                .rotational_symmetry_number,
            Some(2)
        );

        let frame = water_frame();
        let log = |number| ThermoLogData {
            electronic_energy_hartree: Some(-1.0),
            frequencies_cm: vec![4400.0],
            rotational_symmetry_number: number,
            multiplicity: None,
            atom_masses: None,
        };
        let run = |log: ThermoLogData, setting| {
            let options = ThermoOptions {
                symmetry_number: setting,
                ..ThermoOptions::default()
            };
            calculate_rrho(&frame, &log, &options).unwrap()
        };

        let unset = run(log(None), None);
        assert_eq!(
            (
                unset.rotational_symmetry_number,
                unset.rotational_symmetry_source
            ),
            (1, "default")
        );
        let logged = run(log(Some(2)), None);
        assert_eq!(logged.rotational_symmetry_source, "log");
        let held = run(log(Some(2)), Some(1));
        assert_eq!(
            (
                held.rotational_symmetry_number,
                held.rotational_symmetry_source
            ),
            (1, "config")
        );
        // sigma = 2 removes R ln 2 of entropy, so G rises by RT ln 2.
        let shift_kcal =
            (logged.g_correction_hartree - unset.g_correction_hartree) * HARTREE_KCAL_MOL;
        assert!((shift_kcal - 0.4107).abs() < 0.001, "{shift_kcal}");
        assert!(thermo_comment("", &logged, &ThermoOptions::default())
            .contains("symmetry_number=2 symmetry_source=log"));
    }

    #[test]
    fn independent_scales_apply_to_separate_terms() {
        let frame = water_frame();
        let log = ThermoLogData {
            electronic_energy_hartree: Some(-76.1),
            frequencies_cm: vec![1595.0, 3657.0, 3756.0],
            rotational_symmetry_number: None,
            multiplicity: None,
            atom_masses: None,
        };
        let base = calculate_rrho(&frame, &log, &ThermoOptions::default()).unwrap();
        let zpe_scaled = calculate_rrho(
            &frame,
            &log,
            &ThermoOptions {
                zpe_scale: 0.5,
                ..ThermoOptions::default()
            },
        )
        .unwrap();
        assert!((zpe_scaled.zpe_hartree - base.zpe_hartree * 0.5).abs() < 1.0e-12);
        assert!((zpe_scaled.entropy_j_mol_k - base.entropy_j_mol_k).abs() < 1.0e-12);
        assert!(
            (zpe_scaled.g_correction_hartree
                - base.g_correction_hartree
                - (zpe_scaled.zpe_hartree - base.zpe_hartree))
                .abs()
                < 1.0e-12
        );

        let heat_scaled = calculate_rrho(
            &frame,
            &log,
            &ThermoOptions {
                heat_scale: 0.5,
                ..ThermoOptions::default()
            },
        )
        .unwrap();
        assert_eq!(heat_scaled.zpe_hartree, base.zpe_hartree);
        assert!((heat_scaled.u_correction_hartree - base.u_correction_hartree).abs() > 1.0e-8);
        assert!((heat_scaled.entropy_j_mol_k - base.entropy_j_mol_k).abs() < 1.0e-12);
    }

    #[test]
    fn qrrho_damps_low_frequency_entropy() {
        let frame = water_frame();
        let log = ThermoLogData {
            electronic_energy_hartree: Some(-76.1),
            frequencies_cm: vec![20.0, 35.0, 1595.0],
            rotational_symmetry_number: None,
            multiplicity: None,
            atom_masses: None,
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
            rotational_symmetry_number: None,
            multiplicity: None,
            atom_masses: None,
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
            rotational_symmetry_number: None,
            multiplicity: None,
            atom_masses: None,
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

    #[test]
    fn parses_concentration_standard_state_labels() {
        let (state, concentration) = parse_thermo_standard_state_setting("0.25 mol/L").unwrap();
        assert_eq!(state, ThermoStandardState::Molar);
        assert_eq!(concentration, Some(0.25));

        let (state, concentration) = parse_thermo_standard_state_setting("gas").unwrap();
        assert_eq!(state, ThermoStandardState::Gas);
        assert_eq!(concentration, None);
    }

    #[test]
    fn dopamine_gaussian_qrrho_matches_shermo_fixture() {
        let options = ThermoOptions {
            model: ThermoModel::Qrrho,
            ..ThermoOptions::default()
        };
        for case in DOPAMINE_SHERMO_CASES {
            let frame = dopamine_frame(case);
            let log = ThermoLogData {
                electronic_energy_hartree: Some(case.electronic_energy),
                frequencies_cm: case.frequencies.to_vec(),
                rotational_symmetry_number: None,
                multiplicity: None,
                atom_masses: None,
            };
            let props = calculate_rrho(&frame, &log, &options).unwrap();
            assert_close(
                &format!("frame {} ZPE", case.source_index),
                props.zpe_hartree,
                case.shermo_zpe,
                6.0e-7,
            );
            assert_close(
                &format!("frame {} Gcorr", case.source_index),
                props.g_correction_hartree,
                case.shermo_gcorr,
                2.0e-6,
            );
            assert_close(
                &format!("frame {} G", case.source_index),
                props.g_hartree,
                case.shermo_g,
                3.0e-6,
            );
            assert_close(
                &format!("frame {} S", case.source_index),
                props.entropy_j_mol_k,
                case.shermo_s,
                0.03,
            );
        }
    }

    fn assert_close(label: &str, actual: f64, expected: f64, tolerance: f64) {
        let delta = (actual - expected).abs();
        assert!(
            delta <= tolerance,
            "{label}: actual {actual:.12}, expected {expected:.12}, delta {delta:.3e}, tolerance {tolerance:.3e}"
        );
    }

    fn dopamine_frame(case: &DopamineShermoCase) -> Frame {
        Frame {
            atoms: case
                .atoms
                .iter()
                .map(|(symbol, x, y, z)| Atom {
                    symbol: (*symbol).to_string(),
                    x: *x,
                    y: *y,
                    z: *z,
                    extra: Vec::new(),
                })
                .collect(),
            comment: format!("source_frame={}", case.source_index),
            source_index: case.source_index,
            energy_hartree: Some(case.electronic_energy),
            energy_key: None,
            charge: Some(0),
            multiplicity: Some(1),
            metadata: Default::default(),
        }
    }

    #[derive(Clone, Copy, Debug)]
    struct DopamineShermoCase {
        source_index: usize,
        electronic_energy: f64,
        shermo_zpe: f64,
        shermo_gcorr: f64,
        shermo_g: f64,
        shermo_s: f64,
        atoms: &'static [(&'static str, f64, f64, f64)],
        frequencies: &'static [f64],
    }

    const DOPAMINE_SHERMO_CASES: &[DopamineShermoCase] = &[
        DopamineShermoCase {
            source_index: 1,
            electronic_energy: -516.686320649,
            shermo_zpe: 0.183623,
            shermo_gcorr: 0.148202,
            shermo_g: -516.5381176,
            shermo_s: 414.645,
            atoms: &[
                ("O", 2.4060760000, 1.7340310000, 0.3426850000),
                ("O", 3.2023540000, -0.7976270000, 0.3906040000),
                ("N", -3.1428600000, -0.6181630000, 1.2067620000),
                ("C", -2.2037460000, 0.4335900000, -0.9230070000),
                ("C", -0.7660440000, 0.0788110000, -0.6342840000),
                ("C", -3.0465640000, 0.5749010000, 0.3684880000),
                ("C", 0.1600000000, 1.0821410000, -0.3098530000),
                ("C", -0.3338700000, -1.2477090000, -0.6031230000),
                ("C", 1.4761290000, 0.7842060000, 0.0288540000),
                ("C", 0.9863590000, -1.5601630000, -0.2630280000),
                ("C", 1.8991140000, -0.5594780000, 0.0546450000),
                ("H", -2.6574830000, -0.3391760000, -1.5576920000),
                ("H", -2.2561390000, 1.3756720000, -1.4851290000),
                ("H", -2.6231910000, 1.3803220000, 0.9816100000),
                ("H", -4.0638580000, 0.8843650000, 0.0990970000),
                ("H", -0.1538070000, 2.1254830000, -0.3247490000),
                ("H", -1.0238520000, -2.0474800000, -0.8567820000),
                ("H", 1.3136350000, -2.5982770000, -0.2488790000),
                ("H", -2.2032650000, -0.9350450000, 1.4448700000),
                ("H", -3.5631810000, -1.3772280000, 0.6706850000),
                ("H", 1.9825650000, 2.6045070000, 0.2871300000),
                ("H", 3.3528920000, -1.7550290000, 0.3640440000),
            ],
            frequencies: &[
                40.8971, 78.6050, 134.8087, 181.5831, 240.3104, 292.5709, 312.9169, 329.5278,
                338.7283, 351.2224, 381.8205, 433.4508, 460.1330, 486.0528, 521.2222, 589.4394,
                648.7493, 707.8825, 723.1160, 797.8695, 801.8115, 841.8672, 870.1260, 881.4449,
                899.9655, 930.6956, 989.4604, 1021.2232, 1103.6770, 1135.9615, 1168.2878,
                1190.1989, 1214.3894, 1218.8860, 1254.5501, 1309.8604, 1338.6382, 1365.6393,
                1378.5862, 1403.9202, 1407.5324, 1412.8142, 1494.4477, 1512.4301, 1517.3790,
                1583.4212, 1664.0517, 1680.3545, 1705.0657, 3031.7108, 3045.5113, 3072.2145,
                3090.7889, 3154.4370, 3166.1899, 3195.4020, 3452.9506, 3537.6228, 3752.6482,
                3754.2341,
            ],
        },
        DopamineShermoCase {
            source_index: 2,
            electronic_energy: -516.686002705,
            shermo_zpe: 0.183579,
            shermo_gcorr: 0.148152,
            shermo_g: -516.5378507,
            shermo_s: 414.836,
            atoms: &[
                ("O", -2.0954950000, 1.9161830000, -0.2110490000),
                ("O", -3.2724610000, -0.3487350000, 0.5271180000),
                ("N", 2.9256780000, 1.0041210000, 1.1356890000),
                ("C", 2.2455480000, -0.3868060000, -0.8982860000),
                ("C", 0.7727530000, -0.4096820000, -0.5709250000),
                ("C", 3.1288820000, -0.2193450000, 0.3624990000),
                ("C", 0.0165590000, 0.7721770000, -0.5752050000),
                ("C", 0.1401770000, -1.5912820000, -0.1807350000),
                ("C", -1.3281770000, 0.7856230000, -0.2104330000),
                ("C", -1.2064350000, -1.5900260000, 0.1891390000),
                ("C", -1.9516840000, -0.4133970000, 0.1807740000),
                ("H", 2.4641970000, 0.4342140000, -1.5946070000),
                ("H", 2.5304970000, -1.3170120000, -1.4070840000),
                ("H", 2.9524070000, -1.0698120000, 1.0323510000),
                ("H", 4.1843400000, -0.2627580000, 0.0666940000),
                ("H", 0.4838680000, 1.7065480000, -0.8838580000),
                ("H", 0.6981880000, -2.5234760000, -0.1655950000),
                ("H", -1.6903220000, -2.5189740000, 0.4857600000),
                ("H", 1.9459660000, 1.0681180000, 1.4105350000),
                ("H", 3.1040180000, 1.8157350000, 0.5444440000),
                ("H", -1.5477960000, 2.6557520000, -0.5161620000),
                ("H", -3.5672060000, -1.2403320000, 0.7681920000),
            ],
            frequencies: &[
                41.4771, 77.2764, 131.3238, 183.0590, 247.8286, 291.5634, 312.3057, 329.3603,
                334.4013, 346.8834, 375.2275, 430.9022, 460.9996, 479.6875, 530.9105, 589.2314,
                645.9105, 708.7977, 724.6108, 796.9536, 806.2056, 830.7814, 869.1942, 875.4488,
                907.1324, 934.0240, 977.6575, 1029.9863, 1100.9456, 1137.3062, 1162.9648,
                1193.6067, 1213.4270, 1220.3940, 1254.3771, 1310.2145, 1341.0972, 1361.7581,
                1381.5977, 1399.3881, 1408.2625, 1412.6464, 1492.3084, 1512.1098, 1517.8566,
                1582.6396, 1663.2892, 1682.0081, 1703.9307, 3031.2092, 3046.8382, 3072.9276,
                3092.3463, 3155.9617, 3165.7901, 3193.9919, 3453.7494, 3539.8667, 3753.2148,
                3754.5483,
            ],
        },
        DopamineShermoCase {
            source_index: 3,
            electronic_energy: -516.684513273,
            shermo_zpe: 0.183337,
            shermo_gcorr: 0.147552,
            shermo_g: -516.5369609,
            shermo_s: 419.595,
            atoms: &[
                ("O", 2.3536210000, 1.9101680000, -0.0447850000),
                ("O", 3.4650390000, -0.4775630000, -0.3908240000),
                ("N", -4.3550700000, 0.2542540000, -0.4804810000),
                ("C", -2.1164710000, -0.1006170000, 0.6883950000),
                ("C", -0.6319500000, -0.2333830000, 0.4523360000),
                ("C", -2.9057580000, 0.1155630000, -0.6226200000),
                ("C", 0.1752280000, 0.9086570000, 0.3434100000),
                ("C", -0.0355590000, -1.4804520000, 0.2666060000),
                ("C", 1.5355470000, 0.8207580000, 0.0624550000),
                ("C", 1.3292550000, -1.5817930000, -0.0157890000),
                ("C", 2.1249750000, -0.4446050000, -0.1212040000),
                ("H", -2.3204590000, 0.7416990000, 1.3640850000),
                ("H", -2.4988180000, -1.0024180000, 1.1849120000),
                ("H", -2.5245620000, 1.0124400000, -1.1262090000),
                ("H", -2.7068850000, -0.7234940000, -1.3001430000),
                ("H", -0.2675560000, 1.8941880000, 0.4854790000),
                ("H", -0.6342610000, -2.3837960000, 0.3450720000),
                ("H", 1.7857910000, -2.5605090000, -0.1530420000),
                ("H", -4.5642910000, 1.0312330000, 0.1459340000),
                ("H", -4.7346650000, -0.5765750000, -0.0272830000),
                ("H", 1.8194340000, 2.7061870000, 0.1002640000),
                ("H", 3.7308850000, -1.4043530000, -0.4923640000),
            ],
            frequencies: &[
                34.2557, 77.3843, 95.7555, 176.2515, 254.8474, 292.8011, 307.0734, 317.7230,
                321.1826, 334.6555, 342.8770, 396.3064, 461.3414, 477.2933, 551.4862, 592.7079,
                641.0585, 707.8735, 764.0140, 772.7767, 801.9542, 808.5497, 846.4104, 887.1048,
                903.3440, 970.6685, 997.0761, 1034.9751, 1112.6883, 1121.8947, 1148.2900,
                1190.7966, 1214.0027, 1220.6622, 1302.9205, 1319.2088, 1325.5851, 1345.5854,
                1379.7507, 1401.1147, 1403.6192, 1407.8686, 1494.2243, 1510.0266, 1527.9793,
                1583.4608, 1664.8165, 1682.2065, 1701.8762, 3025.9138, 3052.2191, 3062.4279,
                3097.7414, 3152.5385, 3165.0516, 3193.2810, 3453.3166, 3537.2964, 3753.1363,
                3754.4792,
            ],
        },
    ];

    // A log of two frequency analyses gives the energy, the modes, and the
    // symmetry number of the last one, never a mix of both (issue #22).
    #[test]
    fn a_log_of_two_analyses_reads_the_last() {
        let gaussian = " SCF Done:  E(UHF) =  -149.0 A.U. after 10 cycles\n Harmonic frequencies (cm**-1)\n Frequencies -- 1000.00\n Rotational symmetry number  1.\n Normal termination of Gaussian 16\n SCF Done:  E(UHF) =  -150.0 A.U. after 10 cycles\n Harmonic frequencies (cm**-1)\n Frequencies -- 2000.00\n Rotational symmetry number  2.\n Normal termination of Gaussian 16\n";
        let log = parse_gaussian_thermo_log(gaussian).unwrap();
        assert_eq!(log.frequencies_cm, vec![2000.0]);
        assert_eq!(log.electronic_energy_hartree, Some(-150.0));
        assert_eq!(log.rotational_symmetry_number, Some(2));
        // A later step without frequencies does not lend its energy.
        let later = format!("{gaussian} SCF Done:  E(UHF) =  -151.0 A.U. after 10 cycles\n Normal termination of Gaussian 16\n");
        let log = parse_gaussian_thermo_log(&later).unwrap();
        assert_eq!(log.electronic_energy_hartree, Some(-150.0));
        assert_eq!(log.frequencies_cm, vec![2000.0]);

        let section = |energy: &str, frequency: &str, symmetry: usize| {
            format!("FINAL SINGLE POINT ENERGY {energy}\nVIBRATIONAL FREQUENCIES\n-----------\n  0: {frequency} cm**-1\nNORMAL MODES\nSymmetry Number: {symmetry}\n****ORCA TERMINATED NORMALLY****\n")
        };
        let orca = format!(
            "{}{}",
            section("-149.0", "1000.00", 1),
            section("-150.0", "2000.00", 2)
        );
        let log = parse_orca_thermo_log(&orca).unwrap();
        assert_eq!(log.frequencies_cm, vec![2000.0]);
        assert_eq!(log.electronic_energy_hartree, Some(-150.0));
        assert_eq!(log.rotational_symmetry_number, Some(2));
    }

    // Water has 3N-6 = 3 modes; a table of one is a partial Hessian or a cut log
    // and would lose the zero-point energy of the other two (issue #34).
    #[test]
    fn a_table_short_of_modes_is_refused() {
        assert_eq!(missing_modes(3, &[1595.0]), Some((1, 3)));
        assert_eq!(missing_modes(3, &[-12.3, 1595.0, 3657.0]), None);
        // ORCA's zeros for translations and rotations are not modes.
        assert_eq!(
            missing_modes(3, &[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1595.0, 3657.0]),
            Some((2, 3))
        );
        assert_eq!(missing_modes(2, &[2000.0]), None);
        assert_eq!(missing_modes(2, &[]), Some((0, 1)));
        // Linear CO2 has 3N-5 = 4.
        assert_eq!(missing_modes(3, &[667.0, 667.0, 1333.0, 2349.0]), None);
        assert_eq!(missing_modes(1, &[]), None);

        let short = " SCF Done:  E(RHF) =  -76.0 A.U. after 10 cycles\n Frequencies --   1595.00\n Rotational symmetry number  2.\n Normal termination of Gaussian 16\n";
        let options = ThermoOptions {
            engine: ThermoEngine::Gaussian,
            ..ThermoOptions::default()
        };
        let error = thermo_frame(&water_frame(), short, &options)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("the frequency table has 1 vibrational mode, but a molecule of 3 atoms has 3 (3N-6)"),
            "{error}"
        );
        let full = short.replace("1595.00", "1595.00   3657.00   3756.00");
        assert!(thermo_frame(&water_frame(), &full, &options).is_ok());
    }

    #[test]
    fn rewriting_frequency_labels_preserves_quoted_fields_and_updates_the_frame() {
        let input = r#"0 1 G = -2.0 eV T = 123 Gcorr=-0.1 note="G=-1   T=123" original_comment = 'x G=-3 T=77' "#;
        let frame =
            &crate::xyz::parse_xyz(&format!("2\n{input}\nH 0 0 0\nH 0 0 0.74\n"), "pair", None)
                .unwrap()[0];
        let log = "FINAL SINGLE POINT ENERGY -1.0\nVIBRATIONAL FREQUENCIES\n  1: 4100.00 cm**-1\n";
        let (out, props) = thermo_frame(frame, log, &ThermoOptions::default()).unwrap();
        let reread = crate::xyz::parse_comment(&out.comment, None).unwrap();
        assert_eq!(reread.metadata["T"], "298.15");
        assert_eq!(reread.metadata["original_comment"], "x G=-3 T=77");
        assert_eq!(reread.metadata["note"], "G=-1   T=123");
        assert_eq!(out.metadata, reread.metadata);
        assert_eq!(out.energy_key, reread.energy_key);
        assert!(!out.comment.contains("eV"));
        assert!((reread.energy_hartree.unwrap() - props.g_hartree).abs() < 1e-10);
    }

    #[test]
    fn combined_conditions_come_only_from_the_correction() {
        let frames = |label: &str| {
            crate::xyz::parse_xyz(&format!("2\n{label}\nH 0 0 0\nH 0 0 0.74\n"), "pair", None)
                .unwrap()
        };
        let sp = frames("E =-27.211386245988 eV T = 298.15 P=1 standard_state=gas standard_pressure_atm=1 G = -2.0 a.u. Gcorr=0");
        for (conditions, label) in [
            ("T=450 standard_state=molar standard_concentration_m=1", "G"),
            ("", "Gibbs"),
        ] {
            let corr = frames(&format!("Gcorr=0.010 {conditions}"));
            let options = ThermoCombineOptions {
                output_key: label.to_string(),
                ..ThermoCombineOptions::default()
            };
            let (out, _) = combine_thermo_frames(sp.clone(), &corr, &options).unwrap();
            let frame = &out[0].0;
            let reread = crate::xyz::parse_comment(&frame.comment, None).unwrap();
            for key in [
                "T",
                "P",
                "standard_state",
                "standard_pressure_atm",
                "standard_concentration_m",
            ] {
                assert_eq!(reread.metadata.get(key), corr[0].metadata.get(key), "{key}");
            }
            assert_eq!(frame.metadata, reread.metadata);
            assert_eq!(frame.energy_key.as_deref(), Some(label));
            assert_eq!(frame.energy_key, reread.energy_key);
            assert!((reread.energy_hartree.unwrap() + 0.99).abs() < 1e-10);
        }
    }

    // Issue #21: a unit written beside a labelled energy is the unit of that
    // number, for the ensemble's key and for each term `combine` adds.
    #[test]
    fn labelled_energies_keep_the_unit_written_beside_them() {
        let keys = ["G".to_string()];
        for gap in [
            "0.000654459079",
            "0.017808738779 eV",
            "0.410679272418 kcal/mol",
        ] {
            let unit = gap.split_once(' ').map_or("", |(_, unit)| unit);
            let text = format!(
                "2\nG=0 {unit} T=298.15\nH 0 0 0\nH 0 0 0.74\n2\nG={gap} T=298.15\nH 0 0 0\nH 0 0 0.74\n"
            );
            let frames = crate::xyz::parse_xyz(&text, "two.xyz", Some(&keys)).unwrap();
            let result = thermo_ensemble(&frames, &ThermoEnsembleOptions::default()).unwrap();
            assert_close(gap, result.frames[1].relative_kcal_mol, 0.410679, 1e-5);
            assert_close(gap, result.frames[1].weight, 1.0 / 3.0, 1e-6);
        }

        let sp = crate::xyz::parse_xyz(
            "2\nE=-27.211386245988 eV\nH 0 0 0\nH 0 0 0.74\n",
            "sp.xyz",
            Some(&["E".to_string()]),
        )
        .unwrap();
        let correction =
            crate::xyz::parse_xyz("2\nGcorr=0.010000\nH 0 0 0\nH 0 0 0.74\n", "corr.xyz", None)
                .unwrap();
        let (_, results) =
            combine_thermo_frames(sp, &correction, &ThermoCombineOptions::default()).unwrap();
        assert_close("combined G", results[0].value_hartree, -0.99, 1e-9);
    }

    // A frame read by its free energy lends no electronic energy: `combine` asks
    // for `E`, and a frame that has only `G` must say so rather than add to it.
    #[test]
    fn a_free_energy_is_not_taken_for_an_electronic_one() {
        let sp = crate::xyz::parse_xyz(
            "2\nG=-1.0\nH 0 0 0\nH 0 0 0.74\n",
            "sp.xyz",
            Some(&["G".to_string()]),
        )
        .unwrap();
        let correction =
            crate::xyz::parse_xyz("2\nGcorr=0.010000\nH 0 0 0\nH 0 0 0.74\n", "corr.xyz", None)
                .unwrap();
        let error = combine_thermo_frames(sp, &correction, &ThermoCombineOptions::default())
            .unwrap_err()
            .to_string();
        assert!(error.contains("no numeric 'E'"), "{error}");
    }

    // Issue #37: with no energy in the log, the electronic energy is the frame's
    // `E`, never its `G`, which the XYZ reader prefers.
    #[test]
    fn a_log_without_an_energy_takes_the_frames_electronic_energy() {
        let frame = &crate::xyz::parse_xyz(
            "3\nE=-76.0 G=-75.9\nO 0 0 0\nH 0.76 0.59 0\nH -0.76 0.59 0\n",
            "water.xyz",
            None,
        )
        .unwrap()[0];
        assert_eq!(frame.energy_key.as_deref(), Some("G"));
        let log = ThermoLogData {
            electronic_energy_hartree: None,
            frequencies_cm: vec![1595.0, 3657.0, 3756.0],
            rotational_symmetry_number: Some(2),
            multiplicity: None,
            atom_masses: None,
        };
        let options = ThermoOptions::default();
        let properties = calculate_rrho(frame, &log, &options).unwrap();
        assert_close(
            "G",
            properties.g_hartree,
            -76.0 + properties.g_correction_hartree,
            1e-12,
        );

        let only_g = &crate::xyz::parse_xyz(
            "3\nG=-75.9\nO 0 0 0\nH 0.76 0.59 0\nH -0.76 0.59 0\n",
            "water.xyz",
            None,
        )
        .unwrap()[0];
        let error = calculate_rrho(only_g, &log, &options)
            .unwrap_err()
            .to_string();
        assert!(error.contains("a free energy G= is not one"), "{error}");
    }

    // Issue #23: free energies computed at different temperatures make no
    // ensemble, and an explicit -T must match theirs; with none given, theirs
    // is the Boltzmann temperature.
    #[test]
    fn an_ensemble_of_free_energies_uses_their_temperature() {
        let keys = ["G".to_string()];
        let read = |second_t: &str| {
            let text = format!(
                "2\nG=0 T=298.15\nH 0 0 0\nH 0 0 0.74\n2\nG=0.000654459079 T={second_t}\nH 0 0 0\nH 0 0 0.74\n"
            );
            crate::xyz::parse_xyz(&text, "mixed.xyz", Some(&keys)).unwrap()
        };
        let error = thermo_ensemble(&read("400"), &ThermoEnsembleOptions::default())
            .unwrap_err()
            .to_string();
        assert!(error.contains("different temperatures"), "{error}");

        let frames = read("298.15");
        let result = thermo_ensemble(&frames, &ThermoEnsembleOptions::default()).unwrap();
        assert_eq!(result.temperature, 298.15);
        assert_close("weight", result.frames[1].weight, 1.0 / 3.0, 1e-6);
        let options = ThermoEnsembleOptions {
            temperature: Some(400.0),
            ..ThermoEnsembleOptions::default()
        };
        let error = thermo_ensemble(&frames, &options).unwrap_err().to_string();
        assert!(error.contains("computed at 298.15 K"), "{error}");

        // An energy that is not a free energy carries no temperature of its own.
        let electronic = crate::xyz::parse_xyz(
            "2\nE=0\nH 0 0 0\nH 0 0 0.74\n2\nE=0.001\nH 0 0 0\nH 0 0 0.74\n",
            "e.xyz",
            Some(&["E".to_string()]),
        )
        .unwrap();
        let options = ThermoEnsembleOptions {
            energy_key: "E".to_string(),
            temperature: Some(400.0),
            ..ThermoEnsembleOptions::default()
        };
        assert_eq!(
            thermo_ensemble(&electronic, &options).unwrap().temperature,
            400.0
        );
    }

    // Issue #39: a matching ID does not make a correction belong to a molecule.
    #[test]
    fn combine_refuses_a_correction_of_another_species() {
        let sp = crate::xyz::parse_xyz(
            "2\n0 1 E=-1.1 id=one\nH 0 0 0\nH 0 0 0.74\n",
            "sp.xyz",
            Some(&["E".to_string()]),
        )
        .unwrap();
        let water = crate::xyz::parse_xyz(
            "3\n0 1 Gcorr=0.02 id=one\nO 0 0 0\nH 0.76 0.59 0\nH -0.76 0.59 0\n",
            "corr.xyz",
            None,
        )
        .unwrap();
        let options = ThermoCombineOptions {
            align_by: Some("id".to_string()),
            ..ThermoCombineOptions::default()
        };
        let error = combine_thermo_frames(sp.clone(), &water, &options)
            .unwrap_err()
            .to_string();
        assert!(error.contains("id='one'"), "{error}");
        assert!(error.contains("H2 in"), "{error}");
        assert!(error.contains("H2O in"), "{error}");

        let triplet = crate::xyz::parse_xyz(
            "2\n0 3 Gcorr=0.02 id=one\nH 0 0 0.74\nH 0 0 0\n",
            "corr.xyz",
            None,
        )
        .unwrap();
        let error = combine_thermo_frames(sp.clone(), &triplet, &options)
            .unwrap_err()
            .to_string();
        assert!(error.contains("multiplicity 1"), "{error}");

        // Atom order and a state stated on one side only are fine.
        let unstated = crate::xyz::parse_xyz(
            "2\nGcorr=0.02 id=one\nH 0 0 0.74\nH 0 0 0\n",
            "corr.xyz",
            None,
        )
        .unwrap();
        let (_, results) = combine_thermo_frames(sp, &unstated, &options).unwrap();
        assert_close("G", results[0].value_hartree, -1.08, 1e-12);
    }

    // Issue #24: a triplet's G lies RT ln 3 below the singlet's with everything
    // else equal, and the frame's and the log's multiplicity must agree.
    #[test]
    fn open_shell_free_energies_count_the_spin_states() {
        let options = ThermoOptions {
            engine: ThermoEngine::Gaussian,
            ..ThermoOptions::default()
        };
        let run = |multiplicity: u32| {
            let frame = &crate::xyz::parse_xyz(
                &format!("2\n0 {multiplicity} E=-149.0\nO 0 0 0\nO 0 0 1.20\n"),
                "o2.xyz",
                None,
            )
            .unwrap()[0];
            let log = format!(
                " Charge = 0 Multiplicity = {multiplicity}\n SCF Done:  E(UHF) =  -150.0 A.U. after 10 cycles\n Harmonic frequencies (cm**-1)\n Frequencies -- 2000.00\n Rotational symmetry number  2.\n Normal termination of Gaussian 16\n"
            );
            thermo_frame(frame, &log, &options)
        };
        let (singlet_frame, singlet) = run(1).unwrap();
        let (triplet_frame, triplet) = run(3).unwrap();
        assert_close(
            "G(triplet) - G(singlet)",
            hartree_to_kcal_mol(triplet.g_hartree - singlet.g_hartree),
            -0.650911,
            1e-6,
        );
        assert_eq!(triplet.h_hartree, singlet.h_hartree);
        assert!(singlet_frame.comment.contains("spin_multiplicity=1"));
        assert!(triplet_frame.comment.contains("spin_multiplicity=3"));

        let frame =
            &crate::xyz::parse_xyz("2\n0 1\nO 0 0 0\nO 0 0 1.20\n", "o2.xyz", None).unwrap()[0];
        let log = " Charge = 0 Multiplicity = 3\n SCF Done:  E(UHF) =  -150.0 A.U. after 10 cycles\n Frequencies -- 2000.00\n Normal termination of Gaussian 16\n";
        let error = thermo_frame(frame, log, &options).unwrap_err().to_string();
        assert!(error.contains("computed with multiplicity 3"), "{error}");

        // A frame that states no multiplicity takes the log's.
        let unstated = &crate::xyz::parse_xyz("2\nE=-149.0\nO 0 0 0\nO 0 0 1.20\n", "o2.xyz", None)
            .unwrap()[0];
        let (_, properties) = thermo_frame(unstated, log, &options).unwrap();
        assert_eq!(properties.spin_multiplicity, 3);
    }

    // Issue #38: the masses a Gaussian log states are the ones its frequencies
    // used, and the translational and rotational terms take them too.
    #[test]
    fn gaussian_isotope_masses_reach_translation_and_rotation() {
        let options = ThermoOptions {
            engine: ThermoEngine::Gaussian,
            ..ThermoOptions::default()
        };
        let frame =
            &crate::xyz::parse_xyz("2\n0 1\nH 0 0 0\nH 0 0 0.74\n", "h2.xyz", None).unwrap()[0];
        let log = |masses: &str| {
            format!(
                " SCF Done:  E(RHF) =  -76.0 A.U. after 10 cycles\n Frequencies -- 2000.00\n Rotational symmetry number  2.\n{masses} Normal termination of Gaussian 16\n"
            )
        };
        let (_, light) = thermo_frame(frame, &log(""), &options).unwrap();
        let heavy_lines = " Atom     1 has atomic number  1 and mass   2.01410\n Atom     2 has atomic number  1 and mass   2.01410\n";
        let (_, heavy) = thermo_frame(frame, &log(heavy_lines), &options).unwrap();
        let ratio = 2.01410_f64 / 1.00784;
        let expected = -2.5 * GAS_CONSTANT * 298.15 * ratio.ln() / HARTREE_J_MOL;
        assert_close(
            "G(D2) - G(H2)",
            hartree_to_kcal_mol(heavy.g_hartree - light.g_hartree),
            hartree_to_kcal_mol(expected),
            1e-6,
        );

        // Masses for another molecule are refused.
        let oxygen = " Atom     1 has atomic number  8 and mass  15.99491\n Atom     2 has atomic number  1 and mass   1.00783\n";
        let error = thermo_frame(frame, &log(oxygen), &options)
            .unwrap_err()
            .to_string();
        assert!(error.contains("atomic number 8"), "{error}");
        let one = " Atom     1 has atomic number  1 and mass   2.01410\n";
        let error = thermo_frame(frame, &log(one), &options)
            .unwrap_err()
            .to_string();
        assert!(error.contains("masses for 1 atoms"), "{error}");
    }

    #[test]
    fn appended_orca_job_can_print_its_energy_after_the_modes() {
        let section = |freq, energy| {
            format!("VIBRATIONAL FREQUENCIES\n  5: {freq} cm**-1\nNORMAL MODES\nFINAL SINGLE POINT ENERGY {energy}\n****ORCA TERMINATED NORMALLY****\n")
        };
        let last = section(2000, -1.1);
        let expected = parse_orca_thermo_log(&last).unwrap();
        let actual = parse_orca_thermo_log(&(section(1000, -1.0) + &last)).unwrap();
        assert_eq!(actual.electronic_energy_hartree, Some(-1.1));
        assert_eq!(actual.frequencies_cm, expected.frequencies_cm);
    }
}
