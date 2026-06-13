use crate::xyz::Frame;

use super::geometry::distance;

// Distance fingerprints are the lightweight geometry-dedup contract shared by
// gentor and genmer. They intentionally ignore atom labels and orientation by
// sorting all pair distances; richer fragment/site-aware fingerprints live in
// the genmer module where fragment metadata is available.
pub(super) fn distance_fingerprint(frame: &Frame) -> Vec<f64> {
    let mut distances = Vec::new();
    for left in 0..frame.atoms.len() {
        for right in (left + 1)..frame.atoms.len() {
            distances.push(distance(&frame.atoms[left], &frame.atoms[right]));
        }
    }
    distances.sort_by(|left, right| left.total_cmp(right));
    distances
}

pub(super) fn is_geometry_duplicate(
    candidate: &[f64],
    accepted_fingerprints: &[Vec<f64>],
    threshold: f64,
) -> bool {
    accepted_fingerprints
        .iter()
        .any(|accepted| fingerprint_rms_delta(candidate, accepted) <= threshold)
}

#[derive(Clone, Copy, Debug)]
pub(super) struct GeometryDuplicateMatch {
    pub(super) accepted_index: usize,
    pub(super) rms_delta: f64,
}

pub(super) fn nearest_geometry_duplicate(
    candidate: &[f64],
    accepted_fingerprints: &[Vec<f64>],
    threshold: f64,
) -> Option<GeometryDuplicateMatch> {
    accepted_fingerprints
        .iter()
        .enumerate()
        .filter_map(|(accepted_index, accepted)| {
            let rms_delta = fingerprint_rms_delta(candidate, accepted);
            (rms_delta <= threshold).then_some(GeometryDuplicateMatch {
                accepted_index,
                rms_delta,
            })
        })
        .min_by(|left, right| left.rms_delta.total_cmp(&right.rms_delta))
}

pub(super) fn fingerprint_rms_delta(left: &[f64], right: &[f64]) -> f64 {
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
