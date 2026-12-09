//! Real ORCA 7.0.0 logs, read as the job model reads them (Plan.md, phase O7).
//! `tests/fixtures/orca7/README.md` says how they were made: `scripts/orca-check.sh`
//! on a cluster node, each output trimmed to the lines the readers look for.
//!
//! Each case runs `sayukiclus dev evidence` with the case's own input as the
//! structure the calculation was given, and checks the verdict, the state the
//! gate gives, the stability verdict, the final energy, and a piece of the
//! reason, against `expected.csv`. A reader change that moves one of these is a
//! change in what SayukiClus does with ORCA 7: update the table in the same
//! commit and say why. No ORCA is needed.

mod common;

use common::bin;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const KCAL_PER_HARTREE: f64 = 627.509_474;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/orca7")
}

fn evidence(case: &str, task: &str, multiplicity: &str) -> String {
    let dir = fixtures();
    let output = Command::new(bin())
        .args(["dev", "evidence"])
        .arg(dir.join(format!("{case}.out")))
        .args(["--program", "orca", "--task", task])
        .args(["--multiplicity", multiplicity])
        .arg("--input")
        .arg(dir.join(format!("{case}.inp")))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{case}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

// The value after `name: ` on its own line of the report.
fn field<'a>(report: &'a str, name: &str) -> &'a str {
    let prefix = format!("{name}: ");
    report
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .unwrap_or_else(|| panic!("no {name} line in\n{report}"))
}

// The first word of a field, such as `failed` of `failed (ORCA log: ...)`.
fn word<'a>(report: &'a str, name: &str) -> &'a str {
    field(report, name)
        .split_whitespace()
        .next()
        .unwrap_or_default()
}

#[test]
fn orca_7_logs_read_as_recorded() {
    let table = fs::read_to_string(fixtures().join("expected.csv")).unwrap();
    let mut cases = 0;
    for line in table.lines().skip(1) {
        let columns = line.splitn(8, ',').collect::<Vec<_>>();
        let [case, task, multiplicity, verdict, state, stability, energy, reason] = columns[..]
        else {
            panic!("bad row {line}");
        };
        let report = evidence(case, task, multiplicity);
        assert_eq!(word(&report, "verdict"), verdict, "{case}:\n{report}");
        assert_eq!(word(&report, "state"), state, "{case}:\n{report}");
        assert_eq!(field(&report, "stability"), stability, "{case}:\n{report}");
        match energy {
            "none" => assert_eq!(field(&report, "energy"), "none", "{case}"),
            value => {
                let expected = value.parse::<f64>().unwrap();
                let read = field(&report, "energy")
                    .trim_end_matches(" Eh")
                    .parse::<f64>()
                    .unwrap();
                assert!((read - expected).abs() < 1e-9, "{case}: {read} {expected}");
            }
        }
        assert!(
            field(&report, "state").contains(reason),
            "{case}: no {reason:?} in\n{report}"
        );
        cases += 1;
    }
    assert_eq!(cases, 16);
}

// ORCA 7.0.0 prints its own qRRHO thermochemistry at 298.15 K and 1 atm, the
// job model's default [thermo]; the two must agree within 0.01 kcal/mol.
#[test]
fn orca_7_thermochemistry_agrees_with_orca_s_own() {
    let report = evidence("optfreq", "optfreq", "1");
    let thermo = field(&report, "thermo (qRRHO, 298.15 K, 1 atm)");
    let number_after = |text: &str, key: &str| -> f64 {
        text.split_once(key)
            .and_then(|(_, rest)| rest.split_whitespace().next())
            .and_then(|value| value.parse().ok())
            .unwrap_or_else(|| panic!("no {key} in {text}"))
    };
    let zpe = number_after(thermo, "ZPE ");
    let gcorr = number_after(thermo, "Gcorr ");
    assert!(thermo.ends_with("symmetry number 2 (log)"), "{thermo}");

    let log = fs::read_to_string(fixtures().join("optfreq.out")).unwrap();
    let orca = |key: &str| number_after(&log, key);
    let orca_zpe = orca("Zero point energy                ...");
    let orca_gcorr = orca("G-E(el)                           ...");
    assert!(
        (zpe - orca_zpe).abs() * KCAL_PER_HARTREE < 0.01,
        "{zpe} {orca_zpe}"
    );
    assert!(
        (gcorr - orca_gcorr).abs() * KCAL_PER_HARTREE < 0.01,
        "{gcorr} {orca_gcorr}"
    );
}

#[cfg(unix)]
#[test]
fn check_script_keeps_each_run_and_its_archive_together() {
    use common::job::write_program;
    let dir = common::temp_dir("orca-check-script");
    write_program(
        &dir.join("orca"),
        "#!/bin/sh\necho 'Program Version stub'\nexit 55\n",
    );
    let path = std::env::join_paths(
        std::iter::once(dir.clone())
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let run = |args: &[&str]| {
        Command::new("sh")
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/orca-check.sh"))
            .args(args)
            .current_dir(&dir)
            .env("PATH", &path)
            .env("SAYUKICLUS", "false")
            .output()
            .unwrap()
    };
    let first = run(&["--goat", "first"]);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert_eq!(
        fs::read_to_string(dir.join("first/goat/exit_code"))
            .unwrap()
            .trim(),
        "55"
    );
    let original = fs::read(dir.join("first.tar.gz")).unwrap();
    assert!(!run(&["first"]).status.success());
    assert_eq!(fs::read(dir.join("first.tar.gz")).unwrap(), original);

    for tool in ["tar", "find"] {
        let stub = dir.join(tool);
        write_program(&stub, "#!/bin/sh\nexit 17\n");
        let name = format!("failed-{tool}");
        let failed = run(&[&name]);
        assert!(!failed.status.success());
        assert!(!String::from_utf8_lossy(&failed.stdout).contains("packed "));
        assert!(!dir.join(format!("{name}.tar.gz")).exists());
        assert!(dir.join(name).join("sp/sp.out").is_file());
        fs::remove_file(stub).unwrap();
    }
    fs::remove_dir_all(dir).unwrap();
}
