//! Bond perception and comparison for the convergence gate (docs/v1-overhaul.zh.md,
//! section 7.1, the topology check).
//!
//! Two atoms are bonded when their distance is at most a cutoff: the sum of their
//! covalent radii (the table isostat uses) times a scale. Bonds that involve a
//! metal get their own, looser scale, because metal–ligand distances vary far more
//! than covalent ones and a dative bond stretched by 0.2 Å is not broken. A person
//! can replace the cutoff for any element pair, such as `Pd-N = 2.6`, for a system
//! whose bonds these rules misjudge.
//!
//! This is the light distance-graph perception isostat already uses, not bond
//! orders or a full graph isomorphism: atom order is fixed by the programs, so the
//! comparison is bond by bond between the same atom indices. It reports what
//! changed; whether a change makes a structure suspicious is the gate's decision.

use crate::isostat::{covalent_radius, normalized_symbol};
use crate::xyz::Atom;
use crate::{Result, SayukiError};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Scales on the covalent-radius sum. 1.25 is isostat's topology scale. 1.30 for
/// metals keeps, for example, Pd–N at 2.20 Å bonded (cutoff 2.73 Å) and reports
/// it broken at 3.05 Å, as in a real [Pd(NH3)5]2+ optimization that pushed its
/// apical ammine away.
pub const DEFAULT_BOND_SCALE: f64 = 1.25;
pub const DEFAULT_METAL_BOND_SCALE: f64 = 1.30;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BondRules {
    pub scale: f64,
    pub metal_scale: f64,
    /// Cutoffs in Å for element pairs, keyed by the two symbols in sorted order.
    pub pair_cutoffs: BTreeMap<(String, String), f64>,
}

impl Default for BondRules {
    fn default() -> Self {
        Self {
            scale: DEFAULT_BOND_SCALE,
            metal_scale: DEFAULT_METAL_BOND_SCALE,
            pair_cutoffs: BTreeMap::new(),
        }
    }
}

impl BondRules {
    /// Adds a cutoff written as `"Pd-N"`, in either order.
    pub fn set_pair_cutoff(&mut self, pair: &str, cutoff: f64) -> Result<()> {
        let (left, right) = pair.split_once('-').ok_or_else(|| {
            SayukiError::new(format!(
                "bond cutoff key {pair} should name two elements, such as Pd-N"
            ))
        })?;
        if !(cutoff.is_finite() && cutoff > 0.0) {
            return Err(SayukiError::new(format!(
                "bond cutoff for {pair} must be a positive distance in Angstrom"
            )));
        }
        let key = pair_key(
            &normalized_symbol(left.trim()),
            &normalized_symbol(right.trim()),
        );
        self.pair_cutoffs.insert(key, cutoff);
        Ok(())
    }

    pub fn cutoff(&self, left: &str, right: &str) -> f64 {
        let (left, right) = (normalized_symbol(left), normalized_symbol(right));
        if let Some(cutoff) = self.pair_cutoffs.get(&pair_key(&left, &right)) {
            return *cutoff;
        }
        let scale = if is_metal(&left) || is_metal(&right) {
            self.metal_scale
        } else {
            self.scale
        };
        scale * (covalent_radius(&left) + covalent_radius(&right))
    }
}

fn pair_key(left: &str, right: &str) -> (String, String) {
    if left <= right {
        (left.to_string(), right.to_string())
    } else {
        (right.to_string(), left.to_string())
    }
}

/// Metals for the cutoff and the coordination report: alkali and alkaline-earth
/// metals, the transition metals, lanthanides and actinides, and the p-block metals
/// Al, Ga, In, Sn, Tl, Pb, and Bi. Metalloids (B, Si, Ge, As, Sb, Te) are not.
pub fn is_metal(symbol: &str) -> bool {
    let symbol = normalized_symbol(symbol);
    let Some(number) = crate::coordinates::atomic_number(&symbol) else {
        return false;
    };
    matches!(number,
        3 | 4 | 11 | 12 | 13 | 19..=31 | 37..=50 | 55..=84 | 87..=103 | 104..=112)
}

/// The d- and f-block elements: the transition metals, lanthanides, and actinides.
/// A structure with none of them is main-group chemistry, where automatic advance
/// is offered; one with them is where a pilot is suggested first.
pub fn is_transition_metal(symbol: &str) -> bool {
    let symbol = normalized_symbol(symbol);
    let Some(number) = crate::coordinates::atomic_number(&symbol) else {
        return false;
    };
    matches!(number, 21..=30 | 39..=48 | 57..=80 | 89..=112)
}

fn distance(left: &Atom, right: &Atom) -> f64 {
    ((left.x - right.x).powi(2) + (left.y - right.y).powi(2) + (left.z - right.z).powi(2)).sqrt()
}

// Atom indices fix ligand order across a calculation. The normalized signed
// volume survives translations, proper rotations and changes in bond length.
fn tetrahedron(atoms: &[Atom], center: usize, rules: &BondRules) -> Option<([usize; 4], bool)> {
    let index = center.checked_sub(1)?;
    let origin = atoms.get(index)?;
    let neighbors: [usize; 4] = atoms
        .iter()
        .enumerate()
        .filter_map(|(i, atom)| {
            (i != index && distance(origin, atom) <= rules.cutoff(&origin.symbol, &atom.symbol))
                .then_some(i)
        })
        .collect::<Vec<_>>()
        .try_into()
        .ok()?;
    let [a, b, c, d] = neighbors;
    let edge = |i: usize| {
        let length = distance(&atoms[i], &atoms[d]);
        [
            (atoms[i].x - atoms[d].x) / length,
            (atoms[i].y - atoms[d].y) / length,
            (atoms[i].z - atoms[d].z) / length,
        ]
    };
    let ([ax, ay, az], [bx, by, bz], [cx, cy, cz]) = (edge(a), edge(b), edge(c));
    let volume = ax * (by * cz - bz * cy) + ay * (bz * cx - bx * cz) + az * (bx * cy - by * cx);
    (volume.abs() > 1e-6).then_some((neighbors, volume.is_sign_positive()))
}

/// A nominated atom needs the same four bonded atom indices and handedness.
pub fn stereo_problem(
    reference: &[Atom],
    result: &[Atom],
    center: usize,
    rules: &BondRules,
) -> Option<String> {
    let message = match (
        tetrahedron(reference, center, rules),
        tetrahedron(result, center, rules),
    ) {
        (Some((a, s)), Some((b, t))) if a == b && s == t => return None,
        (Some((a, _)), Some((b, _))) if a == b => "inverted",
        (None, _) => "has no defined tetrahedral configuration in the input",
        _ => "lost its four tetrahedral ligands or their configuration is undefined",
    };
    Some(format!("protected stereocenter {center} {message}"))
}

/// Bonds as 0-based index pairs, lower index first.
pub fn bonds(atoms: &[Atom], rules: &BondRules) -> BTreeSet<(usize, usize)> {
    let mut found = BTreeSet::new();
    for i in 0..atoms.len() {
        for j in (i + 1)..atoms.len() {
            if distance(&atoms[i], &atoms[j]) <= rules.cutoff(&atoms[i].symbol, &atoms[j].symbol) {
                found.insert((i, j));
            }
        }
    }
    found
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BondChange {
    /// 0-based atom indices.
    pub atoms: (usize, usize),
    /// Labels as people read them: element and 1-based index, such as `Pd1`.
    pub labels: (String, String),
    pub before_angstrom: f64,
    pub after_angstrom: f64,
    /// The distance at which the pair counts as bonded.
    #[serde(default)]
    pub cutoff_angstrom: f64,
}

/// How close to the cutoff both distances of a change must lie to be called a
/// shift across it. A real break moves an atom well away: Pd–N 2.20 to 3.05 Å
/// against a 2.73 Å cutoff, C–C 1.53 to 3.13 Å against 1.90 Å. The M3 run on a
/// Cu(I) intermediate found Cu–C distances of 2.80 Å before and 2.67–2.70 Å after,
/// within a tenth of an Å of the cutoff on both sides, which read like a new bond.
/// The change still holds the structure, because the cutoff is the rule; the
/// sentence only tells a person to look before dropping it.
pub const NEAR_CUTOFF_ANGSTROM: f64 = 0.15;

impl BondChange {
    pub fn near_cutoff(&self) -> bool {
        (self.before_angstrom - self.cutoff_angstrom).abs() <= NEAR_CUTOFF_ANGSTROM
            && (self.after_angstrom - self.cutoff_angstrom).abs() <= NEAR_CUTOFF_ANGSTROM
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CoordinationChange {
    pub atom: usize,
    pub label: String,
    pub before: usize,
    pub after: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TopologyChange {
    pub broken: Vec<BondChange>,
    pub formed: Vec<BondChange>,
    /// Metal atoms whose number of bonded neighbors changed.
    pub coordination: Vec<CoordinationChange>,
}

impl TopologyChange {
    pub fn is_empty(&self) -> bool {
        self.broken.is_empty() && self.formed.is_empty() && self.coordination.is_empty()
    }

    /// One line per change, for reasons and reports.
    pub fn describe(&self) -> Vec<String> {
        let bond = |kind: &str, change: &BondChange| {
            let near = if change.near_cutoff() {
                format!(
                    "; both near the {:.2} A cutoff, so it may only have shifted",
                    change.cutoff_angstrom
                )
            } else {
                String::new()
            };
            format!(
                "bond {}-{} {kind} ({:.2} -> {:.2} A{near})",
                change.labels.0, change.labels.1, change.before_angstrom, change.after_angstrom
            )
        };
        self.broken
            .iter()
            .map(|change| bond("broken", change))
            .chain(self.formed.iter().map(|change| bond("formed", change)))
            .chain(self.coordination.iter().map(|change| {
                format!(
                    "{} coordination {} -> {}",
                    change.label, change.before, change.after
                )
            }))
            .collect()
    }
}

fn label(atoms: &[Atom], index: usize) -> String {
    format!("{}{}", normalized_symbol(&atoms[index].symbol), index + 1)
}

/// Compares the bonds of `result` with those of `reference`, atom by atom. The two
/// must hold the same elements in the same order; anything else means the result
/// does not belong to this structure, which is an error rather than a change.
pub fn compare(reference: &[Atom], result: &[Atom], rules: &BondRules) -> Result<TopologyChange> {
    if reference.len() != result.len() {
        return Err(SayukiError::new(format!(
            "result has {} atoms, input has {}",
            result.len(),
            reference.len()
        )));
    }
    if let Some(index) = (0..reference.len()).find(|index| {
        normalized_symbol(&reference[*index].symbol) != normalized_symbol(&result[*index].symbol)
    }) {
        return Err(SayukiError::new(format!(
            "result atom {} is {}, input atom {} is {}",
            index + 1,
            normalized_symbol(&result[index].symbol),
            index + 1,
            normalized_symbol(&reference[index].symbol)
        )));
    }
    let before = bonds(reference, rules);
    let after = bonds(result, rules);
    let change = |pair: &(usize, usize)| BondChange {
        atoms: *pair,
        labels: (label(reference, pair.0), label(reference, pair.1)),
        before_angstrom: distance(&reference[pair.0], &reference[pair.1]),
        after_angstrom: distance(&result[pair.0], &result[pair.1]),
        cutoff_angstrom: rules.cutoff(&reference[pair.0].symbol, &reference[pair.1].symbol),
    };
    let broken = before.difference(&after).map(change).collect::<Vec<_>>();
    let formed = after.difference(&before).map(change).collect::<Vec<_>>();
    let count = |set: &BTreeSet<(usize, usize)>, atom: usize| {
        set.iter().filter(|(i, j)| *i == atom || *j == atom).count()
    };
    let coordination = (0..reference.len())
        .filter(|atom| is_metal(&reference[*atom].symbol))
        .filter_map(|atom| {
            let (old, new) = (count(&before, atom), count(&after, atom));
            (old != new).then(|| CoordinationChange {
                atom,
                label: label(reference, atom),
                before: old,
                after: new,
            })
        })
        .collect();
    Ok(TopologyChange {
        broken,
        formed,
        coordination,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transition_metals_are_the_d_and_f_blocks() {
        for symbol in ["Sc", "Cu", "zn", "Pd", "La", "Gd", "Hg", "U"] {
            assert!(is_transition_metal(symbol), "{symbol}");
        }
        for symbol in ["Na", "Mg", "Al", "Sn", "C", "Ga", "X"] {
            assert!(!is_transition_metal(symbol), "{symbol}");
        }
    }

    fn atom(symbol: &str, x: f64, y: f64, z: f64) -> Atom {
        Atom {
            symbol: symbol.to_string(),
            x,
            y,
            z,
            extra: Vec::new(),
        }
    }

    // [Pd(NH3)5]2+ reduced to the Pd–N skeleton: four equatorial N at 2.07 Å and
    // an apical N at 2.20 Å, which a real optimization pushed to 3.05 Å.
    fn pd_n5(apical: f64) -> Vec<Atom> {
        vec![
            atom("Pd", 0.0, 0.0, 0.0),
            atom("N", 2.07, 0.0, 0.0),
            atom("N", -2.07, 0.0, 0.0),
            atom("N", 0.0, 2.07, 0.0),
            atom("N", 0.0, -2.07, 0.0),
            atom("N", 0.0, 0.0, apical),
        ]
    }

    #[test]
    fn a_stretched_metal_ligand_bond_is_reported_broken() {
        let change = compare(&pd_n5(2.20), &pd_n5(3.05), &BondRules::default()).unwrap();
        assert_eq!(
            change.describe(),
            vec![
                "bond Pd1-N6 broken (2.20 -> 3.05 A)".to_string(),
                "Pd1 coordination 5 -> 4".to_string(),
            ]
        );
        // A modest stretch of a dative bond is not a change.
        assert!(compare(&pd_n5(2.20), &pd_n5(2.45), &BondRules::default())
            .unwrap()
            .is_empty());
    }

    // A dative bond that moved a few hundredths of an Å across the cutoff is still
    // a change, but the sentence says so; one that moved far is not called near.
    #[test]
    fn a_shift_across_the_cutoff_is_named_as_one() {
        let rules = BondRules::default();
        let cutoff = rules.cutoff("Pd", "N");
        assert!((cutoff - 2.73).abs() < 0.01, "{cutoff}");
        let change = compare(&pd_n5(cutoff - 0.05), &pd_n5(cutoff + 0.08), &rules).unwrap();
        assert!(change.broken[0].near_cutoff());
        assert_eq!(
            change.describe()[0],
            format!(
                "bond Pd1-N6 broken ({:.2} -> {:.2} A; both near the {cutoff:.2} A cutoff, so it may only have shifted)",
                cutoff - 0.05,
                cutoff + 0.08
            )
        );
        let far = compare(&pd_n5(2.20), &pd_n5(cutoff + 0.08), &rules).unwrap();
        assert!(!far.broken[0].near_cutoff());
    }

    #[test]
    fn a_pair_cutoff_overrides_the_scales() {
        let mut rules = BondRules::default();
        rules.set_pair_cutoff("n-pd", 3.2).unwrap();
        assert!(compare(&pd_n5(2.20), &pd_n5(3.05), &rules)
            .unwrap()
            .is_empty());
        assert!(rules.set_pair_cutoff("PdN", 3.2).is_err());
    }

    #[test]
    fn organic_bonds_use_the_covalent_scale() {
        let ethane = |cc: f64| vec![atom("C", 0.0, 0.0, 0.0), atom("C", cc, 0.0, 0.0)];
        let rules = BondRules::default();
        assert!(compare(&ethane(1.53), &ethane(1.85), &rules)
            .unwrap()
            .is_empty());
        let change = compare(&ethane(1.53), &ethane(2.10), &rules).unwrap();
        assert_eq!(
            change.describe(),
            vec!["bond C1-C2 broken (1.53 -> 2.10 A)"]
        );
    }

    #[test]
    fn a_result_with_other_atoms_is_an_error() {
        let rules = BondRules::default();
        let short = &pd_n5(2.2)[..5];
        assert!(compare(&pd_n5(2.2), short, &rules).is_err());
        let mut swapped = pd_n5(2.2);
        swapped[1].symbol = "O".to_string();
        assert!(compare(&pd_n5(2.2), &swapped, &rules)
            .unwrap_err()
            .to_string()
            .contains("result atom 2 is O"));
    }

    #[test]
    fn metals_exclude_metalloids() {
        for metal in ["Li", "Mg", "Al", "Fe", "Pd", "Pt", "Sn", "Gd", "U"] {
            assert!(is_metal(metal), "{metal}");
        }
        for other in ["H", "B", "C", "Si", "Ge", "As", "Sb", "Te", "Se", "Cl"] {
            assert!(!is_metal(other), "{other}");
        }
    }
}
