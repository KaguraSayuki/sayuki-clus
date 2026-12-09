//! Files derived from a finished isostat result.
//!
//! This module owns the machine-readable views of `IsostatResult` and
//! member-frame extraction. Writing them, and checking that requested output
//! paths do not collide, is the engine's `isostat` module; the HTML page that
//! embeds the same document is `sayuki-web`. It reports decisions
//! and never makes them: nothing here may change cluster membership, weights,
//! or thresholds. The text report and the stdout table keep their own formats
//! because shell wrappers and tests depend on them; the JSON document is the
//! stable surface for new tooling, and the HTML report embeds that same document
//! so the two cannot disagree.
//!
//! Member numbers follow `cluster.xyz`: clusters are 1-based in energy order
//! after every filter, and frames are 1-based positions in the input XYZ. The
//! representative is always the first entry of `Cluster::members`.

use super::sweep::sweep_json;
use super::{
    energy_comment_label, frame_points, mirrored_frame, provenance_report_key, report_text,
    Cluster, ClusterStats, GeometryComparison, IsostatMode, IsostatResult, Superposition,
    SweepResult, CREGEN_RMSD_THRESHOLD_ANGSTROM, HARTREE_TO_KCAL_MOL,
};
use crate::json::json_escape;
use crate::xyz::{EnergyUnit, Frame};
use crate::{Result, SayukiError};
use std::fmt::Write as _;
use std::path::Path;

// Raise this when a change would break a reader of the JSON or TSV layout.
// Adding a field is not a breaking change.
const SCHEMA_VERSION: usize = 1;
// Nesting depth down to which JSON is laid out on separate lines: the document,
// the cluster list, each cluster, and its member list. One member stays on one
// line, so the file remains readable and diffable without tripling its size.
const PRETTY_JSON_DEPTH: usize = 4;

pub const DEFAULT_EXTRACT_OUTPUT: &str = "cluster-members.xyz";

/// Minimal JSON value. It predates serde in this workspace and stays until the
/// 1.0 report replaces this export (milestone M4), because it fixes the layout
/// users diff and script against: four levels on separate lines, scalar arrays
/// on one. It keeps the escaping and number rules in one place instead of
/// formatting by hand at each field. `Raw` carries text that was already rendered as valid JSON, for
/// coordinate arrays too large to hold as one enum value per number. It is
/// public because `sayuki-web` extends the same document for the report page.
#[derive(Clone, Debug)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Integer(usize),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
    Raw(String),
}

pub fn object(entries: Vec<(&str, Json)>) -> Json {
    Json::Object(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

impl Json {
    pub fn compact(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, None);
        out
    }

    pub fn pretty(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, Some(0));
        out.push('\n');
        out
    }

    fn is_scalar(&self) -> bool {
        !matches!(self, Self::Array(_) | Self::Object(_))
    }

    fn write(&self, out: &mut String, depth: Option<usize>) {
        match self {
            Self::Null => out.push_str("null"),
            Self::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
            // Debug formatting is the shortest text that round-trips the f64.
            // It may use exponents, which JSON allows. JSON has no NaN or
            // infinity, so an undefined number becomes null rather than a
            // token every strict parser rejects.
            Self::Number(value) if value.is_finite() => {
                let _ = write!(out, "{:?}", value);
            }
            Self::Number(_) => out.push_str("null"),
            Self::Integer(value) => {
                let _ = write!(out, "{}", value);
            }
            Self::String(value) => {
                out.push('"');
                out.push_str(&json_escape(value));
                out.push('"');
            }
            Self::Raw(value) => out.push_str(value),
            Self::Array(items) => {
                let inline = items.iter().all(Self::is_scalar);
                write_container(
                    out,
                    depth,
                    inline,
                    items.len(),
                    ('[', ']'),
                    |out, index, next| {
                        items[index].write(out, next);
                    },
                );
            }
            Self::Object(entries) => {
                write_container(
                    out,
                    depth,
                    false,
                    entries.len(),
                    ('{', '}'),
                    |out, index, next| {
                        let (key, value) = &entries[index];
                        out.push('"');
                        out.push_str(&json_escape(key));
                        out.push_str(if next.is_some() { "\": " } else { "\":" });
                        value.write(out, next);
                    },
                );
            }
        }
    }
}

fn write_container(
    out: &mut String,
    depth: Option<usize>,
    inline: bool,
    count: usize,
    (open, close): (char, char),
    mut write_item: impl FnMut(&mut String, usize, Option<usize>),
) {
    out.push(open);
    let spread = depth.filter(|level| !inline && count > 0 && *level < PRETTY_JSON_DEPTH);
    for index in 0..count {
        if index > 0 {
            out.push(',');
        }
        if let Some(level) = spread {
            out.push('\n');
            out.push_str(&"  ".repeat(level + 1));
        }
        write_item(out, index, spread.map(|level| level + 1));
    }
    if let Some(level) = spread {
        out.push('\n');
        out.push_str(&"  ".repeat(level));
    }
    out.push(close);
}

impl From<f64> for Json {
    fn from(value: f64) -> Self {
        Self::Number(value)
    }
}

impl From<usize> for Json {
    fn from(value: usize) -> Self {
        Self::Integer(value)
    }
}

impl From<bool> for Json {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<&str> for Json {
    fn from(value: &str) -> Self {
        Self::String(value.to_string())
    }
}

impl From<String> for Json {
    fn from(value: String) -> Self {
        Self::String(value)
    }
}

impl<T: Into<Json>> From<Option<T>> for Json {
    fn from(value: Option<T>) -> Self {
        value.map(Into::into).unwrap_or(Self::Null)
    }
}

impl<T: Into<Json>> From<Vec<T>> for Json {
    fn from(values: Vec<T>) -> Self {
        Self::Array(values.into_iter().map(Into::into).collect())
    }
}

fn path_json(path: Option<&Path>) -> Json {
    path.map(|path| path.display().to_string()).into()
}

// Atom lists are stored 0-based and shown 1-based everywhere users read them.
fn one_based(atoms: Option<&[usize]>) -> Json {
    atoms
        .map(|atoms| atoms.iter().map(|atom| atom + 1).collect::<Vec<_>>())
        .into()
}

/// How one member sits relative to its representative. Distances use the same
/// comparison the run used, so they answer "how far was this duplicate", and
/// `rmsd_angstrom` is `None` only when the atoms do not correspond.
///
/// `cregen` also accepts the mirror image of the representative. Such a member
/// has `mirror_match` set: its overlay needs a reflection, which is fine for a
/// picture but must never be written as coordinates, because that would silently
/// change the chirality of a frame. See `overlay_point` and `extraction_point`.
#[derive(Clone, Copy, Debug)]
pub struct MemberAlignment {
    pub rmsd_angstrom: Option<f64>,
    pub mirror_match: bool,
    proper: Option<Superposition>,
    mirrored: Option<Superposition>,
}

impl MemberAlignment {
    const UNMOVED: Self = Self {
        rmsd_angstrom: Some(0.0),
        mirror_match: false,
        proper: None,
        mirrored: None,
    };

    /// An alignment that moves nothing and records `rmsd`. Tests use it, here
    /// and in `sayuki-web`, to build member lists without clustering.
    #[doc(hidden)]
    pub fn with_rmsd(rmsd: f64) -> Self {
        Self {
            rmsd_angstrom: Some(rmsd),
            ..Self::UNMOVED
        }
    }

    /// Coordinates for an output file: a proper rigid motion only.
    pub(super) fn extraction_point(&self, point: [f64; 3]) -> [f64; 3] {
        self.proper.map_or(point, |fit| fit.apply(point))
    }

    /// Coordinates for the overlay picture, reflected for a mirror match.
    pub fn overlay_point(&self, point: [f64; 3]) -> [f64; 3] {
        match self.mirrored {
            Some(fit) if self.mirror_match => fit.apply([-point[0], point[1], point[2]]),
            _ => self.extraction_point(point),
        }
    }
}

/// Align every member of every cluster onto its representative. The outer list
/// is parallel to `IsostatResult::clusters` and each inner list to
/// `Cluster::members`; the exporters below index them that way. This re-runs the
/// rotation search to full depth, so it is only called when an output needs it.
/// It reads the result and influences no decision.
pub fn align_members(result: &IsostatResult) -> Vec<Vec<MemberAlignment>> {
    let Some(first) = result.clusters.first() else {
        return Vec::new();
    };
    let comparison = GeometryComparison::new(
        &first.representative,
        result.subrmsd_atoms.as_deref(),
        result.topology_scale,
        result.allow_reflection,
    );
    let mirror_limit = (result.allow_reflection && result.mode == IsostatMode::Cregen).then(|| {
        result
            .rmsd_threshold_angstrom
            .unwrap_or(CREGEN_RMSD_THRESHOLD_ANGSTROM)
    });
    result
        .clusters
        .iter()
        .map(|cluster| {
            cluster
                .members
                .iter()
                .enumerate()
                .map(|(index, member)| {
                    if index == 0 {
                        return MemberAlignment::UNMOVED;
                    }
                    align_member(&comparison, mirror_limit, &cluster.representative, member)
                })
                .collect()
        })
        .collect()
}

// Mirror images are only tried when the proper fit missed the limit, the same
// short-circuit as `rmsd_or_mirror`, so the reported match is the one the run
// would have taken.
fn align_member(
    comparison: &GeometryComparison,
    mirror_limit: Option<f64>,
    representative: &Frame,
    member: &Frame,
) -> MemberAlignment {
    let proper = comparison.superposition(representative, member, 0.0);
    let Some(fit) = proper else {
        return MemberAlignment {
            rmsd_angstrom: None,
            mirror_match: false,
            proper: None,
            mirrored: None,
        };
    };
    let mirrored = mirror_limit
        .filter(|limit| fit.rmsd >= *limit)
        .and_then(|_| comparison.superposition(representative, &mirrored_frame(member), 0.0))
        .filter(|mirror| mirror.rmsd < fit.rmsd);
    MemberAlignment {
        rmsd_angstrom: Some(mirrored.map_or(fit.rmsd, |mirror| mirror.rmsd)),
        mirror_match: mirrored.is_some(),
        proper,
        mirrored,
    }
}

fn member_delta_e(cluster: &Cluster, stats: &ClusterStats, member: &Frame) -> f64 {
    let gap = member.energy_hartree.unwrap() - cluster.representative.energy_hartree.unwrap();
    stats.delta_e_kcal + gap * HARTREE_TO_KCAL_MOL
}

fn members_json(cluster: &Cluster, stats: &ClusterStats, alignments: &[MemberAlignment]) -> Json {
    let members = cluster
        .members
        .iter()
        .zip(alignments)
        .enumerate()
        .map(|(index, (member, alignment))| {
            object(vec![
                ("frame", member.source_index.into()),
                ("representative", (index == 0).into()),
                ("energy_hartree", member.energy_hartree.into()),
                ("energy_key", member.energy_key.clone().into()),
                (
                    "delta_e_kcal_mol",
                    member_delta_e(cluster, stats, member).into(),
                ),
                (
                    "rmsd_to_representative_angstrom",
                    alignment.rmsd_angstrom.into(),
                ),
                ("mirror_match", alignment.mirror_match.into()),
            ])
        })
        .collect::<Vec<_>>();
    Json::Array(members)
}

fn cluster_json(
    result: &IsostatResult,
    index: usize,
    cluster: &Cluster,
    alignments: &[MemberAlignment],
) -> Json {
    let stats = &result.stats[index];
    let representative = &cluster.representative;
    let mut entries = vec![
        ("cluster", (index + 1).into()),
        ("representative_frame", representative.source_index.into()),
        ("energy_hartree", representative.energy_hartree.into()),
        ("energy_key", representative.energy_key.clone().into()),
        ("delta_e_kcal_mol", stats.delta_e_kcal.into()),
        ("count", cluster.count().into()),
        ("boltzmann_weight", stats.boltzmann_weight.into()),
        ("mirror_degeneracy", stats.mirror_degeneracy.into()),
        ("dgmin_angstrom", stats.struct_min_angstrom.into()),
        ("rmsdmin_angstrom", stats.rmsd_min_angstrom.into()),
        ("drmin_relative", stats.rot_min_relative.into()),
    ];
    if let Some(pca) = &result.pca {
        entries.push(("pca", pca.coordinates[index].values.clone().into()));
    }
    if let Some(analysis) = &result.dihedral_pca {
        let coordinate = &analysis.coordinates[index];
        entries.push(("dihedral_angles_deg", coordinate.angles_deg.clone().into()));
        entries.push(("dihedral_pca", coordinate.values.clone().into()));
        entries.push(("dihedral_kmeans_cluster", coordinate.kmeans_cluster.into()));
    }
    entries.push(("members", members_json(cluster, stats, alignments)));
    object(entries)
}

fn provenance_json(result: &IsostatResult) -> Json {
    let provenance = &result.provenance;
    let metadata = provenance
        .thermo_metadata
        .iter()
        .map(|summary| {
            (
                provenance_report_key(&summary.key).to_string(),
                summary.values.clone().into(),
            )
        })
        .collect::<Vec<_>>();
    object(vec![
        ("energy_keys", provenance.energy_keys.clone().into()),
        (
            "observed_energy_keys",
            provenance.observed_energy_keys.clone().into(),
        ),
        // `assumed_energy_unit` is what unlabeled energies were read as, matching
        // `--report`. `input_energy_unit` is what the user asked for, and stays
        // null without `--energy-unit`, so readers can tell a choice from the
        // Hartree default.
        (
            "assumed_energy_unit",
            result
                .input_energy_unit
                .unwrap_or(EnergyUnit::Hartree)
                .as_str()
                .into(),
        ),
        (
            "input_energy_unit",
            result.input_energy_unit.map(EnergyUnit::as_str).into(),
        ),
        ("metadata", Json::Object(metadata)),
        (
            "imag_freqs_max",
            provenance.max_imaginary_frequencies.into(),
        ),
        (
            "imag_freqs_positive_frames",
            provenance.imaginary_frequency_frame_count.into(),
        ),
    ])
}

fn analysis_json(result: &IsostatResult) -> Vec<(&'static str, Json)> {
    let mut entries = Vec::new();
    if let Some(pca) = &result.pca {
        entries.push((
            "pca",
            object(vec![
                ("feature", "sorted_distance_fingerprint".into()),
                ("components", pca.component_count.into()),
                ("feature_count", pca.feature_count.into()),
                ("atom_count", pca.atom_count.into()),
                ("excluded_atoms", one_based(pca.excluded_atoms.as_deref())),
                ("explained_variance", pca.explained_variance.clone().into()),
            ]),
        ));
    }
    if let Some(analysis) = &result.dihedral_pca {
        entries.push((
            "dihedral_pca",
            object(vec![
                ("feature", "dihedral_sin_cos".into()),
                (
                    "dihedrals",
                    analysis
                        .dihedrals
                        .iter()
                        .map(|spec| spec.one_based_label())
                        .collect::<Vec<_>>()
                        .into(),
                ),
                ("components", analysis.component_count.into()),
                ("feature_count", analysis.feature_count.into()),
                (
                    "explained_variance",
                    analysis.explained_variance.clone().into(),
                ),
                ("kmeans_clusters", analysis.kmeans_k.into()),
                ("kmeans_iterations", analysis.kmeans_iterations.into()),
            ]),
        ));
    }
    entries
}

/// Paths named in the document, as the user gave them.
#[derive(Clone, Copy, Debug, Default)]
pub struct ExportPaths<'a> {
    pub input: Option<&'a Path>,
    pub output: Option<&'a Path>,
}

// Field names carry their units and match the keys of `--report` where both
// exist, so the two outputs can be read side by side.
pub fn isostat_document(
    result: &IsostatResult,
    alignments: &[Vec<MemberAlignment>],
    sweep: Option<&SweepResult>,
    paths: ExportPaths,
) -> Vec<(&'static str, Json)> {
    let clusters = result
        .clusters
        .iter()
        .enumerate()
        .map(|(index, cluster)| cluster_json(result, index, cluster, &alignments[index]))
        .collect::<Vec<_>>();
    let mut entries = vec![
        ("schema_version", SCHEMA_VERSION.into()),
        (
            "generator",
            concat!("sayukiclus ", env!("CARGO_PKG_VERSION")).into(),
        ),
        ("mode", result.mode.as_str().into()),
        ("input", path_json(paths.input)),
        ("output", path_json(paths.output)),
        (
            "counts",
            object(vec![
                ("input_frames", result.input_count.into()),
                ("retained_frames", result.selected_count.into()),
                (
                    "energy_window_filtered_frames",
                    result.energy_window_filtered_count.into(),
                ),
                (
                    "topology_filtered_frames",
                    result.topology_filtered_count.into(),
                ),
                (
                    "population_filtered_clusters",
                    result.population_filtered_count.into(),
                ),
                ("clusters", result.clusters.len().into()),
            ]),
        ),
        (
            "thresholds",
            object(vec![
                ("geometry_angstrom", result.geom_threshold.into()),
                ("energy_kcal_mol", result.energy_threshold_kcal.into()),
                ("temperature_k", result.temperature.into()),
                ("energy_window_kcal_mol", result.energy_window_kcal.into()),
                ("rmsd_angstrom", result.rmsd_threshold_angstrom.into()),
                ("rotational_relative", result.rotational_threshold.into()),
                ("boltzmann_weight", result.boltzmann_threshold.into()),
                ("cumulative_population", result.cumulative_population.into()),
                ("retained_population", result.retained_population.into()),
                ("mirror_degeneracy", result.mirror_degeneracy.into()),
                ("subrmsd_atoms", one_based(result.subrmsd_atoms.as_deref())),
                ("topology_mode", result.topology_mode.as_str().into()),
                ("topology_scale", result.topology_scale.into()),
                (
                    "topology_reference",
                    result.topology_reference_label.clone().into(),
                ),
            ]),
        ),
        ("provenance", provenance_json(result)),
    ];
    entries.extend(analysis_json(result));
    entries.push(("clusters", Json::Array(clusters)));
    if let Some(sweep) = sweep {
        entries.push(("sweep", sweep_json(sweep)));
    }
    entries
}

pub fn isostat_json(
    result: &IsostatResult,
    alignments: &[Vec<MemberAlignment>],
    sweep: Option<&SweepResult>,
    paths: ExportPaths,
) -> String {
    object(isostat_document(result, alignments, sweep, paths)).pretty()
}

/// One row per member frame. Run-wide facts come first as `#` lines, taken from
/// the `--report` header so the two cannot drift. Readers that want a bare table
/// skip them with `comment="#"` in pandas or `grep -v '^#'`.
pub fn isostat_tsv(
    result: &IsostatResult,
    alignments: &[Vec<MemberAlignment>],
    paths: ExportPaths,
) -> String {
    let mut out = format!("# schema_version: {}\n", SCHEMA_VERSION);
    let header = report_text(result, paths.input, paths.output);
    for line in header
        .lines()
        .skip(1)
        .take_while(|line| *line != "[clusters]")
        .filter(|line| !line.is_empty())
    {
        let _ = writeln!(out, "# {}", line);
    }
    out.push_str(concat!(
        "cluster\trole\tframe\tenergy_hartree\tenergy_key\tdelta_e_kcal_mol\t",
        "rmsd_to_representative_angstrom\tmirror_match\tcluster_count\t",
        "boltzmann_weight\tmirror_degeneracy\n"
    ));
    for (index, cluster) in result.clusters.iter().enumerate() {
        let stats = &result.stats[index];
        for (position, (member, alignment)) in
            cluster.members.iter().zip(&alignments[index]).enumerate()
        {
            let _ = writeln!(
                out,
                "{}\t{}\t{}\t{:.12}\t{}\t{:.6}\t{}\t{}\t{}\t{}\t{}",
                index + 1,
                member_role(position),
                member.source_index,
                member.energy_hartree.unwrap(),
                member.energy_key.as_deref().unwrap_or(""),
                member_delta_e(cluster, stats, member),
                alignment
                    .rmsd_angstrom
                    .map(|value| format!("{:.6}", value))
                    .unwrap_or_default(),
                u8::from(alignment.mirror_match),
                cluster.count(),
                stats
                    .boltzmann_weight
                    .map(|weight| format!("{:.8}", weight))
                    .unwrap_or_default(),
                stats.mirror_degeneracy
            );
        }
    }
    out
}

fn member_role(position: usize) -> &'static str {
    if position == 0 {
        "representative"
    } else {
        "member"
    }
}

/// Reject cluster numbers the run did not keep. Runs before any file is written,
/// so a typo cannot leave a fresh `cluster.xyz` next to a failed extraction.
pub fn validate_extraction(clusters: &[usize], result: &IsostatResult) -> Result<()> {
    if let Some(missing) = clusters
        .iter()
        .find(|cluster| **cluster == 0 || **cluster > result.clusters.len())
    {
        return Err(SayukiError::new(format!(
            "--extract-clusters asks for cluster {}, but this run kept {} cluster(s)",
            missing,
            result.clusters.len()
        )));
    }
    Ok(())
}

/// Representative and members of each selected cluster, ready for `write_xyz`.
///
/// With `align` every member is moved onto its representative by a proper rigid
/// motion, so a viewer shows real differences instead of arbitrary orientations.
/// Atom order, symbols, and extra columns never change, and the representative
/// keeps its own coordinates. Comments use the `cluster.xyz` vocabulary and keep
/// the energy label, so these frames can go back through `isostat`.
pub fn extraction_frames(
    result: &IsostatResult,
    alignments: &[Vec<MemberAlignment>],
    clusters: &[usize],
    align: bool,
) -> Result<Vec<(Frame, Option<String>)>> {
    validate_extraction(clusters, result)?;
    let mut frames = Vec::new();
    for &number in clusters {
        let index = number - 1;
        let cluster = &result.clusters[index];
        let stats = &result.stats[index];
        for (position, (member, alignment)) in
            cluster.members.iter().zip(&alignments[index]).enumerate()
        {
            let mut frame = member.clone();
            if align {
                let points = frame_points(member);
                for (atom, point) in frame.atoms.iter_mut().zip(points) {
                    let [x, y, z] = alignment.extraction_point(point);
                    atom.x = x;
                    atom.y = y;
                    atom.z = z;
                }
            }
            let comment = member_comment(
                member,
                number,
                position,
                member_delta_e(cluster, stats, member),
                alignment,
                align,
            );
            frames.push((frame, Some(comment)));
        }
    }
    Ok(frames)
}

fn member_comment(
    member: &Frame,
    cluster: usize,
    position: usize,
    delta_e: f64,
    alignment: &MemberAlignment,
    aligned: bool,
) -> String {
    let mut pieces = vec![
        format!(
            "{} = {:.12} a.u.",
            energy_comment_label(member),
            member.energy_hartree.unwrap()
        ),
        format!("DE = {:.6} kcal/mol", delta_e),
        format!("cluster = {}", cluster),
        format!("role = {}", member_role(position)),
    ];
    pieces.extend(crate::isostat::provenance_pieces(member));
    pieces.extend(crate::isostat::basis_pieces(member));
    if let Some(rmsd) = alignment.rmsd_angstrom {
        pieces.push(format!("RMSD_rep = {:.6} Angstrom", rmsd));
    }
    if alignment.mirror_match {
        pieces.push("mirror_match = true".to_string());
    }
    pieces.push(format!("aligned = {}", aligned));
    if !member.comment.is_empty() {
        pieces.push(format!(
            "original_comment = '{}'",
            member.comment.replace('\'', "\\'")
        ));
    }
    pieces.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::isostat::{cluster_frames, IsostatOptions};
    use crate::test_support::read_xyz;
    use crate::xyz::Atom;

    fn sample_result() -> IsostatResult {
        let frames = read_xyz(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/isomers.xyz"),
            None,
        )
        .unwrap();
        cluster_frames(&frames, &IsostatOptions::default()).unwrap()
    }

    fn chiral_frame(source_index: usize, energy: f64, mirror: bool) -> Frame {
        let sign = if mirror { -1.0 } else { 1.0 };
        let atoms = [
            ("C", 0.0, 0.0, 0.0),
            ("H", 0.63, 0.63, 0.63),
            ("F", -0.8, -0.8, 0.8),
            ("Cl", -1.0, 1.0, -1.0),
            ("Br", 1.1, -1.1, -1.1),
        ]
        .into_iter()
        .map(|(symbol, x, y, z)| Atom {
            symbol: symbol.to_string(),
            x: sign * x,
            y,
            z,
            extra: Vec::new(),
        })
        .collect();
        Frame {
            atoms,
            comment: format!("E={}", energy),
            source_index,
            energy_hartree: Some(energy),
            energy_key: Some("E".to_string()),
            charge: None,
            multiplicity: None,
            metadata: Default::default(),
        }
    }

    #[test]
    fn json_escapes_strings_and_turns_non_finite_numbers_into_null() {
        let value = object(vec![
            ("text", "a\"b\\c\nd".into()),
            ("bad", f64::NAN.into()),
            ("tiny", 1e-7.into()),
            ("whole", 2.0.into()),
            ("missing", Option::<f64>::None.into()),
        ]);
        assert_eq!(
            value.compact(),
            r#"{"text":"a\"b\\c\nd","bad":null,"tiny":1e-7,"whole":2.0,"missing":null}"#
        );
    }

    #[test]
    fn pretty_json_keeps_scalar_arrays_on_one_line() {
        let value = object(vec![("list", vec![1usize, 2].into())]);
        assert_eq!(value.pretty(), "{\n  \"list\": [1,2]\n}\n");
    }

    #[test]
    fn document_lists_members_with_the_representative_first() {
        let result = sample_result();
        let alignments = align_members(&result);
        let text = isostat_json(&result, &alignments, None, ExportPaths::default());
        assert!(text.contains("\"schema_version\": 1"));
        assert!(text.contains("\"clusters\": 3"));
        let first_member = text.find("\"frame\":1,\"representative\":true").unwrap();
        let second_member = text.find("\"frame\":2,\"representative\":false").unwrap();
        assert!(first_member < second_member);
        assert!(!text.contains("\"sweep\""));
    }

    #[test]
    fn tsv_writes_one_row_per_member_after_the_run_header() {
        let result = sample_result();
        let alignments = align_members(&result);
        let tsv = isostat_tsv(&result, &alignments, ExportPaths::default());
        assert!(tsv.contains("# mode: fast\n"));
        assert!(tsv.contains("# geometry_angstrom: 0.100000\n"));
        let rows = tsv.lines().filter(|line| !line.starts_with('#'));
        let rows = rows.collect::<Vec<_>>();
        assert_eq!(rows.len(), 5);
        assert!(rows[0].starts_with("cluster\trole\tframe\t"));
        assert!(rows[1].starts_with("1\trepresentative\t1\t"));
        assert!(rows[2].starts_with("1\tmember\t2\t"));
        let columns = rows[0].split('\t').count();
        assert!(rows.iter().all(|row| row.split('\t').count() == columns));
    }

    #[test]
    fn extraction_moves_members_onto_the_representative_without_touching_it() {
        let reference = chiral_frame(1, -1.0, false);
        let mut rotated = reference.clone();
        rotated.source_index = 2;
        rotated.energy_hartree = Some(-0.99999);
        for atom in &mut rotated.atoms {
            let (x, y) = (atom.x, atom.y);
            atom.x = -y + 3.0;
            atom.y = x - 2.0;
        }
        let result = cluster_frames(
            &[reference.clone(), rotated],
            &IsostatOptions {
                energy_threshold_kcal: Some(10.0),
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        let alignments = align_members(&result);

        let aligned = extraction_frames(&result, &alignments, &[1], true).unwrap();
        assert_eq!(aligned.len(), 2);
        assert_eq!(aligned[0].0.atoms, reference.atoms);
        for (moved, target) in aligned[1].0.atoms.iter().zip(&reference.atoms) {
            assert!((moved.x - target.x).abs() < 1e-6);
            assert!((moved.y - target.y).abs() < 1e-6);
            assert!((moved.z - target.z).abs() < 1e-6);
        }
        let comment = aligned[1].1.as_deref().unwrap();
        assert!(comment.contains("role = member"));
        assert!(comment.contains("source_frame = 2"));
        assert!(comment.contains("aligned = true"));

        let raw = extraction_frames(&result, &alignments, &[1], false).unwrap();
        assert_eq!(raw[1].0.atoms, result.clusters[0].members[1].atoms);
    }

    #[test]
    fn mirror_matches_never_flip_written_coordinates() {
        let left = chiral_frame(1, -1.0, false);
        let right = chiral_frame(2, -0.99999, true);
        let result = cluster_frames(
            &[left, right.clone()],
            &IsostatOptions {
                mode: IsostatMode::Cregen,
                energy_threshold_kcal: Some(10.0),
                ..IsostatOptions::default()
            },
        )
        .unwrap();
        assert_eq!(result.clusters.len(), 1);
        let alignments = align_members(&result);
        let member = alignments[0][1];
        assert!(member.mirror_match);
        assert!(member.rmsd_angstrom.unwrap() < 1e-6);

        // The picture overlays exactly. The file stays the same enantiomer, so
        // its best proper fit is still far from the representative.
        let reference = frame_points(&result.clusters[0].representative);
        let points = frame_points(&right);
        for (point, target) in points.iter().zip(&reference) {
            let drawn = member.overlay_point(*point);
            assert!((drawn[0] - target[0]).abs() < 1e-6);
        }
        let written = extraction_frames(&result, &alignments, &[1], true).unwrap();
        assert!(written[1].1.as_deref().unwrap().contains("mirror_match"));
        let frame = &written[1].0;
        let deviation = frame
            .atoms
            .iter()
            .zip(&reference)
            .map(|(atom, target)| (atom.x - target[0]).abs() + (atom.y - target[1]).abs())
            .fold(0.0, f64::max);
        assert!(deviation > 0.1);
    }

    #[test]
    fn extraction_rejects_clusters_the_run_did_not_keep() {
        let result = sample_result();
        let error = validate_extraction(&[4], &result).unwrap_err();
        assert!(error.to_string().contains("kept 3 cluster"));
        assert!(validate_extraction(&[1, 3], &result).is_ok());
    }
}
