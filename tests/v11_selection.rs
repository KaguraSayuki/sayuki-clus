#![cfg(unix)]
//! Acceptance cases for the 1.1 job and tool interfaces. Geometries are synthetic.
//! Only the GOAT final-table excerpt comes from ORCA 7.0.0.
mod common;
use common::job::*;
use common::{bin, temp_dir};
use std::{fs, path::Path, process::Command};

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

// c001 has the lower E, c002 the lower G. The logs have no coordinates, so
// matching them by directory alone cannot detect a swap between conformers.
fn frequency_pair(dir: &Path, quantity: &str, pilot: bool) -> String {
    let orca = dir.join("orca");
    write_program(
        &orca,
        r#"#!/bin/sh
case "$PWD" in
    */c001) e=-150.0000; lo=350; hi=3500 ;;
    *)      e=-149.9990; lo=60; hi=3000 ;;
esac
echo "FINAL SINGLE POINT ENERGY       $e"
echo 'VIBRATIONAL FREQUENCIES'
i=0
for x in 0 0 0 0 0 0 $lo 700 1200 1400 $hi $hi; do
    echo " $i:  $x.00 cm**-1"
    i=$((i+1))
done
echo '****ORCA TERMINATED NORMALLY****'
"#,
    );
    write_site(&dir.join("home"), &[("orca", &orca)]);
    fs::write(
        dir.join("input.xyz"),
        xyz(&peroxide(true), "0 1") + &xyz(&peroxide(false), "0 1"),
    )
    .unwrap();
    let pilot = if pilot { "pilot=1" } else { "" };
    let spec = format!(
        r#"schema=1
[molecule]
structure="input.xyz"
[route]
preset="custom"
[thermo]
temperature=298.15
[[step]]
name="vib"
kind="freq"
program="orca"
method="HF-3c"
{pilot}
keep={{preset="all",quantity="{quantity}"}}
[final]
energy="vib.E"
keep="all"
"#
    );
    fs::write(dir.join("job.toml"), &spec).unwrap();
    spec
}

fn run_pair(dir: &Path, args: &[&str]) -> String {
    stdout(&sayukiclus(dir, &dir.join("home"), args))
}

#[test]
fn pilot_and_review_screen_after_recomputing_the_whole_frequency_step() {
    for quantity in ["G", "E_or_G", "E"] {
        for pilot in [true, false] {
            let dir = temp_dir("vib-rescreen");
            let spec = frequency_pair(&dir, quantity, pilot);
            run_pair(&dir, &["go"]);
            fs::write(dir.join("job.toml"), spec.replace("298.15", "450")).unwrap();
            let expected = if pilot {
                run_pair(&dir, &["go"]);
                if quantity == "E" {
                    vec!["c001", "c002"]
                } else {
                    vec!["c002", "c001"]
                }
            } else {
                run_pair(&dir, &["drop", "c001", "--reason", "test"]);
                vec!["c002"]
            };
            let s = state(&dir);
            let step = &s["steps"][0];
            assert_eq!(
                step["kept"],
                serde_json::json!(expected),
                "{quantity} pilot={pilot}"
            );
            assert_eq!(
                s["final_result"]["entries"].as_array().unwrap().len(),
                expected.len()
            );
            for id in &expected {
                assert_eq!(step["results"][*id]["thermo"]["temperature"], 450.0);
            }
            run_pair(&dir, &["go"]);
            assert_eq!(state(&dir)["steps"][0]["kept"], step["kept"]);
            fs::remove_dir_all(dir).unwrap();
        }
    }
}

#[test]
fn automatic_advance_uses_both_batches_and_retains_their_screening_temperature() {
    let dir = temp_dir("auto-vib-screen");
    let spec = frequency_pair(&dir, "G", true)
        .replace("[route]", "[route]\nadvance='auto'")
        .replace(
            "[final]",
            "[[step]]\nname='sp'\nkind='sp'\nprogram='orca'\nkeep='all'\n[final]",
        )
        .replace("vib.E", "sp.E + vib.Gcorr");
    let file = dir.join("job.toml");
    fs::write(&file, &spec).unwrap();
    run_pair(&dir, &["go"]);
    let warm = spec.replace("298.15", "450");
    fs::write(&file, &warm).unwrap();
    run_pair(&dir, &["go"]);
    let first = state(&dir);
    assert_eq!(
        first["steps"][1]["inputs"],
        serde_json::json!(["c002", "c001"])
    );
    // A subsequent change can update final populations, but the set of
    // structures already sent to the single point was selected at 450 K.
    fs::write(&file, spec.replace("quantity=\"G\"", "quantity=\"E\"")).unwrap();
    run_pair(&dir, &["go"]);
    let after = state(&dir);
    assert_eq!(after["steps"][1]["inputs"], first["steps"][1]["inputs"]);
    assert_eq!(after["final_result"]["temperature"], 298.15);
    let report = report_data(&fs::read_to_string(dir.join("results/report.html")).unwrap());
    assert!(report["steps"][0]["keep"]
        .as_str()
        .unwrap()
        .contains("G at 450 K"));
    assert!(report["methods"].as_str().unwrap().contains("G at 450 K"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn go_repairs_a_legacy_no_g_drop_without_repeating_the_calculation() {
    let dir = temp_dir("legacy-no-g");
    frequency_pair(&dir, "G", false);
    run_pair(&dir, &["go"]);
    let expected = state(&dir);
    let mut stale = expected.clone();
    let step = &mut stale["steps"][0];
    step["kept"] = serde_json::json!(["c002"]);
    step["dropped"] = serde_json::json!({"c001": "no G at 298.15 K (G at 298.15 K)"});
    stale["final_result"]["entries"]
        .as_array_mut()
        .unwrap()
        .remove(0);
    fs::write(
        dir.join(".sayuki/state.json"),
        serde_json::to_vec(&stale).unwrap(),
    )
    .unwrap();
    fs::remove_file(dir.join("orca")).unwrap();
    run_pair(&dir, &["go"]);
    let repaired = state(&dir);
    assert_eq!(repaired["steps"][0]["kept"], expected["steps"][0]["kept"]);
    assert_eq!(
        repaired["final_result"]["entries"],
        expected["final_result"]["entries"]
    );
    fs::remove_dir_all(dir).unwrap();
}

// A structure without G at the job's conditions is left out once, in words that
// already name the quantity and temperature, and comes back when its G does.
#[test]
fn a_missing_g_is_named_once_and_selected_again_when_it_returns() {
    let dir = temp_dir("missing-g-reason");
    let spec = frequency_pair(&dir, "G", false);
    run_pair(&dir, &["go"]);
    let path = dir.join(".sayuki/vib/c001/run.log");
    let original = fs::read_to_string(&path).unwrap();
    fs::write(&path, original.replace("350.00 cm", "351.00 cm")).unwrap();
    fs::write(dir.join("job.toml"), spec.replace("298.15", "450")).unwrap();
    run_pair(&dir, &["go"]);
    let step = &state(&dir)["steps"][0];
    assert_eq!(step["kept"], serde_json::json!(["c002"]), "{step}");
    assert_eq!(step["dropped"]["c001"], "no G at 450 K");
    fs::write(&path, original).unwrap();
    run_pair(&dir, &["go"]);
    let step = &state(&dir)["steps"][0];
    assert_eq!(step["kept"].as_array().unwrap().len(), 2, "{step}");
    assert!(step["dropped"].as_object().is_none_or(|d| d.is_empty()));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn rebuilding_results_uses_the_recorded_selection_until_go() {
    let dir = temp_dir("recorded-selection");
    let spec = frequency_pair(&dir, "G", false);
    run_pair(&dir, &["go"]);
    let read = |file: &str| fs::read_to_string(dir.join("results").join(file)).unwrap();
    let before = report_data(&read("report.html"));
    let methods = read("methods.txt");
    let csv = read("summary.csv");
    let frames = sayuki_engine::xyz::read_xyz(dir.join("results/steps/1-vib.xyz"), None).unwrap();
    assert_eq!(frames[0].metadata["dE_kcal"], "0.628");
    assert_eq!(frames[1].metadata["dE_kcal"], "0.000");
    let edited = spec
        .replace("vib.E", "vib.G")
        .replace("preset=\"all\"", "preset=\"wide\"")
        .replace("keep=\"all\"", "keep=\"standard\"");
    fs::write(dir.join("job.toml"), &edited).unwrap();
    run_pair(&dir, &["results"]);
    let after = report_data(&read("report.html"));
    assert_eq!(after["selection"], before["selection"]);
    assert_eq!(after["steps"], before["steps"]);
    assert_eq!(after["methods"], before["methods"]);
    assert_eq!(read("summary.csv"), csv);
    assert_eq!(read("methods.txt"), methods);
    run_pair(&dir, &["go"]);
    let updated = report_data(&read("report.html"));
    assert_eq!(updated["selection"]["free_energy"], true);
    assert_eq!(updated["ensemble"][0]["id"], "c002");
    assert!(read("methods.txt").contains("kept with \"standard\""));
    fs::write(dir.join("job.toml"), edited.replace("298.15", "450")).unwrap();
    run_pair(&dir, &["results"]);
    assert_eq!(
        report_data(&read("report.html"))["selection"],
        updated["selection"]
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn legacy_log_without_a_digest_must_reproduce_the_old_corrections() {
    let dir = temp_dir("legacy-log-identity");
    let spec = frequency_pair(&dir, "E", false).replace("vib.E", "vib.G");
    fs::write(dir.join("job.toml"), &spec).unwrap();
    run_pair(&dir, &["go"]);
    let mut s = state(&dir);
    for map in ["units", "results"] {
        for unit in s["steps"][0][map].as_object_mut().unwrap().values_mut() {
            unit["thermo"].as_object_mut().unwrap().remove("log_sha256");
        }
    }
    fs::write(
        dir.join(".sayuki/state.json"),
        serde_json::to_vec(&s).unwrap(),
    )
    .unwrap();
    let path = dir.join(".sayuki/vib/c001/run.log");
    let original = fs::read_to_string(&path).unwrap();
    fs::write(&path, original.replace("350.00 cm", "351.00 cm")).unwrap();
    fs::write(
        dir.join("job.toml"),
        spec.replace("298.15", "450\nfreq_scale=0.95\nstandard_state='1M'"),
    )
    .unwrap();
    let message = run_pair(&dir, &["go"]);
    assert!(message.contains("does not reproduce"), "{message}");
    let latest = state(&dir);
    assert!(latest["final_result"]["incomplete"]["c001"].is_string());
    assert!(latest["steps"][0]["results"]["c002"]["thermo"]["log_sha256"].is_string());
    fs::write(&path, original).unwrap();
    run_pair(&dir, &["go"]);
    assert_eq!(
        state(&dir)["final_result"]["entries"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_replaced_frequency_log_cannot_supply_another_structures_correction() {
    let dir = temp_dir("vib-log-identity");
    let spec = frequency_pair(&dir, "E", false).replace("vib.E", "vib.G");
    fs::write(dir.join("job.toml"), &spec).unwrap();
    run_pair(&dir, &["go"]);
    let path = dir.join(".sayuki/vib/c001/run.log");
    let original = fs::read_to_string(&path).unwrap();
    let other = fs::read_to_string(dir.join(".sayuki/vib/c002/run.log")).unwrap();
    fs::write(dir.join("job.toml"), spec.replace("298.15", "450")).unwrap();
    for wrong in [&other, &other.replace("-149.9990", "-150.0000")] {
        fs::write(&path, wrong).unwrap();
        let message = run_pair(&dir, &["go"]);
        let s = state(&dir);
        assert!(
            s["final_result"]["incomplete"]["c001"].is_string(),
            "{message}"
        );
        assert_eq!(
            s["steps"][0]["results"]["c001"]["thermo"]["temperature"],
            298.15
        );
        assert_eq!(s["final_result"]["entries"][0]["id"], "c002");
    }
    // E can still be ranked. Do not publish a stale G in a side column or
    // copy the mismatched log as if it supported that result.
    let edited = spec.replace("298.15", "450");
    fs::write(dir.join("job.toml"), edited.replace("vib.G", "vib.E")).unwrap();
    run_pair(&dir, &["go"]);
    let csv = fs::read_to_string(dir.join("results/summary.csv")).unwrap();
    assert_eq!(csv.lines().nth(1).unwrap().split(',').nth(6), Some(""));
    let frames = sayuki_engine::xyz::read_xyz(dir.join("results/steps/1-vib.xyz"), None).unwrap();
    assert!(!frames[0].metadata.contains_key("G"));
    assert!(!dir.join("results/logs/01_c001_vib.log").exists());
    fs::write(dir.join("job.toml"), edited).unwrap();
    fs::write(&path, original).unwrap();
    run_pair(&dir, &["go"]);
    let s = state(&dir);
    assert_eq!(s["final_result"]["entries"].as_array().unwrap().len(), 2);
    for id in ["c001", "c002"] {
        let unit = &s["steps"][0]["results"][id];
        let t = &unit["thermo"];
        let residual = t["g"].as_f64().unwrap()
            - unit["energy_hartree"].as_f64().unwrap()
            - t["gcorr"].as_f64().unwrap();
        assert!(residual.abs() < 1e-10);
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
