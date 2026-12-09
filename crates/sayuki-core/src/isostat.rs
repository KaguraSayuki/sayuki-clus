mod export;
mod permutation;
mod sweep;

use crate::xyz::{
    energy_kind, parse_float, validate_finite_coordinates, xyz_text, Atom, EnergyKind, EnergyUnit,
    Frame, DEFAULT_ENERGY_KEYS,
};
use crate::{Result, SayukiError};
use permutation::{permutation_rmsd, permutation_superposition, AtomClasses, Superposition};
use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

pub use export::{
    align_members, extraction_frames, isostat_document, isostat_json, isostat_tsv, object,
    validate_extraction, ExportPaths, Json, MemberAlignment, DEFAULT_EXTRACT_OUTPUT,
};
pub use sweep::{
    planned_sweep_grid, sweep_table, sweep_thresholds, sweep_tsv, SweepAxis, SweepAxisSummary,
    SweepGrid, SweepPlateau, SweepPoint, SweepRequest, SweepResult,
};

pub const HARTREE_TO_KCAL_MOL: f64 = 627.5094740631;
pub const KB_HARTREE_PER_K: f64 = 3.166811563e-6;

pub const DEFAULT_TEMPERATURE_K: f64 = 298.15;
pub const DEFAULT_ENERGY_THRESHOLD_KCAL: f64 = 0.25;
// CREST defaults, from `confparse.f90` in the CREST source: ETHR, RTHR, BTHR2.
pub const CREGEN_ENERGY_THRESHOLD_KCAL: f64 = 0.05;
pub const CREGEN_RMSD_THRESHOLD_ANGSTROM: f64 = 0.125;
pub const CREGEN_ROTATIONAL_THRESHOLD: f64 = 0.01;
// Two T values closer than this are the same temperature printed differently.
const TEMPERATURE_MATCH_TOLERANCE_K: f64 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IsostatMode {
    Fast,
    Cregen,
}

impl IsostatMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fast => "fast",
            Self::Cregen => "cregen",
        }
    }
}

pub fn parse_isostat_mode(raw: &str) -> Result<IsostatMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "fast" => Ok(IsostatMode::Fast),
        "cregen" => Ok(IsostatMode::Cregen),
        other => Err(SayukiError::new(format!(
            "isostat mode expects fast or cregen, got {}",
            other
        ))),
    }
}

pub fn parse_atom_selection(raw: &str) -> Result<Vec<usize>> {
    parse_atom_list(raw, 2, "subrmsd atom selection")
}

pub fn parse_atom_exclusion(raw: &str) -> Result<Vec<usize>> {
    parse_atom_list(raw, 1, "PCA atom exclusion")
}

pub fn parse_dihedral_selection(raw: &str) -> Result<Vec<DihedralSpec>> {
    // CLI/config dihedral specs are 1-based because users copy atom labels from
    // molecular viewers and XYZ files. DihedralSpec normalizes to 0-based
    // indices at construction time so PCA feature generation can stay purely
    // array-index based.
    let normalized = raw.replace([',', ':', ';'], " ");
    let mut dihedrals = Vec::new();
    for item in normalized.split_whitespace() {
        let parts = item
            .split(['-', '_'])
            .filter(|part| !part.trim().is_empty())
            .collect::<Vec<_>>();
        if parts.len() != 4 {
            return Err(SayukiError::new(format!(
                "dihedral spec expects 1-2-3-4 style entries, got {}",
                item
            )));
        }
        let mut indices = [0usize; 4];
        for (idx, part) in parts.iter().enumerate() {
            indices[idx] = part.parse::<usize>().map_err(|_| {
                SayukiError::new(format!(
                    "dihedral atom index expects a positive integer, got {}",
                    part
                ))
            })?;
        }
        dihedrals.push(DihedralSpec::new_one_based(
            indices[0], indices[1], indices[2], indices[3],
        )?);
    }
    if dihedrals.is_empty() {
        return Err(SayukiError::new("dihedral spec is empty"));
    }
    Ok(dihedrals)
}

fn parse_atom_list(raw: &str, min_count: usize, label: &str) -> Result<Vec<usize>> {
    let mut selected = BTreeSet::new();
    for token in raw.replace(',', " ").split_whitespace() {
        let token = token.trim();
        if token.is_empty() {
            continue;
        }
        if let Some((start, end)) = token.split_once('-') {
            let start = parse_atom_index(start, token)?;
            let end = parse_atom_index(end, token)?;
            if end < start {
                return Err(SayukiError::new(format!(
                    "atom range {} must be ascending",
                    token
                )));
            }
            for index in start..=end {
                selected.insert(index);
            }
        } else {
            selected.insert(parse_atom_index(token, token)?);
        }
    }
    let atoms = selected.into_iter().collect::<Vec<_>>();
    if atoms.len() < min_count {
        return Err(SayukiError::new(format!(
            "{} must contain at least {} atom{}",
            label,
            min_count,
            if min_count == 1 { "" } else { "s" }
        )));
    }
    Ok(atoms)
}

fn parse_atom_index(raw: &str, label: &str) -> Result<usize> {
    let value = raw
        .trim()
        .parse::<usize>()
        .map_err(|_| SayukiError::new(format!("invalid atom selection token {}", label)))?;
    if value == 0 {
        return Err(SayukiError::new(
            "atom selections are 1-based and must be positive",
        ));
    }
    Ok(value - 1)
}

fn atom_selection_label(indices: &[usize]) -> String {
    indices
        .iter()
        .map(|index| (index + 1).to_string())
        .collect::<Vec<_>>()
        .join(",")
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DihedralSpec {
    atoms: [usize; 4],
}

impl DihedralSpec {
    pub fn new_one_based(a: usize, b: usize, c: usize, d: usize) -> Result<Self> {
        if a == 0 || b == 0 || c == 0 || d == 0 {
            return Err(SayukiError::new(
                "dihedral atom indices are 1-based and must be positive",
            ));
        }
        let atoms = [a - 1, b - 1, c - 1, d - 1];
        let unique = atoms.iter().copied().collect::<BTreeSet<_>>();
        if unique.len() != 4 {
            return Err(SayukiError::new(format!(
                "dihedral {}-{}-{}-{} must contain four distinct atoms",
                a, b, c, d
            )));
        }
        Ok(Self { atoms })
    }

    pub fn atoms(&self) -> [usize; 4] {
        self.atoms
    }

    pub fn one_based_label(&self) -> String {
        format!(
            "{}-{}-{}-{}",
            self.atoms[0] + 1,
            self.atoms[1] + 1,
            self.atoms[2] + 1,
            self.atoms[3] + 1
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopologyMode {
    Off,
    Filter,
}

impl TopologyMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Filter => "filter",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Cluster {
    pub representative: Frame,
    pub fingerprint: DistanceFingerprint,
    pub rotational_constants: [f64; 3],
    pub members: Vec<Frame>,
}

impl Cluster {
    pub fn new(
        representative: Frame,
        fingerprint: DistanceFingerprint,
        rotational_constants: [f64; 3],
    ) -> Self {
        Self {
            members: vec![representative.clone()],
            representative,
            fingerprint,
            rotational_constants,
        }
    }

    pub fn count(&self) -> usize {
        self.members.len()
    }
}

#[derive(Clone, Debug)]
pub struct ClusterStats {
    pub delta_e_kcal: f64,
    // The nearest other cluster within the energy threshold, by fingerprint,
    // RMSD, and rotational constants; `None` when no other cluster lies within
    // it, or when the measure was not asked for. RMSD is given only below twice
    // the RMSD threshold. See `nearest_clusters`.
    pub struct_min_angstrom: Option<f64>,
    pub rmsd_min_angstrom: Option<f64>,
    pub rot_min_relative: Option<f64>,
    pub boltzmann_weight: Option<f64>,
    // 2 when this cluster also stands for an unseen mirror-image conformer.
    pub mirror_degeneracy: usize,
}

#[derive(Clone, Debug)]
pub struct PcaClusterCoordinate {
    pub values: Vec<f64>,
}

#[derive(Clone, Debug)]
pub struct PcaAnalysis {
    pub component_count: usize,
    pub feature_count: usize,
    pub atom_count: usize,
    pub excluded_atoms: Option<Vec<usize>>,
    pub explained_variance: Vec<f64>,
    pub coordinates: Vec<PcaClusterCoordinate>,
}

#[derive(Clone, Debug)]
pub struct DihedralPcaClusterCoordinate {
    pub angles_deg: Vec<f64>,
    pub values: Vec<f64>,
    pub kmeans_cluster: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct DihedralPcaAnalysis {
    pub component_count: usize,
    pub dihedral_count: usize,
    pub feature_count: usize,
    pub dihedrals: Vec<DihedralSpec>,
    pub explained_variance: Vec<f64>,
    pub coordinates: Vec<DihedralPcaClusterCoordinate>,
    pub kmeans_k: Option<usize>,
    pub kmeans_iterations: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetadataSummary {
    pub key: String,
    pub values: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IsostatProvenance {
    pub energy_keys: Vec<String>,
    pub observed_energy_keys: Vec<String>,
    pub thermo_metadata: Vec<MetadataSummary>,
    pub imaginary_frequency_frame_count: usize,
    pub max_imaginary_frequencies: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct IsostatResult {
    pub clusters: Vec<Cluster>,
    pub stats: Vec<ClusterStats>,
    pub mode: IsostatMode,
    pub input_count: usize,
    pub selected_count: usize,
    pub energy_window_filtered_count: usize,
    pub topology_filtered_count: usize,
    pub population_filtered_count: usize,
    pub geom_threshold: f64,
    pub energy_threshold_kcal: f64,
    pub energy_window_kcal: Option<f64>,
    pub rmsd_threshold_angstrom: Option<f64>,
    pub rotational_threshold: Option<f64>,
    pub boltzmann_threshold: Option<f64>,
    pub cumulative_population: Option<f64>,
    pub retained_population: f64,
    pub allow_reflection: bool,
    pub mirror_degeneracy: bool,
    pub temperature: f64,
    pub topology_mode: TopologyMode,
    pub topology_scale: f64,
    pub topology_reference_label: Option<String>,
    pub subrmsd_atoms: Option<Vec<usize>>,
    pub pca: Option<PcaAnalysis>,
    pub dihedral_pca: Option<DihedralPcaAnalysis>,
    pub provenance: IsostatProvenance,
    // The explicit `energy_unit` option, if any. Stored energies are Hartree.
    pub input_energy_unit: Option<EnergyUnit>,
}

#[derive(Clone, Debug)]
pub struct IsostatOptions {
    pub mode: IsostatMode,
    pub geom_threshold: f64,
    // `None` lets the mode and the energy kind choose. See
    // `default_energy_threshold`.
    pub energy_threshold_kcal: Option<f64>,
    pub energy_window_kcal: Option<f64>,
    pub rmsd_threshold_angstrom: Option<f64>,
    pub rotational_threshold: Option<f64>,
    pub boltzmann_threshold: Option<f64>,
    pub cumulative_population: Option<f64>,
    /// Job selections with nominated stereocenters allow only proper rotations.
    pub allow_reflection: bool,
    pub mirror_degeneracy: bool,
    // `None` adopts the `T` recorded with free energies, else 298.15 K.
    pub temperature: Option<f64>,
    pub top: Option<usize>,
    pub energy_keys: Option<Vec<String>>,
    // Unit of energies whose comment states none. `None` means Hartree, except
    // that extended XYZ is refused: see `reject_unstated_extxyz_energies`.
    pub energy_unit: Option<EnergyUnit>,
    pub topology_mode: TopologyMode,
    pub topology_scale: f64,
    pub topology_reference: Option<Frame>,
    pub topology_reference_path: Option<PathBuf>,
    pub topology_reference_label: Option<String>,
    pub subrmsd_atoms: Option<Vec<usize>>,
    pub pca: bool,
    pub pca_components: usize,
    pub pca_exclude_atoms: Option<Vec<usize>>,
    pub dihedral_pca: Option<Vec<DihedralSpec>>,
    pub dihedral_kmeans: Option<usize>,
    // Whether to report each cluster's nearest neighbour (DGmin, RMSDmin,
    // DRmin). Only the reports read them; a caller that needs the clusters and
    // their weights alone, such as the job model's selection, turns it off.
    pub nearest_clusters: bool,
}

impl Default for IsostatOptions {
    fn default() -> Self {
        Self {
            mode: IsostatMode::Fast,
            geom_threshold: 0.1,
            energy_threshold_kcal: None,
            energy_window_kcal: None,
            rmsd_threshold_angstrom: None,
            rotational_threshold: None,
            boltzmann_threshold: None,
            cumulative_population: None,
            allow_reflection: true,
            mirror_degeneracy: true,
            temperature: None,
            top: None,
            energy_keys: None,
            energy_unit: None,
            topology_mode: TopologyMode::Off,
            topology_scale: 1.25,
            topology_reference: None,
            topology_reference_path: None,
            topology_reference_label: None,
            subrmsd_atoms: None,
            pca: false,
            pca_components: 2,
            pca_exclude_atoms: None,
            dihedral_pca: None,
            dihedral_kmeans: None,
            nearest_clusters: true,
        }
    }
}

// Duplicate detection needs an energy tolerance that matches the noise of the
// energy being compared. CREGEN's 0.05 kcal/mol suits electronic energies of
// converged structures. Free energies inherit extra noise from low-frequency
// modes, so one structure optimised twice can differ by more than that, and the
// tighter value would keep real duplicates apart.
pub fn default_energy_threshold(mode: IsostatMode, kind: EnergyKind) -> f64 {
    match (mode, kind) {
        (IsostatMode::Cregen, EnergyKind::Electronic) => CREGEN_ENERGY_THRESHOLD_KCAL,
        _ => DEFAULT_ENERGY_THRESHOLD_KCAL,
    }
}

impl IsostatOptions {
    // Dry runs have no frames to inspect, so the first requested key stands in
    // for the energy kind that `cluster_frames` reads from the data.
    pub fn planned_energy_threshold(&self) -> f64 {
        let kind = self
            .energy_keys
            .as_ref()
            .and_then(|keys| keys.first())
            .map(|key| energy_kind(key))
            .unwrap_or(EnergyKind::Electronic);
        self.energy_threshold_kcal
            .unwrap_or_else(|| default_energy_threshold(self.mode, kind))
    }

    pub fn planned_rmsd_threshold(&self) -> Option<f64> {
        self.rmsd_threshold_angstrom.or_else(|| {
            (self.mode == IsostatMode::Cregen).then_some(CREGEN_RMSD_THRESHOLD_ANGSTROM)
        })
    }

    pub fn planned_rotational_threshold(&self) -> Option<f64> {
        self.rotational_threshold
            .or_else(|| (self.mode == IsostatMode::Cregen).then_some(CREGEN_ROTATIONAL_THRESHOLD))
    }
}

/// Fill in the topology reference that `topology_reference_path` names.
/// `read_frames` reads that file; the engine passes its coordinate reader, so a
/// reference may be the same .gjf or .inp file the project started from. Only
/// the first frame's geometry matters.
pub fn resolve_topology_reference(
    options: &IsostatOptions,
    read_frames: impl FnOnce(&Path) -> Result<Vec<Frame>>,
) -> Result<IsostatOptions> {
    let mut resolved = options.clone();
    if resolved.topology_mode == TopologyMode::Off {
        return Ok(resolved);
    }
    if resolved.topology_reference.is_none() {
        if let Some(path) = &resolved.topology_reference_path {
            let mut frames = read_frames(path)?;
            let reference = frames.remove(0);
            resolved.topology_reference = Some(reference);
            resolved.topology_reference_label = Some(path.display().to_string());
        }
    }
    if resolved.topology_reference.is_some() && resolved.topology_reference_label.is_none() {
        resolved.topology_reference_label = Some("provided reference".to_string());
    }
    Ok(resolved)
}

/// Interatomic distances sorted within each element pair.
///
/// Sorting removes atom labels, so the fingerprint is blind to rigid motion and
/// to any atom exchange. Grouping by element pair keeps chemistry visible: a
/// flat sorted list cannot tell homotops such as Au2Ag2 on one framework apart,
/// because they share all their distances. It remains blind to mirror images.
#[derive(Clone, Debug, PartialEq)]
pub struct DistanceFingerprint {
    element_pairs: Vec<(String, String, usize)>,
    values: Vec<f64>,
}

impl DistanceFingerprint {
    pub fn values(&self) -> &[f64] {
        &self.values
    }
}

pub fn distance_fingerprint(frame: &Frame) -> DistanceFingerprint {
    let indices = (0..frame.atoms.len()).collect::<Vec<_>>();
    distance_fingerprint_for_atoms(frame, &indices)
}

fn distance_fingerprint_for_atoms(frame: &Frame, indices: &[usize]) -> DistanceFingerprint {
    let symbols = indices
        .iter()
        .map(|&index| normalized_symbol(&frame.atoms[index].symbol))
        .collect::<Vec<_>>();
    let mut groups: BTreeMap<(&str, &str), Vec<f64>> = BTreeMap::new();
    for (offset, &i) in indices.iter().enumerate() {
        for (other, &j) in indices.iter().enumerate().skip(offset + 1) {
            let (first, second) = (symbols[offset].as_str(), symbols[other].as_str());
            let key = if first <= second {
                (first, second)
            } else {
                (second, first)
            };
            groups
                .entry(key)
                .or_default()
                .push(atom_distance(frame, i, j));
        }
    }

    let mut element_pairs = Vec::with_capacity(groups.len());
    let mut values = Vec::new();
    for ((first, second), mut distances) in groups {
        distances.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
        element_pairs.push((first.to_string(), second.to_string(), distances.len()));
        values.extend(distances);
    }
    DistanceFingerprint {
        element_pairs,
        values,
    }
}

fn comparison_fingerprint(frame: &Frame, subrmsd_atoms: Option<&[usize]>) -> DistanceFingerprint {
    subrmsd_atoms
        .map(|indices| distance_fingerprint_for_atoms(frame, indices))
        .unwrap_or_else(|| distance_fingerprint(frame))
}

// Rotational constants follow the same atom selection as the other geometry
// tests. On a surface or in a constrained system the unselected atoms are not
// part of the comparison, so they must not decide it through the inertia tensor.
fn comparison_rotational_constants(frame: &Frame, subrmsd_atoms: Option<&[usize]>) -> [f64; 3] {
    let Some(indices) = subrmsd_atoms else {
        return rotational_constants(frame);
    };
    let mut subset = frame.clone();
    subset.atoms = indices
        .iter()
        .map(|&index| frame.atoms[index].clone())
        .collect();
    rotational_constants(&subset)
}

const PROVENANCE_METADATA_KEYS: &[&str] = &[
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
    "T",
    "P",
    "Gstdcorr",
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
    "qrrho_cutoff",
    "qrrho_alpha",
    "sample_engine",
    "sample_stride",
    "sample_temperature_K",
    "sample_timestep_fs",
    "sample_friction",
    "sample_model",
    "sample_seed",
    "sample_device",
];

fn configured_energy_keys(options: &IsostatOptions) -> Vec<String> {
    options.energy_keys.clone().unwrap_or_else(|| {
        DEFAULT_ENERGY_KEYS
            .iter()
            .map(|item| (*item).to_string())
            .collect()
    })
}

fn collect_metadata_values(frames: &[Frame], key: &str) -> Vec<String> {
    let mut values = BTreeSet::new();
    for frame in frames {
        if let Some(value) = frame.metadata.get(key) {
            let value = value.trim();
            if !value.is_empty() {
                values.insert(value.to_string());
            }
        }
    }
    values.into_iter().collect()
}

fn collect_isostat_provenance(frames: &[Frame], options: &IsostatOptions) -> IsostatProvenance {
    let energy_keys = configured_energy_keys(options);
    let observed_energy_keys = energy_keys
        .iter()
        .filter(|key| {
            frames.iter().any(|frame| {
                frame
                    .metadata
                    .get(*key)
                    .and_then(|value| parse_float(value).ok())
                    .is_some()
            })
        })
        .cloned()
        .collect::<Vec<_>>();

    let thermo_metadata = PROVENANCE_METADATA_KEYS
        .iter()
        .filter_map(|key| {
            let values = collect_metadata_values(frames, key);
            (!values.is_empty()).then(|| MetadataSummary {
                key: (*key).to_string(),
                values,
            })
        })
        .collect::<Vec<_>>();

    let mut imaginary_frequency_frame_count = 0usize;
    let mut max_imaginary_frequencies = None;
    for frame in frames {
        let Some(value) = frame.metadata.get("imag_freqs") else {
            continue;
        };
        let Ok(parsed) = value.parse::<usize>() else {
            continue;
        };
        if parsed > 0 {
            imaginary_frequency_frame_count += 1;
        }
        max_imaginary_frequencies = Some(max_imaginary_frequencies.unwrap_or(0usize).max(parsed));
    }

    IsostatProvenance {
        energy_keys,
        observed_energy_keys,
        thermo_metadata,
        imaginary_frequency_frame_count,
        max_imaginary_frequencies,
    }
}

pub fn fingerprint_diff(left: &DistanceFingerprint, right: &DistanceFingerprint) -> f64 {
    fingerprint_gap(left, right).largest
}

// How far apart two fingerprints are, and what that proves about RMSD.
#[derive(Clone, Copy, Debug)]
struct FingerprintGap {
    largest: f64,
    rms: f64,
}

impl FingerprintGap {
    // Rigorous lower bound on any RMSD between the two structures, including
    // permutation-invariant RMSD, so pairs that cannot pass can skip the rotation
    // search. After alignment atom i moved by u_i, and the pair distance d_ij
    // changed by at most |u_i - u_j|.
    //
    // With both structures centered, the u_i sum to zero, so the sum of
    // |u_i - u_j|^2 over all pairs is exactly N^2 RMSD^2. Dividing by N(N-1)/2
    // pairs gives RMS(d change) <= sqrt(2N / (N-1)) RMSD, which barely depends on
    // size. The largest change alone gives only sqrt(2N) RMSD, so it weakens as
    // molecules grow but can still win for one strongly displaced atom. Sorting
    // distances within element pairs can only lower both quantities.
    fn rmsd_lower_bound(self, atom_count: usize) -> f64 {
        if atom_count < 2 {
            return 0.0;
        }
        let atoms = atom_count as f64;
        let from_rms = self.rms * ((atoms - 1.0) / (2.0 * atoms)).sqrt();
        let from_largest = self.largest / (2.0 * atoms).sqrt();
        from_rms.max(from_largest)
    }
}

fn fingerprint_gap(left: &DistanceFingerprint, right: &DistanceFingerprint) -> FingerprintGap {
    if left.element_pairs != right.element_pairs {
        return FingerprintGap {
            largest: f64::INFINITY,
            rms: f64::INFINITY,
        };
    }
    let mut largest = 0.0f64;
    let mut sum_squares = 0.0;
    for (a, b) in left.values.iter().zip(right.values.iter()) {
        let gap = (a - b).abs();
        largest = largest.max(gap);
        sum_squares += gap * gap;
    }
    let rms = (sum_squares / left.values.len().max(1) as f64).sqrt();
    FingerprintGap { largest, rms }
}

// The two helpers below answer the same questions as `fingerprint_gap` for the
// duplicate test, stopping at the first value that settles the answer. Every
// comparison of two frames passes through one of them, and a threshold sweep
// repeats that for each grid point, so reading all N(N-1)/2 distances of every
// pair would dominate the run time. The verdicts must stay equal to the full
// computation: both running quantities only grow, so an early exit cannot be
// overturned by the values it skipped.

// Same verdict as `fingerprint_gap(left, right).largest < limit`.
fn fingerprints_within(
    left: &DistanceFingerprint,
    right: &DistanceFingerprint,
    limit: f64,
) -> bool {
    // Distances first, from the long end: the shortest distances of each element
    // pair are bond lengths that every conformer shares, while the longest ones
    // tell conformers apart, so nearly every pair fails on its first few values.
    // Comparing element labels costs string comparisons on every call.
    left.values.len() == right.values.len()
        && left
            .values
            .iter()
            .rev()
            .zip(right.values.iter().rev())
            .all(|(a, b)| (a - b).abs() < limit)
        && left.element_pairs == right.element_pairs
}

// Same verdict as `fingerprint_gap(left, right).rmsd_lower_bound(atoms) >= bound`.
fn rmsd_bound_reaches(
    left: &DistanceFingerprint,
    right: &DistanceFingerprint,
    atom_count: usize,
    bound: f64,
) -> bool {
    if atom_count < 2 {
        return false;
    }
    if left.element_pairs != right.element_pairs {
        return true;
    }
    let atoms = atom_count as f64;
    let largest_limit = bound * (2.0 * atoms).sqrt();
    let sum_limit = bound * bound * left.values.len().max(1) as f64 * (2.0 * atoms) / (atoms - 1.0);
    // From the long end, as in `fingerprints_within`.
    let mut sum_squares = 0.0;
    for (a, b) in left.values.iter().rev().zip(right.values.iter().rev()) {
        let gap = (a - b).abs();
        sum_squares += gap * gap;
        if gap >= largest_limit || sum_squares >= sum_limit {
            return true;
        }
    }
    false
}

fn atomic_mass(symbol: &str) -> f64 {
    match normalized_symbol(symbol).as_str() {
        "H" => 1.00784,
        "He" => 4.002602,
        "Li" => 6.94,
        "Be" => 9.0121831,
        "B" => 10.81,
        "C" => 12.011,
        "N" => 14.007,
        "O" => 15.999,
        "F" => 18.998403163,
        "Ne" => 20.1797,
        "Na" => 22.98976928,
        "Mg" => 24.305,
        "Al" => 26.9815385,
        "Si" => 28.085,
        "P" => 30.973761998,
        "S" => 32.06,
        "Cl" => 35.45,
        "Ar" => 39.948,
        "K" => 39.0983,
        "Ca" => 40.078,
        "Sc" => 44.955908,
        "Ti" => 47.867,
        "V" => 50.9415,
        "Cr" => 51.9961,
        "Mn" => 54.938044,
        "Fe" => 55.845,
        "Co" => 58.933194,
        "Ni" => 58.6934,
        "Cu" => 63.546,
        "Zn" => 65.38,
        "Ga" => 69.723,
        "Ge" => 72.630,
        "As" => 74.921595,
        "Se" => 78.971,
        "Br" => 79.904,
        "Kr" => 83.798,
        "Rb" => 85.4678,
        "Sr" => 87.62,
        "Y" => 88.90584,
        "Zr" => 91.224,
        "Nb" => 92.90637,
        "Mo" => 95.95,
        "Tc" => 98.0,
        "Ru" => 101.07,
        "Rh" => 102.90550,
        "Pd" => 106.42,
        "Ag" => 107.8682,
        "Cd" => 112.414,
        "In" => 114.818,
        "Sn" => 118.710,
        "Sb" => 121.760,
        "Te" => 127.60,
        "I" => 126.90447,
        "Xe" => 131.293,
        "Cs" => 132.90545196,
        "Ba" => 137.327,
        "La" => 138.90547,
        "Ce" => 140.116,
        "Pr" => 140.90766,
        "Nd" => 144.242,
        "Pm" => 145.0,
        "Sm" => 150.36,
        "Eu" => 151.964,
        "Gd" => 157.25,
        "Tb" => 158.92535,
        "Dy" => 162.500,
        "Ho" => 164.93033,
        "Er" => 167.259,
        "Tm" => 168.93422,
        "Yb" => 173.045,
        "Lu" => 174.9668,
        "Hf" => 178.49,
        "Ta" => 180.94788,
        "W" => 183.84,
        "Re" => 186.207,
        "Os" => 190.23,
        "Ir" => 192.217,
        "Pt" => 195.084,
        "Au" => 196.966569,
        "Hg" => 200.592,
        "Tl" => 204.38,
        "Pb" => 207.2,
        "Bi" => 208.98040,
        _ => 12.0,
    }
}

pub fn centroid(points: &[[f64; 3]]) -> [f64; 3] {
    let mut center = [0.0; 3];
    if points.is_empty() {
        return center;
    }
    for point in points {
        center[0] += point[0];
        center[1] += point[1];
        center[2] += point[2];
    }
    let count = points.len() as f64;
    center[0] /= count;
    center[1] /= count;
    center[2] /= count;
    center
}

fn center_of_mass(frame: &Frame) -> [f64; 3] {
    let mut center = [0.0; 3];
    let mut total_mass = 0.0;
    for atom in &frame.atoms {
        let mass = atomic_mass(&atom.symbol);
        total_mass += mass;
        center[0] += mass * atom.x;
        center[1] += mass * atom.y;
        center[2] += mass * atom.z;
    }
    if total_mass > 0.0 {
        center[0] /= total_mass;
        center[1] /= total_mass;
        center[2] /= total_mass;
    }
    center
}

fn symmetric_eigenvalues_3(mut matrix: [[f64; 3]; 3]) -> [f64; 3] {
    for _ in 0..48 {
        let mut pivot_p = 0usize;
        let mut pivot_q = 1usize;
        let mut pivot_abs = matrix[0][1].abs();
        for (p, row) in matrix.iter().enumerate() {
            for (q, value) in row.iter().enumerate().skip(p + 1) {
                if value.abs() > pivot_abs {
                    pivot_abs = value.abs();
                    pivot_p = p;
                    pivot_q = q;
                }
            }
        }
        if pivot_abs < 1e-12 {
            break;
        }

        let app = matrix[pivot_p][pivot_p];
        let aqq = matrix[pivot_q][pivot_q];
        let apq = matrix[pivot_p][pivot_q];
        let tau = (aqq - app) / (2.0 * apq);
        let sign = if tau >= 0.0 { 1.0 } else { -1.0 };
        let t = sign / (tau.abs() + (1.0 + tau * tau).sqrt());
        let c = 1.0 / (1.0 + t * t).sqrt();
        let s = t * c;

        matrix[pivot_p][pivot_p] = app - t * apq;
        matrix[pivot_q][pivot_q] = aqq + t * apq;
        matrix[pivot_p][pivot_q] = 0.0;
        matrix[pivot_q][pivot_p] = 0.0;

        let mut k = 0;
        while k < 3 {
            if k == pivot_p || k == pivot_q {
                k += 1;
                continue;
            }
            let akp = matrix[k][pivot_p];
            let akq = matrix[k][pivot_q];
            let new_kp = c * akp - s * akq;
            let new_kq = s * akp + c * akq;
            matrix[k][pivot_p] = new_kp;
            matrix[pivot_p][k] = new_kp;
            matrix[k][pivot_q] = new_kq;
            matrix[pivot_q][k] = new_kq;
            k += 1;
        }
    }

    let mut values = [matrix[0][0], matrix[1][1], matrix[2][2]];
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    values
}

pub fn rotational_constants(frame: &Frame) -> [f64; 3] {
    if frame.atoms.is_empty() {
        return [0.0; 3];
    }
    let center = center_of_mass(frame);
    let mut tensor = [[0.0; 3]; 3];
    for atom in &frame.atoms {
        let mass = atomic_mass(&atom.symbol);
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

    let moments = symmetric_eigenvalues_3(tensor);
    let mut constants = moments.map(|moment| {
        if moment <= 1e-10 {
            0.0
        } else {
            16.857_629_206 / moment
        }
    });
    constants.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    constants
}

fn rotational_constants_diff_values(left: &[f64; 3], right: &[f64; 3]) -> f64 {
    left.iter()
        .zip(right.iter())
        .map(|(a, b)| {
            if a.abs() <= 1e-12 && b.abs() <= 1e-12 {
                0.0
            } else {
                (a - b).abs() / a.abs().max(b.abs()).max(1e-12)
            }
        })
        .fold(0.0, f64::max)
}

pub fn rotational_constants_diff(left: &Frame, right: &Frame) -> f64 {
    if left.atoms.len() != right.atoms.len() {
        return f64::INFINITY;
    }
    rotational_constants_diff_values(&rotational_constants(left), &rotational_constants(right))
}

pub fn frame_points(frame: &Frame) -> Vec<[f64; 3]> {
    frame
        .atoms
        .iter()
        .map(|atom| [atom.x, atom.y, atom.z])
        .collect()
}

fn centered_coordinates(points: &[[f64; 3]]) -> Vec<[f64; 3]> {
    let center = centroid(points);
    points
        .iter()
        .map(|point| {
            [
                point[0] - center[0],
                point[1] - center[1],
                point[2] - center[2],
            ]
        })
        .collect()
}

fn same_ordered_elements(left: &Frame, right: &Frame) -> bool {
    left.atoms.len() == right.atoms.len()
        && left
            .atoms
            .iter()
            .zip(right.atoms.iter())
            .all(|(a, b)| normalized_symbol(&a.symbol) == normalized_symbol(&b.symbol))
}

// Classical Jacobi on Horn's 4x4 key matrix. The returned eigenvector is the
// optimal rotation quaternion, in the order (w, x, y, z).
fn largest_symmetric_eigenpair_4(mut matrix: [[f64; 4]; 4]) -> (f64, [f64; 4]) {
    let mut vectors = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    for _ in 0..64 {
        let mut pivot_p = 0usize;
        let mut pivot_q = 1usize;
        let mut pivot_abs = matrix[0][1].abs();
        for (p, row) in matrix.iter().enumerate() {
            for (q, value) in row.iter().enumerate().skip(p + 1) {
                if value.abs() > pivot_abs {
                    pivot_abs = value.abs();
                    pivot_p = p;
                    pivot_q = q;
                }
            }
        }
        if pivot_abs < 1e-12 {
            break;
        }

        let app = matrix[pivot_p][pivot_p];
        let aqq = matrix[pivot_q][pivot_q];
        let apq = matrix[pivot_p][pivot_q];
        let tau = (aqq - app) / (2.0 * apq);
        let sign = if tau >= 0.0 { 1.0 } else { -1.0 };
        let t = sign / (tau.abs() + (1.0 + tau * tau).sqrt());
        let c = 1.0 / (1.0 + t * t).sqrt();
        let s = t * c;

        matrix[pivot_p][pivot_p] = app - t * apq;
        matrix[pivot_q][pivot_q] = aqq + t * apq;
        matrix[pivot_p][pivot_q] = 0.0;
        matrix[pivot_q][pivot_p] = 0.0;

        let mut k = 0;
        while k < 4 {
            if k == pivot_p || k == pivot_q {
                k += 1;
                continue;
            }
            let akp = matrix[k][pivot_p];
            let akq = matrix[k][pivot_q];
            let new_kp = c * akp - s * akq;
            let new_kq = s * akp + c * akq;
            matrix[k][pivot_p] = new_kp;
            matrix[pivot_p][k] = new_kp;
            matrix[k][pivot_q] = new_kq;
            matrix[pivot_q][k] = new_kq;
            k += 1;
        }

        for row in &mut vectors {
            let vip = row[pivot_p];
            let viq = row[pivot_q];
            row[pivot_p] = c * vip - s * viq;
            row[pivot_q] = s * vip + c * viq;
        }
    }

    let mut best = 0usize;
    for idx in 1..4 {
        if matrix[idx][idx] > matrix[best][best] {
            best = idx;
        }
    }
    (
        matrix[best][best],
        [
            vectors[0][best],
            vectors[1][best],
            vectors[2][best],
            vectors[3][best],
        ],
    )
}

fn horn_key_matrix(covariance: &[[f64; 3]; 3]) -> [[f64; 4]; 4] {
    let sxx = covariance[0][0];
    let sxy = covariance[0][1];
    let sxz = covariance[0][2];
    let syx = covariance[1][0];
    let syy = covariance[1][1];
    let syz = covariance[1][2];
    let szx = covariance[2][0];
    let szy = covariance[2][1];
    let szz = covariance[2][2];
    [
        [sxx + syy + szz, syz - szy, szx - sxz, sxy - syx],
        [syz - szy, sxx - syy - szz, sxy + syx, szx + sxz],
        [szx - sxz, sxy + syx, -sxx + syy - szz, syz + szy],
        [sxy - syx, szx + sxz, syz + szy, -sxx - syy + szz],
    ]
}

/// Best-fit RMSD with atoms matched strictly by index. Use this to measure how
/// one labelled structure moved. Use `GeometryComparison` to ask whether two
/// structures are the same conformer.
pub fn aligned_rmsd(left: &Frame, right: &Frame) -> f64 {
    if !same_ordered_elements(left, right) {
        return f64::INFINITY;
    }
    let left_points = frame_points(left);
    let classes = AtomClasses::singletons(left_points.len());
    permutation_rmsd(&left_points, &frame_points(right), &classes, 0.0)
}

/// `moving` placed on `onto` by the best proper rigid motion, atoms matched by
/// index, with the RMSD it reaches. A report overlays a held structure on the
/// geometry its step started from with this, so a person sees where a bond broke;
/// nothing decides by it. `None` when the two do not have the same elements in
/// the same order, since index matching would then pair unlike atoms.
pub fn superposed_by_index(onto: &[Atom], moving: &[Atom]) -> Option<(f64, Vec<[f64; 3]>)> {
    let same = onto.len() == moving.len()
        && onto.iter().zip(moving).all(|(left, right)| {
            normalized_symbol(&left.symbol) == normalized_symbol(&right.symbol)
        });
    if !same || onto.is_empty() {
        return None;
    }
    let points = |atoms: &[Atom]| {
        atoms
            .iter()
            .map(|atom| [atom.x, atom.y, atom.z])
            .collect::<Vec<_>>()
    };
    let (left, right) = (points(onto), points(moving));
    let fit = permutation_superposition(&left, &right, &AtomClasses::singletons(left.len()), 0.0);
    Some((
        fit.rmsd,
        right.iter().map(|point| fit.apply(*point)).collect(),
    ))
}

fn mirrored_frame(frame: &Frame) -> Frame {
    let mut mirrored = frame.clone();
    for atom in &mut mirrored.atoms {
        atom.x = -atom.x;
    }
    mirrored
}

// Everything one ensemble needs to compare two structures. Atom classes are
// perceived once, from the lowest-energy retained frame, and applied to every
// pair. That assumes one molecule with consistent atom numbering, so a frame
// with a different element sequence falls back to index matching rather than
// borrowing classes that do not describe it.
struct GeometryComparison<'a> {
    allow_reflection: bool,
    subset: Option<&'a [usize]>,
    reference_symbols: Vec<String>,
    classes: AtomClasses,
    memo: Option<RefCell<HashMap<RmsdPair, KnownRmsd>>>,
}

// One structure pair, identified by frame address, and whether the second frame
// was mirrored. Only a sweep keeps a memo, and the prepared frames it compares
// do not move while it runs, so an address names a frame for the memo's lifetime.
type RmsdPair = (usize, usize, bool);

fn rmsd_pair(left: &Frame, right: &Frame, mirrored: bool) -> RmsdPair {
    (
        std::ptr::from_ref(left) as usize,
        std::ptr::from_ref(right) as usize,
        mirrored,
    )
}

// What an earlier rotation search proved. A search asked to stop below a limit
// either stops on a value under it, which is only an upper bound on the minimum,
// or runs to the end, which gives the minimum. Both answer later questions:
// `Exact` always, and `Below` for any limit above its value. A sweep visits RMSD
// thresholds in rising order, so each pair is searched about once however many
// grid points ask about it, and every answer matches a fresh search.
#[derive(Clone, Copy)]
enum KnownRmsd {
    Exact(f64),
    Below(f64),
}

impl<'a> GeometryComparison<'a> {
    fn new(
        reference: &Frame,
        subset: Option<&'a [usize]>,
        bond_scale: f64,
        allow_reflection: bool,
    ) -> Self {
        let graph = topology_signature(reference, bond_scale);
        let classes = AtomClasses::from_bond_graph(&graph.symbols, &graph.bonds);
        let classes = match subset {
            Some(indices) => classes.restricted_to(indices),
            None => classes,
        };
        Self {
            subset,
            allow_reflection,
            reference_symbols: graph.symbols,
            classes,
            memo: None,
        }
    }

    // Keep rotation-search results for repeated questions about the same pairs.
    fn remembering(mut self) -> Self {
        self.memo = Some(RefCell::new(HashMap::new()));
        self
    }

    fn remembered(&self, pair: RmsdPair, stop_below: f64, search: impl FnOnce() -> f64) -> f64 {
        let Some(memo) = &self.memo else {
            return search();
        };
        match memo.borrow().get(&pair).copied() {
            Some(KnownRmsd::Exact(value)) => return value,
            Some(KnownRmsd::Below(value)) if value < stop_below => return value,
            _ => {}
        }
        let value = search();
        let known = if value < stop_below {
            KnownRmsd::Below(value)
        } else {
            KnownRmsd::Exact(value)
        };
        memo.borrow_mut().insert(pair, known);
        value
    }

    fn atom_count(&self, frame: &Frame) -> usize {
        self.subset
            .map(<[usize]>::len)
            .unwrap_or_else(|| frame.atoms.len())
    }

    fn points(&self, frame: &Frame) -> Vec<[f64; 3]> {
        match self.subset {
            Some(indices) => indices
                .iter()
                .map(|&index| {
                    let atom = &frame.atoms[index];
                    [atom.x, atom.y, atom.z]
                })
                .collect(),
            None => frame_points(frame),
        }
    }

    fn compared_elements_match(&self, left: &Frame, right: &Frame) -> bool {
        match self.subset {
            Some(indices) => indices.iter().all(|&index| {
                normalized_symbol(&left.atoms[index].symbol)
                    == normalized_symbol(&right.atoms[index].symbol)
            }),
            None => same_ordered_elements(left, right),
        }
    }

    fn matches_perceived_molecule(&self, frame: &Frame) -> bool {
        frame.atoms.len() == self.reference_symbols.len()
            && frame
                .atoms
                .iter()
                .zip(self.reference_symbols.iter())
                .all(|(atom, symbol)| normalized_symbol(&atom.symbol) == *symbol)
    }

    // Proper rotations only, so mirror images count as different structures.
    fn rmsd(&self, left: &Frame, right: &Frame, stop_below: f64) -> f64 {
        self.remembered(rmsd_pair(left, right, false), stop_below, || {
            self.search_rmsd(left, right, stop_below)
        })
    }

    fn search_rmsd(&self, left: &Frame, right: &Frame, stop_below: f64) -> f64 {
        self.superposition(left, right, stop_below)
            .map(|fit| fit.rmsd)
            .unwrap_or(f64::INFINITY)
    }

    // The fit is taken over the compared atoms only. Applied to a whole frame it
    // keeps the selected region overlaid, which is what `--subrmsd-atoms` asks
    // the comparison to care about. `None` means the atoms do not correspond.
    fn superposition(&self, left: &Frame, right: &Frame, stop_below: f64) -> Option<Superposition> {
        if !self.compared_elements_match(left, right) {
            return None;
        }
        let left_points = self.points(left);
        let right_points = self.points(right);
        Some(if self.matches_perceived_molecule(left) {
            permutation_superposition(&left_points, &right_points, &self.classes, stop_below)
        } else {
            let classes = AtomClasses::singletons(left_points.len());
            permutation_superposition(&left_points, &right_points, &classes, stop_below)
        })
    }

    // CREGEN's comparison: a structure also matches the mirror image of the
    // other one. See the `enantio` branch of `cregen_CRE` in CREST.
    fn rmsd_or_mirror(&self, left: &Frame, right: &Frame, stop_below: f64) -> f64 {
        let proper = self.rmsd(left, right, stop_below);
        if !self.allow_reflection || proper < stop_below {
            return proper;
        }
        proper.min(
            self.remembered(rmsd_pair(left, right, true), stop_below, || {
                self.search_rmsd(left, &mirrored_frame(right), stop_below)
            }),
        )
    }

    fn duplicate_rmsd(
        &self,
        mode: IsostatMode,
        left: &Frame,
        right: &Frame,
        stop_below: f64,
    ) -> f64 {
        match mode {
            IsostatMode::Fast => self.rmsd(left, right, stop_below),
            IsostatMode::Cregen => self.rmsd_or_mirror(left, right, stop_below),
        }
    }
}

fn validate_subrmsd_atoms(frames: &[Frame], atoms: Option<&[usize]>) -> Result<Option<Vec<usize>>> {
    let Some(atoms) = atoms else {
        return Ok(None);
    };
    if atoms.len() < 2 {
        return Err(SayukiError::new(
            "subrmsd atom selection must contain at least two atoms",
        ));
    }
    for frame in frames {
        for &index in atoms {
            if index >= frame.atoms.len() {
                return Err(SayukiError::new(format!(
                    "subrmsd atom {} is outside frame {} atom count {}",
                    index + 1,
                    frame.source_index,
                    frame.atoms.len()
                )));
            }
        }
    }
    Ok(Some(atoms.to_vec()))
}

fn pca_atom_indices(
    frame: &Frame,
    subrmsd_atoms: Option<&[usize]>,
    excluded_atoms: Option<&[usize]>,
) -> Result<Vec<usize>> {
    let mut indices = subrmsd_atoms
        .map(|atoms| atoms.to_vec())
        .unwrap_or_else(|| (0..frame.atoms.len()).collect());

    if let Some(excluded_atoms) = excluded_atoms {
        for &index in excluded_atoms {
            if index >= frame.atoms.len() {
                return Err(SayukiError::new(format!(
                    "PCA excluded atom {} is outside frame {} atom count {}",
                    index + 1,
                    frame.source_index,
                    frame.atoms.len()
                )));
            }
        }
        let excluded = excluded_atoms.iter().copied().collect::<BTreeSet<_>>();
        indices.retain(|index| !excluded.contains(index));
    }

    if indices.len() < 2 {
        return Err(SayukiError::new(
            "PCA requires at least two atoms after exclusions",
        ));
    }
    Ok(indices)
}

fn symmetric_eigen_decomposition(mut matrix: Vec<Vec<f64>>) -> (Vec<f64>, Vec<Vec<f64>>) {
    let n = matrix.len();
    if n == 0 {
        return (Vec::new(), Vec::new());
    }

    let mut vectors = vec![vec![0.0; n]; n];
    for (idx, row) in vectors.iter_mut().enumerate() {
        row[idx] = 1.0;
    }

    for _ in 0..(64 * n * n).max(64) {
        let mut pivot_p = 0usize;
        let mut pivot_q = 1usize.min(n - 1);
        let mut pivot_abs = if n > 1 { matrix[0][pivot_q].abs() } else { 0.0 };
        for (p, row) in matrix.iter().enumerate() {
            for (q, value) in row.iter().enumerate().skip(p + 1) {
                if value.abs() > pivot_abs {
                    pivot_abs = value.abs();
                    pivot_p = p;
                    pivot_q = q;
                }
            }
        }
        if pivot_abs < 1e-12 || pivot_p == pivot_q {
            break;
        }

        let app = matrix[pivot_p][pivot_p];
        let aqq = matrix[pivot_q][pivot_q];
        let apq = matrix[pivot_p][pivot_q];
        let tau = (aqq - app) / (2.0 * apq);
        let sign = if tau >= 0.0 { 1.0 } else { -1.0 };
        let t = sign / (tau.abs() + (1.0 + tau * tau).sqrt());
        let c = 1.0 / (1.0 + t * t).sqrt();
        let s = t * c;

        let mut k = 0;
        while k < n {
            if k == pivot_p || k == pivot_q {
                k += 1;
                continue;
            }
            let mkp = matrix[k][pivot_p];
            let mkq = matrix[k][pivot_q];
            let new_kp = c * mkp - s * mkq;
            let new_kq = s * mkp + c * mkq;
            matrix[k][pivot_p] = new_kp;
            matrix[pivot_p][k] = new_kp;
            matrix[k][pivot_q] = new_kq;
            matrix[pivot_q][k] = new_kq;
            k += 1;
        }

        matrix[pivot_p][pivot_p] = c * c * app - 2.0 * c * s * apq + s * s * aqq;
        matrix[pivot_q][pivot_q] = s * s * app + 2.0 * c * s * apq + c * c * aqq;
        matrix[pivot_p][pivot_q] = 0.0;
        matrix[pivot_q][pivot_p] = 0.0;

        for row in &mut vectors {
            let vip = row[pivot_p];
            let viq = row[pivot_q];
            row[pivot_p] = c * vip - s * viq;
            row[pivot_q] = s * vip + c * viq;
        }
    }

    let values = (0..n).map(|idx| matrix[idx][idx]).collect::<Vec<_>>();
    (values, vectors)
}

fn compute_pca_analysis(
    clusters: &[Cluster],
    component_cap: usize,
    subrmsd_atoms: Option<&[usize]>,
    excluded_atoms: Option<&[usize]>,
) -> Result<PcaAnalysis> {
    if clusters.is_empty() {
        return Ok(PcaAnalysis {
            component_count: 0,
            feature_count: 0,
            atom_count: 0,
            excluded_atoms: excluded_atoms.map(|atoms| atoms.to_vec()),
            explained_variance: Vec::new(),
            coordinates: Vec::new(),
        });
    }

    let atom_indices =
        pca_atom_indices(&clusters[0].representative, subrmsd_atoms, excluded_atoms)?;
    let atom_count = atom_indices.len();
    let feature_count = atom_count.saturating_mul(atom_count.saturating_sub(1)) / 2;

    let mut features = Vec::with_capacity(clusters.len());
    for cluster in clusters {
        let current_indices =
            pca_atom_indices(&cluster.representative, subrmsd_atoms, excluded_atoms)?;
        if current_indices.len() != atom_indices.len() {
            return Err(SayukiError::new(
                "PCA atom selection produced inconsistent feature lengths",
            ));
        }
        features.push(
            distance_fingerprint_for_atoms(&cluster.representative, &current_indices)
                .values()
                .to_vec(),
        );
    }

    let (component_count, explained_variance, coordinates) =
        compute_pca_from_features(&features, component_cap);

    Ok(PcaAnalysis {
        component_count,
        feature_count,
        atom_count,
        excluded_atoms: excluded_atoms.map(|atoms| atoms.to_vec()),
        explained_variance,
        coordinates,
    })
}

fn vector_between(frame: &Frame, from: usize, to: usize) -> [f64; 3] {
    [
        frame.atoms[to].x - frame.atoms[from].x,
        frame.atoms[to].y - frame.atoms[from].y,
        frame.atoms[to].z - frame.atoms[from].z,
    ]
}

fn vector_dot(left: [f64; 3], right: [f64; 3]) -> f64 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

fn vector_cross(left: [f64; 3], right: [f64; 3]) -> [f64; 3] {
    [
        left[1] * right[2] - left[2] * right[1],
        left[2] * right[0] - left[0] * right[2],
        left[0] * right[1] - left[1] * right[0],
    ]
}

fn vector_norm(vector: [f64; 3]) -> f64 {
    vector_dot(vector, vector).sqrt()
}

fn vector_scale(vector: [f64; 3], scale: f64) -> [f64; 3] {
    [vector[0] * scale, vector[1] * scale, vector[2] * scale]
}

fn vector_sub(left: [f64; 3], right: [f64; 3]) -> [f64; 3] {
    [left[0] - right[0], left[1] - right[1], left[2] - right[2]]
}

fn validate_dihedral_specs(frames: &[Frame], specs: &[DihedralSpec]) -> Result<()> {
    if specs.is_empty() {
        return Err(SayukiError::new(
            "dihedral PCA requires at least one dihedral",
        ));
    }
    for frame in frames {
        for spec in specs {
            for atom_index in spec.atoms() {
                if atom_index >= frame.atoms.len() {
                    return Err(SayukiError::new(format!(
                        "dihedral {} references atom {} outside frame {} atom count {}",
                        spec.one_based_label(),
                        atom_index + 1,
                        frame.source_index,
                        frame.atoms.len()
                    )));
                }
            }
        }
    }
    Ok(())
}

fn dihedral_angle_deg(frame: &Frame, spec: &DihedralSpec) -> Result<f64> {
    let [a, b, c, d] = spec.atoms();
    let b0 = vector_between(frame, b, a);
    let b1 = vector_between(frame, b, c);
    let b2 = vector_between(frame, c, d);
    let b1_norm = vector_norm(b1);
    if b1_norm <= 1e-12 {
        return Err(SayukiError::new(format!(
            "dihedral {} has a zero-length central bond in frame {}",
            spec.one_based_label(),
            frame.source_index
        )));
    }
    let b1_unit = vector_scale(b1, 1.0 / b1_norm);
    let v = vector_sub(b0, vector_scale(b1_unit, vector_dot(b0, b1_unit)));
    let w = vector_sub(b2, vector_scale(b1_unit, vector_dot(b2, b1_unit)));
    if vector_norm(v) <= 1e-12 || vector_norm(w) <= 1e-12 {
        return Err(SayukiError::new(format!(
            "dihedral {} is ill-defined in frame {} because one side is collinear with the central bond",
            spec.one_based_label(),
            frame.source_index
        )));
    }
    let x = vector_dot(v, w);
    let y = vector_dot(vector_cross(b1_unit, v), w);
    Ok(y.atan2(x).to_degrees())
}

fn compute_pca_from_features(
    features: &[Vec<f64>],
    component_cap: usize,
) -> (usize, Vec<f64>, Vec<PcaClusterCoordinate>) {
    let sample_count = features.len();
    let feature_count = features.first().map(Vec::len).unwrap_or(0);
    let component_count = component_cap
        .min(sample_count.saturating_sub(1))
        .min(feature_count);
    let mut coordinates = vec![
        PcaClusterCoordinate {
            values: vec![0.0; component_count],
        };
        sample_count
    ];
    if sample_count == 0 || component_count == 0 {
        return (component_count, Vec::new(), coordinates);
    }

    let mut means = vec![0.0; feature_count];
    for row in features {
        for (idx, value) in row.iter().enumerate() {
            means[idx] += value;
        }
    }
    for mean in &mut means {
        *mean /= sample_count as f64;
    }

    let mut centered = features.to_vec();
    for row in &mut centered {
        for (value, mean) in row.iter_mut().zip(means.iter()) {
            *value -= mean;
        }
    }

    let denominator = (sample_count - 1) as f64;
    let total_variance = centered
        .iter()
        .flat_map(|row| row.iter())
        .map(|value| value * value)
        .sum::<f64>()
        / denominator;

    let mut explained_variance = vec![0.0; component_count];
    if total_variance <= 1e-20 {
        return (component_count, explained_variance, coordinates);
    }

    let mut gram = vec![vec![0.0; sample_count]; sample_count];
    for i in 0..sample_count {
        for j in i..sample_count {
            let dot = centered[i]
                .iter()
                .zip(centered[j].iter())
                .map(|(left, right)| left * right)
                .sum::<f64>()
                / denominator;
            gram[i][j] = dot;
            gram[j][i] = dot;
        }
    }

    let (eigenvalues, eigenvectors) = symmetric_eigen_decomposition(gram);
    let mut order = (0..eigenvalues.len()).collect::<Vec<_>>();
    order.sort_by(|&left, &right| {
        eigenvalues[right]
            .partial_cmp(&eigenvalues[left])
            .unwrap_or(Ordering::Equal)
    });

    for (component_idx, eigen_idx) in order.into_iter().take(component_count).enumerate() {
        let eigenvalue = eigenvalues[eigen_idx].max(0.0);
        explained_variance[component_idx] = eigenvalue / total_variance;
        let scale = (eigenvalue * denominator).sqrt();
        let mut values = (0..sample_count)
            .map(|row| eigenvectors[row][eigen_idx] * scale)
            .collect::<Vec<_>>();
        if let Some((sign_idx, _)) = values
            .iter()
            .enumerate()
            .max_by(|(_, left), (_, right)| left.abs().partial_cmp(&right.abs()).unwrap())
        {
            if values[sign_idx] < 0.0 {
                for value in &mut values {
                    *value = -*value;
                }
            }
        }
        for (row_idx, value) in values.into_iter().enumerate() {
            coordinates[row_idx].values[component_idx] = value;
        }
    }

    (component_count, explained_variance, coordinates)
}

fn squared_distance(left: &[f64], right: &[f64]) -> f64 {
    left.iter()
        .zip(right.iter())
        .map(|(a, b)| {
            let delta = a - b;
            delta * delta
        })
        .sum()
}

fn nearest_centroid(point: &[f64], centroids: &[Vec<f64>]) -> usize {
    let mut best_idx = 0usize;
    let mut best_distance = f64::INFINITY;
    for (idx, centroid) in centroids.iter().enumerate() {
        let distance = squared_distance(point, centroid);
        if distance < best_distance {
            best_distance = distance;
            best_idx = idx;
        }
    }
    best_idx
}

fn kmeans_labels(points: &[Vec<f64>], k: usize) -> Result<(Vec<usize>, usize)> {
    if k == 0 {
        return Err(SayukiError::new("k-means cluster count must be positive"));
    }
    if k > points.len() {
        return Err(SayukiError::new(format!(
            "k-means cluster count {} exceeds dihedral PCA point count {}",
            k,
            points.len()
        )));
    }
    if points.is_empty() {
        return Ok((Vec::new(), 0));
    }
    if k == 1 {
        return Ok((vec![1; points.len()], 0));
    }

    let mut centroids = Vec::with_capacity(k);
    centroids.push(points[0].clone());
    while centroids.len() < k {
        let mut best_idx = 0usize;
        let mut best_distance = -1.0f64;
        for (idx, point) in points.iter().enumerate() {
            let distance = centroids
                .iter()
                .map(|centroid| squared_distance(point, centroid))
                .fold(f64::INFINITY, f64::min);
            if distance > best_distance {
                best_distance = distance;
                best_idx = idx;
            }
        }
        centroids.push(points[best_idx].clone());
    }

    let mut labels = vec![0usize; points.len()];
    let mut iterations = 0usize;
    for iteration in 1..=50 {
        let mut changed = false;
        for (idx, point) in points.iter().enumerate() {
            let label = nearest_centroid(point, &centroids);
            if labels[idx] != label {
                labels[idx] = label;
                changed = true;
            }
        }

        let dimensions = points[0].len();
        let mut sums = vec![vec![0.0; dimensions]; k];
        let mut counts = vec![0usize; k];
        for (point, &label) in points.iter().zip(labels.iter()) {
            counts[label] += 1;
            for (dim, value) in point.iter().enumerate() {
                sums[label][dim] += value;
            }
        }
        for cluster_idx in 0..k {
            if counts[cluster_idx] == 0 {
                continue;
            }
            for value in &mut sums[cluster_idx] {
                *value /= counts[cluster_idx] as f64;
            }
            centroids[cluster_idx] = sums[cluster_idx].clone();
        }

        iterations = iteration;
        if !changed {
            break;
        }
    }

    Ok((
        labels.into_iter().map(|label| label + 1).collect(),
        iterations,
    ))
}

fn compute_dihedral_pca_analysis(
    clusters: &[Cluster],
    specs: &[DihedralSpec],
    component_cap: usize,
    kmeans_k: Option<usize>,
) -> Result<DihedralPcaAnalysis> {
    if clusters.is_empty() {
        return Ok(DihedralPcaAnalysis {
            component_count: 0,
            dihedral_count: specs.len(),
            feature_count: specs.len() * 2,
            dihedrals: specs.to_vec(),
            explained_variance: Vec::new(),
            coordinates: Vec::new(),
            kmeans_k,
            kmeans_iterations: 0,
        });
    }
    validate_dihedral_specs(
        &clusters
            .iter()
            .map(|cluster| cluster.representative.clone())
            .collect::<Vec<_>>(),
        specs,
    )?;

    let mut angles = Vec::with_capacity(clusters.len());
    let mut features = Vec::with_capacity(clusters.len());
    for cluster in clusters {
        let frame_angles = specs
            .iter()
            .map(|spec| dihedral_angle_deg(&cluster.representative, spec))
            .collect::<Result<Vec<_>>>()?;
        let mut row = Vec::with_capacity(specs.len() * 2);
        for angle_deg in &frame_angles {
            let radians = angle_deg.to_radians();
            row.push(radians.sin());
            row.push(radians.cos());
        }
        angles.push(frame_angles);
        features.push(row);
    }

    let (component_count, explained_variance, pca_coordinates) =
        compute_pca_from_features(&features, component_cap);
    let mut coordinates = angles
        .into_iter()
        .zip(pca_coordinates)
        .map(|(angles_deg, coordinate)| DihedralPcaClusterCoordinate {
            angles_deg,
            values: coordinate.values,
            kmeans_cluster: None,
        })
        .collect::<Vec<_>>();

    // Group in the full sin/cos space, not in the reported components. The
    // component cap controls what is printed, and a low cap would otherwise
    // project independent rotors onto each other and merge distinct torsional
    // families. PCA is a rotation of this space, so nothing is lost by skipping
    // it here.
    let mut kmeans_iterations = 0usize;
    if let Some(k) = kmeans_k {
        let (labels, iterations) = kmeans_labels(&features, k)?;
        for (coordinate, label) in coordinates.iter_mut().zip(labels) {
            coordinate.kmeans_cluster = Some(label);
        }
        kmeans_iterations = iterations;
    }

    Ok(DihedralPcaAnalysis {
        component_count,
        dihedral_count: specs.len(),
        feature_count: specs.len() * 2,
        dihedrals: specs.to_vec(),
        explained_variance,
        coordinates,
        kmeans_k,
        kmeans_iterations,
    })
}

// This is the usual first error on a file from another program, so it shows what
// was searched for and what the comment line actually held.
fn require_energies(frames: &[Frame], options: &IsostatOptions) -> Result<()> {
    let missing = frames
        .iter()
        .filter(|frame| frame.energy_hartree.is_none())
        .collect::<Vec<_>>();
    if let Some(first) = missing.first() {
        let listed = missing
            .iter()
            .take(8)
            .map(|frame| frame.source_index.to_string())
            .collect::<Vec<_>>();
        let keys = options
            .energy_keys
            .as_ref()
            .map(|keys| keys.join(","))
            .unwrap_or_else(|| DEFAULT_ENERGY_KEYS.join(","));
        return Err(SayukiError::new(format!(
            "isostat requires energies in all frames; missing frame(s): {}. Looked for {}; frame {} comment is {:?}. Supported comments: KEY=value, 'Energy = value a.u.', 'energy: value' (xTB), a bare number or 'value weight !origin' (CREST), 'ORCA-job NAME E value'; use --energy-key for another label",
            listed.join(", "),
            keys,
            first.source_index,
            first.comment.chars().take(80).collect::<String>()
        )));
    }

    let non_finite = frames
        .iter()
        .filter(|frame| {
            frame
                .energy_hartree
                .is_some_and(|energy| !energy.is_finite())
        })
        .map(|frame| frame.source_index.to_string())
        .take(8)
        .collect::<Vec<_>>();
    if !non_finite.is_empty() {
        return Err(SayukiError::new(format!(
            "isostat requires finite energies in all frames; non-finite frame(s): {}",
            non_finite.join(", ")
        )));
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct TopologySignature {
    symbols: Vec<String>,
    bonds: Vec<(usize, usize)>,
}

// Default reference when the user names no structure: the bond graph most
// frames share, with ties going to the lower-energy graph. The lowest-energy
// frame is the wrong default because rearrangement during optimisation is what
// this filter exists to catch, and a rearranged structure is often the lowest
// in energy. Choosing it would keep that frame and reject the intact molecule.
// `frames` must be sorted by energy. Returns the graph and how many frames have it.
fn most_common_topology(frames: &[Frame], scale: f64) -> Option<(TopologySignature, usize)> {
    let mut counts: BTreeMap<TopologySignature, (usize, usize)> = BTreeMap::new();
    for (energy_rank, frame) in frames.iter().enumerate() {
        counts
            .entry(topology_signature(frame, scale))
            .or_insert((0, energy_rank))
            .0 += 1;
    }
    counts
        .into_iter()
        .max_by_key(|(_, (count, energy_rank))| (*count, std::cmp::Reverse(*energy_rank)))
        .map(|(signature, (count, _))| (signature, count))
}

pub fn normalized_symbol(symbol: &str) -> String {
    let mut chars = symbol.trim().chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut normalized = String::new();
    normalized.push(first.to_ascii_uppercase());
    for ch in chars {
        normalized.push(ch.to_ascii_lowercase());
    }
    normalized
}

pub fn covalent_radius(symbol: &str) -> f64 {
    match normalized_symbol(symbol).as_str() {
        "H" => 0.31,
        "He" => 0.28,
        "Li" => 1.28,
        "Be" => 0.96,
        "B" => 0.84,
        "C" => 0.76,
        "N" => 0.71,
        "O" => 0.66,
        "F" => 0.57,
        "Ne" => 0.58,
        "Na" => 1.66,
        "Mg" => 1.41,
        "Al" => 1.21,
        "Si" => 1.11,
        "P" => 1.07,
        "S" => 1.05,
        "Cl" => 1.02,
        "Ar" => 1.06,
        "K" => 2.03,
        "Ca" => 1.76,
        "Sc" => 1.70,
        "Ti" => 1.60,
        "V" => 1.53,
        "Cr" => 1.39,
        "Mn" => 1.39,
        "Fe" => 1.32,
        "Co" => 1.26,
        "Ni" => 1.24,
        "Cu" => 1.32,
        "Zn" => 1.22,
        "Ga" => 1.22,
        "Ge" => 1.20,
        "As" => 1.19,
        "Se" => 1.20,
        "Br" => 1.20,
        "Kr" => 1.16,
        "Rb" => 2.20,
        "Sr" => 1.95,
        "Y" => 1.90,
        "Zr" => 1.75,
        "Nb" => 1.64,
        "Mo" => 1.54,
        "Tc" => 1.47,
        "Ru" => 1.46,
        "Rh" => 1.42,
        "Pd" => 1.39,
        "Ag" => 1.45,
        "Cd" => 1.44,
        "In" => 1.42,
        "Sn" => 1.39,
        "Sb" => 1.39,
        "Te" => 1.38,
        "I" => 1.39,
        "Xe" => 1.40,
        "Cs" => 2.44,
        "Ba" => 2.15,
        "La" => 2.07,
        "Ce" => 2.04,
        "Pr" => 2.03,
        "Nd" => 2.01,
        "Pm" => 1.99,
        "Sm" => 1.98,
        "Eu" => 1.98,
        "Gd" => 1.96,
        "Tb" => 1.94,
        "Dy" => 1.92,
        "Ho" => 1.92,
        "Er" => 1.89,
        "Tm" => 1.90,
        "Yb" => 1.87,
        "Lu" => 1.87,
        "Hf" => 1.75,
        "Ta" => 1.70,
        "W" => 1.62,
        "Re" => 1.51,
        "Os" => 1.44,
        "Ir" => 1.41,
        "Pt" => 1.36,
        "Au" => 1.36,
        "Hg" => 1.32,
        "Tl" => 1.45,
        "Pb" => 1.46,
        "Bi" => 1.48,
        _ => 0.77,
    }
}

fn atom_distance(frame: &Frame, left: usize, right: usize) -> f64 {
    let left_atom = &frame.atoms[left];
    let right_atom = &frame.atoms[right];
    let dx = left_atom.x - right_atom.x;
    let dy = left_atom.y - right_atom.y;
    let dz = left_atom.z - right_atom.z;
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// Bonds of `frame` as the topology filter perceives them, as 0-based atom
/// pairs. The report page draws these; it may not perceive bonds itself.
pub fn topology_bonds(frame: &Frame, scale: f64) -> Vec<(usize, usize)> {
    topology_signature(frame, scale).bonds
}

fn topology_signature(frame: &Frame, scale: f64) -> TopologySignature {
    let symbols = frame
        .atoms
        .iter()
        .map(|atom| normalized_symbol(&atom.symbol))
        .collect::<Vec<_>>();
    let mut bonds = Vec::new();
    for i in 0..frame.atoms.len() {
        for j in (i + 1)..frame.atoms.len() {
            let cutoff = scale
                * (covalent_radius(&frame.atoms[i].symbol)
                    + covalent_radius(&frame.atoms[j].symbol));
            if atom_distance(frame, i, j) <= cutoff {
                bonds.push((i, j));
            }
        }
    }
    TopologySignature { symbols, bonds }
}

// Frames that reach duplicate detection, with every per-frame quantity the
// comparison needs and the thresholds resolved from the data. Nothing here
// depends on the duplicate thresholds being tried, which is what lets a sweep
// prepare once and then run the decision loop for each grid point.
struct PreparedEnsemble {
    frames: Vec<Frame>,
    fingerprints: Vec<DistanceFingerprint>,
    rotational: Vec<[f64; 3]>,
    energy_threshold: f64,
    rmsd_threshold: Option<f64>,
    rotational_threshold: Option<f64>,
    temperature: f64,
    subrmsd_atoms: Option<Vec<usize>>,
    topology_reference_label: Option<String>,
    topology_filtered_count: usize,
    energy_window_filtered_count: usize,
}

fn prepare_ensemble(frames: &[Frame], options: &IsostatOptions) -> Result<PreparedEnsemble> {
    if !options.geom_threshold.is_finite() || options.geom_threshold <= 0.0 {
        return Err(SayukiError::new("geometry threshold must be positive"));
    }
    if matches!(options.energy_threshold_kcal, Some(value) if !value.is_finite() || value <= 0.0) {
        return Err(SayukiError::new("energy threshold must be positive"));
    }
    if matches!(options.energy_window_kcal, Some(value) if !value.is_finite() || value < 0.0) {
        return Err(SayukiError::new("energy window must be non-negative"));
    }
    if matches!(options.rmsd_threshold_angstrom, Some(value) if !value.is_finite() || value <= 0.0)
    {
        return Err(SayukiError::new("RMSD threshold must be positive"));
    }
    if matches!(options.rotational_threshold, Some(value) if !value.is_finite() || value <= 0.0) {
        return Err(SayukiError::new("rotational threshold must be positive"));
    }
    if matches!(options.boltzmann_threshold, Some(value) if !(0.0..=1.0).contains(&value)) {
        return Err(SayukiError::new(
            "Boltzmann threshold must be between 0 and 1",
        ));
    }
    if matches!(options.cumulative_population, Some(value) if !(value > 0.0 && value <= 1.0)) {
        return Err(SayukiError::new(
            "cumulative population must be above 0 and at most 1",
        ));
    }
    if matches!(options.temperature, Some(value) if !value.is_finite() || value <= 0.0) {
        return Err(SayukiError::new("temperature must be positive"));
    }
    if matches!(options.top, Some(0)) {
        return Err(SayukiError::new("--top must be a positive integer"));
    }
    if !options.topology_scale.is_finite() || options.topology_scale <= 0.0 {
        return Err(SayukiError::new("topology scale must be positive"));
    }
    if (options.pca || options.dihedral_pca.is_some()) && options.pca_components == 0 {
        return Err(SayukiError::new("PCA component cap must be positive"));
    }
    if options.dihedral_kmeans.is_some() && options.dihedral_pca.is_none() {
        return Err(SayukiError::new(
            "k-means requires --dihedral-pca so the feature space is explicit",
        ));
    }

    if frames.is_empty() {
        return Err(SayukiError::new("isostat input has no frames"));
    }
    require_energies(frames, options)?;
    one_formula(frames)?;
    let energy_kind = ensemble_energy_kind(frames)?;
    let temperature = resolve_temperature(frames, options, energy_kind)?;
    same_standard_state(frames, energy_kind)?;
    let energy_threshold = options
        .energy_threshold_kcal
        .unwrap_or_else(|| default_energy_threshold(options.mode, energy_kind));
    let rmsd_threshold = options.planned_rmsd_threshold();
    let rotational_threshold = options.planned_rotational_threshold();
    for frame in frames {
        validate_finite_coordinates(frame)?;
    }
    if options.topology_mode == TopologyMode::Filter {
        if let Some(reference) = &options.topology_reference {
            validate_finite_coordinates(reference)?;
        }
    }
    let subrmsd_atoms = validate_subrmsd_atoms(frames, options.subrmsd_atoms.as_deref())?;
    let mut ordered = frames.to_vec();
    ordered.sort_by(|a, b| {
        a.energy_hartree
            .unwrap_or(f64::INFINITY)
            .partial_cmp(&b.energy_hartree.unwrap_or(f64::INFINITY))
            .unwrap_or(Ordering::Equal)
    });

    let (reference_topology, topology_reference_label) = match options.topology_mode {
        TopologyMode::Off => (None, None),
        TopologyMode::Filter => {
            if let Some(reference) = &options.topology_reference {
                (
                    Some(topology_signature(reference, options.topology_scale)),
                    options.topology_reference_label.clone(),
                )
            } else {
                let frame_count = ordered.len();
                let common = most_common_topology(&ordered, options.topology_scale);
                let label = common.as_ref().map(|(_, count)| {
                    format!(
                        "most common bond graph ({} of {} frames)",
                        count, frame_count
                    )
                });
                (common.map(|(signature, _)| signature), label)
            }
        }
    };

    // Topology runs before the energy window, as in CREGEN. A rearranged or
    // dissociated structure can lie far below the real conformers, and the
    // window must be measured from a structure that is actually kept. Reversing
    // these two steps removes every valid conformer as "too high in energy".
    let mut topology_filtered_count = 0usize;
    let mut intact = Vec::with_capacity(ordered.len());
    for frame in ordered {
        if let Some(reference) = &reference_topology {
            if topology_signature(&frame, options.topology_scale) != *reference {
                topology_filtered_count += 1;
                continue;
            }
        }
        intact.push(frame);
    }

    let min_energy = intact
        .first()
        .and_then(|frame| frame.energy_hartree)
        .unwrap_or(f64::INFINITY);
    let mut energy_window_filtered_count = 0usize;
    let mut selected = Vec::with_capacity(intact.len());
    for frame in intact {
        if let Some(window) = options.energy_window_kcal {
            let delta_e = (frame.energy_hartree.unwrap() - min_energy) * HARTREE_TO_KCAL_MOL;
            if delta_e > window {
                energy_window_filtered_count += 1;
                continue;
            }
        }
        selected.push(frame);
    }
    // An empty cluster file looks like a finished stage to everything downstream.
    if selected.is_empty() {
        return Err(SayukiError::new(format!(
            "all {} input frame(s) were filtered out (topology: {}, energy window: {}); check the topology reference and scale",
            frames.len(),
            topology_filtered_count,
            energy_window_filtered_count
        )));
    }

    let fingerprints = selected
        .iter()
        .map(|frame| comparison_fingerprint(frame, subrmsd_atoms.as_deref()))
        .collect();
    let rotational = selected
        .iter()
        .map(|frame| comparison_rotational_constants(frame, subrmsd_atoms.as_deref()))
        .collect();
    Ok(PreparedEnsemble {
        frames: selected,
        fingerprints,
        rotational,
        energy_threshold,
        rmsd_threshold,
        rotational_threshold,
        temperature,
        subrmsd_atoms,
        topology_reference_label,
        topology_filtered_count,
        energy_window_filtered_count,
    })
}

// One structure as the duplicate test sees it.
struct ComparedStructure<'a> {
    frame: &'a Frame,
    fingerprint: &'a DistanceFingerprint,
    rotational: &'a [f64; 3],
}

impl PreparedEnsemble {
    fn compared(&self, index: usize) -> ComparedStructure<'_> {
        ComparedStructure {
            frame: &self.frames[index],
            fingerprint: &self.fingerprints[index],
            rotational: &self.rotational[index],
        }
    }

    fn comparison(&self, options: &IsostatOptions) -> GeometryComparison<'_> {
        GeometryComparison::new(
            &self.frames[0],
            self.subrmsd_atoms.as_deref(),
            options.topology_scale,
            options.allow_reflection,
        )
    }
}

// Leader clustering over energy-sorted frames: each frame joins the first
// representative it duplicates or starts a new cluster. Comparing against
// representatives only prevents chains of near matches from drifting, and
// sorting makes every representative the lowest-energy member of its cluster.
//
// Returns frame indices per cluster with the representative first. This loop is
// the only place duplicates are decided: `cluster_frames` and the threshold
// sweep both come through here, so a sweep cannot disagree with a real run.
fn leader_clusters(
    ensemble: &PreparedEnsemble,
    comparison: &GeometryComparison,
    mode: IsostatMode,
    energy_threshold: f64,
    thresholds: &DuplicateThresholds,
) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    // Leaders are created in energy order, so those within the energy threshold
    // of a frame form one run at the end of this list. Bisecting to its start
    // skips every leader the energy test would reject, without visiting them.
    let mut leader_energies: Vec<f64> = Vec::new();
    for index in 0..ensemble.frames.len() {
        let candidate = ensemble.compared(index);
        let energy = candidate.frame.energy_hartree.unwrap();
        let first = leader_energies
            .partition_point(|leader| (energy - leader) * HARTREE_TO_KCAL_MOL >= energy_threshold);
        let matched = groups[first..].iter().position(|group| {
            let leader = ensemble.compared(group[0]);
            is_duplicate(mode, thresholds, comparison, &candidate, &leader)
        });
        match matched {
            Some(position) => groups[first + position].push(index),
            None => {
                groups.push(vec![index]);
                leader_energies.push(energy);
            }
        }
    }
    groups
}

pub fn cluster_frames(frames: &[Frame], options: &IsostatOptions) -> Result<IsostatResult> {
    cluster_or_weigh(frames, options, true)
}

/// `cluster_frames` with every frame a cluster of its own: the same filters,
/// energy window, mirror degeneracy, weights, population limits, and `top`, and
/// no duplicate test. The job model's `keep = "all"` selects through it, so a
/// structure shows the population under `all` that the deduplicating rules would
/// give it when nothing merges, mirror degeneracy included.
pub fn weigh_frames(frames: &[Frame], options: &IsostatOptions) -> Result<IsostatResult> {
    cluster_or_weigh(frames, options, false)
}

fn cluster_or_weigh(
    frames: &[Frame],
    options: &IsostatOptions,
    merge_duplicates: bool,
) -> Result<IsostatResult> {
    let ensemble = prepare_ensemble(frames, options)?;
    let groups = if merge_duplicates {
        let comparison = ensemble.comparison(options);
        let thresholds = DuplicateThresholds {
            geometry: options.geom_threshold,
            rmsd: ensemble.rmsd_threshold,
            rotational: ensemble.rotational_threshold,
        };
        leader_clusters(
            &ensemble,
            &comparison,
            options.mode,
            ensemble.energy_threshold,
            &thresholds,
        )
    } else {
        // The prepared frames are in energy order, as leader_clusters' groups are.
        (0..ensemble.frames.len())
            .map(|index| vec![index])
            .collect()
    };
    let PreparedEnsemble {
        frames: selected,
        fingerprints,
        rotational,
        energy_threshold,
        rmsd_threshold,
        rotational_threshold,
        temperature,
        subrmsd_atoms,
        topology_reference_label,
        topology_filtered_count,
        energy_window_filtered_count,
    } = ensemble;

    let comparison = GeometryComparison::new(
        &selected[0],
        subrmsd_atoms.as_deref(),
        options.topology_scale,
        options.allow_reflection,
    );
    // Frames move into their clusters, so a large ensemble is never held twice.
    let mut slots = selected.into_iter().map(Some).collect::<Vec<_>>();
    let clusters = groups
        .iter()
        .map(|group| {
            let mut members = group
                .iter()
                .map(|&index| slots[index].take().expect("a frame joins one cluster"));
            let representative = members.next().expect("every group holds its leader");
            let mut cluster = Cluster::new(
                representative,
                fingerprints[group[0]].clone(),
                rotational[group[0]],
            );
            cluster.members.extend(members);
            cluster
        })
        .collect::<Vec<_>>();

    // A mirror test on a subset has no physical meaning: the unselected atoms
    // are usually what breaks the symmetry, such as a surface or a constraint.
    let mirror_degeneracy = options.mirror_degeneracy && subrmsd_atoms.is_none();
    let degeneracies = if mirror_degeneracy {
        mirror_degeneracies(
            &clusters,
            &comparison,
            energy_threshold,
            rmsd_threshold.unwrap_or(CREGEN_RMSD_THRESHOLD_ANGSTROM),
        )
    } else {
        vec![1; clusters.len()]
    };

    // Weights are computed once, over every cluster that survived the energy
    // and topology filters, and are never renormalised. A kept cluster reports
    // the same population whichever option removed its neighbours, so
    // `--top` and the population filters stay comparable, and the shortfall
    // from 1 stays visible as `retained_population`.
    let weights = boltzmann_weights(&clusters, &degeneracies, temperature);
    let reference_energy = clusters[0].representative.energy_hartree.unwrap();
    let keep = population_keep_mask(
        &weights,
        options.boltzmann_threshold,
        options.cumulative_population,
    );
    let population_filtered_count = keep.iter().filter(|kept| !**kept).count();
    if population_filtered_count == clusters.len() {
        return Err(SayukiError::new(
            "Boltzmann threshold filtered out all clusters; a per-conformer cutoff fails on flexible molecules, use --cumulative-population instead",
        ));
    }

    let mut retained = clusters
        .into_iter()
        .zip(weights)
        .zip(degeneracies)
        .zip(keep)
        .filter(|(_, kept)| *kept)
        .map(|(((cluster, weight), degeneracy), _)| (cluster, weight, degeneracy))
        .collect::<Vec<_>>();
    if let Some(top) = options.top {
        retained.truncate(top);
    }
    let retained_population = retained.iter().map(|(_, weight, _)| weight).sum::<f64>();
    let (clusters, weights, degeneracies) = retained.into_iter().fold(
        (Vec::new(), Vec::new(), Vec::new()),
        |(mut clusters, mut weights, mut degeneracies), (cluster, weight, degeneracy)| {
            clusters.push(cluster);
            weights.push(weight);
            degeneracies.push(degeneracy);
            (clusters, weights, degeneracies)
        },
    );

    let stats = cluster_statistics(
        &clusters,
        &weights,
        &degeneracies,
        reference_energy,
        &comparison,
        options.mode,
        energy_threshold,
        options
            .nearest_clusters
            .then_some((rmsd_threshold, rotational_threshold.is_some())),
    );

    let pca = if options.pca {
        Some(compute_pca_analysis(
            &clusters,
            options.pca_components,
            subrmsd_atoms.as_deref(),
            options.pca_exclude_atoms.as_deref(),
        )?)
    } else {
        None
    };
    let dihedral_pca = if let Some(specs) = options.dihedral_pca.as_deref() {
        Some(compute_dihedral_pca_analysis(
            &clusters,
            specs,
            options.pca_components,
            options.dihedral_kmeans,
        )?)
    } else {
        None
    };
    let provenance = collect_isostat_provenance(frames, options);

    Ok(IsostatResult {
        clusters,
        stats,
        mode: options.mode,
        input_count: frames.len(),
        selected_count: frames
            .len()
            .saturating_sub(energy_window_filtered_count + topology_filtered_count),
        energy_window_filtered_count,
        topology_filtered_count,
        population_filtered_count,
        geom_threshold: options.geom_threshold,
        energy_threshold_kcal: energy_threshold,
        energy_window_kcal: options.energy_window_kcal,
        rmsd_threshold_angstrom: rmsd_threshold,
        rotational_threshold,
        boltzmann_threshold: options.boltzmann_threshold,
        cumulative_population: options.cumulative_population,
        retained_population,
        allow_reflection: options.allow_reflection,
        mirror_degeneracy,
        temperature,
        topology_mode: options.topology_mode,
        topology_scale: options.topology_scale,
        topology_reference_label,
        subrmsd_atoms,
        pca,
        dihedral_pca,
        provenance,
        input_energy_unit: options.energy_unit,
    })
}

// One ensemble must hold one kind of energy. The default key list resolves per
// frame, so a file where only some frames carry `G` would otherwise rank free
// energies against electronic energies. Unlabeled values count as electronic
// because `parse_comment` only accepts them for electronic selections.
fn ensemble_energy_kind(frames: &[Frame]) -> Result<EnergyKind> {
    let mut counts: BTreeMap<EnergyKind, usize> = BTreeMap::new();
    for frame in frames {
        let kind = frame
            .energy_key
            .as_deref()
            .map(energy_kind)
            .unwrap_or(EnergyKind::Electronic);
        *counts.entry(kind).or_insert(0) += 1;
    }
    if counts.len() > 1 {
        let summary = counts
            .iter()
            .map(|(kind, count)| format!("{}={}", kind.as_str(), count))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(SayukiError::new(format!(
            "isostat cannot rank different energy kinds in one ensemble ({}); select one with --energy-key",
            summary
        )));
    }
    Ok(counts.into_keys().next().unwrap_or(EnergyKind::Electronic))
}

// A free energy is only defined at its own temperature, and Boltzmann weights
// must use that same temperature. A recorded `T` is adopted when the user gave
// none, and a conflicting explicit value is an error. Electronic energies carry
// no temperature, so they keep the requested value.
fn resolve_temperature(
    frames: &[Frame],
    options: &IsostatOptions,
    kind: EnergyKind,
) -> Result<f64> {
    boltzmann_temperature(frames, options.temperature, kind)
}

/// The temperature of a Boltzmann population over `frames`, shared by `isostat`
/// and `thermo ensemble` (issue #23). Free energies carry the temperature they
/// were computed at as `T=`; they must agree with each other and with a
/// `requested` temperature, because a Boltzmann factor at one temperature cannot
/// turn G(400 K) into G(298.15 K). With none requested, theirs is used. Other
/// energies take `requested`, else 298.15 K.
pub fn boltzmann_temperature(
    frames: &[Frame],
    requested: Option<f64>,
    kind: EnergyKind,
) -> Result<f64> {
    if kind != EnergyKind::Free {
        return Ok(requested.unwrap_or(DEFAULT_TEMPERATURE_K));
    }
    let mut recorded: Option<f64> = None;
    for frame in frames {
        let Some(raw) = frame.metadata.get("T") else {
            continue;
        };
        let value = parse_float(raw).ok().filter(|t| *t > 0.0).ok_or_else(|| {
            SayukiError::new(format!("frame {} has invalid T={raw}; the Boltzmann temperature must be positive and finite", frame.source_index))
        })?;
        match recorded {
            Some(first) if (first - value).abs() > TEMPERATURE_MATCH_TOLERANCE_K => {
                return Err(SayukiError::new(format!(
                    "free energies in one ensemble were computed at different temperatures ({} K and {} K)",
                    first, value
                )));
            }
            Some(_) => {}
            None => recorded = Some(value),
        }
    }
    match (requested, recorded) {
        (Some(requested), Some(thermo))
            if (requested - thermo).abs() > TEMPERATURE_MATCH_TOLERANCE_K =>
        {
            Err(SayukiError::new(format!(
                "free energies were computed at {} K but the Boltzmann temperature is {} K; use the same temperature for both",
                thermo, requested
            )))
        }
        (Some(requested), _) => Ok(requested),
        (None, Some(thermo)) => Ok(thermo),
        (None, None) => Ok(DEFAULT_TEMPERATURE_K),
    }
}

/// The frames of one ensemble must be one molecule (issue #45): a Boltzmann
/// population over conformers says nothing about the abundance of molecules of
/// different composition, which would need a balanced reaction, so a file that
/// mixes them is refused before anything is filtered or weighed.
fn one_formula(frames: &[Frame]) -> Result<()> {
    let first = crate::xyz::formula(&frames[0].atoms);
    for frame in &frames[1..] {
        let formula = crate::xyz::formula(&frame.atoms);
        if formula != first {
            return Err(SayukiError::new(format!(
                "isostat ranks the conformers of one molecule, but frame {} is {first} and frame {} is {formula}; give each molecule its own file",
                frames[0].source_index, frame.source_index
            )));
        }
    }
    Ok(())
}

/// Free energies of one ensemble must share one standard state (issue #44): 1 atm
/// and 1 M differ by RT ln(c°RT/p°), 1.89 kcal/mol at 298.15 K, which would be
/// read as a difference between conformers. A frame states its standard state as
/// `thermo` writes it, `standard_state=gas` or `molar` with
/// `standard_pressure_atm=` or `standard_concentration_m=`; frames that state none
/// are not compared, as frames without `T` are not.
pub fn same_standard_state(frames: &[Frame], kind: EnergyKind) -> Result<()> {
    if kind != EnergyKind::Free {
        return Ok(());
    }
    let number = |frame: &Frame, keys: &[&str]| {
        keys.iter()
            .find_map(|key| frame.metadata.get(*key))
            .and_then(|value| parse_float(value).ok())
    };
    let mut first: Option<(usize, String, Option<f64>)> = None;
    for frame in frames {
        let Some(state) = frame.metadata.get("standard_state") else {
            continue;
        };
        let state = state.trim().to_ascii_lowercase();
        let reference = match state.as_str() {
            "molar" => number(frame, &["standard_concentration_m", "concentration_m"]),
            _ => number(frame, &["standard_pressure_atm", "P"]),
        };
        let describe = |state: &str, reference: Option<f64>| match (state, reference) {
            ("molar", Some(value)) => format!("{value} M"),
            ("gas", Some(value)) => format!("gas at {value} atm"),
            (state, _) => state.to_string(),
        };
        match &first {
            None => first = Some((frame.source_index, state, reference)),
            Some((index, earlier, earlier_reference)) => {
                let differs = *earlier != state
                    || matches!((earlier_reference, reference), (Some(a), Some(b)) if (a - b).abs() > 1e-6 * a.abs().max(b.abs()));
                if differs {
                    return Err(SayukiError::new(format!(
                        "free energies in one ensemble use different standard states (frame {index}: {}, frame {}: {}); compute them with one standard state",
                        describe(earlier, *earlier_reference),
                        frame.source_index,
                        describe(&state, reference)
                    )));
                }
                // The first stated pressure/concentration may follow an unqualified state.
                if earlier_reference.is_none() && reference.is_some() {
                    first = Some((frame.source_index, state, reference));
                }
            }
        }
    }
    Ok(())
}

struct DuplicateThresholds {
    geometry: f64,
    rmsd: Option<f64>,
    rotational: Option<f64>,
}

// Decide whether `frame` repeats `cluster`, assuming the energies already match.
//
// `fast` requires every enabled test. The fingerprint is the gate and RMSD and
// rotational constants can only tighten it, which suits large post-optimisation
// ensembles where the cheap test does most of the work.
//
// `cregen` follows `cregen_CRE` in CREST: a small RMSD alone proves a duplicate,
// and an RMSD up to twice that value counts if the rotational constants also
// agree within half their threshold. CREGEN scales that threshold with rotational
// anisotropy; this uses the plain relative difference. The comparison accepts
// the mirror image, also as CREGEN does, and `--geom-thresh` does not apply. The
// fingerprint only serves as a lower bound that skips hopeless pairs.
fn is_duplicate(
    mode: IsostatMode,
    thresholds: &DuplicateThresholds,
    comparison: &GeometryComparison,
    candidate: &ComparedStructure,
    leader: &ComparedStructure,
) -> bool {
    let frame = candidate.frame;
    let rotational_gap =
        || rotational_constants_diff_values(candidate.rotational, leader.rotational);
    match mode {
        IsostatMode::Fast => {
            if !fingerprints_within(
                candidate.fingerprint,
                leader.fingerprint,
                thresholds.geometry,
            ) {
                return false;
            }
            if let Some(limit) = thresholds.rmsd {
                if comparison.rmsd(frame, leader.frame, limit) >= limit {
                    return false;
                }
            }
            !matches!(thresholds.rotational, Some(limit) if rotational_gap() >= limit)
        }
        IsostatMode::Cregen => {
            let rmsd_limit = thresholds.rmsd.unwrap_or(CREGEN_RMSD_THRESHOLD_ANGSTROM);
            let rotational_limit = thresholds.rotational.unwrap_or(CREGEN_ROTATIONAL_THRESHOLD);
            if rmsd_bound_reaches(
                candidate.fingerprint,
                leader.fingerprint,
                comparison.atom_count(frame),
                2.0 * rmsd_limit,
            ) {
                return false;
            }
            let rmsd = comparison.rmsd_or_mirror(frame, leader.frame, rmsd_limit);
            rmsd < rmsd_limit
                || (rmsd < 2.0 * rmsd_limit && rotational_gap() < 0.5 * rotational_limit)
        }
    }
}

// Mirror degeneracy of each cluster, used as a statistical weight.
//
// A conformer that cannot be superimposed on its own mirror image exists as two
// distinct wells of equal energy, while a conformer with a mirror plane or
// inversion centre is one well. Gauche butane is the textbook case: one anti
// well and two gauche wells. Counting each cluster once understates chiral
// conformers whenever the two kinds coexist.
//
// The count must not depend on sampling, so a chiral cluster gets 2 only if its
// partner is not already a cluster of its own. That covers `fast` mode without
// RMSD, where the fingerprint merges partners, and a search that found one
// enantiomeric form only. When both are clusters, each keeps 1.
//
// An enantiopure chiral molecule gets 2 everywhere. That is a common factor and
// cancels in the weights, so stereocentres need no special handling.
//
// Permutational rotamers are not counted here: exchanging equivalent atoms does
// not give a new physical state, and that factor belongs to the symmetry number
// in the rotational partition function, handled by the thermochemistry stage.
fn mirror_degeneracies(
    clusters: &[Cluster],
    comparison: &GeometryComparison,
    energy_threshold: f64,
    tolerance: f64,
) -> Vec<usize> {
    clusters
        .iter()
        .enumerate()
        .map(|(idx, cluster)| {
            let mirrored = mirrored_frame(&cluster.representative);
            if comparison.rmsd(&cluster.representative, &mirrored, tolerance) < tolerance {
                return 1;
            }
            let atom_count = comparison.atom_count(&cluster.representative);
            let energy = cluster.representative.energy_hartree.unwrap();
            // Clusters are in energy order, so the partners within the energy
            // threshold are the runs on either side of this one.
            let within = |other: &&Cluster| {
                (other.representative.energy_hartree.unwrap() - energy).abs() * HARTREE_TO_KCAL_MOL
                    < energy_threshold
            };
            let below = clusters[..idx].iter().rev().take_while(within);
            let above = clusters[idx + 1..].iter().take_while(within);
            // A mirror image has the same fingerprint, so the bound applies.
            let partner_is_a_cluster = below.chain(above).any(|other| {
                !rmsd_bound_reaches(
                    &cluster.fingerprint,
                    &other.fingerprint,
                    atom_count,
                    tolerance,
                ) && comparison.rmsd(&mirrored, &other.representative, tolerance) < tolerance
            });
            if partner_is_a_cluster {
                1
            } else {
                2
            }
        })
        .collect()
}

fn boltzmann_weights(clusters: &[Cluster], degeneracies: &[usize], temperature: f64) -> Vec<f64> {
    let min_energy = clusters
        .iter()
        .filter_map(|cluster| cluster.representative.energy_hartree)
        .fold(f64::INFINITY, f64::min);
    let raw = clusters
        .iter()
        .zip(degeneracies.iter())
        .map(|(cluster, &degeneracy)| {
            let delta_e = cluster.representative.energy_hartree.unwrap() - min_energy;
            degeneracy as f64 * (-delta_e / (KB_HARTREE_PER_K * temperature)).exp()
        })
        .collect::<Vec<_>>();
    let partition = raw.iter().sum::<f64>();
    raw.into_iter().map(|weight| weight / partition).collect()
}

// `threshold` drops each conformer below a fixed weight. `cumulative` keeps
// conformers in energy order until they account for that share of the
// population. The cumulative form is the safer one to screen with: a weight
// cutoff depends on how many conformers share the population, so it discards
// most of a flexible molecule's ensemble and can remove every conformer.
fn population_keep_mask(
    weights: &[f64],
    threshold: Option<f64>,
    cumulative: Option<f64>,
) -> Vec<bool> {
    let mut covered = 0.0;
    let mut complete = false;
    weights
        .iter()
        .map(|&weight| {
            if complete || threshold.is_some_and(|limit| weight < limit) {
                return false;
            }
            covered += weight;
            complete = cumulative.is_some_and(|target| covered >= target);
            true
        })
        .collect()
}

// `neighbours` says whether to look for each cluster's nearest neighbour at all,
// with the RMSD threshold and whether rotational constants apply; the job
// model's selection reads only the weights and skips it.
#[allow(clippy::too_many_arguments)]
fn cluster_statistics(
    clusters: &[Cluster],
    weights: &[f64],
    degeneracies: &[usize],
    reference_energy: f64,
    comparison: &GeometryComparison,
    mode: IsostatMode,
    energy_threshold: f64,
    neighbours: Option<(Option<f64>, bool)>,
) -> Vec<ClusterStats> {
    let nearest = match neighbours {
        Some((rmsd_threshold, include_rot)) => nearest_clusters(
            clusters,
            comparison,
            mode,
            energy_threshold,
            rmsd_threshold,
            include_rot,
        ),
        None => vec![Nearest::default(); clusters.len()],
    };
    nearest
        .into_iter()
        .enumerate()
        .map(|(idx, nearest)| {
            let energy = clusters[idx].representative.energy_hartree.unwrap();
            ClusterStats {
                delta_e_kcal: (energy - reference_energy) * HARTREE_TO_KCAL_MOL,
                struct_min_angstrom: nearest.geometry,
                rmsd_min_angstrom: nearest.rmsd,
                rot_min_relative: nearest.rotational,
                boltzmann_weight: Some(weights[idx]),
                mirror_degeneracy: degeneracies[idx],
            }
        })
        .collect()
}

// Distance from each cluster to the nearest other cluster within the energy
// threshold, for the report. Those are the clusters the duplicate test compared
// it with, so each number is the margin by which the two stayed apart. A cluster
// with no other cluster that close gets none: no geometry threshold could have
// merged it. These numbers do not influence any decision.
//
// Only pairs inside the threshold are visited. Clusters are in energy order, so
// a cluster's partners are the run that follows it, and the work grows with the
// ensemble times the clusters per energy threshold instead of with the square of
// the ensemble: a nearest neighbour over all pairs took minutes on ten thousand
// clusters, most of it in pairs that were never candidates for a merge. The
// fingerprint scan of a pair stops as soon as it cannot improve either cluster.
//
// RMSD is reported only below twice the RMSD threshold, the range where CREGEN's
// rule still looks at rotational constants and where a margin says something
// about the threshold. An exact nearest RMSD needs a rotation search for nearly
// every pair, because the fingerprint bound is far below the RMSD of two
// different conformers; with the cap, the bound rules out almost every pair, and
// the rest are searched by rising bound, skipping those the searches before them
// made hopeless.
fn nearest_clusters(
    clusters: &[Cluster],
    comparison: &GeometryComparison,
    mode: IsostatMode,
    energy_threshold: f64,
    rmsd_threshold: Option<f64>,
    include_rot: bool,
) -> Vec<Nearest> {
    let count = clusters.len();
    let partners = |first: usize| {
        let energy = clusters[first].representative.energy_hartree.unwrap();
        ((first + 1)..count).take_while(move |&second| {
            (clusters[second].representative.energy_hartree.unwrap() - energy) * HARTREE_TO_KCAL_MOL
                < energy_threshold
        })
    };

    let mut best_gap = vec![f64::INFINITY; count];
    let mut best_rot = vec![f64::INFINITY; count];
    for first in 0..count {
        for second in partners(first) {
            let limit = best_gap[first].max(best_gap[second]);
            let (left, right) = (&clusters[first].fingerprint, &clusters[second].fingerprint);
            if let Some(largest) = largest_gap_below(left, right, limit) {
                best_gap[first] = best_gap[first].min(largest);
                best_gap[second] = best_gap[second].min(largest);
            }
            if include_rot {
                let delta = rotational_constants_diff_values(
                    &clusters[first].rotational_constants,
                    &clusters[second].rotational_constants,
                );
                best_rot[first] = best_rot[first].min(delta);
                best_rot[second] = best_rot[second].min(delta);
            }
        }
    }

    let rmsd_cap = rmsd_threshold.map(|threshold| 2.0 * threshold);
    let mut best_rmsd = vec![f64::INFINITY; count];
    if let Some(cap) = rmsd_cap {
        let mut bounds = Vec::new();
        for first in 0..count {
            let atom_count = comparison.atom_count(&clusters[first].representative);
            for second in partners(first) {
                if let Some(bound) = rmsd_bound_below(
                    &clusters[first].fingerprint,
                    &clusters[second].fingerprint,
                    atom_count,
                    cap,
                ) {
                    bounds.push((bound, first, second));
                }
            }
        }
        bounds.sort_by(|left, right| left.0.total_cmp(&right.0));
        for (bound, first, second) in bounds {
            if bound >= best_rmsd[first] && bound >= best_rmsd[second] {
                continue;
            }
            let rmsd = comparison.duplicate_rmsd(
                mode,
                &clusters[first].representative,
                &clusters[second].representative,
                0.0,
            );
            best_rmsd[first] = best_rmsd[first].min(rmsd);
            best_rmsd[second] = best_rmsd[second].min(rmsd);
        }
    }

    let finite = |value: f64| value.is_finite().then_some(value);
    (0..count)
        .map(|idx| Nearest {
            geometry: finite(best_gap[idx]),
            rmsd: rmsd_cap.and_then(|cap| (best_rmsd[idx] < cap).then_some(best_rmsd[idx])),
            rotational: include_rot.then(|| finite(best_rot[idx])).flatten(),
        })
        .collect()
}

// `fingerprint_gap(left, right).rmsd_lower_bound(atoms)` when it is below `cap`,
// else `None`, with the early exits of `rmsd_bound_reaches`. Only prunes the
// report's searches, so the order of the scan does not matter to anything else.
fn rmsd_bound_below(
    left: &DistanceFingerprint,
    right: &DistanceFingerprint,
    atom_count: usize,
    cap: f64,
) -> Option<f64> {
    if left.element_pairs != right.element_pairs {
        return None;
    }
    if atom_count < 2 {
        return Some(0.0);
    }
    let atoms = atom_count as f64;
    let largest_limit = cap * (2.0 * atoms).sqrt();
    let sum_limit = cap * cap * left.values.len().max(1) as f64 * (2.0 * atoms) / (atoms - 1.0);
    let mut largest = 0.0f64;
    let mut sum_squares = 0.0;
    for (a, b) in left.values.iter().rev().zip(right.values.iter().rev()) {
        let gap = (a - b).abs();
        largest = largest.max(gap);
        sum_squares += gap * gap;
        if gap >= largest_limit || sum_squares >= sum_limit {
            return None;
        }
    }
    let rms = (sum_squares / left.values.len().max(1) as f64).sqrt();
    Some(FingerprintGap { largest, rms }.rmsd_lower_bound(atom_count))
}

// The nearest cluster within the energy threshold by each measure.
#[derive(Clone, Copy, Default)]
struct Nearest {
    geometry: Option<f64>,
    rmsd: Option<f64>,
    rotational: Option<f64>,
}

// `fingerprint_gap(left, right).largest` when it is below `limit`, else `None`.
// The scan runs from the long distances, where conformers differ most, so a pair
// that cannot come under the limit usually stops within a few values.
fn largest_gap_below(
    left: &DistanceFingerprint,
    right: &DistanceFingerprint,
    limit: f64,
) -> Option<f64> {
    if left.values.len() != right.values.len() {
        return None;
    }
    let mut largest = 0.0f64;
    for (a, b) in left.values.iter().rev().zip(right.values.iter().rev()) {
        largest = largest.max((a - b).abs());
        if largest >= limit {
            return None;
        }
    }
    (left.element_pairs == right.element_pairs).then_some(largest)
}

// `Energy` has always meant an electronic energy in this comment, and later
// stages read it back that way. Anything else keeps its own label so a free
// energy stays a free energy after a round trip through cluster.xyz.
fn energy_comment_label(frame: &Frame) -> &str {
    match frame.energy_key.as_deref() {
        Some(key) if energy_kind(key) != EnergyKind::Electronic => key,
        _ => "Energy",
    }
}

/// The provenance a frame keeps through `cluster.xyz` and extracted members, as
/// top-level fields a later reader finds (issue #42). `source_frame` and
/// `run_frame` name the calculation a frame came from, and `thermo` finds its
/// frequency log by them, so an input's own values pass through unchanged; a
/// frame without `source_frame` gets its position in this input, as before.
/// `input_frame` is always its position in this input.
pub(crate) fn provenance_pieces(frame: &Frame) -> Vec<String> {
    let carried = |key: &str| {
        frame
            .metadata
            .get(key)
            .and_then(|value| value.trim().parse::<usize>().ok())
    };
    let mut pieces = vec![format!(
        "source_frame = {}",
        carried("source_frame").unwrap_or(frame.source_index)
    )];
    if let Some(run_frame) = carried("run_frame") {
        pieces.push(format!("run_frame = {run_frame}"));
    }
    pieces.push(format!("input_frame = {}", frame.source_index));
    // The quoted original comment is opaque on re-import. These independent
    // labels also preserve frames for which only one electronic-state field is known.
    if let Some(charge) = frame.charge {
        pieces.push(format!("charge={charge}"));
    }
    if let Some(multiplicity) = frame.multiplicity {
        pieces.push(format!("multiplicity={multiplicity}"));
    }
    pieces
}

/// The conditions a free energy was computed at, kept top-level so that reading
/// the output back weighs it at the same temperature (issue #41) and compares the
/// same standard state (#44): `T`, which `boltzmann_temperature` reads, and the
/// keys `same_standard_state` reads. Inside `original_comment` they would be
/// quoted text, which no reader looks at.
pub(crate) fn basis_pieces(frame: &Frame) -> Vec<String> {
    let free = frame
        .energy_key
        .as_deref()
        .is_some_and(|key| energy_kind(key) == EnergyKind::Free);
    let mut pieces = Vec::new();
    if free {
        if let Some(value) = frame
            .metadata
            .get("T")
            .filter(|value| parse_float(value).is_ok_and(f64::is_finite))
        {
            pieces.push(format!("T = {}", value.trim()));
        }
        if let Some(state) = frame
            .metadata
            .get("standard_state")
            .filter(|state| matches!(state.trim().to_ascii_lowercase().as_str(), "gas" | "molar"))
        {
            pieces.push(format!("standard_state = {}", state.trim()));
        }
        for key in ["standard_pressure_atm", "standard_concentration_m"] {
            if let Some(value) = frame
                .metadata
                .get(key)
                .filter(|value| parse_float(value).is_ok_and(f64::is_finite))
            {
                pieces.push(format!("{key} = {}", value.trim()));
            }
        }
    }
    pieces
}

pub fn cluster_comment(index: usize, cluster: &Cluster, stats: &ClusterStats) -> String {
    let energy = cluster.representative.energy_hartree.unwrap();
    let mut pieces = vec![
        format!(
            "{} = {:.12} a.u.",
            energy_comment_label(&cluster.representative),
            energy
        ),
        format!("DE = {:.6} kcal/mol", stats.delta_e_kcal),
        format!("cluster = {}", index),
        format!("count = {}", cluster.count()),
    ];
    pieces.extend(provenance_pieces(&cluster.representative));
    pieces.extend(basis_pieces(&cluster.representative));
    if let Some(gap) = stats.struct_min_angstrom {
        pieces.push(format!("DGmin = {:.6} Angstrom", gap));
    }
    if let Some(rmsd) = stats.rmsd_min_angstrom {
        pieces.push(format!("RMSDmin = {:.6} Angstrom", rmsd));
    }
    if let Some(delta_rot) = stats.rot_min_relative {
        pieces.push(format!("DRmin = {:.6}", delta_rot));
    }
    pieces.push(format!("degeneracy = {}", stats.mirror_degeneracy));
    if let Some(weight) = stats.boltzmann_weight {
        pieces.push(format!("Boltzmann_w = {:.8}", weight));
    }
    if !cluster.representative.comment.is_empty() {
        pieces.push(format!(
            "original_comment = '{}'",
            cluster.representative.comment.replace('\'', "\\'")
        ));
    }
    pieces.join(" ")
}

/// The text of `cluster.xyz`: one representative per cluster, in energy order,
/// each with the comment `cluster_comment` builds.
pub fn cluster_xyz_text(result: &IsostatResult) -> Result<String> {
    let frames = result
        .clusters
        .iter()
        .enumerate()
        .map(|(idx, cluster)| {
            (
                cluster.representative.clone(),
                Some(cluster_comment(idx + 1, cluster, &result.stats[idx])),
            )
        })
        .collect::<Vec<_>>();
    xyz_text(&frames)
}

pub fn summary_table(result: &IsostatResult) -> String {
    let mut lines = Vec::new();
    lines.push(format!("Mode:         {}", result.mode.as_str()));
    lines.push(format!("Input frames: {}", result.input_count));
    lines.push(format!(
        "Energy keys:  {}",
        format_list_or_na(&result.provenance.energy_keys)
    ));
    if !result.provenance.observed_energy_keys.is_empty() {
        lines.push(format!(
            "Observed:     {}",
            format_list_or_na(&result.provenance.observed_energy_keys)
        ));
    }
    if let Some(unit) = result.input_energy_unit {
        lines.push(format!(
            "Input unit:   {} (converted to Hartree)",
            unit.as_str()
        ));
    }
    if let Some(source) = provenance_value(&result.provenance, "thermo_source") {
        let mut thermo = format!("source={}", source);
        if let Some(engine) = provenance_value(&result.provenance, "thermo_engine") {
            thermo.push_str(&format!(", engine={}", engine));
        }
        if let Some(model) = provenance_value(&result.provenance, "thermo_model") {
            thermo.push_str(&format!(", model={}", model));
        }
        if let Some(temperature) = provenance_value(&result.provenance, "T") {
            thermo.push_str(&format!(", T={} K", temperature));
        }
        if let Some(pressure) = provenance_value(&result.provenance, "P") {
            thermo.push_str(&format!(", P={} atm", pressure));
        }
        lines.push(format!("Thermo:       {}", thermo));
    }
    if result.energy_window_filtered_count > 0 || result.topology_filtered_count > 0 {
        lines.push(format!(
            "Retained:     {} (energy-window filtered: {}, topology filtered: {})",
            result.selected_count,
            result.energy_window_filtered_count,
            result.topology_filtered_count
        ));
    }
    lines.push(format!("Clusters:     {}", result.clusters.len()));
    // The geometry threshold plays no part in `cregen` decisions, so printing it
    // there would suggest a control that does nothing.
    lines.push(match result.mode {
        IsostatMode::Fast => format!(
            "Thresholds:   geometry < {} A, energy < {} kcal/mol",
            result.geom_threshold, result.energy_threshold_kcal
        ),
        IsostatMode::Cregen => format!(
            "Thresholds:   energy < {} kcal/mol",
            result.energy_threshold_kcal
        ),
    });
    if let Some(window) = result.energy_window_kcal {
        lines.push(format!("Energy win:   <= {} kcal/mol from minimum", window));
    }
    if let Some(threshold) = result.rmsd_threshold_angstrom {
        lines.push(format!(
            "RMSD thresh:  < {} A after alignment and atom matching",
            threshold
        ));
    }
    if let Some(atoms) = &result.subrmsd_atoms {
        lines.push(format!(
            "SubRMSD:      geometry/RMSD atoms {}",
            atom_selection_label(atoms)
        ));
    }
    if let Some(pca) = &result.pca {
        let explained = if pca.explained_variance.is_empty() {
            "n/a".to_string()
        } else {
            pca.explained_variance
                .iter()
                .map(|value| format!("{:.4}", value))
                .collect::<Vec<_>>()
                .join(",")
        };
        let mut detail = format!(
            "{} PC(s), {} distance features, explained {}",
            pca.component_count, pca.feature_count, explained
        );
        if let Some(excluded) = &pca.excluded_atoms {
            detail.push_str(&format!(
                ", excluded atoms {}",
                atom_selection_label(excluded)
            ));
        }
        lines.push(format!("PCA:          {}", detail));
    }
    if let Some(analysis) = &result.dihedral_pca {
        let explained = if analysis.explained_variance.is_empty() {
            "n/a".to_string()
        } else {
            analysis
                .explained_variance
                .iter()
                .map(|value| format!("{:.4}", value))
                .collect::<Vec<_>>()
                .join(",")
        };
        let mut detail = format!(
            "{} PC(s), {} dihedral feature(s), explained {}",
            analysis.component_count, analysis.feature_count, explained
        );
        if let Some(k) = analysis.kmeans_k {
            detail.push_str(&format!(
                ", k-means {} group(s) in {} iteration(s)",
                k, analysis.kmeans_iterations
            ));
        }
        lines.push(format!("Dihedral PCA: {}", detail));
    }
    if let Some(threshold) = result.rotational_threshold {
        lines.push(format!(
            "Rot thresh:   < {} relative rotational-constant difference",
            threshold
        ));
    }
    if result.topology_mode != TopologyMode::Off {
        let mut topology = format!(
            "Topology:     {} (scale {})",
            result.topology_mode.as_str(),
            result.topology_scale
        );
        if let Some(reference) = &result.topology_reference_label {
            topology.push_str(&format!(", reference: {}", reference));
        }
        lines.push(topology);
    }
    if let Some(threshold) = result.boltzmann_threshold {
        lines.push(format!(
            "Population:   >= {} Boltzmann weight (filtered: {})",
            threshold, result.population_filtered_count
        ));
    }
    if let Some(target) = result.cumulative_population {
        lines.push(format!(
            "Population:   lowest clusters covering {} of the population (filtered: {})",
            target, result.population_filtered_count
        ));
    }
    lines.push(format!(
        "Kept weight:  {:.6} at {} K",
        result.retained_population, result.temperature
    ));
    lines.push(String::new());
    let include_rmsd = result.rmsd_threshold_angstrom.is_some();
    let include_rot = result.rotational_threshold.is_some();
    let mut header = format!(
        "{:>4} {:>7} {:>18} {:>14} {:>7} {:>10}",
        "#", "frame", "energy(H)", "DE(kcal/mol)", "count", "DGmin(A)"
    );
    if include_rmsd {
        header.push_str(&format!(" {:>11}", "RMSDmin(A)"));
    }
    if include_rot {
        header.push_str(&format!(" {:>10}", "DRmin"));
    }
    header.push_str(&format!(" {:>2} {:>12}", "g", "Boltzmann"));
    let pca_columns = result
        .pca
        .as_ref()
        .map(|analysis| analysis.component_count.min(2))
        .unwrap_or(0);
    for component_idx in 0..pca_columns {
        header.push_str(&format!(" {:>12}", format!("PC{}", component_idx + 1)));
    }
    let dihedral_pca_columns = result
        .dihedral_pca
        .as_ref()
        .map(|analysis| analysis.component_count.min(2))
        .unwrap_or(0);
    for component_idx in 0..dihedral_pca_columns {
        header.push_str(&format!(" {:>12}", format!("DPC{}", component_idx + 1)));
    }
    let include_dihedral_group = result
        .dihedral_pca
        .as_ref()
        .and_then(|analysis| analysis.kmeans_k)
        .is_some();
    if include_dihedral_group {
        header.push_str(&format!(" {:>7}", "DGroup"));
    }
    lines.push(header.clone());
    lines.push("-".repeat(header.len()));
    for (idx, cluster) in result.clusters.iter().enumerate() {
        let stats = &result.stats[idx];
        let weight = stats
            .boltzmann_weight
            .map(|value| format!("{:.6}", value))
            .unwrap_or_default();
        let gap = stats
            .struct_min_angstrom
            .map(|value| format!("{:.6}", value))
            .unwrap_or_default();
        let mut row = format!(
            "{:>4} {:>7} {:>18.10} {:>14.6} {:>7} {:>10}",
            idx + 1,
            cluster.representative.source_index,
            cluster.representative.energy_hartree.unwrap(),
            stats.delta_e_kcal,
            cluster.count(),
            gap
        );
        if include_rmsd {
            let rmsd = stats
                .rmsd_min_angstrom
                .map(|value| format!("{:.6}", value))
                .unwrap_or_default();
            row.push_str(&format!(" {:>11}", rmsd));
        }
        if include_rot {
            let delta_rot = stats
                .rot_min_relative
                .map(|value| format!("{:.6}", value))
                .unwrap_or_default();
            row.push_str(&format!(" {:>10}", delta_rot));
        }
        row.push_str(&format!(" {:>2} {:>12}", stats.mirror_degeneracy, weight));
        // Each row prints exactly the PC columns the header named. Slicing,
        // unlike `take`, still panics if a frame has fewer components, so a
        // short vector cannot shift the later columns of the table.
        if let Some(pca) = &result.pca {
            for value in &pca.coordinates[idx].values[..pca_columns] {
                row.push_str(&format!(" {:>12.6}", value));
            }
        }
        if let Some(analysis) = &result.dihedral_pca {
            for value in &analysis.coordinates[idx].values[..dihedral_pca_columns] {
                row.push_str(&format!(" {:>12.6}", value));
            }
            if include_dihedral_group {
                let label = analysis.coordinates[idx]
                    .kmeans_cluster
                    .map(|value| value.to_string())
                    .unwrap_or_default();
                row.push_str(&format!(" {:>7}", label));
            }
        }
        lines.push(row);
    }
    if let Some(warning) = imaginary_cluster_warning(result) {
        lines.push(warning);
    }
    lines.join("\n") + "\n"
}

// Last in the summary so it stays on screen, and worded per kept structure: a saddle
// point dropped by the filters needs no attention, but one that survives may be the
// structure the user reads off the top of this table.
fn imaginary_cluster_warning(result: &IsostatResult) -> Option<String> {
    let ranks = result
        .clusters
        .iter()
        .enumerate()
        .filter(|(_, cluster)| {
            cluster
                .representative
                .metadata
                .get("imag_freqs")
                .and_then(|value| value.parse::<usize>().ok())
                .is_some_and(|count| count > 0)
        })
        .map(|(index, _)| (index + 1).to_string())
        .collect::<Vec<_>>();
    (!ranks.is_empty()).then(|| {
        format!(
            "Warning: ranked structure(s) {} have imaginary frequencies. They are saddle points, not minima, so their free energies are unreliable. Reoptimize them unless a transition state is intended.",
            ranks.join(",")
        )
    })
}

fn optional_f64(value: Option<f64>) -> String {
    value
        .map(|item| format!("{:.6}", item))
        .unwrap_or_else(|| "n/a".to_string())
}

fn format_list_or_na(values: &[String]) -> String {
    if values.is_empty() {
        "n/a".to_string()
    } else {
        values.join(",")
    }
}

fn provenance_value(provenance: &IsostatProvenance, key: &str) -> Option<String> {
    provenance
        .thermo_metadata
        .iter()
        .find(|summary| summary.key == key)
        .map(|summary| format_list_or_na(&summary.values))
}

fn provenance_report_key(key: &str) -> &str {
    match key {
        "T" => "thermo_temperature_k",
        "P" => "thermo_pressure_atm",
        other => other,
    }
}

pub fn report_text(
    result: &IsostatResult,
    input_path: Option<&Path>,
    output_path: Option<&Path>,
) -> String {
    let mut lines = Vec::new();
    lines.push("# SayukiClus Isostat Report".to_string());
    lines.push(String::new());
    lines.push(format!("mode: {}", result.mode.as_str()));
    if let Some(path) = input_path {
        lines.push(format!("input: {}", path.display()));
    }
    if let Some(path) = output_path {
        lines.push(format!("output: {}", path.display()));
    }
    lines.push(format!("input_frames: {}", result.input_count));
    lines.push(format!("retained_frames: {}", result.selected_count));
    lines.push(format!(
        "energy_window_filtered_frames: {}",
        result.energy_window_filtered_count
    ));
    lines.push(format!(
        "topology_filtered_frames: {}",
        result.topology_filtered_count
    ));
    lines.push(format!(
        "population_filtered_clusters: {}",
        result.population_filtered_count
    ));
    lines.push(format!("clusters: {}", result.clusters.len()));
    lines.push(format!(
        "retained_population: {:.8}",
        result.retained_population
    ));
    lines.push(String::new());
    lines.push("[thresholds]".to_string());
    lines.push(format!("geometry_angstrom: {:.6}", result.geom_threshold));
    lines.push(format!(
        "energy_kcal_mol: {:.6}",
        result.energy_threshold_kcal
    ));
    lines.push(format!("temperature_k: {:.6}", result.temperature));
    lines.push(format!(
        "energy_window_kcal_mol: {}",
        optional_f64(result.energy_window_kcal)
    ));
    lines.push(format!(
        "rmsd_angstrom: {}",
        optional_f64(result.rmsd_threshold_angstrom)
    ));
    lines.push(format!(
        "rotational_relative: {}",
        optional_f64(result.rotational_threshold)
    ));
    lines.push(format!(
        "boltzmann_weight: {}",
        optional_f64(result.boltzmann_threshold)
    ));
    lines.push(format!(
        "cumulative_population: {}",
        optional_f64(result.cumulative_population)
    ));
    lines.push(format!(
        "mirror_degeneracy: {}",
        if result.mirror_degeneracy {
            "on"
        } else {
            "off"
        }
    ));
    lines.push(format!(
        "subrmsd_atoms: {}",
        result
            .subrmsd_atoms
            .as_deref()
            .map(atom_selection_label)
            .unwrap_or_else(|| "n/a".to_string())
    ));
    lines.push(format!("topology_mode: {}", result.topology_mode.as_str()));
    lines.push(format!("topology_scale: {:.6}", result.topology_scale));
    lines.push(format!(
        "topology_reference: {}",
        result.topology_reference_label.as_deref().unwrap_or("n/a")
    ));
    lines.push(String::new());
    lines.push("[provenance]".to_string());
    lines.push(format!(
        "energy_keys: {}",
        format_list_or_na(&result.provenance.energy_keys)
    ));
    lines.push(format!(
        "observed_energy_keys: {}",
        format_list_or_na(&result.provenance.observed_energy_keys)
    ));
    lines.push(format!(
        "assumed_energy_unit: {}",
        result
            .input_energy_unit
            .unwrap_or(EnergyUnit::Hartree)
            .as_str()
    ));
    for summary in &result.provenance.thermo_metadata {
        lines.push(format!(
            "{}: {}",
            provenance_report_key(&summary.key),
            format_list_or_na(&summary.values)
        ));
    }
    if let Some(max_imaginary_frequencies) = result.provenance.max_imaginary_frequencies {
        lines.push(format!("imag_freqs_max: {}", max_imaginary_frequencies));
        lines.push(format!(
            "imag_freqs_positive_frames: {}",
            result.provenance.imaginary_frequency_frame_count
        ));
    }
    lines.push(String::new());
    if let Some(pca) = &result.pca {
        lines.push("[pca]".to_string());
        lines.push("enabled: true".to_string());
        lines.push("feature: sorted_distance_fingerprint".to_string());
        lines.push(format!("components: {}", pca.component_count));
        lines.push(format!("feature_count: {}", pca.feature_count));
        lines.push(format!("atom_count: {}", pca.atom_count));
        lines.push(format!(
            "excluded_atoms: {}",
            pca.excluded_atoms
                .as_deref()
                .map(atom_selection_label)
                .unwrap_or_else(|| "n/a".to_string())
        ));
        lines.push(format!(
            "explained_variance: {}",
            if pca.explained_variance.is_empty() {
                "n/a".to_string()
            } else {
                pca.explained_variance
                    .iter()
                    .map(|value| format!("{:.8}", value))
                    .collect::<Vec<_>>()
                    .join(",")
            }
        ));
        lines.push(String::new());
    }
    if let Some(analysis) = &result.dihedral_pca {
        lines.push("[dihedral_pca]".to_string());
        lines.push("enabled: true".to_string());
        lines.push("feature: dihedral_sin_cos".to_string());
        lines.push(format!(
            "dihedrals: {}",
            analysis
                .dihedrals
                .iter()
                .map(DihedralSpec::one_based_label)
                .collect::<Vec<_>>()
                .join(",")
        ));
        lines.push(format!("components: {}", analysis.component_count));
        lines.push(format!("feature_count: {}", analysis.feature_count));
        lines.push(format!("dihedral_count: {}", analysis.dihedral_count));
        lines.push(format!(
            "kmeans_clusters: {}",
            analysis
                .kmeans_k
                .map(|value| value.to_string())
                .unwrap_or_else(|| "n/a".to_string())
        ));
        lines.push(format!("kmeans_iterations: {}", analysis.kmeans_iterations));
        lines.push(format!(
            "explained_variance: {}",
            if analysis.explained_variance.is_empty() {
                "n/a".to_string()
            } else {
                analysis
                    .explained_variance
                    .iter()
                    .map(|value| format!("{:.8}", value))
                    .collect::<Vec<_>>()
                    .join(",")
            }
        ));
        lines.push(String::new());
    }
    lines.push("[clusters]".to_string());
    for (idx, cluster) in result.clusters.iter().enumerate() {
        let stats = &result.stats[idx];
        let member_frames = cluster
            .members
            .iter()
            .map(|frame| frame.source_index.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let member_energies = cluster
            .members
            .iter()
            .map(|frame| {
                frame
                    .energy_hartree
                    .map(|energy| format!("{:.12}", energy))
                    .unwrap_or_else(|| "n/a".to_string())
            })
            .collect::<Vec<_>>()
            .join(",");
        lines.push(format!("cluster: {}", idx + 1));
        lines.push(format!(
            "  representative_frame: {}",
            cluster.representative.source_index
        ));
        lines.push(format!(
            "  representative_energy_hartree: {:.12}",
            cluster.representative.energy_hartree.unwrap()
        ));
        lines.push(format!("  delta_e_kcal_mol: {:.6}", stats.delta_e_kcal));
        lines.push(format!("  count: {}", cluster.count()));
        lines.push(format!("  member_frames: {}", member_frames));
        lines.push(format!("  member_energies_hartree: {}", member_energies));
        lines.push(format!(
            "  dgmin_angstrom: {}",
            optional_f64(stats.struct_min_angstrom)
        ));
        lines.push(format!(
            "  rmsdmin_angstrom: {}",
            optional_f64(stats.rmsd_min_angstrom)
        ));
        lines.push(format!(
            "  drmin_relative: {}",
            optional_f64(stats.rot_min_relative)
        ));
        lines.push(format!("  mirror_degeneracy: {}", stats.mirror_degeneracy));
        lines.push(format!(
            "  boltzmann_weight: {}",
            stats
                .boltzmann_weight
                .map(|weight| format!("{:.8}", weight))
                .unwrap_or_else(|| "n/a".to_string())
        ));
        if let Some(pca) = &result.pca {
            for (component_idx, value) in pca.coordinates[idx].values.iter().enumerate() {
                lines.push(format!("  pc{}: {:.8}", component_idx + 1, value));
            }
        }
        if let Some(analysis) = &result.dihedral_pca {
            for (spec, angle) in analysis
                .dihedrals
                .iter()
                .zip(analysis.coordinates[idx].angles_deg.iter().copied())
            {
                lines.push(format!(
                    "  dihedral_{}_deg: {:.8}",
                    spec.one_based_label(),
                    angle
                ));
            }
            for (component_idx, value) in analysis.coordinates[idx].values.iter().enumerate() {
                lines.push(format!("  dihedral_pc{}: {:.8}", component_idx + 1, value));
            }
            if let Some(label) = analysis.coordinates[idx].kmeans_cluster {
                lines.push(format!("  dihedral_kmeans_cluster: {}", label));
            }
        }
    }
    lines.push(String::new());
    lines.join("\n")
}

/// Everything one isostat run knows before it writes a file. The frames and
/// resolved options stay with the result because a threshold sweep has to
/// re-enter the decision loop with exactly the ensemble this run used.
#[derive(Clone, Debug)]
pub struct IsostatAnalysis {
    pub frames: Vec<Frame>,
    pub options: IsostatOptions,
    pub result: IsostatResult,
}

/// Cluster frames already read from the input. The checks run in the order the
/// file-based `analyze_isostat` of the engine has always used: the energy unit
/// first, then the topology reference, which `read_frames` reads.
pub fn analyze_frames(
    frames: Vec<Frame>,
    options: &IsostatOptions,
    read_frames: impl FnOnce(&Path) -> Result<Vec<Frame>>,
) -> Result<IsostatAnalysis> {
    if options.energy_unit.is_none() {
        reject_unstated_extxyz_energies(&frames)?;
    }
    let options = resolve_topology_reference(options, read_frames)?;
    let result = cluster_frames(&frames, &options)?;
    Ok(IsostatAnalysis {
        frames,
        options,
        result,
    })
}

// Extended XYZ energies state no unit, and ASE writes them in eV while everything
// else here defaults to Hartree. Guessing either way is unsafe: a 0.05 eV gap read
// as Hartree becomes 31 kcal/mol and an energy window silently deletes the frame.
// So this one format has to name its unit. `Properties=` identifies extended XYZ.
fn reject_unstated_extxyz_energies(frames: &[Frame]) -> Result<()> {
    let extxyz = frames
        .iter()
        .find(|frame| frame.energy_hartree.is_some() && frame.metadata.contains_key("Properties"));
    match extxyz {
        Some(frame) => Err(SayukiError::new(format!(
            "frame {} is extended XYZ, whose energies state no unit (ASE writes eV); pass --energy-unit ev or --energy-unit hartree, or set [isostat].energy_unit",
            frame.source_index
        ))),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::read_xyz;
    use crate::xyz::Atom;

    fn sample_frames() -> Vec<Frame> {
        read_xyz(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/isomers.xyz"),
            None,
        )
        .unwrap()
    }

    fn frame_from_points(source_index: usize, energy: f64, points: &[[f64; 3]]) -> Frame {
        let symbols = vec!["H"; points.len()];
        frame_from_symbols_points(source_index, energy, &symbols, points)
    }

    fn frame_from_symbols_points(
        source_index: usize,
        energy: f64,
        symbols: &[&str],
        points: &[[f64; 3]],
    ) -> Frame {
        Frame {
            atoms: symbols
                .iter()
                .zip(points.iter())
                .map(|(symbol, point)| Atom {
                    symbol: (*symbol).to_string(),
                    x: point[0],
                    y: point[1],
                    z: point[2],
                    extra: Vec::new(),
                })
                .collect(),
            comment: format!("E={}", energy),
            source_index,
            energy_hartree: Some(energy),
            energy_key: None,
            charge: None,
            multiplicity: None,
            metadata: Default::default(),
        }
    }

    fn thermo_frame(source_index: usize, energy: f64, imag_freqs: usize) -> Frame {
        let mut frame = frame_from_points(source_index, energy, &[[0.0, 0.0, 0.0]]);
        frame.comment = format!(
            "G={} T=298.15 P=1.0 thermo_source=sayukiclus-thermo thermo_engine=orca thermo_model=rrho imag_freqs={}",
            energy, imag_freqs
        );
        frame.metadata.insert("G".to_string(), energy.to_string());
        frame.metadata.insert("T".to_string(), "298.15".to_string());
        frame.metadata.insert("P".to_string(), "1.0".to_string());
        frame
            .metadata
            .insert("thermo_source".to_string(), "sayukiclus-thermo".to_string());
        frame
            .metadata
            .insert("thermo_engine".to_string(), "orca".to_string());
        frame
            .metadata
            .insert("thermo_model".to_string(), "rrho".to_string());
        frame
            .metadata
            .insert("standard_state".to_string(), "gas".to_string());
        frame
            .metadata
            .insert("imag_freqs".to_string(), imag_freqs.to_string());
        frame
    }

    // The early exits in the duplicate test must agree with the full gap at
    // every threshold, including values exactly on the observed gaps.
    #[test]
    fn early_exit_verdicts_match_the_full_fingerprint_gap() {
        let frames = sample_frames();
        let fingerprints = frames.iter().map(distance_fingerprint).collect::<Vec<_>>();
        let atom_count = frames[0].atoms.len();
        for left in &fingerprints {
            for right in &fingerprints {
                let gap = fingerprint_gap(left, right);
                let bound = gap.rmsd_lower_bound(atom_count);
                for limit in [0.001, 0.01, 0.1, 0.5, 2.0, gap.largest, bound] {
                    if limit > 0.0 {
                        assert_eq!(fingerprints_within(left, right, limit), gap.largest < limit);
                        assert_eq!(
                            rmsd_bound_reaches(left, right, atom_count, limit),
                            bound >= limit,
                            "limit {limit}, bound {bound}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn clusters_by_energy_and_distance() {
        let result = cluster_frames(&sample_frames(), &IsostatOptions::default()).unwrap();
        assert_eq!(result.input_count, 4);
        assert_eq!(result.clusters.len(), 3);
        assert_eq!(result.clusters[0].count(), 2);
        assert_eq!(result.clusters[0].representative.source_index, 1);
        assert!(result.stats[0].delta_e_kcal.abs() < 1e-9);
    }

    #[test]
    fn respects_energy_threshold() {
        let options = IsostatOptions {
            energy_threshold_kcal: Some(0.0001),
            ..IsostatOptions::default()
        };
        let result = cluster_frames(&sample_frames(), &options).unwrap();
        assert_eq!(result.clusters.len(), 4);
    }

    #[test]
    fn respects_geometry_threshold() {
        let options = IsostatOptions {
            geom_threshold: 0.001,
            ..IsostatOptions::default()
        };
        let result = cluster_frames(&sample_frames(), &options).unwrap();
        assert_eq!(result.clusters.len(), 4);
    }

    #[test]
    fn aligned_rmsd_ignores_translation_and_rotation() {
        let left = frame_from_points(1, -1.0, &[[0.0, 0.0, 0.0], [0.0, 0.0, 1.0]]);
        let right = frame_from_points(2, -1.0, &[[5.0, -2.0, 1.0], [6.0, -2.0, 1.0]]);
        assert!(aligned_rmsd(&left, &right) < 1e-8);
    }

    #[test]
    fn superposition_by_index_undoes_a_rigid_motion() {
        let atom = |symbol: &str, x: f64, y: f64, z: f64| Atom {
            symbol: symbol.to_string(),
            x,
            y,
            z,
            extra: Vec::new(),
        };
        let onto = [
            atom("O", 0.0, 0.0, 0.0),
            atom("H", 0.96, 0.0, 0.0),
            atom("H", -0.24, 0.93, 0.0),
        ];
        // The same water turned 90 degrees about z and moved.
        let moving = [
            atom("O", 3.0, 1.0, 2.0),
            atom("H", 3.0, 1.96, 2.0),
            atom("H", 2.07, 0.76, 2.0),
        ];
        let (rmsd, placed) = superposed_by_index(&onto, &moving).unwrap();
        assert!(rmsd < 1e-6, "{rmsd}");
        for (point, target) in placed.iter().zip(&onto) {
            assert!((point[0] - target.x).abs() < 1e-6 && (point[1] - target.y).abs() < 1e-6);
        }
        assert!(superposed_by_index(&onto, &moving[..2]).is_none());
    }

    #[test]
    fn rotational_constants_ignore_translation_and_rotation() {
        let left = frame_from_symbols_points(
            1,
            -1.0,
            &["C", "H", "H"],
            &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        );
        let right = frame_from_symbols_points(
            2,
            -1.0,
            &["C", "H", "H"],
            &[[5.0, -2.0, 1.0], [5.0, -1.0, 1.0], [4.0, -2.0, 1.0]],
        );
        assert!(rotational_constants_diff(&left, &right) < 1e-8);
    }

    // A stereocentre with four different substituents, so the point set is
    // chiral even after atom exchange. Identical atoms would not be: their
    // mirror image is the same structure with different labels.
    const CHIRAL_SYMBOLS: [&str; 5] = ["C", "H", "F", "Cl", "Br"];
    const CHIRAL_POINTS: [[f64; 3]; 5] = [
        [0.0, 0.0, 0.0],
        [0.63, 0.63, 0.63],
        [-0.8, -0.8, 0.8],
        [-1.0, 1.0, -1.0],
        [1.1, -1.1, -1.1],
    ];

    #[test]
    fn rmsd_threshold_splits_mirror_images_with_same_distance_fingerprint() {
        let left = frame_from_symbols_points(1, -1.0, &CHIRAL_SYMBOLS, &CHIRAL_POINTS);
        let right = mirrored_frame(&frame_from_symbols_points(
            2,
            -0.9999,
            &CHIRAL_SYMBOLS,
            &CHIRAL_POINTS,
        ));

        let without_rmsd = cluster_frames(
            &[left.clone(), right.clone()],
            &IsostatOptions {
                geom_threshold: 0.001,
                energy_threshold_kcal: Some(10.0),
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(without_rmsd.clusters.len(), 1);

        let with_rmsd = cluster_frames(
            &[left, right],
            &IsostatOptions {
                geom_threshold: 0.001,
                energy_threshold_kcal: Some(10.0),
                rmsd_threshold_angstrom: Some(0.1),
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(with_rmsd.clusters.len(), 2);
        // Beyond twice the threshold, so no margin is reported.
        assert_eq!(with_rmsd.stats[0].rmsd_min_angstrom, None);
        assert!(
            aligned_rmsd(
                &with_rmsd.clusters[0].representative,
                &with_rmsd.clusters[1].representative
            ) > 0.2
        );
    }

    #[test]
    fn fingerprint_separates_homotops_with_identical_distances() {
        let rhombus = [
            [0.0, 0.0, 0.0],
            [2.8, 0.0, 0.0],
            [1.4, 2.42, 0.0],
            [4.2, 2.42, 0.0],
        ];
        let left = frame_from_symbols_points(1, -1.0, &["Au", "Au", "Ag", "Ag"], &rhombus);
        let right = frame_from_symbols_points(2, -1.0001, &["Au", "Ag", "Ag", "Au"], &rhombus);
        let result = cluster_frames(&[left, right], &IsostatOptions::default()).unwrap();
        assert_eq!(result.clusters.len(), 2);
    }

    #[test]
    fn fingerprint_treats_different_compositions_as_different() {
        let left = frame_from_symbols_points(1, -1.0, &["C", "H"], &[[0.0; 3], [1.0, 0.0, 0.0]]);
        let right = frame_from_symbols_points(2, -1.0, &["N", "H"], &[[0.0; 3], [1.0, 0.0, 0.0]]);
        let gap = fingerprint_diff(&distance_fingerprint(&left), &distance_fingerprint(&right));
        assert!(gap.is_infinite());
    }

    #[test]
    fn rotational_threshold_splits_same_fingerprint_window_with_different_shape() {
        let left = frame_from_symbols_points(
            1,
            -1.0,
            &["C", "H", "H"],
            &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        );
        let right = frame_from_symbols_points(
            2,
            -0.9999,
            &["C", "H", "H"],
            &[[0.0, 0.0, 0.0], [1.15, 0.0, 0.0], [0.0, 1.15, 0.0]],
        );

        let without_rot = cluster_frames(
            &[left.clone(), right.clone()],
            &IsostatOptions {
                geom_threshold: 0.5,
                energy_threshold_kcal: Some(10.0),
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(without_rot.clusters.len(), 1);

        let with_rot = cluster_frames(
            &[left, right],
            &IsostatOptions {
                geom_threshold: 0.5,
                energy_threshold_kcal: Some(10.0),
                rotational_threshold: Some(0.01),
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(with_rot.clusters.len(), 2);
        assert!(with_rot.stats[0].rot_min_relative.unwrap() > 0.01);
    }

    #[test]
    fn subrmsd_selection_also_restricts_rotational_constants() {
        let left = frame_from_symbols_points(
            1,
            -1.0,
            &["C", "H", "H"],
            &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]],
        );
        let right = frame_from_symbols_points(
            2,
            -0.99999,
            &["C", "H", "H"],
            &[[0.0, 5.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]],
        );
        let result = cluster_frames(
            &[left, right],
            &IsostatOptions {
                rotational_threshold: Some(0.01),
                subrmsd_atoms: Some(parse_atom_selection("2-3").unwrap()),
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(result.clusters.len(), 1);
    }

    fn peroxide(source_index: usize, energy: f64, dihedral_degrees: f64) -> Frame {
        let (sin, cos) = dihedral_degrees.to_radians().sin_cos();
        frame_from_symbols_points(
            source_index,
            energy,
            &["O", "O", "H", "H"],
            &[
                [0.0, 0.0, 0.0],
                [1.45, 0.0, 0.0],
                [-0.3, 0.92, 0.0],
                [1.75, 0.92 * cos, 0.92 * sin],
            ],
        )
    }

    // The nearest-cluster numbers look only at clusters within the energy
    // threshold, the ones the duplicate test compared, and give RMSD only below
    // twice the RMSD threshold.
    #[test]
    fn nearest_cluster_numbers_stay_within_the_energy_threshold() {
        let kcal = 1.0 / HARTREE_TO_KCAL_MOL;
        let frames = vec![
            peroxide(1, -1.0, 90.0),
            peroxide(2, -1.0 + 0.1 * kcal, 120.0),
            peroxide(3, -1.0 + 5.0 * kcal, 180.0),
        ];
        let run = |rmsd: f64| {
            cluster_frames(
                &frames,
                &IsostatOptions {
                    rmsd_threshold_angstrom: Some(rmsd),
                    rotational_threshold: Some(0.01),
                    ..IsostatOptions::default()
                },
            )
            .unwrap()
        };
        let gap = fingerprint_diff(
            &distance_fingerprint(&frames[0]),
            &distance_fingerprint(&frames[1]),
        );
        let rmsd = aligned_rmsd(&frames[0], &frames[1]);
        assert!(
            gap > 0.1 && rmsd > 0.02 && rmsd < 1.0,
            "gap {gap}, rmsd {rmsd}"
        );

        let wide = run(1.0);
        assert_eq!(wide.clusters.len(), 3);
        for stats in &wide.stats[..2] {
            assert_eq!(stats.struct_min_angstrom, Some(gap));
            assert_eq!(stats.rmsd_min_angstrom, Some(rmsd));
            assert!(stats.rot_min_relative.is_some());
        }
        let far = &wide.stats[2];
        assert_eq!(far.struct_min_angstrom, None);
        assert_eq!(far.rmsd_min_angstrom, None);
        assert_eq!(far.rot_min_relative, None);

        let tight = run(0.01);
        assert_eq!(tight.clusters.len(), 3);
        assert_eq!(tight.stats[0].struct_min_angstrom, Some(gap));
        assert_eq!(tight.stats[0].rmsd_min_angstrom, None);

        let comment = cluster_comment(1, &wide.clusters[2], far);
        assert!(!comment.contains("DGmin") && !comment.contains("RMSDmin"));
    }

    // The job model reads only the clusters and their weights.
    #[test]
    fn nearest_cluster_numbers_can_be_skipped() {
        let result = cluster_frames(
            &sample_frames(),
            &IsostatOptions {
                nearest_clusters: false,
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert!(result
            .stats
            .iter()
            .all(|stats| stats.struct_min_angstrom.is_none()));
    }

    #[test]
    fn hydrogen_relabelling_stays_one_cluster_under_rmsd_threshold() {
        let left = frame_from_symbols_points(
            1,
            -1.0,
            &["C", "O", "H", "H", "H", "H"],
            &[
                [0.0, 0.0, 0.0],
                [1.42, 0.0, 0.0],
                [-0.36, 1.03, 0.0],
                [-0.36, -0.51, 0.89],
                [-0.36, -0.51, -0.89],
                [1.74, 0.89, 0.2],
            ],
        );
        let mut right = left.clone();
        right.source_index = 2;
        let first_hydrogen = (right.atoms[2].x, right.atoms[2].y, right.atoms[2].z);
        let second_hydrogen = (right.atoms[3].x, right.atoms[3].y, right.atoms[3].z);
        (right.atoms[2].x, right.atoms[2].y, right.atoms[2].z) = second_hydrogen;
        (right.atoms[3].x, right.atoms[3].y, right.atoms[3].z) = first_hydrogen;
        assert!(aligned_rmsd(&left, &right) > 0.25);

        let result = cluster_frames(
            &[left, right],
            &IsostatOptions {
                rmsd_threshold_angstrom: Some(0.25),
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(result.clusters.len(), 1);
        assert_eq!(result.clusters[0].count(), 2);
    }

    #[test]
    fn mirror_degeneracy_doubles_only_chiral_conformers() {
        let gap = 0.5 / HARTREE_TO_KCAL_MOL;
        let frames = [peroxide(1, -1.0, 180.0), peroxide(2, -1.0 + gap, 110.0)];
        let result = cluster_frames(&frames, &IsostatOptions::default()).unwrap();
        assert_eq!(result.stats[0].mirror_degeneracy, 1);
        assert_eq!(result.stats[1].mirror_degeneracy, 2);

        let boltzmann = (-gap / (KB_HARTREE_PER_K * DEFAULT_TEMPERATURE_K)).exp();
        let expected = 2.0 * boltzmann / (1.0 + 2.0 * boltzmann);
        let weight = result.stats[1].boltzmann_weight.unwrap();
        assert!((weight - expected).abs() < 1e-12, "{weight} vs {expected}");
    }

    #[test]
    fn mirror_degeneracy_does_not_depend_on_finding_both_partners() {
        let gap = 0.5 / HARTREE_TO_KCAL_MOL;
        let options = IsostatOptions {
            rmsd_threshold_angstrom: Some(0.1),
            ..IsostatOptions::default()
        };
        let one_partner = [peroxide(1, -1.0, 180.0), peroxide(2, -1.0 + gap, 110.0)];
        let both_partners = [
            peroxide(1, -1.0, 180.0),
            peroxide(2, -1.0 + gap, 110.0),
            peroxide(3, -1.0 + gap, -110.0),
        ];

        let found_one = cluster_frames(&one_partner, &options).unwrap();
        let found_both = cluster_frames(&both_partners, &options).unwrap();
        assert_eq!(found_one.clusters.len(), 2);
        assert_eq!(found_both.clusters.len(), 3);
        assert_eq!(found_both.stats[1].mirror_degeneracy, 1);
        assert_eq!(found_both.stats[2].mirror_degeneracy, 1);

        let chiral_total = found_both.stats[1].boltzmann_weight.unwrap()
            + found_both.stats[2].boltzmann_weight.unwrap();
        let single = found_one.stats[1].boltzmann_weight.unwrap();
        assert!((chiral_total - single).abs() < 1e-12);
    }

    #[test]
    fn enantiopure_ensemble_keeps_plain_boltzmann_ratios() {
        let frame = |index, energy, offset: f64| {
            let mut points = CHIRAL_POINTS;
            points[1][2] += offset;
            frame_from_symbols_points(index, energy, &CHIRAL_SYMBOLS, &points)
        };
        let gap = 0.5 / HARTREE_TO_KCAL_MOL;
        let result = cluster_frames(
            &[frame(1, -1.0, 0.0), frame(2, -1.0 + gap, 0.6)],
            &IsostatOptions::default(),
        )
        .unwrap();
        assert_eq!(result.stats[0].mirror_degeneracy, 2);
        assert_eq!(result.stats[1].mirror_degeneracy, 2);

        let ratio =
            result.stats[1].boltzmann_weight.unwrap() / result.stats[0].boltzmann_weight.unwrap();
        let expected = (-gap / (KB_HARTREE_PER_K * DEFAULT_TEMPERATURE_K)).exp();
        assert!((ratio - expected).abs() < 1e-12);
    }

    #[test]
    fn mirror_degeneracy_can_be_turned_off_and_skips_atom_subsets() {
        let frames = [peroxide(1, -1.0, 110.0)];
        let off = cluster_frames(
            &frames,
            &IsostatOptions {
                mirror_degeneracy: false,
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(off.stats[0].mirror_degeneracy, 1);

        let subset = cluster_frames(
            &frames,
            &IsostatOptions {
                subrmsd_atoms: Some(parse_atom_selection("1-3").unwrap()),
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(subset.stats[0].mirror_degeneracy, 1);
    }

    #[test]
    fn cregen_mode_merges_on_rmsd_where_fast_mode_keeps_frames_apart() {
        let left = frame_from_symbols_points(
            1,
            -1.0,
            &["C", "H", "H"],
            &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        );
        let mut right = left.clone();
        right.source_index = 2;
        right.energy_hartree = Some(-0.99999);
        right.atoms[1].x = 1.12;

        let fast = cluster_frames(&[left.clone(), right.clone()], &IsostatOptions::default());
        assert_eq!(fast.unwrap().clusters.len(), 2);

        let cregen = cluster_frames(
            &[left, right],
            &IsostatOptions {
                mode: IsostatMode::Cregen,
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(cregen.clusters.len(), 1);
    }

    #[test]
    fn cregen_mode_uses_rotational_constants_only_in_the_wider_rmsd_band() {
        let left = frame_from_symbols_points(
            1,
            -1.0,
            &["C", "H", "H"],
            &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        );
        let mut right = left.clone();
        right.source_index = 2;
        right.energy_hartree = Some(-0.99999);
        right.atoms[1].x = 1.25;
        let frames = [left, right];
        let rmsd = aligned_rmsd(&frames[0], &frames[1]);

        // The RMSD sits inside the band, and these rotational limits decide.
        let tight = IsostatOptions {
            mode: IsostatMode::Cregen,
            rmsd_threshold_angstrom: Some(rmsd * 0.75),
            rotational_threshold: Some(0.01),
            ..IsostatOptions::default()
        };
        assert_eq!(cluster_frames(&frames, &tight).unwrap().clusters.len(), 2);

        let loose = IsostatOptions {
            rotational_threshold: Some(2.0),
            ..tight
        };
        assert_eq!(cluster_frames(&frames, &loose).unwrap().clusters.len(), 1);
    }

    #[test]
    fn cregen_mode_treats_mirror_images_as_duplicates() {
        let left = frame_from_symbols_points(1, -1.0, &CHIRAL_SYMBOLS, &CHIRAL_POINTS);
        let right = mirrored_frame(&frame_from_symbols_points(
            2,
            -0.999999,
            &CHIRAL_SYMBOLS,
            &CHIRAL_POINTS,
        ));
        let result = cluster_frames(
            &[left, right],
            &IsostatOptions {
                mode: IsostatMode::Cregen,
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(result.clusters.len(), 1);
        assert_eq!(result.stats[0].mirror_degeneracy, 2);
    }

    #[test]
    fn mode_defaults_follow_crest_and_the_energy_kind() {
        use IsostatMode::{Cregen, Fast};
        assert_eq!(default_energy_threshold(Fast, EnergyKind::Electronic), 0.25);
        assert_eq!(
            default_energy_threshold(Cregen, EnergyKind::Electronic),
            0.05
        );
        assert_eq!(default_energy_threshold(Cregen, EnergyKind::Free), 0.25);

        let options = IsostatOptions {
            mode: Cregen,
            ..IsostatOptions::default()
        };
        assert_eq!(options.planned_rmsd_threshold(), Some(0.125));
        assert_eq!(options.planned_rotational_threshold(), Some(0.01));
        let fast = IsostatOptions::default();
        assert_eq!(fast.planned_rmsd_threshold(), None);
    }

    #[test]
    fn rmsd_lower_bound_never_exceeds_the_real_rmsd() {
        // Deterministic pseudo-random displacements, including one large outlier
        // case where the largest-change branch of the bound is the active one.
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1u64 << 53) as f64 - 0.5
        };
        let symbols = ["C", "C", "C", "H", "H", "H", "H", "O", "N", "H", "H", "H"];
        for case in 0..400 {
            let points = (0..symbols.len())
                .map(|_| [next() * 8.0, next() * 8.0, next() * 8.0])
                .collect::<Vec<_>>();
            let scale = [0.02, 0.2, 1.0, 3.0][case % 4];
            let moved = points
                .iter()
                .map(|p| {
                    [
                        p[0] + next() * scale,
                        p[1] + next() * scale,
                        p[2] + next() * scale,
                    ]
                })
                .collect::<Vec<_>>();
            let left = frame_from_symbols_points(1, -1.0, &symbols, &points);
            let right = frame_from_symbols_points(2, -1.0, &symbols, &moved);
            let bound =
                fingerprint_gap(&distance_fingerprint(&left), &distance_fingerprint(&right))
                    .rmsd_lower_bound(symbols.len());
            let rmsd = aligned_rmsd(&left, &right);
            assert!(bound <= rmsd + 1e-9, "case {case}: {bound} > {rmsd}");
        }
    }

    #[test]
    fn energy_window_filters_high_energy_frames_before_clustering() {
        let options = IsostatOptions {
            energy_window_kcal: Some(0.5),
            ..IsostatOptions::default()
        };
        let result = cluster_frames(&sample_frames(), &options).unwrap();
        assert_eq!(result.input_count, 4);
        assert_eq!(result.selected_count, 2);
        assert_eq!(result.energy_window_filtered_count, 2);
        assert_eq!(result.clusters.len(), 1);
        assert_eq!(result.clusters[0].count(), 2);
    }

    #[test]
    fn boltzmann_threshold_filters_low_population_clusters() {
        let options = IsostatOptions {
            boltzmann_threshold: Some(0.3),
            ..IsostatOptions::default()
        };
        let result = cluster_frames(&sample_frames(), &options).unwrap();
        assert_eq!(result.population_filtered_count, 2);
        assert_eq!(result.clusters.len(), 1);
        assert!(result.stats[0].boltzmann_weight.unwrap() > 0.7);
    }

    #[test]
    fn rejects_invalid_boltzmann_threshold() {
        let options = IsostatOptions {
            boltzmann_threshold: Some(1.5),
            ..IsostatOptions::default()
        };
        let err = cluster_frames(&sample_frames(), &options).unwrap_err();
        assert!(err.to_string().contains("Boltzmann"));
    }

    #[test]
    fn rejects_non_finite_options_energies_and_coordinates() {
        let options = IsostatOptions {
            geom_threshold: f64::NAN,
            ..IsostatOptions::default()
        };
        assert!(cluster_frames(&sample_frames(), &options).is_err());

        let mut frames = sample_frames();
        frames[0].energy_hartree = Some(f64::INFINITY);
        let error = cluster_frames(&frames, &IsostatOptions::default()).unwrap_err();
        assert!(error.to_string().contains("finite energies"));

        let mut frames = sample_frames();
        frames[0].atoms[0].x = f64::NAN;
        let error = cluster_frames(&frames, &IsostatOptions::default()).unwrap_err();
        assert!(error.to_string().contains("non-finite coordinate"));
    }

    #[test]
    fn rejects_boltzmann_threshold_that_removes_every_cluster() {
        let options = IsostatOptions {
            boltzmann_threshold: Some(0.99),
            ..IsostatOptions::default()
        };
        let err = cluster_frames(&sample_frames(), &options).unwrap_err();
        assert!(err.to_string().contains("filtered out all"));
    }

    #[test]
    fn topology_filter_rejects_changed_bond_graph() {
        let frames = read_xyz(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/isomers.xyz"),
            None,
        )
        .unwrap();
        let mut bonded = frames[0].clone();
        bonded.atoms[1].z = 0.70;
        bonded.energy_hartree = Some(-1.0);
        let mut unbonded = frames[0].clone();
        unbonded.source_index = 2;
        unbonded.atoms[1].z = 2.00;
        unbonded.energy_hartree = Some(-0.9999);

        let without_topology = cluster_frames(
            &[bonded.clone(), unbonded.clone()],
            &IsostatOptions {
                geom_threshold: 10.0,
                energy_threshold_kcal: Some(10.0),
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(without_topology.clusters[0].count(), 2);

        let with_topology = cluster_frames(
            &[bonded, unbonded],
            &IsostatOptions {
                geom_threshold: 10.0,
                energy_threshold_kcal: Some(10.0),
                topology_mode: TopologyMode::Filter,
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(with_topology.selected_count, 1);
        assert_eq!(with_topology.topology_filtered_count, 1);
        assert_eq!(with_topology.clusters[0].count(), 1);
    }

    #[test]
    fn topology_filter_can_use_explicit_reference() {
        let frames = read_xyz(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/isomers.xyz"),
            None,
        )
        .unwrap();
        let mut reference = frames[0].clone();
        reference.atoms[1].z = 0.70;
        reference.energy_hartree = None;

        let mut unbonded_min = frames[0].clone();
        unbonded_min.atoms[1].z = 2.00;
        unbonded_min.energy_hartree = Some(-1.0);

        let mut bonded_higher = frames[0].clone();
        bonded_higher.source_index = 2;
        bonded_higher.atoms[1].z = 0.70;
        bonded_higher.energy_hartree = Some(-0.9999);

        let result = cluster_frames(
            &[unbonded_min, bonded_higher],
            &IsostatOptions {
                geom_threshold: 10.0,
                energy_threshold_kcal: Some(10.0),
                topology_mode: TopologyMode::Filter,
                topology_reference: Some(reference),
                topology_reference_label: Some("reference.xyz".to_string()),
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(result.selected_count, 1);
        assert_eq!(result.topology_filtered_count, 1);
        assert_eq!(result.clusters[0].representative.source_index, 2);
        assert_eq!(
            result.topology_reference_label.as_deref(),
            Some("reference.xyz")
        );
    }

    #[test]
    fn subrmsd_atoms_restrict_geometry_and_rmsd_comparison() {
        let left = frame_from_symbols_points(
            1,
            -1.0,
            &["C", "H", "H"],
            &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]],
        );
        let right = frame_from_symbols_points(
            2,
            -0.99999,
            &["C", "H", "H"],
            &[[0.0, 5.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]],
        );

        let without_subset = cluster_frames(
            &[left.clone(), right.clone()],
            &IsostatOptions {
                geom_threshold: 0.1,
                energy_threshold_kcal: Some(10.0),
                rmsd_threshold_angstrom: Some(0.1),
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(without_subset.clusters.len(), 2);

        let with_subset = cluster_frames(
            &[left, right],
            &IsostatOptions {
                geom_threshold: 0.1,
                energy_threshold_kcal: Some(10.0),
                rmsd_threshold_angstrom: Some(0.1),
                subrmsd_atoms: Some(parse_atom_selection("2-3").unwrap()),
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(with_subset.clusters.len(), 1);
        assert_eq!(with_subset.clusters[0].count(), 2);
        assert_eq!(with_subset.subrmsd_atoms, Some(vec![1, 2]));
        // One cluster has no neighbour to measure.
        assert_eq!(with_subset.stats[0].rmsd_min_angstrom, None);
    }

    #[test]
    fn parses_subrmsd_atom_ranges() {
        assert_eq!(parse_atom_selection("1-3, 5 3").unwrap(), vec![0, 1, 2, 4]);
        let err = parse_atom_selection("3-1").unwrap_err();
        assert!(err.to_string().contains("ascending"));
    }

    #[test]
    fn pca_analysis_reports_cluster_coordinates() {
        let frames = vec![
            frame_from_symbols_points(
                1,
                -1.0,
                &["C", "H", "H"],
                &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            ),
            frame_from_symbols_points(
                2,
                -0.999,
                &["C", "H", "H"],
                &[[0.0, 0.0, 0.0], [1.4, 0.0, 0.0], [0.0, 1.0, 0.0]],
            ),
            frame_from_symbols_points(
                3,
                -0.998,
                &["C", "H", "H"],
                &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.5, 0.0]],
            ),
        ];
        let result = cluster_frames(
            &frames,
            &IsostatOptions {
                geom_threshold: 0.001,
                energy_threshold_kcal: Some(0.1),
                pca: true,
                pca_components: 2,
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        let pca = result.pca.as_ref().unwrap();
        assert_eq!(pca.component_count, 2);
        assert_eq!(pca.feature_count, 3);
        assert_eq!(pca.coordinates.len(), 3);
        let explained_total: f64 = pca.explained_variance.iter().sum();
        assert!((explained_total - 1.0).abs() < 1e-8);
        let report = report_text(&result, None, None);
        assert!(report.contains("[pca]"));
        assert!(report.contains("feature: sorted_distance_fingerprint"));
        assert!(report.contains("  pc1:"));
    }

    #[test]
    fn pca_exclusion_accepts_single_atom() {
        assert_eq!(parse_atom_exclusion("1").unwrap(), vec![0]);
    }

    #[test]
    fn boltzmann_weights_are_normalized() {
        let result = cluster_frames(&sample_frames(), &IsostatOptions::default()).unwrap();
        let total: f64 = result
            .stats
            .iter()
            .filter_map(|stats| stats.boltzmann_weight)
            .sum();
        assert!((total - 1.0).abs() < 1e-12);
    }

    #[test]
    fn report_includes_counts_and_cluster_members() {
        let result = cluster_frames(&sample_frames(), &IsostatOptions::default()).unwrap();
        let report = report_text(
            &result,
            Some(Path::new("isomers.xyz")),
            Some(Path::new("cluster.xyz")),
        );
        assert!(report.contains("# SayukiClus Isostat Report"));
        assert!(report.contains("input_frames: 4"));
        assert!(report.contains("clusters: 3"));
        assert!(report.contains("member_frames: 1,2"));
        assert!(report.contains("boltzmann_weight:"));
    }

    #[test]
    fn summary_names_kept_structures_with_imaginary_frequencies() {
        let frames = vec![thermo_frame(1, -1.0, 0), thermo_frame(2, -0.9, 2)];
        let options = IsostatOptions {
            energy_threshold_kcal: Some(0.01),
            ..IsostatOptions::default()
        };
        let summary = summary_table(&cluster_frames(&frames, &options).unwrap());
        assert!(
            summary.contains("Warning: ranked structure(s) 2 have imaginary frequencies"),
            "{summary}"
        );

        let clean = vec![thermo_frame(1, -1.0, 0)];
        let summary = summary_table(&cluster_frames(&clean, &options).unwrap());
        assert!(!summary.contains("Warning"), "{summary}");
    }

    #[test]
    fn report_includes_energy_and_thermo_provenance() {
        let frames = vec![thermo_frame(1, -1.0, 0), thermo_frame(2, -0.999, 1)];
        let options = IsostatOptions {
            energy_keys: Some(vec!["G".to_string()]),
            geom_threshold: 10.0,
            energy_threshold_kcal: Some(1000.0),
            ..IsostatOptions::default()
        };
        let result = cluster_frames(&frames, &options).unwrap();
        assert_eq!(result.provenance.energy_keys, vec!["G"]);
        assert_eq!(result.provenance.observed_energy_keys, vec!["G"]);
        let report = report_text(
            &result,
            Some(Path::new("free-energy.xyz")),
            Some(Path::new("cluster.xyz")),
        );
        assert!(report.contains("[provenance]"));
        assert!(report.contains("energy_keys: G"));
        assert!(report.contains("observed_energy_keys: G"));
        assert!(report.contains("thermo_source: sayukiclus-thermo"));
        assert!(report.contains("thermo_engine: orca"));
        assert!(report.contains("thermo_model: rrho"));
        assert!(report.contains("thermo_temperature_k: 298.15"));
        assert!(report.contains("thermo_pressure_atm: 1.0"));
        assert!(report.contains("standard_state: gas"));
        assert!(report.contains("imag_freqs_max: 1"));
        assert!(report.contains("imag_freqs_positive_frames: 1"));
    }

    #[test]
    fn energy_window_is_measured_from_frames_that_pass_topology() {
        let frames = read_xyz(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/isomers.xyz"),
            None,
        )
        .unwrap();
        let mut reference = frames[0].clone();
        reference.atoms[1].z = 0.70;
        reference.energy_hartree = None;

        let mut rearranged = frames[0].clone();
        rearranged.atoms[1].z = 2.00;
        rearranged.energy_hartree = Some(-1.1);

        let mut intact = frames[0].clone();
        intact.source_index = 2;
        intact.atoms[1].z = 0.70;
        intact.energy_hartree = Some(-1.0);

        let result = cluster_frames(
            &[rearranged, intact],
            &IsostatOptions {
                energy_window_kcal: Some(6.0),
                topology_mode: TopologyMode::Filter,
                topology_reference: Some(reference),
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(result.topology_filtered_count, 1);
        assert_eq!(result.energy_window_filtered_count, 0);
        assert_eq!(result.clusters[0].representative.source_index, 2);
    }

    #[test]
    fn default_topology_reference_ignores_a_rearranged_energy_minimum() {
        let frames = read_xyz(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/isomers.xyz"),
            None,
        )
        .unwrap();
        let mut rearranged = frames[0].clone();
        rearranged.source_index = 1;
        rearranged.atoms[1].z = 2.00;
        rearranged.energy_hartree = Some(-1.1);

        let intact = (2..5)
            .map(|source_index| {
                let mut frame = frames[0].clone();
                frame.source_index = source_index;
                frame.atoms[1].z = 0.70;
                frame.energy_hartree = Some(-1.0 + source_index as f64 * 0.001);
                frame
            })
            .collect::<Vec<_>>();

        let mut input = vec![rearranged];
        input.extend(intact);
        let result = cluster_frames(
            &input,
            &IsostatOptions {
                topology_mode: TopologyMode::Filter,
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(result.topology_filtered_count, 1);
        assert_eq!(result.selected_count, 3);
        assert_eq!(
            result.topology_reference_label.as_deref(),
            Some("most common bond graph (3 of 4 frames)")
        );
        assert_eq!(result.clusters[0].representative.source_index, 2);
    }

    #[test]
    fn filtering_out_every_frame_is_an_error_not_an_empty_result() {
        let frames = sample_frames();
        let mut reference = frames[0].clone();
        reference.atoms.pop();
        let error = cluster_frames(
            &frames,
            &IsostatOptions {
                topology_mode: TopologyMode::Filter,
                topology_reference: Some(reference),
                ..IsostatOptions::default()
            },
        )
        .unwrap_err();
        assert!(error.to_string().contains("filtered out"));
    }

    fn separated_frames(relative_kcal: &[f64]) -> Vec<Frame> {
        relative_kcal
            .iter()
            .enumerate()
            .map(|(index, relative)| {
                let stretch = 1.0 + index as f64;
                frame_from_points(
                    index + 1,
                    -1.0 + relative / HARTREE_TO_KCAL_MOL,
                    &[[0.0, 0.0, 0.0], [stretch, 0.0, 0.0], [0.0, 2.0, 0.0]],
                )
            })
            .collect()
    }

    #[test]
    fn top_reports_true_population_rather_than_renormalising() {
        let frames = separated_frames(&[0.0, 0.5, 1.0, 1.5]);
        let everything = cluster_frames(&frames, &IsostatOptions::default()).unwrap();
        let truncated = cluster_frames(
            &frames,
            &IsostatOptions {
                top: Some(1),
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(truncated.clusters.len(), 1);
        assert_eq!(
            truncated.stats[0].boltzmann_weight,
            everything.stats[0].boltzmann_weight
        );
        assert!(truncated.retained_population < 1.0);
    }

    #[test]
    fn population_cut_and_top_agree_on_the_weights_they_report() {
        let frames = separated_frames(&[0.0, 0.5, 1.0, 1.5]);
        let by_threshold = cluster_frames(
            &frames,
            &IsostatOptions {
                boltzmann_threshold: Some(0.2),
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        let by_top = cluster_frames(
            &frames,
            &IsostatOptions {
                top: Some(by_threshold.clusters.len()),
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        for (left, right) in by_threshold.stats.iter().zip(by_top.stats.iter()) {
            assert_eq!(left.boltzmann_weight, right.boltzmann_weight);
        }
    }

    #[test]
    fn cumulative_population_keeps_the_cluster_that_crosses_the_target() {
        let frames = separated_frames(&[0.0, 0.5, 1.0, 1.5]);
        let result = cluster_frames(
            &frames,
            &IsostatOptions {
                cumulative_population: Some(0.8),
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(result.clusters.len(), 2);
        assert_eq!(result.population_filtered_count, 2);
        assert!(result.retained_population >= 0.8);

        let previous = result.stats[0].boltzmann_weight.unwrap();
        assert!(previous < 0.8);
    }

    #[test]
    fn cumulative_population_survives_where_a_weight_cutoff_removes_everything() {
        let flat = vec![0.0; 30];
        let frames = separated_frames(&flat);
        let cutoff = cluster_frames(
            &frames,
            &IsostatOptions {
                boltzmann_threshold: Some(0.05),
                ..IsostatOptions::default()
            },
        );
        assert!(cutoff.unwrap_err().to_string().contains("filtered out all"));

        let cumulative = cluster_frames(
            &frames,
            &IsostatOptions {
                cumulative_population: Some(0.85),
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(cumulative.clusters.len(), 26);
    }

    #[test]
    fn rejects_cumulative_population_outside_the_unit_interval() {
        for value in [0.0, 1.5, f64::NAN] {
            let options = IsostatOptions {
                cumulative_population: Some(value),
                ..IsostatOptions::default()
            };
            assert!(cluster_frames(&sample_frames(), &options).is_err());
        }
    }

    fn labelled_frame(index: usize, energy: f64, key: &str, stretch: f64) -> Frame {
        let mut frame = frame_from_points(
            index,
            energy,
            &[[0.0, 0.0, 0.0], [stretch, 0.0, 0.0], [0.0, 2.0, 0.0]],
        );
        frame.energy_key = Some(key.to_string());
        frame
    }

    #[test]
    fn mixing_free_and_electronic_energies_is_an_error() {
        let frames = [
            labelled_frame(1, -99.9, "G", 1.0),
            labelled_frame(2, -100.0, "E", 2.0),
        ];
        let error = cluster_frames(&frames, &IsostatOptions::default()).unwrap_err();
        assert!(error.to_string().contains("energy kinds"));
        assert!(error.to_string().contains("--energy-key"));

        let same_kind = [
            labelled_frame(1, -99.9, "E", 1.0),
            labelled_frame(2, -100.0, "Energy", 2.0),
        ];
        assert!(cluster_frames(&same_kind, &IsostatOptions::default()).is_ok());
    }

    #[test]
    fn free_energies_set_the_boltzmann_temperature() {
        let mut frames = [
            labelled_frame(1, -1.0, "G", 1.0),
            labelled_frame(2, -0.999, "G", 2.0),
        ];
        for frame in &mut frames {
            frame.metadata.insert("T".to_string(), "373.15".to_string());
        }
        let adopted = cluster_frames(&frames, &IsostatOptions::default()).unwrap();
        assert_eq!(adopted.temperature, 373.15);

        let conflicting = IsostatOptions {
            temperature: Some(298.15),
            ..IsostatOptions::default()
        };
        let error = cluster_frames(&frames, &conflicting).unwrap_err();
        assert!(error.to_string().contains("same temperature"));

        frames[1]
            .metadata
            .insert("T".to_string(), "298.15".to_string());
        let error = cluster_frames(&frames, &IsostatOptions::default()).unwrap_err();
        assert!(error.to_string().contains("different temperatures"));
    }

    #[test]
    fn electronic_energies_keep_the_requested_temperature() {
        let result = cluster_frames(
            &sample_frames(),
            &IsostatOptions {
                temperature: Some(350.0),
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(result.temperature, 350.0);
    }

    // Issue #41: cluster.xyz read back gives the populations of its input,
    // because the free energies keep the temperature they were computed at.
    #[test]
    fn cluster_xyz_read_back_keeps_the_free_energy_temperature() {
        let keys = ["G".to_string()];
        let frames = crate::xyz::parse_xyz(
            "2\nG=0 T=500\nH 0 0 0\nH 0 0 0.74\n2\nG=0.001097533253 T=500\nH 0 0 0\nH 0 0 0.95\n",
            "in.xyz",
            Some(&keys),
        )
        .unwrap();
        let options = IsostatOptions {
            energy_threshold_kcal: Some(0.001),
            ..IsostatOptions::default()
        };
        let first = cluster_frames(&frames, &options).unwrap();
        let text = cluster_xyz_text(&first).unwrap();
        let again = crate::xyz::parse_xyz(&text, "first.xyz", Some(&keys)).unwrap();
        let second = cluster_frames(&again, &options).unwrap();
        for (a, b) in first.stats.iter().zip(&second.stats) {
            let (a, b) = (a.boltzmann_weight.unwrap(), b.boltzmann_weight.unwrap());
            assert!((a - b).abs() < 1e-9, "{a} {b}");
        }
        assert!((first.stats[0].boltzmann_weight.unwrap() - 2.0 / 3.0).abs() < 1e-6);
    }

    // Issue #45: conformers share a formula; H2 and H2O make no population.
    #[test]
    fn frames_of_different_molecules_are_refused() {
        let frames = crate::xyz::parse_xyz(
            "2\nG=0 T=298.15\nH 0 0 0\nH 0 0 0.74\n3\nG=0 T=298.15\nO 0 0 0\nH 0.76 0.59 0\nH -0.76 0.59 0\n",
            "mixed.xyz",
            Some(&["G".to_string()]),
        )
        .unwrap();
        let error = cluster_frames(&frames, &IsostatOptions::default())
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("frame 1 is H2 and frame 2 is H2O"),
            "{error}"
        );
        assert_eq!(
            crate::xyz::formula(
                &crate::xyz::parse_xyz(
                    "5\n\nH 0 0 0\ncl 0 0 1\nC 0 0 2\nO 0 0 3\nH 0 0 4\n",
                    "x.xyz",
                    None
                )
                .unwrap()[0]
                    .atoms
            ),
            "CH2ClO"
        );
    }

    // Issue #44: 1 atm and 1 M are two references, and a gap between them is
    // not a gap between conformers.
    #[test]
    fn free_energies_of_different_standard_states_are_refused() {
        let keys = ["G".to_string()];
        let read = |second: &str| {
            let text = format!(
                "2\nG=0 T=298.15 standard_state=gas standard_pressure_atm=1.0\nH 0 0 0\nH 0 0 0.74\n2\nG=0.003018804534 T=298.15 {second}\nH 0 0 0\nH 0 0 0.74\n"
            );
            crate::xyz::parse_xyz(&text, "std.xyz", Some(&keys)).unwrap()
        };
        let error = cluster_frames(
            &read("standard_state=molar standard_concentration_m=1.0"),
            &IsostatOptions::default(),
        )
        .unwrap_err()
        .to_string();
        assert!(
            error.contains("frame 1: gas at 1 atm, frame 2: 1 M"),
            "{error}"
        );
        let error = cluster_frames(
            &read("standard_state=gas standard_pressure_atm=0.986923"),
            &IsostatOptions::default(),
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("different standard states"), "{error}");
        assert!(cluster_frames(
            &read("standard_state=gas standard_pressure_atm=1.0"),
            &IsostatOptions::default()
        )
        .is_ok());

        // The output keeps the standard state for the next reader.
        let result = cluster_frames(&read(""), &IsostatOptions::default()).unwrap();
        let comment = cluster_comment(1, &result.clusters[0], &result.stats[0]);
        let parsed = crate::xyz::parse_comment(&comment, Some(&keys)).unwrap();
        assert_eq!(
            parsed.metadata.get("standard_state").map(String::as_str),
            Some("gas")
        );
    }

    // Issue #42: the calculation a representative came from stays named, so
    // `thermo` finds its log; its place in this input gets its own key.
    #[test]
    fn cluster_comment_keeps_the_run_and_source_frame() {
        let mut frames = crate::xyz::parse_xyz(
            "2\nE=-76.0\nH 0 0 0\nH 0 0 0.74\n2\nE=-75.0 run_frame=2 source_frame=12\nH 0 0 0\nH 0 0 0.95\n",
            "in.xyz",
            None,
        )
        .unwrap();
        let second = frames.remove(1);
        let result = cluster_frames(&[second], &IsostatOptions::default()).unwrap();
        let comment = cluster_comment(1, &result.clusters[0], &result.stats[0]);
        let parsed = crate::xyz::parse_comment(&comment, None).unwrap();
        assert_eq!(
            parsed.metadata.get("source_frame").map(String::as_str),
            Some("12")
        );
        assert_eq!(
            parsed.metadata.get("run_frame").map(String::as_str),
            Some("2")
        );
        assert_eq!(
            parsed.metadata.get("input_frame").map(String::as_str),
            Some("2")
        );

        let result = cluster_frames(&frames, &IsostatOptions::default()).unwrap();
        let comment = cluster_comment(1, &result.clusters[0], &result.stats[0]);
        let parsed = crate::xyz::parse_comment(&comment, None).unwrap();
        assert_eq!(
            parsed.metadata.get("source_frame").map(String::as_str),
            Some("1")
        );
        assert!(!parsed.metadata.contains_key("run_frame"));
    }

    #[test]
    fn cluster_comment_keeps_the_free_energy_label_for_downstream_reads() {
        let mut frame = labelled_frame(1, -1.5, "G", 1.0);
        frame.comment = String::new();
        let result = cluster_frames(&[frame], &IsostatOptions::default()).unwrap();
        let comment = cluster_comment(1, &result.clusters[0], &result.stats[0]);
        assert!(comment.starts_with("G = "));

        let key = vec!["G".to_string()];
        let parsed = crate::xyz::parse_comment(&comment, Some(&key)).unwrap();
        assert_eq!(parsed.energy_hartree, Some(-1.5));
    }

    #[test]
    fn dihedral_groups_use_every_rotor_not_only_the_reported_components() {
        // Three independent rotors with two states each. Two components cannot
        // hold eight states, so grouping in the reported space would merge them.
        let spec = "1-2-3-4,5-6-7-8,9-10-11-12";
        let rotor = |base_x: f64, degrees: f64| {
            let (sin, cos) = degrees.to_radians().sin_cos();
            [
                [base_x, 1.0, 0.0],
                [base_x, 0.0, 0.0],
                [base_x + 1.5, 0.0, 0.0],
                [base_x + 1.5, cos, sin],
            ]
        };
        let mut frames = Vec::new();
        let mut truth = Vec::new();
        for state in 0..8usize {
            for jitter in [-4.0, 4.0] {
                let angle =
                    |bit: usize| (if state >> bit & 1 == 1 { 70.0 } else { -70.0 }) + jitter;
                let mut points = Vec::new();
                points.extend(rotor(0.0, angle(0)));
                points.extend(rotor(5.0, angle(1)));
                points.extend(rotor(10.0, angle(2)));
                frames.push(frame_from_points(
                    frames.len() + 1,
                    -1.0 + frames.len() as f64 * 1e-3,
                    &points,
                ));
                truth.push(state);
            }
        }

        let result = cluster_frames(
            &frames,
            &IsostatOptions {
                geom_threshold: 1e-9,
                dihedral_pca: Some(parse_dihedral_selection(spec).unwrap()),
                dihedral_kmeans: Some(8),
                pca_components: 2,
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        let analysis = result.dihedral_pca.unwrap();
        assert_eq!(analysis.component_count, 2);
        assert_eq!(analysis.coordinates.len(), frames.len());

        let labels = result
            .clusters
            .iter()
            .zip(analysis.coordinates.iter())
            .map(|(cluster, coordinate)| {
                (
                    truth[cluster.representative.source_index - 1],
                    coordinate.kmeans_cluster.unwrap(),
                )
            })
            .collect::<BTreeSet<_>>();
        assert_eq!(labels.len(), 8, "{labels:?}");
    }

    #[test]
    fn free_energy_metadata_is_validated_independently_of_frame_order() {
        let frame = |fields: &str| {
            crate::xyz::parse_xyz(
                &format!("2\nG=-1 standard_state=gas {fields}\nH 0 0 0\nH 0 0 0.74\n"),
                "h2.xyz",
                None,
            )
            .unwrap()
            .remove(0)
        };
        for t in ["0", "-1", "NaN", "bad"] {
            let frames = [frame(&format!("T={t}"))];
            assert!(boltzmann_temperature(&frames, None, EnergyKind::Free).is_err());
        }
        for (a, b) in [(1, 2), (2, 1)] {
            let frames = [
                frame(""),
                frame(&format!("standard_pressure_atm={a}")),
                frame(&format!("standard_pressure_atm={b}")),
            ];
            assert!(same_standard_state(&frames, EnergyKind::Free).is_err());
        }
    }
}
