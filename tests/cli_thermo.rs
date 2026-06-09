mod common;

use common::{bin, temp_dir};
use sayuki_clus::xyz::read_xyz;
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
            "molar",
            "--concentration",
            "1.5",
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
    assert!(frames[0]
        .metadata
        .get("Gstdcorr")
        .and_then(|value| value.parse::<f64>().ok())
        .is_some_and(|value| value > 0.0));
    let _ = fs::remove_dir_all(dir);
}
