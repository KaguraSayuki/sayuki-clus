//! Run-time bounds of `isostat` on large ensembles (docs/v1-overhaul.zh.md,
//! section 13, gate 9): ten thousand conformers of a 98-atom alkane in each
//! mode, and the worst case for permutation-invariant RMSD, clusters of 33
//! identical waters, where every comparison runs into the search's work limit.
//!
//! The tests are ignored by default: a debug build is many times slower than a
//! release one, so their bounds only mean something in release. CI runs them
//! after its release build with
//! `cargo test --release --locked --test isostat_scale -- --ignored`.
//!
//! The bounds are four to seven times what one core of a 2026 cloud machine
//! took: about 8 s for each alkane run, 14 s with RMSD and rotational
//! thresholds, and 16 to 21 s for the waters. A slower runner passes; a return
//! to work that grows with the square of the ensemble, which took minutes on the
//! alkanes, does not. The waters are fewer because random clusters of one
//! density have similar fingerprints, so nearly every pair within the energy
//! threshold needs a rotation search at its full work limit.
//! The structures are synthetic and deterministic: a fixed linear congruential
//! generator, so every run compares the same frames.

mod common;

use common::{bin, temp_dir};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

const ALKANE_FRAMES: usize = 10_000;
const ALKANE_BOUND: Duration = Duration::from_secs(60);
const WATER_FRAMES: usize = 500;
const WATER_BOUND: Duration = Duration::from_secs(120);
const HARTREE_PER_KCAL: f64 = 1.0 / 627.509_474;

// Numerical Recipes' 64-bit LCG; uniform numbers in [0, 1).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

type Point = [f64; 3];

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(a: Point) -> Point {
    let norm = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    [a[0] / norm, a[1] / norm, a[2] / norm]
}

// The atom bonded to `c` at `bond` Angstrom, with angle b-c-d and torsion
// a-b-c-d in degrees (the natural extension reference frame construction).
fn place(a: Point, b: Point, c: Point, bond: f64, angle: f64, torsion: f64) -> Point {
    let bc = unit(sub(c, b));
    let n = unit(cross(sub(b, a), bc));
    let m = cross(n, bc);
    let (angle, torsion) = (angle.to_radians(), torsion.to_radians());
    let along = -bond * angle.cos();
    let across = bond * angle.sin() * torsion.cos();
    let out = bond * angle.sin() * torsion.sin();
    [
        c[0] + bc[0] * along + m[0] * across + n[0] * out,
        c[1] + bc[1] * along + m[1] * across + n[1] * out,
        c[2] + bc[2] * along + m[2] * across + n[2] * out,
    ]
}

// n-C32H66 with each backbone torsion anti or gauche, plus a few degrees of
// noise, so every frame is a different conformer of one molecule.
fn alkane(random: &mut Lcg) -> Vec<(&'static str, Point)> {
    const CARBONS: usize = 32;
    let mut carbons = vec![[0.0, 0.0, 0.0], [1.54, 0.0, 0.0]];
    carbons.push(place(
        [0.0, 1.0, 0.0],
        carbons[0],
        carbons[1],
        1.54,
        112.0,
        180.0,
    ));
    for index in 3..CARBONS {
        let choice = [180.0, 180.0, 60.0, -60.0][(random.next() * 4.0) as usize];
        let torsion = choice + 16.0 * (random.next() - 0.5);
        let atom = place(
            carbons[index - 3],
            carbons[index - 2],
            carbons[index - 1],
            1.54,
            112.0,
            torsion,
        );
        carbons.push(atom);
    }
    let mut atoms = carbons.iter().map(|&c| ("C", c)).collect::<Vec<_>>();
    for index in 0..CARBONS {
        if index == 0 || index == CARBONS - 1 {
            let (far, near) = if index == 0 {
                (2, 1)
            } else {
                (index - 2, index - 1)
            };
            for torsion in [60.0, 180.0, -60.0] {
                let h = place(
                    carbons[far],
                    carbons[near],
                    carbons[index],
                    1.09,
                    110.0,
                    torsion,
                );
                atoms.push(("H", h));
            }
        } else {
            for torsion in [120.0, -120.0] {
                let h = place(
                    carbons[index + 1],
                    carbons[index - 1],
                    carbons[index],
                    1.09,
                    109.0,
                    torsion,
                );
                atoms.push(("H", h));
            }
        }
    }
    atoms
}

fn rotate(point: Point, axis: Point, angle: f64) -> Point {
    let k = unit(axis);
    let (sin, cos) = angle.sin_cos();
    let kxp = cross(k, point);
    let dot = k[0] * point[0] + k[1] * point[1] + k[2] * point[2];
    [
        point[0] * cos + kxp[0] * sin + k[0] * dot * (1.0 - cos),
        point[1] * cos + kxp[1] * sin + k[1] * dot * (1.0 - cos),
        point[2] * cos + kxp[2] * sin + k[2] * dot * (1.0 - cos),
    ]
}

// 33 waters placed at random at least 2.8 Angstrom apart, each turned at random.
fn water_cluster(random: &mut Lcg) -> Vec<(&'static str, Point)> {
    let mut centres: Vec<Point> = Vec::new();
    while centres.len() < 33 {
        let centre = [
            12.0 * random.next() - 6.0,
            12.0 * random.next() - 6.0,
            12.0 * random.next() - 6.0,
        ];
        if centres.iter().all(|other| {
            let d = sub(centre, *other);
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() > 2.8
        }) {
            centres.push(centre);
        }
    }
    let mut atoms = Vec::new();
    for centre in centres {
        let axis = [
            random.next() - 0.5,
            random.next() - 0.5,
            random.next() + 0.1,
        ];
        let angle = std::f64::consts::TAU * random.next();
        for (symbol, local) in [
            ("O", [0.0, 0.0, 0.0]),
            ("H", [0.96, 0.0, 0.0]),
            ("H", [-0.24, 0.93, 0.0]),
        ] {
            let turned = rotate(local, axis, angle);
            atoms.push((
                symbol,
                [
                    centre[0] + turned[0],
                    centre[1] + turned[1],
                    centre[2] + turned[2],
                ],
            ));
        }
    }
    atoms
}

// Frames with energies spread evenly at random over 6 kcal/mol.
fn write_ensemble(
    path: &Path,
    frames: usize,
    seed: u64,
    structure: fn(&mut Lcg) -> Vec<(&'static str, Point)>,
) {
    let mut random = Lcg(seed);
    let mut text = String::new();
    for _ in 0..frames {
        let atoms = structure(&mut random);
        let energy = -1000.0 + 6.0 * random.next() * HARTREE_PER_KCAL;
        writeln!(text, "{}\nE={energy:.10}", atoms.len()).unwrap();
        for (symbol, [x, y, z]) in atoms {
            writeln!(text, "{symbol} {x:.6} {y:.6} {z:.6}").unwrap();
        }
    }
    fs::write(path, text).unwrap();
}

fn timed_isostat(input: &Path, output: &Path, args: &[&str], bound: Duration) {
    let started = Instant::now();
    let run = Command::new(bin())
        .arg("isostat")
        .arg("-i")
        .arg(input)
        .arg("-o")
        .arg(output)
        .args(args)
        .output()
        .unwrap();
    let elapsed = started.elapsed();
    assert!(
        run.status.success(),
        "isostat {args:?} failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    println!("isostat {args:?}: {elapsed:.1?}");
    assert!(
        elapsed < bound,
        "isostat {args:?} took {elapsed:.1?}, over its bound of {bound:?}"
    );
}

#[test]
#[ignore = "release-mode time bound; CI runs it with --ignored"]
fn ten_thousand_conformers_stay_within_the_time_bound() {
    let dir = temp_dir("isostat-scale-alkane");
    let input = dir.join("alkane.xyz");
    write_ensemble(&input, ALKANE_FRAMES, 11, alkane);
    let output = dir.join("cluster.xyz");
    for args in [
        &["--mode", "fast"][..],
        &["--mode", "cregen"][..],
        &[
            "--mode",
            "fast",
            "--rmsd-thresh",
            "0.125",
            "--rot-thresh",
            "0.01",
        ][..],
    ] {
        timed_isostat(&input, &output, args, ALKANE_BOUND);
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "release-mode time bound; CI runs it with --ignored"]
fn clusters_of_identical_fragments_stay_within_the_time_bound() {
    let dir = temp_dir("isostat-scale-water");
    let input = dir.join("water.xyz");
    write_ensemble(&input, WATER_FRAMES, 5, water_cluster);
    let output = dir.join("cluster.xyz");
    for args in [&["--mode", "fast"][..], &["--mode", "cregen"][..]] {
        timed_isostat(&input, &output, args, WATER_BOUND);
    }
    fs::remove_dir_all(dir).unwrap();
}
