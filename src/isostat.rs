use crate::xyz::{read_xyz, write_xyz, Frame};
use crate::{Result, SayukiError};
use std::cmp::Ordering;
use std::path::Path;

pub const HARTREE_TO_KCAL_MOL: f64 = 627.5094740631;
pub const KB_HARTREE_PER_K: f64 = 3.166811563e-6;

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
    pub members: Vec<Frame>,
}

impl Cluster {
    pub fn new(representative: Frame, fingerprint: Vec<f64>) -> Self {
        Self {
            members: vec![representative.clone()],
            representative,
            fingerprint,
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
    pub boltzmann_weight: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct IsostatResult {
    pub clusters: Vec<Cluster>,
    pub stats: Vec<ClusterStats>,
    pub input_count: usize,
    pub selected_count: usize,
    pub energy_window_filtered_count: usize,
    pub topology_filtered_count: usize,
    pub population_filtered_count: usize,
    pub geom_threshold: f64,
    pub energy_threshold_kcal: f64,
    pub energy_window_kcal: Option<f64>,
    pub rmsd_threshold_angstrom: Option<f64>,
    pub boltzmann_threshold: Option<f64>,
    pub temperature: f64,
    pub topology_mode: TopologyMode,
    pub topology_scale: f64,
}

#[derive(Clone, Debug)]
pub struct IsostatOptions {
    pub geom_threshold: f64,
    pub energy_threshold_kcal: f64,
    pub energy_window_kcal: Option<f64>,
    pub rmsd_threshold_angstrom: Option<f64>,
    pub boltzmann_threshold: Option<f64>,
    pub temperature: f64,
    pub top: Option<usize>,
    pub energy_keys: Option<Vec<String>>,
    pub topology_mode: TopologyMode,
    pub topology_scale: f64,
}

impl Default for IsostatOptions {
    fn default() -> Self {
        Self {
            geom_threshold: 0.1,
            energy_threshold_kcal: 0.25,
            energy_window_kcal: None,
            rmsd_threshold_angstrom: None,
            boltzmann_threshold: None,
            temperature: 298.15,
            top: None,
            energy_keys: None,
            topology_mode: TopologyMode::Off,
            topology_scale: 1.25,
        }
    }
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

pub fn fingerprint_diff(left: &[f64], right: &[f64]) -> f64 {
    if left.len() != right.len() {
        return f64::INFINITY;
    }
    left.iter()
        .zip(right.iter())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f64::max)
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

        for k in 0..4 {
            if k == pivot_p || k == pivot_q {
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

fn require_energies(frames: &[Frame]) -> Result<()> {
    let missing = frames
        .iter()
        .filter(|frame| frame.energy_hartree.is_none())
        .map(|frame| frame.source_index.to_string())
        .take(8)
        .collect::<Vec<_>>();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(SayukiError::new(format!(
            "isostat requires energies in all frames; missing frame(s): {}",
            missing.join(", ")
        )))
    }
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
    if options.geom_threshold <= 0.0 {
        return Err(SayukiError::new("geometry threshold must be positive"));
    }
    if options.energy_threshold_kcal <= 0.0 {
        return Err(SayukiError::new("energy threshold must be positive"));
    }
    if matches!(options.energy_window_kcal, Some(value) if value < 0.0) {
        return Err(SayukiError::new("energy window must be non-negative"));
    }
    if matches!(options.rmsd_threshold_angstrom, Some(value) if value <= 0.0) {
        return Err(SayukiError::new("RMSD threshold must be positive"));
    }
    if matches!(options.boltzmann_threshold, Some(value) if !(0.0..=1.0).contains(&value)) {
        return Err(SayukiError::new(
            "Boltzmann threshold must be between 0 and 1",
        ));
    }
    if options.temperature <= 0.0 {
        return Err(SayukiError::new("temperature must be positive"));
    }
    if matches!(options.top, Some(0)) {
        return Err(SayukiError::new("--top must be a positive integer"));
    }
    if options.topology_scale <= 0.0 {
        return Err(SayukiError::new("topology scale must be positive"));
    }

    require_energies(frames)?;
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
    let reference_topology = match options.topology_mode {
        TopologyMode::Off => None,
        TopologyMode::Filter => ordered
            .first()
            .map(|frame| topology_signature(frame, options.topology_scale)),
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
        let fp = distance_fingerprint(&frame);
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
                let rmsd = aligned_rmsd(&frame, &cluster.representative);
                if rmsd >= threshold {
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
            ),
            0,
        )
    };

    Ok(IsostatResult {
        clusters,
        stats,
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
        boltzmann_threshold: options.boltzmann_threshold,
        temperature: options.temperature,
        topology_mode: options.topology_mode,
        topology_scale: options.topology_scale,
    })
}

pub fn compute_stats(
    clusters: &[Cluster],
    temperature: f64,
    include_rmsd: bool,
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
        let (struct_min_angstrom, rmsd_min_angstrom) = pairwise_minima(clusters, idx, include_rmsd);
        let energy = cluster.representative.energy_hartree.unwrap();
        stats.push(ClusterStats {
            delta_e_kcal: (energy - min_energy) * HARTREE_TO_KCAL_MOL,
            struct_min_angstrom,
            rmsd_min_angstrom,
            boltzmann_weight: if partition > 0.0 {
                Some(weights[idx] / partition)
            } else {
                None
            },
        });
    }
    stats
}

fn pairwise_minima(clusters: &[Cluster], idx: usize, include_rmsd: bool) -> (f64, Option<f64>) {
    if clusters.len() <= 1 {
        return (0.0, include_rmsd.then_some(0.0));
    }

    let cluster = &clusters[idx];
    let mut best = f64::INFINITY;
    let mut best_rmsd = f64::INFINITY;
    for (other_idx, other) in clusters.iter().enumerate() {
        if idx == other_idx {
            continue;
        }
        best = best.min(fingerprint_diff(&cluster.fingerprint, &other.fingerprint));
        if include_rmsd {
            best_rmsd = best_rmsd.min(aligned_rmsd(&cluster.representative, &other.representative));
        }
    }

    let struct_min = if best.is_infinite() { 0.0 } else { best };
    let rmsd_min = if include_rmsd {
        best_rmsd.is_finite().then_some(best_rmsd)
    } else {
        None
    };
    (struct_min, rmsd_min)
}

fn refresh_pairwise_stats(clusters: &[Cluster], stats: &mut [ClusterStats], include_rmsd: bool) {
    for idx in 0..clusters.len() {
        let (struct_min_angstrom, rmsd_min_angstrom) = pairwise_minima(clusters, idx, include_rmsd);
        stats[idx].struct_min_angstrom = struct_min_angstrom;
        stats[idx].rmsd_min_angstrom = rmsd_min_angstrom;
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
    lines.push(format!("Input frames: {}", result.input_count));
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
    if result.topology_mode != TopologyMode::Off {
        lines.push(format!(
            "Topology:     {} (scale {})",
            result.topology_mode.as_str(),
            result.topology_scale
        ));
    }
    if let Some(threshold) = result.boltzmann_threshold {
        lines.push(format!(
            "Population:   >= {} Boltzmann weight (filtered: {})",
            threshold, result.population_filtered_count
        ));
    }
    lines.push(String::new());
    let header = if result.rmsd_threshold_angstrom.is_some() {
        format!(
            "{:>4} {:>7} {:>18} {:>14} {:>7} {:>10} {:>11} {:>12}",
            "#",
            "frame",
            "energy(H)",
            "DE(kcal/mol)",
            "count",
            "DGmin(A)",
            "RMSDmin(A)",
            "Boltzmann"
        )
    } else {
        format!(
            "{:>4} {:>7} {:>18} {:>14} {:>7} {:>10} {:>12}",
            "#", "frame", "energy(H)", "DE(kcal/mol)", "count", "DGmin(A)", "Boltzmann"
        )
    };
    lines.push(header.clone());
    lines.push("-".repeat(header.len()));
    for (idx, cluster) in result.clusters.iter().enumerate() {
        let stats = &result.stats[idx];
        let weight = stats
            .boltzmann_weight
            .map(|value| format!("{:.6}", value))
            .unwrap_or_default();
        if result.rmsd_threshold_angstrom.is_some() {
            let rmsd = stats
                .rmsd_min_angstrom
                .map(|value| format!("{:.6}", value))
                .unwrap_or_default();
            lines.push(format!(
                "{:>4} {:>7} {:>18.10} {:>14.6} {:>7} {:>10.6} {:>11} {:>12}",
                idx + 1,
                cluster.representative.source_index,
                cluster.representative.energy_hartree.unwrap(),
                stats.delta_e_kcal,
                cluster.count(),
                stats.struct_min_angstrom,
                rmsd,
                weight
            ));
        } else {
            lines.push(format!(
                "{:>4} {:>7} {:>18.10} {:>14.6} {:>7} {:>10.6} {:>12}",
                idx + 1,
                cluster.representative.source_index,
                cluster.representative.energy_hartree.unwrap(),
                stats.delta_e_kcal,
                cluster.count(),
                stats.struct_min_angstrom,
                weight
            ));
        }
    }
    lines.join("\n") + "\n"
}

pub fn run_isostat(
    input_path: impl AsRef<Path>,
    output_path: impl AsRef<Path>,
    options: &IsostatOptions,
) -> Result<IsostatResult> {
    let frames = read_xyz(input_path, options.energy_keys.as_deref())?;
    let result = cluster_frames(&frames, options)?;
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
        Frame {
            atoms: points
                .iter()
                .map(|point| Atom {
                    symbol: "H".to_string(),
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
    fn boltzmann_weights_are_normalized() {
        let result = cluster_frames(&sample_frames(), &IsostatOptions::default()).unwrap();
        let total: f64 = result
            .stats
            .iter()
            .filter_map(|stats| stats.boltzmann_weight)
            .sum();
        assert!((total - 1.0).abs() < 1e-12);
    }
}
