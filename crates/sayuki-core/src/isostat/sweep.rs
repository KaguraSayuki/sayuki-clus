//! Threshold sweep: how many clusters each duplicate threshold would give.
//!
//! This module owns the grid, the per-point counts, and the summaries that say
//! where the count stops changing. It must not decide duplicates itself. Every
//! grid point goes through `leader_clusters`, the loop `cluster_frames` uses, so
//! a sweep cannot report a count that a real run with the same thresholds would
//! not produce.
//!
//! Two scope decisions keep the numbers meaningful:
//! - Energy-window and topology filters stay on because they define the
//!   ensemble. `--top` and the population filters are skipped because they cap
//!   the count from outside and would hide the plateau being looked for.
//! - The sweep prepares the ensemble once and repeats only the decision loop.
//!   Mirror degeneracy, nearest-neighbour statistics, and PCA do not influence
//!   membership, so they are not computed per point. Rotation searches are
//!   remembered per frame pair, because grid points mostly ask about the same
//!   pairs and those searches dominate a `cregen` sweep.
//!
//! A plateau here means an equal cluster count. Leader clustering can move a
//! frame between clusters without changing the count, so a plateau is evidence
//! that a threshold has stopped mattering, not proof of identical membership.

use super::export::{object, Json};
use super::{
    leader_clusters, prepare_ensemble, DuplicateThresholds, IsostatMode, IsostatOptions,
    CREGEN_RMSD_THRESHOLD_ANGSTROM,
};
use crate::xyz::Frame;
use crate::{Result, SayukiError};

// Each point repeats the whole decision loop, and RMSD points are the slow ones.
// The limit stops a mistyped list from turning a cleanup step into an hours-long
// job; 4096 is about 16 values per axis.
const MAX_SWEEP_POINTS: usize = 4096;

// Bracketing the defaults on both sides shows whether they sit on a plateau.
// The RMSD grid doubles from the CREGEN default for the same reason.
const DEFAULT_ENERGY_GRID: &[f64] = &[0.05, 0.1, 0.25, 0.5, 1.0];
const DEFAULT_GEOMETRY_GRID: &[f64] = &[0.025, 0.05, 0.1, 0.2, 0.4];
const DEFAULT_RMSD_GRID: &[f64] = &[
    CREGEN_RMSD_THRESHOLD_ANGSTROM / 2.0,
    CREGEN_RMSD_THRESHOLD_ANGSTROM,
    CREGEN_RMSD_THRESHOLD_ANGSTROM * 2.0,
    CREGEN_RMSD_THRESHOLD_ANGSTROM * 4.0,
];

/// What the user asked to sweep. Axes left as `None` use the default grid.
/// A `None` entry on the RMSD axis means the RMSD test is off at that point.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SweepRequest {
    pub enabled: Option<bool>,
    pub energy_kcal: Option<Vec<f64>>,
    pub geometry_angstrom: Option<Vec<f64>>,
    pub rmsd_angstrom: Option<Vec<Option<f64>>>,
}

impl SweepRequest {
    pub fn has_axes(&self) -> bool {
        self.energy_kcal.is_some()
            || self.geometry_angstrom.is_some()
            || self.rmsd_angstrom.is_some()
    }

    /// Parse a comma or space separated threshold list.
    pub fn parse_thresholds(raw: &str, label: &str) -> Result<Vec<f64>> {
        let values = raw
            .replace(',', " ")
            .split_whitespace()
            .map(|token| parse_threshold(token, label))
            .collect::<Result<Vec<_>>>()?;
        if values.is_empty() {
            return Err(SayukiError::new(format!(
                "{} needs at least one threshold",
                label
            )));
        }
        Ok(values)
    }

    /// Like `parse_thresholds`, with `off` for "no RMSD test at this point".
    pub fn parse_rmsd_thresholds(raw: &str, label: &str) -> Result<Vec<Option<f64>>> {
        let values = raw
            .replace(',', " ")
            .split_whitespace()
            .map(|token| {
                if token.eq_ignore_ascii_case("off") {
                    Ok(None)
                } else {
                    parse_threshold(token, label).map(Some)
                }
            })
            .collect::<Result<Vec<_>>>()?;
        if values.is_empty() {
            return Err(SayukiError::new(format!(
                "{} needs at least one threshold",
                label
            )));
        }
        Ok(values)
    }
}

fn parse_threshold(token: &str, label: &str) -> Result<f64> {
    let value = token
        .parse::<f64>()
        .map_err(|_| SayukiError::new(format!("{} got invalid threshold {}", label, token)))?;
    if !value.is_finite() || value <= 0.0 {
        return Err(SayukiError::new(format!(
            "{} thresholds must be positive, got {}",
            label, token
        )));
    }
    Ok(value)
}

/// Grid axes after defaults are filled in. The thresholds of the run itself are
/// always on the grid, so every slice passes through the current result.
#[derive(Clone, Debug, PartialEq)]
pub struct SweepGrid {
    pub energy_kcal: Vec<f64>,
    pub geometry_angstrom: Vec<f64>,
    pub rmsd_angstrom: Vec<Option<f64>>,
    pub current_energy_kcal: f64,
    pub current_geometry_angstrom: f64,
    pub current_rmsd_angstrom: Option<f64>,
}

impl SweepGrid {
    pub fn point_count(&self) -> usize {
        self.energy_kcal.len() * self.geometry_angstrom.len() * self.rmsd_angstrom.len()
    }

    fn point_index(&self, energy: usize, geometry: usize, rmsd: usize) -> usize {
        (rmsd * self.geometry_angstrom.len() + geometry) * self.energy_kcal.len() + energy
    }

    fn current_position(&self) -> (usize, usize, usize) {
        (
            position_of(&self.energy_kcal, &self.current_energy_kcal),
            position_of(&self.geometry_angstrom, &self.current_geometry_angstrom),
            position_of(&self.rmsd_angstrom, &self.current_rmsd_angstrom),
        )
    }
}

fn position_of<T: PartialEq>(values: &[T], value: &T) -> usize {
    values
        .iter()
        .position(|item| item == value)
        .expect("current thresholds are merged into the grid")
}

fn merged_axis(values: &[f64], current: f64) -> Vec<f64> {
    let mut merged = values.to_vec();
    merged.push(current);
    merged.sort_by(f64::total_cmp);
    merged.dedup();
    merged
}

// `off` sorts first: no RMSD test is the most permissive end of the axis.
fn merged_rmsd_axis(values: &[Option<f64>], current: Option<f64>) -> Vec<Option<f64>> {
    let mut merged = values.to_vec();
    merged.push(current);
    merged.sort_by(|left, right| match (left, right) {
        (None, None) => std::cmp::Ordering::Equal,
        (None, Some(_)) => std::cmp::Ordering::Less,
        (Some(_), None) => std::cmp::Ordering::Greater,
        (Some(left), Some(right)) => left.total_cmp(right),
    });
    merged.dedup();
    merged
}

// `cregen` ignores the fingerprint threshold and always tests RMSD, so a grid
// over those values would only repeat one count. Rejecting an explicit request
// says so directly instead of printing a flat axis the user has to explain.
fn build_grid(
    mode: IsostatMode,
    request: &SweepRequest,
    current_energy: f64,
    current_geometry: f64,
    current_rmsd: Option<f64>,
) -> Result<SweepGrid> {
    if mode == IsostatMode::Cregen {
        if request.geometry_angstrom.is_some() {
            return Err(SayukiError::new(
                "--sweep-geom has no effect in cregen mode, which ignores --geom-thresh",
            ));
        }
        if request
            .rmsd_angstrom
            .as_ref()
            .is_some_and(|values| values.iter().any(Option::is_none))
        {
            return Err(SayukiError::new(
                "--sweep-rmsd cannot use off in cregen mode, which always tests RMSD",
            ));
        }
    }
    let energy_kcal = merged_axis(
        request
            .energy_kcal
            .as_deref()
            .unwrap_or(DEFAULT_ENERGY_GRID),
        current_energy,
    );
    let geometry_angstrom = match mode {
        IsostatMode::Fast => merged_axis(
            request
                .geometry_angstrom
                .as_deref()
                .unwrap_or(DEFAULT_GEOMETRY_GRID),
            current_geometry,
        ),
        IsostatMode::Cregen => vec![current_geometry],
    };
    let default_rmsd = DEFAULT_RMSD_GRID
        .iter()
        .copied()
        .map(Some)
        .chain((mode == IsostatMode::Fast).then_some(None))
        .collect::<Vec<_>>();
    let rmsd_angstrom = merged_rmsd_axis(
        request.rmsd_angstrom.as_deref().unwrap_or(&default_rmsd),
        current_rmsd,
    );
    let grid = SweepGrid {
        energy_kcal,
        geometry_angstrom,
        rmsd_angstrom,
        current_energy_kcal: current_energy,
        current_geometry_angstrom: current_geometry,
        current_rmsd_angstrom: current_rmsd,
    };
    if grid.point_count() > MAX_SWEEP_POINTS {
        return Err(SayukiError::new(format!(
            "sweep grid has {} points, above the limit of {}; shorten --sweep-energy, --sweep-geom, or --sweep-rmsd",
            grid.point_count(),
            MAX_SWEEP_POINTS
        )));
    }
    Ok(grid)
}

/// Grid a dry run would sweep. A dry run has no frames, so the energy threshold
/// is the planned one, which `cluster_frames` may refine from the energy kind.
pub fn planned_sweep_grid(options: &IsostatOptions, request: &SweepRequest) -> Result<SweepGrid> {
    build_grid(
        options.mode,
        request,
        options.planned_energy_threshold(),
        options.geom_threshold,
        options.planned_rmsd_threshold(),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SweepAxis {
    Energy,
    Geometry,
    Rmsd,
}

impl SweepAxis {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Energy => "energy",
            Self::Geometry => "geometry",
            Self::Rmsd => "rmsd",
        }
    }

    fn unit(self) -> &'static str {
        match self {
            Self::Energy => "kcal/mol",
            Self::Geometry | Self::Rmsd => "Angstrom",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SweepPoint {
    pub energy_kcal: f64,
    pub geometry_angstrom: f64,
    pub rmsd_angstrom: Option<f64>,
    pub clusters: usize,
    pub largest_cluster: usize,
}

/// A run of neighbouring axis values with one cluster count. Indices refer to
/// `SweepAxisSummary::values`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SweepPlateau {
    pub first: usize,
    pub last: usize,
    pub clusters: usize,
}

/// One axis read through the run's own thresholds, plus how often it matters
/// anywhere on the grid. `changing_lines` counts grid lines along this axis,
/// with the other two axes held fixed, where the cluster count is not constant.
#[derive(Clone, Debug, PartialEq)]
pub struct SweepAxisSummary {
    pub axis: SweepAxis,
    pub values: Vec<Option<f64>>,
    pub clusters: Vec<usize>,
    pub current: usize,
    pub longest_plateau: Option<SweepPlateau>,
    pub changing_lines: usize,
    pub total_lines: usize,
}

impl SweepAxisSummary {
    /// One-line reading of what this threshold does here. Written once in Rust
    /// so the terminal, the JSON, and the HTML report cannot explain it
    /// differently.
    pub fn reading(&self) -> String {
        if self.values.len() < 2 {
            return "not swept".to_string();
        }
        if self.changing_lines == 0 {
            return "no effect anywhere on this grid".to_string();
        }
        let lines = format!("{} of {} grid lines", self.changing_lines, self.total_lines);
        let first = self.clusters[0];
        if self.clusters.iter().all(|&count| count == first) {
            format!("no effect at the current thresholds; changes the count on {lines}")
        } else {
            format!("changes the count at the current thresholds and on {lines}")
        }
    }

    fn value_label(&self, index: usize) -> String {
        axis_value_label(self.values[index])
    }

    fn plateau_label(&self) -> String {
        match self.longest_plateau {
            Some(plateau) => format!(
                "{} clusters over {} to {} {}",
                plateau.clusters,
                self.value_label(plateau.first),
                self.value_label(plateau.last),
                self.axis.unit()
            ),
            None => "none".to_string(),
        }
    }
}

fn axis_value_label(value: Option<f64>) -> String {
    value
        .map(|value| value.to_string())
        .unwrap_or_else(|| "off".to_string())
}

#[derive(Clone, Debug, PartialEq)]
pub struct SweepResult {
    pub grid: SweepGrid,
    pub points: Vec<SweepPoint>,
    pub current_clusters: usize,
    pub axes: Vec<SweepAxisSummary>,
}

/// Count clusters at every grid point. `options` is the resolved option set the
/// run itself used, so filters and atom selections match that run.
pub fn sweep_thresholds(
    frames: &[Frame],
    options: &IsostatOptions,
    request: &SweepRequest,
) -> Result<SweepResult> {
    let ensemble = prepare_ensemble(frames, options)?;
    let grid = build_grid(
        options.mode,
        request,
        ensemble.energy_threshold,
        options.geom_threshold,
        ensemble.rmsd_threshold,
    )?;
    let comparison = ensemble.comparison(options.topology_scale).remembering();

    let mut points = Vec::with_capacity(grid.point_count());
    for &rmsd in &grid.rmsd_angstrom {
        for &geometry in &grid.geometry_angstrom {
            let thresholds = DuplicateThresholds {
                geometry,
                rmsd,
                rotational: ensemble.rotational_threshold,
            };
            for &energy in &grid.energy_kcal {
                let groups =
                    leader_clusters(&ensemble, &comparison, options.mode, energy, &thresholds);
                points.push(SweepPoint {
                    energy_kcal: energy,
                    geometry_angstrom: geometry,
                    rmsd_angstrom: rmsd,
                    clusters: groups.len(),
                    largest_cluster: groups.iter().map(Vec::len).max().unwrap_or(0),
                });
            }
        }
    }

    let (energy, geometry, rmsd) = grid.current_position();
    let current_clusters = points[grid.point_index(energy, geometry, rmsd)].clusters;
    let axes = vec![
        axis_summary(&grid, &points, SweepAxis::Energy),
        axis_summary(&grid, &points, SweepAxis::Geometry),
        axis_summary(&grid, &points, SweepAxis::Rmsd),
    ];
    Ok(SweepResult {
        grid,
        points,
        current_clusters,
        axes,
    })
}

fn axis_summary(grid: &SweepGrid, points: &[SweepPoint], axis: SweepAxis) -> SweepAxisSummary {
    let (energy, geometry, rmsd) = grid.current_position();
    let (values, current) = match axis {
        SweepAxis::Energy => (
            grid.energy_kcal
                .iter()
                .copied()
                .map(Some)
                .collect::<Vec<_>>(),
            energy,
        ),
        SweepAxis::Geometry => (
            grid.geometry_angstrom
                .iter()
                .copied()
                .map(Some)
                .collect::<Vec<_>>(),
            geometry,
        ),
        SweepAxis::Rmsd => (grid.rmsd_angstrom.clone(), rmsd),
    };
    let line = |fixed: (usize, usize, usize), step: usize| match axis {
        SweepAxis::Energy => grid.point_index(step, fixed.1, fixed.2),
        SweepAxis::Geometry => grid.point_index(fixed.0, step, fixed.2),
        SweepAxis::Rmsd => grid.point_index(fixed.0, fixed.1, step),
    };
    let clusters = (0..values.len())
        .map(|step| points[line((energy, geometry, rmsd), step)].clusters)
        .collect::<Vec<_>>();

    // Enumerate every line along this axis by walking the other two.
    let others = match axis {
        SweepAxis::Energy => (1, grid.geometry_angstrom.len(), grid.rmsd_angstrom.len()),
        SweepAxis::Geometry => (grid.energy_kcal.len(), 1, grid.rmsd_angstrom.len()),
        SweepAxis::Rmsd => (grid.energy_kcal.len(), grid.geometry_angstrom.len(), 1),
    };
    let mut changing_lines = 0usize;
    let mut total_lines = 0usize;
    for first in 0..others.0 {
        for second in 0..others.1 {
            for third in 0..others.2 {
                total_lines += 1;
                let reference = points[line((first, second, third), 0)].clusters;
                if (1..values.len())
                    .any(|step| points[line((first, second, third), step)].clusters != reference)
                {
                    changing_lines += 1;
                }
            }
        }
    }

    let longest_plateau = longest_plateau(&clusters, current);
    SweepAxisSummary {
        axis,
        values,
        clusters,
        current,
        longest_plateau,
        changing_lines,
        total_lines,
    }
}

// Runs need two points to count as a plateau. Among equal lengths the run that
// holds the current threshold wins, because that is the one the user is on.
fn longest_plateau(clusters: &[usize], current: usize) -> Option<SweepPlateau> {
    let mut best: Option<SweepPlateau> = None;
    let mut first = 0usize;
    for last in 0..clusters.len() {
        if last + 1 < clusters.len() && clusters[last + 1] == clusters[first] {
            continue;
        }
        if last > first {
            let run = SweepPlateau {
                first,
                last,
                clusters: clusters[first],
            };
            let length = last - first;
            let holds_current = (first..=last).contains(&current);
            let wins = best.is_none_or(|known| {
                let known_length = known.last - known.first;
                length > known_length || (length == known_length && holds_current)
            });
            if wins {
                best = Some(run);
            }
        }
        first = last + 1;
    }
    best
}

/// Terminal view of a sweep: one slice per axis through the current thresholds.
/// The complete grid goes to `--sweep-output`.
pub fn sweep_table(sweep: &SweepResult) -> String {
    let mut lines = vec![
        String::new(),
        format!(
            "Threshold sweep: {} grid point(s), counted before --top and population filters",
            sweep.points.len()
        ),
        format!("Current thresholds: {} cluster(s)", sweep.current_clusters),
    ];
    for summary in &sweep.axes {
        let slice = summary
            .clusters
            .iter()
            .enumerate()
            .map(|(index, count)| {
                let cell = format!("{}:{}", summary.value_label(index), count);
                if index == summary.current {
                    format!("[{}]", cell)
                } else {
                    cell
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        lines.push(format!(
            "  {:<9}{} ({})",
            summary.axis.as_str(),
            slice,
            summary.axis.unit()
        ));
        lines.push(format!(
            "           plateau: {}; {}",
            summary.plateau_label(),
            summary.reading()
        ));
    }
    lines.join("\n") + "\n"
}

pub fn sweep_tsv(sweep: &SweepResult) -> String {
    let mut out = String::from(
        "energy_kcal_mol\tgeometry_angstrom\trmsd_angstrom\tclusters\tlargest_cluster\tcurrent\n",
    );
    let (energy, geometry, rmsd) = sweep.grid.current_position();
    let current = sweep.grid.point_index(energy, geometry, rmsd);
    for (index, point) in sweep.points.iter().enumerate() {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\n",
            point.energy_kcal,
            point.geometry_angstrom,
            axis_value_label(point.rmsd_angstrom),
            point.clusters,
            point.largest_cluster,
            u8::from(index == current)
        ));
    }
    out
}

pub(super) fn sweep_json(sweep: &SweepResult) -> Json {
    let grid = &sweep.grid;
    let axes = sweep
        .axes
        .iter()
        .map(|summary| {
            object(vec![
                ("axis", summary.axis.as_str().into()),
                ("unit", summary.axis.unit().into()),
                ("values", summary.values.clone().into()),
                ("clusters", summary.clusters.clone().into()),
                ("current_index", summary.current.into()),
                (
                    "longest_plateau",
                    match summary.longest_plateau {
                        Some(plateau) => object(vec![
                            ("first_index", plateau.first.into()),
                            ("last_index", plateau.last.into()),
                            ("clusters", plateau.clusters.into()),
                        ]),
                        None => Json::Null,
                    },
                ),
                ("plateau", summary.plateau_label().into()),
                ("changing_lines", summary.changing_lines.into()),
                ("total_lines", summary.total_lines.into()),
                ("reading", summary.reading().into()),
            ])
        })
        .collect::<Vec<_>>();
    // Rows are columnar because a grid can hold thousands of points, and the
    // same three axis lists already name every coordinate.
    object(vec![
        (
            "scope",
            "counted before --top and population filters".into(),
        ),
        (
            "grid",
            object(vec![
                ("energy_kcal_mol", grid.energy_kcal.clone().into()),
                ("geometry_angstrom", grid.geometry_angstrom.clone().into()),
                ("rmsd_angstrom", grid.rmsd_angstrom.clone().into()),
                (
                    "order",
                    "rmsd, geometry, energy; energy varies fastest".into(),
                ),
            ]),
        ),
        (
            "current",
            object(vec![
                ("energy_kcal_mol", grid.current_energy_kcal.into()),
                ("geometry_angstrom", grid.current_geometry_angstrom.into()),
                ("rmsd_angstrom", grid.current_rmsd_angstrom.into()),
                ("clusters", sweep.current_clusters.into()),
            ]),
        ),
        (
            "clusters",
            sweep
                .points
                .iter()
                .map(|point| point.clusters)
                .collect::<Vec<_>>()
                .into(),
        ),
        (
            "largest_cluster",
            sweep
                .points
                .iter()
                .map(|point| point.largest_cluster)
                .collect::<Vec<_>>()
                .into(),
        ),
        ("axes", Json::Array(axes)),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::isostat::cluster_frames;
    use crate::test_support::read_xyz;

    fn sample_frames() -> Vec<Frame> {
        read_xyz(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/isomers.xyz"),
            None,
        )
        .unwrap()
    }

    #[test]
    fn current_point_matches_a_real_run() {
        let frames = sample_frames();
        let options = IsostatOptions::default();
        let result = cluster_frames(&frames, &options).unwrap();
        let sweep = sweep_thresholds(&frames, &options, &SweepRequest::default()).unwrap();
        assert_eq!(sweep.current_clusters, result.clusters.len());
    }

    #[test]
    fn every_point_matches_cluster_frames_with_the_same_thresholds() {
        let frames = sample_frames();
        let options = IsostatOptions::default();
        let sweep = sweep_thresholds(&frames, &options, &SweepRequest::default()).unwrap();
        for point in &sweep.points {
            let result = cluster_frames(
                &frames,
                &IsostatOptions {
                    energy_threshold_kcal: Some(point.energy_kcal),
                    geom_threshold: point.geometry_angstrom,
                    rmsd_threshold_angstrom: point.rmsd_angstrom,
                    ..options.clone()
                },
            )
            .unwrap();
            assert_eq!(result.clusters.len(), point.clusters, "{point:?}");
        }
    }

    #[test]
    fn population_filters_do_not_cap_the_count() {
        let frames = sample_frames();
        let options = IsostatOptions {
            top: Some(1),
            boltzmann_threshold: Some(0.3),
            ..IsostatOptions::default()
        };
        let sweep = sweep_thresholds(&frames, &options, &SweepRequest::default()).unwrap();
        assert_eq!(sweep.current_clusters, 3);
    }

    #[test]
    fn current_thresholds_join_the_grid_in_order() {
        let options = IsostatOptions {
            energy_threshold_kcal: Some(0.3),
            rmsd_threshold_angstrom: Some(0.2),
            ..IsostatOptions::default()
        };
        let request = SweepRequest {
            energy_kcal: Some(vec![0.5, 0.1, 0.1]),
            rmsd_angstrom: Some(vec![Some(0.5), None]),
            ..SweepRequest::default()
        };
        let grid = planned_sweep_grid(&options, &request).unwrap();
        assert_eq!(grid.energy_kcal, vec![0.1, 0.3, 0.5]);
        assert_eq!(grid.rmsd_angstrom, vec![None, Some(0.2), Some(0.5)]);
    }

    #[test]
    fn cregen_mode_collapses_the_geometry_axis_and_rejects_meaningless_requests() {
        let options = IsostatOptions {
            mode: IsostatMode::Cregen,
            ..IsostatOptions::default()
        };
        let grid = planned_sweep_grid(&options, &SweepRequest::default()).unwrap();
        assert_eq!(grid.geometry_angstrom, vec![options.geom_threshold]);
        assert!(grid.rmsd_angstrom.iter().all(Option::is_some));

        let geometry = SweepRequest {
            geometry_angstrom: Some(vec![0.1]),
            ..SweepRequest::default()
        };
        assert!(planned_sweep_grid(&options, &geometry)
            .unwrap_err()
            .to_string()
            .contains("no effect"));
        let rmsd = SweepRequest {
            rmsd_angstrom: Some(vec![None]),
            ..SweepRequest::default()
        };
        assert!(planned_sweep_grid(&options, &rmsd).is_err());
    }

    #[test]
    fn oversized_grids_are_rejected_before_any_work() {
        let values = (1..=20).map(f64::from).collect::<Vec<_>>();
        let request = SweepRequest {
            energy_kcal: Some(values.clone()),
            geometry_angstrom: Some(values.clone()),
            rmsd_angstrom: Some(values.into_iter().map(Some).collect()),
            ..SweepRequest::default()
        };
        let error = planned_sweep_grid(&IsostatOptions::default(), &request).unwrap_err();
        assert!(error.to_string().contains("above the limit"));
    }

    #[test]
    fn plateau_prefers_length_then_the_current_threshold() {
        assert_eq!(longest_plateau(&[9, 7, 6], 0), None);
        assert_eq!(
            longest_plateau(&[9, 5, 5, 5, 2], 0),
            Some(SweepPlateau {
                first: 1,
                last: 3,
                clusters: 5
            })
        );
        assert_eq!(
            longest_plateau(&[9, 9, 4, 4], 3),
            Some(SweepPlateau {
                first: 2,
                last: 3,
                clusters: 4
            })
        );
        assert_eq!(
            longest_plateau(&[9, 9, 9], 2),
            Some(SweepPlateau {
                first: 0,
                last: 2,
                clusters: 9
            })
        );
    }

    #[test]
    fn readings_separate_local_and_grid_wide_effects() {
        let mut summary = SweepAxisSummary {
            axis: SweepAxis::Energy,
            values: vec![Some(0.1), Some(0.2)],
            clusters: vec![4, 4],
            current: 0,
            longest_plateau: None,
            changing_lines: 0,
            total_lines: 4,
        };
        assert_eq!(summary.reading(), "no effect anywhere on this grid");
        summary.changing_lines = 1;
        assert!(summary.reading().starts_with("no effect at the current"));
        summary.clusters = vec![4, 3];
        assert!(summary.reading().starts_with("changes the count"));
        summary.values.truncate(1);
        assert_eq!(summary.reading(), "not swept");
    }

    #[test]
    fn thresholds_parse_lists_and_reject_bad_values() {
        assert_eq!(
            SweepRequest::parse_thresholds("0.1, 0.2 0.3", "--sweep-energy").unwrap(),
            vec![0.1, 0.2, 0.3]
        );
        assert_eq!(
            SweepRequest::parse_rmsd_thresholds("off,0.25", "--sweep-rmsd").unwrap(),
            vec![None, Some(0.25)]
        );
        assert!(SweepRequest::parse_thresholds("0", "--sweep-energy").is_err());
        assert!(SweepRequest::parse_thresholds("nan", "--sweep-energy").is_err());
        assert!(SweepRequest::parse_thresholds(" ", "--sweep-energy").is_err());
    }

    #[test]
    fn tsv_marks_exactly_the_current_row() {
        let frames = sample_frames();
        let options = IsostatOptions::default();
        let sweep = sweep_thresholds(&frames, &options, &SweepRequest::default()).unwrap();
        let tsv = sweep_tsv(&sweep);
        let current = tsv
            .lines()
            .skip(1)
            .filter(|line| line.ends_with("\t1"))
            .collect::<Vec<_>>();
        assert_eq!(current.len(), 1);
        assert!(current[0].starts_with("0.25\t0.1\toff\t"));
        assert_eq!(tsv.lines().count(), sweep.points.len() + 1);
    }
}
