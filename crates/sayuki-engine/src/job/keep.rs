//! Selection after a step (docs/v1-overhaul.zh.md, section 6.1, `keep`).
//!
//! Only structures that passed the gate reach this module; it never sees an
//! unconverged, suspicious, or failed one. It removes duplicates and applies the
//! energy window, population, and count limits with isostat in CREGEN mode, the
//! same code `sayukiclus isostat` runs, so a job and a hand-run isostat on the same
//! ensemble agree. Each structure's ID rides along in its frame metadata, which
//! isostat carries through to cluster representatives and members.

use super::spec::KeepRules;
use sayuki_core::isostat::{cluster_frames, IsostatMode, IsostatOptions};
use sayuki_core::xyz::{Atom, Frame};
use sayuki_core::{Result, SayukiError};
use std::collections::BTreeMap;

const ID_KEY: &str = "sayuki_id";

/// A structure offered for selection.
pub struct Candidate<'a> {
    pub id: &'a str,
    pub atoms: &'a [Atom],
    pub energy_hartree: f64,
}

#[derive(Debug, Default, PartialEq)]
pub struct Selection {
    /// Kept IDs, lowest energy first, with Boltzmann populations.
    pub kept: Vec<(String, f64)>,
    /// Removed IDs and why.
    pub dropped: BTreeMap<String, String>,
}

/// Selects from `candidates`. `free_energy` marks the energies as free energies,
/// which isostat needs for its Boltzmann temperature and duplicate threshold.
pub fn select(
    candidates: &[Candidate<'_>],
    rules: &KeepRules,
    free_energy: bool,
    temperature: f64,
) -> Result<Selection> {
    if candidates.is_empty() {
        return Ok(Selection::default());
    }
    let frames = candidates
        .iter()
        .enumerate()
        .map(|(index, candidate)| {
            let mut frame = Frame {
                atoms: candidate.atoms.to_vec(),
                comment: String::new(),
                source_index: index + 1,
                energy_hartree: Some(candidate.energy_hartree),
                energy_key: Some(if free_energy { "G" } else { "E" }.to_string()),
                charge: None,
                multiplicity: None,
                metadata: Default::default(),
            };
            frame
                .metadata
                .insert(ID_KEY.to_string(), candidate.id.to_string());
            frame
        })
        .collect::<Vec<_>>();
    if !rules.dedup {
        let mut kept = candidates
            .iter()
            .map(|candidate| (candidate.id.to_string(), candidate.energy_hartree))
            .collect::<Vec<_>>();
        kept.sort_by(|left, right| left.1.total_cmp(&right.1));
        let weights = boltzmann(
            &kept.iter().map(|(_, energy)| *energy).collect::<Vec<_>>(),
            temperature,
        );
        return Ok(Selection {
            kept: kept
                .into_iter()
                .zip(weights)
                .map(|((id, _), weight)| (id, weight))
                .collect(),
            dropped: BTreeMap::new(),
        });
    }
    let options = IsostatOptions {
        mode: IsostatMode::Cregen,
        energy_threshold_kcal: rules.energy_threshold,
        energy_window_kcal: rules.energy_window,
        rmsd_threshold_angstrom: rules.rmsd,
        cumulative_population: rules.population,
        temperature: Some(temperature),
        top: rules.max_structures,
        ..IsostatOptions::default()
    };
    let result = cluster_frames(&frames, &options)
        .map_err(|error| SayukiError::new(format!("keep {}: {error}", rules.name)))?;
    let id_of = |frame: &Frame| frame.metadata.get(ID_KEY).cloned().unwrap_or_default();
    let mut selection = Selection::default();
    for (cluster, stats) in result.clusters.iter().zip(&result.stats) {
        let representative = id_of(&cluster.representative);
        for member in cluster.members.iter().skip(1) {
            selection
                .dropped
                .insert(id_of(member), format!("duplicate of {representative}"));
        }
        selection
            .kept
            .push((representative, stats.boltzmann_weight.unwrap_or(0.0)));
    }
    for candidate in candidates {
        let id = candidate.id.to_string();
        if !selection.dropped.contains_key(&id)
            && !selection.kept.iter().any(|(kept, _)| *kept == id)
        {
            selection
                .dropped
                .insert(id, format!("outside keep {}", rules.name));
        }
    }
    Ok(selection)
}

const BOLTZMANN_KCAL: f64 = 0.001_987_204_258_640_83;
const HARTREE_TO_KCAL: f64 = 627.509_474_063_1;

fn boltzmann(energies: &[f64], temperature: f64) -> Vec<f64> {
    let Some(lowest) = energies.iter().copied().reduce(f64::min) else {
        return Vec::new();
    };
    let factors = energies
        .iter()
        .map(|energy| (-(energy - lowest) * HARTREE_TO_KCAL / (BOLTZMANN_KCAL * temperature)).exp())
        .collect::<Vec<_>>();
    let total: f64 = factors.iter().sum();
    factors.into_iter().map(|factor| factor / total).collect()
}

pub fn relative_kcal(energy: f64, lowest: f64) -> f64 {
    (energy - lowest) * HARTREE_TO_KCAL
}
