//! `workbench.html` and the calls it makes into Rust.
//!
//! The workbench is one offline page, published with each release, where a person
//! opens structure files and makes initial guesses without installing anything
//! (docs/v1-overhaul.zh.md, section 9.3): it plays the frames of an XYZ file or a
//! Gaussian or ORCA optimization, turns the bonds a person clicks into torsion
//! seeds, assembles clusters from fragments, and removes duplicates from an
//! ensemble (T3). Everything it shows is computed here, by the same core code the
//! command line runs: `gen torsion`, `gen assemble`, and `isostat`. The page
//! keeps each file's text and sends it back with every call, so a call reads the
//! file exactly as the command would, never coordinates rounded for drawing.
//!
//! The generators reach files only through `GeneratorFiles`; `MemoryFiles` gives
//! them the frames the page sent and keeps what they write, so they run here
//! unchanged. Errors are the generators' own, which name command-line options
//! (`--count`, `--angle-step`); the page labels its fields with those names.
//!
//! What this module must not do: decide anything the command line would decide
//! differently. Options the page does not offer keep the command's defaults.

use crate::job_report::{ReportStructure, COORDINATE_SCALE, MAX_EMBEDDED_ATOMS};
use crate::page_wasm::{PageWasm, WASM_LOADER};
use sayuki_core::coordinates::{parse_structure_text, CoordinateFormat, StructureFile};
use sayuki_core::generate::{
    generate_genmer, generate_gentor, genmer_report_text, gentor_report_text, rotor_decisions,
    torsion_for_bond, GeneratorFiles, GeneratorPath, GenmerFragment, GenmerOptions, GentorOptions,
    RotorMode,
};
use sayuki_core::isostat::{
    analyze_frames, cluster_xyz_text, normalized_symbol, summary_table, IsostatMode, IsostatOptions,
};
use sayuki_core::keep::relative_kcal;
use sayuki_core::topology::BondRules;
use sayuki_core::xyz::{parse_xyz_in_unit, xyz_text, EnergyUnit, Frame};
use sayuki_core::{Result, SayukiError};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const TEMPLATE: &str = include_str!("workbench_template.html");
const WASM_SLOT: &str = "__SAYUKI_WASM__";
const LOADER_SLOT: &str = "__SAYUKI_WASM_LOADER__";
const VERSION_SLOT: &str = "__SAYUKI_VERSION__";

/// The most structures one generation may ask for. Each call runs on the page's
/// only thread, so a larger run would freeze the tab; the command line has no
/// such limit.
pub const MAX_GENERATED: usize = 5000;

/// The page, with this build's wasm module, its loader, and the version the
/// loader checks the module against.
pub fn workbench_html() -> String {
    TEMPLATE
        .replacen(WASM_SLOT, &PageWasm::Workbench.base64(), 1)
        .replacen(LOADER_SLOT, WASM_LOADER, 1)
        .replace(VERSION_SLOT, env!("CARGO_PKG_VERSION"))
}

/// A file the page holds: its name, which gives the format, and its text, with
/// the unit of energies its comments state none for, as `--energy-unit`. The page
/// sends one unit with every call, so the trajectory and the duplicate table read
/// the same energies (issue #25).
#[derive(Debug, Deserialize)]
pub struct FileRequest {
    pub name: String,
    pub text: String,
    #[serde(default)]
    pub energy_unit: Option<EnergyUnit>,
}

// A file's frames, as the command line reads them: an XYZ file's comments in the
// unit given, as `isostat --energy-unit` reads them, and everything else as is.
fn file_frames(request: &FileRequest) -> Result<(StructureFile, Vec<Frame>)> {
    match request.energy_unit {
        Some(unit) if is_xyz(&request.name) => Ok((
            StructureFile::Coordinates(CoordinateFormat::Xyz),
            parse_xyz_in_unit(&request.text, &request.name, None, unit)?,
        )),
        _ => parse_structure_text(&request.name, &request.text),
    }
}

/// One frame as the page draws it: coordinates centred on their mean in units of
/// `1/scale` Å, and bonds as flat 0-based pairs, both as `report.html` has them.
#[derive(Debug, Serialize)]
pub struct FrameView {
    pub symbols: Vec<String>,
    pub xyz: Vec<i64>,
    pub bonds: Vec<usize>,
    pub comment: String,
    pub energy_hartree: Option<f64>,
    pub energy_key: Option<String>,
    /// Above the lowest energy of the file, in kcal/mol.
    pub relative_kcal: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct ReadAnswer {
    /// `XYZ`, `Gaussian input`, `ORCA input`, `Gaussian log`, or `ORCA output`.
    pub kind: String,
    pub frames: Vec<FrameView>,
    pub scale: f64,
    /// The file is extended XYZ with energies that state no unit and none was
    /// given, so no relative energy is shown: ASE writes eV, and `isostat` refuses
    /// such a file without `--energy-unit` rather than guess.
    pub unit_needed: bool,
}

/// `read`: the frames of a file, for the page to draw and play.
pub fn read(request: &FileRequest) -> Result<ReadAnswer> {
    let (kind, frames) = file_frames(request)?;
    let unit_needed = request.energy_unit.is_none()
        && frames.iter().any(|frame| {
            frame.energy_hartree.is_some() && frame.metadata.contains_key("Properties")
        });
    Ok(ReadAnswer {
        kind: kind.label().to_string(),
        frames: views(&request.name, &frames, !unit_needed)?,
        scale: COORDINATE_SCALE,
        unit_needed,
    })
}

fn views(name: &str, frames: &[Frame], with_energies: bool) -> Result<Vec<FrameView>> {
    let atoms = frames.iter().map(|frame| frame.atoms.len()).sum::<usize>();
    if atoms > MAX_EMBEDDED_ATOMS {
        return Err(SayukiError::new(format!(
            "{name} holds {atoms} atoms in all, more than this page draws ({MAX_EMBEDDED_ATOMS}); use the command line"
        )));
    }
    let lowest = frames
        .iter()
        .filter_map(|frame| frame.energy_hartree)
        .reduce(f64::min);
    let rules = BondRules::default();
    Ok(frames
        .iter()
        .map(|frame| {
            let picture = ReportStructure::new(&frame.atoms, &rules, None);
            FrameView {
                symbols: frame
                    .atoms
                    .iter()
                    .map(|atom| normalized_symbol(&atom.symbol))
                    .collect(),
                xyz: picture.xyz,
                bonds: picture.bonds,
                comment: frame.comment.clone(),
                energy_hartree: frame.energy_hartree,
                energy_key: frame.energy_key.clone(),
                relative_kcal: frame
                    .energy_hartree
                    .zip(lowest)
                    .filter(|_| with_energies)
                    .map(|(energy, lowest)| relative_kcal(energy, lowest)),
            }
        })
        .collect())
}

#[derive(Debug, Deserialize)]
pub struct FramesRequest {
    #[serde(flatten)]
    pub file: FileRequest,
    /// 0-based frames to write; all of them when absent.
    pub frames: Option<Vec<usize>>,
}

/// `frames`: chosen frames of a file as XYZ, for the page to offer as a download.
pub fn frames_text(request: &FramesRequest) -> Result<String> {
    let (_, frames) = file_frames(&request.file)?;
    let chosen = match &request.frames {
        Some(indices) => indices
            .iter()
            .map(|&index| pick(&request.file.name, &frames, index))
            .collect::<Result<Vec<_>>>()?,
        None => frames,
    };
    xyz_text(
        &chosen
            .into_iter()
            .map(|frame| (frame, None))
            .collect::<Vec<_>>(),
    )
}

fn pick(name: &str, frames: &[Frame], index: usize) -> Result<Frame> {
    frames.get(index).cloned().ok_or_else(|| {
        SayukiError::new(format!(
            "{name} has {} frames, so there is no frame {}",
            frames.len(),
            // The page sends any number it is given, and `index + 1` would
            // overflow on the largest.
            index.saturating_add(1)
        ))
    })
}

fn frame_of(request: &FileRequest, index: usize) -> Result<Frame> {
    let (_, frames) = file_frames(request)?;
    pick(&request.name, &frames, index)
}

#[derive(Debug, Deserialize)]
pub struct RotorsRequest {
    #[serde(flatten)]
    pub file: FileRequest,
    pub frame: usize,
}

#[derive(Debug, Serialize)]
pub struct RotorView {
    /// 0-based, lower first.
    pub atoms: [usize; 2],
    /// `C2-C3`, numbered from 1 as the command line numbers atoms.
    pub label: String,
    /// The automatic search in chemical mode would turn it.
    pub suggested: bool,
    /// The generator can turn it at all: not in a ring, with atoms beyond both ends.
    pub turnable: bool,
    /// Why it is suggested or not, in words.
    pub reason: String,
}

/// `rotors`: the bonds a person may click to turn, from the automatic rotor
/// search in chemical mode, the strictest `gen torsion` offers. Its suggestions
/// are a starting point: any turnable bond may be picked.
///
/// A bond chemical mode accepts is still not suggested when one end carries
/// only hydrogens, as `rdkit-like` mode decides it: turning a methyl gives the
/// same structure three times over, and a hydroxyl hydrogen finds its place in
/// the first optimization. The page starts from the bonds that move heavy atoms.
pub fn rotors(request: &RotorsRequest) -> Result<Vec<RotorView>> {
    let frame = frame_of(&request.file, request.frame)?;
    let hydrogens_only = rotor_decisions(&frame, RotorMode::RdkitLike)?
        .into_iter()
        .filter(|decision| decision.reason == HYDROGENS_ONLY)
        .map(|decision| decision.central_bond.atoms())
        .collect::<Vec<_>>();
    Ok(rotor_decisions(&frame, RotorMode::Chemical)?
        .into_iter()
        .map(|mut decision| {
            let [left, right] = decision.central_bond.atoms();
            if decision.accepted && hydrogens_only.contains(&[left, right]) {
                decision.accepted = false;
                decision.reason = HYDROGENS_ONLY.to_string();
            }
            let turnable = !matches!(decision.reason.as_str(), "ring-bond" | "missing-endpoint");
            RotorView {
                atoms: [left, right],
                label: format!(
                    "{}{}-{}{}",
                    normalized_symbol(&frame.atoms[left].symbol),
                    left + 1,
                    normalized_symbol(&frame.atoms[right].symbol),
                    right + 1
                ),
                suggested: decision.accepted,
                turnable,
                reason: rotor_words(&decision.reason),
            }
        })
        .collect())
}

// `rdkit-like` mode's label for a bond with only hydrogens beyond one end.
const HYDROGENS_ONLY: &str = "rdkit-like-terminal-heavy-degree";

// The report labels of the automatic search (gentor.rs keeps them stable), as a
// person reads them beside a bond.
fn rotor_words(reason: &str) -> String {
    match reason {
        "accepted" => "suggested".to_string(),
        "ring-bond" => "in a ring, cannot turn".to_string(),
        "missing-endpoint" => "nothing beyond one end, cannot turn".to_string(),
        HYDROGENS_ONLY => "only hydrogens beyond one end".to_string(),
        "chemical-short-bond" => "short, likely double or partly double".to_string(),
        "chemical-direct-metal-coordination" => "a bond to a metal".to_string(),
        "chemical-metal-bound-donor" => "next to an atom bound to a metal".to_string(),
        "chemical-acyl-hetero-bond" => "an amide or ester bond".to_string(),
        "chemical-conjugated-bridge" => "between two conjugated groups".to_string(),
        "chemical-biaryl-bridge" => "between two aromatic rings".to_string(),
        "chemical-aromatic-boundary" => "from an aromatic ring to a conjugated atom".to_string(),
        other => other.to_string(),
    }
}

#[derive(Debug, Deserialize)]
pub struct TorsionsRequest {
    #[serde(flatten)]
    pub file: FileRequest,
    pub frame: usize,
    /// The bonds to turn, 0-based pairs.
    pub bonds: Vec<[usize; 2]>,
    pub count: usize,
    pub seed: u64,
    pub angle_step: f64,
    pub collision_min_distance: f64,
    pub dedup_threshold: Option<f64>,
    #[serde(default)]
    pub allow_partial: bool,
}

/// What a generator made: the frames to draw, the XYZ to download, and its report.
#[derive(Debug, Serialize)]
pub struct GeneratedAnswer {
    pub text: String,
    pub frames: Vec<FrameView>,
    pub scale: f64,
    pub report: String,
}

/// `torsions`: `gen torsion` on one frame with the clicked bonds as `--torsion`.
pub fn torsions(request: &TorsionsRequest) -> Result<GeneratedAnswer> {
    check_count(request.count)?;
    if request.bonds.is_empty() {
        return Err(SayukiError::new("pick at least one bond to turn"));
    }
    let frame = frame_of(&request.file, request.frame)?;
    check_drawable(request.count, frame.atoms.len())?;
    let torsions = request
        .bonds
        .iter()
        .map(|[left, right]| torsion_for_bond(&frame, *left, *right))
        .collect::<Result<Vec<_>>>()?;
    let input = PathBuf::from(xyz_name(&request.file.name));
    let files = MemoryFiles::new([(input.clone(), frame)]);
    let options = GentorOptions {
        input_path: input,
        output_path: PathBuf::from(OUTPUT),
        torsions,
        count: request.count,
        seed: request.seed,
        angle_step_deg: request.angle_step,
        collision_min_distance: request.collision_min_distance,
        dedup_threshold: request.dedup_threshold,
        allow_partial: request.allow_partial,
        ..GentorOptions::default()
    };
    let result = generate_gentor(&options, &files)?;
    files.answer(gentor_report_text(&result))
}

#[derive(Debug, Deserialize)]
pub struct FragmentRequest {
    #[serde(flatten)]
    pub file: FileRequest,
    pub frame: usize,
    pub copies: usize,
    /// Kept where it is, as `--fixed-fragment`; it needs one copy.
    #[serde(default)]
    pub fixed: bool,
}

#[derive(Debug, Deserialize)]
pub struct AssembleRequest {
    pub fragments: Vec<FragmentRequest>,
    pub count: usize,
    pub seed: u64,
    pub box_size: f64,
    pub min_distance: f64,
    pub min_radius: Option<f64>,
    pub max_radius: Option<f64>,
    pub dedup_threshold: Option<f64>,
    #[serde(default)]
    pub allow_partial: bool,
}

/// `assemble`: `gen assemble` on the fragments the page holds, each one frame.
pub fn assemble(request: &AssembleRequest) -> Result<GeneratedAnswer> {
    check_count(request.count)?;
    if request.fragments.is_empty() {
        return Err(SayukiError::new("add at least one fragment"));
    }
    // One name per fragment, as genmer's report and errors name fragments by
    // path: the file's own name, numbered when two fragments share it.
    let mut inputs = Vec::new();
    let mut fragments = Vec::new();
    for (index, fragment) in request.fragments.iter().enumerate() {
        let base = xyz_name(&fragment.file.name);
        let path = if request.fragments[..index]
            .iter()
            .any(|earlier| xyz_name(&earlier.file.name) == base)
        {
            PathBuf::from(format!(
                "{}-{}.xyz",
                base.trim_end_matches(".xyz"),
                index + 1
            ))
        } else {
            PathBuf::from(base)
        };
        inputs.push((path.clone(), frame_of(&fragment.file, fragment.frame)?));
        fragments.push(GenmerFragment {
            path,
            copies: fragment.copies,
        });
    }
    let assembly_atoms = inputs
        .iter()
        .zip(&request.fragments)
        .try_fold(0usize, |total, ((_, frame), fragment)| {
            fragment
                .copies
                .checked_mul(frame.atoms.len())
                .and_then(|atoms| total.checked_add(atoms))
        })
        .unwrap_or(usize::MAX);
    check_drawable(request.count, assembly_atoms)?;
    let fixed = request
        .fragments
        .iter()
        .enumerate()
        .filter(|(_, fragment)| fragment.fixed)
        .map(|(index, _)| index + 1)
        .collect::<Vec<_>>();
    let files = MemoryFiles::new(inputs);
    let options = GenmerOptions {
        fragments,
        output_path: PathBuf::from(OUTPUT),
        count: request.count,
        seed: request.seed,
        box_size: request.box_size,
        min_distance: request.min_distance,
        placement_min_radius: request.min_radius,
        placement_max_radius: request.max_radius,
        dedup_threshold: request.dedup_threshold,
        fixed_fragment: (fixed.len() == 1).then(|| fixed[0]),
        fixed_fragments: if fixed.len() > 1 { fixed } else { Vec::new() },
        allow_partial: request.allow_partial,
        ..GenmerOptions::default()
    };
    let result = generate_genmer(&options, &files)?;
    files.answer(genmer_report_text(&result))
}

/// Refuses, before any is made, `count` structures of `atoms` atoms each that the
/// page could not draw: `views` would refuse them only after the page had spent
/// its one thread making them.
fn check_drawable(count: usize, atoms: usize) -> Result<()> {
    if count.saturating_mul(atoms) > MAX_EMBEDDED_ATOMS {
        return Err(SayukiError::new(format!(
            "{count} structures of {atoms} atoms are more than this page draws ({MAX_EMBEDDED_ATOMS} atoms); lower the count or the copies, or use the command line"
        )));
    }
    Ok(())
}

fn check_count(count: usize) -> Result<()> {
    if count > MAX_GENERATED {
        return Err(SayukiError::new(format!(
            "this page makes at most {MAX_GENERATED} structures at a time, to keep it responsive; use the command line for more"
        )));
    }
    Ok(())
}

// The generators read an input by its path, and a path ending in `.log` would be
// a log to them: the page hands over the frame it already read, under an XYZ name.
fn xyz_name(name: &str) -> String {
    let stem = Path::new(name)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .unwrap_or("structure");
    format!("{stem}.xyz")
}

const OUTPUT: &str = "traj.xyz";

#[derive(Debug, Deserialize)]
pub struct DedupRequest {
    #[serde(flatten)]
    pub file: FileRequest,
    /// `fast` or `cregen`, as `isostat --mode`.
    pub mode: String,
    pub energy_threshold: Option<f64>,
    pub energy_window: Option<f64>,
    pub rmsd: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct DedupCluster {
    pub rank: usize,
    /// The representative's frame in the file, 0-based.
    pub frame: usize,
    /// Every member's frame, the representative first.
    pub members: Vec<usize>,
    pub relative_kcal: f64,
    pub population: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct DedupAnswer {
    pub input_count: usize,
    pub clusters: Vec<DedupCluster>,
    /// `cluster.xyz`, as `isostat` writes it.
    pub text: String,
    /// The table `isostat` prints.
    pub summary: String,
}

/// `dedup`: `isostat` on a file's frames, the T3 step: duplicates removed with
/// the thresholds given, everything else at `isostat`'s defaults.
pub fn dedup(request: &DedupRequest) -> Result<DedupAnswer> {
    // Outputs print Hartree, whatever unit the comments were read in.
    let (_, frames) = file_frames(&request.file)?;
    let options = IsostatOptions {
        mode: match request.mode.as_str() {
            "fast" => IsostatMode::Fast,
            "cregen" => IsostatMode::Cregen,
            other => {
                return Err(SayukiError::new(format!(
                    "unknown mode {other}; expected fast or cregen"
                )))
            }
        },
        energy_threshold_kcal: request.energy_threshold,
        energy_window_kcal: request.energy_window,
        rmsd_threshold_angstrom: request.rmsd,
        energy_unit: request.file.energy_unit,
        ..IsostatOptions::default()
    };
    let analysis = analyze_frames(frames, &options, |path| {
        Err(SayukiError::new(format!(
            "this page reads no topology reference such as {}",
            path.display()
        )))
    })?;
    let result = &analysis.result;
    let clusters = result
        .clusters
        .iter()
        .zip(&result.stats)
        .enumerate()
        .map(|(index, (cluster, stats))| DedupCluster {
            rank: index + 1,
            frame: cluster.representative.source_index - 1,
            members: cluster
                .members
                .iter()
                .map(|member| member.source_index - 1)
                .collect(),
            relative_kcal: stats.delta_e_kcal,
            population: stats.boltzmann_weight,
        })
        .collect();
    Ok(DedupAnswer {
        input_count: result.input_count,
        clusters,
        text: cluster_xyz_text(result)?,
        summary: summary_table(result),
    })
}

fn is_xyz(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("xyz"))
}

/// The generators' files, in memory: the frames the page sent, by the names the
/// options give them, and what the generators write. Nothing here is a disk, so
/// there is no path to check: inputs and outputs are names chosen above.
struct MemoryFiles {
    inputs: BTreeMap<PathBuf, Vec<Frame>>,
    written: RefCell<BTreeMap<PathBuf, Vec<Frame>>>,
}

impl MemoryFiles {
    fn new(inputs: impl IntoIterator<Item = (PathBuf, Frame)>) -> Self {
        Self {
            inputs: inputs
                .into_iter()
                .map(|(path, frame)| (path, vec![frame]))
                .collect(),
            written: RefCell::new(BTreeMap::new()),
        }
    }

    fn answer(self, report: String) -> Result<GeneratedAnswer> {
        let frames = self
            .written
            .into_inner()
            .remove(Path::new(OUTPUT))
            .unwrap_or_default();
        Ok(GeneratedAnswer {
            text: xyz_text(
                &frames
                    .iter()
                    .cloned()
                    .map(|frame| (frame, None))
                    .collect::<Vec<_>>(),
            )?,
            frames: views(OUTPUT, &frames, true)?,
            scale: COORDINATE_SCALE,
            report,
        })
    }
}

impl GeneratorFiles for MemoryFiles {
    fn check_paths(
        &self,
        _command: &str,
        _inputs: &[GeneratorPath<'_>],
        _outputs: &[GeneratorPath<'_>],
    ) -> Result<()> {
        Ok(())
    }

    fn read_frames(&self, path: &Path) -> Result<Vec<Frame>> {
        self.inputs
            .get(path)
            .cloned()
            .ok_or_else(|| SayukiError::new(format!("{} is not open here", path.display())))
    }

    fn read_text(&self, path: &Path) -> std::io::Result<String> {
        Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("{} is not open here", path.display()),
        ))
    }

    fn write_frames(&self, path: &Path, frames: &[(Frame, Option<String>)]) -> Result<()> {
        let frames = frames
            .iter()
            .map(|(frame, comment)| {
                let mut frame = frame.clone();
                if let Some(comment) = comment {
                    frame.comment = comment.clone();
                }
                frame
            })
            .collect();
        self.written.borrow_mut().insert(path.to_path_buf(), frames);
        Ok(())
    }

    fn write_text(&self, _path: &Path, _text: &str) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::call;
    use serde_json::{json, Value};

    const BUTANE: &str = "14\nbutane\nC 0.000000 0.000000 0.000000\nC 1.530000 0.000000 0.000000\nC 2.040724 1.442241 0.000000\nC 3.570724 1.442241 0.000000\nH -0.363849 0.513740 -0.889823\nH -0.363849 -1.027479 0.000000\nH -0.363849 0.513740 0.889823\nH 1.892817 -0.514469 0.889823\nH 1.892817 -0.514469 -0.889823\nH 1.677908 1.956711 0.889823\nH 1.677908 1.956711 -0.889823\nH 3.934574 0.928502 -0.889823\nH 3.934574 2.469721 0.000000\nH 3.934574 0.928502 0.889823\n";
    const WATER: &str =
        "3\nwater\nO 0.000 0.000 0.000\nH 0.960 0.000 0.000\nH -0.240 0.930 0.000\n";

    // The page sends JSON and reads JSON back, exactly as here.
    fn ask(op: &str, request: Value) -> Value {
        serde_json::from_str(&call(op, &request.to_string())).unwrap()
    }

    #[test]
    fn an_optimization_plays_with_its_energies() {
        let out = "CARTESIAN COORDINATES (ANGSTROEM)\n---------------------------------\n  O      0.000000    0.000000    0.000000\n  H      0.960000    0.000000    0.000000\n  H     -0.240000    0.930000    0.000000\n\nFINAL SINGLE POINT ENERGY      -76.30\nCARTESIAN COORDINATES (ANGSTROEM)\n---------------------------------\n  O      0.000000    0.000000    0.000000\n  H      0.958000    0.000000    0.000000\n  H     -0.239000    0.927000    0.000000\n\nFINAL SINGLE POINT ENERGY      -76.31\n";
        let answer = ask("read", json!({ "name": "water.out", "text": out }));
        let ok = &answer["ok"];
        assert_eq!(ok["kind"], "ORCA output", "{answer}");
        assert_eq!(ok["frames"].as_array().unwrap().len(), 2);
        assert_eq!(ok["frames"][0]["symbols"], json!(["O", "H", "H"]));
        assert_eq!(ok["frames"][0]["bonds"], json!([0, 1, 0, 2]));
        let rise = ok["frames"][0]["relative_kcal"].as_f64().unwrap();
        assert!((rise - 6.275).abs() < 0.001, "{rise}");
        assert_eq!(ok["frames"][1]["relative_kcal"], 0.0);
        // The second frame downloads as XYZ that isostat reads.
        let answer = ask(
            "frames",
            json!({ "name": "water.out", "text": out, "frames": [1] }),
        );
        let text = answer["ok"].as_str().unwrap();
        assert!(
            text.starts_with("3\nwater.out geometry 2/2 E=-76.3100000000\n"),
            "{text}"
        );
        let answer = ask(
            "frames",
            json!({ "name": "water.out", "text": out, "frames": [2] }),
        );
        assert_eq!(
            answer["error"],
            "water.out has 2 frames, so there is no frame 3"
        );
    }

    #[test]
    fn clicked_bonds_make_torsion_seeds() {
        let answer = ask(
            "rotors",
            json!({ "name": "butane.xyz", "text": BUTANE, "frame": 0 }),
        );
        let rotors = answer["ok"].as_array().unwrap();
        let central = rotors
            .iter()
            .find(|rotor| rotor["atoms"] == json!([1, 2]))
            .unwrap();
        assert_eq!(central["label"], "C2-C3");
        assert_eq!(central["suggested"], true);
        assert_eq!(central["turnable"], true);
        // A methyl may be turned, but is not suggested.
        let methyl = rotors
            .iter()
            .find(|rotor| rotor["atoms"] == json!([0, 1]))
            .unwrap();
        assert_eq!(methyl["suggested"], false);
        assert_eq!(methyl["turnable"], true);
        assert_eq!(methyl["reason"], "only hydrogens beyond one end");

        let request = json!({
            "name": "butane.xyz", "text": BUTANE, "frame": 0, "bonds": [[2, 1]],
            "count": 3, "seed": 1, "angle_step": 120.0, "collision_min_distance": 0.75,
            "dedup_threshold": null
        });
        let answer = ask("torsions", request.clone());
        let ok = &answer["ok"];
        assert_eq!(ok["frames"].as_array().unwrap().len(), 3, "{answer}");
        assert_eq!(
            ok["text"].as_str().unwrap().matches("\n14\n").count() + 1,
            3
        );
        assert!(
            ok["report"].as_str().unwrap().contains("1-2-3-4"),
            "{}",
            ok["report"]
        );

        let mut too_many = request.clone();
        too_many["count"] = json!(MAX_GENERATED + 1);
        assert!(ask("torsions", too_many)["error"]
            .as_str()
            .unwrap()
            .contains("at most 5000"));
        let mut none = request;
        none["bonds"] = json!([]);
        assert_eq!(
            ask("torsions", none)["error"],
            "pick at least one bond to turn"
        );
    }

    #[test]
    fn fragments_assemble_into_clusters() {
        let water = json!({ "name": "water.xyz", "text": WATER, "frame": 0, "copies": 2 });
        let answer = ask(
            "assemble",
            json!({
                "fragments": [water, { "name": "water.xyz", "text": WATER, "frame": 0, "copies": 1, "fixed": true }],
                "count": 2, "seed": 7, "box_size": 6.0, "min_distance": 1.6,
                "min_radius": null, "max_radius": null, "dedup_threshold": null
            }),
        );
        let ok = &answer["ok"];
        let frames = ok["frames"].as_array().unwrap();
        assert_eq!(frames.len(), 2, "{answer}");
        assert_eq!(frames[0]["symbols"].as_array().unwrap().len(), 9);
        // Two fragments named alike are told apart in the report.
        let report = ok["report"].as_str().unwrap();
        assert!(report.contains("water-2.xyz"), "{report}");
    }

    // The page sends whatever number is typed. Copies past what the page draws
    // are refused before anything is built; before, 2^64 - 1 copies ran the
    // assembler out of memory.
    #[test]
    fn copies_past_what_the_page_draws_are_refused_at_once() {
        let assemble = |copies: Value, count: usize| {
            ask(
                "assemble",
                json!({
                    "fragments": [{ "name": "water.xyz", "text": WATER, "frame": 0, "copies": copies }],
                    "count": count, "seed": 7, "box_size": 6.0, "min_distance": 1.6,
                    "min_radius": null, "max_radius": null, "dedup_threshold": null
                }),
            )
        };
        let error = assemble(json!(u64::MAX), 2);
        assert!(
            error["error"]
                .as_str()
                .unwrap()
                .contains("more than this page draws"),
            "{error}"
        );
        let error = assemble(json!(400_000), 5000);
        assert!(
            error["error"]
                .as_str()
                .unwrap()
                .starts_with("5000 structures of 1200000 atoms"),
            "{error}"
        );
    }

    // Issue #25: the frame label and the duplicate table read one file's energies
    // in one unit; an extended XYZ file read with none shows no relative energy.
    #[test]
    fn the_trajectory_and_dedup_read_energies_in_one_unit() {
        let text = "2\nProperties=species:S:1:pos:R:3 energy=-5.00 pbc=\"F F F\"\nH 0 0 0\nH 0 0 0.7\n2\nProperties=species:S:1:pos:R:3 energy=-4.99 pbc=\"F F F\"\nH 0 0 0\nH 0 0 1.1\n";
        let unread = ask("read", json!({ "name": "two.xyz", "text": text }));
        assert_eq!(unread["ok"]["unit_needed"], true, "{unread}");
        assert!(
            unread["ok"]["frames"][1]["relative_kcal"].is_null(),
            "{unread}"
        );

        let read = ask(
            "read",
            json!({ "name": "two.xyz", "text": text, "energy_unit": "ev" }),
        );
        assert_eq!(read["ok"]["unit_needed"], false, "{read}");
        let shown = read["ok"]["frames"][1]["relative_kcal"].as_f64().unwrap();
        let dedup = ask(
            "dedup",
            json!({
                "name": "two.xyz", "text": text, "mode": "fast", "energy_threshold": 0.001,
                "energy_window": null, "rmsd": null, "energy_unit": "ev"
            }),
        );
        let ranked = dedup["ok"]["clusters"][1]["relative_kcal"]
            .as_f64()
            .unwrap();
        assert!((shown - 0.230605).abs() < 1e-5, "{shown}");
        assert!((shown - ranked).abs() < 1e-5, "{shown} {ranked}");
    }

    #[test]
    fn dedup_removes_duplicates_as_isostat_does() {
        let frames = [
            ("-76.0", "0.960"),
            ("-75.9999999", "0.960"),
            ("-75.99", "0.990"),
        ]
        .iter()
        .map(|(energy, x)| {
            format!("3\nE={energy}\nO 0.000 0.000 0.000\nH {x} 0.000 0.000\nH -0.240 0.930 0.000\n")
        })
        .collect::<String>();
        let request = json!({
            "name": "isomers.xyz", "text": frames, "mode": "cregen",
            "energy_threshold": null, "energy_window": null, "rmsd": null, "energy_unit": null
        });
        let answer = ask("dedup", request.clone());
        let ok = &answer["ok"];
        assert_eq!(ok["input_count"], 3, "{answer}");
        let clusters = ok["clusters"].as_array().unwrap();
        assert_eq!(clusters.len(), 2, "{answer}");
        assert_eq!(clusters[0]["members"], json!([0, 1]));
        assert_eq!(clusters[1]["frame"], 2);
        assert!(ok["text"].as_str().unwrap().starts_with("3\n"));
        let mut wrong = request;
        wrong["mode"] = json!("slow");
        assert_eq!(
            ask("dedup", wrong)["error"],
            "unknown mode slow; expected fast or cregen"
        );
    }

    #[test]
    fn the_page_embeds_its_module_and_version() {
        let page = workbench_html();
        assert!(!page.contains(WASM_SLOT) && !page.contains(LOADER_SLOT));
        assert!(!page.contains(VERSION_SLOT));
        assert!(page.contains("function sayukiWasm("));
        assert!(page.contains(env!("CARGO_PKG_VERSION")));
    }
}
