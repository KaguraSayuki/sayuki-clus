use crate::xyz::{read_xyz, write_xyz, Atom, Frame};
use crate::{Result, SayukiError};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

const BOND_SCALE: f64 = 1.25;
const AXIS_EPSILON: f64 = 1.0e-10;
const SHORT_BOND_RATIO: f64 = 0.92;
const AROMATIC_BOND_RATIO: f64 = 0.98;
const AROMATIC_LOOSE_BOND_RATIO: f64 = 1.02;
const CARBONYL_CO_MAX: f64 = 1.30;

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
    Chemical,
}

impl RotorMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Simple => "simple",
            Self::Chemical => "chemical",
        }
    }
}

#[derive(Clone, Debug)]
pub struct GentorOptions {
    pub input_path: PathBuf,
    pub output_path: PathBuf,
    pub report_path: Option<PathBuf>,
    pub torsions: Vec<Torsion>,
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
    pub dry_run: bool,
}

impl Default for GentorOptions {
    fn default() -> Self {
        Self {
            input_path: PathBuf::from("input.xyz"),
            output_path: PathBuf::from("traj.xyz"),
            report_path: None,
            torsions: Vec::new(),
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
pub struct GentorResult {
    pub input_path: PathBuf,
    pub output_path: PathBuf,
    pub report_path: Option<PathBuf>,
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
    pub auto_include_bonds: Vec<BondSpec>,
    pub auto_exclude_bonds: Vec<BondSpec>,
    pub auto_include_patterns: Vec<GentorBondPattern>,
    pub auto_exclude_patterns: Vec<GentorBondPattern>,
    pub auto_include_atoms: Vec<usize>,
    pub auto_exclude_atoms: Vec<usize>,
    pub rotor_mode: RotorMode,
    pub torsions: Vec<Torsion>,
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
            "{}:{}",
            genmer_center_label(self.center),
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
    pub count: usize,
    pub seed: u64,
    pub box_size: f64,
    pub min_distance: f64,
    pub dedup_threshold: Option<f64>,
    pub dedup_mode: GenmerDedupMode,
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
            count: 24,
            seed: 1,
            box_size: 8.0,
            min_distance: 1.2,
            dedup_threshold: None,
            dedup_mode: GenmerDedupMode::Distance,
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GenmerDedupMode {
    Distance,
    Fragment,
    Centroid,
    Symmetry,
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
            other => Err(SayukiError::new(format!(
                "genmer dedup mode expects distance, fragment, centroid, or symmetry, got {}",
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

impl GenmerRegionDiagnostics {
    pub fn host_guest_distance_rejected(&self) -> usize {
        self.host_guest_distance_min_rejected
            + self.host_guest_distance_max_rejected
            + self.host_guest_distance_window_rejected
    }

    pub fn host_guest_centroid_rejected(&self) -> usize {
        self.host_guest_centroid_min_rejected
            + self.host_guest_centroid_max_rejected
            + self.host_guest_centroid_window_rejected
            + self.host_guest_centroid_region_rejected
            + self.host_guest_region_requirement_rejected
    }

    pub fn host_guest_region_rejected(&self) -> usize {
        self.host_guest_region_axis_min_projection_rejected
            + self.host_guest_region_axis_max_projection_rejected
            + self.host_guest_region_axis_min_radius_rejected
            + self.host_guest_region_axis_max_radius_rejected
            + self.host_guest_region_plane_side_rejected
    }

    fn record_host_guest_distance_reject(&mut self, reason: GenmerHostGuestDistanceReject) {
        match reason {
            GenmerHostGuestDistanceReject::Minimum => {
                self.host_guest_distance_min_rejected += 1;
            }
            GenmerHostGuestDistanceReject::Maximum => {
                self.host_guest_distance_max_rejected += 1;
            }
            GenmerHostGuestDistanceReject::Window => {
                self.host_guest_distance_window_rejected += 1;
            }
            GenmerHostGuestDistanceReject::RegionWindow => {
                self.host_guest_distance_window_rejected += 1;
            }
            GenmerHostGuestDistanceReject::RegionRequirement => {
                self.host_guest_distance_window_rejected += 1;
            }
        }
    }

    fn record_host_guest_centroid_reject(&mut self, reason: GenmerHostGuestDistanceReject) {
        match reason {
            GenmerHostGuestDistanceReject::Minimum => {
                self.host_guest_centroid_min_rejected += 1;
            }
            GenmerHostGuestDistanceReject::Maximum => {
                self.host_guest_centroid_max_rejected += 1;
            }
            GenmerHostGuestDistanceReject::Window => {
                self.host_guest_centroid_window_rejected += 1;
            }
            GenmerHostGuestDistanceReject::RegionWindow => {
                self.host_guest_centroid_region_rejected += 1;
            }
            GenmerHostGuestDistanceReject::RegionRequirement => {
                self.host_guest_region_requirement_rejected += 1;
            }
        }
    }

    fn record_host_guest_region_reject(&mut self, reason: GenmerHostGuestRegionReject) {
        match reason {
            GenmerHostGuestRegionReject::AxisMinProjection => {
                self.host_guest_region_axis_min_projection_rejected += 1;
            }
            GenmerHostGuestRegionReject::AxisMaxProjection => {
                self.host_guest_region_axis_max_projection_rejected += 1;
            }
            GenmerHostGuestRegionReject::AxisMinRadius => {
                self.host_guest_region_axis_min_radius_rejected += 1;
            }
            GenmerHostGuestRegionReject::AxisMaxRadius => {
                self.host_guest_region_axis_max_radius_rejected += 1;
            }
            GenmerHostGuestRegionReject::PlaneSide => {
                self.host_guest_region_plane_side_rejected += 1;
            }
        }
    }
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

impl GenmerRejectionDiagnostics {
    pub fn pair_distance_rejected(&self) -> usize {
        self.pair_distance_min_rejected
            + self.pair_distance_max_rejected
            + self.pair_distance_window_rejected
    }

    pub fn pair_centroid_rejected(&self) -> usize {
        self.pair_centroid_min_rejected
            + self.pair_centroid_max_rejected
            + self.pair_centroid_window_rejected
    }

    fn record_pair_distance_reject(&mut self, reason: GenmerPairDistanceReject) {
        match reason {
            GenmerPairDistanceReject::Minimum => self.pair_distance_min_rejected += 1,
            GenmerPairDistanceReject::Maximum => self.pair_distance_max_rejected += 1,
            GenmerPairDistanceReject::Window => self.pair_distance_window_rejected += 1,
        }
    }

    fn record_pair_centroid_reject(&mut self, reason: GenmerPairDistanceReject) {
        match reason {
            GenmerPairDistanceReject::Minimum => self.pair_centroid_min_rejected += 1,
            GenmerPairDistanceReject::Maximum => self.pair_centroid_max_rejected += 1,
            GenmerPairDistanceReject::Window => self.pair_centroid_window_rejected += 1,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum GenmerHostGuestDistanceReject {
    Minimum,
    Maximum,
    Window,
    RegionWindow,
    RegionRequirement,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum GenmerHostGuestRegionReject {
    AxisMinProjection,
    AxisMaxProjection,
    AxisMinRadius,
    AxisMaxRadius,
    PlaneSide,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum GenmerPairDistanceReject {
    Minimum,
    Maximum,
    Window,
}

pub fn parse_torsion_spec(raw: &str) -> Result<Vec<Torsion>> {
    let normalized = raw.replace([',', ':', ';'], " ");
    let mut torsions = Vec::new();
    for item in normalized.split_whitespace() {
        let parts = item
            .split(['-', '_'])
            .filter(|part| !part.trim().is_empty())
            .collect::<Vec<_>>();
        if parts.len() != 4 {
            return Err(SayukiError::new(format!(
                "torsion spec expects 1-2-3-4 style entries, got {}",
                item
            )));
        }
        let mut indices = [0usize; 4];
        for (idx, part) in parts.iter().enumerate() {
            indices[idx] = part.parse::<usize>().map_err(|_| {
                SayukiError::new(format!(
                    "torsion atom index expects a positive integer, got {}",
                    part
                ))
            })?;
        }
        torsions.push(Torsion::new_one_based(
            indices[0], indices[1], indices[2], indices[3],
        )?);
    }
    if torsions.is_empty() {
        return Err(SayukiError::new("torsion spec is empty"));
    }
    Ok(torsions)
}

pub fn parse_bond_spec(raw: &str) -> Result<Vec<BondSpec>> {
    let normalized = raw.replace([',', ':', ';'], " ");
    let mut bonds = Vec::new();
    for item in normalized.split_whitespace() {
        let parts = item
            .split(['-', '_'])
            .filter(|part| !part.trim().is_empty())
            .collect::<Vec<_>>();
        if parts.len() != 2 {
            return Err(SayukiError::new(format!(
                "bond spec expects 1-2 style entries, got {}",
                item
            )));
        }
        let left = parts[0].parse::<usize>().map_err(|_| {
            SayukiError::new(format!(
                "bond atom index expects a positive integer, got {}",
                parts[0]
            ))
        })?;
        let right = parts[1].parse::<usize>().map_err(|_| {
            SayukiError::new(format!(
                "bond atom index expects a positive integer, got {}",
                parts[1]
            ))
        })?;
        bonds.push(BondSpec::new_one_based(left, right)?);
    }
    if bonds.is_empty() {
        return Err(SayukiError::new("bond spec is empty"));
    }
    Ok(bonds)
}

pub fn parse_gentor_bond_pattern_spec(raw: &str) -> Result<Vec<GentorBondPattern>> {
    let normalized = raw.replace([',', ';'], " ");
    let mut patterns = Vec::new();
    for item in normalized.split_whitespace() {
        let parts = item
            .split(['-', '_', ':'])
            .filter(|part| !part.trim().is_empty())
            .collect::<Vec<_>>();
        if parts.len() != 2 {
            return Err(SayukiError::new(format!(
                "gentor bond pattern expects C-N or C-* style entries, got {}",
                item
            )));
        }
        patterns.push(GentorBondPattern::new(parts[0], parts[1])?);
    }
    if patterns.is_empty() {
        return Err(SayukiError::new("gentor bond pattern list is empty"));
    }
    Ok(patterns)
}

pub fn parse_gentor_atom_spec(raw: &str) -> Result<Vec<usize>> {
    let normalized = raw.replace([',', ';'], " ");
    let mut atoms = Vec::new();
    for item in normalized.split_whitespace() {
        if let Some((start, end)) = item.split_once('-') {
            let start = parse_one_based_atom_index(start, item)?;
            let end = parse_one_based_atom_index(end, item)?;
            if start > end {
                return Err(SayukiError::new(format!(
                    "gentor atom range expects start <= end, got {}",
                    item
                )));
            }
            atoms.extend((start - 1)..=(end - 1));
        } else {
            atoms.push(parse_one_based_atom_index(item, item)? - 1);
        }
    }
    atoms.sort_unstable();
    atoms.dedup();
    if atoms.is_empty() {
        return Err(SayukiError::new("gentor atom list is empty"));
    }
    Ok(atoms)
}

fn parse_one_based_atom_index(raw: &str, item: &str) -> Result<usize> {
    let index = raw.parse::<usize>().map_err(|_| {
        SayukiError::new(format!(
            "gentor atom list expects positive integer atoms/ranges, got {}",
            item
        ))
    })?;
    if index == 0 {
        return Err(SayukiError::new(
            "gentor atom indices are 1-based and must be positive",
        ));
    }
    Ok(index)
}

pub fn parse_genmer_pair_distance_spec(raw: &str) -> Result<Vec<GenmerPairDistance>> {
    let normalized = raw.replace([',', ';'], " ");
    let mut rules = Vec::new();
    for item in normalized.split_whitespace() {
        let (pair, distance) = item.split_once([':', '=']).ok_or_else(|| {
            SayukiError::new(format!(
                "genmer pair distance expects 1-2:3.4 style entries, got {}",
                item
            ))
        })?;
        let parts = pair
            .split(['-', '_'])
            .filter(|part| !part.trim().is_empty())
            .collect::<Vec<_>>();
        if parts.len() != 2 {
            return Err(SayukiError::new(format!(
                "genmer pair distance expects a 1-2 fragment pair, got {}",
                pair
            )));
        }
        let left = parts[0].parse::<usize>().map_err(|_| {
            SayukiError::new(format!(
                "genmer pair distance fragment index expects a positive integer, got {}",
                parts[0]
            ))
        })?;
        let right = parts[1].parse::<usize>().map_err(|_| {
            SayukiError::new(format!(
                "genmer pair distance fragment index expects a positive integer, got {}",
                parts[1]
            ))
        })?;
        let distance = distance.parse::<f64>().map_err(|_| {
            SayukiError::new(format!(
                "genmer pair distance expects a number after ':', got {}",
                distance
            ))
        })?;
        rules.push(GenmerPairDistance::new_one_based(left, right, distance)?);
    }
    if rules.is_empty() {
        return Err(SayukiError::new("genmer pair distance spec is empty"));
    }
    Ok(rules)
}

pub fn parse_genmer_pair_distance_window_spec(raw: &str) -> Result<Vec<GenmerPairDistanceWindow>> {
    let normalized = raw.replace([',', ';'], " ");
    let mut rules = Vec::new();
    for item in normalized.split_whitespace() {
        let (pair, bounds) = item.split_once([':', '=']).ok_or_else(|| {
            SayukiError::new(format!(
                "genmer pair distance window expects 1-2:1.0-2.0 style entries, got {}",
                item
            ))
        })?;
        let parts = pair
            .split(['-', '_'])
            .filter(|part| !part.trim().is_empty())
            .collect::<Vec<_>>();
        if parts.len() != 2 {
            return Err(SayukiError::new(format!(
                "genmer pair distance window expects a 1-2 fragment pair, got {}",
                pair
            )));
        }
        let left = parts[0].parse::<usize>().map_err(|_| {
            SayukiError::new(format!(
                "genmer pair distance window fragment index expects a positive integer, got {}",
                parts[0]
            ))
        })?;
        let right = parts[1].parse::<usize>().map_err(|_| {
            SayukiError::new(format!(
                "genmer pair distance window fragment index expects a positive integer, got {}",
                parts[1]
            ))
        })?;
        let (min_distance, max_distance) = parse_genmer_distance_window_bounds(bounds, item)?;
        rules.push(GenmerPairDistanceWindow::new_one_based(
            left,
            right,
            min_distance,
            max_distance,
        )?);
    }
    if rules.is_empty() {
        return Err(SayukiError::new(
            "genmer pair distance window spec is empty",
        ));
    }
    Ok(rules)
}

pub fn parse_genmer_distance_window_spec(raw: &str) -> Result<Vec<GenmerDistanceWindow>> {
    let normalized = raw.replace([',', ';'], " ");
    let mut windows = Vec::new();
    for item in normalized.split_whitespace() {
        let (min_distance, max_distance) = parse_genmer_distance_window_bounds(item, item)?;
        windows.push(GenmerDistanceWindow::new(min_distance, max_distance)?);
    }
    if windows.is_empty() {
        return Err(SayukiError::new("genmer distance window spec is empty"));
    }
    Ok(windows)
}

pub fn parse_genmer_centroid_region_spec(raw: &str) -> Result<Vec<GenmerCentroidRegion>> {
    let normalized = raw.replace(';', " ");
    let mut regions = Vec::new();
    for item in normalized.split_whitespace() {
        let (center, bounds) = item.split_once([':', '=']).ok_or_else(|| {
            SayukiError::new(format!(
                "genmer centroid region expects X,Y,Z:min-max entries, got {}",
                item
            ))
        })?;
        let center = parse_genmer_placement_center_spec(center)?;
        let (min_distance, max_distance) = parse_genmer_distance_window_bounds(bounds, item)?;
        regions.push(GenmerCentroidRegion::new(
            center,
            min_distance,
            max_distance,
        )?);
    }
    if regions.is_empty() {
        return Err(SayukiError::new("genmer centroid region spec is empty"));
    }
    Ok(regions)
}

fn parse_genmer_distance_window_bounds(raw: &str, item: &str) -> Result<(f64, f64)> {
    let bounds = raw.trim();
    let (min_raw, max_raw) = if let Some(parts) = bounds.split_once("..") {
        parts
    } else if let Some(parts) = bounds.split_once(':') {
        parts
    } else {
        let split = bounds
            .char_indices()
            .skip(1)
            .find(|(idx, ch)| {
                *ch == '-'
                    && bounds[..*idx]
                        .chars()
                        .last()
                        .is_some_and(|previous| previous != 'e' && previous != 'E')
            })
            .map(|(idx, _)| idx)
            .ok_or_else(|| {
                SayukiError::new(format!(
                    "genmer pair distance window expects min-max bounds in {}, got {}",
                    item, raw
                ))
            })?;
        (&bounds[..split], &bounds[split + 1..])
    };
    let min_distance = min_raw.trim().parse::<f64>().map_err(|_| {
        SayukiError::new(format!(
            "genmer pair distance window minimum expects a number in {}, got {}",
            item, min_raw
        ))
    })?;
    let max_distance = max_raw.trim().parse::<f64>().map_err(|_| {
        SayukiError::new(format!(
            "genmer pair distance window maximum expects a number in {}, got {}",
            item, max_raw
        ))
    })?;
    Ok((min_distance, max_distance))
}

pub fn parse_genmer_fixed_fragment_spec(raw: &str) -> Result<Vec<usize>> {
    let normalized = raw.replace([',', ';'], " ");
    let mut fragments = Vec::new();
    for item in normalized.split_whitespace() {
        let index = item.parse::<usize>().map_err(|_| {
            SayukiError::new(format!(
                "genmer fixed fragments expect positive integer indices, got {}",
                item
            ))
        })?;
        if index == 0 {
            return Err(SayukiError::new(
                "genmer fixed fragment indices are 1-based and must be positive",
            ));
        }
        fragments.push(index);
    }
    if fragments.is_empty() {
        return Err(SayukiError::new("genmer fixed fragment spec is empty"));
    }
    Ok(fragments)
}

pub fn parse_genmer_fragment_label_spec(raw: &str) -> Result<Vec<GenmerFragmentLabel>> {
    let normalized = raw.replace([',', ';'], " ");
    let mut labels = Vec::new();
    for item in normalized.split_whitespace() {
        let (fragment, label) = item.split_once([':', '=']).ok_or_else(|| {
            SayukiError::new(format!(
                "genmer fragment label expects I:LABEL entries, got {}",
                item
            ))
        })?;
        let fragment = fragment.parse::<usize>().map_err(|_| {
            SayukiError::new(format!(
                "genmer fragment label index expects a positive integer, got {}",
                fragment
            ))
        })?;
        labels.push(GenmerFragmentLabel::new_one_based(fragment, label)?);
    }
    if labels.is_empty() {
        return Err(SayukiError::new("genmer fragment label spec is empty"));
    }
    Ok(labels)
}

pub fn parse_genmer_region_label_spec(raw: &str) -> Result<Vec<GenmerRegionLabel>> {
    let normalized = raw.replace([',', ';'], " ");
    let mut labels = Vec::new();
    for item in normalized.split_whitespace() {
        let (region, label) = item.split_once([':', '=']).ok_or_else(|| {
            SayukiError::new(format!(
                "genmer region label expects I:LABEL entries, got {}",
                item
            ))
        })?;
        let region = region.parse::<usize>().map_err(|_| {
            SayukiError::new(format!(
                "genmer region label index expects a positive integer, got {}",
                region
            ))
        })?;
        labels.push(GenmerRegionLabel::new_one_based(region, label)?);
    }
    if labels.is_empty() {
        return Err(SayukiError::new("genmer region label spec is empty"));
    }
    Ok(labels)
}

pub fn parse_genmer_acceptance_quota_spec(raw: &str) -> Result<Vec<GenmerAcceptanceQuota>> {
    let normalized = raw.replace([',', ';'], " ");
    let mut quotas = Vec::new();
    for item in normalized.split_whitespace() {
        let (key, limit) = item
            .split_once('=')
            .or_else(|| item.rsplit_once(':'))
            .ok_or_else(|| {
                SayukiError::new(format!(
                    "genmer acceptance quota expects KEY=LIMIT entries, got {}",
                    item
                ))
            })?;
        let limit = limit.parse::<usize>().map_err(|_| {
            SayukiError::new(format!(
                "genmer acceptance quota limit expects a positive integer, got {}",
                limit
            ))
        })?;
        quotas.push(GenmerAcceptanceQuota::new(key, limit)?);
    }
    if quotas.is_empty() {
        return Err(SayukiError::new("genmer acceptance quota spec is empty"));
    }
    Ok(quotas)
}

pub fn parse_genmer_region_requirement_spec(raw: &str) -> Result<Vec<GenmerRegionRequirement>> {
    let normalized = raw.replace([',', ';'], " ");
    let mut requirements = Vec::new();
    for item in normalized.split_whitespace() {
        let (key, minimum) = item
            .split_once('=')
            .or_else(|| item.rsplit_once(':'))
            .ok_or_else(|| {
                SayukiError::new(format!(
                    "genmer region requirement expects KEY=MINIMUM entries, got {}",
                    item
                ))
            })?;
        let minimum = minimum.parse::<usize>().map_err(|_| {
            SayukiError::new(format!(
                "genmer region requirement minimum expects a positive integer, got {}",
                minimum
            ))
        })?;
        requirements.push(GenmerRegionRequirement::new(key, minimum)?);
    }
    if requirements.is_empty() {
        return Err(SayukiError::new("genmer region requirement spec is empty"));
    }
    Ok(requirements)
}

pub fn parse_genmer_placement_center_spec(raw: &str) -> Result<[f64; 3]> {
    let parts = raw
        .replace([',', ';'], " ")
        .split_whitespace()
        .map(|part| {
            part.parse::<f64>().map_err(|_| {
                SayukiError::new(format!(
                    "genmer placement center expects numeric x,y,z values, got {}",
                    part
                ))
            })
        })
        .collect::<Result<Vec<_>>>()?;
    if parts.len() != 3 {
        return Err(SayukiError::new(format!(
            "genmer placement center expects exactly three coordinates, got {} value(s)",
            parts.len()
        )));
    }
    if parts.iter().any(|value| !value.is_finite()) {
        return Err(SayukiError::new(
            "genmer placement center coordinates must be finite numbers",
        ));
    }
    Ok([parts[0], parts[1], parts[2]])
}

pub fn parse_genmer_placement_centers_spec(raw: &str) -> Result<Vec<[f64; 3]>> {
    let parts = raw
        .replace([',', ';'], " ")
        .split_whitespace()
        .map(|part| {
            part.parse::<f64>().map_err(|_| {
                SayukiError::new(format!(
                    "genmer placement centers expect numeric x,y,z triples, got {}",
                    part
                ))
            })
        })
        .collect::<Result<Vec<_>>>()?;
    if parts.is_empty() || parts.len() % 3 != 0 {
        return Err(SayukiError::new(format!(
            "genmer placement centers expect one or more x,y,z triples, got {} value(s)",
            parts.len()
        )));
    }
    if parts.iter().any(|value| !value.is_finite()) {
        return Err(SayukiError::new(
            "genmer placement center coordinates must be finite numbers",
        ));
    }
    Ok(parts
        .chunks(3)
        .map(|chunk| [chunk[0], chunk[1], chunk[2]])
        .collect())
}

pub fn run_gentor(options: &GentorOptions) -> Result<GentorResult> {
    validate_gentor_scalar_options(options)?;
    let frames = read_xyz(&options.input_path, None)?;
    if frames.len() != 1 {
        return Err(SayukiError::new(format!(
            "generate gentor expects exactly one input frame, got {}",
            frames.len()
        )));
    }
    let base = &frames[0];
    validate_bond_specs(base, &options.auto_include_bonds, "--auto-include-bonds")?;
    validate_bond_specs(base, &options.auto_exclude_bonds, "--auto-exclude-bonds")?;
    validate_atom_indices(base, &options.auto_include_atoms, "--auto-include-atoms")?;
    validate_atom_indices(base, &options.auto_exclude_atoms, "--auto-exclude-atoms")?;
    let bonds = infer_bonds(base);
    let torsions = resolve_gentor_torsions(base, &bonds, options)?;
    validate_torsions(base, &torsions)?;
    validate_torsion_combinations(options, torsions.len())?;

    let bins = angle_bins(options.angle_step_deg)?;
    let max_attempts = options.max_attempts.unwrap_or_else(|| options.count * 100);
    let rotation_sets = torsions
        .iter()
        .map(|torsion| rotating_side(base, &bonds, torsion))
        .collect::<Result<Vec<_>>>()?;

    let mut rng = DeterministicRng::new(options.seed);
    let mut signatures = HashSet::new();
    let mut accepted_fingerprints = Vec::<Vec<f64>>::new();
    let mut frames_out = Vec::new();
    let mut records = Vec::new();
    let mut rejected_collisions = 0usize;
    let mut rejected_duplicates = 0usize;
    let mut rejected_geometry_duplicates = 0usize;
    let mut attempts = 0usize;

    while frames_out.len() < options.count && attempts < max_attempts {
        attempts += 1;
        let bins_for_frame = (0..torsions.len())
            .map(|_| rng.next_usize(bins))
            .collect::<Vec<_>>();
        let signature = bins_for_frame
            .iter()
            .map(|bin| bin.to_string())
            .collect::<Vec<_>>()
            .join(",");
        if !signatures.insert(signature.clone()) {
            rejected_duplicates += 1;
            continue;
        }

        let angles_deg = bins_for_frame
            .iter()
            .map(|bin| *bin as f64 * options.angle_step_deg)
            .collect::<Vec<_>>();
        let mut candidate = base.clone();
        for ((torsion, moving_atoms), angle) in torsions
            .iter()
            .zip(rotation_sets.iter())
            .zip(angles_deg.iter())
        {
            rotate_torsion(&mut candidate, torsion, moving_atoms, *angle)?;
        }
        if has_collision(&candidate, &bonds, options.collision_min_distance) {
            rejected_collisions += 1;
            continue;
        }
        let fingerprint = distance_fingerprint(&candidate);
        if let Some(threshold) = options.dedup_threshold {
            if is_geometry_duplicate(&fingerprint, &accepted_fingerprints, threshold) {
                rejected_geometry_duplicates += 1;
                continue;
            }
        }

        let output_index = frames_out.len() + 1;
        candidate.comment = gentor_comment(output_index, options, &torsions, &angles_deg, base);
        accepted_fingerprints.push(fingerprint);
        records.push(GentorFrameRecord {
            output_index,
            attempt: attempts,
            angles_deg,
            signature,
        });
        frames_out.push(candidate);
    }

    if frames_out.len() != options.count {
        return Err(SayukiError::new(format!(
            "generate gentor accepted {} of {} requested frame(s) after {} attempt(s); rejected_collision={}, rejected_duplicate={}, rejected_geometry_duplicate={}; increase --max-attempts, reduce --count, loosen --collision-min-distance, or loosen/disable --dedup-thresh",
            frames_out.len(),
            options.count,
            max_attempts,
            rejected_collisions,
            rejected_duplicates,
            rejected_geometry_duplicates
        )));
    }

    let result = GentorResult {
        input_path: options.input_path.clone(),
        output_path: options.output_path.clone(),
        report_path: options.report_path.clone(),
        requested_count: options.count,
        frame_count: frames_out.len(),
        attempts,
        rejected_collisions,
        rejected_duplicates,
        rejected_geometry_duplicates,
        seed: options.seed,
        angle_step_deg: options.angle_step_deg,
        collision_min_distance: options.collision_min_distance,
        dedup_threshold: options.dedup_threshold,
        auto_torsions: options.auto_torsions,
        auto_include_bonds: options.auto_include_bonds.clone(),
        auto_exclude_bonds: options.auto_exclude_bonds.clone(),
        auto_include_patterns: options.auto_include_patterns.clone(),
        auto_exclude_patterns: options.auto_exclude_patterns.clone(),
        auto_include_atoms: options.auto_include_atoms.clone(),
        auto_exclude_atoms: options.auto_exclude_atoms.clone(),
        rotor_mode: options.rotor_mode,
        torsions,
        records,
        dry_run: options.dry_run,
    };

    if !options.dry_run {
        let output_items = frames_out
            .into_iter()
            .map(|frame| (frame, None))
            .collect::<Vec<_>>();
        write_xyz(&options.output_path, &output_items)?;
        if let Some(path) = &options.report_path {
            write_report(path, &gentor_report_text(&result))?;
        }
    }

    Ok(result)
}

pub fn gentor_report_text(result: &GentorResult) -> String {
    let torsions = result
        .torsions
        .iter()
        .map(Torsion::one_based_label)
        .collect::<Vec<_>>()
        .join(", ");
    let mut lines = vec![
        "SayukiClus gentor report".to_string(),
        format!("input: {}", result.input_path.display()),
        format!("output: {}", result.output_path.display()),
        format!("requested_frames: {}", result.requested_count),
        format!("accepted_frames: {}", result.frame_count),
        format!("attempts: {}", result.attempts),
        format!("rejected_collision: {}", result.rejected_collisions),
        format!("rejected_duplicate: {}", result.rejected_duplicates),
        format!(
            "rejected_geometry_duplicate: {}",
            result.rejected_geometry_duplicates
        ),
        format!("seed: {}", result.seed),
        format!("angle_step_deg: {:.6}", result.angle_step_deg),
        format!(
            "collision_min_distance: {:.6}",
            result.collision_min_distance
        ),
        format!(
            "dedup_threshold: {}",
            result
                .dedup_threshold
                .map(|threshold| format!("{:.6}", threshold))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!("auto_torsions: {}", result.auto_torsions),
        format!(
            "auto_include_bonds: {}",
            bond_list_label(&result.auto_include_bonds)
        ),
        format!(
            "auto_exclude_bonds: {}",
            bond_list_label(&result.auto_exclude_bonds)
        ),
        format!(
            "auto_include_patterns: {}",
            gentor_pattern_list_label(&result.auto_include_patterns)
        ),
        format!(
            "auto_exclude_patterns: {}",
            gentor_pattern_list_label(&result.auto_exclude_patterns)
        ),
        format!(
            "auto_include_atoms: {}",
            atom_list_label(&result.auto_include_atoms)
        ),
        format!(
            "auto_exclude_atoms: {}",
            atom_list_label(&result.auto_exclude_atoms)
        ),
        format!("rotor_mode: {}", result.rotor_mode.as_str()),
        format!("torsions: {}", torsions),
        "frames:".to_string(),
    ];
    for record in &result.records {
        let angles = record
            .angles_deg
            .iter()
            .map(|angle| format!("{:.6}", angle))
            .collect::<Vec<_>>()
            .join(",");
        lines.push(format!(
            "  frame={} attempt={} signature={} angles_deg={}",
            record.output_index, record.attempt, record.signature, angles
        ));
    }
    lines.push(String::new());
    lines.join("\n")
}

fn bond_list_label(bonds: &[BondSpec]) -> String {
    if bonds.is_empty() {
        "off".to_string()
    } else {
        bonds
            .iter()
            .map(BondSpec::one_based_label)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn atom_list_label(atoms: &[usize]) -> String {
    if atoms.is_empty() {
        "off".to_string()
    } else {
        atoms
            .iter()
            .map(|atom| (atom + 1).to_string())
            .collect::<Vec<_>>()
            .join(",")
    }
}

pub fn run_genmer(options: &GenmerOptions) -> Result<GenmerResult> {
    validate_genmer_options(options)?;
    let loaded = load_genmer_fragments(options)?;
    let fragment_records = loaded
        .iter()
        .map(|fragment| GenmerFragmentRecord {
            path: fragment.path.clone(),
            copies: fragment.copies,
            atoms: fragment.frame.atoms.len(),
        })
        .collect::<Vec<_>>();
    let max_attempts = options.max_attempts.unwrap_or_else(|| options.count * 100);
    let mut rng = DeterministicRng::new(options.seed);
    let mut accepted_fingerprints = Vec::<Vec<f64>>::new();
    let mut frames_out = Vec::new();
    let mut records = Vec::new();
    let mut rejected_collisions = 0usize;
    let mut rejected_distance_constraints = 0usize;
    let mut rejected_quota_constraints = 0usize;
    let mut rejected_pair_distance_constraints = 0usize;
    let mut rejected_pair_centroid_distance_constraints = 0usize;
    let mut rejected_geometry_duplicates = 0usize;
    let mut region_diagnostics = GenmerRegionDiagnostics::default();
    let mut rejection_diagnostics = GenmerRejectionDiagnostics::default();
    let mut quota_counts = HashMap::<String, usize>::new();
    let mut attempts = 0usize;

    while frames_out.len() < options.count && attempts < max_attempts {
        attempts += 1;
        let candidate = assemble_genmer_frame(&loaded, options, &mut rng);
        if has_genmer_collision(
            &candidate.fragment_ids,
            &candidate.frame,
            options.min_distance,
        ) {
            rejected_collisions += 1;
            continue;
        }
        if genmer_host_guest_constraints_active(options) {
            region_diagnostics.host_guest_distance_checked += 1;
            if let Some(reason) = genmer_host_guest_distance_reject(&candidate, options) {
                region_diagnostics.record_host_guest_distance_reject(reason);
                rejected_distance_constraints += 1;
                continue;
            }
            region_diagnostics.host_guest_distance_passed += 1;
        }
        if genmer_host_guest_centroid_constraints_active(options) {
            region_diagnostics.host_guest_centroid_checked += 1;
            if let Some(reason) = genmer_host_guest_centroid_distance_reject(&candidate, options) {
                region_diagnostics.record_host_guest_centroid_reject(reason);
                rejected_distance_constraints += 1;
                continue;
            }
            region_diagnostics.host_guest_centroid_passed += 1;
        }
        if genmer_host_guest_region_constraints_active(options) {
            region_diagnostics.host_guest_region_checked += 1;
            if let Some(reason) = genmer_host_guest_region_reject(&candidate, options) {
                region_diagnostics.record_host_guest_region_reject(reason);
                rejected_distance_constraints += 1;
                continue;
            }
            region_diagnostics.host_guest_region_passed += 1;
        }
        if let Some(reason) = genmer_pair_distance_reject(&candidate, options) {
            rejection_diagnostics.record_pair_distance_reject(reason);
            rejected_pair_distance_constraints += 1;
            continue;
        }
        if let Some(reason) = genmer_pair_centroid_distance_reject(&candidate, options) {
            rejection_diagnostics.record_pair_centroid_reject(reason);
            rejected_pair_centroid_distance_constraints += 1;
            continue;
        }
        let quota_keys = genmer_acceptance_quota_keys(&candidate, options);
        if violates_genmer_acceptance_quotas(&quota_keys, &quota_counts, &options.acceptance_quotas)
        {
            rejected_quota_constraints += 1;
            continue;
        }
        let fingerprint = genmer_distance_fingerprint(&candidate, options);
        if let Some(threshold) = options.dedup_threshold {
            if is_geometry_duplicate(&fingerprint, &accepted_fingerprints, threshold) {
                rejected_geometry_duplicates += 1;
                continue;
            }
        }
        let output_index = frames_out.len() + 1;
        let mut frame = candidate.frame;
        frame.comment = genmer_comment(output_index, options, &loaded, &frame);
        accepted_fingerprints.push(fingerprint);
        record_genmer_acceptance_quota_keys(
            &quota_keys,
            &mut quota_counts,
            &options.acceptance_quotas,
        );
        records.push(GenmerFrameRecord {
            output_index,
            attempt: attempts,
            atom_count: frame.atoms.len(),
        });
        frames_out.push(frame);
    }

    let partial = frames_out.len() != options.count;
    if partial && (!options.allow_partial || frames_out.is_empty()) {
        let adaptive_hints = genmer_adaptive_attempt_hints(GenmerAttemptStats {
            requested_count: options.count,
            accepted_count: frames_out.len(),
            attempts,
            rejected_collisions,
            rejected_distance_constraints,
            rejected_quota_constraints,
            rejected_pair_distance_constraints,
            rejected_pair_centroid_distance_constraints,
            rejected_geometry_duplicates,
        });
        return Err(SayukiError::new(format!(
            "generate genmer accepted {} of {} requested frame(s) after {} attempt(s); rejected_collision={}, rejected_distance_constraint={}, rejected_quota_constraint={}, rejected_pair_distance_constraint={}, rejected_pair_centroid_distance_constraint={}, rejected_geometry_duplicate={}; region_diagnostics={}; rejection_diagnostics={}; adaptive_hints={}",
            frames_out.len(),
            options.count,
            attempts,
            rejected_collisions,
            rejected_distance_constraints,
            rejected_quota_constraints,
            rejected_pair_distance_constraints,
            rejected_pair_centroid_distance_constraints,
            rejected_geometry_duplicates,
            genmer_region_diagnostics_label(&region_diagnostics),
            genmer_rejection_diagnostics_label(&rejection_diagnostics),
            genmer_adaptive_attempt_hints_label(&adaptive_hints)
        )));
    }

    let fixed_fragments = genmer_fixed_fragments(options);
    let host_guest_host_fragments =
        normalize_genmer_fragment_selector(&options.host_guest_host_fragments);
    let host_guest_guest_fragments =
        normalize_genmer_fragment_selector(&options.host_guest_guest_fragments);
    let result = GenmerResult {
        output_path: options.output_path.clone(),
        report_path: options.report_path.clone(),
        requested_count: options.count,
        frame_count: frames_out.len(),
        attempts,
        rejected_collisions,
        rejected_distance_constraints,
        rejected_quota_constraints,
        rejected_pair_distance_constraints,
        rejected_pair_centroid_distance_constraints,
        rejected_geometry_duplicates,
        region_diagnostics,
        rejection_diagnostics,
        seed: options.seed,
        box_size: options.box_size,
        min_distance: options.min_distance,
        dedup_threshold: options.dedup_threshold,
        dedup_mode: options.dedup_mode,
        fragment_labels: options.fragment_labels.clone(),
        acceptance_quotas: options.acceptance_quotas.clone(),
        fixed_fragment: genmer_fixed_fragment_primary(&fixed_fragments),
        fixed_fragments,
        placement_center: options.placement_center,
        placement_min_radius: options.placement_min_radius,
        placement_max_radius: options.placement_max_radius,
        host_guest_min_distance: options.host_guest_min_distance,
        host_guest_max_distance: options.host_guest_max_distance,
        host_guest_distance_windows: options.host_guest_distance_windows.clone(),
        host_guest_centroid_min_distance: options.host_guest_centroid_min_distance,
        host_guest_centroid_max_distance: options.host_guest_centroid_max_distance,
        host_guest_centroid_distance_windows: options.host_guest_centroid_distance_windows.clone(),
        host_guest_centers: options.host_guest_centers.clone(),
        host_guest_regions: options.host_guest_regions.clone(),
        host_guest_region_labels: options.host_guest_region_labels.clone(),
        host_guest_region_requirements: options.host_guest_region_requirements.clone(),
        host_guest_axis: options.host_guest_axis,
        host_guest_axis_min_projection: options.host_guest_axis_min_projection,
        host_guest_axis_max_projection: options.host_guest_axis_max_projection,
        host_guest_axis_min_radius: options.host_guest_axis_min_radius,
        host_guest_axis_max_radius: options.host_guest_axis_max_radius,
        host_guest_plane_normal: options.host_guest_plane_normal,
        host_guest_plane_side: options.host_guest_plane_side,
        host_guest_host_fragments,
        host_guest_guest_fragments,
        pair_min_distances: options.pair_min_distances.clone(),
        pair_max_distances: options.pair_max_distances.clone(),
        pair_centroid_min_distances: options.pair_centroid_min_distances.clone(),
        pair_centroid_max_distances: options.pair_centroid_max_distances.clone(),
        pair_distance_windows: options.pair_distance_windows.clone(),
        pair_centroid_distance_windows: options.pair_centroid_distance_windows.clone(),
        partial,
        allow_partial: options.allow_partial,
        fragments: fragment_records,
        records,
        dry_run: options.dry_run,
    };

    if !options.dry_run {
        let output_items = frames_out
            .into_iter()
            .map(|frame| (frame, None))
            .collect::<Vec<_>>();
        write_xyz(&options.output_path, &output_items)?;
        if let Some(path) = &options.report_path {
            write_report(path, &genmer_report_text(&result))?;
        }
    }

    Ok(result)
}

pub fn genmer_report_text(result: &GenmerResult) -> String {
    let diagnostics = &result.region_diagnostics;
    let adaptive_hints = genmer_adaptive_attempt_hints(genmer_attempt_stats_from_result(result));
    let mut lines = vec![
        "SayukiClus genmer report".to_string(),
        format!("output: {}", result.output_path.display()),
        format!("requested_frames: {}", result.requested_count),
        format!("accepted_frames: {}", result.frame_count),
        format!("attempts: {}", result.attempts),
        format!("partial_output: {}", result.partial),
        format!("allow_partial: {}", result.allow_partial),
        format!("rejected_collision: {}", result.rejected_collisions),
        format!(
            "rejected_distance_constraint: {}",
            result.rejected_distance_constraints
        ),
        format!(
            "rejected_quota_constraint: {}",
            result.rejected_quota_constraints
        ),
        format!(
            "rejected_pair_distance_constraint: {}",
            result.rejected_pair_distance_constraints
        ),
        format!(
            "rejected_pair_centroid_distance_constraint: {}",
            result.rejected_pair_centroid_distance_constraints
        ),
        format!(
            "rejected_geometry_duplicate: {}",
            result.rejected_geometry_duplicates
        ),
        format!(
            "adaptive_attempt_hints: {}",
            genmer_adaptive_attempt_hints_label(&adaptive_hints)
        ),
        format!(
            "host_guest_distance_checked: {}",
            diagnostics.host_guest_distance_checked
        ),
        format!(
            "host_guest_distance_passed: {}",
            diagnostics.host_guest_distance_passed
        ),
        format!(
            "host_guest_distance_rejected: {}",
            diagnostics.host_guest_distance_rejected()
        ),
        format!(
            "host_guest_distance_min_rejected: {}",
            diagnostics.host_guest_distance_min_rejected
        ),
        format!(
            "host_guest_distance_max_rejected: {}",
            diagnostics.host_guest_distance_max_rejected
        ),
        format!(
            "host_guest_distance_window_rejected: {}",
            diagnostics.host_guest_distance_window_rejected
        ),
        format!(
            "host_guest_centroid_checked: {}",
            diagnostics.host_guest_centroid_checked
        ),
        format!(
            "host_guest_centroid_passed: {}",
            diagnostics.host_guest_centroid_passed
        ),
        format!(
            "host_guest_centroid_rejected: {}",
            diagnostics.host_guest_centroid_rejected()
        ),
        format!(
            "host_guest_centroid_min_rejected: {}",
            diagnostics.host_guest_centroid_min_rejected
        ),
        format!(
            "host_guest_centroid_max_rejected: {}",
            diagnostics.host_guest_centroid_max_rejected
        ),
        format!(
            "host_guest_centroid_window_rejected: {}",
            diagnostics.host_guest_centroid_window_rejected
        ),
        format!(
            "host_guest_centroid_region_rejected: {}",
            diagnostics.host_guest_centroid_region_rejected
        ),
        format!(
            "host_guest_region_requirement_rejected: {}",
            diagnostics.host_guest_region_requirement_rejected
        ),
        format!(
            "host_guest_region_checked: {}",
            diagnostics.host_guest_region_checked
        ),
        format!(
            "host_guest_region_passed: {}",
            diagnostics.host_guest_region_passed
        ),
        format!(
            "host_guest_region_rejected: {}",
            diagnostics.host_guest_region_rejected()
        ),
        format!(
            "host_guest_region_axis_min_projection_rejected: {}",
            diagnostics.host_guest_region_axis_min_projection_rejected
        ),
        format!(
            "host_guest_region_axis_max_projection_rejected: {}",
            diagnostics.host_guest_region_axis_max_projection_rejected
        ),
        format!(
            "host_guest_region_axis_min_radius_rejected: {}",
            diagnostics.host_guest_region_axis_min_radius_rejected
        ),
        format!(
            "host_guest_region_axis_max_radius_rejected: {}",
            diagnostics.host_guest_region_axis_max_radius_rejected
        ),
        format!(
            "host_guest_region_plane_side_rejected: {}",
            diagnostics.host_guest_region_plane_side_rejected
        ),
        format!("seed: {}", result.seed),
        format!("box_size: {:.6}", result.box_size),
        format!("min_distance: {:.6}", result.min_distance),
        format!(
            "placement_min_radius: {}",
            result
                .placement_min_radius
                .map(|radius| format!("{:.6}", radius))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "placement_max_radius: {}",
            result
                .placement_max_radius
                .map(|radius| format!("{:.6}", radius))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "host_guest_min_distance: {}",
            result
                .host_guest_min_distance
                .map(|distance| format!("{:.6}", distance))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "host_guest_max_distance: {}",
            result
                .host_guest_max_distance
                .map(|distance| format!("{:.6}", distance))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "host_guest_distance_windows: {}",
            genmer_distance_window_list_label(&result.host_guest_distance_windows)
        ),
        format!(
            "host_guest_centroid_min_distance: {}",
            result
                .host_guest_centroid_min_distance
                .map(|distance| format!("{:.6}", distance))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "host_guest_centroid_max_distance: {}",
            result
                .host_guest_centroid_max_distance
                .map(|distance| format!("{:.6}", distance))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "host_guest_centroid_distance_windows: {}",
            genmer_distance_window_list_label(&result.host_guest_centroid_distance_windows)
        ),
        format!(
            "host_guest_centers: {}",
            genmer_center_list_label(&result.host_guest_centers)
        ),
        format!(
            "host_guest_regions: {}",
            genmer_centroid_region_list_label(&result.host_guest_regions)
        ),
        format!(
            "host_guest_region_labels: {}",
            genmer_region_label_list_label(&result.host_guest_region_labels)
        ),
        format!(
            "host_guest_region_requirements: {}",
            genmer_region_requirement_list_label(&result.host_guest_region_requirements)
        ),
        format!(
            "host_guest_axis: {}",
            result
                .host_guest_axis
                .map(genmer_center_label)
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "host_guest_axis_min_projection: {}",
            result
                .host_guest_axis_min_projection
                .map(|distance| format!("{:.6}", distance))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "host_guest_axis_max_projection: {}",
            result
                .host_guest_axis_max_projection
                .map(|distance| format!("{:.6}", distance))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "host_guest_axis_min_radius: {}",
            result
                .host_guest_axis_min_radius
                .map(|distance| format!("{:.6}", distance))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "host_guest_axis_max_radius: {}",
            result
                .host_guest_axis_max_radius
                .map(|distance| format!("{:.6}", distance))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "host_guest_plane_normal: {}",
            result
                .host_guest_plane_normal
                .map(genmer_center_label)
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "host_guest_plane_side: {}",
            result
                .host_guest_plane_side
                .map(GenmerPlaneSide::as_str)
                .unwrap_or("off")
        ),
        format!(
            "host_guest_hosts: {}",
            genmer_fixed_fragment_label(&result.host_guest_host_fragments)
        ),
        format!(
            "host_guest_guests: {}",
            genmer_fixed_fragment_label(&result.host_guest_guest_fragments)
        ),
        format!(
            "pair_min_distances: {}",
            genmer_pair_distance_list_label(&result.pair_min_distances)
        ),
        format!(
            "pair_max_distances: {}",
            genmer_pair_distance_list_label(&result.pair_max_distances)
        ),
        format!(
            "pair_centroid_min_distances: {}",
            genmer_pair_distance_list_label(&result.pair_centroid_min_distances)
        ),
        format!(
            "pair_centroid_max_distances: {}",
            genmer_pair_distance_list_label(&result.pair_centroid_max_distances)
        ),
        format!(
            "pair_distance_windows: {}",
            genmer_pair_distance_window_list_label(&result.pair_distance_windows)
        ),
        format!(
            "pair_centroid_distance_windows: {}",
            genmer_pair_distance_window_list_label(&result.pair_centroid_distance_windows)
        ),
        format!(
            "pair_distance_rejected: {}",
            result.rejection_diagnostics.pair_distance_rejected()
        ),
        format!(
            "pair_distance_min_rejected: {}",
            result.rejection_diagnostics.pair_distance_min_rejected
        ),
        format!(
            "pair_distance_max_rejected: {}",
            result.rejection_diagnostics.pair_distance_max_rejected
        ),
        format!(
            "pair_distance_window_rejected: {}",
            result.rejection_diagnostics.pair_distance_window_rejected
        ),
        format!(
            "pair_centroid_rejected: {}",
            result.rejection_diagnostics.pair_centroid_rejected()
        ),
        format!(
            "pair_centroid_min_rejected: {}",
            result.rejection_diagnostics.pair_centroid_min_rejected
        ),
        format!(
            "pair_centroid_max_rejected: {}",
            result.rejection_diagnostics.pair_centroid_max_rejected
        ),
        format!(
            "pair_centroid_window_rejected: {}",
            result.rejection_diagnostics.pair_centroid_window_rejected
        ),
        format!(
            "fixed_fragment: {}",
            result
                .fixed_fragment
                .map(|index| index.to_string())
                .unwrap_or_else(|| "off".to_string())
        ),
        format!(
            "fixed_fragments: {}",
            genmer_fixed_fragment_label(&result.fixed_fragments)
        ),
        format!(
            "placement_center: {}",
            result
                .placement_center
                .map(genmer_center_label)
                .unwrap_or_else(|| "auto".to_string())
        ),
        format!(
            "dedup_threshold: {}",
            result
                .dedup_threshold
                .map(|threshold| format!("{:.6}", threshold))
                .unwrap_or_else(|| "off".to_string())
        ),
        format!("dedup_mode: {}", result.dedup_mode.as_str()),
        format!(
            "fragment_labels: {}",
            genmer_fragment_label_list_label(&result.fragment_labels)
        ),
        format!(
            "acceptance_quotas: {}",
            genmer_acceptance_quota_list_label(&result.acceptance_quotas)
        ),
        "fragments:".to_string(),
    ];
    for (idx, fragment) in result.fragments.iter().enumerate() {
        lines.push(format!(
            "  fragment={} path={} copies={} atoms={}",
            idx + 1,
            fragment.path.display(),
            fragment.copies,
            fragment.atoms
        ));
    }
    lines.push("frames:".to_string());
    for record in &result.records {
        lines.push(format!(
            "  frame={} attempt={} atoms={}",
            record.output_index, record.attempt, record.atom_count
        ));
    }
    lines.push(String::new());
    lines.join("\n")
}

fn genmer_region_diagnostics_label(diagnostics: &GenmerRegionDiagnostics) -> String {
    format!(
        "host_guest_distance_checked={},host_guest_distance_passed={},host_guest_distance_rejected={},host_guest_distance_min_rejected={},host_guest_distance_max_rejected={},host_guest_distance_window_rejected={},host_guest_centroid_checked={},host_guest_centroid_passed={},host_guest_centroid_rejected={},host_guest_centroid_min_rejected={},host_guest_centroid_max_rejected={},host_guest_centroid_window_rejected={},host_guest_centroid_region_rejected={},host_guest_region_requirement_rejected={},host_guest_region_checked={},host_guest_region_passed={},host_guest_region_rejected={},host_guest_region_axis_min_projection_rejected={},host_guest_region_axis_max_projection_rejected={},host_guest_region_axis_min_radius_rejected={},host_guest_region_axis_max_radius_rejected={},host_guest_region_plane_side_rejected={}",
        diagnostics.host_guest_distance_checked,
        diagnostics.host_guest_distance_passed,
        diagnostics.host_guest_distance_rejected(),
        diagnostics.host_guest_distance_min_rejected,
        diagnostics.host_guest_distance_max_rejected,
        diagnostics.host_guest_distance_window_rejected,
        diagnostics.host_guest_centroid_checked,
        diagnostics.host_guest_centroid_passed,
        diagnostics.host_guest_centroid_rejected(),
        diagnostics.host_guest_centroid_min_rejected,
        diagnostics.host_guest_centroid_max_rejected,
        diagnostics.host_guest_centroid_window_rejected,
        diagnostics.host_guest_centroid_region_rejected,
        diagnostics.host_guest_region_requirement_rejected,
        diagnostics.host_guest_region_checked,
        diagnostics.host_guest_region_passed,
        diagnostics.host_guest_region_rejected(),
        diagnostics.host_guest_region_axis_min_projection_rejected,
        diagnostics.host_guest_region_axis_max_projection_rejected,
        diagnostics.host_guest_region_axis_min_radius_rejected,
        diagnostics.host_guest_region_axis_max_radius_rejected,
        diagnostics.host_guest_region_plane_side_rejected
    )
}

fn genmer_rejection_diagnostics_label(diagnostics: &GenmerRejectionDiagnostics) -> String {
    format!(
        "pair_distance_rejected={},pair_distance_min_rejected={},pair_distance_max_rejected={},pair_distance_window_rejected={},pair_centroid_rejected={},pair_centroid_min_rejected={},pair_centroid_max_rejected={},pair_centroid_window_rejected={}",
        diagnostics.pair_distance_rejected(),
        diagnostics.pair_distance_min_rejected,
        diagnostics.pair_distance_max_rejected,
        diagnostics.pair_distance_window_rejected,
        diagnostics.pair_centroid_rejected(),
        diagnostics.pair_centroid_min_rejected,
        diagnostics.pair_centroid_max_rejected,
        diagnostics.pair_centroid_window_rejected
    )
}

fn genmer_attempt_stats_from_result(result: &GenmerResult) -> GenmerAttemptStats {
    GenmerAttemptStats {
        requested_count: result.requested_count,
        accepted_count: result.frame_count,
        attempts: result.attempts,
        rejected_collisions: result.rejected_collisions,
        rejected_distance_constraints: result.rejected_distance_constraints,
        rejected_quota_constraints: result.rejected_quota_constraints,
        rejected_pair_distance_constraints: result.rejected_pair_distance_constraints,
        rejected_pair_centroid_distance_constraints: result
            .rejected_pair_centroid_distance_constraints,
        rejected_geometry_duplicates: result.rejected_geometry_duplicates,
    }
}

fn genmer_adaptive_attempt_hints(stats: GenmerAttemptStats) -> Vec<&'static str> {
    let mut hints = Vec::new();
    if stats.accepted_count < stats.requested_count {
        hints.push("increase --max-attempts or reduce --count");
    }

    let dominant = |count: usize| stats.attempts > 0 && count > 0 && count * 2 >= stats.attempts;
    if dominant(stats.rejected_collisions) {
        hints.push("increase --box-size or loosen --min-distance");
    }
    if dominant(stats.rejected_distance_constraints) {
        hints.push("loosen host/guest distance, centroid, axis, plane, or region constraints");
    }
    if dominant(stats.rejected_pair_distance_constraints) {
        hints.push("loosen pair nearest-distance min/max/window constraints");
    }
    if dominant(stats.rejected_pair_centroid_distance_constraints) {
        hints.push("loosen pair centroid min/max/window constraints");
    }
    if dominant(stats.rejected_quota_constraints) {
        hints.push("loosen --acceptance-quota or split quotas across more keys");
    }
    if dominant(stats.rejected_geometry_duplicates) {
        hints.push("loosen --dedup-thresh, change --dedup-mode, or use a different seed");
    }
    if hints.is_empty() {
        hints.push("no dominant rejection source detected");
    }
    hints
}

fn genmer_adaptive_attempt_hints_label(hints: &[&str]) -> String {
    hints.join("; ")
}

fn write_report(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, text)?;
    Ok(())
}

#[derive(Clone, Debug)]
struct LoadedGenmerFragment {
    path: PathBuf,
    copies: usize,
    frame: Frame,
    centroid: [f64; 3],
}

#[derive(Clone, Debug)]
struct GenmerCandidate {
    frame: Frame,
    fragment_ids: Vec<usize>,
    fragment_type_ids: Vec<usize>,
}

#[derive(Clone, Debug)]
struct GenmerFragmentInstance {
    fragment_id: usize,
    fragment_type_id: usize,
    label_id: usize,
    centroid: [f64; 3],
    atom_indices: Vec<usize>,
}

#[derive(Clone, Debug)]
struct GenmerSiteMatch {
    label_id: usize,
    center: [f64; 3],
}

#[derive(Clone, Copy, Debug)]
struct GenmerAttemptStats {
    requested_count: usize,
    accepted_count: usize,
    attempts: usize,
    rejected_collisions: usize,
    rejected_distance_constraints: usize,
    rejected_quota_constraints: usize,
    rejected_pair_distance_constraints: usize,
    rejected_pair_centroid_distance_constraints: usize,
    rejected_geometry_duplicates: usize,
}

fn validate_gentor_scalar_options(options: &GentorOptions) -> Result<()> {
    if options.torsions.is_empty() && !options.auto_torsions {
        return Err(SayukiError::new(
            "generate gentor requires at least one --torsion 1-2-3-4 or --auto-torsions",
        ));
    }
    if options.count == 0 {
        return Err(SayukiError::new("--count must be greater than zero"));
    }
    if !options.collision_min_distance.is_finite() || options.collision_min_distance < 0.0 {
        return Err(SayukiError::new(
            "--collision-min-distance must be a non-negative number",
        ));
    }
    if let Some(threshold) = options.dedup_threshold {
        if !threshold.is_finite() || threshold < 0.0 {
            return Err(SayukiError::new(
                "--dedup-thresh must be a non-negative number",
            ));
        }
    }
    let bins = angle_bins(options.angle_step_deg)?;
    if let Some(max_attempts) = options.max_attempts {
        if max_attempts < options.count {
            return Err(SayukiError::new(
                "--max-attempts must be at least as large as --count",
            ));
        }
    }
    if bins == 0 {
        return Err(SayukiError::new("--angle-step produced no angle bins"));
    }
    Ok(())
}

fn gentor_pattern_list_label(patterns: &[GentorBondPattern]) -> String {
    if patterns.is_empty() {
        "off".to_string()
    } else {
        patterns
            .iter()
            .map(GentorBondPattern::label)
            .collect::<Vec<_>>()
            .join(",")
    }
}

fn genmer_fixed_fragments(options: &GenmerOptions) -> Vec<usize> {
    let mut fixed = Vec::new();
    if let Some(index) = options.fixed_fragment {
        fixed.push(index);
    }
    fixed.extend(options.fixed_fragments.iter().copied());
    fixed.sort_unstable();
    fixed.dedup();
    fixed
}

fn genmer_fixed_fragment_label(fixed_fragments: &[usize]) -> String {
    if fixed_fragments.is_empty() {
        "off".to_string()
    } else {
        fixed_fragments
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(",")
    }
}

fn normalize_genmer_fragment_selector(values: &[usize]) -> Vec<usize> {
    let mut normalized = values.to_vec();
    normalized.sort_unstable();
    normalized.dedup();
    normalized
}

fn genmer_fixed_fragment_primary(fixed_fragments: &[usize]) -> Option<usize> {
    (fixed_fragments.len() == 1).then(|| fixed_fragments[0])
}

fn genmer_host_guest_constraints_active(options: &GenmerOptions) -> bool {
    options.host_guest_min_distance.is_some()
        || options.host_guest_max_distance.is_some()
        || !options.host_guest_distance_windows.is_empty()
}

fn genmer_host_guest_centroid_constraints_active(options: &GenmerOptions) -> bool {
    options.host_guest_centroid_min_distance.is_some()
        || options.host_guest_centroid_max_distance.is_some()
        || !options.host_guest_centroid_distance_windows.is_empty()
        || !options.host_guest_regions.is_empty()
        || !options.host_guest_region_requirements.is_empty()
}

fn genmer_host_guest_region_constraints_active(options: &GenmerOptions) -> bool {
    options.host_guest_axis.is_some()
        || options.host_guest_axis_min_projection.is_some()
        || options.host_guest_axis_max_projection.is_some()
        || options.host_guest_axis_min_radius.is_some()
        || options.host_guest_axis_max_radius.is_some()
        || options.host_guest_plane_normal.is_some()
        || options.host_guest_plane_side.is_some()
}

fn genmer_host_guest_any_constraints_active(options: &GenmerOptions) -> bool {
    genmer_host_guest_constraints_active(options)
        || genmer_host_guest_centroid_constraints_active(options)
        || genmer_host_guest_region_constraints_active(options)
}

fn genmer_host_guest_host_fragments(
    options: &GenmerOptions,
    fixed_fragments: &[usize],
) -> Vec<usize> {
    let selected = normalize_genmer_fragment_selector(&options.host_guest_host_fragments);
    if selected.is_empty() {
        fixed_fragments.to_vec()
    } else {
        selected
    }
}

fn genmer_host_guest_guest_fragments(
    options: &GenmerOptions,
    fixed_fragments: &[usize],
) -> Vec<usize> {
    let selected = normalize_genmer_fragment_selector(&options.host_guest_guest_fragments);
    if selected.is_empty() {
        (1..=options.fragments.len())
            .filter(|index| !fixed_fragments.contains(index))
            .collect()
    } else {
        selected
    }
}

fn validate_genmer_options(options: &GenmerOptions) -> Result<()> {
    if options.fragments.is_empty() {
        return Err(SayukiError::new(
            "generate genmer requires at least one --fragment <XYZ>",
        ));
    }
    if options.count == 0 {
        return Err(SayukiError::new("--count must be greater than zero"));
    }
    if !options.box_size.is_finite() || options.box_size <= 0.0 {
        return Err(SayukiError::new("--box-size must be greater than zero"));
    }
    if !options.min_distance.is_finite() || options.min_distance < 0.0 {
        return Err(SayukiError::new(
            "--min-distance must be a non-negative number",
        ));
    }
    if let Some(threshold) = options.dedup_threshold {
        if !threshold.is_finite() || threshold < 0.0 {
            return Err(SayukiError::new(
                "--dedup-thresh must be a non-negative number",
            ));
        }
    }
    let mut seen_fragment_labels = HashMap::<usize, &str>::new();
    for label in &options.fragment_labels {
        if label.fragment >= options.fragments.len() {
            return Err(SayukiError::new(format!(
                "--fragment-label index {} is outside the fragment list",
                label.fragment + 1
            )));
        }
        if let Some(existing) = seen_fragment_labels.insert(label.fragment, &label.label) {
            if existing != label.label {
                return Err(SayukiError::new(format!(
                    "--fragment-label sets fragment {} to both {} and {}",
                    label.fragment + 1,
                    existing,
                    label.label
                )));
            }
        }
    }
    let mut seen_region_labels = HashMap::<usize, &str>::new();
    for label in &options.host_guest_region_labels {
        if label.region >= options.host_guest_regions.len() {
            return Err(SayukiError::new(format!(
                "--host-guest-region-label index {} is outside the host/guest region list",
                label.region + 1
            )));
        }
        if let Some(existing) = seen_region_labels.insert(label.region, &label.label) {
            if existing != label.label {
                return Err(SayukiError::new(format!(
                    "--host-guest-region-label sets region {} to both {} and {}",
                    label.region + 1,
                    existing,
                    label.label
                )));
            }
        }
    }
    let mut seen_quota_keys = HashSet::<&str>::new();
    for quota in &options.acceptance_quotas {
        if !seen_quota_keys.insert(&quota.key) {
            return Err(SayukiError::new(format!(
                "--acceptance-quota sets duplicate key {}",
                quota.key
            )));
        }
        if quota.key == "all" && quota.limit < options.count {
            return Err(SayukiError::new(format!(
                "--acceptance-quota all={} is smaller than requested --count {}",
                quota.limit, options.count
            )));
        }
    }
    if let Some(radius) = options.placement_min_radius {
        if !radius.is_finite() || radius < 0.0 {
            return Err(SayukiError::new(
                "--min-radius must be a non-negative number",
            ));
        }
    }
    if let Some(radius) = options.placement_max_radius {
        if !radius.is_finite() || radius < 0.0 {
            return Err(SayukiError::new(
                "--max-radius must be a non-negative number",
            ));
        }
    }
    if options.placement_min_radius.is_some() || options.placement_max_radius.is_some() {
        let min_radius = options.placement_min_radius.unwrap_or(0.0);
        let max_radius = options
            .placement_max_radius
            .unwrap_or(options.box_size / 2.0);
        if min_radius > max_radius {
            return Err(SayukiError::new(
                "--min-radius must be less than or equal to --max-radius",
            ));
        }
    }
    if let Some(center) = options.placement_center {
        if center.iter().any(|value| !value.is_finite()) {
            return Err(SayukiError::new(
                "--placement-center coordinates must be finite numbers",
            ));
        }
    }
    for center in &options.host_guest_centers {
        if center.iter().any(|value| !value.is_finite()) {
            return Err(SayukiError::new(
                "--host-guest-center coordinates must be finite numbers",
            ));
        }
    }
    for region in &options.host_guest_regions {
        if region.center.iter().any(|value| !value.is_finite()) {
            return Err(SayukiError::new(
                "--host-guest-region center coordinates must be finite numbers",
            ));
        }
        GenmerDistanceWindow::new(region.window.min_distance, region.window.max_distance)?;
    }
    if let Some(axis) = options.host_guest_axis {
        validate_nonzero_vector(axis, "--host-guest-axis")?;
    }
    if let Some(normal) = options.host_guest_plane_normal {
        validate_nonzero_vector(normal, "--host-guest-plane-normal")?;
    }
    if options.host_guest_axis.is_none()
        && (options.host_guest_axis_min_projection.is_some()
            || options.host_guest_axis_max_projection.is_some()
            || options.host_guest_axis_min_radius.is_some()
            || options.host_guest_axis_max_radius.is_some())
    {
        return Err(SayukiError::new(
            "--host-guest-axis projection/radius bounds require --host-guest-axis",
        ));
    }
    if options.host_guest_plane_side.is_some() && options.host_guest_plane_normal.is_none() {
        return Err(SayukiError::new(
            "--host-guest-plane-side requires --host-guest-plane-normal",
        ));
    }
    validate_optional_finite(
        options.host_guest_axis_min_projection,
        "--host-guest-axis-min-projection",
    )?;
    validate_optional_finite(
        options.host_guest_axis_max_projection,
        "--host-guest-axis-max-projection",
    )?;
    validate_optional_nonnegative(
        options.host_guest_axis_min_radius,
        "--host-guest-axis-min-radius",
    )?;
    validate_optional_nonnegative(
        options.host_guest_axis_max_radius,
        "--host-guest-axis-max-radius",
    )?;
    if let (Some(minimum), Some(maximum)) = (
        options.host_guest_axis_min_projection,
        options.host_guest_axis_max_projection,
    ) {
        if minimum > maximum {
            return Err(SayukiError::new(
                "--host-guest-axis-min-projection must be less than or equal to --host-guest-axis-max-projection",
            ));
        }
    }
    if let (Some(minimum), Some(maximum)) = (
        options.host_guest_axis_min_radius,
        options.host_guest_axis_max_radius,
    ) {
        if minimum > maximum {
            return Err(SayukiError::new(
                "--host-guest-axis-min-radius must be less than or equal to --host-guest-axis-max-radius",
            ));
        }
    }
    if let Some(distance) = options.host_guest_min_distance {
        if !distance.is_finite() || distance < 0.0 {
            return Err(SayukiError::new(
                "--host-guest-min-distance must be a non-negative number",
            ));
        }
    }
    if let Some(distance) = options.host_guest_max_distance {
        if !distance.is_finite() || distance < 0.0 {
            return Err(SayukiError::new(
                "--host-guest-max-distance must be a non-negative number",
            ));
        }
    }
    if let Some(distance) = options.host_guest_centroid_min_distance {
        if !distance.is_finite() || distance < 0.0 {
            return Err(SayukiError::new(
                "--host-guest-centroid-min-distance must be a non-negative number",
            ));
        }
    }
    if let Some(distance) = options.host_guest_centroid_max_distance {
        if !distance.is_finite() || distance < 0.0 {
            return Err(SayukiError::new(
                "--host-guest-centroid-max-distance must be a non-negative number",
            ));
        }
    }
    let fixed_fragments = genmer_fixed_fragments(options);
    for fixed_fragment in &fixed_fragments {
        if *fixed_fragment == 0 || *fixed_fragment > options.fragments.len() {
            return Err(SayukiError::new(format!(
                "--fixed-fragment values must be 1-based fragment indices between 1 and {}",
                options.fragments.len()
            )));
        }
        let fragment = &options.fragments[*fixed_fragment - 1];
        if fragment.copies != 1 {
            return Err(SayukiError::new(format!(
                "--fixed-fragment {} requires that fragment to have exactly one copy, got {}",
                fixed_fragment, fragment.copies
            )));
        }
    }
    validate_genmer_fragment_selector(
        &options.host_guest_host_fragments,
        &options.fragments,
        "--host-guest-hosts",
    )?;
    validate_genmer_fragment_selector(
        &options.host_guest_guest_fragments,
        &options.fragments,
        "--host-guest-guests",
    )?;
    for host_fragment in normalize_genmer_fragment_selector(&options.host_guest_host_fragments) {
        if !fixed_fragments.contains(&host_fragment) {
            return Err(SayukiError::new(format!(
                "--host-guest-hosts value {} must also be listed as a fixed fragment",
                host_fragment
            )));
        }
    }
    for guest_fragment in normalize_genmer_fragment_selector(&options.host_guest_guest_fragments) {
        if fixed_fragments.contains(&guest_fragment) {
            return Err(SayukiError::new(format!(
                "--host-guest-guests value {} must be a non-fixed fragment type",
                guest_fragment
            )));
        }
    }
    if genmer_host_guest_constraints_active(options) && fixed_fragments.is_empty() {
        return Err(SayukiError::new(
            "--host-guest distance bounds require --fixed-fragment or --fixed-fragments",
        ));
    }
    if genmer_host_guest_centroid_constraints_active(options)
        && fixed_fragments.is_empty()
        && options.host_guest_centers.is_empty()
        && options.host_guest_regions.is_empty()
    {
        return Err(SayukiError::new(
            "--host-guest centroid distance bounds require fixed host fragments, --host-guest-center, or --host-guest-region",
        ));
    }
    validate_genmer_region_requirements(options)?;
    if genmer_host_guest_region_constraints_active(options)
        && fixed_fragments.is_empty()
        && options.host_guest_centers.is_empty()
        && options.host_guest_regions.is_empty()
    {
        return Err(SayukiError::new(
            "--host-guest axis/plane region bounds require fixed host fragments, --host-guest-center, or --host-guest-region",
        ));
    }
    if genmer_host_guest_any_constraints_active(options) {
        let guest_fragments = genmer_host_guest_guest_fragments(options, &fixed_fragments);
        let has_guest_copy = guest_fragments
            .iter()
            .any(|fragment| options.fragments[*fragment - 1].copies > 0);
        if !has_guest_copy {
            return Err(SayukiError::new(
                "--host-guest distance bounds require at least one non-fixed fragment copy",
            ));
        }
    }
    if let (Some(min_distance), Some(max_distance)) = (
        options.host_guest_min_distance,
        options.host_guest_max_distance,
    ) {
        if min_distance > max_distance {
            return Err(SayukiError::new(
                "--host-guest-min-distance must be less than or equal to --host-guest-max-distance",
            ));
        }
    }
    if let (Some(min_distance), Some(max_distance)) = (
        options.host_guest_centroid_min_distance,
        options.host_guest_centroid_max_distance,
    ) {
        if min_distance > max_distance {
            return Err(SayukiError::new(
                "--host-guest-centroid-min-distance must be less than or equal to --host-guest-centroid-max-distance",
            ));
        }
    }
    validate_genmer_pair_distances(
        &options.pair_min_distances,
        &options.fragments,
        "--pair-min-distance",
    )?;
    validate_genmer_pair_distances(
        &options.pair_max_distances,
        &options.fragments,
        "--pair-max-distance",
    )?;
    validate_genmer_pair_distances(
        &options.pair_centroid_min_distances,
        &options.fragments,
        "--pair-centroid-min-distance",
    )?;
    validate_genmer_pair_distances(
        &options.pair_centroid_max_distances,
        &options.fragments,
        "--pair-centroid-max-distance",
    )?;
    validate_genmer_pair_distance_windows(
        &options.pair_distance_windows,
        &options.fragments,
        "--pair-distance-window",
    )?;
    validate_genmer_pair_distance_windows(
        &options.pair_centroid_distance_windows,
        &options.fragments,
        "--pair-centroid-window",
    )?;
    for min_rule in &options.pair_min_distances {
        for max_rule in &options.pair_max_distances {
            if min_rule.fragment_pair() == max_rule.fragment_pair()
                && min_rule.distance > max_rule.distance
            {
                return Err(SayukiError::new(format!(
                    "{} minimum distance {:.6} exceeds maximum distance {:.6}",
                    min_rule.one_based_label(),
                    min_rule.distance,
                    max_rule.distance
                )));
            }
        }
    }
    for min_rule in &options.pair_centroid_min_distances {
        for max_rule in &options.pair_centroid_max_distances {
            if min_rule.fragment_pair() == max_rule.fragment_pair()
                && min_rule.distance > max_rule.distance
            {
                return Err(SayukiError::new(format!(
                    "{} centroid minimum distance {:.6} exceeds maximum distance {:.6}",
                    min_rule.one_based_label(),
                    min_rule.distance,
                    max_rule.distance
                )));
            }
        }
    }
    if let Some(max_attempts) = options.max_attempts {
        if max_attempts < options.count {
            return Err(SayukiError::new(
                "--max-attempts must be at least as large as --count",
            ));
        }
    }
    for fragment in &options.fragments {
        if fragment.copies == 0 {
            return Err(SayukiError::new(format!(
                "fragment {} has zero copies",
                fragment.path.display()
            )));
        }
    }
    Ok(())
}

fn validate_genmer_pair_distances(
    rules: &[GenmerPairDistance],
    fragments: &[GenmerFragment],
    label: &str,
) -> Result<()> {
    for rule in rules {
        let fragment_count = fragments.len();
        for index in rule.fragment_pair() {
            if index >= fragment_count {
                return Err(SayukiError::new(format!(
                    "{} references fragment {}, but only {} fragment type(s) were provided",
                    label,
                    index + 1,
                    fragment_count
                )));
            }
        }
        let [left, right] = rule.fragment_pair();
        if left == right && fragments[left].copies < 2 {
            return Err(SayukiError::new(format!(
                "{} {} requires fragment {} to have at least two copies",
                label,
                rule.one_based_label(),
                left + 1
            )));
        }
    }
    Ok(())
}

fn validate_genmer_region_requirements(options: &GenmerOptions) -> Result<()> {
    if options.host_guest_region_requirements.is_empty() {
        return Ok(());
    }
    if options.host_guest_regions.is_empty() {
        return Err(SayukiError::new(
            "--host-guest-region-requirement requires at least one --host-guest-region",
        ));
    }

    let region_label_names = genmer_region_label_names(options);
    let known_labels = region_label_names
        .iter()
        .filter_map(|label| label.as_deref())
        .collect::<HashSet<_>>();
    for requirement in &options.host_guest_region_requirements {
        if requirement.key == "all" {
            continue;
        }
        if let Some(region) = requirement.key.strip_prefix("region:") {
            if let Ok(index) = region.parse::<usize>() {
                if index == 0 || index > options.host_guest_regions.len() {
                    return Err(SayukiError::new(format!(
                        "--host-guest-region-requirement references region {}, but only {} region(s) were provided",
                        index,
                        options.host_guest_regions.len()
                    )));
                }
            } else if !known_labels.contains(region) {
                return Err(SayukiError::new(format!(
                    "--host-guest-region-requirement references unknown region label {}",
                    region
                )));
            }
            continue;
        }
        if let Some(label) = requirement.key.strip_prefix("site:") {
            if !known_labels.contains(label) {
                return Err(SayukiError::new(format!(
                    "--host-guest-region-requirement references unknown site label {}",
                    label
                )));
            }
            continue;
        }
        return Err(SayukiError::new(format!(
            "--host-guest-region-requirement key must be all, region:<index|label>, or site:<label>, got {}",
            requirement.key
        )));
    }
    Ok(())
}

fn validate_nonzero_vector(vector: [f64; 3], label: &str) -> Result<()> {
    if vector.iter().any(|value| !value.is_finite()) {
        return Err(SayukiError::new(format!(
            "{} coordinates must be finite numbers",
            label
        )));
    }
    if norm(vector) <= f64::EPSILON {
        return Err(SayukiError::new(format!(
            "{} must be a non-zero vector",
            label
        )));
    }
    Ok(())
}

fn validate_optional_finite(value: Option<f64>, label: &str) -> Result<()> {
    if value.is_some_and(|item| !item.is_finite()) {
        return Err(SayukiError::new(format!(
            "{} must be a finite number",
            label
        )));
    }
    Ok(())
}

fn validate_optional_nonnegative(value: Option<f64>, label: &str) -> Result<()> {
    if value.is_some_and(|item| !item.is_finite() || item < 0.0) {
        return Err(SayukiError::new(format!(
            "{} must be a non-negative number",
            label
        )));
    }
    Ok(())
}

fn validate_genmer_fragment_selector(
    fragments: &[usize],
    available_fragments: &[GenmerFragment],
    label: &str,
) -> Result<()> {
    let fragment_count = available_fragments.len();
    for fragment in fragments {
        if *fragment == 0 || *fragment > fragment_count {
            return Err(SayukiError::new(format!(
                "{} values must be 1-based fragment indices between 1 and {}",
                label, fragment_count
            )));
        }
    }
    Ok(())
}

fn validate_genmer_pair_distance_windows(
    rules: &[GenmerPairDistanceWindow],
    fragments: &[GenmerFragment],
    label: &str,
) -> Result<()> {
    for rule in rules {
        let fragment_count = fragments.len();
        for index in rule.fragment_pair() {
            if index >= fragment_count {
                return Err(SayukiError::new(format!(
                    "{} references fragment {}, but only {} fragment type(s) were provided",
                    label,
                    index + 1,
                    fragment_count
                )));
            }
        }
        let [left, right] = rule.fragment_pair();
        if left == right && fragments[left].copies < 2 {
            return Err(SayukiError::new(format!(
                "{} {} requires fragment {} to have at least two copies",
                label,
                rule.one_based_label(),
                left + 1
            )));
        }
    }
    Ok(())
}

fn load_genmer_fragments(options: &GenmerOptions) -> Result<Vec<LoadedGenmerFragment>> {
    let mut loaded = Vec::new();
    for fragment in &options.fragments {
        let frames = read_xyz(&fragment.path, None)?;
        if frames.len() != 1 {
            return Err(SayukiError::new(format!(
                "generate genmer expects fragment {} to contain exactly one frame, got {}",
                fragment.path.display(),
                frames.len()
            )));
        }
        let frame = frames.into_iter().next().unwrap();
        if frame.atoms.is_empty() {
            return Err(SayukiError::new(format!(
                "generate genmer fragment {} contains no atoms",
                fragment.path.display()
            )));
        }
        loaded.push(LoadedGenmerFragment {
            path: fragment.path.clone(),
            copies: fragment.copies,
            centroid: frame_centroid(&frame),
            frame,
        });
    }
    Ok(loaded)
}

fn assemble_genmer_frame(
    fragments: &[LoadedGenmerFragment],
    options: &GenmerOptions,
    rng: &mut DeterministicRng,
) -> GenmerCandidate {
    let mut atoms = Vec::new();
    let mut fragment_ids = Vec::new();
    let mut fragment_type_ids = Vec::new();
    let mut fragment_instance = 0usize;
    let half_box = options.box_size / 2.0;
    let fixed_fragments = genmer_fixed_fragments(options);
    let placement_origin = options.placement_center.unwrap_or_else(|| {
        genmer_fixed_fragments_centroid(fragments, &fixed_fragments).unwrap_or([0.0, 0.0, 0.0])
    });
    for (fragment_type_index, fragment) in fragments.iter().enumerate() {
        for _ in 0..fragment.copies {
            fragment_instance += 1;
            if fixed_fragments.contains(&(fragment_type_index + 1)) {
                for atom in &fragment.frame.atoms {
                    atoms.push(atom.clone());
                    fragment_ids.push(fragment_instance);
                    fragment_type_ids.push(fragment_type_index + 1);
                }
                continue;
            }
            let angles = [
                rng.next_f64() * 360.0,
                rng.next_f64() * 360.0,
                rng.next_f64() * 360.0,
            ];
            let translation = genmer_fragment_translation(placement_origin, half_box, options, rng);
            for atom in &fragment.frame.atoms {
                atoms.push(transform_fragment_atom(
                    atom,
                    fragment.centroid,
                    angles,
                    translation,
                ));
                fragment_ids.push(fragment_instance);
                fragment_type_ids.push(fragment_type_index + 1);
            }
        }
    }
    GenmerCandidate {
        frame: Frame {
            atoms,
            comment: String::new(),
            source_index: 0,
            energy_hartree: None,
            charge: genmer_charge(fragments),
            multiplicity: genmer_multiplicity(fragments),
            metadata: HashMap::new(),
        },
        fragment_ids,
        fragment_type_ids,
    }
}

fn genmer_fixed_fragments_centroid(
    fragments: &[LoadedGenmerFragment],
    fixed_fragments: &[usize],
) -> Option<[f64; 3]> {
    let mut sum = [0.0, 0.0, 0.0];
    let mut count = 0usize;
    for fixed_fragment in fixed_fragments {
        let fragment = fragments.get(*fixed_fragment - 1)?;
        for atom in &fragment.frame.atoms {
            sum[0] += atom.x;
            sum[1] += atom.y;
            sum[2] += atom.z;
            count += 1;
        }
    }
    (count > 0).then(|| {
        let count = count as f64;
        [sum[0] / count, sum[1] / count, sum[2] / count]
    })
}

fn transform_fragment_atom(
    atom: &Atom,
    centroid: [f64; 3],
    angles_deg: [f64; 3],
    translation: [f64; 3],
) -> Atom {
    let point = [
        atom.x - centroid[0],
        atom.y - centroid[1],
        atom.z - centroid[2],
    ];
    let rotated = rotate_euler(point, angles_deg);
    Atom {
        symbol: atom.symbol.clone(),
        x: rotated[0] + translation[0],
        y: rotated[1] + translation[1],
        z: rotated[2] + translation[2],
        extra: atom.extra.clone(),
    }
}

fn genmer_fragment_translation(
    origin: [f64; 3],
    half_box: f64,
    options: &GenmerOptions,
    rng: &mut DeterministicRng,
) -> [f64; 3] {
    if options.placement_min_radius.is_some() || options.placement_max_radius.is_some() {
        let min_radius = options.placement_min_radius.unwrap_or(0.0);
        let max_radius = options.placement_max_radius.unwrap_or(half_box);
        random_shell_point(origin, min_radius, max_radius, rng)
    } else {
        [
            origin[0] + rng.next_range(-half_box, half_box),
            origin[1] + rng.next_range(-half_box, half_box),
            origin[2] + rng.next_range(-half_box, half_box),
        ]
    }
}

fn random_shell_point(
    origin: [f64; 3],
    min_radius: f64,
    max_radius: f64,
    rng: &mut DeterministicRng,
) -> [f64; 3] {
    let radius = if (max_radius - min_radius).abs() <= f64::EPSILON {
        min_radius
    } else {
        let min_cubed = min_radius.powi(3);
        let max_cubed = max_radius.powi(3);
        rng.next_range(min_cubed, max_cubed).cbrt()
    };
    let z = rng.next_range(-1.0, 1.0);
    let phi = rng.next_f64() * std::f64::consts::TAU;
    let radial_xy = (1.0 - z * z).max(0.0).sqrt();
    [
        origin[0] + radius * radial_xy * phi.cos(),
        origin[1] + radius * radial_xy * phi.sin(),
        origin[2] + radius * z,
    ]
}

fn rotate_euler(point: [f64; 3], angles_deg: [f64; 3]) -> [f64; 3] {
    let [ax, ay, az] = angles_deg.map(f64::to_radians);
    let (sin_x, cos_x) = ax.sin_cos();
    let (sin_y, cos_y) = ay.sin_cos();
    let (sin_z, cos_z) = az.sin_cos();

    let after_x = [
        point[0],
        point[1] * cos_x - point[2] * sin_x,
        point[1] * sin_x + point[2] * cos_x,
    ];
    let after_y = [
        after_x[0] * cos_y + after_x[2] * sin_y,
        after_x[1],
        -after_x[0] * sin_y + after_x[2] * cos_y,
    ];
    [
        after_y[0] * cos_z - after_y[1] * sin_z,
        after_y[0] * sin_z + after_y[1] * cos_z,
        after_y[2],
    ]
}

fn frame_centroid(frame: &Frame) -> [f64; 3] {
    let mut sum = [0.0, 0.0, 0.0];
    for atom in &frame.atoms {
        sum[0] += atom.x;
        sum[1] += atom.y;
        sum[2] += atom.z;
    }
    let count = frame.atoms.len() as f64;
    [sum[0] / count, sum[1] / count, sum[2] / count]
}

fn has_genmer_collision(fragment_ids: &[usize], frame: &Frame, min_distance: f64) -> bool {
    if min_distance <= 0.0 {
        return false;
    }
    for left in 0..frame.atoms.len() {
        for right in (left + 1)..frame.atoms.len() {
            if fragment_ids[left] == fragment_ids[right] {
                continue;
            }
            if distance(&frame.atoms[left], &frame.atoms[right]) < min_distance {
                return true;
            }
        }
    }
    false
}

fn genmer_host_guest_distance_reject(
    candidate: &GenmerCandidate,
    options: &GenmerOptions,
) -> Option<GenmerHostGuestDistanceReject> {
    let fixed_fragments = genmer_fixed_fragments(options);
    if fixed_fragments.is_empty() {
        return None;
    }
    if !genmer_host_guest_constraints_active(options) {
        return None;
    }
    let host_fragments = genmer_host_guest_host_fragments(options, &fixed_fragments);
    let guest_fragments = genmer_host_guest_guest_fragments(options, &fixed_fragments);

    let mut nearest_by_guest = HashMap::<usize, f64>::new();
    for host_idx in 0..candidate.frame.atoms.len() {
        if !host_fragments.contains(&candidate.fragment_type_ids[host_idx]) {
            continue;
        }
        for guest_idx in 0..candidate.frame.atoms.len() {
            if !guest_fragments.contains(&candidate.fragment_type_ids[guest_idx]) {
                continue;
            }
            let guest_fragment = candidate.fragment_ids[guest_idx];
            let distance = distance(
                &candidate.frame.atoms[host_idx],
                &candidate.frame.atoms[guest_idx],
            );
            nearest_by_guest
                .entry(guest_fragment)
                .and_modify(|nearest| *nearest = nearest.min(distance))
                .or_insert(distance);
        }
    }

    let nearest = nearest_by_guest.values().copied().collect::<Vec<_>>();
    if options
        .host_guest_min_distance
        .is_some_and(|minimum| nearest.iter().any(|distance| *distance < minimum))
    {
        return Some(GenmerHostGuestDistanceReject::Minimum);
    }
    if options
        .host_guest_max_distance
        .is_some_and(|maximum| nearest.iter().any(|distance| *distance > maximum))
    {
        return Some(GenmerHostGuestDistanceReject::Maximum);
    }
    if !options.host_guest_distance_windows.is_empty()
        && nearest.iter().any(|distance| {
            !options
                .host_guest_distance_windows
                .iter()
                .any(|window| window.contains(*distance))
        })
    {
        return Some(GenmerHostGuestDistanceReject::Window);
    }
    None
}

fn genmer_host_guest_centroid_distance_reject(
    candidate: &GenmerCandidate,
    options: &GenmerOptions,
) -> Option<GenmerHostGuestDistanceReject> {
    let fixed_fragments = genmer_fixed_fragments(options);
    if fixed_fragments.is_empty()
        && options.host_guest_centers.is_empty()
        && options.host_guest_regions.is_empty()
    {
        return None;
    }
    if !genmer_host_guest_centroid_constraints_active(options) {
        return None;
    }
    let host_fragments = genmer_host_guest_host_fragments(options, &fixed_fragments);
    let guest_fragments = genmer_host_guest_guest_fragments(options, &fixed_fragments);
    let centroids = genmer_fragment_centroids(candidate);
    let centers = genmer_host_guest_region_centers(&centroids, &host_fragments, options);
    if centers.is_empty() {
        return None;
    }

    let guest_centroids = centroids
        .iter()
        .filter(|(_, fragment_type_id, _)| guest_fragments.contains(fragment_type_id))
        .map(|(_, _, guest_centroid)| *guest_centroid)
        .collect::<Vec<_>>();
    let nearest = guest_centroids
        .iter()
        .map(|guest_centroid| {
            centers
                .iter()
                .map(|center| point_distance(*center, *guest_centroid))
                .fold(f64::INFINITY, f64::min)
        })
        .collect::<Vec<_>>();
    if options
        .host_guest_centroid_min_distance
        .is_some_and(|minimum| nearest.iter().any(|distance| *distance < minimum))
    {
        return Some(GenmerHostGuestDistanceReject::Minimum);
    }
    if options
        .host_guest_centroid_max_distance
        .is_some_and(|maximum| nearest.iter().any(|distance| *distance > maximum))
    {
        return Some(GenmerHostGuestDistanceReject::Maximum);
    }
    if !options.host_guest_centroid_distance_windows.is_empty()
        && nearest.iter().any(|distance| {
            !options
                .host_guest_centroid_distance_windows
                .iter()
                .any(|window| window.contains(*distance))
        })
    {
        return Some(GenmerHostGuestDistanceReject::Window);
    }
    if !options.host_guest_regions.is_empty()
        && guest_centroids.iter().any(|guest_centroid| {
            !options
                .host_guest_regions
                .iter()
                .any(|region| region.contains(*guest_centroid))
        })
    {
        return Some(GenmerHostGuestDistanceReject::RegionWindow);
    }
    if violates_genmer_region_requirements(candidate, options) {
        return Some(GenmerHostGuestDistanceReject::RegionRequirement);
    }
    None
}

fn genmer_host_guest_region_reject(
    candidate: &GenmerCandidate,
    options: &GenmerOptions,
) -> Option<GenmerHostGuestRegionReject> {
    if !genmer_host_guest_region_constraints_active(options) {
        return None;
    }
    let fixed_fragments = genmer_fixed_fragments(options);
    if fixed_fragments.is_empty()
        && options.host_guest_centers.is_empty()
        && options.host_guest_regions.is_empty()
    {
        return None;
    }
    let host_fragments = genmer_host_guest_host_fragments(options, &fixed_fragments);
    let guest_fragments = genmer_host_guest_guest_fragments(options, &fixed_fragments);
    let centroids = genmer_fragment_centroids(candidate);
    let centers = genmer_host_guest_region_centers(&centroids, &host_fragments, options);
    if centers.is_empty() {
        return None;
    }

    for (_, _, guest_centroid) in centroids
        .iter()
        .filter(|(_, fragment_type_id, _)| guest_fragments.contains(fragment_type_id))
    {
        let mut first_reject = None;
        let mut matched = false;
        for center in &centers {
            match genmer_guest_centroid_axis_plane_region_reject(*center, *guest_centroid, options)
            {
                Some(reason) => {
                    if first_reject.is_none() {
                        first_reject = Some(reason);
                    }
                }
                None => {
                    matched = true;
                    break;
                }
            }
        }
        if !matched {
            return first_reject;
        }
    }
    None
}

fn genmer_host_guest_region_centers(
    centroids: &[(usize, usize, [f64; 3])],
    host_fragments: &[usize],
    options: &GenmerOptions,
) -> Vec<[f64; 3]> {
    let mut centers = centroids
        .iter()
        .filter(|(_, fragment_type_id, _)| host_fragments.contains(fragment_type_id))
        .map(|(_, _, centroid)| *centroid)
        .collect::<Vec<_>>();
    centers.extend(options.host_guest_centers.iter().copied());
    centers.extend(
        options
            .host_guest_regions
            .iter()
            .map(|region| region.center),
    );
    centers
}

fn genmer_guest_centroid_axis_plane_region_reject(
    center: [f64; 3],
    guest_centroid: [f64; 3],
    options: &GenmerOptions,
) -> Option<GenmerHostGuestRegionReject> {
    let delta = [
        guest_centroid[0] - center[0],
        guest_centroid[1] - center[1],
        guest_centroid[2] - center[2],
    ];
    if let Some(axis) = options.host_guest_axis {
        let axis = normalize_vector(axis);
        let projection = dot(delta, axis);
        let radial_vector = [
            delta[0] - projection * axis[0],
            delta[1] - projection * axis[1],
            delta[2] - projection * axis[2],
        ];
        let radius = norm(radial_vector);
        if options
            .host_guest_axis_min_projection
            .is_some_and(|minimum| projection < minimum)
        {
            return Some(GenmerHostGuestRegionReject::AxisMinProjection);
        }
        if options
            .host_guest_axis_max_projection
            .is_some_and(|maximum| projection > maximum)
        {
            return Some(GenmerHostGuestRegionReject::AxisMaxProjection);
        }
        if options
            .host_guest_axis_min_radius
            .is_some_and(|minimum| radius < minimum)
        {
            return Some(GenmerHostGuestRegionReject::AxisMinRadius);
        }
        if options
            .host_guest_axis_max_radius
            .is_some_and(|maximum| radius > maximum)
        {
            return Some(GenmerHostGuestRegionReject::AxisMaxRadius);
        }
    }
    if let Some(normal) = options.host_guest_plane_normal {
        let normal = normalize_vector(normal);
        let projection = dot(delta, normal);
        let side = options
            .host_guest_plane_side
            .unwrap_or(GenmerPlaneSide::Positive);
        match side {
            GenmerPlaneSide::Positive if projection < 0.0 => {
                return Some(GenmerHostGuestRegionReject::PlaneSide);
            }
            GenmerPlaneSide::Negative if projection > 0.0 => {
                return Some(GenmerHostGuestRegionReject::PlaneSide);
            }
            _ => {}
        }
    }
    None
}

fn genmer_pair_distance_reject(
    candidate: &GenmerCandidate,
    options: &GenmerOptions,
) -> Option<GenmerPairDistanceReject> {
    if options.pair_min_distances.iter().any(|rule| {
        genmer_pair_nearest_distances(candidate, rule.fragment_pair())
            .into_iter()
            .any(|nearest| nearest < rule.distance)
    }) {
        return Some(GenmerPairDistanceReject::Minimum);
    }
    if options.pair_max_distances.iter().any(|rule| {
        genmer_pair_nearest_distances(candidate, rule.fragment_pair())
            .into_iter()
            .any(|nearest| nearest > rule.distance)
    }) {
        return Some(GenmerPairDistanceReject::Maximum);
    }
    if violates_genmer_pair_distance_windows(candidate, &options.pair_distance_windows) {
        return Some(GenmerPairDistanceReject::Window);
    }
    None
}

fn genmer_pair_centroid_distance_reject(
    candidate: &GenmerCandidate,
    options: &GenmerOptions,
) -> Option<GenmerPairDistanceReject> {
    if options.pair_centroid_min_distances.iter().any(|rule| {
        genmer_pair_centroid_distances(candidate, rule.fragment_pair())
            .into_iter()
            .any(|distance| distance < rule.distance)
    }) {
        return Some(GenmerPairDistanceReject::Minimum);
    }
    if options.pair_centroid_max_distances.iter().any(|rule| {
        genmer_pair_centroid_distances(candidate, rule.fragment_pair())
            .into_iter()
            .any(|distance| distance > rule.distance)
    }) {
        return Some(GenmerPairDistanceReject::Maximum);
    }
    if violates_genmer_pair_centroid_distance_windows(
        candidate,
        &options.pair_centroid_distance_windows,
    ) {
        return Some(GenmerPairDistanceReject::Window);
    }
    None
}

fn violates_genmer_pair_distance_windows(
    candidate: &GenmerCandidate,
    windows: &[GenmerPairDistanceWindow],
) -> bool {
    windows.iter().any(|rule| {
        let fragment_pair = rule.fragment_pair();
        genmer_pair_nearest_distances(candidate, fragment_pair)
            .into_iter()
            .any(|distance| !genmer_distance_matches_any_window(distance, fragment_pair, windows))
    })
}

fn violates_genmer_pair_centroid_distance_windows(
    candidate: &GenmerCandidate,
    windows: &[GenmerPairDistanceWindow],
) -> bool {
    windows.iter().any(|rule| {
        let fragment_pair = rule.fragment_pair();
        genmer_pair_centroid_distances(candidate, fragment_pair)
            .into_iter()
            .any(|distance| !genmer_distance_matches_any_window(distance, fragment_pair, windows))
    })
}

fn genmer_distance_matches_any_window(
    distance: f64,
    fragment_pair: [usize; 2],
    windows: &[GenmerPairDistanceWindow],
) -> bool {
    windows
        .iter()
        .filter(|window| window.fragment_pair() == fragment_pair)
        .any(|window| window.contains(distance))
}

fn genmer_pair_nearest_distances(
    candidate: &GenmerCandidate,
    fragment_pair: [usize; 2],
) -> Vec<f64> {
    let requested_pair = (fragment_pair[0], fragment_pair[1]);
    let mut nearest_by_pair = HashMap::<(usize, usize), f64>::new();
    for left in 0..candidate.frame.atoms.len() {
        for right in (left + 1)..candidate.frame.atoms.len() {
            if candidate.fragment_ids[left] == candidate.fragment_ids[right] {
                continue;
            }
            let type_pair = sorted_pair(
                candidate.fragment_type_ids[left] - 1,
                candidate.fragment_type_ids[right] - 1,
            );
            if type_pair != requested_pair {
                continue;
            }
            let instance_pair =
                sorted_pair(candidate.fragment_ids[left], candidate.fragment_ids[right]);
            let distance = distance(&candidate.frame.atoms[left], &candidate.frame.atoms[right]);
            nearest_by_pair
                .entry(instance_pair)
                .and_modify(|nearest| *nearest = nearest.min(distance))
                .or_insert(distance);
        }
    }
    nearest_by_pair.into_values().collect()
}

fn genmer_pair_centroid_distances(
    candidate: &GenmerCandidate,
    fragment_pair: [usize; 2],
) -> Vec<f64> {
    let requested_pair = (fragment_pair[0], fragment_pair[1]);
    let centroids = genmer_fragment_centroids(candidate);
    let mut distances = Vec::new();
    for left in 0..centroids.len() {
        for right in (left + 1)..centroids.len() {
            let type_pair = sorted_pair(centroids[left].1 - 1, centroids[right].1 - 1);
            if type_pair != requested_pair {
                continue;
            }
            distances.push(point_distance(centroids[left].2, centroids[right].2));
        }
    }
    distances
}

fn genmer_fragment_centroids(candidate: &GenmerCandidate) -> Vec<(usize, usize, [f64; 3])> {
    let mut sums = HashMap::<usize, (usize, [f64; 3], usize)>::new();
    for (idx, atom) in candidate.frame.atoms.iter().enumerate() {
        let fragment_id = candidate.fragment_ids[idx];
        let fragment_type_id = candidate.fragment_type_ids[idx];
        sums.entry(fragment_id)
            .and_modify(|(_, sum, count)| {
                sum[0] += atom.x;
                sum[1] += atom.y;
                sum[2] += atom.z;
                *count += 1;
            })
            .or_insert((fragment_type_id, [atom.x, atom.y, atom.z], 1));
    }

    sums.into_iter()
        .map(|(fragment_id, (fragment_type_id, sum, count))| {
            let count = count as f64;
            (
                fragment_id,
                fragment_type_id,
                [sum[0] / count, sum[1] / count, sum[2] / count],
            )
        })
        .collect()
}

fn sorted_pair(left: usize, right: usize) -> (usize, usize) {
    if left <= right {
        (left, right)
    } else {
        (right, left)
    }
}

fn genmer_pair_distance_list_label(rules: &[GenmerPairDistance]) -> String {
    if rules.is_empty() {
        "off".to_string()
    } else {
        rules
            .iter()
            .map(GenmerPairDistance::one_based_label)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn genmer_pair_distance_window_list_label(rules: &[GenmerPairDistanceWindow]) -> String {
    if rules.is_empty() {
        "off".to_string()
    } else {
        rules
            .iter()
            .map(GenmerPairDistanceWindow::one_based_label)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn genmer_distance_window_list_label(windows: &[GenmerDistanceWindow]) -> String {
    if windows.is_empty() {
        "off".to_string()
    } else {
        windows
            .iter()
            .map(GenmerDistanceWindow::label)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn genmer_center_list_label(centers: &[[f64; 3]]) -> String {
    if centers.is_empty() {
        "off".to_string()
    } else {
        centers
            .iter()
            .map(|center| genmer_center_label(*center))
            .collect::<Vec<_>>()
            .join("; ")
    }
}

fn genmer_centroid_region_list_label(regions: &[GenmerCentroidRegion]) -> String {
    if regions.is_empty() {
        "off".to_string()
    } else {
        regions
            .iter()
            .map(GenmerCentroidRegion::label)
            .collect::<Vec<_>>()
            .join("; ")
    }
}

fn genmer_fragment_label_list_label(labels: &[GenmerFragmentLabel]) -> String {
    if labels.is_empty() {
        "off".to_string()
    } else {
        labels
            .iter()
            .map(GenmerFragmentLabel::one_based_label)
            .collect::<Vec<_>>()
            .join(",")
    }
}

fn genmer_region_label_list_label(labels: &[GenmerRegionLabel]) -> String {
    if labels.is_empty() {
        "off".to_string()
    } else {
        labels
            .iter()
            .map(GenmerRegionLabel::one_based_label)
            .collect::<Vec<_>>()
            .join(",")
    }
}

fn genmer_acceptance_quota_list_label(quotas: &[GenmerAcceptanceQuota]) -> String {
    if quotas.is_empty() {
        "off".to_string()
    } else {
        quotas
            .iter()
            .map(GenmerAcceptanceQuota::label)
            .collect::<Vec<_>>()
            .join(",")
    }
}

fn genmer_region_requirement_list_label(requirements: &[GenmerRegionRequirement]) -> String {
    if requirements.is_empty() {
        "off".to_string()
    } else {
        requirements
            .iter()
            .map(GenmerRegionRequirement::label)
            .collect::<Vec<_>>()
            .join(",")
    }
}

fn genmer_charge(fragments: &[LoadedGenmerFragment]) -> Option<i32> {
    let mut total = 0i32;
    for fragment in fragments {
        let charge = fragment.frame.charge?;
        total += charge * fragment.copies as i32;
    }
    Some(total)
}

fn genmer_multiplicity(fragments: &[LoadedGenmerFragment]) -> Option<i32> {
    let all_closed_shell = fragments.iter().all(|fragment| {
        fragment.frame.multiplicity == Some(1)
            || (fragment.frame.multiplicity.is_none() && fragment.frame.charge.is_none())
    });
    all_closed_shell.then_some(1)
}

fn genmer_comment(
    index: usize,
    options: &GenmerOptions,
    fragments: &[LoadedGenmerFragment],
    frame: &Frame,
) -> String {
    let fragment_summary = fragments
        .iter()
        .enumerate()
        .map(|(idx, fragment)| format!("{}:{}x", idx + 1, fragment.copies))
        .collect::<Vec<_>>()
        .join(",");
    let spin_prefix = frame
        .charge
        .zip(frame.multiplicity)
        .map(|(charge, multiplicity)| format!("{} {} ", charge, multiplicity))
        .unwrap_or_default();
    let dedup_comment = options
        .dedup_threshold
        .map(|threshold| format!(" genmer_dedup_thresh={:.6}", threshold))
        .unwrap_or_default();
    let dedup_mode_comment = format!(" genmer_dedup_mode={}", options.dedup_mode.as_str());
    let fragment_labels_comment = if options.fragment_labels.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_fragment_labels='{}'",
            genmer_fragment_label_list_label(&options.fragment_labels)
        )
    };
    let acceptance_quotas_comment = if options.acceptance_quotas.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_acceptance_quotas='{}'",
            genmer_acceptance_quota_list_label(&options.acceptance_quotas)
        )
    };
    let fixed_fragments = genmer_fixed_fragments(options);
    let fixed_comment = match fixed_fragments.as_slice() {
        [] => String::new(),
        [index] => format!(" genmer_fixed_fragment={}", index),
        _ => format!(
            " genmer_fixed_fragments='{}'",
            genmer_fixed_fragment_label(&fixed_fragments)
        ),
    };
    let center_comment = options
        .placement_center
        .map(|center| format!(" genmer_placement_center='{}'", genmer_center_label(center)))
        .unwrap_or_default();
    let min_radius_comment = options
        .placement_min_radius
        .map(|radius| format!(" genmer_min_radius={:.6}", radius))
        .unwrap_or_default();
    let max_radius_comment = options
        .placement_max_radius
        .map(|radius| format!(" genmer_max_radius={:.6}", radius))
        .unwrap_or_default();
    let host_guest_min_comment = options
        .host_guest_min_distance
        .map(|distance| format!(" genmer_host_guest_min_distance={:.6}", distance))
        .unwrap_or_default();
    let host_guest_max_comment = options
        .host_guest_max_distance
        .map(|distance| format!(" genmer_host_guest_max_distance={:.6}", distance))
        .unwrap_or_default();
    let host_guest_windows_comment = if options.host_guest_distance_windows.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_host_guest_distance_windows='{}'",
            genmer_distance_window_list_label(&options.host_guest_distance_windows)
        )
    };
    let host_guest_centroid_min_comment = options
        .host_guest_centroid_min_distance
        .map(|distance| format!(" genmer_host_guest_centroid_min_distance={:.6}", distance))
        .unwrap_or_default();
    let host_guest_centroid_max_comment = options
        .host_guest_centroid_max_distance
        .map(|distance| format!(" genmer_host_guest_centroid_max_distance={:.6}", distance))
        .unwrap_or_default();
    let host_guest_centroid_windows_comment =
        if options.host_guest_centroid_distance_windows.is_empty() {
            String::new()
        } else {
            format!(
                " genmer_host_guest_centroid_distance_windows='{}'",
                genmer_distance_window_list_label(&options.host_guest_centroid_distance_windows)
            )
        };
    let host_guest_centers_comment = if options.host_guest_centers.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_host_guest_centers='{}'",
            genmer_center_list_label(&options.host_guest_centers)
        )
    };
    let host_guest_regions_comment = if options.host_guest_regions.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_host_guest_regions='{}'",
            genmer_centroid_region_list_label(&options.host_guest_regions)
        )
    };
    let host_guest_region_labels_comment = if options.host_guest_region_labels.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_host_guest_region_labels='{}'",
            genmer_region_label_list_label(&options.host_guest_region_labels)
        )
    };
    let host_guest_region_requirements_comment =
        if options.host_guest_region_requirements.is_empty() {
            String::new()
        } else {
            format!(
                " genmer_host_guest_region_requirements='{}'",
                genmer_region_requirement_list_label(&options.host_guest_region_requirements)
            )
        };
    let host_guest_axis_comment = options
        .host_guest_axis
        .map(|axis| format!(" genmer_host_guest_axis='{}'", genmer_center_label(axis)))
        .unwrap_or_default();
    let host_guest_axis_min_projection_comment = options
        .host_guest_axis_min_projection
        .map(|projection| format!(" genmer_host_guest_axis_min_projection={:.6}", projection))
        .unwrap_or_default();
    let host_guest_axis_max_projection_comment = options
        .host_guest_axis_max_projection
        .map(|projection| format!(" genmer_host_guest_axis_max_projection={:.6}", projection))
        .unwrap_or_default();
    let host_guest_axis_min_radius_comment = options
        .host_guest_axis_min_radius
        .map(|radius| format!(" genmer_host_guest_axis_min_radius={:.6}", radius))
        .unwrap_or_default();
    let host_guest_axis_max_radius_comment = options
        .host_guest_axis_max_radius
        .map(|radius| format!(" genmer_host_guest_axis_max_radius={:.6}", radius))
        .unwrap_or_default();
    let host_guest_plane_normal_comment = options
        .host_guest_plane_normal
        .map(|normal| {
            format!(
                " genmer_host_guest_plane_normal='{}'",
                genmer_center_label(normal)
            )
        })
        .unwrap_or_default();
    let host_guest_plane_side_comment = options
        .host_guest_plane_side
        .map(|side| format!(" genmer_host_guest_plane_side={}", side.as_str()))
        .unwrap_or_default();
    let host_guest_hosts = normalize_genmer_fragment_selector(&options.host_guest_host_fragments);
    let host_guest_hosts_comment = if host_guest_hosts.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_host_guest_hosts='{}'",
            genmer_fixed_fragment_label(&host_guest_hosts)
        )
    };
    let host_guest_guests = normalize_genmer_fragment_selector(&options.host_guest_guest_fragments);
    let host_guest_guests_comment = if host_guest_guests.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_host_guest_guests='{}'",
            genmer_fixed_fragment_label(&host_guest_guests)
        )
    };
    let pair_min_comment = if options.pair_min_distances.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_pair_min_distances='{}'",
            genmer_pair_distance_list_label(&options.pair_min_distances)
        )
    };
    let pair_max_comment = if options.pair_max_distances.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_pair_max_distances='{}'",
            genmer_pair_distance_list_label(&options.pair_max_distances)
        )
    };
    let pair_centroid_min_comment = if options.pair_centroid_min_distances.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_pair_centroid_min_distances='{}'",
            genmer_pair_distance_list_label(&options.pair_centroid_min_distances)
        )
    };
    let pair_centroid_max_comment = if options.pair_centroid_max_distances.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_pair_centroid_max_distances='{}'",
            genmer_pair_distance_list_label(&options.pair_centroid_max_distances)
        )
    };
    let pair_window_comment = if options.pair_distance_windows.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_pair_distance_windows='{}'",
            genmer_pair_distance_window_list_label(&options.pair_distance_windows)
        )
    };
    let pair_centroid_window_comment = if options.pair_centroid_distance_windows.is_empty() {
        String::new()
    } else {
        format!(
            " genmer_pair_centroid_distance_windows='{}'",
            genmer_pair_distance_window_list_label(&options.pair_centroid_distance_windows)
        )
    };
    format!(
        "{}generator=genmer genmer_index={} seed={} genmer_fragments='{}' genmer_fragment_types={} genmer_total_copies={} genmer_box_size={:.6} genmer_min_distance={:.6}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}",
        spin_prefix,
        index,
        options.seed,
        fragment_summary,
        fragments.len(),
        fragments.iter().map(|fragment| fragment.copies).sum::<usize>(),
        options.box_size,
        options.min_distance,
        dedup_comment,
        dedup_mode_comment,
        fragment_labels_comment,
        acceptance_quotas_comment,
        fixed_comment,
        center_comment,
        min_radius_comment,
        max_radius_comment,
        host_guest_min_comment,
        host_guest_max_comment,
        host_guest_windows_comment,
        host_guest_centroid_min_comment,
        host_guest_centroid_max_comment,
        host_guest_centroid_windows_comment,
        host_guest_centers_comment,
        host_guest_regions_comment,
        host_guest_region_labels_comment,
        host_guest_region_requirements_comment,
        host_guest_axis_comment,
        host_guest_axis_min_projection_comment,
        host_guest_axis_max_projection_comment,
        host_guest_axis_min_radius_comment,
        host_guest_axis_max_radius_comment,
        host_guest_plane_normal_comment,
        host_guest_plane_side_comment,
        host_guest_hosts_comment,
        host_guest_guests_comment,
        pair_min_comment,
        pair_max_comment,
        pair_centroid_min_comment,
        pair_centroid_max_comment,
        pair_window_comment,
        pair_centroid_window_comment
    )
}

fn genmer_center_label(center: [f64; 3]) -> String {
    format!("{:.6},{:.6},{:.6}", center[0], center[1], center[2])
}

fn validate_torsion_combinations(options: &GentorOptions, torsion_count: usize) -> Result<()> {
    if torsion_count == 0 {
        return Err(SayukiError::new(
            "generate gentor found no torsions; add explicit --torsion entries or check the input geometry",
        ));
    }
    let bins = angle_bins(options.angle_step_deg)?;
    let mut combinations = 1usize;
    for _ in 0..torsion_count {
        combinations = combinations.saturating_mul(bins);
    }
    if options.count > combinations {
        return Err(SayukiError::new(format!(
            "--count {} exceeds {} unique torsion angle combination(s) from --angle-step {}",
            options.count, combinations, options.angle_step_deg
        )));
    }
    Ok(())
}

fn resolve_gentor_torsions(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    options: &GentorOptions,
) -> Result<Vec<Torsion>> {
    let mut torsions = options.torsions.clone();
    if options.auto_torsions {
        let auto_torsions = detect_rotatable_torsions_from_bonds(frame, bonds, options.rotor_mode)?
            .into_iter()
            .filter(|torsion| auto_torsion_passes_bond_filters(frame, torsion, options))
            .collect::<Vec<_>>();
        torsions.extend(auto_torsions);
    }
    let mut seen = HashSet::new();
    torsions.retain(|torsion| seen.insert(torsion.atoms()));
    Ok(torsions)
}

fn auto_torsion_passes_bond_filters(
    frame: &Frame,
    torsion: &Torsion,
    options: &GentorOptions,
) -> bool {
    let central_bond = torsion.central_bond();
    if !options.auto_include_bonds.is_empty()
        && !options
            .auto_include_bonds
            .iter()
            .any(|bond| bond == &central_bond)
    {
        return false;
    }
    if options
        .auto_exclude_bonds
        .iter()
        .any(|bond| bond == &central_bond)
    {
        return false;
    }
    if !options.auto_include_patterns.is_empty()
        && !options.auto_include_patterns.iter().any(|pattern| {
            pattern.matches(
                &frame.atoms[central_bond.atoms[0]],
                &frame.atoms[central_bond.atoms[1]],
            )
        })
    {
        return false;
    }
    if options.auto_exclude_patterns.iter().any(|pattern| {
        pattern.matches(
            &frame.atoms[central_bond.atoms[0]],
            &frame.atoms[central_bond.atoms[1]],
        )
    }) {
        return false;
    }
    if !options.auto_include_atoms.is_empty()
        && !central_bond
            .atoms
            .iter()
            .any(|atom| options.auto_include_atoms.contains(atom))
    {
        return false;
    }
    !central_bond
        .atoms
        .iter()
        .any(|atom| options.auto_exclude_atoms.contains(atom))
}

pub fn detect_rotatable_torsions(frame: &Frame) -> Result<Vec<Torsion>> {
    detect_rotatable_torsions_with_mode(frame, RotorMode::Simple)
}

pub fn detect_rotatable_torsions_with_mode(
    frame: &Frame,
    rotor_mode: RotorMode,
) -> Result<Vec<Torsion>> {
    let bonds = infer_bonds(frame);
    detect_rotatable_torsions_from_bonds(frame, &bonds, rotor_mode)
}

fn detect_rotatable_torsions_from_bonds(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    rotor_mode: RotorMode,
) -> Result<Vec<Torsion>> {
    let mut torsions = Vec::new();
    for b in 0..frame.atoms.len() {
        if is_hydrogen(&frame.atoms[b]) {
            continue;
        }
        let mut neighbors = bonds[b].iter().copied().collect::<Vec<_>>();
        neighbors.sort_unstable();
        for c in neighbors {
            if b >= c || is_hydrogen(&frame.atoms[c]) {
                continue;
            }
            if connected_without_edge(bonds, b, c, (b, c)) {
                continue;
            }
            if rotor_mode == RotorMode::Chemical
                && is_chemically_restricted_rotor(frame, bonds, b, c)
            {
                continue;
            }
            let left = preferred_torsion_endpoint(frame, bonds, b, c);
            let right = preferred_torsion_endpoint(frame, bonds, c, b);
            if let (Some(a), Some(d)) = (left, right) {
                torsions.push(Torsion {
                    atoms: [a, b, c, d],
                });
            }
        }
    }
    Ok(torsions)
}

fn is_chemically_restricted_rotor(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    left: usize,
    right: usize,
) -> bool {
    is_short_bond(frame, left, right)
        || is_metal_coordination_bond(frame, left, right)
        || is_metal_adjacent_coordination_bond(frame, bonds, left, right)
        || is_acyl_hetero_bond(frame, bonds, left, right)
        || is_conjugated_bridge(frame, bonds, left, right)
        || is_biaryl_bond(frame, bonds, left, right)
        || is_aromatic_boundary_bond(frame, bonds, left, right)
}

fn is_short_bond(frame: &Frame, left: usize, right: usize) -> bool {
    let reference =
        covalent_radius(&frame.atoms[left].symbol) + covalent_radius(&frame.atoms[right].symbol);
    distance(&frame.atoms[left], &frame.atoms[right]) < reference * SHORT_BOND_RATIO
}

fn is_metal_coordination_bond(frame: &Frame, left: usize, right: usize) -> bool {
    is_metal_atom(&frame.atoms[left]) || is_metal_atom(&frame.atoms[right])
}

fn is_metal_adjacent_coordination_bond(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    left: usize,
    right: usize,
) -> bool {
    is_metal_bound_donor_atom(frame, bonds, left) || is_metal_bound_donor_atom(frame, bonds, right)
}

fn is_metal_bound_donor_atom(frame: &Frame, bonds: &[HashSet<usize>], atom: usize) -> bool {
    is_coordination_donor_atom(&frame.atoms[atom])
        && bonds[atom]
            .iter()
            .copied()
            .any(|neighbor| is_metal_atom(&frame.atoms[neighbor]))
}

fn is_coordination_donor_atom(atom: &Atom) -> bool {
    matches!(
        atom.symbol.trim().to_ascii_uppercase().as_str(),
        "N" | "O" | "P" | "S"
    )
}

fn is_acyl_hetero_bond(frame: &Frame, bonds: &[HashSet<usize>], left: usize, right: usize) -> bool {
    is_carbonyl_carbon_to_hetero(frame, bonds, left, right)
        || is_carbonyl_carbon_to_hetero(frame, bonds, right, left)
}

fn is_carbonyl_carbon_to_hetero(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    carbon: usize,
    hetero: usize,
) -> bool {
    if !is_element(&frame.atoms[carbon], "C") || !is_acyl_hetero_atom(&frame.atoms[hetero]) {
        return false;
    }
    bonds[carbon].iter().copied().any(|neighbor| {
        neighbor != hetero
            && is_element(&frame.atoms[neighbor], "O")
            && distance(&frame.atoms[carbon], &frame.atoms[neighbor]) <= CARBONYL_CO_MAX
    })
}

fn is_acyl_hetero_atom(atom: &Atom) -> bool {
    is_element(atom, "N") || is_element(atom, "O") || is_element(atom, "S")
}

fn is_conjugated_bridge(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    left: usize,
    right: usize,
) -> bool {
    has_pi_neighbor(frame, bonds, left, right) && has_pi_neighbor(frame, bonds, right, left)
}

fn is_biaryl_bond(frame: &Frame, bonds: &[HashSet<usize>], left: usize, right: usize) -> bool {
    is_aromatic_ring_atom(frame, bonds, left) && is_aromatic_ring_atom(frame, bonds, right)
}

fn is_aromatic_boundary_bond(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    left: usize,
    right: usize,
) -> bool {
    is_aromatic_boundary_direction(frame, bonds, left, right)
        || is_aromatic_boundary_direction(frame, bonds, right, left)
}

fn is_aromatic_boundary_direction(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    aromatic: usize,
    partner: usize,
) -> bool {
    if !is_aromatic_ring_atom(frame, bonds, aromatic)
        || is_aromatic_ring_atom(frame, bonds, partner)
    {
        return false;
    }
    is_hetero_atom(&frame.atoms[partner]) || has_pi_neighbor(frame, bonds, partner, aromatic)
}

fn is_aromatic_ring_atom(frame: &Frame, bonds: &[HashSet<usize>], atom: usize) -> bool {
    if !is_pi_capable_atom(&frame.atoms[atom]) {
        return false;
    }
    let mut neighbors = bonds[atom]
        .iter()
        .copied()
        .filter(|neighbor| {
            is_pi_capable_atom(&frame.atoms[*neighbor]) && is_pi_like_bond(frame, atom, *neighbor)
        })
        .collect::<Vec<_>>();
    neighbors.sort_unstable();

    for (left_idx, &left) in neighbors.iter().enumerate() {
        for &right in &neighbors[(left_idx + 1)..] {
            if let Some(path_len) = shortest_path_without_atom(bonds, left, right, atom) {
                let ring_size = path_len + 2;
                if (5..=6).contains(&ring_size) {
                    return true;
                }
            }
        }
    }
    is_loose_aromatic_ring_atom(frame, bonds, atom)
}

fn is_loose_aromatic_ring_atom(frame: &Frame, bonds: &[HashSet<usize>], atom: usize) -> bool {
    let mut neighbors = bonds[atom]
        .iter()
        .copied()
        .filter(|neighbor| {
            is_pi_capable_atom(&frame.atoms[*neighbor])
                && is_loose_aromatic_candidate_bond(frame, atom, *neighbor)
        })
        .collect::<Vec<_>>();
    neighbors.sort_unstable();

    for (left_idx, &left) in neighbors.iter().enumerate() {
        for &right in &neighbors[(left_idx + 1)..] {
            if !is_pi_like_bond(frame, atom, left) && !is_pi_like_bond(frame, atom, right) {
                continue;
            }
            if path_supports_loose_aromatic_ring(frame, bonds, left, right, atom) {
                return true;
            }
        }
    }
    false
}

fn is_loose_aromatic_candidate_bond(frame: &Frame, left: usize, right: usize) -> bool {
    let reference =
        covalent_radius(&frame.atoms[left].symbol) + covalent_radius(&frame.atoms[right].symbol);
    distance(&frame.atoms[left], &frame.atoms[right]) < reference * AROMATIC_LOOSE_BOND_RATIO
}

fn path_supports_loose_aromatic_ring(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    start: usize,
    target: usize,
    excluded_atom: usize,
) -> bool {
    let mut visited = vec![[false; 2]; bonds.len()];
    let mut queue = VecDeque::new();
    visited[excluded_atom] = [true; 2];
    visited[start][0] = true;
    queue.push_back((start, 0usize, false));
    while let Some((atom, depth, has_strict_pi_bond)) = queue.pop_front() {
        if atom == target {
            let ring_size = depth + 2;
            if (5..=6).contains(&ring_size) && has_strict_pi_bond {
                return true;
            }
            continue;
        }
        for &next in &bonds[atom] {
            if !is_pi_capable_atom(&frame.atoms[next])
                || !is_loose_aromatic_candidate_bond(frame, atom, next)
            {
                continue;
            }
            let next_has_strict = has_strict_pi_bond || is_pi_like_bond(frame, atom, next);
            let state = usize::from(next_has_strict);
            if visited[next][state] {
                continue;
            }
            visited[next][state] = true;
            queue.push_back((next, depth + 1, next_has_strict));
        }
    }
    false
}

fn shortest_path_without_atom(
    bonds: &[HashSet<usize>],
    start: usize,
    target: usize,
    excluded_atom: usize,
) -> Option<usize> {
    let mut visited = vec![false; bonds.len()];
    let mut queue = VecDeque::new();
    visited[excluded_atom] = true;
    visited[start] = true;
    queue.push_back((start, 0usize));
    while let Some((atom, depth)) = queue.pop_front() {
        if atom == target {
            return Some(depth);
        }
        for &next in &bonds[atom] {
            if visited[next] {
                continue;
            }
            visited[next] = true;
            queue.push_back((next, depth + 1));
        }
    }
    None
}

fn is_pi_like_bond(frame: &Frame, left: usize, right: usize) -> bool {
    let reference =
        covalent_radius(&frame.atoms[left].symbol) + covalent_radius(&frame.atoms[right].symbol);
    distance(&frame.atoms[left], &frame.atoms[right]) < reference * AROMATIC_BOND_RATIO
}

fn has_pi_neighbor(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    center: usize,
    excluded: usize,
) -> bool {
    bonds[center].iter().copied().any(|neighbor| {
        neighbor != excluded
            && !is_hydrogen(&frame.atoms[neighbor])
            && is_short_bond(frame, center, neighbor)
    })
}

fn preferred_torsion_endpoint(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    center: usize,
    excluded: usize,
) -> Option<usize> {
    let mut candidates = bonds[center]
        .iter()
        .copied()
        .filter(|idx| *idx != excluded)
        .collect::<Vec<_>>();
    candidates.sort_by_key(|idx| {
        (
            is_hydrogen(&frame.atoms[*idx]),
            usize::MAX - bonds[*idx].len(),
            *idx,
        )
    });
    candidates.first().copied()
}

fn connected_without_edge(
    bonds: &[HashSet<usize>],
    start: usize,
    target: usize,
    skipped_edge: (usize, usize),
) -> bool {
    let mut visited = vec![false; bonds.len()];
    let mut queue = VecDeque::new();
    visited[start] = true;
    queue.push_back(start);
    while let Some(atom) = queue.pop_front() {
        if atom == target {
            return true;
        }
        for &next in &bonds[atom] {
            if same_edge((atom, next), skipped_edge) || visited[next] {
                continue;
            }
            visited[next] = true;
            queue.push_back(next);
        }
    }
    false
}

fn same_edge(left: (usize, usize), right: (usize, usize)) -> bool {
    (left.0 == right.0 && left.1 == right.1) || (left.0 == right.1 && left.1 == right.0)
}

fn validate_torsions(frame: &Frame, torsions: &[Torsion]) -> Result<()> {
    for torsion in torsions {
        for index in torsion.atoms {
            if index >= frame.atoms.len() {
                return Err(SayukiError::new(format!(
                    "torsion {} references atom {}, but input has only {} atom(s)",
                    torsion.one_based_label(),
                    index + 1,
                    frame.atoms.len()
                )));
            }
        }
        let axis = vector_between(
            &frame.atoms[torsion.atoms[1]],
            &frame.atoms[torsion.atoms[2]],
        );
        if norm(axis) < AXIS_EPSILON {
            return Err(SayukiError::new(format!(
                "torsion {} has a zero-length central axis",
                torsion.one_based_label()
            )));
        }
    }
    Ok(())
}

fn validate_bond_specs(frame: &Frame, bonds: &[BondSpec], label: &str) -> Result<()> {
    for bond in bonds {
        for index in bond.atoms {
            if index >= frame.atoms.len() {
                return Err(SayukiError::new(format!(
                    "{} references atom {}, but input has only {} atom(s)",
                    label,
                    index + 1,
                    frame.atoms.len()
                )));
            }
        }
    }
    Ok(())
}

fn validate_atom_indices(frame: &Frame, atoms: &[usize], label: &str) -> Result<()> {
    for index in atoms {
        if *index >= frame.atoms.len() {
            return Err(SayukiError::new(format!(
                "{} references atom {}, but input has only {} atom(s)",
                label,
                index + 1,
                frame.atoms.len()
            )));
        }
    }
    Ok(())
}

fn angle_bins(angle_step_deg: f64) -> Result<usize> {
    if !angle_step_deg.is_finite() || angle_step_deg <= 0.0 || angle_step_deg > 360.0 {
        return Err(SayukiError::new(
            "--angle-step must be a number in the range (0, 360]",
        ));
    }
    let bins = (360.0 / angle_step_deg).round();
    if bins < 1.0 || (bins * angle_step_deg - 360.0).abs() > 1.0e-6 {
        return Err(SayukiError::new(
            "--angle-step must divide 360 degrees exactly, e.g. 60, 90, 120, or 180",
        ));
    }
    Ok(bins as usize)
}

fn gentor_comment(
    index: usize,
    options: &GentorOptions,
    torsions: &[Torsion],
    angles_deg: &[f64],
    base: &Frame,
) -> String {
    let torsions = torsions
        .iter()
        .map(Torsion::one_based_label)
        .collect::<Vec<_>>()
        .join(",");
    let angles = angles_deg
        .iter()
        .map(|angle| format!("{:.6}", angle))
        .collect::<Vec<_>>()
        .join(",");
    let spin_prefix = base
        .charge
        .zip(base.multiplicity)
        .map(|(charge, multiplicity)| format!("{} {} ", charge, multiplicity))
        .unwrap_or_default();
    let original_comment = if base.comment.trim().is_empty() {
        String::new()
    } else {
        format!(
            " original_comment='{}'",
            base.comment.trim().replace('\'', "\\'")
        )
    };
    let dedup_comment = options
        .dedup_threshold
        .map(|threshold| format!(" gentor_dedup_thresh={:.6}", threshold))
        .unwrap_or_default();
    let include_comment = if options.auto_include_bonds.is_empty() {
        String::new()
    } else {
        format!(
            " gentor_auto_include_bonds='{}'",
            options
                .auto_include_bonds
                .iter()
                .map(BondSpec::one_based_label)
                .collect::<Vec<_>>()
                .join(",")
        )
    };
    let exclude_comment = if options.auto_exclude_bonds.is_empty() {
        String::new()
    } else {
        format!(
            " gentor_auto_exclude_bonds='{}'",
            options
                .auto_exclude_bonds
                .iter()
                .map(BondSpec::one_based_label)
                .collect::<Vec<_>>()
                .join(",")
        )
    };
    let include_pattern_comment = if options.auto_include_patterns.is_empty() {
        String::new()
    } else {
        format!(
            " gentor_auto_include_patterns='{}'",
            gentor_pattern_list_label(&options.auto_include_patterns)
        )
    };
    let exclude_pattern_comment = if options.auto_exclude_patterns.is_empty() {
        String::new()
    } else {
        format!(
            " gentor_auto_exclude_patterns='{}'",
            gentor_pattern_list_label(&options.auto_exclude_patterns)
        )
    };
    let include_atoms_comment = if options.auto_include_atoms.is_empty() {
        String::new()
    } else {
        format!(
            " gentor_auto_include_atoms='{}'",
            atom_list_label(&options.auto_include_atoms)
        )
    };
    let exclude_atoms_comment = if options.auto_exclude_atoms.is_empty() {
        String::new()
    } else {
        format!(
            " gentor_auto_exclude_atoms='{}'",
            atom_list_label(&options.auto_exclude_atoms)
        )
    };
    format!(
        "{}generator=gentor gentor_index={} source_frame=1 seed={} gentor_angle_step={:.6} gentor_collision_min={:.6} gentor_rotor_mode={} gentor_torsions='{}' gentor_angles='{}'{}{}{}{}{}{}{}{}",
        spin_prefix,
        index,
        options.seed,
        options.angle_step_deg,
        options.collision_min_distance,
        options.rotor_mode.as_str(),
        torsions,
        angles,
        dedup_comment,
        include_comment,
        exclude_comment,
        include_pattern_comment,
        exclude_pattern_comment,
        include_atoms_comment,
        exclude_atoms_comment,
        original_comment
    )
}

fn infer_bonds(frame: &Frame) -> Vec<HashSet<usize>> {
    let mut bonds = vec![HashSet::new(); frame.atoms.len()];
    for left in 0..frame.atoms.len() {
        for right in (left + 1)..frame.atoms.len() {
            let cutoff = (covalent_radius(&frame.atoms[left].symbol)
                + covalent_radius(&frame.atoms[right].symbol))
                * BOND_SCALE;
            if distance(&frame.atoms[left], &frame.atoms[right]) <= cutoff {
                bonds[left].insert(right);
                bonds[right].insert(left);
            }
        }
    }
    bonds
}

fn rotating_side(frame: &Frame, bonds: &[HashSet<usize>], torsion: &Torsion) -> Result<Vec<usize>> {
    let [_, b, c, d] = torsion.atoms;
    let mut visited = vec![false; frame.atoms.len()];
    let mut queue = VecDeque::new();
    visited[b] = true;
    visited[c] = true;
    queue.push_back(c);

    while let Some(atom) = queue.pop_front() {
        for &next in &bonds[atom] {
            if !visited[next] {
                visited[next] = true;
                queue.push_back(next);
            }
        }
    }

    if !visited[d] {
        return Err(SayukiError::new(format!(
            "torsion {} side atom {} is not connected to the rotating side; check the input geometry or torsion list",
            torsion.one_based_label(),
            d + 1
        )));
    }

    Ok(visited
        .iter()
        .enumerate()
        .filter_map(|(idx, is_moving)| is_moving.then_some(idx))
        .collect())
}

fn rotate_torsion(
    frame: &mut Frame,
    torsion: &Torsion,
    moving_atoms: &[usize],
    angle_deg: f64,
) -> Result<()> {
    let [_, b, c, _] = torsion.atoms;
    let origin = point(&frame.atoms[b]);
    let axis = vector_between(&frame.atoms[b], &frame.atoms[c]);
    let axis_norm = norm(axis);
    if axis_norm < AXIS_EPSILON {
        return Err(SayukiError::new(format!(
            "torsion {} has a zero-length central axis",
            torsion.one_based_label()
        )));
    }
    let unit = [
        axis[0] / axis_norm,
        axis[1] / axis_norm,
        axis[2] / axis_norm,
    ];
    let angle_rad = angle_deg.to_radians();
    let cos = angle_rad.cos();
    let sin = angle_rad.sin();

    for &idx in moving_atoms {
        let atom = &frame.atoms[idx];
        let p = [atom.x - origin[0], atom.y - origin[1], atom.z - origin[2]];
        let cross = cross(unit, p);
        let dot = dot(unit, p);
        let rotated = [
            p[0] * cos + cross[0] * sin + unit[0] * dot * (1.0 - cos),
            p[1] * cos + cross[1] * sin + unit[1] * dot * (1.0 - cos),
            p[2] * cos + cross[2] * sin + unit[2] * dot * (1.0 - cos),
        ];
        frame.atoms[idx].x = origin[0] + rotated[0];
        frame.atoms[idx].y = origin[1] + rotated[1];
        frame.atoms[idx].z = origin[2] + rotated[2];
    }
    Ok(())
}

fn has_collision(frame: &Frame, bonds: &[HashSet<usize>], min_distance: f64) -> bool {
    if min_distance <= 0.0 {
        return false;
    }
    for (left, bonded) in bonds.iter().enumerate().take(frame.atoms.len()) {
        for right in (left + 1)..frame.atoms.len() {
            if bonded.contains(&right) {
                continue;
            }
            if distance(&frame.atoms[left], &frame.atoms[right]) < min_distance {
                return true;
            }
        }
    }
    false
}

fn distance_fingerprint(frame: &Frame) -> Vec<f64> {
    let mut distances = Vec::new();
    for left in 0..frame.atoms.len() {
        for right in (left + 1)..frame.atoms.len() {
            distances.push(distance(&frame.atoms[left], &frame.atoms[right]));
        }
    }
    distances.sort_by(|left, right| left.total_cmp(right));
    distances
}

fn genmer_distance_fingerprint(candidate: &GenmerCandidate, options: &GenmerOptions) -> Vec<f64> {
    match options.dedup_mode {
        GenmerDedupMode::Distance => distance_fingerprint(&candidate.frame),
        GenmerDedupMode::Fragment => fragment_type_distance_fingerprint(
            &candidate.frame,
            &genmer_labeled_fragment_type_ids(candidate, options),
        ),
        GenmerDedupMode::Centroid => fragment_centroid_distance_fingerprint(candidate, options),
        GenmerDedupMode::Symmetry => fragment_symmetry_distance_fingerprint(candidate, options),
    }
}

fn genmer_labeled_fragment_type_ids(
    candidate: &GenmerCandidate,
    options: &GenmerOptions,
) -> Vec<usize> {
    let fragment_type_count = candidate
        .fragment_type_ids
        .iter()
        .copied()
        .max()
        .unwrap_or(0);
    let label_ids = genmer_fragment_label_ids(options, fragment_type_count);
    candidate
        .fragment_type_ids
        .iter()
        .map(|fragment_type_id| {
            label_ids
                .get(fragment_type_id.saturating_sub(1))
                .copied()
                .unwrap_or(*fragment_type_id)
        })
        .collect()
}

fn genmer_fragment_label_ids(options: &GenmerOptions, fragment_type_count: usize) -> Vec<usize> {
    let label_by_fragment = genmer_fragment_label_names(options, fragment_type_count);
    let mut label_ids = HashMap::<String, usize>::new();
    let mut next_id = 1usize;
    label_by_fragment
        .into_iter()
        .map(|label| {
            if let Some(id) = label_ids.get(&label) {
                *id
            } else {
                let id = next_id;
                next_id += 1;
                label_ids.insert(label, id);
                id
            }
        })
        .collect()
}

fn genmer_fragment_label_names(options: &GenmerOptions, fragment_type_count: usize) -> Vec<String> {
    let mut label_by_fragment = (1..=fragment_type_count)
        .map(|fragment| format!("#{}", fragment))
        .collect::<Vec<_>>();
    for label in &options.fragment_labels {
        if label.fragment < fragment_type_count {
            label_by_fragment[label.fragment] = label.label.clone();
        }
    }
    label_by_fragment
}

fn fragment_type_distance_fingerprint(frame: &Frame, fragment_type_ids: &[usize]) -> Vec<f64> {
    if frame.atoms.len() != fragment_type_ids.len() {
        return Vec::new();
    }
    let mut distances = Vec::new();
    for left in 0..frame.atoms.len() {
        for right in (left + 1)..frame.atoms.len() {
            let left_type = fragment_type_ids[left];
            let right_type = fragment_type_ids[right];
            let type_pair = if left_type <= right_type {
                (left_type, right_type)
            } else {
                (right_type, left_type)
            };
            distances.push((type_pair, distance(&frame.atoms[left], &frame.atoms[right])));
        }
    }
    distances.sort_by(|left, right| {
        left.0
            .cmp(&right.0)
            .then_with(|| left.1.total_cmp(&right.1))
    });
    distances
        .into_iter()
        .map(|(_, distance)| distance)
        .collect()
}

fn fragment_symmetry_distance_fingerprint(
    candidate: &GenmerCandidate,
    options: &GenmerOptions,
) -> Vec<f64> {
    let label_ids = genmer_fragment_label_ids(
        options,
        candidate
            .fragment_type_ids
            .iter()
            .copied()
            .max()
            .unwrap_or(0),
    );
    let instances = genmer_fragment_instances(candidate, &label_ids);
    let site_matches = genmer_binding_site_matches(&instances, options);
    let mut fingerprint = Vec::new();

    let mut internal_records = instances
        .iter()
        .map(|fragment| {
            let mut distances = Vec::new();
            for left in 0..fragment.atom_indices.len() {
                for right in (left + 1)..fragment.atom_indices.len() {
                    distances.push(distance(
                        &candidate.frame.atoms[fragment.atom_indices[left]],
                        &candidate.frame.atoms[fragment.atom_indices[right]],
                    ));
                }
            }
            distances.sort_by(f64::total_cmp);
            (fragment.label_id, distances)
        })
        .collect::<Vec<_>>();
    internal_records.sort_by(|left, right| {
        left.0
            .cmp(&right.0)
            .then_with(|| cmp_f64_slice(&left.1, &right.1))
    });
    for (_, distances) in internal_records {
        fingerprint.extend(distances);
    }

    if !site_matches.is_empty() {
        let mut site_records = Vec::new();
        for fragment in &instances {
            if let Some(site) = site_matches.get(&fragment.fragment_id) {
                let mut distances = fragment
                    .atom_indices
                    .iter()
                    .map(|atom_index| {
                        point_distance(
                            site.center,
                            atom_position(&candidate.frame.atoms[*atom_index]),
                        )
                    })
                    .collect::<Vec<_>>();
                distances.sort_by(f64::total_cmp);
                site_records.push(((site.label_id, fragment.label_id), distances));
            }
        }
        site_records.sort_by(|left, right| {
            left.0
                .cmp(&right.0)
                .then_with(|| cmp_f64_slice(&left.1, &right.1))
        });
        for (_, distances) in site_records {
            fingerprint.extend(distances);
        }
    }

    let mut pair_records = Vec::new();
    for left in 0..instances.len() {
        for right in (left + 1)..instances.len() {
            let left_site = site_matches.get(&instances[left].fragment_id);
            let right_site = site_matches.get(&instances[right].fragment_id);
            let left_label = instances[left].label_id;
            let right_label = instances[right].label_id;
            let label_pair =
                genmer_symmetry_pair_key(left_label, left_site, right_label, right_site);
            let mut distances = Vec::new();
            for left_atom in &instances[left].atom_indices {
                for right_atom in &instances[right].atom_indices {
                    distances.push(match (left_site, right_site) {
                        (Some(left_site), Some(right_site)) => point_distance(
                            local_atom_position(
                                &candidate.frame.atoms[*left_atom],
                                left_site.center,
                            ),
                            local_atom_position(
                                &candidate.frame.atoms[*right_atom],
                                right_site.center,
                            ),
                        ),
                        (None, None) => distance(
                            &candidate.frame.atoms[*left_atom],
                            &candidate.frame.atoms[*right_atom],
                        ),
                        _ => continue,
                    });
                }
            }
            distances.sort_by(f64::total_cmp);
            pair_records.push((label_pair, distances));
        }
    }
    pair_records.sort_by(|left, right| {
        left.0
            .cmp(&right.0)
            .then_with(|| cmp_f64_slice(&left.1, &right.1))
    });
    for (_, distances) in pair_records {
        fingerprint.extend(distances);
    }

    fingerprint
}

fn genmer_fragment_instances(
    candidate: &GenmerCandidate,
    label_ids: &[usize],
) -> Vec<GenmerFragmentInstance> {
    let mut positions = HashMap::<usize, usize>::new();
    let mut instances = Vec::<GenmerFragmentInstance>::new();
    for (atom_index, fragment_id) in candidate.fragment_ids.iter().copied().enumerate() {
        let position = if let Some(position) = positions.get(&fragment_id) {
            *position
        } else {
            let fragment_type_id = candidate
                .fragment_type_ids
                .get(atom_index)
                .copied()
                .unwrap_or(0);
            let label_id = label_ids
                .get(fragment_type_id.saturating_sub(1))
                .copied()
                .unwrap_or(fragment_type_id);
            let position = instances.len();
            positions.insert(fragment_id, position);
            instances.push(GenmerFragmentInstance {
                fragment_id,
                fragment_type_id,
                label_id,
                centroid: [0.0, 0.0, 0.0],
                atom_indices: Vec::new(),
            });
            position
        };
        instances[position].atom_indices.push(atom_index);
    }
    for instance in &mut instances {
        instance.centroid = atom_indices_centroid(&candidate.frame, &instance.atom_indices);
    }
    instances
}

fn genmer_symmetry_pair_key(
    left_label: usize,
    left_site: Option<&GenmerSiteMatch>,
    right_label: usize,
    right_site: Option<&GenmerSiteMatch>,
) -> ((usize, usize), (usize, usize)) {
    let left = (left_site.map(|site| site.label_id).unwrap_or(0), left_label);
    let right = (
        right_site.map(|site| site.label_id).unwrap_or(0),
        right_label,
    );
    if left <= right {
        (left, right)
    } else {
        (right, left)
    }
}

fn genmer_binding_site_matches(
    instances: &[GenmerFragmentInstance],
    options: &GenmerOptions,
) -> HashMap<usize, GenmerSiteMatch> {
    if options.host_guest_region_labels.is_empty() || options.host_guest_regions.is_empty() {
        return HashMap::new();
    }
    let fixed_fragments = genmer_fixed_fragments(options);
    let guest_fragments = genmer_host_guest_guest_fragments(options, &fixed_fragments);
    let region_label_ids = genmer_region_label_ids(options);
    let mut matches = HashMap::new();
    for fragment in instances {
        if !guest_fragments.contains(&fragment.fragment_type_id) {
            continue;
        }
        let best = options
            .host_guest_regions
            .iter()
            .enumerate()
            .filter_map(|(region_index, region)| {
                let label_id = region_label_ids.get(region_index).and_then(|id| *id)?;
                if !region.contains(fragment.centroid) {
                    return None;
                }
                Some((
                    point_distance(region.center, fragment.centroid),
                    GenmerSiteMatch {
                        label_id,
                        center: region.center,
                    },
                ))
            })
            .min_by(|left, right| left.0.total_cmp(&right.0))
            .map(|(_, site)| site);
        if let Some(site) = best {
            matches.insert(fragment.fragment_id, site);
        }
    }
    matches
}

fn genmer_region_label_ids(options: &GenmerOptions) -> Vec<Option<usize>> {
    let label_by_region = genmer_region_label_names(options);
    let mut label_ids = HashMap::<String, usize>::new();
    let mut next_id = 1usize;
    label_by_region
        .into_iter()
        .map(|label| {
            label.map(|label| {
                if let Some(id) = label_ids.get(&label) {
                    *id
                } else {
                    let id = next_id;
                    next_id += 1;
                    label_ids.insert(label, id);
                    id
                }
            })
        })
        .collect()
}

fn genmer_region_label_names(options: &GenmerOptions) -> Vec<Option<String>> {
    let mut label_by_region = vec![None::<String>; options.host_guest_regions.len()];
    for label in &options.host_guest_region_labels {
        if label.region < label_by_region.len() {
            label_by_region[label.region] = Some(label.label.clone());
        }
    }
    label_by_region
}

fn genmer_acceptance_quota_keys(
    candidate: &GenmerCandidate,
    options: &GenmerOptions,
) -> Vec<String> {
    if options.acceptance_quotas.is_empty() {
        return Vec::new();
    }
    let mut keys = HashSet::<String>::new();
    keys.insert("all".to_string());

    let fragment_type_count = candidate
        .fragment_type_ids
        .iter()
        .copied()
        .max()
        .unwrap_or(0);
    let fragment_label_names = genmer_fragment_label_names(options, fragment_type_count);
    for fragment_type_id in candidate.fragment_type_ids.iter().copied() {
        if fragment_type_id == 0 {
            continue;
        }
        keys.insert(format!("fragment:{}", fragment_type_id));
        if let Some(label) = fragment_label_names.get(fragment_type_id - 1) {
            if !label.starts_with('#') {
                keys.insert(format!("fragment:{}", label));
            }
        }
    }

    if !options.host_guest_regions.is_empty() {
        let label_ids = genmer_fragment_label_ids(options, fragment_type_count);
        let instances = genmer_fragment_instances(candidate, &label_ids);
        let fixed_fragments = genmer_fixed_fragments(options);
        let guest_fragments = genmer_host_guest_guest_fragments(options, &fixed_fragments);
        let region_label_names = genmer_region_label_names(options);
        for fragment in instances
            .iter()
            .filter(|fragment| guest_fragments.contains(&fragment.fragment_type_id))
        {
            if let Some(region_index) = genmer_nearest_matching_region(fragment, options) {
                keys.insert(format!("region:{}", region_index + 1));
                if let Some(Some(label)) = region_label_names.get(region_index) {
                    keys.insert(format!("region:{}", label));
                    keys.insert(format!("site:{}", label));
                }
            }
        }
    }

    let mut keys = keys.into_iter().collect::<Vec<_>>();
    keys.sort();
    keys
}

fn genmer_nearest_matching_region(
    fragment: &GenmerFragmentInstance,
    options: &GenmerOptions,
) -> Option<usize> {
    genmer_nearest_matching_region_for_centroid(fragment.centroid, options)
}

fn genmer_nearest_matching_region_for_centroid(
    centroid: [f64; 3],
    options: &GenmerOptions,
) -> Option<usize> {
    options
        .host_guest_regions
        .iter()
        .enumerate()
        .filter_map(|(region_index, region)| {
            region
                .contains(centroid)
                .then_some((region_index, point_distance(region.center, centroid)))
        })
        .min_by(|left, right| left.1.total_cmp(&right.1))
        .map(|(region_index, _)| region_index)
}

fn genmer_region_occupancy_counts(
    candidate: &GenmerCandidate,
    options: &GenmerOptions,
) -> HashMap<String, usize> {
    let fixed_fragments = genmer_fixed_fragments(options);
    let guest_fragments = genmer_host_guest_guest_fragments(options, &fixed_fragments);
    let region_label_names = genmer_region_label_names(options);
    let mut counts = HashMap::<String, usize>::new();

    for (_, _, centroid) in genmer_fragment_centroids(candidate)
        .into_iter()
        .filter(|(_, fragment_type_id, _)| guest_fragments.contains(fragment_type_id))
    {
        let Some(region_index) = genmer_nearest_matching_region_for_centroid(centroid, options)
        else {
            continue;
        };
        *counts.entry("all".to_string()).or_insert(0) += 1;
        *counts
            .entry(format!("region:{}", region_index + 1))
            .or_insert(0) += 1;
        if let Some(Some(label)) = region_label_names.get(region_index) {
            *counts.entry(format!("region:{}", label)).or_insert(0) += 1;
            *counts.entry(format!("site:{}", label)).or_insert(0) += 1;
        }
    }

    counts
}

fn violates_genmer_region_requirements(
    candidate: &GenmerCandidate,
    options: &GenmerOptions,
) -> bool {
    if options.host_guest_region_requirements.is_empty() {
        return false;
    }
    let counts = genmer_region_occupancy_counts(candidate, options);
    options
        .host_guest_region_requirements
        .iter()
        .any(|requirement| counts.get(&requirement.key).copied().unwrap_or(0) < requirement.minimum)
}

fn violates_genmer_acceptance_quotas(
    quota_keys: &[String],
    quota_counts: &HashMap<String, usize>,
    quotas: &[GenmerAcceptanceQuota],
) -> bool {
    if quotas.is_empty() {
        return false;
    }
    quotas.iter().any(|quota| {
        quota_keys.contains(&quota.key)
            && quota_counts.get(&quota.key).copied().unwrap_or(0) >= quota.limit
    })
}

fn record_genmer_acceptance_quota_keys(
    quota_keys: &[String],
    quota_counts: &mut HashMap<String, usize>,
    quotas: &[GenmerAcceptanceQuota],
) {
    if quotas.is_empty() {
        return;
    }
    for quota in quotas {
        if quota_keys.contains(&quota.key) {
            *quota_counts.entry(quota.key.clone()).or_insert(0) += 1;
        }
    }
}

fn atom_indices_centroid(frame: &Frame, atom_indices: &[usize]) -> [f64; 3] {
    let mut sum = [0.0, 0.0, 0.0];
    for atom_index in atom_indices {
        let position = atom_position(&frame.atoms[*atom_index]);
        sum[0] += position[0];
        sum[1] += position[1];
        sum[2] += position[2];
    }
    let count = atom_indices.len().max(1) as f64;
    [sum[0] / count, sum[1] / count, sum[2] / count]
}

fn atom_position(atom: &Atom) -> [f64; 3] {
    [atom.x, atom.y, atom.z]
}

fn local_atom_position(atom: &Atom, center: [f64; 3]) -> [f64; 3] {
    [atom.x - center[0], atom.y - center[1], atom.z - center[2]]
}

fn cmp_f64_slice(left: &[f64], right: &[f64]) -> Ordering {
    for (left, right) in left.iter().zip(right.iter()) {
        let ordering = left.total_cmp(right);
        if ordering != Ordering::Equal {
            return ordering;
        }
    }
    left.len().cmp(&right.len())
}

fn fragment_centroid_distance_fingerprint(
    candidate: &GenmerCandidate,
    options: &GenmerOptions,
) -> Vec<f64> {
    let label_ids = genmer_fragment_label_ids(
        options,
        candidate
            .fragment_type_ids
            .iter()
            .copied()
            .max()
            .unwrap_or(0),
    );
    let mut sums = HashMap::<usize, (usize, [f64; 3], usize)>::new();
    for (idx, atom) in candidate.frame.atoms.iter().enumerate() {
        let fragment_id = candidate.fragment_ids[idx];
        let fragment_type_id = label_ids
            .get(candidate.fragment_type_ids[idx].saturating_sub(1))
            .copied()
            .unwrap_or(candidate.fragment_type_ids[idx]);
        sums.entry(fragment_id)
            .and_modify(|(_, sum, count)| {
                sum[0] += atom.x;
                sum[1] += atom.y;
                sum[2] += atom.z;
                *count += 1;
            })
            .or_insert((fragment_type_id, [atom.x, atom.y, atom.z], 1));
    }

    let mut centroids = sums
        .into_iter()
        .map(|(_, (fragment_type_id, sum, count))| {
            let count = count as f64;
            (
                fragment_type_id,
                [sum[0] / count, sum[1] / count, sum[2] / count],
            )
        })
        .collect::<Vec<_>>();
    centroids.sort_by_key(|(fragment_type_id, _)| *fragment_type_id);

    let mut distances = Vec::new();
    for left in 0..centroids.len() {
        for right in (left + 1)..centroids.len() {
            let type_pair = if centroids[left].0 <= centroids[right].0 {
                (centroids[left].0, centroids[right].0)
            } else {
                (centroids[right].0, centroids[left].0)
            };
            distances.push((
                type_pair,
                point_distance(centroids[left].1, centroids[right].1),
            ));
        }
    }
    distances.sort_by(|left, right| {
        left.0
            .cmp(&right.0)
            .then_with(|| left.1.total_cmp(&right.1))
    });
    distances
        .into_iter()
        .map(|(_, distance)| distance)
        .collect()
}

fn is_geometry_duplicate(
    candidate: &[f64],
    accepted_fingerprints: &[Vec<f64>],
    threshold: f64,
) -> bool {
    accepted_fingerprints
        .iter()
        .any(|accepted| fingerprint_rms_delta(candidate, accepted) <= threshold)
}

fn fingerprint_rms_delta(left: &[f64], right: &[f64]) -> f64 {
    if left.len() != right.len() {
        return f64::INFINITY;
    }
    if left.is_empty() {
        return 0.0;
    }
    let sum_sq = left
        .iter()
        .zip(right.iter())
        .map(|(left, right)| {
            let delta = left - right;
            delta * delta
        })
        .sum::<f64>();
    (sum_sq / left.len() as f64).sqrt()
}

fn covalent_radius(symbol: &str) -> f64 {
    match symbol.trim().to_ascii_uppercase().as_str() {
        "H" => 0.31,
        "B" => 0.84,
        "C" => 0.76,
        "N" => 0.71,
        "O" => 0.66,
        "F" => 0.57,
        "P" => 1.07,
        "S" => 1.05,
        "CL" => 1.02,
        "BR" => 1.20,
        "I" => 1.39,
        _ => 0.77,
    }
}

fn is_hydrogen(atom: &Atom) -> bool {
    atom.symbol.trim().eq_ignore_ascii_case("H")
}

fn is_pi_capable_atom(atom: &Atom) -> bool {
    matches!(
        atom.symbol.trim().to_ascii_uppercase().as_str(),
        "B" | "C" | "N" | "O" | "P" | "S"
    )
}

fn is_hetero_atom(atom: &Atom) -> bool {
    !is_hydrogen(atom) && !is_element(atom, "C")
}

fn is_metal_atom(atom: &Atom) -> bool {
    matches!(
        atom.symbol.trim().to_ascii_uppercase().as_str(),
        "LI" | "BE"
            | "NA"
            | "MG"
            | "AL"
            | "K"
            | "CA"
            | "SC"
            | "TI"
            | "V"
            | "CR"
            | "MN"
            | "FE"
            | "CO"
            | "NI"
            | "CU"
            | "ZN"
            | "GA"
            | "RB"
            | "SR"
            | "Y"
            | "ZR"
            | "NB"
            | "MO"
            | "TC"
            | "RU"
            | "RH"
            | "PD"
            | "AG"
            | "CD"
            | "IN"
            | "SN"
            | "CS"
            | "BA"
            | "LA"
            | "CE"
            | "PR"
            | "ND"
            | "SM"
            | "EU"
            | "GD"
            | "TB"
            | "DY"
            | "HO"
            | "ER"
            | "TM"
            | "YB"
            | "LU"
            | "HF"
            | "TA"
            | "W"
            | "RE"
            | "OS"
            | "IR"
            | "PT"
            | "AU"
            | "HG"
            | "TL"
            | "PB"
            | "BI"
            | "FR"
            | "RA"
            | "AC"
            | "TH"
            | "PA"
            | "U"
            | "NP"
            | "PU"
    )
}

fn is_element(atom: &Atom, symbol: &str) -> bool {
    atom.symbol.trim().eq_ignore_ascii_case(symbol)
}

fn distance(left: &Atom, right: &Atom) -> f64 {
    let dx = left.x - right.x;
    let dy = left.y - right.y;
    let dz = left.z - right.z;
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn point_distance(left: [f64; 3], right: [f64; 3]) -> f64 {
    norm([left[0] - right[0], left[1] - right[1], left[2] - right[2]])
}

fn point(atom: &Atom) -> [f64; 3] {
    [atom.x, atom.y, atom.z]
}

fn vector_between(left: &Atom, right: &Atom) -> [f64; 3] {
    [right.x - left.x, right.y - left.y, right.z - left.z]
}

fn dot(left: [f64; 3], right: [f64; 3]) -> f64 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

fn cross(left: [f64; 3], right: [f64; 3]) -> [f64; 3] {
    [
        left[1] * right[2] - left[2] * right[1],
        left[2] * right[0] - left[0] * right[2],
        left[0] * right[1] - left[1] * right[0],
    ]
}

fn norm(vector: [f64; 3]) -> f64 {
    dot(vector, vector).sqrt()
}

fn normalize_vector(vector: [f64; 3]) -> [f64; 3] {
    let length = norm(vector);
    [vector[0] / length, vector[1] / length, vector[2] / length]
}

struct DeterministicRng {
    state: u64,
}

impl DeterministicRng {
    fn new(seed: u64) -> Self {
        let state = if seed == 0 {
            0x9e37_79b9_7f4a_7c15
        } else {
            seed
        };
        Self { state }
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    fn next_usize(&mut self, upper: usize) -> usize {
        (self.next_u64() % upper as u64) as usize
    }

    fn next_f64(&mut self) -> f64 {
        let value = self.next_u64() >> 11;
        value as f64 / ((1u64 << 53) as f64)
    }

    fn next_range(&mut self, min: f64, max: f64) -> f64 {
        min + (max - min) * self.next_f64()
    }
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

    fn chain_xyz() -> &'static str {
        "4\n0 1\nC 0.0 0.0 0.0\nC 1.5 0.0 0.0\nC 3.0 0.0 0.0\nC 4.2 1.0 0.0\n"
    }

    fn five_atom_chain_xyz() -> &'static str {
        "5\n0 1\nC 0.0 0.0 0.0\nC 1.5 0.0 0.0\nC 3.0 0.0 0.0\nC 4.2 1.0 0.0\nC 5.5 1.2 0.5\n"
    }

    fn mixed_cn_chain_xyz() -> &'static str {
        "4\n0 1\nC 0.0 0.0 0.0\nC 1.5 0.0 0.0\nN 2.92 0.0 0.0\nC 4.25 0.4 0.0\n"
    }

    fn collinear_xyz() -> &'static str {
        "4\n0 1\nC 0.0 0.0 0.0\nC 1.5 0.0 0.0\nC 3.0 0.0 0.0\nC 4.5 0.0 0.0\n"
    }

    fn amide_xyz() -> &'static str {
        "4\n0 1\nO 0.0 0.0 0.0\nC 1.23 0.0 0.0\nN 2.56 0.0 0.0\nC 3.98 0.3 0.0\n"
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
            torsions: parse_torsion_spec("1-2-3-4").unwrap(),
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
    fn gentor_can_use_auto_detected_torsions() {
        let input = temp_path("auto-input.xyz");
        let output = temp_path("auto-traj.xyz");
        fs::write(&input, chain_xyz()).unwrap();
        let options = GentorOptions {
            input_path: input.clone(),
            output_path: output.clone(),
            torsions: Vec::new(),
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
            dry_run: false,
            report_path: None,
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
            count: 3,
            seed: 17,
            box_size: 6.0,
            min_distance: 0.1,
            dedup_threshold: None,
            dedup_mode: GenmerDedupMode::Distance,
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
