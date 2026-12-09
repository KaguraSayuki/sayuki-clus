//! Release gate 4: reference data measured on the 1.0.0-rc.1 candidate, kept as
//! golden tests. `tests/fixtures/rc1-reference/README.md` says how each file was
//! made: CREST 3.0.2 GFN-FF rotamer ensembles with CREGEN's own counts, and five
//! Gaussian HF/3-21G frequency excerpts with Shermo 2.6's qRRHO numbers.
//!
//! The CREGEN test pins what `isostat --mode cregen` gives today (dopamine: 50
//! clusters against CREGEN's 40, which groups rotamers in a pass of its own), the
//! lowest energy, and the order. A change to the duplicate rules that moves a count
//! should update `reference.csv` in the same commit and say why. The Shermo test
//! allows 0.01 kcal/mol on each energy and on T|dS|. Neither needs a scheduler or
//! a chemistry program.

mod common;

use common::{bin, temp_dir};
use sayuki_engine::xyz::read_xyz;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const KCAL_PER_HARTREE: f64 = 627.509_474;

fn fixtures(kind: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/rc1-reference")
        .join(kind)
}

fn run(args: &[&str], case: &str) {
    let output = Command::new(bin()).args(args).output().unwrap();
    assert!(
        output.status.success(),
        "{case}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn isostat_preserves_the_measured_cregen_comparison() {
    let fixtures = fixtures("crest");
    let output_dir = temp_dir("rc1-cregen-reference");
    let report = output_dir.join("isostat.txt");
    let output = output_dir.join("isostat.xyz");
    let table = fs::read_to_string(fixtures.join("reference.csv")).unwrap();
    for row in table.lines().skip(1) {
        let [case, input_frames, cregen_count, isostat_count, minimum]: [&str; 5] =
            row.split(',').collect::<Vec<_>>().try_into().unwrap();
        let input = fixtures.join(format!("{case}.xyz"));
        let cregen_energies =
            fs::read_to_string(fixtures.join(format!("{case}.cregen-energies.txt"))).unwrap();
        assert_eq!(
            cregen_energies.lines().count(),
            cregen_count.parse::<usize>().unwrap(),
            "{case}: CREGEN reference count"
        );

        run(
            &[
                "isostat",
                "--mode",
                "cregen",
                "--energy-key",
                "E",
                "--energy-window",
                "6.0",
                "--energy-thresh",
                "0.05",
                "--rmsd-thresh",
                "0.125",
                "--rot-thresh",
                "0.01",
                "-i",
                input.to_str().unwrap(),
                "-o",
                output.to_str().unwrap(),
                "--report",
                report.to_str().unwrap(),
            ],
            case,
        );
        let report_text = fs::read_to_string(&report).unwrap();
        assert!(
            report_text
                .lines()
                .any(|line| line == format!("input_frames: {input_frames}")),
            "{case}: input frame count"
        );
        let frames = read_xyz(&output, None).unwrap();
        assert_eq!(
            frames.len(),
            isostat_count.parse::<usize>().unwrap(),
            "{case}"
        );
        let energies: Vec<_> = frames
            .iter()
            .map(|frame| frame.energy_hartree.expect("electronic energy"))
            .collect();
        assert!(
            energies.windows(2).all(|pair| pair[0] <= pair[1]),
            "{case}: representatives are not sorted by energy"
        );
        assert!(
            (energies[0] - minimum.parse::<f64>().unwrap()).abs() < 1e-8,
            "{case}: minimum energy differs from CREGEN"
        );
    }
    fs::remove_dir_all(output_dir).unwrap();
}

#[test]
fn gaussian_qrrho_matches_shermo_on_five_frequency_logs() {
    let fixtures = fixtures("thermo");
    let output_dir = temp_dir("rc1-shermo-reference");
    let output = output_dir.join("thermo.xyz");
    let table = fs::read_to_string(fixtures.join("reference.csv")).unwrap();
    let fields = ["ZPE", "Ucorr", "Hcorr", "Gcorr", "G", "S"];
    let mut count = 0;
    for row in table.lines().skip(1) {
        let mut values = row.split(',');
        let case = values.next().unwrap();
        let modes = values.next().unwrap();
        let input = fixtures.join(format!("{case}.xyz"));
        let log = fixtures.join(format!("{case}.gaussian.txt"));
        run(
            &[
                "thermo",
                "gaussian",
                "--thermo-model",
                "qrrho",
                "--qrrho-cutoff",
                "100",
                "--symmetry",
                "1",
                "--temperature",
                "298.15",
                "--pressure",
                "1",
                "--log-pattern",
                log.to_str().unwrap(),
                "-i",
                input.to_str().unwrap(),
                "-o",
                output.to_str().unwrap(),
            ],
            case,
        );
        let frames = read_xyz(&output, None).unwrap();
        assert_eq!(frames.len(), 1, "{case}");
        let metadata = &frames[0].metadata;
        assert_eq!(metadata["freq_used"], modes, "{case}: mode count");
        assert_eq!(metadata["imag_freqs"], "0", "{case}");
        for field in fields {
            let reference = values.next().unwrap().parse::<f64>().unwrap();
            let actual = metadata[field].parse::<f64>().unwrap();
            let delta = (actual - reference).abs();
            let kcal_delta = if field == "S" {
                delta * 298.15 / 4184.0
            } else {
                delta * KCAL_PER_HARTREE
            };
            assert!(kcal_delta < 0.01, "{case} {field}: {kcal_delta} kcal/mol");
        }
        assert!(values.next().is_none(), "{case}: extra reference columns");
        count += 1;
    }
    assert_eq!(count, 5);
    fs::remove_dir_all(output_dir).unwrap();
}
