use super::{Torsion, AXIS_EPSILON, BOND_SCALE};
use crate::xyz::Frame;
use crate::{Result, SayukiError};
use std::collections::{HashSet, VecDeque};

use super::chemistry::covalent_radius;
use super::geometry::{cross, distance, dot, norm, point, vector_between};

// Bond graphs in the generator are inferred from coordinates and covalent
// radii, not read from a topology file. That keeps gentor/genmer input simple,
// but it also means these helpers define compatibility for auto torsions,
// collision checks, and ring/path heuristics.
pub(super) fn infer_bonds(frame: &Frame) -> Vec<HashSet<usize>> {
    let mut bonds = vec![HashSet::new(); frame.atoms.len()];
    for left in 0..frame.atoms.len() {
        for right in (left + 1)..frame.atoms.len() {
            let cutoff = (covalent_radius(&frame.atoms[left].symbol)
                + covalent_radius(&frame.atoms[right].symbol))
                * BOND_SCALE;
            if distance(&frame.atoms[left], &frame.atoms[right]) <= cutoff {
                bonds[left].insert(right);
                bonds[right].insert(left);
            }
        }
    }
    bonds
}

pub(super) fn rotating_side(
    frame: &Frame,
    bonds: &[HashSet<usize>],
    torsion: &Torsion,
) -> Result<Vec<usize>> {
    let [_, b, c, d] = torsion.atoms;
    let mut visited = vec![false; frame.atoms.len()];
    let mut queue = VecDeque::new();
    visited[b] = true;
    visited[c] = true;
    queue.push_back(c);

    while let Some(atom) = queue.pop_front() {
        for &next in &bonds[atom] {
            if !visited[next] {
                visited[next] = true;
                queue.push_back(next);
            }
        }
    }

    if !visited[d] {
        return Err(SayukiError::new(format!(
            "torsion {} side atom {} is not connected to the rotating side; check the input geometry or torsion list",
            torsion.one_based_label(),
            d + 1
        )));
    }

    Ok(visited
        .iter()
        .enumerate()
        .filter_map(|(idx, is_moving)| is_moving.then_some(idx))
        .collect())
}

pub(super) fn rotate_torsion(
    frame: &mut Frame,
    torsion: &Torsion,
    moving_atoms: &[usize],
    angle_deg: f64,
) -> Result<()> {
    let [_, b, c, _] = torsion.atoms;
    let origin = point(&frame.atoms[b]);
    let axis = vector_between(&frame.atoms[b], &frame.atoms[c]);
    let axis_norm = norm(axis);
    if axis_norm < AXIS_EPSILON {
        return Err(SayukiError::new(format!(
            "torsion {} has a zero-length central axis",
            torsion.one_based_label()
        )));
    }
    let unit = [
        axis[0] / axis_norm,
        axis[1] / axis_norm,
        axis[2] / axis_norm,
    ];
    let angle_rad = angle_deg.to_radians();
    let cos = angle_rad.cos();
    let sin = angle_rad.sin();

    for &idx in moving_atoms {
        let atom = &frame.atoms[idx];
        let p = [atom.x - origin[0], atom.y - origin[1], atom.z - origin[2]];
        let cross = cross(unit, p);
        let dot = dot(unit, p);
        let rotated = [
            p[0] * cos + cross[0] * sin + unit[0] * dot * (1.0 - cos),
            p[1] * cos + cross[1] * sin + unit[1] * dot * (1.0 - cos),
            p[2] * cos + cross[2] * sin + unit[2] * dot * (1.0 - cos),
        ];
        frame.atoms[idx].x = origin[0] + rotated[0];
        frame.atoms[idx].y = origin[1] + rotated[1];
        frame.atoms[idx].z = origin[2] + rotated[2];
    }
    Ok(())
}

pub(super) fn has_collision(frame: &Frame, bonds: &[HashSet<usize>], min_distance: f64) -> bool {
    if min_distance <= 0.0 {
        return false;
    }
    for (left, bonded) in bonds.iter().enumerate().take(frame.atoms.len()) {
        for right in (left + 1)..frame.atoms.len() {
            if bonded.contains(&right) {
                continue;
            }
            if distance(&frame.atoms[left], &frame.atoms[right]) < min_distance {
                return true;
            }
        }
    }
    false
}

pub(super) fn shortest_path_without_atom(
    bonds: &[HashSet<usize>],
    start: usize,
    target: usize,
    excluded_atom: usize,
) -> Option<usize> {
    let mut visited = vec![false; bonds.len()];
    let mut queue = VecDeque::new();
    visited[excluded_atom] = true;
    visited[start] = true;
    queue.push_back((start, 0usize));
    while let Some((atom, depth)) = queue.pop_front() {
        if atom == target {
            return Some(depth);
        }
        for &next in &bonds[atom] {
            if visited[next] {
                continue;
            }
            visited[next] = true;
            queue.push_back((next, depth + 1));
        }
    }
    None
}

pub(super) fn connected_without_edge(
    bonds: &[HashSet<usize>],
    start: usize,
    target: usize,
    skipped_edge: (usize, usize),
) -> bool {
    let mut visited = vec![false; bonds.len()];
    let mut queue = VecDeque::new();
    visited[start] = true;
    queue.push_back(start);
    while let Some(atom) = queue.pop_front() {
        if atom == target {
            return true;
        }
        for &next in &bonds[atom] {
            if same_edge((atom, next), skipped_edge) || visited[next] {
                continue;
            }
            visited[next] = true;
            queue.push_back(next);
        }
    }
    false
}

fn same_edge(left: (usize, usize), right: (usize, usize)) -> bool {
    (left.0 == right.0 && left.1 == right.1) || (left.0 == right.1 && left.1 == right.0)
}
