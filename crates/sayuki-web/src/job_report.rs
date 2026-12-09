//! `results/report.html`: one job's results in one offline page
//! (docs/v1-overhaul.zh.md, section 9.2), which is also where a person tries
//! another selection before the next `go`.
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
//! coordinates, bonds from the job's own bond rules, the bonds a held structure
//! broke or formed against the geometry its step started from, and that geometry
//! laid over the held one by a rigid fit (`superposed_by_index`). The page may
//! rotate a view, page a table, and format numbers, and must not compare,
//! perceive, or fit anything, as in the isostat report.
//!
//! Selecting again. `selection` carries the structures the current selection chose
//! from, with their energies and pictures, and the page sends them with the
//! numbers a person types to `select` in the embedded wasm module
//! (`crate::api`): the same Rust the next `go` runs, so the page never computes a
//! selection of its own. What it shows is a preview; the line it offers for
//! `job.toml` is what makes it real. A build without the module writes the page
//! without that panel's answers, and says so.
//!
//! The page builds its DOM with `textContent`, and its Content-Security-Policy
//! blocks every outside connection, because XYZ comments and reasons are text from
//! program output; it allows `'wasm-unsafe-eval'`, which instantiating the module
//! needs and nothing else uses.
//!
//! The data document is part of no contract: the page is the interface, and the
//! document changes with it. Field names are serde's, so the template and this
//! file must change together.

use crate::page_wasm::{PageWasm, WASM_LOADER};
use sayuki_core::isostat::{normalized_symbol, superposed_by_index};
use sayuki_core::keep::{KeepRules, KeepTable};
use sayuki_core::topology::{bonds, compare, BondRules};
use sayuki_core::xyz::Atom;
use serde::Serialize;

const DATA_SLOT: &str = "__JOB_REPORT_DATA__";
const WASM_SLOT: &str = "__SAYUKI_WASM__";
const LOADER_SLOT: &str = "__SAYUKI_WASM_LOADER__";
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
    /// What the page may select again; `None` while a batch runs or before
    /// anything passed.
    pub selection: Option<ReportSelection>,
}

/// The selection a person may try again in the page: the final ensemble's, or,
/// before the end, the latest step's, which picks the next step's input.
#[derive(Clone, Debug, Default, Serialize)]
pub struct ReportSelection {
    pub frequency_step: bool,
    pub protect_stereo: bool,
    /// `final`, or the name of the step whose selection this is: `keep =` goes
    /// under `[final]`, or in the `[[step]]` table with that name.
    pub target: String,
    /// `keep` as job.toml has it now.
    pub keep: KeepTable,
    /// Every preset's numbers, for the page to show what a field left empty means.
    pub presets: Vec<KeepRules>,
    /// The energies are free energies, as `go` passes to `select`.
    pub free_energy: bool,
    pub temperature: f64,
    /// The structures the selection chooses from, each with a picture.
    pub candidates: Vec<SelectionCandidate>,
    /// What the job keeps now, lowest first.
    pub kept: Vec<String>,
    /// Candidates without a picture under `MAX_EMBEDDED_ATOMS`; with any, the page
    /// cannot select again, because the result would leave them out.
    pub left_out: usize,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct SelectionCandidate {
    pub gibbs_hartree: Option<f64>,
    pub id: String,
    pub energy_hartree: f64,
    pub picture: usize,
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
    /// The geometry the gate compared it with, fitted onto `picture` by a rigid
    /// motion with atoms matched by index, and the RMSD of that fit in Å.
    pub overlay: Option<usize>,
    pub overlay_rmsd: Option<f64>,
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

fn centre(atoms: &[Atom]) -> [f64; 3] {
    let count = atoms.len().max(1) as f64;
    atoms
        .iter()
        .fold([0.0; 3], |sum, atom| {
            [sum[0] + atom.x, sum[1] + atom.y, sum[2] + atom.z]
        })
        .map(|value| value / count)
}

fn scaled(points: impl Iterator<Item = [f64; 3]>, centre: [f64; 3]) -> Vec<i64> {
    points
        .flat_map(|point| {
            [
                point[0] - centre[0],
                point[1] - centre[1],
                point[2] - centre[2],
            ]
            .map(|value| (value * COORDINATE_SCALE).round() as i64)
        })
        .collect()
}

impl ReportStructure {
    /// `reference` fitted onto `atoms` by a rigid motion, atoms matched by index,
    /// and centred where `ReportStructure::new` centres `atoms`, so the page draws
    /// the two in one frame. Its bonds are the reference's own. Returns the RMSD
    /// of the fit too; `None` for a reference of other atoms.
    pub fn overlay(reference: &[Atom], atoms: &[Atom], rules: &BondRules) -> Option<(Self, f64)> {
        let (rmsd, placed) = superposed_by_index(atoms, reference)?;
        let flat = bonds(reference, rules)
            .into_iter()
            .flat_map(|(left, right)| [left, right])
            .collect();
        let picture = Self {
            xyz: scaled(placed.into_iter(), centre(atoms)),
            bonds: flat,
            formed: Vec::new(),
            broken: Vec::new(),
        };
        Some((picture, rmsd))
    }

    /// A picture of `atoms` with the job's bond rules. With a `reference`, the
    /// geometry the step started from, the bonds that changed are marked.
    pub fn new(atoms: &[Atom], rules: &BondRules, reference: Option<&[Atom]>) -> Self {
        let xyz = scaled(
            atoms.iter().map(|atom| [atom.x, atom.y, atom.z]),
            centre(atoms),
        );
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

/// The page, with the report embedded as JSON and, when this build has one, the
/// wasm module that selects again. The module and its loader go in first: they
/// sit before the data in the template, so text from program output in the data
/// can never be taken for their slots.
pub fn job_report_html(report: &JobReport) -> String {
    let data = serde_json::to_string(report).unwrap_or_else(|_| "{}".to_string());
    TEMPLATE
        .replacen(WASM_SLOT, &PageWasm::Report.base64(), 1)
        .replacen(LOADER_SLOT, WASM_LOADER, 1)
        .replacen(DATA_SLOT, &embeddable_json(&data), 1)
}

/// Every keep preset, in the order the page offers them.
pub fn keep_presets() -> Vec<KeepRules> {
    ["wide", "standard", "final", "all"]
        .into_iter()
        .filter_map(|name| KeepRules::preset(name).ok())
        .collect()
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
        assert!(page.contains("script-src 'unsafe-inline' 'wasm-unsafe-eval'"));
        assert_eq!(page.matches("id=\"report-data\"").count(), 1);
        assert!(page.contains("function sayukiWasm("));
        assert!(!page.contains(WASM_SLOT) && !page.contains(LOADER_SLOT));
    }

    #[test]
    fn a_held_structure_is_overlaid_on_its_reference() {
        let before = [atom("C", 0.0), atom("O", 1.2), atom("H", 4.0)];
        let after = [atom("C", 0.0), atom("O", 3.0), atom("H", 4.0)];
        let (overlay, rmsd) =
            ReportStructure::overlay(&before, &after, &BondRules::default()).unwrap();
        // Centred on the held structure, with the reference's own bond.
        assert_eq!(overlay.xyz.len(), 9);
        assert_eq!(overlay.bonds, vec![0, 1]);
        assert!(rmsd > 0.5 && rmsd < 1.0, "{rmsd}");
        // The fit puts the reference's centre on the held structure's, which the
        // held picture has at the origin.
        let reference_centre = overlay.xyz.iter().step_by(3).sum::<i64>() as f64 / 3.0;
        assert!(reference_centre.abs() < 2.0, "{reference_centre}");
        assert!(ReportStructure::overlay(&before[..2], &after, &BondRules::default()).is_none());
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
