mod common;

use common::{bin, temp_dir};
use std::fs;
use std::process::Command;

fn chain_xyz() -> &'static str {
    "4\n0 1\nC 0.0 0.0 0.0\nC 1.5 0.0 0.0\nC 3.0 0.0 0.0\nC 4.2 1.0 0.0\n"
}

fn five_atom_chain_xyz() -> &'static str {
    "5\n0 1\nC 0.0 0.0 0.0\nC 1.5 0.0 0.0\nC 3.0 0.0 0.0\nC 4.2 1.0 0.0\nC 5.5 1.2 0.5\n"
}

fn collinear_xyz() -> &'static str {
    "4\n0 1\nC 0.0 0.0 0.0\nC 1.5 0.0 0.0\nC 3.0 0.0 0.0\nC 4.5 0.0 0.0\n"
}

fn amide_xyz() -> &'static str {
    "4\n0 1\nO 0.0 0.0 0.0\nC 1.23 0.0 0.0\nN 2.56 0.0 0.0\nC 3.98 0.3 0.0\n"
}

fn metal_ligand_xyz() -> &'static str {
    "4\n0 1\nC 0.0 0.0 0.0\nFe 1.6 0.0 0.0\nN 3.2 0.0 0.0\nC 4.4 0.4 0.0\n"
}

fn anisole_xyz() -> &'static str {
    "8\n0 1\nC 1.400 0.000 0.000\nC 0.700 1.212 0.000\nC -0.700 1.212 0.000\nC -1.400 0.000 0.000\nC -0.700 -1.212 0.000\nC 0.700 -1.212 0.000\nO 2.760 0.000 0.000\nC 4.180 0.000 0.000\n"
}

fn hydrogen_xyz() -> &'static str {
    "1\n0 1\nH 0.0 0.0 0.0\n"
}

fn chlorine_xyz() -> &'static str {
    "1\n0 1\nCl 0.0 0.0 0.0\n"
}

fn fixed_host_xyz() -> &'static str {
    "1\n0 1\nCl 10.0 -1.0 0.5\n"
}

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

#[test]
fn cli_generate_genmer_writes_reproducible_assemblies_and_report() {
    let dir = temp_dir("cli-generate-genmer");
    fs::write(dir.join("h.xyz"), hydrogen_xyz()).unwrap();
    fs::write(dir.join("cl.xyz"), chlorine_xyz()).unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "genmer",
            "--fragment",
            "h.xyz",
            "--copies",
            "2",
            "--fragment",
            "cl.xyz",
            "--copies",
            "1",
            "-o",
            "traj.xyz",
            "--count",
            "3",
            "--seed",
            "17",
            "--box-size",
            "6.0",
            "--min-distance",
            "0.1",
            "--dedup-thresh",
            "0.000001",
            "--report",
            "genmer-report.txt",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Genmer generated 3 assembly frame"));
    assert!(stdout.contains("Fragments: 2 type"));
    assert!(stdout.contains("rejected_geometry_duplicate=0"));
    assert!(stdout.contains("Wrote traj.xyz"));

    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert_eq!(traj.matches("generator=genmer").count(), 3);
    assert!(traj.contains("genmer_total_copies=3"));
    assert!(traj.contains("genmer_dedup_thresh=0.000001"));
    assert!(traj.contains("\nCl "));

    let report = fs::read_to_string(dir.join("genmer-report.txt")).unwrap();
    assert!(report.contains("SayukiClus genmer report"));
    assert!(report.contains("copies=2 atoms=1"));
    assert!(report.contains("dedup_threshold: 0.000001"));

    let repeat = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "genmer",
            "--fragment",
            "h.xyz",
            "--copies",
            "2",
            "--fragment",
            "cl.xyz",
            "--copies",
            "1",
            "-o",
            "traj-repeat.xyz",
            "--count",
            "3",
            "--seed",
            "17",
            "--box-size",
            "6.0",
            "--min-distance",
            "0.1",
            "--dedup-thresh",
            "0.000001",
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
fn cli_generate_genmer_loads_config_fragment_arrays() {
    let dir = temp_dir("cli-generate-genmer-config");
    fs::write(dir.join("h.xyz"), hydrogen_xyz()).unwrap();
    fs::write(dir.join("cl.xyz"), chlorine_xyz()).unwrap();
    fs::write(
        dir.join("genmer.toml"),
        "[generate]\noutput = \"traj.xyz\"\ncount = 2\nseed = 19\n\n[genmer]\nfragments = [\"h.xyz\", \"cl.xyz\"]\ncopies = [2, 1]\nhost_fragment = 2\nmin_radius = 2.0\nmax_radius = 2.0\nhost_guest_min_distance = 1.5\nhost_guest_max_distance = 2.5\nhost_guest_distance_windows = [\"0.5-1.0\", \"1.5-2.5\"]\nhost_guest_hosts = [2]\nhost_guest_guests = [1]\npair_min_distances = [\"1-2:1.5\"]\npair_max_distances = [\"1-2:2.5\"]\npair_centroid_min_distances = [\"1-2:1.5\"]\npair_centroid_max_distances = [\"1-2:2.5\"]\npair_distance_windows = [\"1-2:0.5-1.0\", \"1-2:1.5-2.5\"]\npair_centroid_distance_windows = [\"1-2:0.5-1.0\", \"1-2:1.5-2.5\"]\nbox_size = 6.0\nmin_distance = 0.1\ndedup_thresh = 0.001\ndedup_mode = \"fragment\"\nfragment_labels = [\"1:guest\", \"2:host\"]\nhost_guest_regions = [\"0,0,0:0.0-10.0\"]\nhost_guest_region_labels = [\"1:pocket\"]\nhost_guest_region_requirements = [\"site:pocket=1\"]\nacceptance_quotas = [\"all=2\", \"region:1=2\"]\nallow_partial = true\nreport = \"genmer-report.txt\"\n",
    )
    .unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["generate", "genmer", "--config", "genmer.toml"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Genmer generated 2 assembly frame"));
    assert!(stdout.contains("Fragments: 2 type(s), 3 total copies"));
    assert!(stdout.contains("Fixed fragment: 2"));
    assert!(stdout.contains("Dedup mode: fragment"));
    assert!(stdout.contains("Fragment labels: 2"));
    assert!(stdout.contains("Host-guest region labels: 1"));
    assert!(stdout.contains("Host-guest region requirements: 1"));
    assert!(stdout.contains("Acceptance quotas: 2"));
    assert!(stdout.contains("Placement radius: min=2, max=2"));
    assert!(stdout.contains("Host-guest distance: min=1.5, max=2.5, windows=2"));
    assert!(stdout.contains("Host-guest selector: hosts=2, guests=1"));
    assert!(stdout.contains("Pair distance rules: min=1, max=1"));
    assert!(stdout.contains("Pair centroid distance rules: min=1, max=1"));
    assert!(stdout.contains("Pair distance windows: 2"));
    assert!(stdout.contains("Pair centroid distance windows: 2"));

    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert_eq!(traj.matches("generator=genmer").count(), 2);
    assert!(traj.contains("genmer_total_copies=3"));
    assert!(traj.contains("genmer_dedup_mode=fragment"));
    assert!(traj.contains("genmer_fragment_labels='1:guest,2:host'"));
    assert!(traj.contains("genmer_host_guest_region_labels='1:pocket'"));
    assert!(traj.contains("genmer_host_guest_region_requirements='site:pocket=1'"));
    assert!(traj.contains("genmer_acceptance_quotas='all=2,region:1=2'"));
    assert!(traj.contains("genmer_fixed_fragment=2"));
    assert!(traj.contains("genmer_min_radius=2.000000"));
    assert!(traj.contains("genmer_max_radius=2.000000"));
    assert!(traj.contains("genmer_host_guest_min_distance=1.500000"));
    assert!(traj.contains("genmer_host_guest_max_distance=2.500000"));
    assert!(
        traj.contains("genmer_host_guest_distance_windows='0.500000-1.000000, 1.500000-2.500000'")
    );
    assert!(traj.contains("genmer_host_guest_hosts='2'"));
    assert!(traj.contains("genmer_host_guest_guests='1'"));
    assert!(traj.contains("genmer_pair_min_distances='1-2:1.500000'"));
    assert!(traj.contains("genmer_pair_max_distances='1-2:2.500000'"));
    assert!(traj.contains("genmer_pair_centroid_min_distances='1-2:1.500000'"));
    assert!(traj.contains("genmer_pair_centroid_max_distances='1-2:2.500000'"));
    assert!(traj
        .contains("genmer_pair_distance_windows='1-2:0.500000-1.000000, 1-2:1.500000-2.500000'"));
    assert!(traj.contains(
        "genmer_pair_centroid_distance_windows='1-2:0.500000-1.000000, 1-2:1.500000-2.500000'"
    ));
    let report = fs::read_to_string(dir.join("genmer-report.txt")).unwrap();
    assert!(report.contains("copies=2 atoms=1"));
    assert!(report.contains("dedup_mode: fragment"));
    assert!(report.contains("fragment_labels: 1:guest,2:host"));
    assert!(report.contains("acceptance_quotas: all=2,region:1=2"));
    assert!(report.contains("allow_partial: true"));
    assert!(report.contains("host_guest_region_labels: 1:pocket"));
    assert!(report.contains("host_guest_region_requirements: site:pocket=1"));
    assert!(report.contains("fixed_fragment: 2"));
    assert!(report.contains("placement_min_radius: 2.000000"));
    assert!(report.contains("placement_max_radius: 2.000000"));
    assert!(report.contains("host_guest_min_distance: 1.500000"));
    assert!(report.contains("host_guest_max_distance: 2.500000"));
    assert!(report.contains("host_guest_distance_windows: 0.500000-1.000000, 1.500000-2.500000"));
    assert!(report.contains("host_guest_hosts: 2"));
    assert!(report.contains("host_guest_guests: 1"));
    assert!(report.contains("pair_min_distances: 1-2:1.500000"));
    assert!(report.contains("pair_max_distances: 1-2:2.500000"));
    assert!(report.contains("pair_centroid_min_distances: 1-2:1.500000"));
    assert!(report.contains("pair_centroid_max_distances: 1-2:2.500000"));
    assert!(report.contains("pair_distance_windows: 1-2:0.500000-1.000000, 1-2:1.500000-2.500000"));
    assert!(report
        .contains("pair_centroid_distance_windows: 1-2:0.500000-1.000000, 1-2:1.500000-2.500000"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_genmer_allows_partial_output() {
    let dir = temp_dir("cli-generate-genmer-partial");
    fs::write(dir.join("h.xyz"), hydrogen_xyz()).unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "genmer",
            "--fragment",
            "h.xyz",
            "--count",
            "2",
            "--box-size",
            "4.0",
            "--min-distance",
            "0.0",
            "--host-guest-region",
            "0,0,0:0.0-100.0",
            "--acceptance-quota",
            "region:1=1",
            "--max-attempts",
            "5",
            "--allow-partial",
            "--report",
            "partial-report.txt",
            "-o",
            "partial.xyz",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Partial output: accepted 1 of 2 requested frame"));
    let traj = fs::read_to_string(dir.join("partial.xyz")).unwrap();
    assert_eq!(traj.matches("generator=genmer").count(), 1);
    let report = fs::read_to_string(dir.join("partial-report.txt")).unwrap();
    assert!(report.contains("partial_output: true"));
    assert!(report.contains("allow_partial: true"));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_genmer_loads_host_guest_centroid_config() {
    let dir = temp_dir("cli-generate-genmer-host-guest-centroid-config");
    fs::write(dir.join("host.xyz"), chlorine_xyz()).unwrap();
    fs::write(
        dir.join("guest.xyz"),
        "2\n0 1\nH -0.5 0.0 0.0\nH 0.5 0.0 0.0\n",
    )
    .unwrap();
    fs::write(
        dir.join("genmer.toml"),
        r#"[generate]
output = "traj.xyz"
count = 1
seed = 41

[genmer]
fragments = ["host.xyz", "guest.xyz"]
host_fragment = 1
min_radius = 2.0
max_radius = 2.0
host_guest_centroid_min_distance = 1.9
host_guest_centroid_max_distance = 2.1
host_guest_centroid_distance_windows = ["0.5-1.0", "1.9-2.1"]
host_guest_centers = ["0,0,0", "10,0,0"]
host_guest_regions = ["0,0,0:1.9-2.1"]
box_size = 6.0
min_distance = 0.0
report = "genmer-report.txt"
"#,
    )
    .unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["generate", "genmer", "--config", "genmer.toml"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains(
        "Host-guest centroid distance: min=1.9, max=2.1, windows=2, centers=2, regions=1"
    ));

    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert!(traj.contains("genmer_host_guest_centroid_min_distance=1.900000"));
    assert!(traj.contains("genmer_host_guest_centroid_max_distance=2.100000"));
    assert!(traj.contains(
        "genmer_host_guest_centroid_distance_windows='0.500000-1.000000, 1.900000-2.100000'"
    ));
    assert!(traj.contains(
        "genmer_host_guest_centers='0.000000,0.000000,0.000000; 10.000000,0.000000,0.000000'"
    ));
    assert!(
        traj.contains("genmer_host_guest_regions='0.000000,0.000000,0.000000:1.900000-2.100000'")
    );

    let report = fs::read_to_string(dir.join("genmer-report.txt")).unwrap();
    assert!(report.contains("host_guest_centroid_min_distance: 1.900000"));
    assert!(report.contains("host_guest_centroid_max_distance: 2.100000"));
    assert!(report
        .contains("host_guest_centroid_distance_windows: 0.500000-1.000000, 1.900000-2.100000"));
    assert!(report
        .contains("host_guest_centers: 0.000000,0.000000,0.000000; 10.000000,0.000000,0.000000"));
    assert!(report.contains("host_guest_regions: 0.000000,0.000000,0.000000:1.900000-2.100000"));
    assert!(report.contains("host_guest_centroid_region_rejected: 0"));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_genmer_loads_host_guest_axis_plane_config() {
    let dir = temp_dir("cli-generate-genmer-axis-plane");
    fs::write(
        dir.join("guest.xyz"),
        "2\n0 1\nH -0.5 0.0 0.0\nH 0.5 0.0 0.0\n",
    )
    .unwrap();
    fs::write(
        dir.join("genmer.toml"),
        r#"[genmer]
fragments = ["guest.xyz"]
placement_center = [0.0, 0.0, 2.0]
min_radius = 0.0
max_radius = 0.0
host_guest_centers = ["0,0,0"]
host_guest_axis = [0.0, 0.0, 1.0]
host_guest_axis_min_projection = 1.9
host_guest_axis_max_projection = 2.1
host_guest_axis_max_radius = 0.01
host_guest_plane_normal = [0.0, 0.0, 1.0]
host_guest_plane_side = "positive"
box_size = 6.0
min_distance = 0.0
count = 1
seed = 47
output = "traj.xyz"
report = "genmer-report.txt"
"#,
    )
    .unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["generate", "genmer", "--config", "genmer.toml"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Host-guest region: centers=1, regions=0, axis=on, plane=positive"));

    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert!(traj.contains("genmer_host_guest_axis='0.000000,0.000000,1.000000'"));
    assert!(traj.contains("genmer_host_guest_axis_min_projection=1.900000"));
    assert!(traj.contains("genmer_host_guest_axis_max_projection=2.100000"));
    assert!(traj.contains("genmer_host_guest_axis_max_radius=0.010000"));
    assert!(traj.contains("genmer_host_guest_plane_normal='0.000000,0.000000,1.000000'"));
    assert!(traj.contains("genmer_host_guest_plane_side=positive"));

    let report = fs::read_to_string(dir.join("genmer-report.txt")).unwrap();
    assert!(report.contains("host_guest_axis: 0.000000,0.000000,1.000000"));
    assert!(report.contains("host_guest_axis_min_projection: 1.900000"));
    assert!(report.contains("host_guest_plane_side: positive"));
    assert!(report.contains("host_guest_region_checked: 1"));
    assert!(report.contains("host_guest_region_passed: 1"));
    assert!(report.contains("host_guest_region_plane_side_rejected: 0"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_genmer_accepts_host_guest_selectors() {
    let dir = temp_dir("cli-generate-genmer-host-guest-selectors");
    fs::write(dir.join("host-a.xyz"), "1\n0 1\nCl 0.0 0.0 0.0\n").unwrap();
    fs::write(dir.join("host-b.xyz"), "1\n0 1\nCl 10.0 0.0 0.0\n").unwrap();
    fs::write(dir.join("guest.xyz"), hydrogen_xyz()).unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "genmer",
            "--fragment",
            "host-a.xyz",
            "--fragment",
            "host-b.xyz",
            "--fragment",
            "guest.xyz",
            "--fixed-fragments",
            "1,2",
            "--placement-center",
            "0,0,0",
            "--min-radius",
            "2.0",
            "--max-radius",
            "2.0",
            "--host-guest-max-distance",
            "3.0",
            "--host-guest-hosts",
            "1",
            "--host-guest-guests",
            "3",
            "--min-distance",
            "0.0",
            "--count",
            "1",
            "--seed",
            "23",
            "-o",
            "traj.xyz",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Host-guest selector: hosts=1, guests=3"));
    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert!(traj.contains("genmer_host_guest_hosts='1'"));
    assert!(traj.contains("genmer_host_guest_guests='3'"));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_genmer_accepts_centroid_dedup_mode() {
    let dir = temp_dir("cli-generate-genmer-centroid-dedup");
    fs::write(dir.join("h.xyz"), hydrogen_xyz()).unwrap();
    fs::write(dir.join("cl.xyz"), chlorine_xyz()).unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "genmer",
            "--fragment",
            "h.xyz",
            "--copies",
            "2",
            "--fragment",
            "cl.xyz",
            "--copies",
            "1",
            "--dedup-mode",
            "centroid",
            "--dedup-thresh",
            "0.001",
            "--min-distance",
            "0.0",
            "--count",
            "1",
            "--seed",
            "29",
            "-o",
            "traj.xyz",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Dedup mode: centroid"));
    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert!(traj.contains("genmer_dedup_mode=centroid"));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_genmer_accepts_symmetry_dedup_mode() {
    let dir = temp_dir("cli-generate-genmer-symmetry-dedup");
    fs::write(dir.join("h.xyz"), hydrogen_xyz()).unwrap();
    fs::write(dir.join("cl.xyz"), chlorine_xyz()).unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "genmer",
            "--fragment",
            "h.xyz",
            "--copies",
            "2",
            "--fragment",
            "cl.xyz",
            "--copies",
            "1",
            "--dedup-mode",
            "symmetry",
            "--dedup-thresh",
            "0.001",
            "--fragment-label",
            "1:guest,2:guest",
            "--host-guest-region",
            "0,0,0:0.0-100.0",
            "--host-guest-region-label",
            "1:pocket",
            "--host-guest-region-requirement",
            "site:pocket=1",
            "--min-distance",
            "0.0",
            "--count",
            "1",
            "--seed",
            "31",
            "-o",
            "traj.xyz",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Dedup mode: symmetry"));
    assert!(stdout.contains("Fragment labels: 2"));
    assert!(stdout.contains("Host-guest region labels: 1"));
    assert!(stdout.contains("Host-guest region requirements: 1"));
    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert!(traj.contains("genmer_dedup_mode=symmetry"));
    assert!(traj.contains("genmer_fragment_labels='1:guest,2:guest'"));
    assert!(traj.contains("genmer_host_guest_region_labels='1:pocket'"));
    assert!(traj.contains("genmer_host_guest_region_requirements='site:pocket=1'"));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_genmer_keeps_fixed_fragment_in_place() {
    let dir = temp_dir("cli-generate-genmer-fixed-host");
    fs::write(dir.join("host.xyz"), fixed_host_xyz()).unwrap();
    fs::write(dir.join("h.xyz"), hydrogen_xyz()).unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "genmer",
            "--fragment",
            "host.xyz",
            "--fixed-fragment",
            "1",
            "--fragment",
            "h.xyz",
            "--copies",
            "1",
            "-o",
            "traj.xyz",
            "--count",
            "1",
            "--seed",
            "23",
            "--box-size",
            "4.0",
            "--min-radius",
            "2.0",
            "--max-radius",
            "2.0",
            "--host-guest-min-distance",
            "1.9",
            "--host-guest-max-distance",
            "2.1",
            "--min-distance",
            "0.0",
            "--report",
            "genmer-report.txt",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Fixed fragment: 1"));
    assert!(stdout.contains("Placement radius: min=2, max=2"));
    assert!(stdout.contains("Host-guest distance: min=1.9, max=2.1"));

    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert!(traj.contains("genmer_fixed_fragment=1"));
    assert!(traj.contains("genmer_min_radius=2.000000"));
    assert!(traj.contains("genmer_max_radius=2.000000"));
    assert!(traj.contains("genmer_host_guest_min_distance=1.900000"));
    assert!(traj.contains("genmer_host_guest_max_distance=2.100000"));
    assert!(traj.contains("Cl    10.0000000000    -1.0000000000     0.5000000000"));
    let report = fs::read_to_string(dir.join("genmer-report.txt")).unwrap();
    assert!(report.contains("fixed_fragment: 1"));
    assert!(report.contains("placement_min_radius: 2.000000"));
    assert!(report.contains("placement_max_radius: 2.000000"));
    assert!(report.contains("host_guest_min_distance: 1.900000"));
    assert!(report.contains("host_guest_max_distance: 2.100000"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_genmer_keeps_multiple_fixed_fragments_in_place() {
    let dir = temp_dir("cli-generate-genmer-multi-fixed-host");
    fs::write(dir.join("host-a.xyz"), "1\n0 1\nCl 0.0 0.0 0.0\n").unwrap();
    fs::write(dir.join("host-b.xyz"), "1\n0 1\nF 4.0 0.0 0.0\n").unwrap();
    fs::write(dir.join("guest.xyz"), hydrogen_xyz()).unwrap();
    fs::write(
        dir.join("genmer.toml"),
        "[genmer]\nfragments = [\"host-a.xyz\", \"host-b.xyz\", \"guest.xyz\"]\nfixed_fragments = [1, 2]\nmin_radius = 0.0\nmax_radius = 0.0\nbox_size = 4.0\nmin_distance = 0.0\ncount = 1\nseed = 37\noutput = \"traj.xyz\"\nreport = \"genmer-report.txt\"\n",
    )
    .unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["generate", "genmer", "--config", "genmer.toml"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Fixed fragments: 1,2"));

    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert!(traj.contains("genmer_fixed_fragments='1,2'"));
    assert!(traj.contains("Cl     0.0000000000     0.0000000000     0.0000000000"));
    assert!(traj.contains("F      4.0000000000     0.0000000000     0.0000000000"));
    assert!(traj.contains("H      2.0000000000     0.0000000000     0.0000000000"));
    let report = fs::read_to_string(dir.join("genmer-report.txt")).unwrap();
    assert!(report.contains("fixed_fragment: off"));
    assert!(report.contains("fixed_fragments: 1,2"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_genmer_uses_explicit_placement_center() {
    let dir = temp_dir("cli-generate-genmer-placement-center");
    fs::write(dir.join("h.xyz"), hydrogen_xyz()).unwrap();
    fs::write(
        dir.join("genmer.toml"),
        "[genmer]\nfragments = [\"h.xyz\"]\nplacement_center = [10.0, 20.0, 30.0]\nmin_radius = 0.0\nmax_radius = 0.0\nbox_size = 4.0\nmin_distance = 0.0\ncount = 1\nseed = 31\noutput = \"traj.xyz\"\nreport = \"genmer-report.txt\"\n",
    )
    .unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["generate", "genmer", "--config", "genmer.toml"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Placement center: 10.000000,20.000000,30.000000"));
    assert!(stdout.contains("Placement radius: min=0, max=0"));

    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert!(traj.contains("genmer_placement_center='10.000000,20.000000,30.000000'"));
    assert!(traj.contains("H     10.0000000000    20.0000000000    30.0000000000"));
    let report = fs::read_to_string(dir.join("genmer-report.txt")).unwrap();
    assert!(report.contains("placement_center: 10.000000,20.000000,30.000000"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_genmer_requires_fragments() {
    let dir = temp_dir("cli-generate-genmer-missing-fragments");
    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["generate", "genmer", "-o", "traj.xyz"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("requires at least one --fragment"));
    let _ = fs::remove_dir_all(dir);
}
