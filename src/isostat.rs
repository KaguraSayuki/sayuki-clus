use crate::xyz::{
    parse_float, read_xyz, validate_finite_coordinates, write_xyz, Frame, DEFAULT_ENERGY_KEYS,
};
use crate::{Result, SayukiError};
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

pub const HARTREE_TO_KCAL_MOL: f64 = 627.5094740631;
pub const KB_HARTREE_PER_K: f64 = 3.166811563e-6;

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
    pub fingerprint: Vec<f64>,
    pub rotational_constants: [f64; 3],
    pub members: Vec<Frame>,
}

impl Cluster {
    pub fn new(representative: Frame, fingerprint: Vec<f64>) -> Self {
        let rotational_constants = rotational_constants(&representative);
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
    pub struct_min_angstrom: f64,
    pub rmsd_min_angstrom: Option<f64>,
    pub rot_min_relative: Option<f64>,
    pub boltzmann_weight: Option<f64>,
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
    pub temperature: f64,
    pub topology_mode: TopologyMode,
    pub topology_scale: f64,
    pub topology_reference_label: Option<String>,
    pub subrmsd_atoms: Option<Vec<usize>>,
    pub pca: Option<PcaAnalysis>,
    pub dihedral_pca: Option<DihedralPcaAnalysis>,
    pub provenance: IsostatProvenance,
}

#[derive(Clone, Debug)]
pub struct IsostatOptions {
    pub mode: IsostatMode,
    pub geom_threshold: f64,
    pub energy_threshold_kcal: f64,
    pub energy_window_kcal: Option<f64>,
    pub rmsd_threshold_angstrom: Option<f64>,
    pub rotational_threshold: Option<f64>,
    pub boltzmann_threshold: Option<f64>,
    pub temperature: f64,
    pub top: Option<usize>,
    pub energy_keys: Option<Vec<String>>,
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
}

impl Default for IsostatOptions {
    fn default() -> Self {
        Self {
            mode: IsostatMode::Fast,
            geom_threshold: 0.1,
            energy_threshold_kcal: 0.25,
            energy_window_kcal: None,
            rmsd_threshold_angstrom: None,
            rotational_threshold: None,
            boltzmann_threshold: None,
            temperature: 298.15,
            top: None,
            energy_keys: None,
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
        }
    }
}

fn resolve_topology_reference(options: &IsostatOptions) -> Result<IsostatOptions> {
    let mut resolved = options.clone();
    if resolved.topology_mode == TopologyMode::Off {
        return Ok(resolved);
    }
    if resolved.topology_reference.is_none() {
        if let Some(path) = &resolved.topology_reference_path {
            let mut frames = read_xyz(path, None)?;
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

pub fn distance_fingerprint(frame: &Frame) -> Vec<f64> {
    let atoms = &frame.atoms;
    let mut values =
        Vec::with_capacity(atoms.len().saturating_mul(atoms.len().saturating_sub(1)) / 2);
    for i in 0..atoms.len() {
        for j in (i + 1)..atoms.len() {
            let dx = atoms[i].x - atoms[j].x;
            let dy = atoms[i].y - atoms[j].y;
            let dz = atoms[i].z - atoms[j].z;
            values.push((dx * dx + dy * dy + dz * dz).sqrt());
        }
    }
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    values
}

fn distance_fingerprint_for_atoms(frame: &Frame, indices: &[usize]) -> Vec<f64> {
    let mut values = Vec::with_capacity(
        indices
            .len()
            .saturating_mul(indices.len().saturating_sub(1))
            / 2,
    );
    for (offset, &i) in indices.iter().enumerate() {
        for &j in indices.iter().skip(offset + 1) {
            let dx = frame.atoms[i].x - frame.atoms[j].x;
            let dy = frame.atoms[i].y - frame.atoms[j].y;
            let dz = frame.atoms[i].z - frame.atoms[j].z;
            values.push((dx * dx + dy * dy + dz * dz).sqrt());
        }
    }
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    values
}

fn comparison_fingerprint(frame: &Frame, subrmsd_atoms: Option<&[usize]>) -> Vec<f64> {
    subrmsd_atoms
        .map(|indices| distance_fingerprint_for_atoms(frame, indices))
        .unwrap_or_else(|| distance_fingerprint(frame))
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

pub fn fingerprint_diff(left: &[f64], right: &[f64]) -> f64 {
    if left.len() != right.len() {
        return f64::INFINITY;
    }
    left.iter()
        .zip(right.iter())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f64::max)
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

fn centroid(points: &[[f64; 3]]) -> [f64; 3] {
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

fn centered_points(frame: &Frame) -> Vec<[f64; 3]> {
    let points = frame
        .atoms
        .iter()
        .map(|atom| [atom.x, atom.y, atom.z])
        .collect::<Vec<_>>();
    let center = centroid(&points);
    points
        .into_iter()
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

fn largest_symmetric_eigenvalue_4(mut matrix: [[f64; 4]; 4]) -> f64 {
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
    }

    (0..4)
        .map(|idx| matrix[idx][idx])
        .fold(f64::NEG_INFINITY, f64::max)
}

pub fn aligned_rmsd(left: &Frame, right: &Frame) -> f64 {
    if !same_ordered_elements(left, right) {
        return f64::INFINITY;
    }
    if left.atoms.is_empty() {
        return 0.0;
    }

    let left_points = centered_points(left);
    let right_points = centered_points(right);
    let mut covariance = [[0.0; 3]; 3];
    let mut norm_sum = 0.0;
    for (a, b) in left_points.iter().zip(right_points.iter()) {
        norm_sum += a[0] * a[0] + a[1] * a[1] + a[2] * a[2];
        norm_sum += b[0] * b[0] + b[1] * b[1] + b[2] * b[2];
        for i in 0..3 {
            for (j, value) in b.iter().enumerate().take(3) {
                covariance[i][j] += a[i] * *value;
            }
        }
    }

    let sxx = covariance[0][0];
    let sxy = covariance[0][1];
    let sxz = covariance[0][2];
    let syx = covariance[1][0];
    let syy = covariance[1][1];
    let syz = covariance[1][2];
    let szx = covariance[2][0];
    let szy = covariance[2][1];
    let szz = covariance[2][2];
    let key_matrix = [
        [sxx + syy + szz, syz - szy, szx - sxz, sxy - syx],
        [syz - szy, sxx - syy - szz, sxy + syx, szx + sxz],
        [szx - sxz, sxy + syx, -sxx + syy - szz, syz + szy],
        [sxy - syx, szx + sxz, syz + szy, -sxx - syy + szz],
    ];
    let lambda = largest_symmetric_eigenvalue_4(key_matrix);
    let mean_square = (norm_sum - 2.0 * lambda).max(0.0) / left.atoms.len() as f64;
    mean_square.sqrt()
}

fn aligned_rmsd_for_atoms(left: &Frame, right: &Frame, indices: &[usize]) -> f64 {
    let mut left_subset = left.clone();
    let mut right_subset = right.clone();
    left_subset.atoms = indices
        .iter()
        .map(|&index| left.atoms[index].clone())
        .collect();
    right_subset.atoms = indices
        .iter()
        .map(|&index| right.atoms[index].clone())
        .collect();
    aligned_rmsd(&left_subset, &right_subset)
}

fn comparison_rmsd(left: &Frame, right: &Frame, subrmsd_atoms: Option<&[usize]>) -> f64 {
    subrmsd_atoms
        .map(|indices| aligned_rmsd_for_atoms(left, right, indices))
        .unwrap_or_else(|| aligned_rmsd(left, right))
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
        features.push(distance_fingerprint_for_atoms(
            &cluster.representative,
            &current_indices,
        ));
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

    let mut kmeans_iterations = 0usize;
    if let Some(k) = kmeans_k {
        let points = coordinates
            .iter()
            .map(|coordinate| coordinate.values.clone())
            .collect::<Vec<_>>();
        let (labels, iterations) = kmeans_labels(&points, k)?;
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

fn require_energies(frames: &[Frame]) -> Result<()> {
    let missing = frames
        .iter()
        .filter(|frame| frame.energy_hartree.is_none())
        .map(|frame| frame.source_index.to_string())
        .take(8)
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        return Err(SayukiError::new(format!(
            "isostat requires energies in all frames; missing frame(s): {}",
            missing.join(", ")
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

#[derive(Clone, Debug, PartialEq, Eq)]
struct TopologySignature {
    symbols: Vec<String>,
    bonds: Vec<(usize, usize)>,
}

fn normalized_symbol(symbol: &str) -> String {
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

fn covalent_radius(symbol: &str) -> f64 {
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

pub fn cluster_frames(frames: &[Frame], options: &IsostatOptions) -> Result<IsostatResult> {
    if !options.geom_threshold.is_finite() || options.geom_threshold <= 0.0 {
        return Err(SayukiError::new("geometry threshold must be positive"));
    }
    if !options.energy_threshold_kcal.is_finite() || options.energy_threshold_kcal <= 0.0 {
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
    if !options.temperature.is_finite() || options.temperature <= 0.0 {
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

    require_energies(frames)?;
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

    let min_energy = ordered
        .first()
        .and_then(|frame| frame.energy_hartree)
        .unwrap_or(f64::INFINITY);
    let (reference_topology, topology_reference_label) = match options.topology_mode {
        TopologyMode::Off => (None, None),
        TopologyMode::Filter => {
            if let Some(reference) = &options.topology_reference {
                (
                    Some(topology_signature(reference, options.topology_scale)),
                    options.topology_reference_label.clone(),
                )
            } else {
                (
                    ordered
                        .first()
                        .map(|frame| topology_signature(frame, options.topology_scale)),
                    Some("minimum-energy input frame".to_string()),
                )
            }
        }
    };
    let mut selected = Vec::with_capacity(ordered.len());
    let mut energy_window_filtered_count = 0usize;
    let mut topology_filtered_count = 0usize;
    for frame in ordered {
        if let Some(window) = options.energy_window_kcal {
            let delta_e = (frame.energy_hartree.unwrap() - min_energy) * HARTREE_TO_KCAL_MOL;
            if delta_e > window {
                energy_window_filtered_count += 1;
                continue;
            }
        }
        if let Some(reference) = &reference_topology {
            let current = topology_signature(&frame, options.topology_scale);
            if current != *reference {
                topology_filtered_count += 1;
                continue;
            }
        }
        selected.push(frame);
    }

    let mut clusters: Vec<Cluster> = Vec::new();
    for frame in selected {
        let fp = comparison_fingerprint(&frame, subrmsd_atoms.as_deref());
        let rot = options
            .rotational_threshold
            .map(|_| rotational_constants(&frame));
        let mut matched = None;

        for (idx, cluster) in clusters.iter().enumerate() {
            let delta_e = (frame.energy_hartree.unwrap()
                - cluster.representative.energy_hartree.unwrap())
            .abs()
                * HARTREE_TO_KCAL_MOL;
            if delta_e >= options.energy_threshold_kcal {
                continue;
            }
            let delta_g = fingerprint_diff(&fp, &cluster.fingerprint);
            if delta_g >= options.geom_threshold {
                continue;
            }
            if let Some(threshold) = options.rmsd_threshold_angstrom {
                let rmsd =
                    comparison_rmsd(&frame, &cluster.representative, subrmsd_atoms.as_deref());
                if rmsd >= threshold {
                    continue;
                }
            }
            if let Some(threshold) = options.rotational_threshold {
                let delta_rot = rotational_constants_diff_values(
                    rot.as_ref().expect("rotational constants computed"),
                    &cluster.rotational_constants,
                );
                if delta_rot >= threshold {
                    continue;
                }
            }
            matched = Some(idx);
            break;
        }

        if let Some(idx) = matched {
            clusters[idx].members.push(frame);
        } else {
            clusters.push(Cluster::new(frame, fp));
        }
    }

    let (stats, population_filtered_count) = if options.boltzmann_threshold.is_some() {
        let mut stats = compute_stats(
            &clusters,
            options.temperature,
            options.rmsd_threshold_angstrom.is_some(),
            options.rotational_threshold.is_some(),
            subrmsd_atoms.as_deref(),
        );
        let filtered =
            filter_by_boltzmann_threshold(&mut clusters, &mut stats, options.boltzmann_threshold);
        if clusters.is_empty() && filtered > 0 {
            return Err(SayukiError::new(
                "Boltzmann threshold filtered out all clusters",
            ));
        }
        if let Some(top) = options.top {
            clusters.truncate(top);
            stats.truncate(top);
        }
        refresh_pairwise_stats(
            &clusters,
            &mut stats,
            options.rmsd_threshold_angstrom.is_some(),
            options.rotational_threshold.is_some(),
            subrmsd_atoms.as_deref(),
        );
        (stats, filtered)
    } else {
        if let Some(top) = options.top {
            clusters.truncate(top);
        }
        (
            compute_stats(
                &clusters,
                options.temperature,
                options.rmsd_threshold_angstrom.is_some(),
                options.rotational_threshold.is_some(),
                subrmsd_atoms.as_deref(),
            ),
            0,
        )
    };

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
        energy_threshold_kcal: options.energy_threshold_kcal,
        energy_window_kcal: options.energy_window_kcal,
        rmsd_threshold_angstrom: options.rmsd_threshold_angstrom,
        rotational_threshold: options.rotational_threshold,
        boltzmann_threshold: options.boltzmann_threshold,
        temperature: options.temperature,
        topology_mode: options.topology_mode,
        topology_scale: options.topology_scale,
        topology_reference_label,
        subrmsd_atoms,
        pca,
        dihedral_pca,
        provenance,
    })
}

pub fn compute_stats(
    clusters: &[Cluster],
    temperature: f64,
    include_rmsd: bool,
    include_rot: bool,
    subrmsd_atoms: Option<&[usize]>,
) -> Vec<ClusterStats> {
    if clusters.is_empty() {
        return Vec::new();
    }
    let min_energy = clusters
        .iter()
        .filter_map(|cluster| cluster.representative.energy_hartree)
        .fold(f64::INFINITY, f64::min);

    let mut weights = Vec::with_capacity(clusters.len());
    let mut partition = 0.0;
    for cluster in clusters {
        let delta_e = cluster.representative.energy_hartree.unwrap() - min_energy;
        let weight = (-delta_e / (KB_HARTREE_PER_K * temperature)).exp();
        partition += weight;
        weights.push(weight);
    }

    let mut stats = Vec::with_capacity(clusters.len());
    for (idx, cluster) in clusters.iter().enumerate() {
        let (struct_min_angstrom, rmsd_min_angstrom, rot_min_relative) =
            pairwise_minima(clusters, idx, include_rmsd, include_rot, subrmsd_atoms);
        let energy = cluster.representative.energy_hartree.unwrap();
        stats.push(ClusterStats {
            delta_e_kcal: (energy - min_energy) * HARTREE_TO_KCAL_MOL,
            struct_min_angstrom,
            rmsd_min_angstrom,
            rot_min_relative,
            boltzmann_weight: if partition > 0.0 {
                Some(weights[idx] / partition)
            } else {
                None
            },
        });
    }
    stats
}

fn pairwise_minima(
    clusters: &[Cluster],
    idx: usize,
    include_rmsd: bool,
    include_rot: bool,
    subrmsd_atoms: Option<&[usize]>,
) -> (f64, Option<f64>, Option<f64>) {
    if clusters.len() <= 1 {
        return (0.0, include_rmsd.then_some(0.0), include_rot.then_some(0.0));
    }

    let cluster = &clusters[idx];
    let mut best = f64::INFINITY;
    let mut best_rmsd = f64::INFINITY;
    let mut best_rot = f64::INFINITY;
    for (other_idx, other) in clusters.iter().enumerate() {
        if idx == other_idx {
            continue;
        }
        best = best.min(fingerprint_diff(&cluster.fingerprint, &other.fingerprint));
        if include_rmsd {
            best_rmsd = best_rmsd.min(comparison_rmsd(
                &cluster.representative,
                &other.representative,
                subrmsd_atoms,
            ));
        }
        if include_rot {
            best_rot = best_rot.min(rotational_constants_diff_values(
                &cluster.rotational_constants,
                &other.rotational_constants,
            ));
        }
    }

    let struct_min = if best.is_infinite() { 0.0 } else { best };
    let rmsd_min = if include_rmsd {
        best_rmsd.is_finite().then_some(best_rmsd)
    } else {
        None
    };
    let rot_min = if include_rot {
        best_rot.is_finite().then_some(best_rot)
    } else {
        None
    };
    (struct_min, rmsd_min, rot_min)
}

fn refresh_pairwise_stats(
    clusters: &[Cluster],
    stats: &mut [ClusterStats],
    include_rmsd: bool,
    include_rot: bool,
    subrmsd_atoms: Option<&[usize]>,
) {
    for (idx, stat) in stats[..clusters.len()].iter_mut().enumerate() {
        let (struct_min_angstrom, rmsd_min_angstrom, rot_min_relative) =
            pairwise_minima(clusters, idx, include_rmsd, include_rot, subrmsd_atoms);
        stat.struct_min_angstrom = struct_min_angstrom;
        stat.rmsd_min_angstrom = rmsd_min_angstrom;
        stat.rot_min_relative = rot_min_relative;
    }
}

fn filter_by_boltzmann_threshold(
    clusters: &mut Vec<Cluster>,
    stats: &mut Vec<ClusterStats>,
    threshold: Option<f64>,
) -> usize {
    let Some(threshold) = threshold else {
        return 0;
    };
    let before = clusters.len();
    let mut retained_clusters = Vec::with_capacity(clusters.len());
    let mut retained_stats = Vec::with_capacity(stats.len());
    for (cluster, stat) in clusters.drain(..).zip(stats.drain(..)) {
        if stat
            .boltzmann_weight
            .map(|weight| weight >= threshold)
            .unwrap_or(false)
        {
            retained_clusters.push(cluster);
            retained_stats.push(stat);
        }
    }
    *clusters = retained_clusters;
    *stats = retained_stats;
    before.saturating_sub(clusters.len())
}

pub fn cluster_comment(index: usize, cluster: &Cluster, stats: &ClusterStats) -> String {
    let energy = cluster.representative.energy_hartree.unwrap();
    let mut pieces = vec![
        format!("Energy = {:.12} a.u.", energy),
        format!("DE = {:.6} kcal/mol", stats.delta_e_kcal),
        format!("cluster = {}", index),
        format!("count = {}", cluster.count()),
        format!("source_frame = {}", cluster.representative.source_index),
        format!("DGmin = {:.6} Angstrom", stats.struct_min_angstrom),
    ];
    if let Some(rmsd) = stats.rmsd_min_angstrom {
        pieces.push(format!("RMSDmin = {:.6} Angstrom", rmsd));
    }
    if let Some(delta_rot) = stats.rot_min_relative {
        pieces.push(format!("DRmin = {:.6}", delta_rot));
    }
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

pub fn write_cluster_xyz(path: impl AsRef<Path>, result: &IsostatResult) -> Result<()> {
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
    write_xyz(path, &frames)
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
    lines.push(format!(
        "Thresholds:   geometry < {} A, energy < {} kcal/mol",
        result.geom_threshold, result.energy_threshold_kcal
    ));
    if let Some(window) = result.energy_window_kcal {
        lines.push(format!("Energy win:   <= {} kcal/mol from minimum", window));
    }
    if let Some(threshold) = result.rmsd_threshold_angstrom {
        lines.push(format!(
            "RMSD thresh:  < {} A after optimal alignment",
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
    header.push_str(&format!(" {:>12}", "Boltzmann"));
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
        let mut row = format!(
            "{:>4} {:>7} {:>18.10} {:>14.6} {:>7} {:>10.6}",
            idx + 1,
            cluster.representative.source_index,
            cluster.representative.energy_hartree.unwrap(),
            stats.delta_e_kcal,
            cluster.count(),
            stats.struct_min_angstrom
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
        row.push_str(&format!(" {:>12}", weight));
        if let Some(pca) = &result.pca {
            for component_idx in 0..pca_columns {
                let value = pca.coordinates[idx].values[component_idx];
                row.push_str(&format!(" {:>12.6}", value));
            }
        }
        if let Some(analysis) = &result.dihedral_pca {
            for component_idx in 0..dihedral_pca_columns {
                let value = analysis.coordinates[idx].values[component_idx];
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
    lines.join("\n") + "\n"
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
            "  dgmin_angstrom: {:.6}",
            stats.struct_min_angstrom
        ));
        lines.push(format!(
            "  rmsdmin_angstrom: {}",
            optional_f64(stats.rmsd_min_angstrom)
        ));
        lines.push(format!(
            "  drmin_relative: {}",
            optional_f64(stats.rot_min_relative)
        ));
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

pub fn write_report(
    path: impl AsRef<Path>,
    result: &IsostatResult,
    input_path: Option<&Path>,
    output_path: Option<&Path>,
) -> Result<()> {
    fs::write(path, report_text(result, input_path, output_path))?;
    Ok(())
}

pub fn run_isostat(
    input_path: impl AsRef<Path>,
    output_path: impl AsRef<Path>,
    options: &IsostatOptions,
) -> Result<IsostatResult> {
    let frames = read_xyz(input_path, options.energy_keys.as_deref())?;
    let options = resolve_topology_reference(options)?;
    let result = cluster_frames(&frames, &options)?;
    write_cluster_xyz(output_path, &result)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xyz::Atom;

    fn sample_frames() -> Vec<Frame> {
        read_xyz("examples/isomers.xyz", None).unwrap()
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
            energy_threshold_kcal: 0.0001,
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

    #[test]
    fn rmsd_threshold_splits_mirror_images_with_same_distance_fingerprint() {
        let left = frame_from_points(
            1,
            -1.0,
            &[
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
            ],
        );
        let right = frame_from_points(
            2,
            -0.9999,
            &[
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, -1.0],
            ],
        );

        let without_rmsd = cluster_frames(
            &[left.clone(), right.clone()],
            &IsostatOptions {
                geom_threshold: 0.001,
                energy_threshold_kcal: 10.0,
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(without_rmsd.clusters.len(), 1);

        let with_rmsd = cluster_frames(
            &[left, right],
            &IsostatOptions {
                geom_threshold: 0.001,
                energy_threshold_kcal: 10.0,
                rmsd_threshold_angstrom: Some(0.1),
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(with_rmsd.clusters.len(), 2);
        assert!(with_rmsd.stats[0].rmsd_min_angstrom.unwrap() > 0.1);
    }

    #[test]
    fn rotational_threshold_splits_same_distances_with_different_mass_layout() {
        let left = frame_from_symbols_points(
            1,
            -1.0,
            &["C", "H", "H"],
            &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        );
        let right = frame_from_symbols_points(
            2,
            -0.9999,
            &["H", "C", "H"],
            &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        );

        let without_rot = cluster_frames(
            &[left.clone(), right.clone()],
            &IsostatOptions {
                geom_threshold: 0.001,
                energy_threshold_kcal: 10.0,
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(without_rot.clusters.len(), 1);

        let with_rot = cluster_frames(
            &[left, right],
            &IsostatOptions {
                geom_threshold: 0.001,
                energy_threshold_kcal: 10.0,
                rotational_threshold: Some(0.01),
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(with_rot.clusters.len(), 2);
        assert!(with_rot.stats[0].rot_min_relative.unwrap() > 0.01);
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
        let frames = read_xyz("examples/isomers.xyz", None).unwrap();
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
                energy_threshold_kcal: 10.0,
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(without_topology.clusters[0].count(), 2);

        let with_topology = cluster_frames(
            &[bonded, unbonded],
            &IsostatOptions {
                geom_threshold: 10.0,
                energy_threshold_kcal: 10.0,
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
        let frames = read_xyz("examples/isomers.xyz", None).unwrap();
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
                energy_threshold_kcal: 10.0,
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
                energy_threshold_kcal: 10.0,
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
                energy_threshold_kcal: 10.0,
                rmsd_threshold_angstrom: Some(0.1),
                subrmsd_atoms: Some(parse_atom_selection("2-3").unwrap()),
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(with_subset.clusters.len(), 1);
        assert_eq!(with_subset.clusters[0].count(), 2);
        assert_eq!(with_subset.subrmsd_atoms, Some(vec![1, 2]));
        assert_eq!(with_subset.stats[0].rmsd_min_angstrom, Some(0.0));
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
                energy_threshold_kcal: 0.1,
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
    fn report_includes_energy_and_thermo_provenance() {
        let frames = vec![thermo_frame(1, -1.0, 0), thermo_frame(2, -0.999, 1)];
        let options = IsostatOptions {
            energy_keys: Some(vec!["G".to_string()]),
            geom_threshold: 10.0,
            energy_threshold_kcal: 1000.0,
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
}
