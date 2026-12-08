mod common;

use common::{bin, temp_dir};
use sayuki_engine::xyz::read_xyz;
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
        "5\nE=-1.000000\nC 0 0 0\nH 0.63 0.63 0.63\nF -0.8 -0.8 0.8\nCl -1 1 -1\nBr 1.1 -1.1 -1.1\n5\nE=-0.999900\nC 0 0 0\nH -0.63 0.63 0.63\nF 0.8 -0.8 0.8\nCl 1 1 -1\nBr -1.1 -1.1 -1.1\n",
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
    // Mirror images lie well beyond twice the threshold, where RMSDmin is not
    // reported; the fingerprint margin still is.
    assert!(!frames[0].metadata.contains_key("RMSDmin"));
    assert!(frames[0].metadata.contains_key("DGmin"));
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
        "3\nE=-1.000000\nC 0 0 0\nH 1 0 0\nH 0 1 0\n3\nE=-0.999900\nC 0 0 0\nH 1.15 0 0\nH 0 1.15 0\n",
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
            "0.5",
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

// Two three-atom frames that stay distinct under the default fast thresholds.
const TWO_DISTINCT_FRAMES: &str =
    "3\nE=-1.000000\nH 0 0 0\nH 1 0 0\nH 0 2 0\n3\nE=-0.999000\nH 0 0 0\nH 3 0 0\nH 0 2 0\n";

fn run_isostat(dir: &std::path::Path, input: &str, extra: &[&str]) -> std::process::Output {
    let input_path = dir.join("isomers.xyz");
    fs::write(&input_path, input).unwrap();
    let output = dir.join("cluster.xyz");
    let mut args = vec![
        "isostat".to_string(),
        "-i".to_string(),
        input_path.to_str().unwrap().to_string(),
        "-o".to_string(),
        output.to_str().unwrap().to_string(),
        "-q".to_string(),
    ];
    args.extend(extra.iter().map(|item| (*item).to_string()));
    Command::new(bin()).args(args).output().unwrap()
}

#[test]
fn cli_isostat_explicit_free_energy_key_rejects_unlabeled_energies() {
    let dir = temp_dir("cli-isostat-strict-key");
    for comment in ["Energy = -100.01 a.u.", "-100.02"] {
        let input = format!(
            "2\nG=-100.0\nH 0 0 0\nH 1 0 0\n2\n{}\nH 0 0 0\nH 2 0 0\n",
            comment
        );
        let run = run_isostat(&dir, &input, &["--energy-key", "G"]);
        assert!(!run.status.success(), "accepted {comment}");
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert!(stderr.contains("requires energies"), "{stderr}");
    }
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_rejects_mixed_energy_kinds_with_default_keys() {
    let dir = temp_dir("cli-isostat-mixed-keys");
    let input = "2\nE=-100.0 G=-99.9\nH 0 0 0\nH 1 0 0\n2\nE=-100.001\nH 0 0 0\nH 2 0 0\n";
    let run = run_isostat(&dir, input, &[]);
    assert!(!run.status.success());
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("energy kinds"), "{stderr}");

    assert!(run_isostat(&dir, input, &["--energy-key", "E"])
        .status
        .success());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_fails_instead_of_writing_an_empty_cluster_file() {
    let dir = temp_dir("cli-isostat-all-filtered");
    let reference = dir.join("reference.xyz");
    fs::write(&reference, "2\nreference\nH 0 0 0\nH 0.7 0 0\n").unwrap();
    let run = run_isostat(
        &dir,
        TWO_DISTINCT_FRAMES,
        &["--topology-reference", reference.to_str().unwrap()],
    );
    assert!(!run.status.success());
    assert!(String::from_utf8_lossy(&run.stderr).contains("filtered out"));
    assert!(!dir.join("cluster.xyz").exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_top_keeps_true_weights() {
    let dir = temp_dir("cli-isostat-top-weights");
    let weight_of = |extra: &[&str]| {
        assert!(run_isostat(&dir, TWO_DISTINCT_FRAMES, extra)
            .status
            .success());
        read_xyz(dir.join("cluster.xyz"), None).unwrap()[0]
            .metadata
            .get("Boltzmann_w")
            .unwrap()
            .parse::<f64>()
            .unwrap()
    };
    let all = weight_of(&[]);
    let truncated = weight_of(&["--top", "1"]);
    assert!(all < 1.0);
    assert_eq!(all, truncated);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_applies_cumulative_population() {
    let dir = temp_dir("cli-isostat-cumulative");
    let run = run_isostat(
        &dir,
        TWO_DISTINCT_FRAMES,
        &["--cumulative-population", "0.5"],
    );
    assert!(run.status.success());
    assert_eq!(read_xyz(dir.join("cluster.xyz"), None).unwrap().len(), 1);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_reports_mirror_degeneracy_and_can_disable_it() {
    let dir = temp_dir("cli-isostat-degeneracy");
    let chiral =
        "5\nE=-1.0\nC 0 0 0\nH 0.63 0.63 0.63\nF -0.8 -0.8 0.8\nCl -1 1 -1\nBr 1.1 -1.1 -1.1\n";
    let degeneracy_of = |extra: &[&str]| {
        assert!(run_isostat(&dir, chiral, extra).status.success());
        read_xyz(dir.join("cluster.xyz"), None).unwrap()[0]
            .metadata
            .get("degeneracy")
            .unwrap()
            .clone()
    };
    assert_eq!(degeneracy_of(&[]), "2");
    assert_eq!(degeneracy_of(&["--mirror-degeneracy", "off"]), "1");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_cregen_mode_changes_the_duplicate_rules() {
    let dir = temp_dir("cli-isostat-cregen-rules");
    let input =
        "3\nE=-1.000000\nC 0 0 0\nH 1 0 0\nH 0 1 0\n3\nE=-0.999990\nC 0 0 0\nH 1.12 0 0\nH 0 1 0\n";
    let count = |mode: &str| {
        assert!(run_isostat(&dir, input, &["--mode", mode]).status.success());
        read_xyz(dir.join("cluster.xyz"), None).unwrap().len()
    };
    assert_eq!(count("fast"), 2);
    assert_eq!(count("cregen"), 1);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_free_energy_output_can_be_read_back_as_free_energy() {
    let dir = temp_dir("cli-isostat-g-round-trip");
    let input = "2\nE=-100.0 G=-99.9 T=373.15\nH 0 0 0\nH 1 0 0\n";
    assert!(run_isostat(&dir, input, &["--energy-key", "G"])
        .status
        .success());
    let keys = vec!["G".to_string()];
    let frames = read_xyz(dir.join("cluster.xyz"), Some(&keys)).unwrap();
    assert_eq!(frames[0].energy_hartree, Some(-99.9));
    let _ = fs::remove_dir_all(dir);
}

// Two H2 frames whose bond lengths differ, so they never merge.
fn two_frame_xyz(first_comment: &str, second_comment: &str) -> String {
    format!(
        "2\n{}\nH 0 0 0\nH 0 0 0.74\n2\n{}\nH 0 0 0\nH 0 0 0.90\n",
        first_comment, second_comment
    )
}

#[test]
fn cli_isostat_converts_stated_and_requested_energy_units() {
    let dir = temp_dir("cli-isostat-energy-units");
    let input = dir.join("isomers.xyz");
    let output = dir.join("cluster.xyz");
    let report = dir.join("report.txt");

    // 0.05 eV is 1.15 kcal/mol. Read as Hartree it would be 31 kcal/mol, and the
    // energy window would delete the second frame.
    fs::write(&input, two_frame_xyz("E=-31.84", "E=-31.79")).unwrap();
    let run = Command::new(bin())
        .args([
            "isostat",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--report",
            report.to_str().unwrap(),
            "--energy-window",
            "5",
            "--energy-unit",
            "ev",
        ])
        .output()
        .unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(stdout.contains("Input unit:   ev (converted to Hartree)"));
    assert!(stdout.contains("1.153"));
    assert_eq!(read_xyz(&output, None).unwrap().len(), 2);
    assert!(fs::read_to_string(&report)
        .unwrap()
        .contains("assumed_energy_unit: ev"));

    // A unit in the comment needs no option, and beats one if both are given.
    fs::write(
        &input,
        two_frame_xyz("E = -734.2 kcal/mol", "E = -727.9 kcal/mol"),
    )
    .unwrap();
    let stated = Command::new(bin())
        .args([
            "isostat",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--energy-unit",
            "ev",
        ])
        .output()
        .unwrap();
    assert!(stated.status.success());
    assert!(String::from_utf8_lossy(&stated.stdout).contains("6.300"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_refuses_extended_xyz_without_a_unit() {
    let dir = temp_dir("cli-isostat-extxyz");
    let input = dir.join("isomers.xyz");
    let output = dir.join("cluster.xyz");
    fs::write(
        &input,
        two_frame_xyz(
            "Properties=species:S:1:pos:R:3 energy=-31.84 pbc=\"F F F\"",
            "Properties=species:S:1:pos:R:3 energy=-31.79 pbc=\"F F F\"",
        ),
    )
    .unwrap();

    let refused = Command::new(bin())
        .args([
            "isostat",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!refused.status.success());
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(stderr.contains("extended XYZ"));
    assert!(stderr.contains("--energy-unit ev"));
    assert!(!output.exists());

    // [isostat].energy_unit answers the same question for task files.
    let config = dir.join("task.toml");
    fs::write(&config, "[isostat]\nenergy_unit = \"ev\"\n").unwrap();
    let accepted = Command::new(bin())
        .args([
            "isostat",
            "--config",
            config.to_str().unwrap(),
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(accepted.status.success());
    assert!(String::from_utf8_lossy(&accepted.stdout).contains("1.153"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_reads_orca_comments_and_explains_missing_energies() {
    let dir = temp_dir("cli-isostat-comments");
    let input = dir.join("isomers.xyz");
    let output = dir.join("cluster.xyz");

    fs::write(
        &input,
        two_frame_xyz(
            "Coordinates from ORCA-job orca E -1.170000000000",
            "Coordinates from ORCA-job orca_opt, E -1.160000000000",
        ),
    )
    .unwrap();
    let orca = Command::new(bin())
        .args([
            "isostat",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(orca.status.success());
    assert!(String::from_utf8_lossy(&orca.stdout).contains("6.275"));

    let wrong_key = Command::new(bin())
        .args([
            "isostat",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--energy-key",
            "G",
        ])
        .output()
        .unwrap();
    assert!(!wrong_key.status.success());
    let stderr = String::from_utf8_lossy(&wrong_key.stderr);
    assert!(stderr.contains("missing frame(s): 1, 2"));
    assert!(stderr.contains("Looked for G"));
    assert!(stderr.contains("ORCA-job orca E -1.170000000000"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_accepts_gaussian_input_as_topology_reference() {
    let dir = temp_dir("cli-isostat-gjf-reference");
    let input = dir.join("isomers.xyz");
    let reference = dir.join("reference.gjf");
    let output = dir.join("cluster.xyz");
    fs::write(
        &reference,
        "# hf/3-21g\n\nreference\n\n0 1\nH 0 0 0\nH 0 0 0.70\n\n",
    )
    .unwrap();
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
            "--topology-reference",
            reference.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(run.status.success());
    let frames = read_xyz(output, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(
        frames[0].metadata.get("source_frame").map(String::as_str),
        Some("2")
    );
    let _ = fs::remove_dir_all(dir);
}

// Output files must exist together, so they share one directory per test.
fn outputs_of(dir: &std::path::Path, name: &str) -> String {
    dir.join(name).to_str().unwrap().to_string()
}

#[test]
fn cli_isostat_writes_machine_readable_outputs_without_changing_stdout() {
    let dir = temp_dir("cli-isostat-json-tsv");
    let plain = Command::new(bin())
        .args(["isostat", "-i", "examples/isomers.xyz"])
        .args(["-o", &outputs_of(&dir, "plain.xyz")])
        .output()
        .unwrap();
    assert!(plain.status.success());

    let json = outputs_of(&dir, "isostat.json");
    let tsv = outputs_of(&dir, "isostat.tsv");
    let run = Command::new(bin())
        .args(["isostat", "-i", "examples/isomers.xyz"])
        .args(["-o", &outputs_of(&dir, "plain.xyz")])
        .args(["--json", &json, "--tsv", &tsv])
        .output()
        .unwrap();
    assert!(run.status.success());

    // Only the two announcement lines may be added to the old stdout.
    let stdout = String::from_utf8_lossy(&run.stdout);
    let announced = format!("Wrote json {}\nWrote tsv {}\n", json, tsv);
    assert_eq!(
        stdout.replace(&announced, ""),
        String::from_utf8_lossy(&plain.stdout)
    );

    let document = fs::read_to_string(&json).unwrap();
    assert!(document.contains("\"schema_version\": 1"));
    assert!(document.contains("\"energy_kcal_mol\": 0.25"));
    assert!(document.contains("\"energy_keys\":"));
    assert!(document.contains("\"boltzmann_weight\":"));
    assert!(document.contains("{\"frame\":2,\"representative\":false"));
    assert!(document.contains("\"assumed_energy_unit\": \"hartree\""));
    assert!(document.contains("\"input_energy_unit\": null"));

    let table = fs::read_to_string(&tsv).unwrap();
    assert!(table.contains("# energy_kcal_mol: 0.250000"));
    assert!(table.contains("# assumed_energy_unit: hartree"));
    assert!(table.contains("\n1\tmember\t2\t"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_quiet_writes_outputs_silently() {
    let dir = temp_dir("cli-isostat-quiet-outputs");
    let json = outputs_of(&dir, "isostat.json");
    let run = Command::new(bin())
        .args(["isostat", "-i", "examples/isomers.xyz"])
        .args(["-o", &outputs_of(&dir, "cluster.xyz")])
        .args(["--json", &json, "--sweep", "-q"])
        .output()
        .unwrap();
    assert!(run.status.success());
    assert!(run.stdout.is_empty());
    assert!(fs::read_to_string(&json).unwrap().contains("\"sweep\""));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_sweep_reports_each_axis_and_writes_the_grid() {
    let dir = temp_dir("cli-isostat-sweep");
    let grid = outputs_of(&dir, "sweep.tsv");
    let run = Command::new(bin())
        .args(["isostat", "-i", "examples/isomers.xyz"])
        .args(["-o", &outputs_of(&dir, "cluster.xyz")])
        .args(["--sweep-energy", "0.0001,0.25", "--sweep-geom", "0.001,0.1"])
        .args(["--sweep-rmsd", "off", "--sweep-output", &grid])
        .output()
        .unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(stdout.contains("Threshold sweep: 4 grid point(s)"));
    assert!(stdout.contains("[0.25:3]"));
    assert!(stdout.contains("Current thresholds: 3 cluster(s)"));

    let rows = fs::read_to_string(&grid).unwrap();
    assert_eq!(rows.lines().count(), 5);
    // Tightening either threshold splits the one duplicate pair in the file.
    assert!(rows.contains("0.0001\t0.1\toff\t4\t1\t0"));
    assert!(rows.contains("0.25\t0.001\toff\t4\t1\t0"));
    assert!(rows.contains("0.25\t0.1\toff\t3\t2\t1"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_cregen_sweep_rejects_a_geometry_grid() {
    let dir = temp_dir("cli-isostat-sweep-cregen");
    let run = Command::new(bin())
        .args(["isostat", "-i", "examples/isomers.xyz"])
        .args(["-o", &outputs_of(&dir, "cluster.xyz")])
        .args(["--mode", "cregen", "--sweep-geom", "0.1"])
        .output()
        .unwrap();
    assert!(!run.status.success());
    assert!(String::from_utf8_lossy(&run.stderr).contains("no effect in cregen"));
    assert!(!dir.join("cluster.xyz").exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_extracts_representative_and_members_for_a_viewer() {
    let dir = temp_dir("cli-isostat-extract");
    let members = dir.join("members.xyz");
    let run = Command::new(bin())
        .args(["isostat", "-i", "examples/isomers.xyz"])
        .args(["-o", &outputs_of(&dir, "cluster.xyz")])
        .args(["--extract-clusters", "1", "--extract-output"])
        .arg(&members)
        .args(["-q"])
        .output()
        .unwrap();
    assert!(run.status.success());
    let frames = read_xyz(&members, None).unwrap();
    assert_eq!(frames.len(), 2);
    let role = |index: usize, key: &str| frames[index].metadata.get(key).cloned().unwrap();
    assert_eq!(role(0, "role"), "representative");
    assert_eq!(role(0, "source_frame"), "1");
    assert_eq!(role(1, "role"), "member");
    assert_eq!(role(1, "source_frame"), "2");
    assert_eq!(role(1, "cluster"), "1");
    assert_eq!(role(1, "aligned"), "true");
    assert!(frames[0].energy_hartree.is_some());

    let raw = dir.join("raw.xyz");
    let run = Command::new(bin())
        .args(["isostat", "-i", "examples/isomers.xyz"])
        .args(["-o", &outputs_of(&dir, "cluster.xyz")])
        .args(["--extract-clusters", "1", "--extract-align", "off"])
        .args(["--extract-output"])
        .arg(&raw)
        .args(["-q"])
        .output()
        .unwrap();
    assert!(run.status.success());
    let input = read_xyz("examples/isomers.xyz", None).unwrap();
    assert_eq!(read_xyz(&raw, None).unwrap()[1].atoms, input[1].atoms);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_rejects_a_missing_cluster_before_writing_anything() {
    let dir = temp_dir("cli-isostat-extract-missing");
    let run = Command::new(bin())
        .args(["isostat", "-i", "examples/isomers.xyz"])
        .args(["-o", &outputs_of(&dir, "cluster.xyz")])
        .args(["--json", &outputs_of(&dir, "isostat.json")])
        .args(["--extract-clusters", "9"])
        .output()
        .unwrap();
    assert!(!run.status.success());
    assert!(String::from_utf8_lossy(&run.stderr).contains("kept 3 cluster"));
    assert!(!dir.join("cluster.xyz").exists());
    assert!(!dir.join("isostat.json").exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_refuses_to_overwrite_its_input_with_an_output() {
    let dir = temp_dir("cli-isostat-output-collision");
    let run = Command::new(bin())
        .args(["isostat", "-i", "examples/isomers.xyz"])
        .args(["-o", &outputs_of(&dir, "cluster.xyz")])
        .args(["--html", "examples/isomers.xyz"])
        .output()
        .unwrap();
    assert!(!run.status.success());
    assert!(String::from_utf8_lossy(&run.stderr).contains("must differ"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_html_is_self_contained_and_includes_the_sweep() {
    let dir = temp_dir("cli-isostat-html");
    let html = dir.join("report.html");
    let run = Command::new(bin())
        .args(["isostat", "-i", "examples/isomers.xyz"])
        .args(["-o", &outputs_of(&dir, "cluster.xyz")])
        .args(["--html"])
        .arg(&html)
        .args(["-q"])
        .output()
        .unwrap();
    assert!(run.status.success());
    let page = fs::read_to_string(&html).unwrap();
    assert!(page.starts_with("<!doctype html>"));
    assert!(page.contains("default-src 'none'"));
    assert!(page.contains("\"sweep\":{"));
    assert!(page.contains("\"viewer\":{"));
    assert!(!page.contains("__ISOSTAT_DATA__"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_no_sweep_leaves_the_sweep_out_of_the_html() {
    let dir = temp_dir("cli-isostat-html-no-sweep");
    let html = dir.join("report.html");
    let run = Command::new(bin())
        .args(["isostat", "-i", "examples/isomers.xyz"])
        .args(["-o", &outputs_of(&dir, "cluster.xyz")])
        .args(["--html"])
        .arg(&html)
        .args(["--no-sweep", "-q"])
        .output()
        .unwrap();
    assert!(run.status.success());
    assert!(!fs::read_to_string(&html).unwrap().contains("\"sweep\":{"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_dry_run_lists_outputs_without_writing_them() {
    let dir = temp_dir("cli-isostat-outputs-dry-run");
    let html = dir.join("report.html");
    let run = Command::new(bin())
        .args(["isostat", "-i", "missing.xyz"])
        .args(["-o", &outputs_of(&dir, "cluster.xyz")])
        .args(["--html"])
        .arg(&html)
        .args(["--extract-clusters", "1-2", "--dry-run"])
        .output()
        .unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(stdout.contains("Isostat sweep: 125 grid point(s)"));
    assert!(stdout.contains("Isostat extract clusters: 1,2"));
    assert!(stdout.contains("Dry run: html would write"));
    assert!(stdout.contains("Dry run: cluster members would write cluster-members.xyz"));
    assert!(!html.exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_reads_outputs_from_config_and_lets_flags_override() {
    let dir = temp_dir("cli-isostat-outputs-config");
    let config = dir.join("sayuki.toml");
    fs::write(
        &config,
        format!(
            "[isostat]\ninput = \"examples/isomers.xyz\"\noutput = \"{}\"\njson = \"{}\"\nhtml = \"{}\"\nhtml_max_members = 4\nsweep = false\nsweep_energy = [0.1, 0.25]\nsweep_rmsd = [\"off\", 0.25]\nsweep_output = \"{}\"\nextract_clusters = \"1\"\nextract_output = \"{}\"\nextract_align = false\n",
            outputs_of(&dir, "cluster.xyz"),
            outputs_of(&dir, "isostat.json"),
            outputs_of(&dir, "report.html"),
            outputs_of(&dir, "sweep.tsv"),
            outputs_of(&dir, "members.xyz"),
        ),
    )
    .unwrap();

    let run = Command::new(bin())
        .args(["isostat", "--config", config.to_str().unwrap(), "-q"])
        .output()
        .unwrap();
    assert!(run.status.success());
    assert!(dir.join("isostat.json").exists());
    assert!(dir.join("report.html").exists());
    assert!(!dir.join("sweep.tsv").exists());
    let member = &read_xyz(dir.join("members.xyz"), None).unwrap()[1];
    assert_eq!(
        member.metadata.get("aligned").map(String::as_str),
        Some("false")
    );

    let run = Command::new(bin())
        .args(["isostat", "--config", config.to_str().unwrap(), "--sweep"])
        .args(["-q"])
        .output()
        .unwrap();
    assert!(run.status.success());
    let rows = fs::read_to_string(dir.join("sweep.tsv")).unwrap();
    assert_eq!(rows.lines().count(), 1 + 2 * 5 * 2);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_workflow_isostat_source_accepts_the_same_outputs() {
    let dir = temp_dir("cli-workflow-isostat-outputs");
    let run = Command::new(bin())
        .args([
            "dev",
            "workflow",
            "--source",
            "isostat",
            "-i",
            "examples/isomers.xyz",
        ])
        .args(["-o", &outputs_of(&dir, "cluster.xyz")])
        .args(["--json", &outputs_of(&dir, "isostat.json")])
        .args(["--html", &outputs_of(&dir, "report.html")])
        .output()
        .unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(stdout.contains("Workflow source: isostat"));
    assert!(stdout.contains("Threshold sweep:"));
    assert!(dir.join("isostat.json").exists());
    assert!(dir.join("report.html").exists());

    let plan = Command::new(bin())
        .args([
            "dev",
            "workflow",
            "--source",
            "isostat",
            "-i",
            "missing.xyz",
        ])
        .args(["--tsv", &outputs_of(&dir, "isostat.tsv"), "--dry-run"])
        .output()
        .unwrap();
    assert!(plan.status.success());
    assert!(String::from_utf8_lossy(&plan.stdout).contains("Dry run: tsv would write"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_workflow_rejects_a_bad_output_request_before_the_frame_jobs_run() {
    let dir = temp_dir("cli-workflow-outputs-preflight");
    let isomers = dir.join("isomers.xyz");
    let run = Command::new(bin())
        .args(["dev", "workflow", "-i", "examples/traj.xyz"])
        .args(["--command", "cp input.xyz result.xyz && echo E=-1.0"])
        .args([
            "--result-xyz",
            "result.xyz",
            "--energy-regex",
            "E=([-+0-9.]+)",
        ])
        .args(["--workdir", &outputs_of(&dir, "work")])
        .arg("--isomers-output")
        .arg(&isomers)
        .args(["-o", &outputs_of(&dir, "cluster.xyz")])
        .args(["--mode", "cregen", "--sweep-geom", "0.1"])
        .output()
        .unwrap();
    assert!(!run.status.success());
    assert!(String::from_utf8_lossy(&run.stderr).contains("no effect in cregen"));
    assert!(!isomers.exists());
    assert!(!dir.join("work").exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_isostat_outputs_honor_the_input_energy_unit() {
    let dir = temp_dir("cli-isostat-outputs-unit");
    let input = dir.join("isomers.xyz");
    fs::write(
        &input,
        "2\nE=-27.0\nH 0 0 0\nH 1 0 0\n2\nE=-26.0\nH 0 0 0\nH 2 0 0\n",
    )
    .unwrap();
    let json = dir.join("isostat.json");
    let tsv = dir.join("isostat.tsv");
    let run = Command::new(bin())
        .args(["isostat", "--energy-unit", "ev", "-i"])
        .arg(&input)
        .args(["-o", &outputs_of(&dir, "cluster.xyz")])
        .arg("--json")
        .arg(&json)
        .arg("--tsv")
        .arg(&tsv)
        .args(["--sweep", "-q"])
        .output()
        .unwrap();
    assert!(run.status.success());
    let document = fs::read_to_string(&json).unwrap();
    assert!(document.contains("\"assumed_energy_unit\": \"ev\""));
    assert!(document.contains("\"input_energy_unit\": \"ev\""));
    assert!(fs::read_to_string(&tsv)
        .unwrap()
        .contains("# assumed_energy_unit: ev"));
    // 1 eV is 23.06 kcal/mol, which only appears if the unit reached the export.
    assert!(document.contains("\"delta_e_kcal_mol\": 23.06"));
    let _ = fs::remove_dir_all(dir);
}

// An ASE-style extended XYZ states no unit. Going through the result-file path
// must not skip the refusal that protects energy windows from a wrong guess.
#[test]
fn cli_isostat_outputs_keep_the_extended_xyz_unit_check() {
    let dir = temp_dir("cli-isostat-outputs-extxyz");
    let input = dir.join("isomers.xyz");
    fs::write(
        &input,
        "2\nProperties=species:S:1:pos:R:3 energy=-27.0\nH 0 0 0\nH 1 0 0\n",
    )
    .unwrap();
    let run = Command::new(bin())
        .args(["isostat", "-i"])
        .arg(&input)
        .args(["-o", &outputs_of(&dir, "cluster.xyz")])
        .args(["--html", &outputs_of(&dir, "report.html")])
        .output()
        .unwrap();
    assert!(!run.status.success());
    assert!(String::from_utf8_lossy(&run.stderr).contains("--energy-unit"));
    assert!(!dir.join("report.html").exists());
    let _ = fs::remove_dir_all(dir);
}
