use crate::xyz::Atom;

// Shared vector primitives for generator geometry. Keep these functions small
// and allocation-free because they sit under rotor perception, collision
// checks, distance fingerprints, and genmer region constraints.
pub(super) fn distance(left: &Atom, right: &Atom) -> f64 {
    let dx = left.x - right.x;
    let dy = left.y - right.y;
    let dz = left.z - right.z;
    (dx * dx + dy * dy + dz * dz).sqrt()
}

pub(super) fn point_distance(left: [f64; 3], right: [f64; 3]) -> f64 {
    norm([left[0] - right[0], left[1] - right[1], left[2] - right[2]])
}

pub(super) fn point(atom: &Atom) -> [f64; 3] {
    [atom.x, atom.y, atom.z]
}

pub(super) fn vector_between(left: &Atom, right: &Atom) -> [f64; 3] {
    [right.x - left.x, right.y - left.y, right.z - left.z]
}

pub(super) fn dot(left: [f64; 3], right: [f64; 3]) -> f64 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

pub(super) fn cross(left: [f64; 3], right: [f64; 3]) -> [f64; 3] {
    [
        left[1] * right[2] - left[2] * right[1],
        left[2] * right[0] - left[0] * right[2],
        left[0] * right[1] - left[1] * right[0],
    ]
}

pub(super) fn norm(vector: [f64; 3]) -> f64 {
    dot(vector, vector).sqrt()
}

pub(super) fn normalize_vector(vector: [f64; 3]) -> [f64; 3] {
    let length = norm(vector);
    [vector[0] / length, vector[1] / length, vector[2] / length]
}
