mod common;

use common::{bin, temp_dir};
use sayuki_engine::xyz::read_xyz;
use std::fs;
use std::process::Command;

fn write_orca_freq_fixture(dir: &std::path::Path) {
    let outputs = dir.join("outputs");
    let frame_dir = dir.join(".sayukiclus/orca-freq/frame_000001");
    fs::create_dir_all(&outputs).unwrap();
    fs::create_dir_all(&frame_dir).unwrap();
    fs::write(
        outputs.join("isomers.orca-freq.xyz"),
        "3\nE=-76.000000\nO 0.000000 0.000000 0.000000\nH 0.000000 0.757000 0.586000\nH 0.000000 -0.757000 0.586000\n",
    )
    .unwrap();
    fs::write(
        frame_dir.join("run.log"),
        "FINAL SINGLE POINT ENERGY     -76.100000\nVIBRATIONAL FREQUENCIES\n-----------------------\n   0:        0.00 cm**-1\n   1:     1595.00 cm**-1\n   2:     3657.00 cm**-1\n   3:     3756.00 cm**-1\nNORMAL MODES\n",
    )
    .unwrap();
}

fn write_gaussian_freq_fixture(dir: &std::path::Path) {
    let outputs = dir.join("outputs");
    let frame_dir = dir.join(".sayukiclus/gaussian-freq/frame_000001");
    fs::create_dir_all(&outputs).unwrap();
    fs::create_dir_all(&frame_dir).unwrap();
    fs::write(
        outputs.join("isomers.gaussian-freq.xyz"),
        "3\nE=-76.000000\nO 0.000000 0.000000 0.000000\nH 0.000000 0.757000 0.586000\nH 0.000000 -0.757000 0.586000\n",
    )
    .unwrap();
    fs::write(
        frame_dir.join("run.log"),
        " SCF Done:  E(RB3LYP) =  -76.200000     A.U. after   10 cycles\n Harmonic frequencies (cm**-1)\n Frequencies --   -12.34   1595.00   3657.00\n Red. masses --     1.00      1.10      1.20\n Frequencies --   3756.00\n",
    )
    .unwrap();
}

#[test]
fn cli_thermo_orca_writes_free_energy_labels() {
    let dir = temp_dir("cli-thermo-orca");
    write_orca_freq_fixture(&dir);

    let dry_run = Command::new(bin())
        .current_dir(&dir)
        .args(["shermo", "orca", "--dry-run"])
        .output()
        .unwrap();
    assert!(dry_run.status.success());
    let stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(stdout.contains("Thermo source: ORCA RRHO"));
    assert!(stdout.contains("Dry run only"));
    assert!(!dir.join("outputs/isomers.free-energy.xyz").exists());

    let status = Command::new(bin())
        .current_dir(&dir)
        .args(["thermo", "orca", "-q"])
        .status()
        .unwrap();
    assert!(status.success());

    let keys = vec!["G".to_string()];
    let frames = read_xyz(dir.join("outputs/isomers.free-energy.xyz"), Some(&keys)).unwrap();
    assert_eq!(frames.len(), 1);
    assert!(frames[0].energy_hartree.unwrap() < -76.0);
    assert!(frames[0].metadata.contains_key("ZPE"));
    assert!(frames[0].metadata.contains_key("G"));
    assert!(frames[0].metadata.contains_key("Ucorr"));
    assert!(frames[0].metadata.contains_key("Hcorr"));
    assert!(frames[0].metadata.contains_key("Gcorr"));
    let number = |key: &str| frames[0].metadata[key].parse::<f64>().unwrap();
    assert_eq!(number("E"), -76.1);
    assert!((number("G") - number("E") - number("Gcorr")).abs() < 1e-10);
    assert_eq!(
        frames[0].metadata.get("freq_total").map(String::as_str),
        Some("4")
    );
    assert_eq!(
        frames[0].metadata.get("imag_freqs").map(String::as_str),
        Some("0")
    );
    assert_eq!(
        frames[0].metadata.get("thermo_source").map(String::as_str),
        Some("sayukiclus-thermo")
    );
    assert_eq!(
        frames[0].metadata.get("thermo_engine").map(String::as_str),
        Some("orca")
    );
    assert_eq!(
        frames[0].metadata.get("thermo_model").map(String::as_str),
        Some("rrho")
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_thermo_gaussian_writes_free_energy_labels() {
    let dir = temp_dir("cli-thermo-gaussian");
    write_gaussian_freq_fixture(&dir);

    let status = Command::new(bin())
        .current_dir(&dir)
        .args([
            "thermo",
            "gaussian",
            "-i",
            "outputs/isomers.gaussian-freq.xyz",
            "-o",
            "outputs/isomers.gaussian-free-energy.xyz",
            "--workdir",
            ".sayukiclus/gaussian-freq",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let keys = vec!["G".to_string()];
    let frames = read_xyz(
        dir.join("outputs/isomers.gaussian-free-energy.xyz"),
        Some(&keys),
    )
    .unwrap();
    assert_eq!(frames.len(), 1);
    assert!(frames[0].energy_hartree.unwrap() < -76.0);
    assert!(frames[0].metadata.contains_key("G"));
    assert_eq!(
        frames[0].metadata.get("imag_freqs").map(String::as_str),
        Some("1")
    );
    assert_eq!(
        frames[0].metadata.get("thermo_engine").map(String::as_str),
        Some("gaussian")
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_thermo_qrrho_writes_model_parameters() {
    let dir = temp_dir("cli-thermo-qrrho");
    write_orca_freq_fixture(&dir);

    let status = Command::new(bin())
        .current_dir(&dir)
        .args([
            "thermo",
            "orca",
            "--thermo-model",
            "qrrho",
            "--qrrho-cutoff",
            "120",
            "--qrrho-alpha",
            "4",
            "--standard-state",
            "1.5M",
            "-o",
            "outputs/isomers.qrrho.xyz",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let frames = read_xyz(dir.join("outputs/isomers.qrrho.xyz"), None).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(
        frames[0].metadata.get("thermo_model").map(String::as_str),
        Some("qrrho")
    );
    assert_eq!(
        frames[0].metadata.get("qrrho_cutoff").map(String::as_str),
        Some("120.000")
    );
    assert_eq!(
        frames[0].metadata.get("qrrho_freqs").map(String::as_str),
        Some("0")
    );
    assert_eq!(
        frames[0].metadata.get("standard_state").map(String::as_str),
        Some("molar")
    );
    assert_eq!(
        frames[0]
            .metadata
            .get("concentration_m")
            .map(String::as_str),
        Some("1.500000")
    );
    assert_eq!(
        frames[0]
            .metadata
            .get("standard_concentration_m")
            .map(String::as_str),
        Some("1.500000")
    );
    assert_eq!(
        frames[0]
            .metadata
            .get("standard_pressure_atm")
            .map(String::as_str),
        Some("1.000000")
    );
    assert_eq!(
        frames[0]
            .metadata
            .get("standard_state_reference")
            .map(String::as_str),
        Some("ideal-gas")
    );
    assert_eq!(
        frames[0]
            .metadata
            .get("standard_state_correction_model")
            .map(String::as_str),
        Some("ideal-gas-pressure-to-concentration")
    );
    assert!(frames[0]
        .metadata
        .get("standard_state_correction_kcal_mol")
        .and_then(|value| value.parse::<f64>().ok())
        .is_some_and(|value| value > 0.0));
    assert!(frames[0]
        .metadata
        .get("Gstdcorr")
        .and_then(|value| value.parse::<f64>().ok())
        .is_some_and(|value| value > 0.0));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_thermo_writes_independent_scale_metadata() {
    let dir = temp_dir("cli-thermo-independent-scales");
    write_orca_freq_fixture(&dir);

    let status = Command::new(bin())
        .current_dir(&dir)
        .args([
            "thermo",
            "orca",
            "--freq-scale",
            "0.5",
            "--zpe-scale",
            "0.9806",
            "--heat-scale",
            "1.0",
            "--entropy-scale",
            "1.0",
            "--cv-scale",
            "0.9",
            "-o",
            "outputs/isomers.scales.xyz",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let frames = read_xyz(dir.join("outputs/isomers.scales.xyz"), None).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(
        frames[0].metadata.get("freq_scale").map(String::as_str),
        Some("mixed")
    );
    assert_eq!(
        frames[0].metadata.get("zpe_scale").map(String::as_str),
        Some("0.980600")
    );
    assert_eq!(
        frames[0].metadata.get("heat_scale").map(String::as_str),
        Some("1.000000")
    );
    assert_eq!(
        frames[0].metadata.get("entropy_scale").map(String::as_str),
        Some("1.000000")
    );
    assert_eq!(
        frames[0].metadata.get("cv_scale").map(String::as_str),
        Some("0.900000")
    );

    let _ = fs::remove_dir_all(dir);
}

fn write_import_fixture(dir: &std::path::Path) {
    fs::write(
        dir.join("isomers.xyz"),
        "2\nE=-1.000000 label=a\nH 0 0 0\nH 0 0 0.74\n2\nE=-0.900000 label=b\nH 0 0 0\nH 0 0 0.90\n",
    )
    .unwrap();
}

#[test]
fn cli_thermo_import_csv_and_isostat_use_imported_g() {
    let dir = temp_dir("cli-thermo-import");
    write_import_fixture(&dir);
    fs::write(
        dir.join("results.csv"),
        "frame,G\n1,-1.010000\n2,-1.200000\n",
    )
    .unwrap();

    let dry_run = Command::new(bin())
        .current_dir(&dir)
        .args([
            "thermo",
            "import",
            "-i",
            "isomers.xyz",
            "-o",
            "isomers.gibbs.xyz",
            "--table",
            "results.csv",
            "--energy-key",
            "G",
            "--dry-run",
        ])
        .output()
        .unwrap();
    assert!(dry_run.status.success());
    assert!(String::from_utf8_lossy(&dry_run.stdout).contains("Thermo import"));
    assert!(!dir.join("isomers.gibbs.xyz").exists());

    let status = Command::new(bin())
        .current_dir(&dir)
        .args([
            "thermo",
            "import",
            "-i",
            "isomers.xyz",
            "-o",
            "isomers.gibbs.xyz",
            "--table",
            "results.csv",
            "--energy-key",
            "G",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let keys = vec!["G".to_string()];
    let frames = read_xyz(dir.join("isomers.gibbs.xyz"), Some(&keys)).unwrap();
    assert_eq!(frames.len(), 2);
    assert_eq!(
        frames[0].metadata.get("E").map(String::as_str),
        Some("-1.000000")
    );
    assert_eq!(
        frames[0].metadata.get("G").map(String::as_str),
        Some("-1.010000000000")
    );
    assert_eq!(
        frames[0].metadata.get("thermo_source").map(String::as_str),
        Some("external-import")
    );
    assert_eq!(frames[1].energy_hartree, Some(-1.2));

    let status = Command::new(bin())
        .current_dir(&dir)
        .args([
            "isostat",
            "-i",
            "isomers.gibbs.xyz",
            "-o",
            "cluster.gibbs.xyz",
            "--energy-key",
            "G",
            "--report",
            "gibbs-report.txt",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let cluster = read_xyz(dir.join("cluster.gibbs.xyz"), None).unwrap();
    assert_eq!(cluster[0].energy_hartree, Some(-1.2));
    let report = fs::read_to_string(dir.join("gibbs-report.txt")).unwrap();
    assert!(report.contains("energy_keys: G"));
    assert!(report.contains("thermo_source: external-import"));

    fs::write(
        dir.join("results.tsv"),
        "frame\tH\n1\t-0.990000\n2\t-1.100000\n",
    )
    .unwrap();
    let status = Command::new(bin())
        .current_dir(&dir)
        .args([
            "shermo",
            "import",
            "-i",
            "isomers.xyz",
            "-o",
            "isomers.enthalpy.xyz",
            "--table",
            "results.tsv",
            "--energy-key",
            "H",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let keys = vec!["H".to_string()];
    let frames = read_xyz(dir.join("isomers.enthalpy.xyz"), Some(&keys)).unwrap();
    assert_eq!(
        frames[0].metadata.get("H").map(String::as_str),
        Some("-0.990000000000")
    );
    assert_eq!(frames[1].energy_hartree, Some(-1.1));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn isostat_reimport_changes_the_minimum_and_keeps_the_quoted_provenance() {
    let dir = temp_dir("thermo-reimport");
    let run = |args: &[&str]| {
        let out = Command::new(bin())
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    };
    let pair = "2\n0 1 G=-1.0 T=298.15\nH 0 0 0\nH 0 0 0.74\n2\n0 1 G=-0.999 T=298.15\nH 0 0 0\nH 0 0 1.80\n";
    fs::write(dir.join("input.xyz"), pair).unwrap();
    fs::write(dir.join("g.csv"), "G\n-1.0\n-1.001\n").unwrap();
    run(&[
        "isostat",
        "-i",
        "input.xyz",
        "-o",
        "rank.xyz",
        "--mode",
        "cregen",
    ]);
    run(&[
        "thermo", "import", "-i", "rank.xyz", "--table", "g.csv", "-o", "new.xyz",
    ]);
    let report = run(&["thermo", "ensemble", "-i", "new.xyz"]);
    assert!(report.contains("minimum_frame: 2"), "{report}");
    assert!(report.contains("0.74252131"), "{report}");
    let frames = read_xyz(dir.join("new.xyz"), None).unwrap();
    assert_eq!(
        frames[1].metadata["original_comment"],
        "0 1 G=-0.999 T=298.15"
    );
    assert!(!frames[1].comment.contains("G = "));
    assert!(!frames[1].comment.contains("a.u."));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cli_thermo_import_aligns_table_by_source_frame() {
    let dir = temp_dir("cli-thermo-import-source-frame");
    fs::write(
        dir.join("isomers.xyz"),
        "2\nE=-0.900000 source_frame=2 label=b\nH 0 0 0\nH 0 0 0.90\n2\nE=-1.000000 source_frame=1 label=a\nH 0 0 0\nH 0 0 0.74\n",
    )
    .unwrap();
    fs::write(
        dir.join("results.csv"),
        "source_frame,G\n1,-1.010000\n2,-1.200000\n3,-0.500000\n",
    )
    .unwrap();

    let status = Command::new(bin())
        .current_dir(&dir)
        .args([
            "thermo",
            "import",
            "-i",
            "isomers.xyz",
            "-o",
            "isomers.gibbs.xyz",
            "--table",
            "results.csv",
            "--energy-key",
            "G",
            "--source-frame",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let keys = vec!["G".to_string()];
    let frames = read_xyz(dir.join("isomers.gibbs.xyz"), Some(&keys)).unwrap();
    assert_eq!(frames.len(), 2);
    assert_eq!(
        frames[0].metadata.get("source_frame").map(String::as_str),
        Some("2")
    );
    assert_eq!(frames[0].energy_hartree, Some(-1.2));
    assert_eq!(frames[1].energy_hartree, Some(-1.01));

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "thermo",
            "import",
            "-i",
            "isomers.xyz",
            "--table",
            "results.csv",
            "--energy-key",
            "G",
            "--align-by",
            "label",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("alignment column"));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_thermo_combine_sp_energy_and_frequency_correction() {
    let dir = temp_dir("cli-thermo-combine");
    fs::write(
        dir.join("orca-sp.xyz"),
        "2\nE=-100.000000 label=a\nH 0 0 0\nH 0 0 0.74\n2\nE=-99.950000 label=b\nH 0 0 0\nH 0 0 0.90\n",
    )
    .unwrap();
    fs::write(
        dir.join("gaussian-thermo.xyz"),
        "2\nE=-100.100000 Gcorr=0.010000 G=-100.090000 thermo_source=sayukiclus-thermo thermo_engine=gaussian thermo_model=qrrho T=298.15 imag_freqs=0 symmetry_number=2 symmetry_source=log\nH 0 0 0\nH 0 0 0.74\n2\nE=-99.990000 Gcorr=-0.100000 G=-100.090000 thermo_source=sayukiclus-thermo thermo_engine=gaussian thermo_model=qrrho T=298.15 imag_freqs=0\nH 0 0 0\nH 0 0 0.90\n",
    )
    .unwrap();

    let dry_run = Command::new(bin())
        .current_dir(&dir)
        .args([
            "thermo",
            "combine",
            "-i",
            "orca-sp.xyz",
            "--corrections",
            "gaussian-thermo.xyz",
            "-o",
            "final-g.xyz",
            "--dry-run",
        ])
        .output()
        .unwrap();
    assert!(dry_run.status.success());
    assert!(String::from_utf8_lossy(&dry_run.stdout).contains("Thermo combine"));
    assert!(!dir.join("final-g.xyz").exists());

    let status = Command::new(bin())
        .current_dir(&dir)
        .args([
            "thermo",
            "combine",
            "-i",
            "orca-sp.xyz",
            "--corrections",
            "gaussian-thermo.xyz",
            "-o",
            "final-g.xyz",
            "--sp-method-label",
            "E_ORCA(wB97M-V/def2-TZVPP/SMD-DCM)",
            "--correction-method-label",
            "Gcorr_Gaussian(PBE0-D3BJ/6-31G(d,p)/IEFPCM-DCM)",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let keys = vec!["G".to_string()];
    let frames = read_xyz(dir.join("final-g.xyz"), Some(&keys)).unwrap();
    assert_eq!(frames.len(), 2);
    assert_eq!(
        frames[0].metadata.get("E").map(String::as_str),
        Some("-100.000000")
    );
    assert_eq!(
        frames[0].metadata.get("Gcorr").map(String::as_str),
        Some("0.010000000000")
    );
    assert_eq!(
        frames[0].metadata.get("G").map(String::as_str),
        Some("-99.990000000000")
    );
    assert_eq!(
        frames[0].metadata.get("thermo_source").map(String::as_str),
        Some("sp-thermo-combine")
    );
    assert_eq!(
        frames[0]
            .metadata
            .get("thermo_output_key")
            .map(String::as_str),
        Some("G")
    );
    assert_eq!(
        frames[0].metadata.get("thermo_formula").map(String::as_str),
        Some("G=E+Gcorr")
    );
    assert_eq!(
        frames[0]
            .metadata
            .get("thermo_sp_label")
            .map(String::as_str),
        Some("E_ORCA(wB97M-V/def2-TZVPP/SMD-DCM)")
    );
    assert_eq!(
        frames[0]
            .metadata
            .get("thermo_correction_label")
            .map(String::as_str),
        Some("Gcorr_Gaussian(PBE0-D3BJ/6-31G(d,p)/IEFPCM-DCM)")
    );
    assert_eq!(
        frames[0]
            .metadata
            .get("symmetry_number")
            .map(String::as_str),
        Some("2")
    );
    assert_eq!(
        frames[0]
            .metadata
            .get("symmetry_source")
            .map(String::as_str),
        Some("log")
    );
    assert_eq!(
        frames[0]
            .metadata
            .get("thermo_formula_detail")
            .map(String::as_str),
        Some(
            "G=E_ORCA(wB97M-V/def2-TZVPP/SMD-DCM)+Gcorr_Gaussian(PBE0-D3BJ/6-31G(d,p)/IEFPCM-DCM)"
        )
    );
    assert_eq!(
        frames[0]
            .metadata
            .get("thermo_correction_engine")
            .map(String::as_str),
        Some("gaussian")
    );
    assert_eq!(frames[1].energy_hartree, Some(-100.05));

    let status = Command::new(bin())
        .current_dir(&dir)
        .args([
            "isostat",
            "-i",
            "final-g.xyz",
            "-o",
            "cluster.final-g.xyz",
            "--energy-key",
            "G",
            "--report",
            "final-g-report.txt",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let cluster = read_xyz(dir.join("cluster.final-g.xyz"), None).unwrap();
    assert_eq!(cluster[0].energy_hartree, Some(-100.05));
    let report = fs::read_to_string(dir.join("final-g-report.txt")).unwrap();
    assert!(report.contains("energy_keys: G"));
    assert!(report.contains("thermo_source: sp-thermo-combine"));
    assert!(report.contains("thermo_formula: G=E+Gcorr"));
    assert!(report.contains("thermo_formula_detail: G=E_ORCA(wB97M-V/def2-TZVPP/SMD-DCM)+Gcorr_Gaussian(PBE0-D3BJ/6-31G(d,p)/IEFPCM-DCM)"));
    assert!(report.contains("thermo_correction_engine: gaussian"));

    fs::write(
        dir.join("short-thermo.xyz"),
        "2\nGcorr=0.0\nH 0 0 0\nH 0 0 0.74\n",
    )
    .unwrap();
    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "thermo",
            "combine",
            "-i",
            "orca-sp.xyz",
            "--corrections",
            "short-thermo.xyz",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("corrections have 1 frame"));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_thermo_combine_aligns_corrections_by_source_frame() {
    let dir = temp_dir("cli-thermo-combine-source-frame");
    fs::write(
        dir.join("orca-sp.xyz"),
        "2\nE=-99.950000 source_frame=2 label=b\nH 0 0 0\nH 0 0 0.90\n2\nE=-100.000000 source_frame=1 label=a\nH 0 0 0\nH 0 0 0.74\n",
    )
    .unwrap();
    fs::write(
        dir.join("gaussian-thermo.xyz"),
        "2\nsource_frame=1 Gcorr=0.010000 thermo_source=sayukiclus-thermo thermo_engine=gaussian\nH 0 0 0\nH 0 0 0.74\n2\nsource_frame=2 Gcorr=-0.100000 thermo_source=sayukiclus-thermo thermo_engine=gaussian\nH 0 0 0\nH 0 0 0.90\n2\nsource_frame=3 Gcorr=0.500000 thermo_source=sayukiclus-thermo thermo_engine=gaussian\nH 0 0 0\nH 0 0 1.10\n",
    )
    .unwrap();

    let status = Command::new(bin())
        .current_dir(&dir)
        .args([
            "thermo",
            "combine",
            "-i",
            "orca-sp.xyz",
            "--corrections",
            "gaussian-thermo.xyz",
            "-o",
            "final-g.xyz",
            "--source-frame",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let keys = vec!["G".to_string()];
    let frames = read_xyz(dir.join("final-g.xyz"), Some(&keys)).unwrap();
    assert_eq!(frames.len(), 2);
    assert_eq!(
        frames[0].metadata.get("source_frame").map(String::as_str),
        Some("2")
    );
    assert_eq!(
        frames[0].metadata.get("Gcorr").map(String::as_str),
        Some("-0.100000000000")
    );
    assert_eq!(frames[0].energy_hartree, Some(-100.05));
    assert_eq!(frames[1].energy_hartree, Some(-99.99));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_thermo_ensemble_writes_boltzmann_report() {
    let dir = temp_dir("cli-thermo-ensemble");
    fs::write(
        dir.join("final-g.xyz"),
        "2\nG=-100.000000 label=a\nH 0 0 0\nH 0 0 0.74\n2\nG=-99.999000 label=b\nH 0 0 0\nH 0 0 0.90\n2\nG=-99.990000 label=c\nH 0 0 0\nH 0 0 1.10\n",
    )
    .unwrap();

    let stdout = Command::new(bin())
        .current_dir(&dir)
        .args([
            "thermo",
            "ensemble",
            "-i",
            "final-g.xyz",
            "--energy-key",
            "G",
            "--report",
            "ensemble.txt",
        ])
        .output()
        .unwrap();
    assert!(stdout.status.success());
    let stdout_text = String::from_utf8_lossy(&stdout.stdout);
    assert!(stdout_text.contains("Thermo ensemble"));
    assert!(stdout_text.contains("Wrote ensemble.txt"));

    let report = fs::read_to_string(dir.join("ensemble.txt")).unwrap();
    assert!(report.contains("SayukiClus Thermo Ensemble Report"));
    assert!(report.contains("energy_key: G"));
    assert!(report.contains("minimum_frame: 1"));
    assert!(report.contains("ensemble_free_energy_delta_kcal_mol"));
    assert!(report.contains("frame energy_hartree relative_kcal_mol boltzmann_weight"));
    assert!(report.contains("1 -100.000000000000 0.000000"));
    assert!(report.contains("3 -99.990000000000 6.275095"));

    let stdout = Command::new(bin())
        .current_dir(&dir)
        .args(["thermo", "ensemble", "-i", "final-g.xyz", "--dry-run"])
        .output()
        .unwrap();
    assert!(stdout.status.success());
    assert!(String::from_utf8_lossy(&stdout.stdout).contains("Dry run only"));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_thermo_ensemble_rejects_missing_energy_key() {
    let dir = temp_dir("cli-thermo-ensemble-missing-key");
    fs::write(
        dir.join("final-g.xyz"),
        "2\nE=-100.000000\nH 0 0 0\nH 0 0 0.74\n",
    )
    .unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "thermo",
            "ensemble",
            "-i",
            "final-g.xyz",
            "--energy-key",
            "G",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("has no numeric 'G'"));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_thermo_import_rejects_bad_table_shape_and_values() {
    let dir = temp_dir("cli-thermo-import-errors");
    write_import_fixture(&dir);

    fs::write(dir.join("short.csv"), "G\n-1.0\n").unwrap();
    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "thermo",
            "import",
            "-i",
            "isomers.xyz",
            "--table",
            "short.csv",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("table has 1 row"));

    fs::write(dir.join("bad.csv"), "G\nnot-a-number\n-1.2\n").unwrap();
    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "thermo",
            "import",
            "-i",
            "isomers.xyz",
            "--table",
            "bad.csv",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("value is not a number"));

    fs::write(dir.join("missing.csv"), "H\n-1.0\n-1.2\n").unwrap();
    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "thermo",
            "import",
            "-i",
            "isomers.xyz",
            "--table",
            "missing.csv",
            "--energy-key",
            "G",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("has no 'G' column"));

    let _ = fs::remove_dir_all(dir);
}

// A Gaussian frequency job without an optimization: no orientation table, so `run`
// collects each frame from its input geometry. The lowest mode differs by frame
// directory, which makes the log a frame was paired with visible in its ZPE.
const GAUSSIAN_FREQ_BY_FRAME: &str = r#"#!/bin/sh
cat >/dev/null
low=1595.00
case "$PWD" in *frame_000002) low=900.00;; esac
echo ' SCF Done:  E(RHF) =  -76.200000     A.U. after   10 cycles'
echo ' Harmonic frequencies (cm**-1)'
echo " Frequencies --  $low   3657.00   3756.00"
echo ' Normal termination of Gaussian'
"#;

const WATER_A: &str =
    "O 0.000000 0.000000 0.000000\nH 0.000000 0.757000 0.586000\nH 0.000000 -0.757000 0.586000\n";
const WATER_B: &str =
    "O 0.000000 0.000000 0.000000\nH 0.000000 0.800000 0.550000\nH 0.000000 -0.800000 0.550000\n";

fn zpe(frame: &sayuki_engine::xyz::Frame) -> f64 {
    frame.metadata["ZPE"].parse().unwrap()
}

// The standard route renumbers structures before the Gaussian stage: `isostat`
// after CREST writes `source_frame` as the position in the sampled ensemble and
// drops duplicates, and `run` keeps that value. Thermo used to read it as the
// Gaussian frame number, so it opened frame_000005 here, or another conformer's
// log whenever that number existed.
#[test]
fn thermo_reads_the_log_of_the_run_frame_not_the_source_frame() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("cli-thermo-run-frame");
    let g16 = dir.join("fake-g16");
    fs::write(&g16, GAUSSIAN_FREQ_BY_FRAME).unwrap();
    fs::set_permissions(&g16, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        dir.join("screened.xyz"),
        format!("3\nEnergy = -5.07 a.u. source_frame = 5\n{WATER_A}3\nEnergy = -5.06 a.u. source_frame = 9\n{WATER_B}"),
    )
    .unwrap();

    let run = Command::new(bin())
        .current_dir(&dir)
        .args([
            "dev",
            "run",
            "-i",
            "screened.xyz",
            "-o",
            "isomers.xyz",
            "--workdir",
            "work",
        ])
        .args(["--backend", "gaussian", "--gaussian-route", "HF/3-21G Freq"])
        .arg("--gaussian-bin")
        .arg(&g16)
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let collected = fs::read_to_string(dir.join("isomers.xyz")).unwrap();
    assert!(
        collected.contains("source_frame=5 run_frame=1"),
        "{collected}"
    );
    assert!(
        collected.contains("source_frame=9 run_frame=2"),
        "{collected}"
    );

    let thermo = Command::new(bin())
        .current_dir(&dir)
        .args([
            "thermo",
            "gaussian",
            "-i",
            "isomers.xyz",
            "-o",
            "thermo.xyz",
        ])
        .args(["--workdir", "work", "-q"])
        .output()
        .unwrap();
    assert!(
        thermo.status.success(),
        "{}",
        String::from_utf8_lossy(&thermo.stderr)
    );
    let frames = read_xyz(dir.join("thermo.xyz"), None).unwrap();
    assert!(
        zpe(&frames[1]) < zpe(&frames[0]),
        "frame 2 read frame 1's log"
    );
    // The provenance later stages align by is left as it was.
    assert_eq!(frames[1].metadata["source_frame"], "9");
    let _ = fs::remove_dir_all(dir);
}

// Files collected before `run_frame` existed carry only `source_frame`. When the
// directory it names holds another structure, the frame directory that holds this
// one is used, so an older project is not read wrongly or stopped.
#[test]
fn thermo_finds_the_frame_directory_by_its_coordinates() {
    let dir = temp_dir("cli-thermo-find-frame");
    for (index, (atoms, low)) in [(WATER_A, "1595.00"), (WATER_B, "900.00")]
        .iter()
        .enumerate()
    {
        let frame_dir = dir.join(format!("work/frame_{:06}", index + 1));
        fs::create_dir_all(&frame_dir).unwrap();
        fs::write(frame_dir.join("input.xyz"), format!("3\n\n{atoms}")).unwrap();
        fs::write(
            frame_dir.join("run.log"),
            format!(" SCF Done:  E(RHF) =  -76.200000     A.U. after   10 cycles\n Harmonic frequencies (cm**-1)\n Frequencies --  {low}   3657.00   3756.00\n Normal termination of Gaussian\n"),
        )
        .unwrap();
    }
    // Each frame names the other's directory.
    fs::write(
        dir.join("isomers.xyz"),
        format!("3\nE=-76.2 source_frame=2\n{WATER_A}3\nE=-76.2 source_frame=1\n{WATER_B}"),
    )
    .unwrap();

    let thermo = Command::new(bin())
        .current_dir(&dir)
        .args([
            "thermo",
            "gaussian",
            "-i",
            "isomers.xyz",
            "-o",
            "thermo.xyz",
        ])
        .args(["--workdir", "work", "-q"])
        .output()
        .unwrap();
    assert!(
        thermo.status.success(),
        "{}",
        String::from_utf8_lossy(&thermo.stderr)
    );
    let frames = read_xyz(dir.join("thermo.xyz"), None).unwrap();
    assert!(
        zpe(&frames[1]) < zpe(&frames[0]),
        "frames were paired with each other's logs"
    );

    // A structure that no frame directory holds stops thermo instead of borrowing
    // a log.
    fs::write(
        dir.join("stranger.xyz"),
        "3\nE=-76.2 source_frame=1\nO 0 0 0\nH 0 0.9 0.4\nH 0 -0.9 0.4\n",
    )
    .unwrap();
    let thermo = Command::new(bin())
        .current_dir(&dir)
        .args([
            "thermo",
            "gaussian",
            "-i",
            "stranger.xyz",
            "-o",
            "stranger.out.xyz",
        ])
        .args(["--workdir", "work", "-q"])
        .output()
        .unwrap();
    assert!(!thermo.status.success());
    let stderr = String::from_utf8_lossy(&thermo.stderr);
    assert!(stderr.contains("no frame directory"), "{stderr}");
    assert!(!dir.join("stranger.out.xyz").exists());
    let _ = fs::remove_dir_all(dir);
}
