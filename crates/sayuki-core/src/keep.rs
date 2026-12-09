//! Selection after a step (docs/v1-overhaul.zh.md, section 6.1, `keep`), shared by
//! the job model and the pages.
//!
//! Only structures that passed the gate reach this module; it never sees an
//! unconverged, suspicious, or failed one. It removes duplicates and applies the
//! energy window, population, and count limits with isostat in CREGEN mode, the
//! same code `sayukiclus isostat` runs, so a job and a hand-run isostat on the same
//! ensemble agree. Each structure's ID rides along in its frame metadata, which
//! isostat carries through to cluster representatives and members.
//!
//! It lives in core, not with the job model, because `report.html` re-selects in
//! the browser through this same function compiled to wasm: what the page shows
//! for a rule is what the next `go` would keep with it. The engine turns
//! `job.toml`'s `keep` into `KeepRules`; this module only applies them.

use crate::isostat::{cluster_frames, weigh_frames, IsostatMode, IsostatOptions};
use crate::xyz::{Atom, Frame};
use crate::{Result, SayukiError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The electronic window is the 1.0 default. With both windows, G ranks the
/// eligible structures for duplicate, population and count decisions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Screening {
    #[default]
    E,
    G,
    #[serde(rename = "E_or_G")]
    Either,
}

impl Screening {
    pub fn label(self) -> &'static str {
        match self {
            Self::E => "E",
            Self::G => "G",
            Self::Either => "E_or_G",
        }
    }
}

/// `keep` as a table: a preset and the numbers that differ from it, as `job.toml`
/// writes it (`keep = { preset = "final", energy_window = 2.0 }`) and as a page
/// sends it. A number left out keeps the preset's, so a table cannot take a
/// preset's window away, only change it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeepTable {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quantity: Option<Screening>,
    /// kcal/mol above the lowest structure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub energy_window: Option<f64>,
    /// Duplicate threshold on permutation-invariant RMSD, Å.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rmsd: Option<f64>,
    /// Duplicate threshold on energy, kcal/mol.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub energy_threshold: Option<f64>,
    /// Keep the lowest structures up to this cumulative Boltzmann population.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub population: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_structures: Option<usize>,
}

impl KeepTable {
    /// The rules this table means: its preset, `standard` when it names none, with
    /// its numbers in place of the preset's, checked.
    pub fn rules(&self) -> Result<KeepRules> {
        let mut rules = KeepRules::preset(self.preset.as_deref().unwrap_or("standard").trim())?;
        rules.quantity = self.quantity.unwrap_or_default();
        rules.energy_window = self.energy_window.or(rules.energy_window);
        rules.rmsd = self.rmsd.or(rules.rmsd);
        rules.energy_threshold = self.energy_threshold.or(rules.energy_threshold);
        rules.population = self.population.or(rules.population);
        rules.max_structures = self.max_structures.or(rules.max_structures);
        rules.check()?;
        Ok(rules)
    }
}

/// Selection after a step, resolved from a preset and overrides. Duplicates are
/// removed with isostat in CREGEN mode; `None` thresholds take isostat's CREGEN
/// defaults.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeepRules {
    pub name: String,
    #[serde(default)]
    pub quantity: Screening,
    /// `false` passes every structure that went through the gate.
    pub dedup: bool,
    pub energy_window: Option<f64>,
    pub rmsd: Option<f64>,
    pub energy_threshold: Option<f64>,
    pub population: Option<f64>,
    pub max_structures: Option<usize>,
}

impl KeepRules {
    /// The presets (section 6.1). Numbers follow the 0.4 standard project: 6 kcal/mol
    /// after sampling as CREST uses, then 3 kcal/mol and an RMSD of 0.20 Å after DFT
    /// and for the final ensemble.
    pub fn preset(name: &str) -> Result<Self> {
        let rules = |window: Option<f64>, rmsd: Option<f64>| Self {
            name: name.to_string(),
            quantity: Screening::E,
            dedup: true,
            energy_window: window,
            rmsd,
            energy_threshold: None,
            population: None,
            max_structures: None,
        };
        match name {
            "wide" => Ok(rules(Some(6.0), None)),
            "standard" | "final" => Ok(rules(Some(3.0), Some(0.20))),
            "all" => Ok(Self {
                dedup: false,
                ..rules(None, None)
            }),
            other => Err(SayukiError::new(format!(
                "unknown keep preset {other}; expected wide, standard, final, or all"
            ))),
        }
    }

    /// Refuses numbers a selection cannot use, for `job.toml` and for a page alike:
    /// every threshold positive, the population a fraction, a count of at least 1.
    pub fn check(&self) -> Result<()> {
        let positive = [
            ("energy_window", self.energy_window),
            ("rmsd", self.rmsd),
            ("energy_threshold", self.energy_threshold),
            ("population", self.population),
        ];
        for (field, value) in positive {
            if value.is_some_and(|value| !(value.is_finite() && value > 0.0)) {
                return Err(SayukiError::new(format!(
                    "keep {field} must be a positive number"
                )));
            }
        }
        if self.population.is_some_and(|population| population > 1.0) {
            return Err(SayukiError::new("keep population is a fraction, at most 1"));
        }
        if self.max_structures == Some(0) {
            return Err(SayukiError::new("keep max_structures must be at least 1"));
        }
        Ok(())
    }

    /// The rules as `job.toml` writes them: the preset they started from and every
    /// number that differs from it.
    pub fn table(&self) -> KeepTable {
        let base = Self::preset(&self.name).ok();
        let differs = |value: Option<f64>, pick: fn(&Self) -> Option<f64>| {
            let preset = base.as_ref().and_then(pick);
            match (value, preset) {
                (Some(value), Some(preset)) if (value - preset).abs() <= 1e-12 => None,
                (value, _) => value,
            }
        };
        KeepTable {
            preset: Some(self.name.clone()),
            quantity: (self.quantity != Screening::E).then_some(self.quantity),
            energy_window: differs(self.energy_window, |rules| rules.energy_window),
            rmsd: differs(self.rmsd, |rules| rules.rmsd),
            energy_threshold: differs(self.energy_threshold, |rules| rules.energy_threshold),
            population: differs(self.population, |rules| rules.population),
            max_structures: self.max_structures.filter(|count| {
                base.as_ref().and_then(|rules| rules.max_structures) != Some(*count)
            }),
        }
    }

    /// The rules as the value of `keep =` in `job.toml`: the preset's name alone
    /// when nothing differs from it, else an inline table, so the line a page
    /// offers reads like one a person would write.
    pub fn toml_value(&self) -> String {
        let table = self.table();
        let mut fields = Vec::new();
        if let Some(quantity) = table.quantity {
            fields.push(format!("quantity = \"{}\"", quantity.label()));
        }
        let numbers = [
            ("energy_window", table.energy_window),
            ("rmsd", table.rmsd),
            ("energy_threshold", table.energy_threshold),
            ("population", table.population),
        ];
        for (field, value) in numbers {
            if let Some(value) = value {
                fields.push(format!("{field} = {}", number(value)));
            }
        }
        if let Some(count) = table.max_structures {
            fields.push(format!("max_structures = {count}"));
        }
        if fields.is_empty() {
            return format!("\"{}\"", self.name);
        }
        format!("{{ preset = \"{}\", {} }}", self.name, fields.join(", "))
    }
}

// TOML needs a decimal point or digits for a float; `{}` of an f64 prints `3` for
// 3.0, which TOML would read as an integer and the job then refuse.
fn number(value: f64) -> String {
    let text = format!("{value}");
    if text.contains('.') || text.contains('e') {
        text
    } else {
        format!("{text}.0")
    }
}

const ID_KEY: &str = "sayuki_id";

/// A structure offered for selection.
pub struct Candidate<'a> {
    pub id: &'a str,
    pub atoms: &'a [Atom],
    pub energy_hartree: f64,
    pub gibbs_hartree: Option<f64>,
}

#[derive(Debug, Default, PartialEq, Serialize)]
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
    select_for_job(candidates, rules, free_energy, temperature, true)
}

/// Job and report entry point. A final energy has already been summed by the
/// caller. Intermediate Gibbs windows use only current-basis Gibbs energies.
/// A job protecting a stereoisomer disables both reflection and mirror weights.
pub fn select_for_job(
    candidates: &[Candidate<'_>],
    rules: &KeepRules,
    free_energy: bool,
    temperature: f64,
    allow_reflection: bool,
) -> Result<Selection> {
    if rules.quantity == Screening::E {
        return select_ranked(
            candidates,
            rules,
            free_energy,
            temperature,
            allow_reflection,
        );
    }
    let mut dropped = BTreeMap::new();
    let mut ranked = Vec::new();
    let eligible = candidates
        .iter()
        .filter_map(|c| Some((c, c.gibbs_hartree.filter(|g| g.is_finite())?)));
    let lowest_g = eligible
        .clone()
        .map(|(_, g)| g)
        .fold(f64::INFINITY, f64::min);
    let lowest_e = eligible
        .map(|(c, _)| c.energy_hartree)
        .fold(f64::INFINITY, f64::min);
    let mut ranking = rules.clone();
    if rules.quantity == Screening::Either {
        // Filter the union once. A second G-only window would lose E-only survivors.
        ranking.energy_window = None;
    }
    for candidate in candidates {
        let Some(g) = candidate.gibbs_hartree.filter(|g| g.is_finite()) else {
            dropped.insert(candidate.id.to_string(), format!("no G at {temperature} K"));
            continue;
        };
        if rules.quantity == Screening::Either {
            if let Some(window) = rules.energy_window {
                if relative_kcal(candidate.energy_hartree, lowest_e) > window
                    && relative_kcal(g, lowest_g) > window
                {
                    dropped.insert(
                        candidate.id.to_string(),
                        format!("above both E and G windows of {window} kcal/mol"),
                    );
                    continue;
                }
            }
        }
        ranked.push(Candidate {
            energy_hartree: g,
            ..*candidate
        });
    }
    let mut selection = select_ranked(&ranked, &ranking, true, temperature, allow_reflection)?;
    selection.dropped.extend(dropped);
    Ok(selection)
}

fn select_ranked(
    candidates: &[Candidate<'_>],
    rules: &KeepRules,
    free_energy: bool,
    temperature: f64,
    allow_reflection: bool,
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
    let options = IsostatOptions {
        mode: IsostatMode::Cregen,
        allow_reflection,
        mirror_degeneracy: allow_reflection,
        energy_threshold_kcal: rules.energy_threshold,
        energy_window_kcal: rules.energy_window,
        rmsd_threshold_angstrom: rules.rmsd,
        cumulative_population: rules.population,
        temperature: Some(temperature),
        top: rules.max_structures,
        // The selection reads the clusters and their weights only.
        nearest_clusters: false,
        ..IsostatOptions::default()
    };
    // `all` removes no duplicates, but a table that gives it an energy window, a
    // population, or a count still means them, and they apply as isostat applies
    // them to clusters: the window first, then the weights over what is inside it,
    // computed once and never renormalized, then the population and the count, so
    // a structure keeps the population it shows under plain `all`. The weights
    // count mirror degeneracy as the deduplicating rules do, so a structure
    // nothing merges has the same population under `all` and under `final`.
    let weigh = if rules.dedup {
        cluster_frames
    } else {
        weigh_frames
    };
    let result = weigh(&frames, &options)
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
    let lowest = candidates
        .iter()
        .map(|candidate| candidate.energy_hartree)
        .fold(f64::INFINITY, f64::min);
    for candidate in candidates {
        let id = candidate.id.to_string();
        if !selection.dropped.contains_key(&id)
            && !selection.kept.iter().any(|(kept, _)| *kept == id)
        {
            let reason = left_out(rules, relative_kcal(candidate.energy_hartree, lowest));
            selection.dropped.insert(id, reason);
        }
    }
    Ok(selection)
}

// Why a structure that is no duplicate was left out. Isostat reports counts, not
// a reason per frame, so this names the rule that can have left it out: the energy
// window when the structure lies above it (isostat measures it from the lowest
// candidate, as here), else the population or count limit applied after
// duplicates are removed. The state records it, and report.html shows it beside
// the rule a person is trying, so it names that rule's numbers.
fn left_out(rules: &KeepRules, above_lowest_kcal: f64) -> String {
    if let Some(window) = rules
        .energy_window
        .filter(|window| above_lowest_kcal > *window)
    {
        return format!("more than {window} kcal/mol above the lowest");
    }
    let population = rules
        .population
        .map(|fraction| format!("{}% of the population", (fraction * 1000.0).round() / 10.0));
    let count = rules
        .max_structures
        .map(|count| format!("the {count} lowest"));
    match (population, count) {
        (Some(population), Some(count)) => format!("beyond {population} or {count}"),
        (Some(limit), None) | (None, Some(limit)) => format!("beyond {limit}"),
        (None, None) => format!("outside keep {}", rules.name),
    }
}

const HARTREE_TO_KCAL: f64 = 627.509_474_063_1;

pub fn relative_kcal(energy: f64, lowest: f64) -> f64 {
    (energy - lowest) * HARTREE_TO_KCAL
}

#[cfg(test)]
mod tests {
    use super::*;

    fn atom(symbol: &str, x: f64, y: f64) -> Atom {
        Atom {
            symbol: symbol.to_string(),
            x,
            y,
            z: 0.0,
            extra: Vec::new(),
        }
    }

    #[test]
    fn rules_read_back_as_the_line_a_person_would_write() {
        let mut rules = KeepRules::preset("final").unwrap();
        assert_eq!(rules.toml_value(), "\"final\"");
        rules.energy_window = Some(2.0);
        rules.max_structures = Some(5);
        assert_eq!(
            rules.toml_value(),
            "{ preset = \"final\", energy_window = 2.0, max_structures = 5 }"
        );
        let mut wide = KeepRules::preset("wide").unwrap();
        wide.rmsd = Some(0.125);
        wide.population = Some(0.99);
        assert_eq!(
            wide.toml_value(),
            "{ preset = \"wide\", rmsd = 0.125, population = 0.99 }"
        );
    }

    #[test]
    fn duplicates_and_high_energies_are_dropped_with_their_reason() {
        let water = [
            atom("O", 0.0, 0.0),
            atom("H", 0.96, 0.0),
            atom("H", -0.24, 0.93),
        ];
        let bent = [
            atom("O", 0.0, 0.0),
            atom("H", 0.96, 0.0),
            atom("H", -0.9, 0.4),
        ];
        let candidates = [
            Candidate {
                id: "c001",
                atoms: &water,
                energy_hartree: -76.0,
                gibbs_hartree: None,
            },
            Candidate {
                id: "c002",
                atoms: &water,
                energy_hartree: -76.0 + 1e-6,
                gibbs_hartree: None,
            },
            Candidate {
                id: "c003",
                atoms: &bent,
                energy_hartree: -75.99,
                gibbs_hartree: None,
            },
        ];
        let selection = select(
            &candidates,
            &KeepRules::preset("final").unwrap(),
            false,
            298.15,
        )
        .unwrap();
        assert_eq!(selection.kept.len(), 1);
        assert_eq!(selection.kept[0].0, "c001");
        assert_eq!(selection.dropped["c002"], "duplicate of c001");
        assert_eq!(
            selection.dropped["c003"],
            "more than 3 kcal/mol above the lowest"
        );
        // Inside a wider window, c003 is cut by the count, and says so.
        let mut counted = KeepRules::preset("final").unwrap();
        counted.energy_window = Some(8.0);
        counted.max_structures = Some(1);
        let selection = select(&candidates, &counted, false, 298.15).unwrap();
        assert_eq!(selection.dropped["c003"], "beyond the 1 lowest");
        counted.population = Some(0.95);
        let selection = select(&candidates, &counted, false, 298.15).unwrap();
        assert_eq!(
            selection.dropped["c003"],
            "beyond 95% of the population or the 1 lowest"
        );
        let all = select(
            &candidates,
            &KeepRules::preset("all").unwrap(),
            false,
            298.15,
        )
        .unwrap();
        assert_eq!(all.kept.len(), 3);
        assert!(all.dropped.is_empty());
        // `all` with a count keeps the lowest and the populations plain `all` gives.
        let mut counted = KeepRules::preset("all").unwrap();
        counted.max_structures = Some(1);
        let one = select(&candidates, &counted, false, 298.15).unwrap();
        assert_eq!(one.kept, all.kept[..1]);
        assert_eq!(one.dropped["c002"], "beyond the 1 lowest");
        assert_eq!(one.dropped["c003"], "beyond the 1 lowest");
        let mut window = KeepRules::preset("all").unwrap();
        window.energy_window = Some(3.0);
        let inside = select(&candidates, &window, false, 298.15).unwrap();
        assert_eq!(inside.kept.len(), 2);
        assert_eq!(
            inside.dropped["c003"],
            "more than 3 kcal/mol above the lowest"
        );
        // c001 and c002 each hold about half; 0.4 is covered by c001 alone.
        let mut population = KeepRules::preset("all").unwrap();
        population.population = Some(0.4);
        let half = select(&candidates, &population, false, 298.15).unwrap();
        assert_eq!(half.kept.len(), 1);
        assert_eq!(half.dropped["c002"], "beyond 40% of the population");
    }

    // A chiral conformer is two wells, its mirror image a structure of its own
    // only when sampling found it. `final` counts that through isostat's mirror
    // degeneracy; `all` must count it too, or one structure shows two populations.
    #[test]
    fn all_counts_mirror_degeneracy_as_the_deduplicating_rules_do() {
        let at = |symbol: &str, direction: [f64; 3], length: f64| {
            let norm = direction
                .iter()
                .map(|value| value * value)
                .sum::<f64>()
                .sqrt();
            Atom {
                symbol: symbol.to_string(),
                x: direction[0] / norm * length,
                y: direction[1] / norm * length,
                z: direction[2] / norm * length,
                extra: Vec::new(),
            }
        };
        // CHFClBr: tetrahedral, so chiral; flattened, so its own mirror image.
        let tetrahedral = [
            at("C", [1.0, 0.0, 0.0], 0.0),
            at("H", [1.0, 1.0, 1.0], 1.09),
            at("F", [1.0, -1.0, -1.0], 1.35),
            at("Cl", [-1.0, 1.0, -1.0], 1.77),
            at("Br", [-1.0, -1.0, 1.0], 1.94),
        ];
        let flat = [
            at("C", [1.0, 0.0, 0.0], 0.0),
            at("H", [1.0, 0.0, 0.0], 1.09),
            at("F", [0.0, 1.0, 0.0], 1.35),
            at("Cl", [-1.0, 0.0, 0.0], 1.77),
            at("Br", [0.0, -1.0, 0.0], 1.94),
        ];
        let candidates = [
            Candidate {
                id: "c001",
                atoms: &tetrahedral,
                energy_hartree: -100.0,
                gibbs_hartree: None,
            },
            Candidate {
                id: "c002",
                atoms: &flat,
                energy_hartree: -100.0 + 0.5 / HARTREE_TO_KCAL,
                gibbs_hartree: None,
            },
        ];
        let population = |preset: &str| {
            let selection = select(
                &candidates,
                &KeepRules::preset(preset).unwrap(),
                false,
                298.15,
            )
            .unwrap();
            assert_eq!(selection.kept.len(), 2, "{preset}");
            selection.kept
        };
        let all = population("all");
        let deduplicated = population("final");
        for ((id, under_all), (same, under_final)) in all.iter().zip(&deduplicated) {
            assert_eq!(id, same);
            assert!((under_all - under_final).abs() < 1e-12, "{id}");
        }
        // Two wells against one, 0.5 kcal/mol higher.
        let higher = (-0.5_f64 / (0.001_987_204_258_640_83 * 298.15)).exp();
        assert!((all[0].1 - 2.0 / (2.0 + higher)).abs() < 1e-6, "{all:?}");
    }
}
