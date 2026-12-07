//! `results/report.html`: one job's results in one offline page
//! (docs/v1-overhaul.zh.md, section 9.2). This is the static report of milestone
//! M4; re-clustering in the page through wasm comes in M5.
//!
//! What the page holds: the molecule and route, each step's method, selection, and
//! outcome, the ranked ensemble with its energies and populations, the structures
//! the gate held with their reasons and the bonds that changed, the decisions made
//! by hand, `methods.txt`, and links to the other files of `results/`. It is one
//! file with no network access, so it opens by double-click after Xftp brings the
//! folder home, and a browser on a laptop is the only thing it needs.
//!
//! Boundary: the engine decides, this module arranges, the page displays. Every
//! number is the state's, as `results/` writes it; this module only adds what a
//! picture needs and the state does not keep, all computed here in Rust: centred
//! coordinates, bonds from the job's own bond rules, and the bonds a held structure
//! broke or formed against the geometry its step started from. The page may rotate
//! a view, page a table, and format numbers, and must not compare, perceive, or fit
//! anything, as in the isostat report. It builds its DOM with `textContent`, and its
//! Content-Security-Policy blocks every outside connection, because XYZ comments
//! and reasons are text from program output.
//!
//! The data document is part of no contract: the page is the interface, and the
//! document changes with it. Field names are serde's, so the template and this
//! file must change together.

use sayuki_core::isostat::normalized_symbol;
use sayuki_core::topology::{bonds, compare, BondRules};
use sayuki_core::xyz::Atom;
use serde::Serialize;

const DATA_SLOT: &str = "__JOB_REPORT_DATA__";
const TEMPLATE: &str = include_str!("job_report_template.html");

/// Coordinates are stored as integers in thousandths of an Å, which is far finer
/// than a picture shows and keeps the page small; exact ones are in the XYZ files.
pub const COORDINATE_SCALE: f64 = 1000.0;

/// At most this many atoms of coordinates are embedded, about 20 MB of page:
/// enough for every structure of an ordinary job, and the point where a browser
/// tab stops opening at once. Past it, the lowest-ranked structures go without a
/// picture, and the page says so.
pub const MAX_EMBEDDED_ATOMS: usize = 3_000_000;

#[derive(Clone, Debug, Default, Serialize)]
pub struct JobReport {
    /// The SayukiClus version that wrote the page.
    pub version: String,
    pub job: String,
    pub structure: String,
    pub formula: String,
    pub charge: i32,
    pub multiplicity: i32,
    /// `None` is the gas phase.
    pub solvent: Option<String>,
    pub route: String,
    pub advance: String,
    /// `G` or `E`: what the final ranking compares.
    pub energy_key: String,
    /// Steps with a record in the state, of `steps.len()`.
    pub steps_run: usize,
    /// True once the final ensemble exists.
    pub finished: bool,
    /// What a person does next, in a sentence.
    pub next: String,
    pub steps: Vec<ReportStep>,
    /// Ranked: the final ensemble, or what the latest step kept before the end.
    pub ensemble: Vec<ReportEntry>,
    /// The step names of `ReportEntry::step_energies`.
    pub energy_steps: Vec<String>,
    pub held: Vec<ReportHeld>,
    /// Accepted and dropped structures, with the reasons people gave.
    pub decided: Vec<ReportDecision>,
    /// `methods.txt`, whole.
    pub methods: String,
    /// The other files of `results/`, relative to it, for links.
    pub files: Vec<String>,
    /// Element symbols in the job's atom order, which every structure keeps.
    pub symbols: Vec<String>,
    /// The pictures; entries and held structures point here by index.
    pub structures: Vec<ReportStructure>,
    /// Entries and held structures left without a picture by `MAX_EMBEDDED_ATOMS`.
    pub structures_left_out: usize,
    pub coordinate_scale: f64,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct ReportStep {
    pub name: String,
    pub program: String,
    pub task: String,
    pub method: String,
    pub keep: String,
    /// `None` before the step has run.
    pub outcome: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct ReportEntry {
    pub rank: usize,
    pub id: String,
    pub relative_kcal: Option<f64>,
    pub population: Option<f64>,
    pub energy_hartree: Option<f64>,
    /// Each step's electronic energy, in the order of `JobReport::energy_steps`.
    pub step_energies: Vec<Option<f64>>,
    /// Imaginary modes of the last frequency step, in cm⁻¹ (negative).
    pub imaginary_cm: Vec<f64>,
    pub picture: Option<usize>,
    /// Files of this structure in `results/`.
    pub files: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct ReportHeld {
    pub id: String,
    pub step: String,
    pub state: String,
    pub reasons: Vec<String>,
    /// The gate checks that held it, in words: `bond change`, `imaginary freq`.
    pub checks: Vec<String>,
    pub imaginary_cm: Vec<f64>,
    /// `last` when the step left a geometry, `step-input` when it left none.
    pub geometry: String,
    pub picture: Option<usize>,
    pub files: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct ReportDecision {
    pub step: String,
    pub id: String,
    /// `accepted` or `dropped`.
    pub decision: String,
    pub reason: String,
}

/// One picture: coordinates centred on their mean, in thousandths of an Å, as
/// `x y z` triples, and bonds as flat 0-based index pairs.
#[derive(Clone, Debug, Default, Serialize)]
pub struct ReportStructure {
    pub xyz: Vec<i64>,
    pub bonds: Vec<usize>,
    /// Bonds this geometry has and its reference did not.
    pub formed: Vec<usize>,
    /// Bonds the reference had and this geometry lost, drawn between this
    /// geometry's atoms so the picture shows where they were.
    pub broken: Vec<usize>,
}

impl ReportStructure {
    /// A picture of `atoms` with the job's bond rules. With a `reference`, the
    /// geometry the step started from, the bonds that changed are marked.
    pub fn new(atoms: &[Atom], rules: &BondRules, reference: Option<&[Atom]>) -> Self {
        let count = atoms.len().max(1) as f64;
        let centre = atoms.iter().fold([0.0; 3], |sum, atom| {
            [sum[0] + atom.x, sum[1] + atom.y, sum[2] + atom.z]
        });
        let centre = centre.map(|value| value / count);
        let xyz = atoms
            .iter()
            .flat_map(|atom| {
                [atom.x - centre[0], atom.y - centre[1], atom.z - centre[2]]
                    .map(|value| (value * COORDINATE_SCALE).round() as i64)
            })
            .collect();
        let flat = |pairs: Vec<(usize, usize)>| {
            pairs
                .into_iter()
                .flat_map(|(left, right)| [left, right])
                .collect::<Vec<_>>()
        };
        // A reference of other atoms cannot be compared; the picture then shows
        // the bonds alone rather than changes that mean nothing.
        let change = reference.and_then(|reference| compare(reference, atoms, rules).ok());
        Self {
            xyz,
            bonds: flat(bonds(atoms, rules).into_iter().collect()),
            formed: flat(change.as_ref().map_or_else(Vec::new, |change| {
                change.formed.iter().map(|bond| bond.atoms).collect()
            })),
            broken: flat(change.as_ref().map_or_else(Vec::new, |change| {
                change.broken.iter().map(|bond| bond.atoms).collect()
            })),
        }
    }
}

/// A Hill formula, `C4H10`: carbon, then hydrogen, then the rest alphabetically;
/// without carbon, every element alphabetically.
pub fn formula(atoms: &[Atom]) -> String {
    let mut counts = std::collections::BTreeMap::<String, usize>::new();
    for atom in atoms {
        *counts.entry(normalized_symbol(&atom.symbol)).or_default() += 1;
    }
    let mut order = Vec::new();
    if counts.contains_key("C") {
        for first in ["C", "H"] {
            if let Some(count) = counts.remove(first) {
                order.push((first.to_string(), count));
            }
        }
    }
    order.extend(counts);
    order
        .into_iter()
        .map(|(symbol, count)| {
            if count == 1 {
                symbol
            } else {
                format!("{symbol}{count}")
            }
        })
        .collect()
}

/// Element symbols as the page colours them, `CL` and `cl` both `Cl`.
pub fn symbols(atoms: &[Atom]) -> Vec<String> {
    atoms
        .iter()
        .map(|atom| normalized_symbol(&atom.symbol))
        .collect()
}

/// The atoms in one picture, for `MAX_EMBEDDED_ATOMS`.
pub fn atoms_in(picture: &ReportStructure) -> usize {
    picture.xyz.len() / 3
}

// JSON may hold any text from a program's output or a file name. Inside a script
// element only a `<` can end the block early (`</script>`, `<!--`), so escaping
// that one character is enough, and the JSON parser turns it back.
fn embeddable_json(json: &str) -> String {
    json.replace('<', "\\u003c")
}

/// The page, with the report embedded as JSON.
pub fn job_report_html(report: &JobReport) -> String {
    let data = serde_json::to_string(report).unwrap_or_else(|_| "{}".to_string());
    TEMPLATE.replacen(DATA_SLOT, &embeddable_json(&data), 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn atom(symbol: &str, x: f64) -> Atom {
        Atom {
            symbol: symbol.to_string(),
            x,
            y: 0.0,
            z: 0.0,
            extra: Vec::new(),
        }
    }

    #[test]
    fn pictures_are_centred_and_mark_changed_bonds() {
        let before = [atom("C", 0.0), atom("O", 1.2), atom("H", 4.0)];
        let after = [atom("C", 0.0), atom("O", 3.0), atom("H", 4.0)];
        let picture = ReportStructure::new(&after, &BondRules::default(), Some(&before));
        assert_eq!(picture.xyz, vec![-2333, 0, 0, 667, 0, 0, 1667, 0, 0]);
        assert_eq!(picture.broken, vec![0, 1]);
        assert_eq!(picture.formed, vec![1, 2]);
        assert_eq!(picture.bonds, vec![1, 2]);
    }

    #[test]
    fn formulas_follow_hill_order() {
        let atoms = [
            atom("H", 0.0),
            atom("c", 0.0),
            atom("Cl", 0.0),
            atom("H", 0.0),
            atom("C", 0.0),
        ];
        assert_eq!(formula(&atoms), "C2H2Cl");
        assert_eq!(
            formula(&[atom("O", 0.0), atom("H", 0.0), atom("H", 0.0)]),
            "H2O"
        );
    }

    #[test]
    fn page_loads_nothing_from_outside_the_file() {
        let page = job_report_html(&JobReport::default());
        assert!(!page.contains("http://"));
        assert!(!page.contains("https://"));
        assert!(!page.contains("<script src"));
        assert!(!page.contains("<link"));
        assert!(!page.contains("@import"));
        assert!(page.contains("default-src 'none'"));
        assert_eq!(page.matches("id=\"report-data\"").count(), 1);
    }

    #[test]
    fn page_builds_its_dom_without_html_strings() {
        // Reasons and file names come from program output: text nodes only.
        assert!(!TEMPLATE.contains("innerHTML"));
        assert!(!TEMPLATE.contains("insertAdjacentHTML"));
        assert!(!TEMPLATE.contains("document.write"));
        assert!(!TEMPLATE.contains("eval("));
    }

    #[test]
    fn text_from_programs_cannot_end_the_data_block() {
        let report = JobReport {
            job: "</script><b>x</b>".to_string(),
            ..JobReport::default()
        };
        let page = job_report_html(&report);
        assert!(!page.contains("</script><b>"));
        assert!(page.contains("\\u003c/script>"));
        assert!(!page.contains(DATA_SLOT));
    }
}
