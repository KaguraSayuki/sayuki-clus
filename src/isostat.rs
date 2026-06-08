use crate::xyz::{read_xyz, write_xyz, Frame};
use crate::{Result, SayukiError};
use std::cmp::Ordering;
use std::path::Path;

pub const HARTREE_TO_KCAL_MOL: f64 = 627.5094740631;
pub const KB_HARTREE_PER_K: f64 = 3.166811563e-6;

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
    pub boltzmann_weight: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct IsostatResult {
    pub clusters: Vec<Cluster>,
    pub stats: Vec<ClusterStats>,
    pub input_count: usize,
    pub geom_threshold: f64,
    pub energy_threshold_kcal: f64,
    pub temperature: f64,
}

#[derive(Clone, Debug)]
pub struct IsostatOptions {
    pub geom_threshold: f64,
    pub energy_threshold_kcal: f64,
    pub temperature: f64,
    pub top: Option<usize>,
    pub energy_keys: Option<Vec<String>>,
}

impl Default for IsostatOptions {
    fn default() -> Self {
        Self {
            geom_threshold: 0.1,
            energy_threshold_kcal: 0.25,
            temperature: 298.15,
            top: None,
            energy_keys: None,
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

pub fn cluster_frames(frames: &[Frame], options: &IsostatOptions) -> Result<IsostatResult> {
    if options.geom_threshold <= 0.0 {
        return Err(SayukiError::new("geometry threshold must be positive"));
    }
    if options.energy_threshold_kcal <= 0.0 {
        return Err(SayukiError::new("energy threshold must be positive"));
    }
    if options.temperature <= 0.0 {
        return Err(SayukiError::new("temperature must be positive"));
    }
    if matches!(options.top, Some(0)) {
        return Err(SayukiError::new("--top must be a positive integer"));
    }

    require_energies(frames)?;
    let mut ordered = frames.to_vec();
    ordered.sort_by(|a, b| {
        a.energy_hartree
            .unwrap_or(f64::INFINITY)
            .partial_cmp(&b.energy_hartree.unwrap_or(f64::INFINITY))
            .unwrap_or(Ordering::Equal)
    });

    let mut clusters: Vec<Cluster> = Vec::new();
    for frame in ordered {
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
            matched = Some(idx);
            break;
        }

        if let Some(idx) = matched {
            clusters[idx].members.push(frame);
        } else {
            clusters.push(Cluster::new(frame, fp));
        }
    }

    if let Some(top) = options.top {
        clusters.truncate(top);
    }

    let stats = compute_stats(&clusters, options.temperature);
    Ok(IsostatResult {
        clusters,
        stats,
        input_count: frames.len(),
        geom_threshold: options.geom_threshold,
        energy_threshold_kcal: options.energy_threshold_kcal,
        temperature: options.temperature,
    })
}

pub fn compute_stats(clusters: &[Cluster], temperature: f64) -> Vec<ClusterStats> {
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
        let mut best = f64::INFINITY;
        for (other_idx, other) in clusters.iter().enumerate() {
            if idx == other_idx {
                continue;
            }
            best = best.min(fingerprint_diff(&cluster.fingerprint, &other.fingerprint));
        }
        if best.is_infinite() {
            best = 0.0;
        }
        let energy = cluster.representative.energy_hartree.unwrap();
        stats.push(ClusterStats {
            delta_e_kcal: (energy - min_energy) * HARTREE_TO_KCAL_MOL,
            struct_min_angstrom: best,
            boltzmann_weight: if partition > 0.0 {
                Some(weights[idx] / partition)
            } else {
                None
            },
        });
    }
    stats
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
    lines.push(format!("Clusters:     {}", result.clusters.len()));
    lines.push(format!(
        "Thresholds:   geometry < {} A, energy < {} kcal/mol",
        result.geom_threshold, result.energy_threshold_kcal
    ));
    lines.push(String::new());
    let header = format!(
        "{:>4} {:>7} {:>18} {:>14} {:>7} {:>10} {:>12}",
        "#", "frame", "energy(H)", "DE(kcal/mol)", "count", "DGmin(A)", "Boltzmann"
    );
    lines.push(header.clone());
    lines.push("-".repeat(header.len()));
    for (idx, cluster) in result.clusters.iter().enumerate() {
        let stats = &result.stats[idx];
        let weight = stats
            .boltzmann_weight
            .map(|value| format!("{:.6}", value))
            .unwrap_or_default();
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

    fn sample_frames() -> Vec<Frame> {
        read_xyz("examples/isomers.xyz", None).unwrap()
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
