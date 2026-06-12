mod common;

use common::generate::{
    amide_xyz, anisole_xyz, chain_xyz, collinear_xyz, conjugated_diene_xyz, ethylbenzene_xyz,
    five_atom_chain_xyz, metal_ligand_xyz,
};
use common::{bin, temp_dir};
use std::fs;
use std::process::Command;

#[test]
fn cli_generate_gentor_writes_reproducible_traj_and_report() {
    let dir = temp_dir("cli-generate-gentor");
    fs::write(dir.join("input.xyz"), chain_xyz()).unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "gentor",
            "-i",
            "input.xyz",
            "-o",
            "traj.xyz",
            "--torsion",
            "1-2-3-4",
            "--count",
            "3",
            "--seed",
            "12",
            "--angle-step",
            "90",
            "--collision-min-distance",
            "0.6",
            "--report",
            "gentor-report.txt",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Gentor generated 3 frame"));
    assert!(stdout.contains("Torsions: 1-2-3-4"));
    assert!(stdout.contains("Wrote traj.xyz"));

    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert_eq!(traj.matches("generator=gentor").count(), 3);
    assert!(traj.contains("gentor_torsions='1-2-3-4'"));
    assert!(traj.contains("gentor_angle_step=90.000000"));

    let report = fs::read_to_string(dir.join("gentor-report.txt")).unwrap();
    assert!(report.contains("SayukiClus gentor report"));
    assert!(report.contains("accepted_frames: 3"));
    assert!(report.contains("torsions: 1-2-3-4"));

    let repeat = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "gentor",
            "-i",
            "input.xyz",
            "-o",
            "traj-repeat.xyz",
            "--torsion",
            "1-2-3-4",
            "--count",
            "3",
            "--seed",
            "12",
            "--angle-step",
            "90",
            "--collision",
            "0.6",
            "-q",
        ])
        .output()
        .unwrap();
    assert!(repeat.status.success());
    assert_eq!(
        fs::read_to_string(dir.join("traj.xyz")).unwrap(),
        fs::read_to_string(dir.join("traj-repeat.xyz")).unwrap()
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_gentor_accepts_gaussian_input() {
    let dir = temp_dir("cli-generate-gentor-gjf");
    fs::write(
        dir.join("input.gjf"),
        "#p pm6\n\nChain\n\n0 1\nC 0.0 0.0 0.0\nC 1.5 0.0 0.0\nC 3.0 0.0 0.0\nC 4.2 1.0 0.0\n\n",
    )
    .unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "gentor",
            "-i",
            "input.gjf",
            "-o",
            "traj.xyz",
            "--torsion",
            "1-2-3-4",
            "--count",
            "1",
            "--collision-min-distance",
            "0.0",
            "-q",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert!(traj.contains("generator=gentor"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_gentor_accepts_seed_torsion_alias() {
    let dir = temp_dir("cli-generate-gentor-seed-alias");
    fs::write(dir.join("input.xyz"), chain_xyz()).unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "seed",
            "torsion",
            "-i",
            "input.xyz",
            "-o",
            "traj.xyz",
            "--torsion",
            "1-2-3-4",
            "--count",
            "1",
            "--angle-step",
            "180",
            "--collision-min-distance",
            "0.0",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Gentor generated 1 frame"));
    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert!(traj.contains("generator=gentor"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_gentor_loads_config_before_cli_overrides() {
    let dir = temp_dir("cli-generate-gentor-config");
    fs::write(dir.join("input.xyz"), chain_xyz()).unwrap();
    fs::write(
        dir.join("gentor.toml"),
        "[generate]\noutput = \"traj.xyz\"\ncount = 2\nseed = 7\n\n[gentor]\ninput = \"input.xyz\"\ntorsions = [\"1-2-3-4\"]\nangle_step = 90\ncollision_min_distance = 0.0\nreport = \"gentor-report.txt\"\n",
    )
    .unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "gentor",
            "--config",
            "gentor.toml",
            "--count",
            "3",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Gentor generated 3 frame"));
    assert!(stdout.contains("Seed: 7"));
    assert!(stdout.contains("Wrote traj.xyz"));

    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert_eq!(traj.matches("generator=gentor").count(), 3);
    assert!(dir.join("gentor-report.txt").exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_gentor_dry_run_does_not_write_output() {
    let dir = temp_dir("cli-generate-gentor-dry-run");
    fs::write(dir.join("input.xyz"), chain_xyz()).unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "gentor",
            "-i",
            "input.xyz",
            "-o",
            "traj.xyz",
            "--torsion",
            "1-2-3-4",
            "--count",
            "2",
            "--seed",
            "1",
            "--angle-step",
            "180",
            "--report",
            "gentor-report.txt",
            "--dry-run",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Dry run only"));
    assert!(stdout.contains("SayukiClus gentor report"));
    assert!(!dir.join("traj.xyz").exists());
    assert!(!dir.join("gentor-report.txt").exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_gentor_can_auto_detect_torsions() {
    let dir = temp_dir("cli-generate-gentor-auto");
    fs::write(dir.join("input.xyz"), chain_xyz()).unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "gentor",
            "-i",
            "input.xyz",
            "-o",
            "traj.xyz",
            "--auto-torsions",
            "--count",
            "3",
            "--seed",
            "12",
            "--angle-step",
            "90",
            "--collision-min-distance",
            "0.6",
            "--report",
            "gentor-report.txt",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Auto torsions: enabled"));
    assert!(stdout.contains("Torsions: 1-2-3-4"));
    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert_eq!(traj.matches("generator=gentor").count(), 3);
    assert!(traj.contains("gentor_torsions='1-2-3-4'"));
    let report = fs::read_to_string(dir.join("gentor-report.txt")).unwrap();
    assert!(report.contains("auto_torsions: true"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_gentor_filters_auto_detected_bonds() {
    let dir = temp_dir("cli-generate-gentor-auto-filter");
    fs::write(dir.join("input.xyz"), five_atom_chain_xyz()).unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "gentor",
            "-i",
            "input.xyz",
            "-o",
            "traj.xyz",
            "--auto-torsions",
            "--auto-include-bonds",
            "3-4",
            "--count",
            "1",
            "--seed",
            "12",
            "--angle-step",
            "180",
            "--collision-min-distance",
            "0.0",
            "--report",
            "gentor-report.txt",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Torsions: 2-3-4-5"));
    assert!(stdout.contains("Auto include bonds: 3-4"));

    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert!(traj.contains("gentor_torsions='2-3-4-5'"));
    assert!(traj.contains("gentor_auto_include_bonds='3-4'"));
    let report = fs::read_to_string(dir.join("gentor-report.txt")).unwrap();
    assert!(report.contains("auto_include_bonds: 3-4"));
    assert!(report.contains("torsions: 2-3-4-5"));
    assert!(report.contains("auto_rotor_decisions:"));
    assert!(report.contains(
        "bond=2-3 elements=C-C status=rejected reason=not-included-bond torsion=1-2-3-4"
    ));
    assert!(
        report.contains("bond=3-4 elements=C-C status=accepted reason=accepted torsion=2-3-4-5")
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_gentor_filters_auto_detected_atoms() {
    let dir = temp_dir("cli-generate-gentor-auto-atom-filter");
    fs::write(dir.join("input.xyz"), five_atom_chain_xyz()).unwrap();
    fs::write(
        dir.join("gentor.toml"),
        "[gentor]\ninput = \"input.xyz\"\noutput = \"traj.xyz\"\nauto_torsions = true\nauto_include_patterns = [\"C-C\"]\nauto_include_atoms = [4]\ncount = 1\nseed = 14\nangle_step = 180\ncollision_min_distance = 0.0\nreport = \"gentor-report.txt\"\n",
    )
    .unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "gentor",
            "--config",
            "gentor.toml",
            "--auto-exclude-atoms",
            "2",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Torsions: 2-3-4-5"));
    assert!(stdout.contains("Auto include patterns: C-C"));
    assert!(stdout.contains("Auto include atoms: 4"));
    assert!(stdout.contains("Auto exclude atoms: 2"));

    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert!(traj.contains("gentor_torsions='2-3-4-5'"));
    assert!(traj.contains("gentor_auto_include_patterns='C-C'"));
    assert!(traj.contains("gentor_auto_include_atoms='4'"));
    assert!(traj.contains("gentor_auto_exclude_atoms='2'"));
    let report = fs::read_to_string(dir.join("gentor-report.txt")).unwrap();
    assert!(report.contains("auto_include_patterns: C-C"));
    assert!(report.contains("auto_include_atoms: 4"));
    assert!(report.contains("auto_exclude_atoms: 2"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_gentor_chemical_rotor_mode_skips_amide_bonds() {
    let dir = temp_dir("cli-generate-gentor-chemical-rotors");
    fs::write(dir.join("input.xyz"), amide_xyz()).unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "gentor",
            "-i",
            "input.xyz",
            "-o",
            "traj.xyz",
            "--auto-torsions",
            "--rotor-mode",
            "chemical",
            "--count",
            "1",
            "--report",
            "gentor-report.txt",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("found no torsions"));
    assert!(stderr.contains("auto rotor rejections:"));
    assert!(stderr.contains("chemical-short-bond=2"));
    assert!(stderr.contains("wrote diagnostic report gentor-report.txt"));
    assert!(!dir.join("traj.xyz").exists());
    let report = fs::read_to_string(dir.join("gentor-report.txt")).unwrap();
    assert!(report.contains("accepted_frames: 0"));
    assert!(report.contains("auto_rotor_decisions:"));
    assert!(report.contains("reason=chemical-short-bond"));

    let simple = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "gentor",
            "-i",
            "input.xyz",
            "-o",
            "traj.xyz",
            "--auto-torsions",
            "--rotor-mode",
            "simple",
            "--count",
            "1",
            "--angle-step",
            "180",
            "--collision-min-distance",
            "0.0",
        ])
        .output()
        .unwrap();
    assert!(simple.status.success());
    let stdout = String::from_utf8_lossy(&simple.stdout);
    assert!(stdout.contains("Rotor mode: simple"));
    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert!(traj.contains("gentor_rotor_mode=simple"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_gentor_chemical_rotor_mode_skips_metal_coordination_bonds() {
    let dir = temp_dir("cli-generate-gentor-metal-rotors");
    fs::write(dir.join("input.xyz"), metal_ligand_xyz()).unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "gentor",
            "-i",
            "input.xyz",
            "-o",
            "traj.xyz",
            "--auto-torsions",
            "--rotor-mode",
            "chemical",
            "--count",
            "1",
            "--report",
            "metal-report.txt",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("found no torsions"));
    assert!(stderr.contains("chemical-direct-metal-coordination="));
    assert!(!dir.join("traj.xyz").exists());
    let report = fs::read_to_string(dir.join("metal-report.txt")).unwrap();
    assert!(report.contains("accepted_frames: 0"));
    assert!(report.contains("status=rejected reason=chemical-direct-metal-coordination"));

    let simple = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "gentor",
            "-i",
            "input.xyz",
            "-o",
            "traj.xyz",
            "--auto-torsions",
            "--rotor-mode",
            "simple",
            "--count",
            "1",
            "--angle-step",
            "180",
            "--collision-min-distance",
            "0.0",
        ])
        .output()
        .unwrap();
    assert!(simple.status.success());
    let stdout = String::from_utf8_lossy(&simple.stdout);
    assert!(stdout.contains("Rotor mode: simple"));
    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert!(traj.contains("gentor_torsions='1-2-3-4'"));
    assert!(traj.contains("gentor_rotor_mode=simple"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_gentor_chemical_rotor_mode_skips_aromatic_hetero_bonds() {
    let dir = temp_dir("cli-generate-gentor-aromatic-rotors");
    fs::write(dir.join("input.xyz"), anisole_xyz()).unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "gentor",
            "-i",
            "input.xyz",
            "-o",
            "traj.xyz",
            "--auto-torsions",
            "--rotor-mode",
            "chemical",
            "--count",
            "1",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("found no torsions"));

    let simple = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "gentor",
            "-i",
            "input.xyz",
            "-o",
            "traj.xyz",
            "--auto-torsions",
            "--rotor-mode",
            "simple",
            "--count",
            "1",
            "--angle-step",
            "180",
            "--collision-min-distance",
            "0.0",
        ])
        .output()
        .unwrap();
    assert!(simple.status.success());
    let stdout = String::from_utf8_lossy(&simple.stdout);
    assert!(stdout.contains("Rotor mode: simple"));
    assert!(stdout.contains("Torsions:"));
    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert!(traj.contains("gentor_rotor_mode=simple"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_gentor_chemical_rotor_mode_skips_conjugated_bridges() {
    let dir = temp_dir("cli-generate-gentor-conjugated-bridge");
    fs::write(dir.join("input.xyz"), conjugated_diene_xyz()).unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "gentor",
            "-i",
            "input.xyz",
            "-o",
            "traj.xyz",
            "--auto-torsions",
            "--rotor-mode",
            "chemical",
            "--count",
            "1",
            "--report",
            "diene-report.txt",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("found no torsions"));
    assert!(stderr.contains("chemical-conjugated-bridge=1"));
    let report = fs::read_to_string(dir.join("diene-report.txt")).unwrap();
    assert!(report.contains(
        "bond=2-3 elements=C-C status=rejected reason=chemical-conjugated-bridge torsion=-"
    ));

    let simple = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "gentor",
            "-i",
            "input.xyz",
            "-o",
            "traj.xyz",
            "--auto-torsions",
            "--rotor-mode",
            "simple",
            "--count",
            "1",
            "--angle-step",
            "180",
            "--collision-min-distance",
            "0.0",
        ])
        .output()
        .unwrap();
    assert!(simple.status.success());
    let stdout = String::from_utf8_lossy(&simple.stdout);
    assert!(stdout.contains("Torsions: 1-2-3-4"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_gentor_chemical_rotor_mode_keeps_aryl_alkyl_bonds() {
    let dir = temp_dir("cli-generate-gentor-aryl-alkyl");
    fs::write(dir.join("input.xyz"), ethylbenzene_xyz()).unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "gentor",
            "-i",
            "input.xyz",
            "-o",
            "traj.xyz",
            "--auto-torsions",
            "--rotor-mode",
            "chemical",
            "--count",
            "1",
            "--angle-step",
            "180",
            "--collision-min-distance",
            "0.0",
            "--report",
            "ethylbenzene-report.txt",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Rotor mode: chemical"));
    assert!(stdout.contains("Torsions: 2-1-7-8"));
    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert!(traj.contains("gentor_torsions='2-1-7-8'"));
    assert!(traj.contains("gentor_rotor_mode=chemical"));
    let report = fs::read_to_string(dir.join("ethylbenzene-report.txt")).unwrap();
    assert!(
        report.contains("bond=1-7 elements=C-C status=accepted reason=accepted torsion=2-1-7-8")
    );
    assert!(!report.contains("bond=1-7 elements=C-C status=rejected"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_gentor_reports_geometry_dedup_rejections() {
    let dir = temp_dir("cli-generate-gentor-dedup");
    fs::write(dir.join("input.xyz"), collinear_xyz()).unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "gentor",
            "-i",
            "input.xyz",
            "-o",
            "traj.xyz",
            "--torsion",
            "1-2-3-4",
            "--count",
            "2",
            "--seed",
            "3",
            "--angle-step",
            "180",
            "--collision-min-distance",
            "0.0",
            "--dedup-thresh",
            "0.000001",
            "--max-attempts",
            "10",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("accepted 1 of 2"));
    assert!(stderr.contains("rejected_geometry_duplicate=1"));
    assert!(!dir.join("traj.xyz").exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_gentor_requires_torsion_list() {
    let dir = temp_dir("cli-generate-gentor-missing-torsion");
    fs::write(dir.join("input.xyz"), chain_xyz()).unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["generate", "gentor", "-i", "input.xyz", "-o", "traj.xyz"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("requires at least one --torsion"));
    let _ = fs::remove_dir_all(dir);
}
