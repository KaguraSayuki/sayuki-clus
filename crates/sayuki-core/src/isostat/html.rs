//! Self-contained HTML view of one isostat result.
//!
//! The page exists because the terminal cannot compare structures in 3D, and
//! results usually live on a server with no display. It is a single file that
//! needs no network, no server, and no CDN, and it can only read what is embedded
//! in it. The template sets a Content-Security-Policy that blocks every outside
//! connection, so a hostile XYZ comment cannot reach out even if it got past the
//! escaping below.
//!
//! Boundary: Rust computes, the page displays. Cluster membership, weights,
//! thresholds, plateaus, and even the rigid motion behind each overlay are
//! decided here or in the engine and embedded as data. The JavaScript may rotate
//! a view, page a table, and format numbers. It must never compare structures,
//! perceive bonds, or fit anything, because that would be a second algorithm
//! whose answers could disagree with `cluster.xyz`.
//!
//! The embedded document is the same one `--json` writes, plus a `viewer`
//! section with coordinates. Keep all numbers in that document so the page and
//! the machine-readable output stay one source of truth.

use super::export::{isostat_document, ExportPaths, Json, MemberAlignment};
use super::{centroid, frame_points, normalized_symbol, topology_signature, IsostatResult};
use super::{Cluster, SweepResult};
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub const DEFAULT_HTML_MAX_MEMBERS: usize = 24;

// Coordinates are by far the largest part of the page. This bounds a report at
// roughly 20 MB of coordinate text, the point where a browser tab stops feeling
// instant. Hitting it reduces members per cluster first, then drops structures
// from the highest-energy clusters; the page states what was left out.
const MAX_EMBEDDED_ATOMS: usize = 3_000_000;
// Milli-Angstrom integers keep the page small. That resolution is far below what
// an overlay can show; exact coordinates remain in the XYZ outputs.
const COORDINATE_SCALE: f64 = 1000.0;
const DATA_SLOT: &str = "__ISOSTAT_DATA__";
const TEMPLATE: &str = include_str!("report_template.html");

// Largest members-per-cluster allowance that fits the atom budget, found by
// bisection because the requested value is user input and can be enormous.
fn member_quota(result: &IsostatResult, requested: usize, atom_budget: usize) -> usize {
    let atoms_with = |quota: usize| {
        result
            .clusters
            .iter()
            .map(|cluster| {
                let extra = quota.min(cluster.count().saturating_sub(1));
                cluster.representative.atoms.len().saturating_mul(extra + 1)
            })
            .fold(0usize, usize::saturating_add)
    };
    let mut low = 0usize;
    let mut high = requested;
    while low < high {
        let middle = low + (high - low).div_ceil(2);
        if atoms_with(middle) <= atom_budget {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    low
}

// Pick members evenly along the RMSD order, including the farthest one. An
// overlay is most useful for spotting a cluster that is too loose, and that
// member is the one the energy order would be most likely to leave out.
fn chosen_members(alignments: &[MemberAlignment], quota: usize) -> Vec<usize> {
    let mut order = (1..alignments.len()).collect::<Vec<_>>();
    if order.len() <= quota {
        return order;
    }
    let distance = |index: usize| alignments[index].rmsd_angstrom.unwrap_or(f64::INFINITY);
    order.sort_by(|left, right| {
        distance(*left)
            .partial_cmp(&distance(*right))
            .unwrap_or(Ordering::Equal)
    });
    match quota {
        0 => Vec::new(),
        1 => vec![order[order.len() - 1]],
        _ => {
            let span = order.len() - 1;
            let mut chosen = (0..quota)
                .map(|step| order[step * span / (quota - 1)])
                .collect::<Vec<_>>();
            chosen.sort_unstable();
            chosen
        }
    }
}

fn integers_json(values: impl Iterator<Item = i64>) -> Json {
    let mut text = String::from("[");
    for (index, value) in values.enumerate() {
        if index > 0 {
            text.push(',');
        }
        let _ = write!(text, "{}", value);
    }
    text.push(']');
    Json::Raw(text)
}

fn coordinates_json(points: impl Iterator<Item = [f64; 3]>, center: [f64; 3]) -> Json {
    integers_json(points.flat_map(|point| {
        [0, 1, 2].map(|axis| ((point[axis] - center[axis]) * COORDINATE_SCALE).round() as i64)
    }))
}

// Element lists repeat across every frame of a normal ensemble, so each distinct
// sequence is stored once and structures point at it.
#[derive(Default)]
struct SymbolSets {
    known: BTreeMap<Vec<String>, usize>,
}

impl SymbolSets {
    fn index_of(&mut self, frame: &crate::xyz::Frame) -> usize {
        let symbols = frame
            .atoms
            .iter()
            .map(|atom| normalized_symbol(&atom.symbol))
            .collect::<Vec<_>>();
        let next = self.known.len();
        *self.known.entry(symbols).or_insert(next)
    }

    fn into_json(self) -> Json {
        let mut sets = self.known.into_iter().collect::<Vec<_>>();
        sets.sort_by_key(|(_, index)| *index);
        Json::Array(sets.into_iter().map(|(set, _)| set.into()).collect())
    }
}

fn cluster_viewer(
    result: &IsostatResult,
    cluster: &Cluster,
    number: usize,
    alignments: &[MemberAlignment],
    chosen: &[usize],
    symbols: &mut SymbolSets,
) -> Json {
    let representative = &cluster.representative;
    let rep_points = frame_points(representative);
    let center = centroid(&rep_points);
    // Bonds come from the same perception the topology filter uses, so the
    // picture cannot show a bond graph the engine would not recognise.
    let bonds = topology_signature(representative, result.topology_scale).bonds;
    let members = chosen
        .iter()
        .map(|&index| {
            let member = &cluster.members[index];
            let alignment = &alignments[index];
            let moved = frame_points(member)
                .into_iter()
                .map(|point| alignment.overlay_point(point));
            super::export::object(vec![
                ("frame", member.source_index.into()),
                ("symbol_set", symbols.index_of(member).into()),
                ("xyz", coordinates_json(moved, center)),
            ])
        })
        .collect::<Vec<_>>();
    super::export::object(vec![
        ("cluster", number.into()),
        ("symbol_set", symbols.index_of(representative).into()),
        (
            "bonds",
            integers_json(
                bonds
                    .iter()
                    .flat_map(|&(left, right)| [left as i64, right as i64]),
            ),
        ),
        ("xyz", coordinates_json(rep_points.iter().copied(), center)),
        ("members", Json::Array(members)),
    ])
}

fn viewer_json(
    result: &IsostatResult,
    alignments: &[Vec<MemberAlignment>],
    requested: usize,
    atom_budget: usize,
) -> Json {
    let quota = member_quota(result, requested, atom_budget);
    let mut symbols = SymbolSets::default();
    let mut clusters = Vec::new();
    let mut atoms = 0usize;
    let mut members_embedded = 0usize;
    for (index, cluster) in result.clusters.iter().enumerate() {
        let chosen = chosen_members(&alignments[index], quota);
        let cost = cluster.representative.atoms.len() * (chosen.len() + 1);
        // Clusters are in energy order, so the budget favours the populated end.
        if atoms + cost > atom_budget {
            break;
        }
        atoms += cost;
        members_embedded += chosen.len();
        clusters.push(cluster_viewer(
            result,
            cluster,
            index + 1,
            &alignments[index],
            &chosen,
            &mut symbols,
        ));
    }
    let members_total = result
        .clusters
        .iter()
        .map(|cluster| cluster.count().saturating_sub(1))
        .sum::<usize>();
    super::export::object(vec![
        ("coordinate_scale", (1.0 / COORDINATE_SCALE).into()),
        ("members_requested", requested.into()),
        ("member_quota", quota.into()),
        ("members_embedded", members_embedded.into()),
        ("members_total", members_total.into()),
        ("clusters_embedded", clusters.len().into()),
        ("atoms_embedded", atoms.into()),
        ("symbol_sets", symbols.into_json()),
        ("clusters", Json::Array(clusters)),
    ])
}

// JSON may hold any text from an XYZ comment or a path. Inside a script element
// the only dangerous sequences start with `<`, so escaping that one character
// keeps `</script>` and `<!--` from ending the block early, and the JSON parser
// turns it back into the original text.
fn embeddable_json(json: &str) -> String {
    json.replace('<', "\\u003c")
}

pub fn isostat_html(
    result: &IsostatResult,
    alignments: &[Vec<MemberAlignment>],
    sweep: Option<&SweepResult>,
    paths: ExportPaths,
    max_members: usize,
) -> String {
    let mut document = isostat_document(result, alignments, sweep, paths);
    document.push((
        "viewer",
        viewer_json(result, alignments, max_members, MAX_EMBEDDED_ATOMS),
    ));
    let data = embeddable_json(&super::export::object(document).compact());
    TEMPLATE.replacen(DATA_SLOT, &data, 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::isostat::{align_members, cluster_frames, IsostatOptions};
    use crate::xyz::read_xyz;

    fn sample_result() -> IsostatResult {
        let frames = read_xyz(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/isomers.xyz"),
            None,
        )
        .unwrap();
        cluster_frames(&frames, &IsostatOptions::default()).unwrap()
    }

    fn page_for(result: &IsostatResult) -> String {
        let alignments = align_members(result);
        isostat_html(
            result,
            &alignments,
            None,
            ExportPaths::default(),
            DEFAULT_HTML_MAX_MEMBERS,
        )
    }

    #[test]
    fn page_loads_nothing_from_outside_the_file() {
        let page = page_for(&sample_result());
        let without_namespace = page.replace("http://www.w3.org/2000/svg", "");
        assert!(!without_namespace.contains("http://"));
        assert!(!without_namespace.contains("https://"));
        assert!(!page.contains("<script src"));
        assert!(!page.contains("<link"));
        assert!(!page.contains("@import"));
        assert!(page.contains("default-src 'none'"));
    }

    #[test]
    fn page_embeds_the_data_exactly_once() {
        let page = page_for(&sample_result());
        assert!(!page.contains(DATA_SLOT));
        assert_eq!(page.matches("id=\"isostat-data\"").count(), 1);
        assert!(page.contains("\"viewer\":{"));
    }

    #[test]
    fn hostile_comments_cannot_close_the_data_block() {
        let mut result = sample_result();
        result.provenance.energy_keys = vec!["</script><script>alert(1)</script>".to_string()];
        let page = page_for(&result);
        assert!(!page.contains("</script><script>alert(1)"));
        assert!(page.contains("\\u003c/script>"));
    }

    #[test]
    fn page_builds_its_dom_without_html_strings() {
        // XYZ comments are untrusted, so every text node goes through textContent.
        assert!(!TEMPLATE.contains("innerHTML"));
        assert!(!TEMPLATE.contains("insertAdjacentHTML"));
        assert!(!TEMPLATE.contains("document.write"));
        assert!(!TEMPLATE.contains("eval("));
    }

    #[test]
    fn budget_trims_members_first_and_then_whole_clusters() {
        let result = sample_result();
        let alignments = align_members(&result);
        let atoms_per_frame = result.clusters[0].representative.atoms.len();
        let frames = |count: usize| count * atoms_per_frame;

        // Four frames fit: every representative plus the one extra member.
        assert_eq!(member_quota(&result, 24, frames(4)), 24);
        // Three frames fit: all representatives, no members.
        assert_eq!(member_quota(&result, 24, frames(3)), 0);
        let viewer = viewer_json(&result, &alignments, 24, frames(3)).compact();
        assert!(viewer.contains("\"members_embedded\":0"));
        assert!(viewer.contains("\"clusters_embedded\":3"));

        // Two frames fit: the highest-energy cluster loses its structure.
        let viewer = viewer_json(&result, &alignments, 24, frames(2)).compact();
        assert!(viewer.contains("\"clusters_embedded\":2"));
        assert!(viewer.contains("\"members_total\":1"));
    }

    #[test]
    fn quota_never_exceeds_the_request_even_when_it_is_enormous() {
        let result = sample_result();
        assert_eq!(member_quota(&result, 5, MAX_EMBEDDED_ATOMS), 5);
        let huge = usize::MAX / 2;
        assert_eq!(member_quota(&result, huge, MAX_EMBEDDED_ATOMS), huge);
    }

    #[test]
    fn chosen_members_span_the_rmsd_range_and_keep_frame_order() {
        // Index 0 is the representative and is never a candidate.
        let alignments = [0.0, 0.5, 0.1, 0.4, 0.2, 0.3]
            .map(MemberAlignment::with_rmsd)
            .to_vec();
        assert_eq!(chosen_members(&alignments, 9), vec![1, 2, 3, 4, 5]);
        assert_eq!(chosen_members(&alignments, 3), vec![1, 2, 5]);
        assert_eq!(chosen_members(&alignments, 1), vec![1]);
        assert!(chosen_members(&alignments, 0).is_empty());
    }
}
