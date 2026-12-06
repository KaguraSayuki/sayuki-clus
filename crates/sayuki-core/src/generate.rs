use crate::coordinates::read_coordinate_frames;
#[cfg(test)]
use crate::xyz::read_xyz;
use crate::xyz::{write_xyz, Atom, Frame};
use crate::{Result, SayukiError};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet, VecDeque};
#[cfg(test)]
use std::fs;
use std::path::PathBuf;

mod bonding;
mod chemistry;
mod fingerprint;
mod genmer;
mod gentor;
mod geometry;
mod parse;
mod path_safety;
mod report_io;
mod rng;

use bonding::{
    connected_without_edge, has_collision, infer_bonds, rotate_torsion, rotating_side,
    shortest_path_without_atom,
};
use chemistry::{
    covalent_radius, is_element, is_hetero_atom, is_hydrogen, is_metal_atom, is_pi_capable_atom,
};
#[cfg(test)]
use fingerprint::fingerprint_rms_delta;
use fingerprint::{distance_fingerprint, is_geometry_duplicate, nearest_geometry_duplicate};
#[cfg(test)]
use genmer::{
    fragment_type_distance_fingerprint, genmer_adaptive_attempt_hints, genmer_distance_fingerprint,
    GenmerAttemptStats, GenmerCandidate,
};
pub use genmer::{genmer_report_text, run_genmer};
pub use gentor::{
    detect_rotatable_torsions, detect_rotatable_torsions_with_mode, gentor_report_text, run_gentor,
};
#[cfg(test)]
use geometry::point;
use geometry::{distance, dot, norm, normalize_vector, point_distance, vector_between};
pub use parse::{
    parse_bond_spec, parse_genmer_acceptance_quota_spec, parse_genmer_centroid_region_spec,
    parse_genmer_distance_window_spec, parse_genmer_fixed_fragment_spec,
    parse_genmer_fragment_label_spec, parse_genmer_pair_distance_spec,
    parse_genmer_pair_distance_window_spec, parse_genmer_placement_center_spec,
    parse_genmer_placement_centers_spec, parse_genmer_region_label_spec,
    parse_genmer_region_requirement_spec, parse_gentor_atom_spec, parse_gentor_bond_pattern_spec,
    parse_torsion_file, parse_torsion_file_text, parse_torsion_spec,
};
use path_safety::{validate_generator_paths, GeneratorPath};
use report_io::write_report;
use rng::DeterministicRng;

const BOND_SCALE: f64 = 1.25;
const AXIS_EPSILON: f64 = 1.0e-10;
const SHORT_BOND_RATIO: f64 = 0.92;
const AROMATIC_BOND_RATIO: f64 = 0.98;
const AROMATIC_LOOSE_BOND_RATIO: f64 = 1.02;
const CARBONYL_CO_MAX: f64 = 1.30;

fn generator_max_attempts(count: usize, configured: Option<usize>) -> Result<usize> {
    configured.map_or_else(
        || {
            count.checked_mul(100).ok_or_else(|| {
                SayukiError::new(
                    "--count is too large to derive the default --max-attempts; set --max-attempts explicitly",
                )
            })
        },
        Ok,
    )
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Torsion {
    atoms: [usize; 4],
}

impl Torsion {
    pub fn new_one_based(a: usize, b: usize, c: usize, d: usize) -> Result<Self> {
        if a == 0 || b == 0 || c == 0 || d == 0 {
            return Err(SayukiError::new(
                "torsion atom indices are 1-based and must be positive",
            ));
        }
        let atoms = [a - 1, b - 1, c - 1, d - 1];
        let unique = atoms.iter().copied().collect::<HashSet<_>>();
        if unique.len() != 4 {
            return Err(SayukiError::new(format!(
                "torsion {}-{}-{}-{} must contain four distinct atoms",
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

    fn central_bond(&self) -> BondSpec {
        BondSpec::new_zero_based(self.atoms[1], self.atoms[2])
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct BondSpec {
    atoms: [usize; 2],
}

impl BondSpec {
    fn new_zero_based(left: usize, right: usize) -> Self {
        if left <= right {
            Self {
                atoms: [left, right],
            }
        } else {
            Self {
                atoms: [right, left],
            }
        }
    }

    pub fn new_one_based(left: usize, right: usize) -> Result<Self> {
        if left == 0 || right == 0 {
            return Err(SayukiError::new(
                "bond atom indices are 1-based and must be positive",
            ));
        }
        if left == right {
            return Err(SayukiError::new(format!(
                "bond {}-{} must contain two distinct atoms",
                left, right
            )));
        }
        Ok(Self::new_zero_based(left - 1, right - 1))
    }

    pub fn one_based_label(&self) -> String {
        format!("{}-{}", self.atoms[0] + 1, self.atoms[1] + 1)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GentorBondPattern {
    left: Option<String>,
    right: Option<String>,
}

impl GentorBondPattern {
    pub fn new(left: &str, right: &str) -> Result<Self> {
        let left = normalize_gentor_pattern_element(left)?;
        let right = normalize_gentor_pattern_element(right)?;
        Ok(Self { left, right })
    }

    pub fn label(&self) -> String {
        format!(
            "{}-{}",
            self.left.as_deref().unwrap_or("*"),
            self.right.as_deref().unwrap_or("*")
        )
    }

    fn matches(&self, left: &Atom, right: &Atom) -> bool {
        gentor_pattern_side_matches(&self.left, left)
            && gentor_pattern_side_matches(&self.right, right)
            || gentor_pattern_side_matches(&self.left, right)
                && gentor_pattern_side_matches(&self.right, left)
    }
}

fn normalize_gentor_pattern_element(raw: &str) -> Result<Option<String>> {
    let normalized = raw.trim().to_ascii_uppercase();
    if normalized == "*" || normalized == "ANY" {
        return Ok(None);
    }
    if normalized.is_empty()
        || normalized.len() > 2
        || !normalized.chars().all(|ch| ch.is_ascii_alphabetic())
    {
        return Err(SayukiError::new(format!(
            "gentor bond pattern expects element symbols or *, got {}",
            raw
        )));
    }
    Ok(Some(normalized))
}

fn gentor_pattern_side_matches(pattern: &Option<String>, atom: &Atom) -> bool {
    pattern
        .as_deref()
        .is_none_or(|symbol| atom.symbol.trim().eq_ignore_ascii_case(symbol))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RotorMode {
    Simple,
    RdkitLike,
    RdkitStrict,
    Chemical,
}

impl RotorMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Simple => "simple",
            Self::RdkitLike => "rdkit-like",
            Self::RdkitStrict => "rdkit-strict",
            Self::Chemical => "chemical",
        }
    }
}

#[derive(Clone, Debug)]
pub struct GentorOptions {
    pub input_path: PathBuf,
    pub output_path: PathBuf,
    pub report_path: Option<PathBuf>,
    pub angle_table_path: Option<PathBuf>,
    // Optional TSV export for automatic-rotor decisions. It is intentionally
    // observational: explicit torsion files and accepted torsion lists remain
    // the only inputs that affect generation.
    pub rotor_audit_path: Option<PathBuf>,
    pub torsions: Vec<Torsion>,
    pub torsion_file_paths: Vec<PathBuf>,
    pub auto_torsions: bool,
    pub auto_include_bonds: Vec<BondSpec>,
    pub auto_exclude_bonds: Vec<BondSpec>,
    pub auto_include_patterns: Vec<GentorBondPattern>,
    pub auto_exclude_patterns: Vec<GentorBondPattern>,
    pub auto_include_atoms: Vec<usize>,
    pub auto_exclude_atoms: Vec<usize>,
    pub rotor_mode: RotorMode,
    pub count: usize,
    pub seed: u64,
    pub angle_step_deg: f64,
    pub collision_min_distance: f64,
    pub dedup_threshold: Option<f64>,
    pub max_attempts: Option<usize>,
    pub allow_partial: bool,
    pub dry_run: bool,
}

impl Default for GentorOptions {
    fn default() -> Self {
        Self {
            input_path: PathBuf::from("input.xyz"),
            output_path: PathBuf::from("traj.xyz"),
            report_path: None,
            angle_table_path: None,
            rotor_audit_path: None,
            torsions: Vec::new(),
            torsion_file_paths: Vec::new(),
            auto_torsions: false,
            auto_include_bonds: Vec::new(),
            auto_exclude_bonds: Vec::new(),
            auto_include_patterns: Vec::new(),
            auto_exclude_patterns: Vec::new(),
            auto_include_atoms: Vec::new(),
            auto_exclude_atoms: Vec::new(),
            rotor_mode: RotorMode::Simple,
            count: 24,
            seed: 1,
            angle_step_deg: 60.0,
            collision_min_distance: 0.75,
            dedup_threshold: None,
            max_attempts: None,
            allow_partial: false,
            dry_run: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct GentorFrameRecord {
    pub output_index: usize,
    pub attempt: usize,
    pub angles_deg: Vec<f64>,
    pub signature: String,
}

#[derive(Clone, Debug)]
pub struct GentorAutoRotorDecision {
    pub central_bond: BondSpec,
    pub central_elements: String,
    pub accepted: bool,
    pub reason: String,
    pub torsion: Option<Torsion>,
}

#[derive(Clone, Debug)]
pub struct GentorResult {
    pub input_path: PathBuf,
    pub output_path: PathBuf,
    pub report_path: Option<PathBuf>,
    pub angle_table_path: Option<PathBuf>,
    pub rotor_audit_path: Option<PathBuf>,
    pub requested_count: usize,
    pub frame_count: usize,
    pub attempts: usize,
    pub rejected_collisions: usize,
    pub rejected_duplicates: usize,
    pub rejected_geometry_duplicates: usize,
    pub seed: u64,
    pub angle_step_deg: f64,
    pub collision_min_distance: f64,
    pub dedup_threshold: Option<f64>,
    pub auto_torsions: bool,
    pub torsion_file_paths: Vec<PathBuf>,
    pub auto_include_bonds: Vec<BondSpec>,
    pub auto_exclude_bonds: Vec<BondSpec>,
    pub auto_include_patterns: Vec<GentorBondPattern>,
    pub auto_exclude_patterns: Vec<GentorBondPattern>,
    pub auto_include_atoms: Vec<usize>,
    pub auto_exclude_atoms: Vec<usize>,
    pub rotor_mode: RotorMode,
    pub torsions: Vec<Torsion>,
    pub auto_rotor_decisions: Vec<GentorAutoRotorDecision>,
    pub records: Vec<GentorFrameRecord>,
    pub dry_run: bool,
}

#[derive(Clone, Debug)]
pub struct GenmerFragment {
    pub path: PathBuf,
    pub copies: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GenmerPairDistance {
    fragments: [usize; 2],
    pub distance: f64,
}

impl GenmerPairDistance {
    pub fn new_one_based(left: usize, right: usize, distance: f64) -> Result<Self> {
        if left == 0 || right == 0 {
            return Err(SayukiError::new(
                "genmer pair distance fragment indices are 1-based and must be positive",
            ));
        }
        if !distance.is_finite() || distance < 0.0 {
            return Err(SayukiError::new(
                "genmer pair distance must be a non-negative number",
            ));
        }
        let fragments = if left <= right {
            [left, right]
        } else {
            [right, left]
        };
        Ok(Self {
            fragments: [fragments[0] - 1, fragments[1] - 1],
            distance,
        })
    }

    fn fragment_pair(&self) -> [usize; 2] {
        self.fragments
    }

    pub fn one_based_label(&self) -> String {
        format!(
            "{}-{}:{:.6}",
            self.fragments[0] + 1,
            self.fragments[1] + 1,
            self.distance
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GenmerPairDistanceWindow {
    fragments: [usize; 2],
    pub min_distance: f64,
    pub max_distance: f64,
}

impl GenmerPairDistanceWindow {
    pub fn new_one_based(
        left: usize,
        right: usize,
        min_distance: f64,
        max_distance: f64,
    ) -> Result<Self> {
        if left == 0 || right == 0 {
            return Err(SayukiError::new(
                "genmer pair distance window fragment indices are 1-based and must be positive",
            ));
        }
        if !min_distance.is_finite()
            || !max_distance.is_finite()
            || min_distance < 0.0
            || max_distance < 0.0
        {
            return Err(SayukiError::new(
                "genmer pair distance window bounds must be non-negative numbers",
            ));
        }
        if min_distance > max_distance {
            return Err(SayukiError::new(
                "genmer pair distance window minimum must be less than or equal to maximum",
            ));
        }
        let fragments = if left <= right {
            [left, right]
        } else {
            [right, left]
        };
        Ok(Self {
            fragments: [fragments[0] - 1, fragments[1] - 1],
            min_distance,
            max_distance,
        })
    }

    fn fragment_pair(&self) -> [usize; 2] {
        self.fragments
    }

    fn contains(&self, distance: f64) -> bool {
        distance >= self.min_distance && distance <= self.max_distance
    }

    pub fn one_based_label(&self) -> String {
        format!(
            "{}-{}:{:.6}-{:.6}",
            self.fragments[0] + 1,
            self.fragments[1] + 1,
            self.min_distance,
            self.max_distance
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GenmerDistanceWindow {
    pub min_distance: f64,
    pub max_distance: f64,
}

impl GenmerDistanceWindow {
    pub fn new(min_distance: f64, max_distance: f64) -> Result<Self> {
        if !min_distance.is_finite()
            || !max_distance.is_finite()
            || min_distance < 0.0
            || max_distance < 0.0
        {
            return Err(SayukiError::new(
                "genmer distance window bounds must be non-negative numbers",
            ));
        }
        if min_distance > max_distance {
            return Err(SayukiError::new(
                "genmer distance window minimum must be less than or equal to maximum",
            ));
        }
        Ok(Self {
            min_distance,
            max_distance,
        })
    }

    fn contains(&self, distance: f64) -> bool {
        distance >= self.min_distance && distance <= self.max_distance
    }

    pub fn label(&self) -> String {
        format!("{:.6}-{:.6}", self.min_distance, self.max_distance)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GenmerCentroidRegion {
    pub center: [f64; 3],
    pub window: GenmerDistanceWindow,
}

impl GenmerCentroidRegion {
    pub fn new(center: [f64; 3], min_distance: f64, max_distance: f64) -> Result<Self> {
        if center.iter().any(|value| !value.is_finite()) {
            return Err(SayukiError::new(
                "genmer centroid region center coordinates must be finite numbers",
            ));
        }
        Ok(Self {
            center,
            window: GenmerDistanceWindow::new(min_distance, max_distance)?,
        })
    }

    fn contains(&self, point: [f64; 3]) -> bool {
        self.window.contains(point_distance(self.center, point))
    }

    pub fn label(&self) -> String {
        format!(
            "{:.6},{:.6},{:.6}:{}",
            self.center[0],
            self.center[1],
            self.center[2],
            self.window.label()
        )
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GenmerFragmentLabel {
    pub fragment: usize,
    pub label: String,
}

impl GenmerFragmentLabel {
    pub fn new_one_based(fragment: usize, label: &str) -> Result<Self> {
        if fragment == 0 {
            return Err(SayukiError::new(
                "genmer fragment label indices are 1-based and must be positive",
            ));
        }
        let label = label.trim();
        if label.is_empty() {
            return Err(SayukiError::new("genmer fragment label cannot be empty"));
        }
        if label.chars().any(char::is_whitespace) {
            return Err(SayukiError::new(
                "genmer fragment label cannot contain whitespace",
            ));
        }
        Ok(Self {
            fragment: fragment - 1,
            label: label.to_string(),
        })
    }

    pub fn one_based_label(&self) -> String {
        format!("{}:{}", self.fragment + 1, self.label)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GenmerRegionLabel {
    pub region: usize,
    pub label: String,
}

impl GenmerRegionLabel {
    pub fn new_one_based(region: usize, label: &str) -> Result<Self> {
        if region == 0 {
            return Err(SayukiError::new(
                "genmer region label indices are 1-based and must be positive",
            ));
        }
        let label = label.trim();
        if label.is_empty() {
            return Err(SayukiError::new("genmer region label cannot be empty"));
        }
        if label.chars().any(char::is_whitespace) {
            return Err(SayukiError::new(
                "genmer region label cannot contain whitespace",
            ));
        }
        Ok(Self {
            region: region - 1,
            label: label.to_string(),
        })
    }

    pub fn one_based_label(&self) -> String {
        format!("{}:{}", self.region + 1, self.label)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GenmerAcceptanceQuota {
    pub key: String,
    pub limit: usize,
}

impl GenmerAcceptanceQuota {
    pub fn new(key: &str, limit: usize) -> Result<Self> {
        let key = key.trim();
        if key.is_empty() {
            return Err(SayukiError::new(
                "genmer acceptance quota key cannot be empty",
            ));
        }
        if key.chars().any(char::is_whitespace) {
            return Err(SayukiError::new(
                "genmer acceptance quota key cannot contain whitespace",
            ));
        }
        if limit == 0 {
            return Err(SayukiError::new(
                "genmer acceptance quota limit must be greater than zero",
            ));
        }
        Ok(Self {
            key: key.to_string(),
            limit,
        })
    }

    pub fn label(&self) -> String {
        format!("{}={}", self.key, self.limit)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GenmerRegionRequirement {
    pub key: String,
    pub minimum: usize,
}

impl GenmerRegionRequirement {
    pub fn new(key: &str, minimum: usize) -> Result<Self> {
        let key = key.trim();
        if key.is_empty() {
            return Err(SayukiError::new(
                "genmer region requirement key cannot be empty",
            ));
        }
        if key.chars().any(char::is_whitespace) {
            return Err(SayukiError::new(
                "genmer region requirement key cannot contain whitespace",
            ));
        }
        if minimum == 0 {
            return Err(SayukiError::new(
                "genmer region requirement minimum must be greater than zero",
            ));
        }
        Ok(Self {
            key: key.to_string(),
            minimum,
        })
    }

    pub fn label(&self) -> String {
        format!("{}={}", self.key, self.minimum)
    }
}

#[derive(Clone, Debug)]
pub struct GenmerOptions {
    pub fragments: Vec<GenmerFragment>,
    pub output_path: PathBuf,
    pub report_path: Option<PathBuf>,
    // Optional full duplicate audit output. This is an observability surface,
    // not part of the dedup decision itself; keep threshold/mode as the only
    // controls that affect candidate acceptance.
    pub dedup_audit_path: Option<PathBuf>,
    // Optional accepted-frame ledger. It intentionally mirrors the human
    // report's `frames:` section rather than adding another placement control,
    // so scripts can inspect accepted assemblies without parsing prose.
    pub assembly_table_path: Option<PathBuf>,
    // Optional full rejection audit output. This records the first rejection
    // reason for each failed attempt in the same order as the placement loop;
    // it is diagnostic state only and must not feed back into acceptance.
    pub rejection_audit_path: Option<PathBuf>,
    pub placement_preset: Option<GenmerPlacementPreset>,
    pub count: usize,
    pub seed: u64,
    pub box_size: f64,
    pub min_distance: f64,
    pub dedup_threshold: Option<f64>,
    pub dedup_mode: GenmerDedupMode,
    // Optional post-construction quantization for duplicate fingerprints. This
    // is deliberately separate from `dedup_mode`: mode still decides which
    // geometric invariants are compared, while this step only rounds the final
    // distance vector to reduce sensitivity to tiny coordinate noise.
    pub dedup_quantize: Option<f64>,
    pub fragment_labels: Vec<GenmerFragmentLabel>,
    pub acceptance_quotas: Vec<GenmerAcceptanceQuota>,
    pub fixed_fragment: Option<usize>,
    pub fixed_fragments: Vec<usize>,
    pub placement_center: Option<[f64; 3]>,
    pub placement_min_radius: Option<f64>,
    pub placement_max_radius: Option<f64>,
    pub host_guest_min_distance: Option<f64>,
    pub host_guest_max_distance: Option<f64>,
    pub host_guest_distance_windows: Vec<GenmerDistanceWindow>,
    pub host_guest_centroid_min_distance: Option<f64>,
    pub host_guest_centroid_max_distance: Option<f64>,
    pub host_guest_centroid_distance_windows: Vec<GenmerDistanceWindow>,
    pub host_guest_centers: Vec<[f64; 3]>,
    pub host_guest_regions: Vec<GenmerCentroidRegion>,
    pub host_guest_region_labels: Vec<GenmerRegionLabel>,
    pub host_guest_region_requirements: Vec<GenmerRegionRequirement>,
    pub host_guest_axis: Option<[f64; 3]>,
    pub host_guest_axis_min_projection: Option<f64>,
    pub host_guest_axis_max_projection: Option<f64>,
    pub host_guest_axis_min_radius: Option<f64>,
    pub host_guest_axis_max_radius: Option<f64>,
    pub host_guest_plane_normal: Option<[f64; 3]>,
    pub host_guest_plane_side: Option<GenmerPlaneSide>,
    pub host_guest_host_fragments: Vec<usize>,
    pub host_guest_guest_fragments: Vec<usize>,
    pub pair_min_distances: Vec<GenmerPairDistance>,
    pub pair_max_distances: Vec<GenmerPairDistance>,
    pub pair_centroid_min_distances: Vec<GenmerPairDistance>,
    pub pair_centroid_max_distances: Vec<GenmerPairDistance>,
    pub pair_distance_windows: Vec<GenmerPairDistanceWindow>,
    pub pair_centroid_distance_windows: Vec<GenmerPairDistanceWindow>,
    pub max_attempts: Option<usize>,
    pub allow_partial: bool,
    pub dry_run: bool,
}

impl Default for GenmerOptions {
    fn default() -> Self {
        Self {
            fragments: Vec::new(),
            output_path: PathBuf::from("traj.xyz"),
            report_path: None,
            dedup_audit_path: None,
            assembly_table_path: None,
            rejection_audit_path: None,
            placement_preset: None,
            count: 24,
            seed: 1,
            box_size: 8.0,
            min_distance: 1.2,
            dedup_threshold: None,
            dedup_mode: GenmerDedupMode::Distance,
            dedup_quantize: None,
            fragment_labels: Vec::new(),
            acceptance_quotas: Vec::new(),
            fixed_fragment: None,
            fixed_fragments: Vec::new(),
            placement_center: None,
            placement_min_radius: None,
            placement_max_radius: None,
            host_guest_min_distance: None,
            host_guest_max_distance: None,
            host_guest_distance_windows: Vec::new(),
            host_guest_centroid_min_distance: None,
            host_guest_centroid_max_distance: None,
            host_guest_centroid_distance_windows: Vec::new(),
            host_guest_centers: Vec::new(),
            host_guest_regions: Vec::new(),
            host_guest_region_labels: Vec::new(),
            host_guest_region_requirements: Vec::new(),
            host_guest_axis: None,
            host_guest_axis_min_projection: None,
            host_guest_axis_max_projection: None,
            host_guest_axis_min_radius: None,
            host_guest_axis_max_radius: None,
            host_guest_plane_normal: None,
            host_guest_plane_side: None,
            host_guest_host_fragments: Vec::new(),
            host_guest_guest_fragments: Vec::new(),
            pair_min_distances: Vec::new(),
            pair_max_distances: Vec::new(),
            pair_centroid_min_distances: Vec::new(),
            pair_centroid_max_distances: Vec::new(),
            pair_distance_windows: Vec::new(),
            pair_centroid_distance_windows: Vec::new(),
            max_attempts: None,
            allow_partial: false,
            dry_run: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct GenmerFragmentRecord {
    pub path: PathBuf,
    pub copies: usize,
    pub atoms: usize,
}

#[derive(Clone, Debug)]
pub struct GenmerFrameRecord {
    pub output_index: usize,
    pub attempt: usize,
    pub atom_count: usize,
}

#[derive(Clone, Debug)]
pub struct GenmerDuplicateRecord {
    pub attempt: usize,
    pub accepted_frame: usize,
    pub rms_delta: f64,
    pub threshold: f64,
    pub mode: GenmerDedupMode,
    pub fingerprint_len: usize,
}

#[derive(Clone, Debug)]
pub struct GenmerRejectionRecord {
    pub attempt: usize,
    pub category: String,
    pub reason: String,
    pub detail: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GenmerDedupMode {
    Distance,
    Fragment,
    Centroid,
    Symmetry,
    // Element-aware grouped-distance fingerprint for users who need more
    // identity than centroid topology but do not want full graph isomorphism
    // or an RDKit dependency in the Rust executable.
    Shape,
}

impl GenmerDedupMode {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "distance" | "geometry" | "global" => Ok(Self::Distance),
            "fragment" | "fragments" | "fragment-type" | "fragment_type" | "typed" => {
                Ok(Self::Fragment)
            }
            "centroid" | "centroids" | "assembly" => Ok(Self::Centroid),
            "symmetry" | "symmetric" | "symmetry-aware" | "symmetry_aware" => Ok(Self::Symmetry),
            "shape" | "element-shape" | "element_shape" | "typed-shape" | "typed_shape"
            | "graph-like" | "graph_like" => Ok(Self::Shape),
            other => Err(SayukiError::new(format!(
                "genmer dedup mode expects distance, fragment, centroid, symmetry, or shape, got {}",
                other
            ))),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Distance => "distance",
            Self::Fragment => "fragment",
            Self::Centroid => "centroid",
            Self::Symmetry => "symmetry",
            Self::Shape => "shape",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GenmerPlacementPreset {
    Free,
    Cluster,
    HostGuest,
    Surface,
}

impl GenmerPlacementPreset {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "free" | "box" | "random" | "none" | "off" => Ok(Self::Free),
            "cluster" | "bulk" | "droplet" | "multimer" => Ok(Self::Cluster),
            "host-guest" | "host_guest" | "hostguest" | "guest" | "dock" | "docking" => {
                Ok(Self::HostGuest)
            }
            "surface" | "slab" | "interface" | "half-space" | "half_space" => Ok(Self::Surface),
            other => Err(SayukiError::new(format!(
                "genmer placement preset expects free, cluster, host-guest, or surface, got {}",
                other
            ))),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Free => "free",
            Self::Cluster => "cluster",
            Self::HostGuest => "host-guest",
            Self::Surface => "surface",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GenmerPlaneSide {
    Positive,
    Negative,
}

impl GenmerPlaneSide {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "positive" | "pos" | "plus" | "+" | "above" | "front" => Ok(Self::Positive),
            "negative" | "neg" | "minus" | "-" | "below" | "back" => Ok(Self::Negative),
            other => Err(SayukiError::new(format!(
                "genmer plane side expects positive or negative, got {}",
                other
            ))),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Positive => "positive",
            Self::Negative => "negative",
        }
    }
}

#[derive(Clone, Debug)]
pub struct GenmerResult {
    pub output_path: PathBuf,
    pub report_path: Option<PathBuf>,
    // Mirrors the requested audit path so CLI summaries and dry-run report
    // rendering can tell users where the full duplicate TSV would be written.
    pub dedup_audit_path: Option<PathBuf>,
    // Mirrors the accepted-frame TSV path for dry-run summaries and reports.
    // The records vector below is still the source of truth for table content.
    pub assembly_table_path: Option<PathBuf>,
    // Mirrors the full rejection-audit TSV path. The rejection_records vector
    // is intentionally independent from aggregate counters so reports can stay
    // bounded while the TSV remains complete.
    pub rejection_audit_path: Option<PathBuf>,
    pub placement_preset: Option<GenmerPlacementPreset>,
    pub requested_count: usize,
    pub frame_count: usize,
    pub attempts: usize,
    pub rejected_collisions: usize,
    pub rejected_distance_constraints: usize,
    pub rejected_quota_constraints: usize,
    pub rejected_pair_distance_constraints: usize,
    pub rejected_pair_centroid_distance_constraints: usize,
    pub rejected_geometry_duplicates: usize,
    pub region_diagnostics: GenmerRegionDiagnostics,
    pub rejection_diagnostics: GenmerRejectionDiagnostics,
    pub seed: u64,
    pub box_size: f64,
    pub min_distance: f64,
    pub dedup_threshold: Option<f64>,
    pub dedup_mode: GenmerDedupMode,
    pub dedup_quantize: Option<f64>,
    pub fragment_labels: Vec<GenmerFragmentLabel>,
    pub acceptance_quotas: Vec<GenmerAcceptanceQuota>,
    pub fixed_fragment: Option<usize>,
    pub fixed_fragments: Vec<usize>,
    pub placement_center: Option<[f64; 3]>,
    pub placement_min_radius: Option<f64>,
    pub placement_max_radius: Option<f64>,
    pub host_guest_min_distance: Option<f64>,
    pub host_guest_max_distance: Option<f64>,
    pub host_guest_distance_windows: Vec<GenmerDistanceWindow>,
    pub host_guest_centroid_min_distance: Option<f64>,
    pub host_guest_centroid_max_distance: Option<f64>,
    pub host_guest_centroid_distance_windows: Vec<GenmerDistanceWindow>,
    pub host_guest_centers: Vec<[f64; 3]>,
    pub host_guest_regions: Vec<GenmerCentroidRegion>,
    pub host_guest_region_labels: Vec<GenmerRegionLabel>,
    pub host_guest_region_requirements: Vec<GenmerRegionRequirement>,
    pub host_guest_axis: Option<[f64; 3]>,
    pub host_guest_axis_min_projection: Option<f64>,
    pub host_guest_axis_max_projection: Option<f64>,
    pub host_guest_axis_min_radius: Option<f64>,
    pub host_guest_axis_max_radius: Option<f64>,
    pub host_guest_plane_normal: Option<[f64; 3]>,
    pub host_guest_plane_side: Option<GenmerPlaneSide>,
    pub host_guest_host_fragments: Vec<usize>,
    pub host_guest_guest_fragments: Vec<usize>,
    pub pair_min_distances: Vec<GenmerPairDistance>,
    pub pair_max_distances: Vec<GenmerPairDistance>,
    pub pair_centroid_min_distances: Vec<GenmerPairDistance>,
    pub pair_centroid_max_distances: Vec<GenmerPairDistance>,
    pub pair_distance_windows: Vec<GenmerPairDistanceWindow>,
    pub pair_centroid_distance_windows: Vec<GenmerPairDistanceWindow>,
    pub partial: bool,
    pub allow_partial: bool,
    pub fragments: Vec<GenmerFragmentRecord>,
    pub records: Vec<GenmerFrameRecord>,
    // Complete duplicate-match stream for optional TSV export. The human
    // report applies its own display limit, so do not truncate this vector at
    // collection time.
    pub duplicate_records: Vec<GenmerDuplicateRecord>,
    pub rejection_records: Vec<GenmerRejectionRecord>,
    pub dry_run: bool,
}

#[derive(Clone, Debug, Default)]
pub struct GenmerRegionDiagnostics {
    pub host_guest_distance_checked: usize,
    pub host_guest_distance_passed: usize,
    pub host_guest_distance_min_rejected: usize,
    pub host_guest_distance_max_rejected: usize,
    pub host_guest_distance_window_rejected: usize,
    pub host_guest_centroid_checked: usize,
    pub host_guest_centroid_passed: usize,
    pub host_guest_centroid_min_rejected: usize,
    pub host_guest_centroid_max_rejected: usize,
    pub host_guest_centroid_window_rejected: usize,
    pub host_guest_centroid_region_rejected: usize,
    pub host_guest_region_requirement_rejected: usize,
    pub host_guest_region_checked: usize,
    pub host_guest_region_passed: usize,
    pub host_guest_region_axis_min_projection_rejected: usize,
    pub host_guest_region_axis_max_projection_rejected: usize,
    pub host_guest_region_axis_min_radius_rejected: usize,
    pub host_guest_region_axis_max_radius_rejected: usize,
    pub host_guest_region_plane_side_rejected: usize,
}

#[derive(Clone, Debug, Default)]
pub struct GenmerRejectionDiagnostics {
    pub pair_distance_min_rejected: usize,
    pub pair_distance_max_rejected: usize,
    pub pair_distance_window_rejected: usize,
    pub pair_centroid_min_rejected: usize,
    pub pair_centroid_max_rejected: usize,
    pub pair_centroid_window_rejected: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "sayuki-clus-gentor-{}-{}-{}",
            std::process::id(),
            stamp,
            name
        ))
    }

    fn lexical_alias(path: &std::path::Path) -> PathBuf {
        path.parent()
            .unwrap()
            .join("not-created")
            .join("..")
            .join(path.file_name().unwrap())
    }

    fn chain_xyz() -> &'static str {
        "4\n0 1\nC 0.0 0.0 0.0\nC 1.5 0.0 0.0\nC 3.0 0.0 0.0\nC 4.2 1.0 0.0\n"
    }

    fn five_atom_chain_xyz() -> &'static str {
        "5\n0 1\nC 0.0 0.0 0.0\nC 1.5 0.0 0.0\nC 3.0 0.0 0.0\nC 4.2 1.0 0.0\nC 5.5 1.2 0.5\n"
    }

    fn mixed_cn_chain_xyz() -> &'static str {
        "4\n0 1\nC 0.0 0.0 0.0\nC 1.5 0.0 0.0\nN 2.92 0.0 0.0\nC 4.25 0.4 0.0\n"
    }

    fn terminal_methyl_chain_xyz() -> &'static str {
        "4\n0 1\nC 0.0 0.0 0.0\nC 1.5 0.0 0.0\nC 3.0 0.0 0.0\nH -0.9 0.0 0.0\n"
    }

    fn collinear_xyz() -> &'static str {
        "4\n0 1\nC 0.0 0.0 0.0\nC 1.5 0.0 0.0\nC 3.0 0.0 0.0\nC 4.5 0.0 0.0\n"
    }

    fn amide_xyz() -> &'static str {
        "4\n0 1\nO 0.0 0.0 0.0\nC 1.23 0.0 0.0\nN 2.56 0.0 0.0\nC 3.98 0.3 0.0\n"
    }

    fn tert_butyl_cap_xyz() -> &'static str {
        "6\n0 1\nC 0.000 0.000 0.000\nC 1.540 0.000 0.000\nC -0.513 1.451 0.000\nC -0.513 -0.725 1.256\nC -0.513 -0.725 -1.256\nC 3.080 0.000 0.000\n"
    }

    fn ester_xyz() -> &'static str {
        "4\n0 1\nO 0.0 0.0 0.0\nC 1.24 0.0 0.0\nO 2.58 0.0 0.0\nC 3.98 0.3 0.0\n"
    }

    fn diene_xyz() -> &'static str {
        "4\n0 1\nC 0.0 0.0 0.0\nC 1.34 0.0 0.0\nC 2.82 0.0 0.0\nC 4.16 0.0 0.0\n"
    }

    fn metal_ligand_xyz() -> &'static str {
        "4\n0 1\nC 0.0 0.0 0.0\nFe 1.6 0.0 0.0\nN 3.2 0.0 0.0\nC 4.4 0.4 0.0\n"
    }

    fn metal_bound_amine_xyz() -> &'static str {
        "4\n0 1\nFe 0.0 0.0 0.0\nN 1.75 0.0 0.0\nC 3.17 0.0 0.0\nC 4.57 0.4 0.0\n"
    }

    fn anisole_minimal_xyz() -> &'static str {
        "8\n0 1\nC 1.400 0.000 0.000\nC 0.700 1.212 0.000\nC -0.700 1.212 0.000\nC -1.400 0.000 0.000\nC -0.700 -1.212 0.000\nC 0.700 -1.212 0.000\nO 2.760 0.000 0.000\nC 4.180 0.000 0.000\n"
    }

    fn noisy_anisole_minimal_xyz() -> &'static str {
        "8\n0 1\nC 1.400 0.000 0.000\nC 0.650 1.299 0.000\nC -0.700 1.212 0.000\nC -1.400 0.000 0.000\nC -0.700 -1.212 0.000\nC 0.700 -1.212 0.000\nO 2.760 0.000 0.000\nC 4.180 0.000 0.000\n"
    }

    fn styrene_minimal_xyz() -> &'static str {
        "8\n0 1\nC 1.400 0.000 0.000\nC 0.700 1.212 0.000\nC -0.700 1.212 0.000\nC -1.400 0.000 0.000\nC -0.700 -1.212 0.000\nC 0.700 -1.212 0.000\nC 2.860 0.000 0.000\nC 4.200 0.000 0.000\n"
    }

    fn biphenyl_minimal_xyz() -> &'static str {
        "12\n0 1\nC 1.400 0.000 0.000\nC 0.700 1.212 0.000\nC -0.700 1.212 0.000\nC -1.400 0.000 0.000\nC -0.700 -1.212 0.000\nC 0.700 -1.212 0.000\nC 2.880 0.000 0.000\nC 3.580 1.212 0.000\nC 4.980 1.212 0.000\nC 5.680 0.000 0.000\nC 4.980 -1.212 0.000\nC 3.580 -1.212 0.000\n"
    }

    fn phenethyl_minimal_xyz() -> &'static str {
        "8\n0 1\nC 1.400 0.000 0.000\nC 0.700 1.212 0.000\nC -0.700 1.212 0.000\nC -1.400 0.000 0.000\nC -0.700 -1.212 0.000\nC 0.700 -1.212 0.000\nC 2.900 0.000 0.000\nC 4.420 0.000 0.000\n"
    }

    fn ring_xyz() -> &'static str {
        "4\n0 1\nC 0.0 0.0 0.0\nC 1.4 0.0 0.0\nC 1.4 1.4 0.0\nC 0.0 1.4 0.0\n"
    }

    fn hydrogen_xyz() -> &'static str {
        "1\n0 1\nH 0.0 0.0 0.0\n"
    }

    fn hydrogen_pair_xyz() -> &'static str {
        "2\n0 1\nH -0.5 0.0 0.0\nH 0.5 0.0 0.0\n"
    }

    fn chlorine_xyz() -> &'static str {
        "1\n0 1\nCl 0.0 0.0 0.0\n"
    }

    #[test]
    fn parses_torsion_specs() {
        let torsions = parse_torsion_spec("1-2-3-4, 5_6_7_8").unwrap();
        assert_eq!(torsions.len(), 2);
        assert_eq!(torsions[0].atoms(), [0, 1, 2, 3]);
        assert_eq!(torsions[1].one_based_label(), "5-6-7-8");
        assert!(parse_torsion_spec("1-2-3").is_err());
        assert!(parse_torsion_spec("1-2-2-4").is_err());
    }

    #[test]
    fn generator_default_max_attempts_rejects_overflow() {
        assert!(generator_max_attempts(usize::MAX, None).is_err());
        assert_eq!(
            generator_max_attempts(usize::MAX, Some(usize::MAX)).unwrap(),
            usize::MAX
        );
    }

    #[test]
    fn parses_gentor_bond_pattern_specs() {
        let patterns = parse_gentor_bond_pattern_spec("C-N,*-O").unwrap();
        assert_eq!(
            patterns
                .iter()
                .map(GentorBondPattern::label)
                .collect::<Vec<_>>(),
            ["C-N", "*-O"]
        );
        assert!(patterns[0].matches(
            &Atom {
                symbol: "N".to_string(),
                x: 0.0,
                y: 0.0,
                z: 0.0,
                extra: Vec::new(),
            },
            &Atom {
                symbol: "C".to_string(),
                x: 0.0,
                y: 0.0,
                z: 0.0,
                extra: Vec::new(),
            },
        ));
        assert!(parse_gentor_bond_pattern_spec("").is_err());
        assert!(parse_gentor_bond_pattern_spec("C").is_err());
        assert!(parse_gentor_bond_pattern_spec("C-12").is_err());
    }

    #[test]
    fn parses_gentor_atom_specs() {
        assert_eq!(parse_gentor_atom_spec("3,1-2").unwrap(), [0, 1, 2]);
        assert!(parse_gentor_atom_spec("").is_err());
        assert!(parse_gentor_atom_spec("0").is_err());
        assert!(parse_gentor_atom_spec("4-2").is_err());
    }

    #[test]
    fn parses_genmer_pair_distance_specs() {
        let rules = parse_genmer_pair_distance_spec("2-1:3.5, 3_3=1.2").unwrap();
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0].fragment_pair(), [0, 1]);
        assert_eq!(rules[0].distance, 3.5);
        assert_eq!(rules[0].one_based_label(), "1-2:3.500000");
        assert_eq!(rules[1].fragment_pair(), [2, 2]);
        assert!(parse_genmer_pair_distance_spec("1-2").is_err());
        assert!(parse_genmer_pair_distance_spec("1-2:-1").is_err());
    }

    #[test]
    fn parses_genmer_pair_distance_window_specs() {
        let rules = parse_genmer_pair_distance_window_spec("2-1:1.0-2.0, 3_3=2.5..3.5").unwrap();
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0].fragment_pair(), [0, 1]);
        assert_eq!(rules[0].min_distance, 1.0);
        assert_eq!(rules[0].max_distance, 2.0);
        assert_eq!(rules[0].one_based_label(), "1-2:1.000000-2.000000");
        assert_eq!(rules[1].fragment_pair(), [2, 2]);
        assert_eq!(rules[1].one_based_label(), "3-3:2.500000-3.500000");
        assert!(parse_genmer_pair_distance_window_spec("1-2").is_err());
        assert!(parse_genmer_pair_distance_window_spec("1-2:2.0-1.0").is_err());
        assert!(parse_genmer_pair_distance_window_spec("1-2:-1.0-2.0").is_err());
    }

    #[test]
    fn parses_genmer_distance_window_specs() {
        let windows = parse_genmer_distance_window_spec("1.0-2.0, 2.5..3.5").unwrap();
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[0].min_distance, 1.0);
        assert_eq!(windows[0].max_distance, 2.0);
        assert_eq!(windows[0].label(), "1.000000-2.000000");
        assert_eq!(windows[1].label(), "2.500000-3.500000");
        assert!(parse_genmer_distance_window_spec("").is_err());
        assert!(parse_genmer_distance_window_spec("2.0-1.0").is_err());
        assert!(parse_genmer_distance_window_spec("-1.0-2.0").is_err());
    }

    #[test]
    fn parses_genmer_centroid_region_specs() {
        let regions = parse_genmer_centroid_region_spec("0,0,0:1.0-2.0; 10,0,0=2.5..3.5").unwrap();
        assert_eq!(regions.len(), 2);
        assert_eq!(regions[0].center, [0.0, 0.0, 0.0]);
        assert_eq!(regions[0].window.label(), "1.000000-2.000000");
        assert_eq!(
            regions[1].label(),
            "10.000000,0.000000,0.000000:2.500000-3.500000"
        );
        assert!(parse_genmer_centroid_region_spec("").is_err());
        assert!(parse_genmer_centroid_region_spec("0,0,0").is_err());
        assert!(parse_genmer_centroid_region_spec("0,0,0:2.0-1.0").is_err());
    }

    #[test]
    fn parses_genmer_fixed_fragment_specs() {
        assert_eq!(
            parse_genmer_fixed_fragment_spec("2, 1;3").unwrap(),
            [2, 1, 3]
        );
        assert!(parse_genmer_fixed_fragment_spec("").is_err());
        assert!(parse_genmer_fixed_fragment_spec("0").is_err());
        assert!(parse_genmer_fixed_fragment_spec("host").is_err());
    }

    #[test]
    fn parses_genmer_fragment_label_specs() {
        let labels = parse_genmer_fragment_label_spec("1:A, 2:A;3=site_b").unwrap();
        assert_eq!(labels.len(), 3);
        assert_eq!(labels[0].fragment, 0);
        assert_eq!(labels[0].label, "A");
        assert_eq!(labels[2].one_based_label(), "3:site_b");
        assert!(parse_genmer_fragment_label_spec("").is_err());
        assert!(parse_genmer_fragment_label_spec("1").is_err());
        assert!(parse_genmer_fragment_label_spec("0:A").is_err());
    }

    #[test]
    fn parses_genmer_region_label_specs() {
        let labels = parse_genmer_region_label_spec("1:pocket, 2:pocket;3=site_b").unwrap();
        assert_eq!(labels.len(), 3);
        assert_eq!(labels[0].region, 0);
        assert_eq!(labels[0].label, "pocket");
        assert_eq!(labels[2].one_based_label(), "3:site_b");
        assert!(parse_genmer_region_label_spec("").is_err());
        assert!(parse_genmer_region_label_spec("1").is_err());
        assert!(parse_genmer_region_label_spec("0:pocket").is_err());
    }

    #[test]
    fn parses_genmer_acceptance_quota_specs() {
        let quotas =
            parse_genmer_acceptance_quota_spec("region:pocket=2; fragment:guest:3 all=10").unwrap();
        assert_eq!(quotas.len(), 3);
        assert_eq!(quotas[0].key, "region:pocket");
        assert_eq!(quotas[0].limit, 2);
        assert_eq!(quotas[1].label(), "fragment:guest=3");
        assert!(parse_genmer_acceptance_quota_spec("").is_err());
        assert!(parse_genmer_acceptance_quota_spec("region:pocket").is_err());
        assert!(parse_genmer_acceptance_quota_spec("region:pocket=0").is_err());
    }

    #[test]
    fn parses_genmer_region_requirement_specs() {
        let requirements =
            parse_genmer_region_requirement_spec("region:pocket=2; site:site_a:1 all=3").unwrap();
        assert_eq!(requirements.len(), 3);
        assert_eq!(requirements[0].key, "region:pocket");
        assert_eq!(requirements[0].minimum, 2);
        assert_eq!(requirements[1].label(), "site:site_a=1");
        assert!(parse_genmer_region_requirement_spec("").is_err());
        assert!(parse_genmer_region_requirement_spec("region:pocket").is_err());
        assert!(parse_genmer_region_requirement_spec("region:pocket=0").is_err());
    }

    #[test]
    fn parses_genmer_placement_center_lists() {
        let centers = parse_genmer_placement_centers_spec("0,0,0; 10,0,0").unwrap();
        assert_eq!(centers, vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0]]);
        assert!(parse_genmer_placement_centers_spec("").is_err());
        assert!(parse_genmer_placement_centers_spec("0,0").is_err());
        assert!(parse_genmer_placement_centers_spec("0,0,nan").is_err());
    }

    #[test]
    fn detects_simple_rotatable_torsions_and_skips_ring_bonds() {
        let chain = temp_path("chain.xyz");
        fs::write(&chain, chain_xyz()).unwrap();
        let chain_frame = read_xyz(&chain, None).unwrap().remove(0);
        let torsions = detect_rotatable_torsions(&chain_frame).unwrap();
        assert_eq!(
            torsions
                .iter()
                .map(Torsion::one_based_label)
                .collect::<Vec<_>>(),
            ["1-2-3-4"]
        );

        let ring = temp_path("ring.xyz");
        fs::write(&ring, ring_xyz()).unwrap();
        let ring_frame = read_xyz(&ring, None).unwrap().remove(0);
        assert!(detect_rotatable_torsions(&ring_frame).unwrap().is_empty());
        let _ = fs::remove_file(chain);
        let _ = fs::remove_file(ring);
    }

    #[test]
    fn chemical_rotor_mode_skips_acyl_hetero_and_conjugated_bridges() {
        let chain = temp_path("chemical-chain.xyz");
        fs::write(&chain, chain_xyz()).unwrap();
        let chain_frame = read_xyz(&chain, None).unwrap().remove(0);
        assert_eq!(
            detect_rotatable_torsions_with_mode(&chain_frame, RotorMode::Chemical)
                .unwrap()
                .iter()
                .map(Torsion::one_based_label)
                .collect::<Vec<_>>(),
            ["1-2-3-4"]
        );

        let amide = temp_path("chemical-amide.xyz");
        fs::write(&amide, amide_xyz()).unwrap();
        let amide_frame = read_xyz(&amide, None).unwrap().remove(0);
        assert_eq!(detect_rotatable_torsions(&amide_frame).unwrap().len(), 1);
        assert!(
            detect_rotatable_torsions_with_mode(&amide_frame, RotorMode::Chemical)
                .unwrap()
                .is_empty()
        );

        let ester = temp_path("chemical-ester.xyz");
        fs::write(&ester, ester_xyz()).unwrap();
        let ester_frame = read_xyz(&ester, None).unwrap().remove(0);
        assert_eq!(detect_rotatable_torsions(&ester_frame).unwrap().len(), 1);
        assert!(
            detect_rotatable_torsions_with_mode(&ester_frame, RotorMode::Chemical)
                .unwrap()
                .is_empty()
        );

        let diene = temp_path("chemical-diene.xyz");
        fs::write(&diene, diene_xyz()).unwrap();
        let diene_frame = read_xyz(&diene, None).unwrap().remove(0);
        assert_eq!(detect_rotatable_torsions(&diene_frame).unwrap().len(), 1);
        assert!(
            detect_rotatable_torsions_with_mode(&diene_frame, RotorMode::Chemical)
                .unwrap()
                .is_empty()
        );

        let _ = fs::remove_file(chain);
        let _ = fs::remove_file(amide);
        let _ = fs::remove_file(ester);
        let _ = fs::remove_file(diene);
    }

    #[test]
    fn rdkit_like_rotor_mode_requires_heavy_endpoints() {
        let internal = temp_path("rdkit-like-internal.xyz");
        fs::write(&internal, chain_xyz()).unwrap();
        let internal_frame = read_xyz(&internal, None).unwrap().remove(0);
        assert_eq!(
            detect_rotatable_torsions_with_mode(&internal_frame, RotorMode::RdkitLike)
                .unwrap()
                .iter()
                .map(Torsion::one_based_label)
                .collect::<Vec<_>>(),
            ["1-2-3-4"]
        );

        let terminal = temp_path("rdkit-like-terminal.xyz");
        fs::write(&terminal, terminal_methyl_chain_xyz()).unwrap();
        let terminal_frame = read_xyz(&terminal, None).unwrap().remove(0);
        assert_eq!(
            detect_rotatable_torsions_with_mode(&terminal_frame, RotorMode::Simple)
                .unwrap()
                .iter()
                .map(Torsion::one_based_label)
                .collect::<Vec<_>>(),
            ["4-1-2-3"]
        );
        assert!(
            detect_rotatable_torsions_with_mode(&terminal_frame, RotorMode::RdkitLike)
                .unwrap()
                .is_empty()
        );

        let _ = fs::remove_file(internal);
        let _ = fs::remove_file(terminal);
    }

    #[test]
    fn rdkit_strict_rotor_mode_adds_rdkit_style_caps() {
        let chain = temp_path("rdkit-strict-chain.xyz");
        fs::write(&chain, chain_xyz()).unwrap();
        let chain_frame = read_xyz(&chain, None).unwrap().remove(0);
        assert_eq!(
            detect_rotatable_torsions_with_mode(&chain_frame, RotorMode::RdkitStrict)
                .unwrap()
                .iter()
                .map(Torsion::one_based_label)
                .collect::<Vec<_>>(),
            ["1-2-3-4"]
        );

        let amide = temp_path("rdkit-strict-amide.xyz");
        fs::write(&amide, amide_xyz()).unwrap();
        let amide_frame = read_xyz(&amide, None).unwrap().remove(0);
        assert_eq!(
            detect_rotatable_torsions_with_mode(&amide_frame, RotorMode::RdkitLike)
                .unwrap()
                .iter()
                .map(Torsion::one_based_label)
                .collect::<Vec<_>>(),
            ["1-2-3-4"]
        );
        assert!(
            detect_rotatable_torsions_with_mode(&amide_frame, RotorMode::RdkitStrict)
                .unwrap()
                .is_empty()
        );

        let tert_butyl = temp_path("rdkit-strict-tert-butyl.xyz");
        fs::write(&tert_butyl, tert_butyl_cap_xyz()).unwrap();
        let tert_butyl_frame = read_xyz(&tert_butyl, None).unwrap().remove(0);
        assert_eq!(
            detect_rotatable_torsions_with_mode(&tert_butyl_frame, RotorMode::RdkitLike)
                .unwrap()
                .iter()
                .map(Torsion::one_based_label)
                .collect::<Vec<_>>(),
            ["3-1-2-6"]
        );
        assert!(
            detect_rotatable_torsions_with_mode(&tert_butyl_frame, RotorMode::RdkitStrict)
                .unwrap()
                .is_empty()
        );

        let _ = fs::remove_file(chain);
        let _ = fs::remove_file(amide);
        let _ = fs::remove_file(tert_butyl);
    }

    #[test]
    fn chemical_rotor_mode_skips_metal_coordination_bonds() {
        let complex = temp_path("chemical-metal-complex.xyz");
        fs::write(&complex, metal_ligand_xyz()).unwrap();
        let frame = read_xyz(&complex, None).unwrap().remove(0);
        assert_eq!(
            detect_rotatable_torsions_with_mode(&frame, RotorMode::Simple)
                .unwrap()
                .iter()
                .map(Torsion::one_based_label)
                .collect::<Vec<_>>(),
            ["1-2-3-4"]
        );
        assert!(
            detect_rotatable_torsions_with_mode(&frame, RotorMode::Chemical)
                .unwrap()
                .is_empty()
        );

        let metal_bound_amine = temp_path("chemical-metal-bound-amine.xyz");
        fs::write(&metal_bound_amine, metal_bound_amine_xyz()).unwrap();
        let metal_bound_amine_frame = read_xyz(&metal_bound_amine, None).unwrap().remove(0);
        assert_eq!(
            detect_rotatable_torsions_with_mode(&metal_bound_amine_frame, RotorMode::Simple)
                .unwrap()
                .iter()
                .map(Torsion::one_based_label)
                .collect::<Vec<_>>(),
            ["1-2-3-4"]
        );
        assert!(
            detect_rotatable_torsions_with_mode(&metal_bound_amine_frame, RotorMode::Chemical)
                .unwrap()
                .is_empty()
        );

        let _ = fs::remove_file(complex);
        let _ = fs::remove_file(metal_bound_amine);
    }

    #[test]
    fn chemical_rotor_mode_skips_aromatic_conjugated_boundaries() {
        let anisole = temp_path("chemical-anisole.xyz");
        fs::write(&anisole, anisole_minimal_xyz()).unwrap();
        let anisole_frame = read_xyz(&anisole, None).unwrap().remove(0);
        assert_eq!(
            detect_rotatable_torsions_with_mode(&anisole_frame, RotorMode::Simple)
                .unwrap()
                .len(),
            1
        );
        assert!(
            detect_rotatable_torsions_with_mode(&anisole_frame, RotorMode::Chemical)
                .unwrap()
                .is_empty()
        );

        let noisy_anisole = temp_path("chemical-noisy-anisole.xyz");
        fs::write(&noisy_anisole, noisy_anisole_minimal_xyz()).unwrap();
        let noisy_anisole_frame = read_xyz(&noisy_anisole, None).unwrap().remove(0);
        assert_eq!(
            detect_rotatable_torsions_with_mode(&noisy_anisole_frame, RotorMode::Simple)
                .unwrap()
                .len(),
            1
        );
        assert!(
            detect_rotatable_torsions_with_mode(&noisy_anisole_frame, RotorMode::Chemical)
                .unwrap()
                .is_empty()
        );

        let styrene = temp_path("chemical-styrene.xyz");
        fs::write(&styrene, styrene_minimal_xyz()).unwrap();
        let styrene_frame = read_xyz(&styrene, None).unwrap().remove(0);
        assert_eq!(
            detect_rotatable_torsions_with_mode(&styrene_frame, RotorMode::Simple)
                .unwrap()
                .len(),
            1
        );
        assert!(
            detect_rotatable_torsions_with_mode(&styrene_frame, RotorMode::Chemical)
                .unwrap()
                .is_empty()
        );

        let biphenyl = temp_path("chemical-biphenyl.xyz");
        fs::write(&biphenyl, biphenyl_minimal_xyz()).unwrap();
        let biphenyl_frame = read_xyz(&biphenyl, None).unwrap().remove(0);
        assert_eq!(
            detect_rotatable_torsions_with_mode(&biphenyl_frame, RotorMode::Simple)
                .unwrap()
                .len(),
            1
        );
        assert!(
            detect_rotatable_torsions_with_mode(&biphenyl_frame, RotorMode::Chemical)
                .unwrap()
                .is_empty()
        );

        let phenethyl = temp_path("chemical-phenethyl.xyz");
        fs::write(&phenethyl, phenethyl_minimal_xyz()).unwrap();
        let phenethyl_frame = read_xyz(&phenethyl, None).unwrap().remove(0);
        let phenethyl_torsions =
            detect_rotatable_torsions_with_mode(&phenethyl_frame, RotorMode::Chemical).unwrap();
        assert_eq!(phenethyl_torsions.len(), 1);
        let torsion = phenethyl_torsions[0].atoms();
        assert_eq!([torsion[1], torsion[2]], [0, 6]);

        let _ = fs::remove_file(anisole);
        let _ = fs::remove_file(noisy_anisole);
        let _ = fs::remove_file(styrene);
        let _ = fs::remove_file(biphenyl);
        let _ = fs::remove_file(phenethyl);
    }

    #[test]
    fn gentor_generates_reproducible_frames_and_report() {
        let input = temp_path("input.xyz");
        let output = temp_path("traj.xyz");
        let report = temp_path("gentor.txt");
        fs::write(&input, chain_xyz()).unwrap();
        let options = GentorOptions {
            input_path: input.clone(),
            output_path: output.clone(),
            report_path: Some(report.clone()),
            angle_table_path: None,
            rotor_audit_path: None,
            torsions: parse_torsion_spec("1-2-3-4").unwrap(),
            torsion_file_paths: Vec::new(),
            auto_torsions: false,
            auto_include_bonds: Vec::new(),
            auto_exclude_bonds: Vec::new(),
            auto_include_patterns: Vec::new(),
            auto_exclude_patterns: Vec::new(),
            auto_include_atoms: Vec::new(),
            auto_exclude_atoms: Vec::new(),
            rotor_mode: RotorMode::Simple,
            count: 3,
            seed: 42,
            angle_step_deg: 90.0,
            collision_min_distance: 0.6,
            dedup_threshold: None,
            max_attempts: Some(100),
            allow_partial: false,
            dry_run: false,
        };
        let result = run_gentor(&options).unwrap();
        assert_eq!(result.frame_count, 3);
        assert!(result.attempts >= 3);
        let frames = read_xyz(&output, None).unwrap();
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[0].charge, Some(0));
        assert_eq!(frames[0].multiplicity, Some(1));
        assert_eq!(
            frames[0]
                .atoms
                .iter()
                .map(|atom| atom.symbol.as_str())
                .collect::<Vec<_>>(),
            ["C", "C", "C", "C"]
        );
        assert!(frames[0].comment.contains("generator=gentor"));
        assert!(frames[0].comment.contains("gentor_torsions='1-2-3-4'"));
        let report_text = fs::read_to_string(&report).unwrap();
        assert!(report_text.contains("SayukiClus gentor report"));
        assert!(report_text.contains("accepted_frames: 3"));

        let repeat = temp_path("repeat.xyz");
        let mut repeat_options = options;
        repeat_options.output_path = repeat.clone();
        repeat_options.report_path = None;
        run_gentor(&repeat_options).unwrap();
        assert_eq!(
            fs::read_to_string(output).unwrap(),
            fs::read_to_string(&repeat).unwrap()
        );
        let _ = fs::remove_file(input);
        let _ = fs::remove_file(repeat);
        let _ = fs::remove_file(report);
    }

    #[test]
    fn gentor_dry_run_does_not_write_outputs() {
        let input = temp_path("input.xyz");
        let output = temp_path("dry-traj.xyz");
        fs::write(&input, chain_xyz()).unwrap();
        let options = GentorOptions {
            input_path: input.clone(),
            output_path: output.clone(),
            torsions: parse_torsion_spec("1-2-3-4").unwrap(),
            count: 2,
            seed: 7,
            angle_step_deg: 180.0,
            dry_run: true,
            ..GentorOptions::default()
        };
        let result = run_gentor(&options).unwrap();
        assert_eq!(result.frame_count, 2);
        assert!(!output.exists());
        let _ = fs::remove_file(input);
    }

    #[test]
    fn gentor_rejects_lexically_equivalent_output_and_report_paths() {
        let input = temp_path("gentor-path-input.xyz");
        let output = temp_path("gentor-path-output.xyz");
        let report_alias = lexical_alias(&output);
        fs::write(&input, chain_xyz()).unwrap();
        let options = GentorOptions {
            input_path: input.clone(),
            output_path: output.clone(),
            report_path: Some(report_alias),
            torsions: parse_torsion_spec("1-2-3-4").unwrap(),
            count: 1,
            collision_min_distance: 0.0,
            max_attempts: Some(1),
            ..GentorOptions::default()
        };

        let error = run_gentor(&options).unwrap_err();
        assert!(error.to_string().contains("--output and --report"));
        assert!(!output.exists());
        assert_eq!(fs::read_to_string(&input).unwrap(), chain_xyz());
        let _ = fs::remove_file(input);
    }

    #[test]
    fn gentor_failure_diagnostic_cannot_overwrite_its_input() {
        let input = temp_path("gentor-diagnostic-input.xyz");
        let output = temp_path("gentor-diagnostic-output.xyz");
        fs::write(&input, hydrogen_xyz()).unwrap();
        let options = GentorOptions {
            input_path: input.clone(),
            output_path: output.clone(),
            report_path: Some(input.clone()),
            auto_torsions: true,
            count: 1,
            max_attempts: Some(1),
            ..GentorOptions::default()
        };

        let error = run_gentor(&options).unwrap_err();
        assert!(error.to_string().contains("refuses to overwrite an input"));
        assert_eq!(fs::read_to_string(&input).unwrap(), hydrogen_xyz());
        assert!(!output.exists());
        let _ = fs::remove_file(input);
    }

    #[test]
    fn gentor_can_use_auto_detected_torsions() {
        let input = temp_path("auto-input.xyz");
        let output = temp_path("auto-traj.xyz");
        fs::write(&input, chain_xyz()).unwrap();
        let options = GentorOptions {
            input_path: input.clone(),
            output_path: output.clone(),
            torsions: Vec::new(),
            torsion_file_paths: Vec::new(),
            auto_torsions: true,
            auto_include_bonds: Vec::new(),
            auto_exclude_bonds: Vec::new(),
            auto_include_patterns: Vec::new(),
            auto_exclude_patterns: Vec::new(),
            auto_include_atoms: Vec::new(),
            auto_exclude_atoms: Vec::new(),
            rotor_mode: RotorMode::Simple,
            count: 2,
            seed: 11,
            angle_step_deg: 180.0,
            collision_min_distance: 0.6,
            dedup_threshold: None,
            max_attempts: Some(50),
            allow_partial: false,
            dry_run: false,
            report_path: None,
            angle_table_path: None,
            rotor_audit_path: None,
        };
        let result = run_gentor(&options).unwrap();
        assert!(result.auto_torsions);
        assert_eq!(result.torsions.len(), 1);
        assert_eq!(result.torsions[0].one_based_label(), "1-2-3-4");
        let text = fs::read_to_string(&output).unwrap();
        assert!(text.contains("gentor_torsions='1-2-3-4'"));
        let _ = fs::remove_file(input);
        let _ = fs::remove_file(output);
    }

    #[test]
    fn gentor_can_filter_auto_torsion_bonds() {
        let input = temp_path("auto-filter-input.xyz");
        let output = temp_path("auto-filter-traj.xyz");
        fs::write(&input, five_atom_chain_xyz()).unwrap();
        let include_options = GentorOptions {
            input_path: input.clone(),
            output_path: output.clone(),
            auto_torsions: true,
            auto_include_bonds: parse_bond_spec("3-4").unwrap(),
            count: 1,
            seed: 3,
            angle_step_deg: 180.0,
            collision_min_distance: 0.0,
            max_attempts: Some(10),
            ..GentorOptions::default()
        };
        let include_result = run_gentor(&include_options).unwrap();
        assert_eq!(include_result.torsions.len(), 1);
        assert_eq!(include_result.torsions[0].one_based_label(), "2-3-4-5");
        assert_eq!(
            include_result.auto_include_bonds[0].one_based_label(),
            "3-4"
        );
        let include_text = fs::read_to_string(&output).unwrap();
        assert!(include_text.contains("gentor_auto_include_bonds='3-4'"));

        let exclude_options = GentorOptions {
            input_path: input.clone(),
            output_path: output.clone(),
            auto_torsions: true,
            auto_exclude_bonds: parse_bond_spec("2-3").unwrap(),
            count: 1,
            seed: 4,
            angle_step_deg: 180.0,
            collision_min_distance: 0.0,
            max_attempts: Some(10),
            ..GentorOptions::default()
        };
        let exclude_result = run_gentor(&exclude_options).unwrap();
        assert_eq!(exclude_result.torsions.len(), 1);
        assert_eq!(exclude_result.torsions[0].one_based_label(), "2-3-4-5");
        assert_eq!(
            exclude_result.auto_exclude_bonds[0].one_based_label(),
            "2-3"
        );
        let exclude_text = fs::read_to_string(&output).unwrap();
        assert!(exclude_text.contains("gentor_auto_exclude_bonds='2-3'"));

        let include_atom_options = GentorOptions {
            input_path: input.clone(),
            output_path: output.clone(),
            auto_torsions: true,
            auto_include_atoms: parse_gentor_atom_spec("4").unwrap(),
            count: 1,
            seed: 5,
            angle_step_deg: 180.0,
            collision_min_distance: 0.0,
            max_attempts: Some(10),
            ..GentorOptions::default()
        };
        let include_atom_result = run_gentor(&include_atom_options).unwrap();
        assert_eq!(include_atom_result.torsions.len(), 1);
        assert_eq!(include_atom_result.torsions[0].one_based_label(), "2-3-4-5");
        let include_atom_text = fs::read_to_string(&output).unwrap();
        assert!(include_atom_text.contains("gentor_auto_include_atoms='4'"));

        let exclude_atom_options = GentorOptions {
            input_path: input.clone(),
            output_path: output.clone(),
            auto_torsions: true,
            auto_exclude_atoms: parse_gentor_atom_spec("2").unwrap(),
            count: 1,
            seed: 6,
            angle_step_deg: 180.0,
            collision_min_distance: 0.0,
            max_attempts: Some(10),
            ..GentorOptions::default()
        };
        let exclude_atom_result = run_gentor(&exclude_atom_options).unwrap();
        assert_eq!(exclude_atom_result.torsions.len(), 1);
        assert_eq!(exclude_atom_result.torsions[0].one_based_label(), "2-3-4-5");
        let exclude_atom_text = fs::read_to_string(&output).unwrap();
        assert!(exclude_atom_text.contains("gentor_auto_exclude_atoms='2'"));

        let _ = fs::remove_file(input);
        let _ = fs::remove_file(output);
    }

    #[test]
    fn gentor_can_filter_auto_torsion_bond_patterns() {
        let input = temp_path("auto-pattern-input.xyz");
        let output = temp_path("auto-pattern-traj.xyz");
        let report = temp_path("auto-pattern-report.txt");
        fs::write(&input, mixed_cn_chain_xyz()).unwrap();
        let include_options = GentorOptions {
            input_path: input.clone(),
            output_path: output.clone(),
            report_path: Some(report.clone()),
            auto_torsions: true,
            auto_include_patterns: parse_gentor_bond_pattern_spec("C-N").unwrap(),
            count: 1,
            seed: 5,
            angle_step_deg: 180.0,
            collision_min_distance: 0.0,
            max_attempts: Some(10),
            ..GentorOptions::default()
        };
        let include_result = run_gentor(&include_options).unwrap();
        assert_eq!(include_result.torsions.len(), 1);
        assert_eq!(include_result.torsions[0].one_based_label(), "1-2-3-4");
        let include_text = fs::read_to_string(&output).unwrap();
        assert!(include_text.contains("gentor_auto_include_patterns='C-N'"));
        let report_text = fs::read_to_string(&report).unwrap();
        assert!(report_text.contains("auto_include_patterns: C-N"));

        let exclude_options = GentorOptions {
            input_path: input.clone(),
            output_path: output.clone(),
            auto_torsions: true,
            auto_exclude_patterns: parse_gentor_bond_pattern_spec("N-C").unwrap(),
            count: 1,
            seed: 5,
            angle_step_deg: 180.0,
            collision_min_distance: 0.0,
            max_attempts: Some(10),
            ..GentorOptions::default()
        };
        let error = run_gentor(&exclude_options).unwrap_err();
        assert!(error.to_string().contains("found no torsions"));

        let _ = fs::remove_file(input);
        let _ = fs::remove_file(output);
        let _ = fs::remove_file(report);
    }

    #[test]
    fn gentor_can_reject_distance_fingerprint_duplicates() {
        let input = temp_path("collinear-input.xyz");
        let output = temp_path("collinear-traj.xyz");
        fs::write(&input, collinear_xyz()).unwrap();
        let options = GentorOptions {
            input_path: input.clone(),
            output_path: output.clone(),
            torsions: parse_torsion_spec("1-2-3-4").unwrap(),
            count: 2,
            seed: 3,
            angle_step_deg: 180.0,
            collision_min_distance: 0.0,
            dedup_threshold: Some(1.0e-6),
            max_attempts: Some(10),
            allow_partial: false,
            dry_run: false,
            ..GentorOptions::default()
        };
        let error = run_gentor(&options).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("accepted 1 of 2"));
        assert!(message.contains("rejected_geometry_duplicate=1"));
        assert!(!output.exists());
        let _ = fs::remove_file(input);
    }

    #[test]
    fn genmer_generates_reproducible_assemblies_and_report() {
        let hydrogen = temp_path("h.xyz");
        let chlorine = temp_path("cl.xyz");
        let output = temp_path("genmer-traj.xyz");
        let repeat = temp_path("genmer-repeat.xyz");
        let report = temp_path("genmer-report.txt");
        fs::write(&hydrogen, hydrogen_xyz()).unwrap();
        fs::write(&chlorine, chlorine_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![
                GenmerFragment {
                    path: hydrogen.clone(),
                    copies: 2,
                },
                GenmerFragment {
                    path: chlorine.clone(),
                    copies: 1,
                },
            ],
            output_path: output.clone(),
            report_path: Some(report.clone()),
            dedup_audit_path: None,
            assembly_table_path: None,
            rejection_audit_path: None,
            placement_preset: None,
            count: 3,
            seed: 17,
            box_size: 6.0,
            min_distance: 0.1,
            dedup_threshold: None,
            dedup_mode: GenmerDedupMode::Distance,
            dedup_quantize: None,
            fragment_labels: Vec::new(),
            acceptance_quotas: Vec::new(),
            fixed_fragment: None,
            fixed_fragments: Vec::new(),
            placement_center: None,
            placement_min_radius: None,
            placement_max_radius: None,
            host_guest_min_distance: None,
            host_guest_max_distance: None,
            host_guest_distance_windows: Vec::new(),
            host_guest_centroid_min_distance: None,
            host_guest_centroid_max_distance: None,
            host_guest_centroid_distance_windows: Vec::new(),
            host_guest_centers: Vec::new(),
            host_guest_regions: Vec::new(),
            host_guest_region_labels: Vec::new(),
            host_guest_region_requirements: Vec::new(),
            host_guest_axis: None,
            host_guest_axis_min_projection: None,
            host_guest_axis_max_projection: None,
            host_guest_axis_min_radius: None,
            host_guest_axis_max_radius: None,
            host_guest_plane_normal: None,
            host_guest_plane_side: None,
            host_guest_host_fragments: Vec::new(),
            host_guest_guest_fragments: Vec::new(),
            pair_min_distances: Vec::new(),
            pair_max_distances: Vec::new(),
            pair_centroid_min_distances: Vec::new(),
            pair_centroid_max_distances: Vec::new(),
            pair_distance_windows: Vec::new(),
            pair_centroid_distance_windows: Vec::new(),
            max_attempts: Some(100),
            allow_partial: false,
            dry_run: false,
        };
        let result = run_genmer(&options).unwrap();
        assert_eq!(result.frame_count, 3);
        let frames = read_xyz(&output, None).unwrap();
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[0].atoms.len(), 3);
        assert_eq!(
            frames[0]
                .atoms
                .iter()
                .map(|atom| atom.symbol.as_str())
                .collect::<Vec<_>>(),
            ["H", "H", "Cl"]
        );
        assert_eq!(frames[0].charge, Some(0));
        assert_eq!(frames[0].multiplicity, Some(1));
        assert!(frames[0].comment.contains("generator=genmer"));
        assert!(frames[0].comment.contains("genmer_total_copies=3"));
        let report_text = fs::read_to_string(&report).unwrap();
        assert!(report_text.contains("SayukiClus genmer report"));
        assert!(report_text.contains("copies=2 atoms=1"));

        let mut repeat_options = options;
        repeat_options.output_path = repeat.clone();
        repeat_options.report_path = None;
        run_genmer(&repeat_options).unwrap();
        assert_eq!(
            fs::read_to_string(&output).unwrap(),
            fs::read_to_string(&repeat).unwrap()
        );
        let _ = fs::remove_file(hydrogen);
        let _ = fs::remove_file(chlorine);
        let _ = fs::remove_file(output);
        let _ = fs::remove_file(repeat);
        let _ = fs::remove_file(report);
    }

    #[test]
    fn genmer_rejects_lexically_equivalent_output_and_audit_paths() {
        let fragment = temp_path("genmer-path-fragment.xyz");
        let output = temp_path("genmer-path-output.xyz");
        let audit_alias = lexical_alias(&output);
        fs::write(&fragment, hydrogen_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![GenmerFragment {
                path: fragment.clone(),
                copies: 1,
            }],
            output_path: output.clone(),
            dedup_audit_path: Some(audit_alias),
            count: 1,
            min_distance: 0.0,
            max_attempts: Some(1),
            ..GenmerOptions::default()
        };

        let error = run_genmer(&options).unwrap_err();
        assert!(error.to_string().contains("--output and --dedup-audit"));
        assert!(!output.exists());
        assert_eq!(fs::read_to_string(&fragment).unwrap(), hydrogen_xyz());
        let _ = fs::remove_file(fragment);
    }

    #[test]
    fn genmer_failure_diagnostic_cannot_overwrite_a_fragment_input() {
        let fragment = temp_path("genmer-diagnostic-fragment.xyz");
        let output = temp_path("genmer-diagnostic-output.xyz");
        fs::write(&fragment, hydrogen_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![GenmerFragment {
                path: fragment.clone(),
                copies: 2,
            }],
            output_path: output.clone(),
            report_path: Some(fragment.clone()),
            count: 1,
            box_size: 0.1,
            min_distance: 10.0,
            max_attempts: Some(1),
            ..GenmerOptions::default()
        };

        let error = run_genmer(&options).unwrap_err();
        assert!(error.to_string().contains("refuses to overwrite an input"));
        assert_eq!(fs::read_to_string(&fragment).unwrap(), hydrogen_xyz());
        assert!(!output.exists());
        let _ = fs::remove_file(fragment);
    }

    #[test]
    fn genmer_can_keep_one_fragment_fixed() {
        let host = temp_path("genmer-fixed-host.xyz");
        let guest = temp_path("genmer-fixed-guest.xyz");
        let output = temp_path("genmer-fixed-traj.xyz");
        let report = temp_path("genmer-fixed-report.txt");
        fs::write(&host, "1\n0 1\nCl 10.0 -1.0 0.5\n").unwrap();
        fs::write(&guest, hydrogen_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![
                GenmerFragment {
                    path: host.clone(),
                    copies: 1,
                },
                GenmerFragment {
                    path: guest.clone(),
                    copies: 1,
                },
            ],
            output_path: output.clone(),
            report_path: Some(report.clone()),
            count: 1,
            seed: 5,
            box_size: 4.0,
            min_distance: 0.0,
            fixed_fragment: Some(1),
            max_attempts: Some(10),
            ..GenmerOptions::default()
        };
        let result = run_genmer(&options).unwrap();
        assert_eq!(result.fixed_fragment, Some(1));
        let frames = read_xyz(&output, None).unwrap();
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].atoms[0].symbol, "Cl");
        assert!((frames[0].atoms[0].x - 10.0).abs() < 1.0e-10);
        assert!((frames[0].atoms[0].y + 1.0).abs() < 1.0e-10);
        assert!((frames[0].atoms[0].z - 0.5).abs() < 1.0e-10);
        assert!(frames[0].comment.contains("genmer_fixed_fragment=1"));
        let report_text = fs::read_to_string(&report).unwrap();
        assert!(report_text.contains("fixed_fragment: 1"));

        let _ = fs::remove_file(host);
        let _ = fs::remove_file(guest);
        let _ = fs::remove_file(output);
        let _ = fs::remove_file(report);
    }

    #[test]
    fn genmer_can_place_guests_in_radius_shell() {
        let host = temp_path("genmer-shell-host.xyz");
        let guest = temp_path("genmer-shell-guest.xyz");
        let output = temp_path("genmer-shell-traj.xyz");
        fs::write(&host, "1\n0 1\nCl 10.0 -1.0 0.5\n").unwrap();
        fs::write(&guest, hydrogen_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![
                GenmerFragment {
                    path: host.clone(),
                    copies: 1,
                },
                GenmerFragment {
                    path: guest.clone(),
                    copies: 1,
                },
            ],
            output_path: output.clone(),
            count: 1,
            seed: 11,
            box_size: 10.0,
            min_distance: 0.0,
            fixed_fragment: Some(1),
            placement_min_radius: Some(2.0),
            placement_max_radius: Some(2.0),
            max_attempts: Some(10),
            ..GenmerOptions::default()
        };
        let result = run_genmer(&options).unwrap();
        assert_eq!(result.placement_min_radius, Some(2.0));
        assert_eq!(result.placement_max_radius, Some(2.0));
        let frames = read_xyz(&output, None).unwrap();
        let host_atom = &frames[0].atoms[0];
        let guest_atom = &frames[0].atoms[1];
        assert!((distance(host_atom, guest_atom) - 2.0).abs() < 1.0e-10);
        assert!(frames[0].comment.contains("genmer_min_radius=2.000000"));
        assert!(frames[0].comment.contains("genmer_max_radius=2.000000"));

        let _ = fs::remove_file(host);
        let _ = fs::remove_file(guest);
        let _ = fs::remove_file(output);
    }

    #[test]
    fn genmer_can_filter_host_guest_distance_window() {
        let host = temp_path("genmer-host-guest-host.xyz");
        let guest = temp_path("genmer-host-guest-guest.xyz");
        let output = temp_path("genmer-host-guest-traj.xyz");
        let report = temp_path("genmer-host-guest-report.txt");
        fs::write(&host, chlorine_xyz()).unwrap();
        fs::write(&guest, hydrogen_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![
                GenmerFragment {
                    path: host.clone(),
                    copies: 1,
                },
                GenmerFragment {
                    path: guest.clone(),
                    copies: 1,
                },
            ],
            output_path: output.clone(),
            report_path: Some(report.clone()),
            count: 1,
            seed: 13,
            box_size: 10.0,
            min_distance: 0.0,
            fixed_fragment: Some(1),
            placement_min_radius: Some(2.0),
            placement_max_radius: Some(2.0),
            host_guest_min_distance: Some(1.9),
            host_guest_max_distance: Some(2.1),
            max_attempts: Some(10),
            ..GenmerOptions::default()
        };
        let result = run_genmer(&options).unwrap();
        assert_eq!(result.host_guest_min_distance, Some(1.9));
        assert_eq!(result.host_guest_max_distance, Some(2.1));
        assert_eq!(result.rejected_distance_constraints, 0);
        let frames = read_xyz(&output, None).unwrap();
        assert!(frames[0]
            .comment
            .contains("genmer_host_guest_min_distance=1.900000"));
        assert!(frames[0]
            .comment
            .contains("genmer_host_guest_max_distance=2.100000"));
        let report_text = fs::read_to_string(&report).unwrap();
        assert!(report_text.contains("host_guest_min_distance: 1.900000"));
        assert!(report_text.contains("host_guest_max_distance: 2.100000"));

        let _ = fs::remove_file(host);
        let _ = fs::remove_file(guest);
        let _ = fs::remove_file(output);
        let _ = fs::remove_file(report);
    }

    #[test]
    fn genmer_rejects_host_guest_distance_window_misses() {
        let host = temp_path("genmer-host-guest-reject-host.xyz");
        let guest = temp_path("genmer-host-guest-reject-guest.xyz");
        let output = temp_path("genmer-host-guest-reject-traj.xyz");
        fs::write(&host, chlorine_xyz()).unwrap();
        fs::write(&guest, hydrogen_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![
                GenmerFragment {
                    path: host.clone(),
                    copies: 1,
                },
                GenmerFragment {
                    path: guest.clone(),
                    copies: 1,
                },
            ],
            output_path: output.clone(),
            count: 1,
            seed: 13,
            box_size: 10.0,
            min_distance: 0.0,
            fixed_fragment: Some(1),
            placement_min_radius: Some(2.0),
            placement_max_radius: Some(2.0),
            host_guest_max_distance: Some(1.0),
            max_attempts: Some(5),
            ..GenmerOptions::default()
        };
        let error = run_genmer(&options).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("accepted 0 of 1"));
        assert!(message.contains("rejected_distance_constraint=5"));
        assert!(!output.exists());

        let _ = fs::remove_file(host);
        let _ = fs::remove_file(guest);
    }

    #[test]
    fn genmer_can_filter_host_guest_distance_multi_windows() {
        let host = temp_path("genmer-host-guest-multi-window-host.xyz");
        let guest = temp_path("genmer-host-guest-multi-window-guest.xyz");
        let output = temp_path("genmer-host-guest-multi-window-traj.xyz");
        let report = temp_path("genmer-host-guest-multi-window-report.txt");
        fs::write(&host, chlorine_xyz()).unwrap();
        fs::write(&guest, hydrogen_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![
                GenmerFragment {
                    path: host.clone(),
                    copies: 1,
                },
                GenmerFragment {
                    path: guest.clone(),
                    copies: 1,
                },
            ],
            output_path: output.clone(),
            report_path: Some(report.clone()),
            count: 1,
            seed: 13,
            box_size: 10.0,
            min_distance: 0.0,
            fixed_fragment: Some(1),
            placement_min_radius: Some(2.0),
            placement_max_radius: Some(2.0),
            host_guest_distance_windows: parse_genmer_distance_window_spec("0.5-1.0,1.9-2.1")
                .unwrap(),
            max_attempts: Some(10),
            ..GenmerOptions::default()
        };
        let result = run_genmer(&options).unwrap();
        assert_eq!(result.rejected_distance_constraints, 0);
        assert_eq!(result.host_guest_distance_windows.len(), 2);
        let frames = read_xyz(&output, None).unwrap();
        assert!(frames[0]
            .comment
            .contains("genmer_host_guest_distance_windows='0.500000-1.000000, 1.900000-2.100000'"));
        let report_text = fs::read_to_string(&report).unwrap();
        assert!(report_text
            .contains("host_guest_distance_windows: 0.500000-1.000000, 1.900000-2.100000"));

        let _ = fs::remove_file(host);
        let _ = fs::remove_file(guest);
        let _ = fs::remove_file(output);
        let _ = fs::remove_file(report);
    }

    #[test]
    fn genmer_rejects_host_guest_distance_multi_window_misses() {
        let host = temp_path("genmer-host-guest-multi-window-reject-host.xyz");
        let guest = temp_path("genmer-host-guest-multi-window-reject-guest.xyz");
        let output = temp_path("genmer-host-guest-multi-window-reject-traj.xyz");
        fs::write(&host, chlorine_xyz()).unwrap();
        fs::write(&guest, hydrogen_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![
                GenmerFragment {
                    path: host.clone(),
                    copies: 1,
                },
                GenmerFragment {
                    path: guest.clone(),
                    copies: 1,
                },
            ],
            output_path: output.clone(),
            count: 1,
            seed: 13,
            box_size: 10.0,
            min_distance: 0.0,
            fixed_fragment: Some(1),
            placement_min_radius: Some(2.0),
            placement_max_radius: Some(2.0),
            host_guest_distance_windows: parse_genmer_distance_window_spec("0.5-1.0").unwrap(),
            max_attempts: Some(5),
            ..GenmerOptions::default()
        };
        let error = run_genmer(&options).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("accepted 0 of 1"));
        assert!(message.contains("rejected_distance_constraint=5"));
        assert!(!output.exists());

        let _ = fs::remove_file(host);
        let _ = fs::remove_file(guest);
    }

    #[test]
    fn genmer_can_filter_host_guest_centroid_distance_window() {
        let host = temp_path("genmer-host-guest-centroid-host.xyz");
        let guest = temp_path("genmer-host-guest-centroid-guest.xyz");
        let output = temp_path("genmer-host-guest-centroid-traj.xyz");
        let report = temp_path("genmer-host-guest-centroid-report.txt");
        fs::write(&host, chlorine_xyz()).unwrap();
        fs::write(&guest, hydrogen_pair_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![
                GenmerFragment {
                    path: host.clone(),
                    copies: 1,
                },
                GenmerFragment {
                    path: guest.clone(),
                    copies: 1,
                },
            ],
            output_path: output.clone(),
            report_path: Some(report.clone()),
            count: 1,
            seed: 41,
            box_size: 10.0,
            min_distance: 0.0,
            fixed_fragment: Some(1),
            placement_min_radius: Some(2.0),
            placement_max_radius: Some(2.0),
            host_guest_centroid_min_distance: Some(1.9),
            host_guest_centroid_max_distance: Some(2.1),
            host_guest_centroid_distance_windows: parse_genmer_distance_window_spec(
                "0.5-1.0,1.9-2.1",
            )
            .unwrap(),
            max_attempts: Some(10),
            ..GenmerOptions::default()
        };
        let result = run_genmer(&options).unwrap();
        assert_eq!(result.host_guest_centroid_min_distance, Some(1.9));
        assert_eq!(result.host_guest_centroid_max_distance, Some(2.1));
        assert_eq!(result.host_guest_centroid_distance_windows.len(), 2);
        assert_eq!(result.rejected_distance_constraints, 0);
        let frames = read_xyz(&output, None).unwrap();
        let guest_centroid = [
            (frames[0].atoms[1].x + frames[0].atoms[2].x) / 2.0,
            (frames[0].atoms[1].y + frames[0].atoms[2].y) / 2.0,
            (frames[0].atoms[1].z + frames[0].atoms[2].z) / 2.0,
        ];
        assert!((point_distance(point(&frames[0].atoms[0]), guest_centroid) - 2.0).abs() < 1.0e-10);
        assert!(frames[0]
            .comment
            .contains("genmer_host_guest_centroid_min_distance=1.900000"));
        assert!(frames[0]
            .comment
            .contains("genmer_host_guest_centroid_max_distance=2.100000"));
        assert!(frames[0].comment.contains(
            "genmer_host_guest_centroid_distance_windows='0.500000-1.000000, 1.900000-2.100000'"
        ));
        let report_text = fs::read_to_string(&report).unwrap();
        assert!(report_text.contains("host_guest_centroid_min_distance: 1.900000"));
        assert!(report_text.contains("host_guest_centroid_max_distance: 2.100000"));
        assert!(report_text.contains(
            "host_guest_centroid_distance_windows: 0.500000-1.000000, 1.900000-2.100000"
        ));

        let _ = fs::remove_file(host);
        let _ = fs::remove_file(guest);
        let _ = fs::remove_file(output);
        let _ = fs::remove_file(report);
    }

    #[test]
    fn genmer_can_filter_host_guest_centroid_distance_to_explicit_centers() {
        let guest = temp_path("genmer-host-guest-center-guest.xyz");
        let output = temp_path("genmer-host-guest-center-traj.xyz");
        let report = temp_path("genmer-host-guest-center-report.txt");
        fs::write(&guest, hydrogen_pair_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![GenmerFragment {
                path: guest.clone(),
                copies: 1,
            }],
            output_path: output.clone(),
            report_path: Some(report.clone()),
            count: 1,
            seed: 29,
            box_size: 12.0,
            min_distance: 0.0,
            placement_center: Some([10.0, 0.0, 0.0]),
            placement_min_radius: Some(0.0),
            placement_max_radius: Some(0.0),
            host_guest_centroid_distance_windows: parse_genmer_distance_window_spec("0.0-0.0")
                .unwrap(),
            host_guest_centers: parse_genmer_placement_centers_spec("0,0,0;10,0,0").unwrap(),
            max_attempts: Some(5),
            ..GenmerOptions::default()
        };
        let result = run_genmer(&options).unwrap();
        assert_eq!(result.host_guest_centers.len(), 2);
        let frames = read_xyz(&output, None).unwrap();
        assert!(frames[0].comment.contains(
            "genmer_host_guest_centers='0.000000,0.000000,0.000000; 10.000000,0.000000,0.000000'"
        ));
        let report_text = fs::read_to_string(&report).unwrap();
        assert!(report_text.contains(
            "host_guest_centers: 0.000000,0.000000,0.000000; 10.000000,0.000000,0.000000"
        ));

        let reject_options = GenmerOptions {
            host_guest_centers: parse_genmer_placement_centers_spec("0,0,0").unwrap(),
            report_path: None,
            output_path: temp_path("genmer-host-guest-center-reject.xyz"),
            ..options
        };
        let error = run_genmer(&reject_options).unwrap_err();
        assert!(error.to_string().contains("rejected_distance_constraint=5"));

        let _ = fs::remove_file(guest);
        let _ = fs::remove_file(output);
        let _ = fs::remove_file(report);
    }

    #[test]
    fn genmer_can_filter_host_guest_centroid_regions() {
        let guest = temp_path("genmer-host-guest-region-guest.xyz");
        let output = temp_path("genmer-host-guest-region-traj.xyz");
        let report = temp_path("genmer-host-guest-region-report.txt");
        fs::write(&guest, hydrogen_pair_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![GenmerFragment {
                path: guest.clone(),
                copies: 1,
            }],
            output_path: output.clone(),
            report_path: Some(report.clone()),
            count: 1,
            seed: 30,
            box_size: 12.0,
            min_distance: 0.0,
            placement_center: Some([0.0, 0.0, 2.0]),
            placement_min_radius: Some(0.0),
            placement_max_radius: Some(0.0),
            host_guest_regions: parse_genmer_centroid_region_spec("0,0,0:1.9-2.1; 10,0,0:0.0-0.5")
                .unwrap(),
            max_attempts: Some(5),
            ..GenmerOptions::default()
        };
        let result = run_genmer(&options).unwrap();
        assert_eq!(result.host_guest_regions.len(), 2);
        assert_eq!(result.region_diagnostics.host_guest_centroid_checked, 1);
        assert_eq!(result.region_diagnostics.host_guest_centroid_passed, 1);
        let frames = read_xyz(&output, None).unwrap();
        assert!(frames[0].comment.contains(
            "genmer_host_guest_regions='0.000000,0.000000,0.000000:1.900000-2.100000; 10.000000,0.000000,0.000000:0.000000-0.500000'"
        ));
        let report_text = fs::read_to_string(&report).unwrap();
        assert!(report_text.contains(
            "host_guest_regions: 0.000000,0.000000,0.000000:1.900000-2.100000; 10.000000,0.000000,0.000000:0.000000-0.500000"
        ));
        assert!(report_text.contains("host_guest_centroid_region_rejected: 0"));

        let reject_options = GenmerOptions {
            host_guest_regions: parse_genmer_centroid_region_spec("0,0,0:0.0-1.0").unwrap(),
            report_path: None,
            output_path: temp_path("genmer-host-guest-region-reject.xyz"),
            ..options
        };
        let error = run_genmer(&reject_options).unwrap_err();
        assert!(error.to_string().contains("rejected_distance_constraint=5"));
        assert!(error
            .to_string()
            .contains("host_guest_centroid_region_rejected=5"));

        let _ = fs::remove_file(guest);
        let _ = fs::remove_file(output);
        let _ = fs::remove_file(report);
    }

    #[test]
    fn genmer_acceptance_quota_limits_region_matches() {
        let guest = temp_path("genmer-quota-guest.xyz");
        let output = temp_path("genmer-quota-output.xyz");
        fs::write(&guest, hydrogen_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![GenmerFragment {
                path: guest.clone(),
                copies: 1,
            }],
            output_path: output.clone(),
            count: 2,
            seed: 33,
            box_size: 4.0,
            min_distance: 0.0,
            host_guest_regions: parse_genmer_centroid_region_spec("0,0,0:0.0-100.0").unwrap(),
            acceptance_quotas: parse_genmer_acceptance_quota_spec("region:1=1").unwrap(),
            max_attempts: Some(5),
            ..GenmerOptions::default()
        };
        let error = run_genmer(&options).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("accepted 1 of 2"));
        assert!(message.contains("rejected_quota_constraint=4"));
        assert!(message.contains("adaptive_hints="));
        assert!(message.contains("loosen --acceptance-quota"));
        let _ = fs::remove_file(guest);
        let _ = fs::remove_file(output);
    }

    #[test]
    fn genmer_allow_partial_writes_accepted_frames() {
        let guest = temp_path("genmer-partial-guest.xyz");
        let output = temp_path("genmer-partial-output.xyz");
        let report = temp_path("genmer-partial-report.txt");
        fs::write(&guest, hydrogen_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![GenmerFragment {
                path: guest.clone(),
                copies: 1,
            }],
            output_path: output.clone(),
            report_path: Some(report.clone()),
            count: 2,
            seed: 35,
            box_size: 4.0,
            min_distance: 0.0,
            host_guest_regions: parse_genmer_centroid_region_spec("0,0,0:0.0-100.0").unwrap(),
            acceptance_quotas: parse_genmer_acceptance_quota_spec("region:1=1").unwrap(),
            max_attempts: Some(5),
            allow_partial: true,
            ..GenmerOptions::default()
        };
        let result = run_genmer(&options).unwrap();
        assert!(result.partial);
        assert!(result.allow_partial);
        assert_eq!(result.requested_count, 2);
        assert_eq!(result.frame_count, 1);
        assert_eq!(read_xyz(&output, None).unwrap().len(), 1);
        let report_text = fs::read_to_string(&report).unwrap();
        assert!(report_text.contains("partial_output: true"));
        assert!(report_text.contains("allow_partial: true"));

        let _ = fs::remove_file(guest);
        let _ = fs::remove_file(output);
        let _ = fs::remove_file(report);
    }

    #[test]
    fn genmer_region_requirements_require_per_frame_occupancy() {
        let guest = temp_path("genmer-region-requirement-guest.xyz");
        let output = temp_path("genmer-region-requirement-output.xyz");
        let report = temp_path("genmer-region-requirement-report.txt");
        fs::write(&guest, hydrogen_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![GenmerFragment {
                path: guest.clone(),
                copies: 1,
            }],
            output_path: output.clone(),
            report_path: Some(report.clone()),
            count: 1,
            seed: 34,
            box_size: 4.0,
            min_distance: 0.0,
            host_guest_regions: parse_genmer_centroid_region_spec("0,0,0:0.0-100.0").unwrap(),
            host_guest_region_labels: parse_genmer_region_label_spec("1:pocket").unwrap(),
            host_guest_region_requirements: parse_genmer_region_requirement_spec("site:pocket=1")
                .unwrap(),
            max_attempts: Some(5),
            ..GenmerOptions::default()
        };
        let result = run_genmer(&options).unwrap();
        assert_eq!(result.host_guest_region_requirements.len(), 1);
        assert_eq!(
            result
                .region_diagnostics
                .host_guest_region_requirement_rejected,
            0
        );
        let frames = read_xyz(&output, None).unwrap();
        assert!(frames[0]
            .comment
            .contains("genmer_host_guest_region_requirements='site:pocket=1'"));
        let report_text = fs::read_to_string(&report).unwrap();
        assert!(report_text.contains("host_guest_region_requirements: site:pocket=1"));

        let reject_options = GenmerOptions {
            host_guest_region_requirements: parse_genmer_region_requirement_spec("site:pocket=2")
                .unwrap(),
            report_path: None,
            output_path: temp_path("genmer-region-requirement-reject.xyz"),
            ..options
        };
        let error = run_genmer(&reject_options).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("rejected_distance_constraint=5"));
        assert!(message.contains("host_guest_region_requirement_rejected=5"));

        let _ = fs::remove_file(guest);
        let _ = fs::remove_file(output);
        let _ = fs::remove_file(report);
    }

    #[test]
    fn genmer_adaptive_attempt_hints_report_dominant_rejections() {
        let hints = genmer_adaptive_attempt_hints(GenmerAttemptStats {
            requested_count: 3,
            accepted_count: 1,
            attempts: 10,
            rejected_collisions: 6,
            rejected_distance_constraints: 0,
            rejected_quota_constraints: 0,
            rejected_pair_distance_constraints: 0,
            rejected_pair_centroid_distance_constraints: 0,
            rejected_geometry_duplicates: 0,
        });
        assert!(hints
            .iter()
            .any(|hint| hint.contains("increase --max-attempts")));
        assert!(hints.iter().any(|hint| hint.contains("--box-size")));
    }

    #[test]
    fn genmer_can_filter_host_guest_axis_and_plane_regions() {
        let guest = temp_path("genmer-host-guest-axis-guest.xyz");
        let output = temp_path("genmer-host-guest-axis-traj.xyz");
        let report = temp_path("genmer-host-guest-axis-report.txt");
        fs::write(&guest, hydrogen_pair_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![GenmerFragment {
                path: guest.clone(),
                copies: 1,
            }],
            output_path: output.clone(),
            report_path: Some(report.clone()),
            count: 1,
            seed: 31,
            box_size: 12.0,
            min_distance: 0.0,
            placement_center: Some([0.0, 0.0, 2.0]),
            placement_min_radius: Some(0.0),
            placement_max_radius: Some(0.0),
            host_guest_centers: parse_genmer_placement_centers_spec("0,0,0").unwrap(),
            host_guest_axis: Some([0.0, 0.0, 1.0]),
            host_guest_axis_min_projection: Some(1.9),
            host_guest_axis_max_projection: Some(2.1),
            host_guest_axis_max_radius: Some(0.01),
            host_guest_plane_normal: Some([0.0, 0.0, 1.0]),
            host_guest_plane_side: Some(GenmerPlaneSide::Positive),
            max_attempts: Some(5),
            ..GenmerOptions::default()
        };
        let result = run_genmer(&options).unwrap();
        assert_eq!(result.host_guest_axis, Some([0.0, 0.0, 1.0]));
        assert_eq!(
            result.host_guest_plane_side,
            Some(GenmerPlaneSide::Positive)
        );
        assert_eq!(result.region_diagnostics.host_guest_region_checked, 1);
        assert_eq!(result.region_diagnostics.host_guest_region_passed, 1);
        assert_eq!(result.region_diagnostics.host_guest_region_rejected(), 0);
        let frames = read_xyz(&output, None).unwrap();
        assert!(frames[0]
            .comment
            .contains("genmer_host_guest_axis='0.000000,0.000000,1.000000'"));
        assert!(frames[0]
            .comment
            .contains("genmer_host_guest_axis_min_projection=1.900000"));
        assert!(frames[0]
            .comment
            .contains("genmer_host_guest_axis_max_radius=0.010000"));
        assert!(frames[0]
            .comment
            .contains("genmer_host_guest_plane_side=positive"));
        let report_text = fs::read_to_string(&report).unwrap();
        assert!(report_text.contains("host_guest_axis: 0.000000,0.000000,1.000000"));
        assert!(report_text.contains("host_guest_plane_side: positive"));
        assert!(report_text.contains("host_guest_region_checked: 1"));
        assert!(report_text.contains("host_guest_region_passed: 1"));
        assert!(report_text.contains("host_guest_region_plane_side_rejected: 0"));

        let reject_options = GenmerOptions {
            host_guest_plane_side: Some(GenmerPlaneSide::Negative),
            report_path: None,
            output_path: temp_path("genmer-host-guest-axis-reject.xyz"),
            ..options
        };
        let error = run_genmer(&reject_options).unwrap_err();
        assert!(error.to_string().contains("rejected_distance_constraint=5"));
        assert!(error
            .to_string()
            .contains("host_guest_region_plane_side_rejected=5"));

        let _ = fs::remove_file(guest);
        let _ = fs::remove_file(output);
        let _ = fs::remove_file(report);
    }

    #[test]
    fn genmer_rejects_host_guest_centroid_distance_window_misses() {
        let host = temp_path("genmer-host-guest-centroid-reject-host.xyz");
        let guest = temp_path("genmer-host-guest-centroid-reject-guest.xyz");
        let output = temp_path("genmer-host-guest-centroid-reject-traj.xyz");
        fs::write(&host, chlorine_xyz()).unwrap();
        fs::write(&guest, hydrogen_pair_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![
                GenmerFragment {
                    path: host.clone(),
                    copies: 1,
                },
                GenmerFragment {
                    path: guest.clone(),
                    copies: 1,
                },
            ],
            output_path: output.clone(),
            count: 1,
            seed: 41,
            box_size: 10.0,
            min_distance: 0.0,
            fixed_fragment: Some(1),
            placement_min_radius: Some(2.0),
            placement_max_radius: Some(2.0),
            host_guest_centroid_max_distance: Some(1.0),
            max_attempts: Some(5),
            ..GenmerOptions::default()
        };
        let error = run_genmer(&options).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("accepted 0 of 1"));
        assert!(message.contains("rejected_distance_constraint=5"));
        assert!(!output.exists());

        let _ = fs::remove_file(host);
        let _ = fs::remove_file(guest);
    }

    #[test]
    fn genmer_can_select_host_guest_fragments() {
        let host_a = temp_path("genmer-host-guest-selector-host-a.xyz");
        let host_b = temp_path("genmer-host-guest-selector-host-b.xyz");
        let guest = temp_path("genmer-host-guest-selector-guest.xyz");
        let output = temp_path("genmer-host-guest-selector-traj.xyz");
        let report = temp_path("genmer-host-guest-selector-report.txt");
        fs::write(&host_a, "1\n0 1\nCl 0.0 0.0 0.0\n").unwrap();
        fs::write(&host_b, "1\n0 1\nCl 10.0 0.0 0.0\n").unwrap();
        fs::write(&guest, hydrogen_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![
                GenmerFragment {
                    path: host_a.clone(),
                    copies: 1,
                },
                GenmerFragment {
                    path: host_b.clone(),
                    copies: 1,
                },
                GenmerFragment {
                    path: guest.clone(),
                    copies: 1,
                },
            ],
            output_path: output.clone(),
            report_path: Some(report.clone()),
            count: 1,
            seed: 23,
            box_size: 12.0,
            min_distance: 0.0,
            fixed_fragments: vec![1, 2],
            placement_center: Some([0.0, 0.0, 0.0]),
            placement_min_radius: Some(2.0),
            placement_max_radius: Some(2.0),
            host_guest_max_distance: Some(3.0),
            host_guest_host_fragments: vec![1],
            host_guest_guest_fragments: vec![3],
            max_attempts: Some(10),
            ..GenmerOptions::default()
        };
        let result = run_genmer(&options).unwrap();
        assert_eq!(result.host_guest_host_fragments, vec![1]);
        assert_eq!(result.host_guest_guest_fragments, vec![3]);
        assert_eq!(result.rejected_distance_constraints, 0);
        let frames = read_xyz(&output, None).unwrap();
        assert!(frames[0].comment.contains("genmer_host_guest_hosts='1'"));
        assert!(frames[0].comment.contains("genmer_host_guest_guests='3'"));
        let report_text = fs::read_to_string(&report).unwrap();
        assert!(report_text.contains("host_guest_hosts: 1"));
        assert!(report_text.contains("host_guest_guests: 3"));

        let _ = fs::remove_file(host_a);
        let _ = fs::remove_file(host_b);
        let _ = fs::remove_file(guest);
        let _ = fs::remove_file(output);
        let _ = fs::remove_file(report);
    }

    #[test]
    fn genmer_rejects_selected_host_guest_distance_misses() {
        let host_a = temp_path("genmer-host-guest-selector-reject-host-a.xyz");
        let host_b = temp_path("genmer-host-guest-selector-reject-host-b.xyz");
        let guest = temp_path("genmer-host-guest-selector-reject-guest.xyz");
        let output = temp_path("genmer-host-guest-selector-reject-traj.xyz");
        fs::write(&host_a, "1\n0 1\nCl 0.0 0.0 0.0\n").unwrap();
        fs::write(&host_b, "1\n0 1\nCl 10.0 0.0 0.0\n").unwrap();
        fs::write(&guest, hydrogen_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![
                GenmerFragment {
                    path: host_a.clone(),
                    copies: 1,
                },
                GenmerFragment {
                    path: host_b.clone(),
                    copies: 1,
                },
                GenmerFragment {
                    path: guest.clone(),
                    copies: 1,
                },
            ],
            output_path: output.clone(),
            count: 1,
            seed: 23,
            box_size: 12.0,
            min_distance: 0.0,
            fixed_fragments: vec![1, 2],
            placement_center: Some([0.0, 0.0, 0.0]),
            placement_min_radius: Some(2.0),
            placement_max_radius: Some(2.0),
            host_guest_max_distance: Some(3.0),
            host_guest_host_fragments: vec![2],
            host_guest_guest_fragments: vec![3],
            max_attempts: Some(5),
            ..GenmerOptions::default()
        };
        let error = run_genmer(&options).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("accepted 0 of 1"));
        assert!(message.contains("rejected_distance_constraint=5"));
        assert!(!output.exists());

        let _ = fs::remove_file(host_a);
        let _ = fs::remove_file(host_b);
        let _ = fs::remove_file(guest);
    }

    #[test]
    fn genmer_rejects_invalid_host_guest_selectors() {
        let host = temp_path("genmer-host-guest-invalid-host.xyz");
        let guest = temp_path("genmer-host-guest-invalid-guest.xyz");
        fs::write(&host, chlorine_xyz()).unwrap();
        fs::write(&guest, hydrogen_xyz()).unwrap();
        let base = GenmerOptions {
            fragments: vec![
                GenmerFragment {
                    path: host.clone(),
                    copies: 1,
                },
                GenmerFragment {
                    path: guest.clone(),
                    copies: 1,
                },
            ],
            fixed_fragment: Some(1),
            host_guest_max_distance: Some(3.0),
            ..GenmerOptions::default()
        };
        let host_error = run_genmer(&GenmerOptions {
            host_guest_host_fragments: vec![2],
            ..base.clone()
        })
        .unwrap_err()
        .to_string();
        assert!(host_error.contains("must also be listed as a fixed fragment"));

        let guest_error = run_genmer(&GenmerOptions {
            host_guest_guest_fragments: vec![1],
            ..base
        })
        .unwrap_err()
        .to_string();
        assert!(guest_error.contains("must be a non-fixed fragment type"));

        let _ = fs::remove_file(host);
        let _ = fs::remove_file(guest);
    }

    #[test]
    fn genmer_can_filter_pair_distance_windows() {
        let host = temp_path("genmer-pair-window-host.xyz");
        let guest = temp_path("genmer-pair-window-guest.xyz");
        let output = temp_path("genmer-pair-window-traj.xyz");
        let report = temp_path("genmer-pair-window-report.txt");
        fs::write(&host, chlorine_xyz()).unwrap();
        fs::write(&guest, hydrogen_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![
                GenmerFragment {
                    path: host.clone(),
                    copies: 1,
                },
                GenmerFragment {
                    path: guest.clone(),
                    copies: 1,
                },
            ],
            output_path: output.clone(),
            report_path: Some(report.clone()),
            count: 1,
            seed: 29,
            box_size: 10.0,
            min_distance: 0.0,
            fixed_fragment: Some(1),
            placement_min_radius: Some(2.0),
            placement_max_radius: Some(2.0),
            pair_min_distances: parse_genmer_pair_distance_spec("1-2:1.9").unwrap(),
            pair_max_distances: parse_genmer_pair_distance_spec("1-2:2.1").unwrap(),
            max_attempts: Some(10),
            ..GenmerOptions::default()
        };
        let result = run_genmer(&options).unwrap();
        assert_eq!(result.rejected_pair_distance_constraints, 0);
        let frames = read_xyz(&output, None).unwrap();
        assert!(frames[0]
            .comment
            .contains("genmer_pair_min_distances='1-2:1.900000'"));
        assert!(frames[0]
            .comment
            .contains("genmer_pair_max_distances='1-2:2.100000'"));
        let report_text = fs::read_to_string(&report).unwrap();
        assert!(report_text.contains("pair_min_distances: 1-2:1.900000"));
        assert!(report_text.contains("pair_max_distances: 1-2:2.100000"));
        assert!(report_text.contains("pair_distance_rejected: 0"));

        let _ = fs::remove_file(host);
        let _ = fs::remove_file(guest);
        let _ = fs::remove_file(output);
        let _ = fs::remove_file(report);
    }

    #[test]
    fn genmer_rejects_pair_distance_window_misses() {
        let host = temp_path("genmer-pair-window-reject-host.xyz");
        let guest = temp_path("genmer-pair-window-reject-guest.xyz");
        let output = temp_path("genmer-pair-window-reject-traj.xyz");
        fs::write(&host, chlorine_xyz()).unwrap();
        fs::write(&guest, hydrogen_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![
                GenmerFragment {
                    path: host.clone(),
                    copies: 1,
                },
                GenmerFragment {
                    path: guest.clone(),
                    copies: 1,
                },
            ],
            output_path: output.clone(),
            count: 1,
            seed: 29,
            box_size: 10.0,
            min_distance: 0.0,
            fixed_fragment: Some(1),
            placement_min_radius: Some(2.0),
            placement_max_radius: Some(2.0),
            pair_max_distances: parse_genmer_pair_distance_spec("1-2:1.0").unwrap(),
            max_attempts: Some(5),
            ..GenmerOptions::default()
        };
        let error = run_genmer(&options).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("accepted 0 of 1"));
        assert!(message.contains("rejected_pair_distance_constraint=5"));
        assert!(message.contains("pair_distance_max_rejected=5"));
        assert!(!output.exists());

        let _ = fs::remove_file(host);
        let _ = fs::remove_file(guest);
    }

    #[test]
    fn genmer_can_filter_pair_distance_multi_windows() {
        let host = temp_path("genmer-pair-multi-window-host.xyz");
        let guest = temp_path("genmer-pair-multi-window-guest.xyz");
        let output = temp_path("genmer-pair-multi-window-traj.xyz");
        let report = temp_path("genmer-pair-multi-window-report.txt");
        fs::write(&host, chlorine_xyz()).unwrap();
        fs::write(&guest, hydrogen_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![
                GenmerFragment {
                    path: host.clone(),
                    copies: 1,
                },
                GenmerFragment {
                    path: guest.clone(),
                    copies: 1,
                },
            ],
            output_path: output.clone(),
            report_path: Some(report.clone()),
            count: 1,
            seed: 29,
            box_size: 10.0,
            min_distance: 0.0,
            fixed_fragment: Some(1),
            placement_min_radius: Some(2.0),
            placement_max_radius: Some(2.0),
            pair_distance_windows: parse_genmer_pair_distance_window_spec(
                "1-2:0.5-1.0,1-2:1.9-2.1",
            )
            .unwrap(),
            max_attempts: Some(10),
            ..GenmerOptions::default()
        };
        let result = run_genmer(&options).unwrap();
        assert_eq!(result.rejected_pair_distance_constraints, 0);
        assert_eq!(result.pair_distance_windows.len(), 2);
        let frames = read_xyz(&output, None).unwrap();
        assert!(frames[0].comment.contains(
            "genmer_pair_distance_windows='1-2:0.500000-1.000000, 1-2:1.900000-2.100000'"
        ));
        let report_text = fs::read_to_string(&report).unwrap();
        assert!(report_text
            .contains("pair_distance_windows: 1-2:0.500000-1.000000, 1-2:1.900000-2.100000"));

        let _ = fs::remove_file(host);
        let _ = fs::remove_file(guest);
        let _ = fs::remove_file(output);
        let _ = fs::remove_file(report);
    }

    #[test]
    fn genmer_rejects_pair_distance_multi_window_misses() {
        let host = temp_path("genmer-pair-multi-window-reject-host.xyz");
        let guest = temp_path("genmer-pair-multi-window-reject-guest.xyz");
        let output = temp_path("genmer-pair-multi-window-reject-traj.xyz");
        fs::write(&host, chlorine_xyz()).unwrap();
        fs::write(&guest, hydrogen_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![
                GenmerFragment {
                    path: host.clone(),
                    copies: 1,
                },
                GenmerFragment {
                    path: guest.clone(),
                    copies: 1,
                },
            ],
            output_path: output.clone(),
            count: 1,
            seed: 29,
            box_size: 10.0,
            min_distance: 0.0,
            fixed_fragment: Some(1),
            placement_min_radius: Some(2.0),
            placement_max_radius: Some(2.0),
            pair_distance_windows: parse_genmer_pair_distance_window_spec("1-2:0.5-1.0").unwrap(),
            max_attempts: Some(5),
            ..GenmerOptions::default()
        };
        let error = run_genmer(&options).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("accepted 0 of 1"));
        assert!(message.contains("rejected_pair_distance_constraint=5"));
        assert!(message.contains("pair_distance_window_rejected=5"));
        assert!(!output.exists());

        let _ = fs::remove_file(host);
        let _ = fs::remove_file(guest);
    }

    #[test]
    fn genmer_can_filter_pair_centroid_distance_windows() {
        let host = temp_path("genmer-pair-centroid-host.xyz");
        let guest = temp_path("genmer-pair-centroid-guest.xyz");
        let output = temp_path("genmer-pair-centroid-traj.xyz");
        let report = temp_path("genmer-pair-centroid-report.txt");
        fs::write(&host, chlorine_xyz()).unwrap();
        fs::write(&guest, hydrogen_pair_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![
                GenmerFragment {
                    path: host.clone(),
                    copies: 1,
                },
                GenmerFragment {
                    path: guest.clone(),
                    copies: 1,
                },
            ],
            output_path: output.clone(),
            report_path: Some(report.clone()),
            count: 1,
            seed: 41,
            box_size: 10.0,
            min_distance: 0.0,
            fixed_fragment: Some(1),
            placement_min_radius: Some(2.0),
            placement_max_radius: Some(2.0),
            pair_centroid_min_distances: parse_genmer_pair_distance_spec("1-2:1.9").unwrap(),
            pair_centroid_max_distances: parse_genmer_pair_distance_spec("1-2:2.1").unwrap(),
            max_attempts: Some(10),
            ..GenmerOptions::default()
        };
        let result = run_genmer(&options).unwrap();
        assert_eq!(result.rejected_pair_centroid_distance_constraints, 0);
        let frames = read_xyz(&output, None).unwrap();
        let guest_centroid = [
            (frames[0].atoms[1].x + frames[0].atoms[2].x) / 2.0,
            (frames[0].atoms[1].y + frames[0].atoms[2].y) / 2.0,
            (frames[0].atoms[1].z + frames[0].atoms[2].z) / 2.0,
        ];
        assert!((point_distance(point(&frames[0].atoms[0]), guest_centroid) - 2.0).abs() < 1.0e-10);
        assert!(frames[0]
            .comment
            .contains("genmer_pair_centroid_min_distances='1-2:1.900000'"));
        assert!(frames[0]
            .comment
            .contains("genmer_pair_centroid_max_distances='1-2:2.100000'"));
        let report_text = fs::read_to_string(&report).unwrap();
        assert!(report_text.contains("pair_centroid_min_distances: 1-2:1.900000"));
        assert!(report_text.contains("pair_centroid_max_distances: 1-2:2.100000"));

        let _ = fs::remove_file(host);
        let _ = fs::remove_file(guest);
        let _ = fs::remove_file(output);
        let _ = fs::remove_file(report);
    }

    #[test]
    fn genmer_rejects_pair_centroid_distance_window_misses() {
        let host = temp_path("genmer-pair-centroid-reject-host.xyz");
        let guest = temp_path("genmer-pair-centroid-reject-guest.xyz");
        let output = temp_path("genmer-pair-centroid-reject-traj.xyz");
        fs::write(&host, chlorine_xyz()).unwrap();
        fs::write(&guest, hydrogen_pair_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![
                GenmerFragment {
                    path: host.clone(),
                    copies: 1,
                },
                GenmerFragment {
                    path: guest.clone(),
                    copies: 1,
                },
            ],
            output_path: output.clone(),
            count: 1,
            seed: 41,
            box_size: 10.0,
            min_distance: 0.0,
            fixed_fragment: Some(1),
            placement_min_radius: Some(2.0),
            placement_max_radius: Some(2.0),
            pair_centroid_max_distances: parse_genmer_pair_distance_spec("1-2:1.0").unwrap(),
            max_attempts: Some(5),
            ..GenmerOptions::default()
        };
        let error = run_genmer(&options).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("accepted 0 of 1"));
        assert!(message.contains("rejected_pair_centroid_distance_constraint=5"));
        assert!(message.contains("pair_centroid_max_rejected=5"));
        assert!(!output.exists());

        let _ = fs::remove_file(host);
        let _ = fs::remove_file(guest);
    }

    #[test]
    fn genmer_can_filter_pair_centroid_distance_multi_windows() {
        let host = temp_path("genmer-pair-centroid-multi-host.xyz");
        let guest = temp_path("genmer-pair-centroid-multi-guest.xyz");
        let output = temp_path("genmer-pair-centroid-multi-traj.xyz");
        let report = temp_path("genmer-pair-centroid-multi-report.txt");
        fs::write(&host, chlorine_xyz()).unwrap();
        fs::write(&guest, hydrogen_pair_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![
                GenmerFragment {
                    path: host.clone(),
                    copies: 1,
                },
                GenmerFragment {
                    path: guest.clone(),
                    copies: 1,
                },
            ],
            output_path: output.clone(),
            report_path: Some(report.clone()),
            count: 1,
            seed: 41,
            box_size: 10.0,
            min_distance: 0.0,
            fixed_fragment: Some(1),
            placement_min_radius: Some(2.0),
            placement_max_radius: Some(2.0),
            pair_centroid_distance_windows: parse_genmer_pair_distance_window_spec(
                "1-2:0.5-1.0,1-2:1.9-2.1",
            )
            .unwrap(),
            max_attempts: Some(10),
            ..GenmerOptions::default()
        };
        let result = run_genmer(&options).unwrap();
        assert_eq!(result.rejected_pair_centroid_distance_constraints, 0);
        assert_eq!(result.pair_centroid_distance_windows.len(), 2);
        let frames = read_xyz(&output, None).unwrap();
        assert!(frames[0].comment.contains(
            "genmer_pair_centroid_distance_windows='1-2:0.500000-1.000000, 1-2:1.900000-2.100000'"
        ));
        let report_text = fs::read_to_string(&report).unwrap();
        assert!(report_text.contains(
            "pair_centroid_distance_windows: 1-2:0.500000-1.000000, 1-2:1.900000-2.100000"
        ));

        let _ = fs::remove_file(host);
        let _ = fs::remove_file(guest);
        let _ = fs::remove_file(output);
        let _ = fs::remove_file(report);
    }

    #[test]
    fn genmer_rejects_missing_fragments() {
        let error = run_genmer(&GenmerOptions::default()).unwrap_err();
        assert!(error
            .to_string()
            .contains("requires at least one --fragment"));
    }

    #[test]
    fn genmer_rejects_multi_copy_fixed_fragments() {
        let host = temp_path("genmer-fixed-multi-copy-host.xyz");
        fs::write(&host, chlorine_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![GenmerFragment {
                path: host.clone(),
                copies: 2,
            }],
            fixed_fragment: Some(1),
            ..GenmerOptions::default()
        };
        let error = run_genmer(&options).unwrap_err();
        assert!(error
            .to_string()
            .contains("requires that fragment to have exactly one copy"));
        let _ = fs::remove_file(host);
    }

    #[test]
    fn genmer_rejects_same_type_pair_distance_without_two_copies() {
        let hydrogen = temp_path("genmer-pair-same-type-h.xyz");
        fs::write(&hydrogen, hydrogen_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![GenmerFragment {
                path: hydrogen.clone(),
                copies: 1,
            }],
            pair_max_distances: parse_genmer_pair_distance_spec("1-1:2.0").unwrap(),
            ..GenmerOptions::default()
        };
        let error = run_genmer(&options).unwrap_err();
        assert!(error
            .to_string()
            .contains("requires fragment 1 to have at least two copies"));
        let _ = fs::remove_file(hydrogen);
    }

    #[test]
    fn genmer_can_reject_distance_fingerprint_duplicates() {
        let hydrogen = temp_path("genmer-dedup-h.xyz");
        let output = temp_path("genmer-dedup-traj.xyz");
        fs::write(&hydrogen, hydrogen_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![GenmerFragment {
                path: hydrogen.clone(),
                copies: 1,
            }],
            output_path: output.clone(),
            count: 2,
            seed: 1,
            box_size: 4.0,
            min_distance: 0.0,
            dedup_threshold: Some(1.0e-6),
            max_attempts: Some(5),
            dry_run: false,
            ..GenmerOptions::default()
        };
        let error = run_genmer(&options).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("accepted 1 of 2"));
        assert!(message.contains("rejected_geometry_duplicate=4"));
        assert!(!output.exists());
        let _ = fs::remove_file(hydrogen);
    }

    #[test]
    fn genmer_fragment_dedup_mode_keeps_fragment_type_partitions() {
        let left = Frame {
            atoms: vec![
                Atom {
                    symbol: "H".to_string(),
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                    extra: Vec::new(),
                },
                Atom {
                    symbol: "He".to_string(),
                    x: 1.0,
                    y: 0.0,
                    z: 0.0,
                    extra: Vec::new(),
                },
                Atom {
                    symbol: "Li".to_string(),
                    x: 3.0,
                    y: 0.0,
                    z: 0.0,
                    extra: Vec::new(),
                },
            ],
            comment: String::new(),
            source_index: 0,
            energy_hartree: None,
            energy_key: None,
            charge: None,
            multiplicity: None,
            metadata: HashMap::new(),
        };
        let mut right = left.clone();
        right.atoms[1].x = 2.0;

        assert_eq!(distance_fingerprint(&left), distance_fingerprint(&right));
        let fragment_types = [1, 2, 3];
        assert_ne!(
            fragment_type_distance_fingerprint(&left, &fragment_types),
            fragment_type_distance_fingerprint(&right, &fragment_types)
        );
    }

    #[test]
    fn genmer_fragment_labels_make_dedup_types_equivalent() {
        let left = GenmerCandidate {
            frame: Frame {
                atoms: vec![
                    Atom {
                        symbol: "H".to_string(),
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                        extra: Vec::new(),
                    },
                    Atom {
                        symbol: "H".to_string(),
                        x: 1.0,
                        y: 0.0,
                        z: 0.0,
                        extra: Vec::new(),
                    },
                    Atom {
                        symbol: "Cl".to_string(),
                        x: 10.0,
                        y: 0.0,
                        z: 0.0,
                        extra: Vec::new(),
                    },
                    Atom {
                        symbol: "Cl".to_string(),
                        x: 12.0,
                        y: 0.0,
                        z: 0.0,
                        extra: Vec::new(),
                    },
                ],
                comment: String::new(),
                source_index: 0,
                energy_hartree: None,
                energy_key: None,
                charge: None,
                multiplicity: None,
                metadata: HashMap::new(),
            },
            fragment_ids: vec![1, 1, 2, 2],
            fragment_type_ids: vec![1, 1, 2, 2],
        };
        let mut right = left.clone();
        right.frame.atoms[0].x = 10.0;
        right.frame.atoms[1].x = 12.0;
        right.frame.atoms[2].x = 0.0;
        right.frame.atoms[3].x = 1.0;
        let fragment_options = GenmerOptions {
            dedup_mode: GenmerDedupMode::Fragment,
            ..GenmerOptions::default()
        };
        let labeled_fragment_options = GenmerOptions {
            dedup_mode: GenmerDedupMode::Fragment,
            fragment_labels: parse_genmer_fragment_label_spec("1:eq,2:eq").unwrap(),
            ..GenmerOptions::default()
        };
        let labeled_centroid_options = GenmerOptions {
            dedup_mode: GenmerDedupMode::Centroid,
            fragment_labels: parse_genmer_fragment_label_spec("1:eq,2:eq").unwrap(),
            ..GenmerOptions::default()
        };

        assert_ne!(
            genmer_distance_fingerprint(&left, &fragment_options),
            genmer_distance_fingerprint(&right, &fragment_options)
        );
        assert_eq!(
            genmer_distance_fingerprint(&left, &labeled_fragment_options),
            genmer_distance_fingerprint(&right, &labeled_fragment_options)
        );
        assert_eq!(
            genmer_distance_fingerprint(&left, &labeled_centroid_options),
            genmer_distance_fingerprint(&right, &labeled_centroid_options)
        );
    }

    #[test]
    fn genmer_symmetry_dedup_uses_copy_pair_signatures() {
        let vertical = GenmerCandidate {
            frame: Frame {
                atoms: vec![
                    Atom {
                        symbol: "H".to_string(),
                        x: -0.5,
                        y: 0.0,
                        z: 0.0,
                        extra: Vec::new(),
                    },
                    Atom {
                        symbol: "H".to_string(),
                        x: 0.5,
                        y: 0.0,
                        z: 0.0,
                        extra: Vec::new(),
                    },
                    Atom {
                        symbol: "Cl".to_string(),
                        x: 5.0,
                        y: -0.5,
                        z: 0.0,
                        extra: Vec::new(),
                    },
                    Atom {
                        symbol: "Cl".to_string(),
                        x: 5.0,
                        y: 0.5,
                        z: 0.0,
                        extra: Vec::new(),
                    },
                ],
                comment: String::new(),
                source_index: 0,
                energy_hartree: None,
                energy_key: None,
                charge: None,
                multiplicity: None,
                metadata: HashMap::new(),
            },
            fragment_ids: vec![1, 1, 2, 2],
            fragment_type_ids: vec![1, 1, 2, 2],
        };
        let mut atom_order_swapped = vertical.clone();
        atom_order_swapped.frame.atoms.swap(2, 3);
        let mut horizontal = vertical.clone();
        horizontal.frame.atoms[2].x = 4.5;
        horizontal.frame.atoms[2].y = 0.0;
        horizontal.frame.atoms[3].x = 5.5;
        horizontal.frame.atoms[3].y = 0.0;
        let centroid_options = GenmerOptions {
            dedup_mode: GenmerDedupMode::Centroid,
            ..GenmerOptions::default()
        };
        let symmetry_options = GenmerOptions {
            dedup_mode: GenmerDedupMode::Symmetry,
            ..GenmerOptions::default()
        };

        assert_eq!(
            genmer_distance_fingerprint(&vertical, &centroid_options),
            genmer_distance_fingerprint(&horizontal, &centroid_options)
        );
        assert_eq!(
            genmer_distance_fingerprint(&vertical, &symmetry_options),
            genmer_distance_fingerprint(&atom_order_swapped, &symmetry_options)
        );
        assert_ne!(
            genmer_distance_fingerprint(&vertical, &symmetry_options),
            genmer_distance_fingerprint(&horizontal, &symmetry_options)
        );
    }

    #[test]
    fn genmer_shape_dedup_is_element_aware_without_atom_order_sensitivity() {
        let base = GenmerCandidate {
            frame: Frame {
                atoms: vec![
                    Atom {
                        symbol: "C".to_string(),
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                        extra: Vec::new(),
                    },
                    Atom {
                        symbol: "Cl".to_string(),
                        x: 4.0,
                        y: 0.0,
                        z: 0.0,
                        extra: Vec::new(),
                    },
                    Atom {
                        symbol: "Br".to_string(),
                        x: 6.0,
                        y: 0.0,
                        z: 0.0,
                        extra: Vec::new(),
                    },
                ],
                comment: String::new(),
                source_index: 0,
                energy_hartree: None,
                energy_key: None,
                charge: None,
                multiplicity: None,
                metadata: HashMap::new(),
            },
            fragment_ids: vec![1, 2, 2],
            fragment_type_ids: vec![1, 2, 2],
        };
        let mut atom_order_swapped = base.clone();
        atom_order_swapped.frame.atoms.swap(1, 2);
        let mut element_positions_swapped = base.clone();
        element_positions_swapped.frame.atoms[1].symbol = "Br".to_string();
        element_positions_swapped.frame.atoms[2].symbol = "Cl".to_string();

        let symmetry_options = GenmerOptions {
            dedup_mode: GenmerDedupMode::Symmetry,
            ..GenmerOptions::default()
        };
        let shape_options = GenmerOptions {
            dedup_mode: GenmerDedupMode::Shape,
            ..GenmerOptions::default()
        };

        assert_eq!(
            genmer_distance_fingerprint(&base, &symmetry_options),
            genmer_distance_fingerprint(&element_positions_swapped, &symmetry_options)
        );
        assert_eq!(
            genmer_distance_fingerprint(&base, &shape_options),
            genmer_distance_fingerprint(&atom_order_swapped, &shape_options)
        );
        assert_ne!(
            genmer_distance_fingerprint(&base, &shape_options),
            genmer_distance_fingerprint(&element_positions_swapped, &shape_options)
        );
        assert_eq!(
            GenmerDedupMode::parse("element-shape").unwrap(),
            GenmerDedupMode::Shape
        );
    }

    #[test]
    fn genmer_region_labels_make_symmetry_dedup_site_local() {
        let left = GenmerCandidate {
            frame: Frame {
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
                        x: 10.9,
                        y: 0.0,
                        z: 0.0,
                        extra: Vec::new(),
                    },
                    Atom {
                        symbol: "H".to_string(),
                        x: 11.1,
                        y: 0.0,
                        z: 0.0,
                        extra: Vec::new(),
                    },
                ],
                comment: String::new(),
                source_index: 0,
                energy_hartree: None,
                energy_key: None,
                charge: None,
                multiplicity: None,
                metadata: HashMap::new(),
            },
            fragment_ids: vec![1, 2, 2],
            fragment_type_ids: vec![1, 2, 2],
        };
        let mut right = left.clone();
        right.frame.atoms[1].x = 25.9;
        right.frame.atoms[2].x = 26.1;
        let symmetry_options = GenmerOptions {
            fragments: vec![
                GenmerFragment {
                    path: PathBuf::from("host.xyz"),
                    copies: 1,
                },
                GenmerFragment {
                    path: PathBuf::from("guest.xyz"),
                    copies: 1,
                },
            ],
            fixed_fragments: vec![1],
            dedup_mode: GenmerDedupMode::Symmetry,
            host_guest_regions: parse_genmer_centroid_region_spec("10,0,0:0.5-1.5; 25,0,0:0.5-1.5")
                .unwrap(),
            ..GenmerOptions::default()
        };
        let labeled_options = GenmerOptions {
            host_guest_region_labels: parse_genmer_region_label_spec("1:pocket,2:pocket").unwrap(),
            ..symmetry_options.clone()
        };

        assert_ne!(
            genmer_distance_fingerprint(&left, &symmetry_options),
            genmer_distance_fingerprint(&right, &symmetry_options)
        );
        assert!(
            fingerprint_rms_delta(
                &genmer_distance_fingerprint(&left, &labeled_options),
                &genmer_distance_fingerprint(&right, &labeled_options),
            ) < 1.0e-12
        );
    }

    #[test]
    fn genmer_centroid_dedup_mode_ignores_rigid_fragment_orientation() {
        let left = GenmerCandidate {
            frame: Frame {
                atoms: vec![
                    Atom {
                        symbol: "H".to_string(),
                        x: -0.5,
                        y: 0.0,
                        z: 0.0,
                        extra: Vec::new(),
                    },
                    Atom {
                        symbol: "H".to_string(),
                        x: 0.5,
                        y: 0.0,
                        z: 0.0,
                        extra: Vec::new(),
                    },
                    Atom {
                        symbol: "Cl".to_string(),
                        x: 3.0,
                        y: -0.5,
                        z: 0.0,
                        extra: Vec::new(),
                    },
                    Atom {
                        symbol: "Cl".to_string(),
                        x: 3.0,
                        y: 0.5,
                        z: 0.0,
                        extra: Vec::new(),
                    },
                ],
                comment: String::new(),
                source_index: 0,
                energy_hartree: None,
                energy_key: None,
                charge: None,
                multiplicity: None,
                metadata: HashMap::new(),
            },
            fragment_ids: vec![1, 1, 2, 2],
            fragment_type_ids: vec![1, 1, 2, 2],
        };
        let mut right = left.clone();
        right.frame.atoms[2].x = 2.5;
        right.frame.atoms[2].y = 0.0;
        right.frame.atoms[3].x = 3.5;
        right.frame.atoms[3].y = 0.0;
        let fragment_options = GenmerOptions {
            dedup_mode: GenmerDedupMode::Fragment,
            ..GenmerOptions::default()
        };
        let centroid_options = GenmerOptions {
            dedup_mode: GenmerDedupMode::Centroid,
            ..GenmerOptions::default()
        };

        assert_ne!(
            genmer_distance_fingerprint(&left, &fragment_options),
            genmer_distance_fingerprint(&right, &fragment_options)
        );
        assert_eq!(
            genmer_distance_fingerprint(&left, &centroid_options),
            genmer_distance_fingerprint(&right, &centroid_options)
        );
        assert_eq!(
            GenmerDedupMode::parse("symmetry").unwrap(),
            GenmerDedupMode::Symmetry
        );
    }
}
