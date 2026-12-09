#![cfg(unix)]
//! Acceptance cases for the 1.1 job and tool interfaces. Geometries are synthetic.
//! Only the GOAT final-table excerpt comes from ORCA 7.0.0.
mod common;
use common::job::*;
use common::{bin, temp_dir};
use std::{fs, process::Command};

fn peroxide(planar: bool) -> Atoms {
    vec![
        ("O", [0., 0., 0.]),
        ("O", [1.45, 0., 0.]),
        ("H", [-0.2, 0.95, 0.]),
        (
            "H",
            if planar {
                [1.65, -0.95, 0.]
            } else {
                [1.65, 0., 0.95]
            },
        ),
    ]
}

#[test]
fn thermo_ensemble_reads_the_degeneracy_exported_by_isostat() {
    let dir = temp_dir("thermo-degeneracy");
    let pair = xyz(&peroxide(true), "G=0 T=298.15") + &xyz(&peroxide(false), "G=0 T=298.15");
    fs::write(dir.join("pair.xyz"), pair).unwrap();
    let run = |args: &[&str]| {
        Command::new(bin())
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap()
    };
    stdout(&run(&[
        "isostat",
        "-i",
        "pair.xyz",
        "--mode",
        "cregen",
        "--rmsd-thresh",
        "0.06",
        "-o",
        "rank.xyz",
    ]));
    for (policy, first, second) in [
        ("unit", "0.50000000", "0.50000000"),
        ("recorded", "0.33333333", "0.66666667"),
    ] {
        stdout(&run(&[
            "thermo",
            "ensemble",
            "-i",
            "rank.xyz",
            "--degeneracy",
            policy,
            "--report",
            "weights.txt",
        ]));
        let report = fs::read_to_string(dir.join("weights.txt")).unwrap();
        assert!(report.contains(&format!("degeneracy: {policy}")));
        let weights: Vec<_> = report
            .lines()
            .filter(|l| l.starts_with("1 ") || l.starts_with("2 "))
            .map(|l| l.split_whitespace().nth(3).unwrap())
            .collect();
        assert_eq!(weights, [first, second], "{report}");
    }
    fs::write(
        dir.join("bad.xyz"),
        xyz(&peroxide(true), "G=0 count=17 degeneracy=0"),
    )
    .unwrap();
    assert!(!run(&[
        "thermo",
        "ensemble",
        "-i",
        "bad.xyz",
        "--degeneracy",
        "recorded"
    ])
    .status
    .success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn frequency_window_ranks_by_the_requested_quantity() {
    let dir = temp_dir("intermediate-gibbs");
    let home = dir.join("home");
    let gaussian = dir.join("g16");
    let orca = dir.join("orca");
    write_program(
        &gaussian,
        &format!(
            r#"#!/bin/sh
{GAUSSIAN_ORIENTATION}
case "$id" in
    c001) e=-150.0000000; lo='350 600 1000'; hi='1500 3500 3500' ;;
    *)    e=-149.9936256; lo='60 100 300'; hi='600 3100 3100' ;;
esac
echo ' Berny optimization.'
orientation "$coords"
echo '    -- Stationary point found.'
echo " SCF Done:  E(RHF) =  $e     A.U. after   10 cycles"
echo ' Harmonic frequencies (cm**-1), IR intensities (KM/Mole), Raman scattering'
echo " Frequencies --  $lo"
echo " Frequencies --  $hi"
echo ' Rotational symmetry number  2.'
echo ' Normal termination of Gaussian 16'
"#
        ),
    );
    write_program(
        &orca,
        r#"#!/bin/sh
case "${PWD##*/}" in c001) e=-151.0000000 ;; *) e=-150.9936256 ;; esac
echo "FINAL SINGLE POINT ENERGY      $e"
echo '****ORCA TERMINATED NORMALLY****'
"#,
    );
    write_site(&home, &[("gaussian", &gaussian), ("orca", &orca)]);
    for (quantity, window, expected) in [
        ("E", 3.0, vec!["c001"]),
        ("G", 3.0, vec!["c002", "c001"]),
        ("E_or_G", 3.0, vec!["c002", "c001"]),
        ("G", 1.0, vec!["c002"]),
        ("E_or_G", 1.0, vec!["c002", "c001"]),
    ] {
        let job = dir.join(format!("{quantity}-{window}"));
        fs::create_dir(&job).unwrap();
        fs::write(
            job.join("input.xyz"),
            xyz(&peroxide(true), "") + &xyz(&peroxide(false), ""),
        )
        .unwrap();
        fs::write(
            job.join("job.toml"),
            format!(
                r#"schema = 1
[molecule]
structure = "input.xyz"
charge = 0
multiplicity = 1
[route]
preset = "custom"
[thermo]
temperature = 500
[[step]]
name = "dft"
kind = "optfreq"
program = "gaussian"
keep = {{preset="standard", energy_window={window:.1}, quantity="{quantity}"}}
[[step]]
name = "sp"
kind = "sp"
program = "orca"
[final]
energy = "sp.E + dft.Gcorr"
keep = "all"
"#
            ),
        )
        .unwrap();
        stdout(&sayukiclus(&job, &home, &["go"]));
        let before = state(&job);
        let first = &before["steps"][0];
        assert_eq!(first["kept"], serde_json::json!(expected), "{first}");
        if quantity == "E" {
            assert!(first["dropped"]["c002"]
                .as_str()
                .unwrap()
                .contains("E at 500 K"));
        }
        stdout(&sayukiclus(&job, &home, &["go"]));
        let after = state(&job);
        let final_entries = after["final_result"]["entries"].as_array().unwrap();
        assert_eq!(final_entries.len(), expected.len());
        assert_eq!(final_entries[0]["id"], expected[0]);
        if final_entries.len() == 2 {
            assert!((final_entries[1]["relative_kcal"].as_f64().unwrap() - 2.80135).abs() < 0.0001);
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn goat_checks_each_conformer_before_mirror_deduplication() {
    let dir = temp_dir("goat-stereocenter");
    let home = dir.join("home");
    let orca = dir.join("orca");
    let mut atoms = vec![("C", [0., 0., 0.])];
    for (symbol, r, axes) in [
        ("H", 1.09, [1., 1., 1.]),
        ("F", 1.35, [1., -1., -1.]),
        ("Cl", 1.77, [-1., 1., -1.]),
        ("Br", 1.94, [-1., -1., 1.]),
    ] {
        atoms.push((symbol, axes.map(|v| v * r / 3_f64.sqrt())));
    }
    let mut rotated = atoms.clone();
    for (_, [x, y, z]) in &mut rotated {
        (*x, *y, *z) = (-*y + 3., *x + 1., *z - 2.);
    }
    let mut reflected = atoms.clone();
    for (_, p) in &mut reflected {
        p[0] = -p[0];
    }
    let ensemble = xyz(&rotated, "-1.00000 converged=true")
        + &xyz(&reflected, "-1.00001 converged=true")
        + &xyz(&atoms, "-1.1 converged=false")
        + &xyz(&atoms, "unknown converged=true");
    fs::write(dir.join("ensemble.xyz"), ensemble).unwrap();
    let log = include_str!("fixtures/orca7/goat.out");
    write_program(
        &orca,
        &format!(
            "#!/bin/sh\ncp '{}' input.finalensemble.xyz\ncat <<'LOG'\n{log}LOG\n",
            dir.join("ensemble.xyz").display()
        ),
    );
    write_site(&home, &[("orca", &orca)]);
    for (name, protected) in [
        ("specified", "[checks]\nprotected_centers=[1]"),
        ("any", ""),
        ("truncated", ""),
    ] {
        let job = dir.join(name);
        fs::create_dir(&job).unwrap();
        fs::write(job.join("input.xyz"), xyz(&atoms, "")).unwrap();
        let spec = format!(
            r#"schema=1
[molecule]
structure='input.xyz'
charge=0
multiplicity=1
[route]
preset='quick'
[[step]]
name='sample'
program='orca'
{protected}
"#
        );
        fs::write(job.join("job.toml"), spec).unwrap();
        if name == "truncated" {
            fs::write(dir.join("ensemble.xyz"), xyz(&atoms, "-1 converged=true")).unwrap();
        }
        stdout(&sayukiclus(&job, &home, &["go"]));
        let state = state(&job);
        let step = &state["steps"][0];
        if name == "truncated" {
            assert_eq!(step["units"]["input"]["state"], "failed", "{step}");
            assert!(step["kept"].as_array().is_none_or(Vec::is_empty));
            continue;
        }
        assert_eq!(step["results"]["c003"]["state"], "unconverged", "{step}");
        assert_eq!(step["results"]["c004"]["state"], "failed");
        if name == "specified" {
            assert_eq!(step["kept"], serde_json::json!(["c001"]));
            assert_eq!(
                step["results"]["c002"]["reasons"][0],
                "protected stereocenter 1 inverted"
            );
        } else {
            assert_eq!(step["kept"], serde_json::json!(["c002"]));
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn goat_requires_a_final_table_in_the_last_normally_terminated_run() {
    use sayuki_core::evidence::{Evidence, Program, Task, Verdict};
    let completed = include_str!("fixtures/orca7/goat.out");
    for log in [
        completed.replace("Writing final ensemble to", "Intermediate ensemble:"),
        format!("{completed}FINAL SINGLE POINT ENERGY -10\n****ORCA TERMINATED NORMALLY****"),
    ] {
        let evidence = Evidence::read(Program::Orca, Task::Sample, &log).unwrap();
        assert!(matches!(
            evidence.verdict(Program::Orca, Task::Sample),
            Verdict::Unconverged(_)
        ));
    }
}
