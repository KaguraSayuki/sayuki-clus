//! Permutation-invariant RMSD for conformer comparison.
//!
//! This module owns one question: how close are two structures once rigid
//! motion and the exchange of chemically equivalent atoms are both removed? It
//! must not know about energies, thresholds, or clustering policy; `isostat.rs`
//! decides what a distance means.
//!
//! Plain best-fit RMSD compares atom `i` with atom `i`, so rotating a methyl
//! group by 120 degrees looks like a large structural change even though only
//! hydrogen labels moved. Clustering on that number leaves one conformer in
//! many clusters, and every copy then adds its own Boltzmann weight.
//!
//! The approach follows the iRMSD idea (Pracht, J. Chem. Inf. Model. 2025):
//! rank atoms by their position in the bonding graph, then alternate between a
//! best-fit rotation and a per-class optimal assignment. Enumerating graph
//! automorphisms is not an option here because molecular clusters such as
//! (H2O)n have n! * 2^n of them.
//!
//! Two approximations are deliberate and lighter than full graph isomorphism:
//! - Atom classes come from one-dimensional Weisfeiler-Lehman colour refinement.
//!   It can only over-merge atoms in unusual regular graphs, and stereo-related
//!   atoms share a class. Both cases allow extra assignments, which the geometry
//!   then has to justify.
//! - The rotation search is a local refinement from a finite starting set, so
//!   the result is an upper bound on the true minimum. Starting rotations come
//!   from anchor atoms rather than principal axes, because principal axes are
//!   arbitrary for symmetric and spherical tops.

use super::{centered_coordinates, centroid, horn_key_matrix, largest_symmetric_eigenpair_4};
use std::collections::BTreeSet;

// Anchor triples whose distances differ by more than this cannot describe the
// same structure within any RMSD threshold a user would choose. The value only
// prunes the search, so it is generous.
const ANCHOR_DISTANCE_TOLERANCE: f64 = 1.5;
// Upper bound on anchor-derived starting rotations. Candidates are tried best
// first, and rigid molecules rarely produce more than a handful. The cap keeps
// large identical-fragment clusters from growing cubically in class size.
const MAX_ANCHOR_CANDIDATES: usize = 64;
const MAX_ASSIGNMENT_ROUNDS: usize = 8;
// Work one search may do, in the units of `AtomClasses::round_cost`, roughly the
// arithmetic of one rotation-assignment round. This is the worst-case guard: the
// optimal assignment costs the cube of a class's size, so a cluster of identical
// fragments, such as (H2O)33 with 66 equivalent hydrogens, would otherwise spend
// a quarter of a second on every pair; with the limit it spends about 20 ms. The
// refinement from the ordered fit always runs to the end, and the anchors stop
// when the work is spent, with the best fit found so far, which is still an
// upper bound: a duplicate can be missed, never invented. Organic molecules have
// small classes and never reach the limit: an alkane of 98 atoms needs under a
// tenth of it for all 64 anchors. In a test of fifty (H2O)33 clusters, each
// written four times relabelled and rotated, half the limit still merged every
// copy and a quarter of it missed some.
const SEARCH_WORK_LIMIT: usize = 8_000_000;
// Square Angstrom. Below this an anchor triangle is too close to a line to fix
// a rotation.
const MIN_ANCHOR_TRIANGLE_AREA: f64 = 0.25;

type Rotation = [[f64; 3]; 3];

/// Partition of atoms into chemically equivalent classes. Indices refer to the
/// coordinate slices passed to `permutation_rmsd`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct AtomClasses {
    class_of: Vec<usize>,
    members: Vec<Vec<usize>>,
    round_cost: usize,
}

impl AtomClasses {
    /// Refine colours on the bonding graph until the partition stops changing.
    /// Colours start from element and degree, so a carbon is never exchanged
    /// with a nitrogen and a methyl carbon never with a ring carbon. Identical
    /// disconnected fragments share colours, which is what allows the copies in
    /// a molecular cluster to exchange places.
    pub(super) fn from_bond_graph(symbols: &[String], bonds: &[(usize, usize)]) -> Self {
        let atom_count = symbols.len();
        let mut neighbors = vec![Vec::new(); atom_count];
        for &(left, right) in bonds {
            neighbors[left].push(right);
            neighbors[right].push(left);
        }

        let initial = (0..atom_count)
            .map(|atom| (symbols[atom].clone(), neighbors[atom].len()))
            .collect::<Vec<_>>();
        let mut colours = rank_labels(&initial);
        let mut class_count = count_distinct(&colours);

        // Refinement only ever splits classes, so a round that keeps the class
        // count has reached the fixed point. At most `atom_count` rounds can
        // change anything.
        for _ in 0..atom_count {
            let signatures = (0..atom_count)
                .map(|atom| {
                    let mut around = neighbors[atom]
                        .iter()
                        .map(|&neighbor| colours[neighbor])
                        .collect::<Vec<_>>();
                    around.sort_unstable();
                    (colours[atom], around)
                })
                .collect::<Vec<_>>();
            let refined = rank_labels(&signatures);
            let refined_count = count_distinct(&refined);
            colours = refined;
            if refined_count == class_count {
                break;
            }
            class_count = refined_count;
        }
        Self::from_colours(&colours)
    }

    /// Every atom alone. Used when a frame does not match the molecule the
    /// classes were perceived from, which reduces to ordered RMSD.
    pub(super) fn singletons(atom_count: usize) -> Self {
        Self::from_colours(&(0..atom_count).collect::<Vec<_>>())
    }

    /// Classes for a sub-selection, reindexed to the selected atoms. Atoms keep
    /// the colour they had in the whole molecule, so `--subrmsd-atoms` does not
    /// invent equivalences that the full graph rules out.
    pub(super) fn restricted_to(&self, indices: &[usize]) -> Self {
        let colours = indices
            .iter()
            .map(|&index| self.class_of[index])
            .collect::<Vec<_>>();
        Self::from_colours(&colours)
    }

    fn from_colours(colours: &[usize]) -> Self {
        let ranks = rank_labels(colours);
        let mut members = vec![Vec::new(); count_distinct(&ranks)];
        for (atom, &class) in ranks.iter().enumerate() {
            members[class].push(atom);
        }
        // One round rotates and superposes every atom and solves each class's
        // assignment: directly for one or two atoms, by the cubic solver above.
        let round_cost = ranks.len()
            + members
                .iter()
                .map(|class| match class.len() {
                    0..=2 => class.len(),
                    size => size * size * size,
                })
                .sum::<usize>();
        Self {
            class_of: ranks,
            members,
            round_cost,
        }
    }

    pub(super) fn atom_count(&self) -> usize {
        self.class_of.len()
    }

    fn has_equivalent_atoms(&self) -> bool {
        self.members.iter().any(|members| members.len() > 1)
    }

    fn members_of(&self, atom: usize) -> &[usize] {
        &self.members[self.class_of[atom]]
    }
}

fn rank_labels<T: Ord>(labels: &[T]) -> Vec<usize> {
    let sorted = labels.iter().collect::<BTreeSet<_>>();
    let sorted = sorted.into_iter().collect::<Vec<_>>();
    labels
        .iter()
        .map(|label| sorted.binary_search(&label).expect("label was collected"))
        .collect()
}

fn count_distinct(labels: &[usize]) -> usize {
    labels.iter().collect::<BTreeSet<_>>().len()
}

/// Rigid motion that carries one structure onto another, together with the
/// RMSD it reaches. Exporters use it to place a member on its representative,
/// so the overlay a user inspects is the alignment the comparison measured
/// rather than a second fit computed somewhere else.
#[derive(Clone, Copy, Debug)]
pub(super) struct Superposition {
    pub(super) rmsd: f64,
    rotation: Rotation,
    left_center: [f64; 3],
    right_center: [f64; 3],
}

impl Superposition {
    /// Move one point of the `right` structure into the frame of `left`.
    pub(super) fn apply(&self, point: [f64; 3]) -> [f64; 3] {
        let shifted = [
            point[0] - self.right_center[0],
            point[1] - self.right_center[1],
            point[2] - self.right_center[2],
        ];
        let mut moved = self.left_center;
        for (axis, row) in self.rotation.iter().enumerate() {
            moved[axis] += row[0] * shifted[0] + row[1] * shifted[1] + row[2] * shifted[2];
        }
        moved
    }
}

// Best rotation met so far in the centered frame. Keeping the pair together
// guarantees the reported RMSD belongs to the rotation handed back.
#[derive(Clone, Copy)]
struct Fit {
    rmsd: f64,
    rotation: Rotation,
}

impl Fit {
    fn better_of(self, other: Self) -> Self {
        if other.rmsd < self.rmsd {
            other
        } else {
            self
        }
    }
}

/// Smallest RMSD found between two structures over proper rotations and
/// within-class atom exchanges. Mirror images stay distinct because only proper
/// rotations are searched; pass mirrored coordinates to test for them.
///
/// The search stops as soon as a value below `stop_below` is found. Callers
/// that only need a yes-or-no answer pass their threshold, and callers that
/// report the minimum pass `0.0`.
pub(super) fn permutation_rmsd(
    left: &[[f64; 3]],
    right: &[[f64; 3]],
    classes: &AtomClasses,
    stop_below: f64,
) -> f64 {
    permutation_superposition(left, right, classes, stop_below).rmsd
}

/// `permutation_rmsd` with the winning rigid motion. The rotation comes from
/// the best atom assignment, but `apply` moves atoms under their own indices,
/// so exchanged equivalent atoms land on each other's positions without any
/// frame being renumbered.
pub(super) fn permutation_superposition(
    left: &[[f64; 3]],
    right: &[[f64; 3]],
    classes: &AtomClasses,
    stop_below: f64,
) -> Superposition {
    debug_assert_eq!(left.len(), right.len());
    debug_assert_eq!(left.len(), classes.atom_count());
    let left_center = centroid(left);
    let right_center = centroid(right);
    let identity_rotation = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    if left.is_empty() {
        return Superposition {
            rmsd: 0.0,
            rotation: identity_rotation,
            left_center,
            right_center,
        };
    }
    let left = centered_coordinates(left);
    let right = centered_coordinates(right);
    let fit = search_rotations(&left, &right, classes, stop_below);
    Superposition {
        rmsd: fit.rmsd,
        rotation: fit.rotation,
        left_center,
        right_center,
    }
}

fn search_rotations(
    left: &[[f64; 3]],
    right: &[[f64; 3]],
    classes: &AtomClasses,
    stop_below: f64,
) -> Fit {
    // The identity assignment is both the cheap common case and a guarantee
    // that this value can never exceed ordered best-fit RMSD.
    let identity = (0..left.len()).collect::<Vec<_>>();
    let (ordered_msd, ordered_rotation) = superpose(left, right, &identity);
    let mut best = Fit {
        rmsd: ordered_msd.sqrt(),
        rotation: ordered_rotation,
    };
    if best.rmsd < stop_below || !classes.has_equivalent_atoms() {
        return best;
    }

    // At least the eight rounds of the refinement from the ordered fit.
    let mut work = SEARCH_WORK_LIMIT.max(MAX_ASSIGNMENT_ROUNDS * classes.round_cost);
    best = best.better_of(refine_assignment(
        left,
        right,
        classes,
        ordered_rotation,
        stop_below,
        &mut work,
    ));
    if best.rmsd < stop_below {
        return best;
    }
    for rotation in anchor_rotations(left, right, classes) {
        if work < classes.round_cost {
            break;
        }
        best = best.better_of(refine_assignment(
            left, right, classes, rotation, stop_below, &mut work,
        ));
        if best.rmsd < stop_below {
            break;
        }
    }
    best
}

// Alternate optimal assignment and optimal rotation. Each half-step can only
// lower the RMSD, and repeating an assignment means a fixed point was reached.
fn refine_assignment(
    left: &[[f64; 3]],
    right: &[[f64; 3]],
    classes: &AtomClasses,
    mut rotation: Rotation,
    stop_below: f64,
    work: &mut usize,
) -> Fit {
    let mut best = Fit {
        rmsd: f64::INFINITY,
        rotation,
    };
    let mut previous: Option<Vec<usize>> = None;
    for _ in 0..MAX_ASSIGNMENT_ROUNDS {
        let Some(left_over) = work.checked_sub(classes.round_cost) else {
            break;
        };
        *work = left_over;
        let rotated = rotate_all(&rotation, right);
        let mapping = assign_within_classes(left, &rotated, classes);
        if previous.as_ref() == Some(&mapping) {
            break;
        }
        let (msd, next_rotation) = superpose(left, right, &mapping);
        best = best.better_of(Fit {
            rmsd: msd.sqrt(),
            rotation: next_rotation,
        });
        if best.rmsd < stop_below {
            break;
        }
        rotation = next_rotation;
        previous = Some(mapping);
    }
    best
}

// Each class is solved independently: atoms of different classes may never
// exchange, so the global assignment problem is block diagonal.
fn assign_within_classes(
    left: &[[f64; 3]],
    rotated_right: &[[f64; 3]],
    classes: &AtomClasses,
) -> Vec<usize> {
    let mut mapping = vec![0usize; left.len()];
    for members in &classes.members {
        if let [only] = members.as_slice() {
            mapping[*only] = *only;
            continue;
        }
        // Two-atom classes dominate real molecules (CH2 groups, ring flips, chain
        // ends), and comparing the two assignments directly avoids the solver.
        if let [first, second] = members.as_slice() {
            let keep = squared_distance(left[*first], rotated_right[*first])
                + squared_distance(left[*second], rotated_right[*second]);
            let swap = squared_distance(left[*first], rotated_right[*second])
                + squared_distance(left[*second], rotated_right[*first]);
            let swapped = swap < keep;
            mapping[*first] = if swapped { *second } else { *first };
            mapping[*second] = if swapped { *first } else { *second };
            continue;
        }
        let size = members.len();
        let mut cost = vec![0.0; size * size];
        for (row, &left_atom) in members.iter().enumerate() {
            for (column, &right_atom) in members.iter().enumerate() {
                cost[row * size + column] =
                    squared_distance(left[left_atom], rotated_right[right_atom]);
            }
        }
        for (row, column) in solve_assignment(&cost, size).into_iter().enumerate() {
            mapping[members[row]] = members[column];
        }
    }
    mapping
}

/// Minimum-cost perfect matching on an `size * size` row-major cost matrix,
/// using the O(n^3) Hungarian method with potentials. Returns the column chosen
/// for each row. The extra index 0 in the working arrays is the algorithm's
/// virtual row and column.
fn solve_assignment(cost: &[f64], size: usize) -> Vec<usize> {
    let mut row_potential = vec![0.0; size + 1];
    let mut column_potential = vec![0.0; size + 1];
    let mut matched_row = vec![0usize; size + 1];
    let mut previous_column = vec![0usize; size + 1];

    let mut slack = vec![f64::INFINITY; size + 1];
    let mut visited = vec![false; size + 1];
    for row in 1..=size {
        matched_row[0] = row;
        let mut column = 0usize;
        slack.fill(f64::INFINITY);
        visited.fill(false);

        loop {
            visited[column] = true;
            let current_row = matched_row[column];
            let mut delta = f64::INFINITY;
            let mut next_column = 0usize;
            for candidate in 1..=size {
                if visited[candidate] {
                    continue;
                }
                let reduced = cost[(current_row - 1) * size + (candidate - 1)]
                    - row_potential[current_row]
                    - column_potential[candidate];
                if reduced < slack[candidate] {
                    slack[candidate] = reduced;
                    previous_column[candidate] = column;
                }
                if slack[candidate] < delta {
                    delta = slack[candidate];
                    next_column = candidate;
                }
            }
            for candidate in 0..=size {
                if visited[candidate] {
                    row_potential[matched_row[candidate]] += delta;
                    column_potential[candidate] -= delta;
                } else {
                    slack[candidate] -= delta;
                }
            }
            column = next_column;
            if matched_row[column] == 0 {
                break;
            }
        }

        loop {
            let previous = previous_column[column];
            matched_row[column] = matched_row[previous];
            column = previous;
            if column == 0 {
                break;
            }
        }
    }

    let mut assignment = vec![0usize; size];
    for column in 1..=size {
        assignment[matched_row[column] - 1] = column - 1;
    }
    assignment
}

// Choose up to three atoms that pin the orientation of `points`. Rare classes
// come first because they produce the fewest candidate images, and the
// triangle is made as large as possible so the rotation is well conditioned.
// Two atoms are returned for linear structures, where the spin about the axis
// does not change any distance to the structure.
fn anchor_atoms(points: &[[f64; 3]], classes: &AtomClasses) -> Vec<usize> {
    let sizes = classes
        .members
        .iter()
        .map(Vec::len)
        .collect::<BTreeSet<_>>();

    for limit in sizes {
        let pool = (0..points.len())
            .filter(|&atom| classes.members_of(atom).len() <= limit)
            .collect::<Vec<_>>();
        if pool.len() < 3 {
            continue;
        }
        let first = farthest_atom(&pool, |atom| norm_squared(points[atom]));
        let second = farthest_atom(&pool, |atom| squared_distance(points[first], points[atom]));
        let third = farthest_atom(&pool, |atom| {
            triangle_area(points[first], points[second], points[atom])
        });
        if triangle_area(points[first], points[second], points[third]) >= MIN_ANCHOR_TRIANGLE_AREA {
            return vec![first, second, third];
        }
    }

    let all = (0..points.len()).collect::<Vec<_>>();
    let first = farthest_atom(&all, |atom| norm_squared(points[atom]));
    let second = farthest_atom(&all, |atom| squared_distance(points[first], points[atom]));
    if first == second {
        return vec![first];
    }
    vec![first, second]
}

// Ties resolve to the lowest index so the search order, and therefore every
// reported number, is deterministic.
fn farthest_atom(pool: &[usize], score: impl Fn(usize) -> f64) -> usize {
    let mut best_atom = pool[0];
    let mut best_score = f64::NEG_INFINITY;
    for &atom in pool {
        let value = score(atom);
        if value > best_score {
            best_atom = atom;
            best_score = value;
        }
    }
    best_atom
}

// Every way of placing the anchors onto equivalent atoms of `right` that keeps
// the anchor distances, best match first. If a low-RMSD alignment exists, its
// assignment maps the anchors onto one of these images, so this set reaches the
// right basin of the rotation-assignment iteration.
fn anchor_rotations(left: &[[f64; 3]], right: &[[f64; 3]], classes: &AtomClasses) -> Vec<Rotation> {
    let anchors = anchor_atoms(left, classes);
    if anchors.len() < 2 {
        return Vec::new();
    }
    let reference = |from: usize, to: usize| squared_distance(left[from], left[to]).sqrt();
    let image = |from: usize, to: usize| squared_distance(right[from], right[to]).sqrt();
    let (first, second) = (anchors[0], anchors[1]);
    let first_second = reference(first, second);

    let mut candidates: Vec<(f64, Vec<usize>)> = Vec::new();
    for &first_image in classes.members_of(first) {
        for &second_image in classes.members_of(second) {
            if second_image == first_image {
                continue;
            }
            let gap = (first_second - image(first_image, second_image)).abs();
            if gap > ANCHOR_DISTANCE_TOLERANCE {
                continue;
            }
            let Some(&third) = anchors.get(2) else {
                candidates.push((gap, vec![first_image, second_image]));
                continue;
            };
            let first_third = reference(first, third);
            let second_third = reference(second, third);
            for &third_image in classes.members_of(third) {
                if third_image == first_image || third_image == second_image {
                    continue;
                }
                let gap_first = (first_third - image(first_image, third_image)).abs();
                let gap_second = (second_third - image(second_image, third_image)).abs();
                if gap_first > ANCHOR_DISTANCE_TOLERANCE || gap_second > ANCHOR_DISTANCE_TOLERANCE {
                    continue;
                }
                candidates.push((
                    gap + gap_first + gap_second,
                    vec![first_image, second_image, third_image],
                ));
            }
        }
    }
    candidates.sort_by(|left, right| left.0.total_cmp(&right.0).then(left.1.cmp(&right.1)));
    candidates.truncate(MAX_ANCHOR_CANDIDATES);

    let anchor_points = anchors.iter().map(|&atom| left[atom]).collect::<Vec<_>>();
    let anchor_points = centered_coordinates(&anchor_points);
    candidates
        .into_iter()
        .map(|(_, images)| {
            let image_points = images.iter().map(|&atom| right[atom]).collect::<Vec<_>>();
            let image_points = centered_coordinates(&image_points);
            let identity = (0..anchor_points.len()).collect::<Vec<_>>();
            superpose(&anchor_points, &image_points, &identity).1
        })
        .collect()
}

// Horn quaternion superposition of `right[mapping[i]]` onto `left[i]`. Returns
// the mean-square deviation and the rotation to apply to `right`. Both inputs
// must already be centered. The key matrix describes the rotation taking left
// onto right, so the rotation matrix is transposed before it is returned.
fn superpose(left: &[[f64; 3]], right: &[[f64; 3]], mapping: &[usize]) -> (f64, Rotation) {
    let mut covariance = [[0.0; 3]; 3];
    let mut norm_sum = 0.0;
    for (index, point) in left.iter().enumerate() {
        let image = right[mapping[index]];
        norm_sum += norm_squared(*point) + norm_squared(image);
        for (axis, row) in covariance.iter_mut().enumerate() {
            for (other, value) in row.iter_mut().enumerate() {
                *value += point[axis] * image[other];
            }
        }
    }
    let (lambda, quaternion) = largest_symmetric_eigenpair_4(horn_key_matrix(&covariance));
    let msd = (norm_sum - 2.0 * lambda).max(0.0) / left.len() as f64;
    (msd, rotation_from_quaternion(quaternion, true))
}

fn rotation_from_quaternion(quaternion: [f64; 4], inverse: bool) -> Rotation {
    let norm = norm4(quaternion);
    let [w, mut x, mut y, mut z] = quaternion.map(|value| value / norm);
    if inverse {
        x = -x;
        y = -y;
        z = -z;
    }
    [
        [
            w * w + x * x - y * y - z * z,
            2.0 * (x * y - w * z),
            2.0 * (x * z + w * y),
        ],
        [
            2.0 * (y * x + w * z),
            w * w - x * x + y * y - z * z,
            2.0 * (y * z - w * x),
        ],
        [
            2.0 * (z * x - w * y),
            2.0 * (z * y + w * x),
            w * w - x * x - y * y + z * z,
        ],
    ]
}

fn rotate_all(rotation: &Rotation, points: &[[f64; 3]]) -> Vec<[f64; 3]> {
    points
        .iter()
        .map(|point| {
            let mut rotated = [0.0; 3];
            for (axis, row) in rotation.iter().enumerate() {
                rotated[axis] = row[0] * point[0] + row[1] * point[1] + row[2] * point[2];
            }
            rotated
        })
        .collect()
}

fn norm4(vector: [f64; 4]) -> f64 {
    vector.iter().map(|value| value * value).sum::<f64>().sqrt()
}

fn norm_squared(point: [f64; 3]) -> f64 {
    point[0] * point[0] + point[1] * point[1] + point[2] * point[2]
}

fn squared_distance(left: [f64; 3], right: [f64; 3]) -> f64 {
    norm_squared([left[0] - right[0], left[1] - right[1], left[2] - right[2]])
}

fn triangle_area(first: [f64; 3], second: [f64; 3], third: [f64; 3]) -> f64 {
    let a = [
        second[0] - first[0],
        second[1] - first[1],
        second[2] - first[2],
    ];
    let b = [
        third[0] - first[0],
        third[1] - first[1],
        third[2] - first[2],
    ];
    let cross = [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ];
    0.5 * norm_squared(cross).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn symbols(raw: &[&str]) -> Vec<String> {
        raw.iter().map(|item| (*item).to_string()).collect()
    }

    type Molecule = (Vec<String>, Vec<(usize, usize)>, Vec<[f64; 3]>);

    // Methanol-like C(H3)-O-H with staggered methyl hydrogens.
    fn methanol() -> Molecule {
        let names = symbols(&["C", "O", "H", "H", "H", "H"]);
        let bonds = vec![(0, 1), (0, 2), (0, 3), (0, 4), (1, 5)];
        let points = vec![
            [0.0, 0.0, 0.0],
            [1.42, 0.0, 0.0],
            [-0.36, 1.03, 0.0],
            [-0.36, -0.51, 0.89],
            [-0.36, -0.51, -0.89],
            [1.74, 0.89, 0.2],
        ];
        (names, bonds, points)
    }

    fn rotate_z(points: &[[f64; 3]], degrees: f64) -> Vec<[f64; 3]> {
        let (sin, cos) = degrees.to_radians().sin_cos();
        points
            .iter()
            .map(|p| [cos * p[0] - sin * p[1], sin * p[0] + cos * p[1], p[2]])
            .collect()
    }

    fn rotate_x(points: &[[f64; 3]], degrees: f64) -> Vec<[f64; 3]> {
        let (sin, cos) = degrees.to_radians().sin_cos();
        points
            .iter()
            .map(|p| [p[0], cos * p[1] - sin * p[2], sin * p[1] + cos * p[2]])
            .collect()
    }

    #[test]
    fn colour_refinement_separates_chemical_environments() {
        let (names, bonds, _) = methanol();
        let classes = AtomClasses::from_bond_graph(&names, &bonds);
        assert_eq!(classes.members_of(2), [2, 3, 4]);
        assert_eq!(classes.members_of(5), [5]);
        assert_eq!(classes.members_of(0), [0]);
    }

    #[test]
    fn colour_refinement_finds_chain_ends_beyond_nearest_neighbours() {
        // Butane skeleton: end atoms and inner atoms differ only by degree, and
        // pentane's middle carbon differs from its inner carbons only after one
        // refinement round.
        let names = symbols(&["C", "C", "C", "C", "C"]);
        let bonds = vec![(0, 1), (1, 2), (2, 3), (3, 4)];
        let classes = AtomClasses::from_bond_graph(&names, &bonds);
        assert_eq!(classes.members_of(0), [0, 4]);
        assert_eq!(classes.members_of(1), [1, 3]);
        assert_eq!(classes.members_of(2), [2]);
    }

    #[test]
    fn identical_fragments_share_classes() {
        let names = symbols(&["O", "H", "H", "O", "H", "H"]);
        let bonds = vec![(0, 1), (0, 2), (3, 4), (3, 5)];
        let classes = AtomClasses::from_bond_graph(&names, &bonds);
        assert_eq!(classes.members_of(0), [0, 3]);
        assert_eq!(classes.members_of(1), [1, 2, 4, 5]);
    }

    #[test]
    fn restricted_classes_keep_full_molecule_equivalence() {
        let (names, bonds, _) = methanol();
        let classes = AtomClasses::from_bond_graph(&names, &bonds).restricted_to(&[1, 2, 3, 5]);
        assert_eq!(classes.atom_count(), 4);
        assert_eq!(classes.members_of(1), [1, 2]);
        assert_eq!(classes.members_of(3), [3]);
    }

    #[test]
    fn assignment_solver_finds_the_cheapest_matching() {
        // Greedy row-by-row selection would take (0,0) and pay 100 elsewhere.
        let cost = vec![1.0, 2.0, 3.0, 2.0, 4.0, 6.0, 3.0, 6.0, 100.0];
        let assignment = solve_assignment(&cost, 3);
        let total: f64 = assignment
            .iter()
            .enumerate()
            .map(|(row, &column)| cost[row * 3 + column])
            .sum();
        assert_eq!(total, 10.0);

        let mut used = assignment.clone();
        used.sort_unstable();
        assert_eq!(used, vec![0, 1, 2]);
    }

    #[test]
    fn superposition_returns_the_rotation_for_right_onto_left() {
        let (_, _, points) = methanol();
        let left = centered_coordinates(&points);
        let right = centered_coordinates(&rotate_x(&rotate_z(&points, 37.0), 112.0));
        let identity = (0..left.len()).collect::<Vec<_>>();
        let (msd, rotation) = superpose(&left, &right, &identity);
        assert!(msd < 1e-20);
        let aligned = rotate_all(&rotation, &right);
        for (a, b) in left.iter().zip(aligned.iter()) {
            assert!(squared_distance(*a, *b) < 1e-20);
        }
    }

    #[test]
    fn superposition_moves_right_onto_left_in_the_original_frame() {
        let (symbols, bonds, left) = methanol();
        let classes = AtomClasses::from_bond_graph(&symbols, &bonds);
        let mut right = rotate_x(&rotate_z(&left, 37.0), 112.0);
        for point in &mut right {
            point[0] += 4.0;
            point[1] -= 2.5;
            point[2] += 1.25;
        }
        // Exchange two methyl hydrogens so only the assignment search can win.
        right.swap(2, 3);

        let fit = permutation_superposition(&left, &right, &classes, 0.0);
        assert!(fit.rmsd < 1e-6, "rmsd {}", fit.rmsd);
        for (atom, point) in right.iter().enumerate() {
            let moved = fit.apply(*point);
            let nearest = left
                .iter()
                .map(|target| squared_distance(moved, *target).sqrt())
                .fold(f64::INFINITY, f64::min);
            assert!(nearest < 1e-6, "atom {atom} stayed {nearest} away");
        }
    }

    #[test]
    fn hydrogen_relabelling_has_zero_distance() {
        let (names, bonds, points) = methanol();
        let classes = AtomClasses::from_bond_graph(&names, &bonds);
        let mut relabelled = points.clone();
        relabelled.swap(2, 3);
        relabelled.swap(3, 4);
        let relabelled = rotate_x(&rotate_z(&relabelled, 40.0), 75.0);

        let ordered = permutation_rmsd(&points, &relabelled, &AtomClasses::singletons(6), 0.0);
        assert!(ordered > 0.3, "ordered RMSD {ordered}");
        assert!(permutation_rmsd(&points, &relabelled, &classes, 0.0) < 1e-6);
    }

    #[test]
    fn chain_reversal_needs_a_rotation_the_ordered_fit_cannot_reach() {
        // A bent chain reversed head to tail: same structure, opposite labels.
        let names = symbols(&["C", "C", "C", "C", "C"]);
        let bonds = vec![(0, 1), (1, 2), (2, 3), (3, 4)];
        let classes = AtomClasses::from_bond_graph(&names, &bonds);
        let points = vec![
            [0.0, 0.0, 0.0],
            [1.3, 0.8, 0.0],
            [2.6, 0.0, 0.0],
            [3.9, 0.8, 0.3],
            [5.2, 0.0, -0.2],
        ];
        let mut reversed = points.clone();
        reversed.reverse();
        let reversed = rotate_z(&reversed, 25.0);
        assert!(permutation_rmsd(&points, &reversed, &classes, 0.0) < 1e-6);
    }

    #[test]
    fn exchanging_identical_fragments_has_zero_distance() {
        let names = symbols(&["O", "H", "H", "O", "H", "H"]);
        let bonds = vec![(0, 1), (0, 2), (3, 4), (3, 5)];
        let classes = AtomClasses::from_bond_graph(&names, &bonds);
        let dimer = vec![
            [0.0, 0.0, 0.0],
            [0.76, 0.59, 0.0],
            [-0.76, 0.59, 0.0],
            [0.1, -0.3, 2.9],
            [0.9, -0.8, 3.1],
            [-0.6, -0.9, 3.2],
        ];
        let exchanged = vec![dimer[3], dimer[4], dimer[5], dimer[0], dimer[1], dimer[2]];
        let exchanged = rotate_z(&exchanged, 63.0);
        assert!(permutation_rmsd(&dimer, &exchanged, &classes, 0.0) < 1e-6);
    }

    #[test]
    fn spherical_top_alignment_does_not_rely_on_principal_axes() {
        // Methane: all moments of inertia are equal, so principal axes are
        // arbitrary and only the anchor search can find the right orientation.
        let names = symbols(&["C", "H", "H", "H", "H"]);
        let bonds = vec![(0, 1), (0, 2), (0, 3), (0, 4)];
        let classes = AtomClasses::from_bond_graph(&names, &bonds);
        let points = vec![
            [0.0, 0.0, 0.0],
            [0.63, 0.63, 0.63],
            [-0.63, -0.63, 0.63],
            [-0.63, 0.63, -0.63],
            [0.63, -0.63, -0.63],
        ];
        let mut relabelled = points.clone();
        relabelled.swap(1, 4);
        let relabelled = rotate_x(&rotate_z(&relabelled, 31.0), 58.0);
        assert!(permutation_rmsd(&points, &relabelled, &classes, 0.0) < 1e-6);
    }

    #[test]
    fn mirror_images_stay_distinct_under_proper_rotations() {
        let names = symbols(&["C", "H", "F", "Cl", "Br"]);
        let bonds = vec![(0, 1), (0, 2), (0, 3), (0, 4)];
        let classes = AtomClasses::from_bond_graph(&names, &bonds);
        let points = vec![
            [0.0, 0.0, 0.0],
            [0.63, 0.63, 0.63],
            [-0.8, -0.8, 0.8],
            [-1.0, 1.0, -1.0],
            [1.1, -1.1, -1.1],
        ];
        let mirrored = points
            .iter()
            .map(|p| [-p[0], p[1], p[2]])
            .collect::<Vec<_>>();
        assert!(permutation_rmsd(&points, &mirrored, &classes, 0.0) > 0.2);
    }

    #[test]
    fn stop_below_returns_early_without_hiding_a_real_difference() {
        let (names, bonds, points) = methanol();
        let classes = AtomClasses::from_bond_graph(&names, &bonds);
        let mut moved = points.clone();
        moved[5] = [1.74, -0.89, -0.2];
        let full = permutation_rmsd(&points, &moved, &classes, 0.0);
        assert!(full > 0.1);
        assert_eq!(permutation_rmsd(&points, &moved, &classes, 0.05), full);
    }

    // The worst case the work limit is for: 33 identical waters, so 66
    // equivalent hydrogens and 33 equivalent oxygens. A copy with its molecules
    // listed in another order, some hydrogens swapped, and the whole rotated is
    // the same structure, and the search must still find it within the limit.
    #[test]
    fn a_large_cluster_of_identical_fragments_is_matched_within_the_work_limit() {
        let mut names = Vec::new();
        let mut bonds = Vec::new();
        let mut points = Vec::new();
        for molecule in 0..33usize {
            let centre = [
                3.0 * (molecule % 3) as f64,
                3.0 * (molecule / 3 % 3) as f64,
                3.0 * (molecule / 9) as f64,
            ];
            // A fixed, different orientation for each molecule.
            let turn = 37.0 * molecule as f64;
            let local = rotate_x(
                &rotate_z(
                    &[[0.0, 0.0, 0.0], [0.96, 0.0, 0.0], [-0.24, 0.93, 0.0]],
                    turn,
                ),
                0.6 * turn,
            );
            let oxygen = points.len();
            for (atom, point) in local.iter().enumerate() {
                names.push(if atom == 0 { "O" } else { "H" }.to_string());
                points.push([
                    point[0] + centre[0],
                    point[1] + centre[1],
                    point[2] + centre[2],
                ]);
            }
            bonds.push((oxygen, oxygen + 1));
            bonds.push((oxygen, oxygen + 2));
        }
        let classes = AtomClasses::from_bond_graph(&names, &bonds);
        assert_eq!(classes.members.len(), 2);
        assert!(classes.round_cost > SEARCH_WORK_LIMIT / 32);

        let mut relabelled = Vec::new();
        for molecule in (0..33).rev() {
            let atoms = &points[3 * molecule..3 * molecule + 3];
            relabelled.push(atoms[0]);
            if molecule % 2 == 0 {
                relabelled.extend([atoms[2], atoms[1]]);
            } else {
                relabelled.extend([atoms[1], atoms[2]]);
            }
        }
        let relabelled = rotate_x(&rotate_z(&relabelled, 23.0), 61.0);
        assert!(permutation_rmsd(&points, &relabelled, &classes, 1e-3) < 1e-3);
    }
}
