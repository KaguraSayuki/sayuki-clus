mod common;

use common::{bin, temp_dir};
use sayuki_clus::xyz::read_xyz;
use std::fs;
use std::process::Command;

#[test]
fn cli_isostat_generates_three_clusters() {
    let dir = temp_dir("cli-isostat");
    let output = dir.join("cluster.xyz");
    let report = dir.join("report.txt");
    let status = Command::new(bin())
        .args([
            "isostat",
            "-i",
            "examples/isomers.xyz",
            "-o",
            output.to_str().unwrap(),
            "--report",
            report.to_str().unwrap(),
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let frames = read_xyz(output, None).unwrap();
    assert_eq!(frames.len(), 3);
    let report_text = fs::read_to_string(report).unwrap();
    assert!(report_text.contains("# SayukiClus Isostat Report"));
    assert!(report_text.contains("clusters: 3"));
    assert!(report_text.contains("member_frames: 1,2"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_dry_run_prints_plan_without_writing_output() {
    let dir = temp_dir("cli-isostat-dry-run");
    let output = dir.join("cluster.xyz");
    let report = dir.join("report.txt");
    let run = Command::new(bin())
        .args([
            "isostat",
            "-i",
            "missing-final.xyz",
            "-o",
            output.to_str().unwrap(),
            "--report",
            report.to_str().unwrap(),
            "--energy-key",
            "G",
            "--dry-run",
        ])
        .output()
        .unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(stdout.contains("Dry run: isostat would read missing-final.xyz"));
    assert!(stdout.contains("report would write"));
    assert!(!output.exists());
    assert!(!report.exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_accepts_cregen_mode() {
    let dir = temp_dir("cli-isostat-mode");
    let output = dir.join("cluster.xyz");
    let run = Command::new(bin())
        .args([
            "isostat",
            "-i",
            "examples/isomers.xyz",
            "-o",
            output.to_str().unwrap(),
            "--mode",
            "cregen",
        ])
        .output()
        .unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(stdout.contains("Mode:         cregen"));
    let frames = read_xyz(output, None).unwrap();
    assert_eq!(frames.len(), 3);
    let _ = fs::remove_dir_all(dir);
}
#[test]
fn cli_isostat_applies_energy_window_and_topology_filter() {
    let dir = temp_dir("cli-isostat-filters");
    let input = dir.join("isomers.xyz");
    let output = dir.join("cluster.xyz");
    fs::write(
        &input,
        "2\nE=-1.000000\nH 0 0 0\nH 0 0 0.70\n2\nE=-0.999900\nH 0 0 0\nH 0 0 2.00\n2\nE=-0.990000\nH 0 0 0\nH 0 0 0.70\n",
    )
    .unwrap();

    let status = Command::new(bin())
        .args([
            "isostat",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--geom-thresh",
            "10",
            "--energy-thresh",
            "10",
            "--energy-window",
            "1",
            "--topology-check",
            "filter",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let frames = read_xyz(output, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(
        frames[0].metadata.get("count").map(String::as_str),
        Some("1")
    );
    let _ = fs::remove_dir_all(dir);
}
#[test]
fn cli_isostat_uses_explicit_topology_reference() {
    let dir = temp_dir("cli-isostat-topology-reference");
    let input = dir.join("isomers.xyz");
    let reference = dir.join("reference.xyz");
    let output = dir.join("cluster.xyz");
    fs::write(&reference, "2\nreference\nH 0 0 0\nH 0 0 0.70\n").unwrap();
    fs::write(
        &input,
        "2\nE=-1.000000\nH 0 0 0\nH 0 0 2.00\n2\nE=-0.999900\nH 0 0 0\nH 0 0 0.70\n",
    )
    .unwrap();

    let run = Command::new(bin())
        .args([
            "isostat",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--geom-thresh",
            "10",
            "--energy-thresh",
            "10",
            "--topology-reference",
            reference.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(stdout.contains("reference:"));
    assert!(stdout.contains(reference.to_str().unwrap()));
    let frames = read_xyz(output, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(
        frames[0].metadata.get("source_frame").map(String::as_str),
        Some("2")
    );
    let _ = fs::remove_dir_all(dir);
}
#[test]
fn cli_isostat_applies_rmsd_threshold() {
    let dir = temp_dir("cli-isostat-rmsd");
    let input = dir.join("isomers.xyz");
    let output = dir.join("cluster.xyz");
    fs::write(
        &input,
        "4\nE=-1.000000\nH 0 0 0\nH 1 0 0\nH 0 1 0\nH 0 0 1\n4\nE=-0.999900\nH 0 0 0\nH 1 0 0\nH 0 1 0\nH 0 0 -1\n",
    )
    .unwrap();

    let status = Command::new(bin())
        .args([
            "isostat",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--geom-thresh",
            "0.001",
            "--energy-thresh",
            "10",
            "--rmsd-thresh",
            "0.1",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let frames = read_xyz(output, None).unwrap();
    assert_eq!(frames.len(), 2);
    assert!(frames[0].metadata.contains_key("RMSDmin"));
    let _ = fs::remove_dir_all(dir);
}
#[test]
fn cli_isostat_applies_boltzmann_threshold() {
    let dir = temp_dir("cli-isostat-boltzmann");
    let output = dir.join("cluster.xyz");
    let status = Command::new(bin())
        .args([
            "isostat",
            "-i",
            "examples/isomers.xyz",
            "-o",
            output.to_str().unwrap(),
            "--boltzmann-thresh",
            "0.3",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let frames = read_xyz(output, None).unwrap();
    assert_eq!(frames.len(), 1);
    let weight = frames[0]
        .metadata
        .get("Boltzmann_w")
        .unwrap()
        .parse::<f64>()
        .unwrap();
    assert!(weight > 0.7);
    let _ = fs::remove_dir_all(dir);
}
#[test]
fn cli_isostat_applies_subrmsd_atom_selection() {
    let dir = temp_dir("cli-isostat-subrmsd");
    let input = dir.join("isomers.xyz");
    let output = dir.join("cluster.xyz");
    let report = dir.join("report.txt");
    fs::write(
        &input,
        "3\nE=-1.0\nC 0 0 0\nH 1 0 0\nH 2 0 0\n3\nE=-0.99999\nC 0 5 0\nH 1 0 0\nH 2 0 0\n",
    )
    .unwrap();

    let status = Command::new(bin())
        .args([
            "isostat",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--report",
            report.to_str().unwrap(),
            "--geom-thresh",
            "0.1",
            "--energy-thresh",
            "10",
            "--rmsd-thresh",
            "0.1",
            "--subrmsd-atoms",
            "2-3",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(read_xyz(output, None).unwrap().len(), 1);
    let report_text = fs::read_to_string(report).unwrap();
    assert!(report_text.contains("subrmsd_atoms: 2,3"));
    assert!(report_text.contains("member_frames: 1,2"));
    let _ = fs::remove_dir_all(dir);
}
#[test]
fn cli_isostat_writes_pca_report() {
    let dir = temp_dir("cli-isostat-pca");
    let input = dir.join("isomers.xyz");
    let output = dir.join("cluster.xyz");
    let report = dir.join("report.txt");
    fs::write(
        &input,
        "3\nE=-1.0\nC 0 0 0\nH 1 0 0\nH 0 1 0\n3\nE=-0.999\nC 0 0 0\nH 1.4 0 0\nH 0 1 0\n3\nE=-0.998\nC 0 0 0\nH 1 0 0\nH 0 1.5 0\n",
    )
    .unwrap();

    let status = Command::new(bin())
        .args([
            "isostat",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--report",
            report.to_str().unwrap(),
            "--geom-thresh",
            "0.001",
            "--energy-thresh",
            "0.1",
            "--pca",
            "--pccap",
            "2",
            "--pcaex",
            "1",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(read_xyz(output, None).unwrap().len(), 3);
    let report_text = fs::read_to_string(report).unwrap();
    assert!(report_text.contains("[pca]"));
    assert!(report_text.contains("excluded_atoms: 1"));
    assert!(report_text.contains("feature: sorted_distance_fingerprint"));
    assert!(report_text.contains("  pc1:"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_writes_dihedral_pca_report() {
    let dir = temp_dir("cli-isostat-dihedral-pca");
    let input = dir.join("isomers.xyz");
    let output = dir.join("cluster.xyz");
    let report = dir.join("report.txt");
    fs::write(
        &input,
        "4\nE=-1.000000\nC 0 1 0\nC 0 0 0\nC 1 0 0\nC 1 1 0\n4\nE=-0.999900\nC 0 1 0\nC 0 0 0\nC 1 0 0\nC 1 0 1\n4\nE=-0.999800\nC 0 1 0\nC 0 0 0\nC 1 0 0\nC 1 -1 0\n",
    )
    .unwrap();

    let status = Command::new(bin())
        .args([
            "isostat",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--report",
            report.to_str().unwrap(),
            "--geom-thresh",
            "0.000001",
            "--energy-thresh",
            "100",
            "--dihedral-pca",
            "1-2-3-4",
            "--kmeans",
            "2",
            "--pca-components",
            "2",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(read_xyz(output, None).unwrap().len(), 3);
    let report_text = fs::read_to_string(report).unwrap();
    assert!(report_text.contains("[dihedral_pca]"));
    assert!(report_text.contains("feature: dihedral_sin_cos"));
    assert!(report_text.contains("dihedrals: 1-2-3-4"));
    assert!(report_text.contains("kmeans_clusters: 2"));
    assert!(report_text.contains("  dihedral_1-2-3-4_deg:"));
    assert!(report_text.contains("  dihedral_pc1:"));
    assert!(report_text.contains("  dihedral_kmeans_cluster:"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_applies_rotational_threshold() {
    let dir = temp_dir("cli-isostat-rot");
    let input = dir.join("isomers.xyz");
    let output = dir.join("cluster.xyz");
    fs::write(
        &input,
        "3\nE=-1.000000\nC 0 0 0\nH 1 0 0\nH 0 1 0\n3\nE=-0.999900\nH 0 0 0\nC 1 0 0\nH 0 1 0\n",
    )
    .unwrap();

    let status = Command::new(bin())
        .args([
            "isostat",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--geom-thresh",
            "0.001",
            "--energy-thresh",
            "10",
            "--rot-thresh",
            "0.01",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let frames = read_xyz(output, None).unwrap();
    assert_eq!(frames.len(), 2);
    assert!(frames[0].metadata.contains_key("DRmin"));
    let _ = fs::remove_dir_all(dir);
}
