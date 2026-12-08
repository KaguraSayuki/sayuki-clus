mod common;

use common::generate::{chlorine_xyz, fixed_host_xyz, hydrogen_xyz};
use common::{bin, temp_dir};
use std::fs;
use std::process::Command;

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
    assert!(report.contains("generation_summary:"));
    assert!(report
        .contains("  requested=3 accepted=3 attempts=3 total_rejected=0 acceptance_rate=100.00%"));
    assert!(report.contains("  dominant_rejections: none"));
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
fn cli_generate_genmer_accepts_orca_inline_fragment() {
    let dir = temp_dir("cli-generate-genmer-inp");
    fs::write(dir.join("h.inp"), "! hf-3c\n* xyz 0 1\nH 0.0 0.0 0.0\n*\n").unwrap();
    fs::write(dir.join("cl.xyz"), chlorine_xyz()).unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "genmer",
            "--fragment",
            "h.inp",
            "--copies",
            "1",
            "--fragment",
            "cl.xyz",
            "--copies",
            "1",
            "-o",
            "traj.xyz",
            "--count",
            "1",
            "--seed",
            "7",
            "--box-size",
            "4.0",
            "--min-distance",
            "0.1",
            "-q",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert!(traj.contains("generator=genmer"));
    assert!(traj.contains("\nH "));
    assert!(traj.contains("\nCl "));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_genmer_applies_host_guest_placement_preset() {
    let dir = temp_dir("cli-generate-genmer-host-guest-preset");
    fs::write(dir.join("host.xyz"), hydrogen_xyz()).unwrap();
    fs::write(dir.join("guest.xyz"), chlorine_xyz()).unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "genmer",
            "--fragment",
            "host.xyz",
            "--fragment",
            "guest.xyz",
            "--placement-preset",
            "host-guest",
            "--box-size",
            "6.0",
            "--min-distance",
            "0.1",
            "--count",
            "1",
            "--seed",
            "21",
            "--report",
            "genmer-report.txt",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Placement preset: host-guest"));
    assert!(stdout.contains("Fixed fragment: 1"));
    assert!(stdout.contains("Placement radius: min=2, max=3"));
    assert!(stdout.contains("Host-guest distance: min=0.1, max=3"));

    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert!(traj.contains("genmer_placement_preset=host-guest"));
    assert!(traj.contains("genmer_fixed_fragment=1"));
    assert!(traj.contains("genmer_min_radius=2.000000"));
    assert!(traj.contains("genmer_max_radius=3.000000"));
    assert!(traj.contains("genmer_host_guest_min_distance=0.100000"));
    assert!(traj.contains("genmer_host_guest_max_distance=3.000000"));
    assert!(traj.contains("genmer_host_guest_centroid_max_distance=3.000000"));
    let report = fs::read_to_string(dir.join("genmer-report.txt")).unwrap();
    assert!(report.contains("placement_preset: host-guest"));
    assert!(report.contains("fixed_fragment: 1"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_genmer_config_surface_preset_keeps_explicit_overrides() {
    let dir = temp_dir("cli-generate-genmer-surface-preset");
    fs::write(dir.join("surface.xyz"), hydrogen_xyz()).unwrap();
    fs::write(dir.join("guest.xyz"), chlorine_xyz()).unwrap();
    fs::write(
        dir.join("genmer.toml"),
        "[genmer]\nfragments = [\"surface.xyz\", \"guest.xyz\"]\nplacement_preset = \"surface\"\nplacement_center = [0.0, 0.0, 2.0]\nmin_radius = 0.0\nmax_radius = 0.0\nbox_size = 6.0\nmin_distance = 0.0\ncount = 1\nseed = 23\noutput = \"traj.xyz\"\nreport = \"genmer-report.txt\"\n",
    )
    .unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["generate", "genmer", "--config", "genmer.toml"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Placement preset: surface"));
    assert!(stdout.contains("Fixed fragment: 1"));
    assert!(stdout.contains("Placement center: 0.000000,0.000000,2.000000"));
    assert!(stdout.contains("Placement radius: min=0, max=0"));
    assert!(stdout.contains("Host-guest region: centers=0, regions=0, axis=off, plane=positive"));

    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert!(traj.contains("genmer_placement_preset=surface"));
    assert!(traj.contains("genmer_fixed_fragment=1"));
    assert!(traj.contains("genmer_placement_center='0.000000,0.000000,2.000000'"));
    assert!(traj.contains("genmer_min_radius=0.000000"));
    assert!(traj.contains("genmer_max_radius=0.000000"));
    assert!(traj.contains("genmer_host_guest_centroid_min_distance=1.500000"));
    assert!(traj.contains("genmer_host_guest_plane_normal='0.000000,0.000000,1.000000'"));
    assert!(traj.contains("genmer_host_guest_plane_side=positive"));
    let report = fs::read_to_string(dir.join("genmer-report.txt")).unwrap();
    assert!(report.contains("placement_preset: surface"));
    assert!(report.contains("host_guest_plane_side: positive"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_genmer_writes_diagnostic_report_on_strict_failure() {
    let dir = temp_dir("cli-generate-genmer-failure-report");
    fs::write(dir.join("host.xyz"), hydrogen_xyz()).unwrap();
    fs::write(dir.join("guest.xyz"), chlorine_xyz()).unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "generate",
            "genmer",
            "--fragment",
            "host.xyz",
            "--fragment",
            "guest.xyz",
            "--fixed-fragment",
            "1",
            "--min-radius",
            "2.0",
            "--max-radius",
            "2.0",
            "--min-distance",
            "0.0",
            "--host-guest-max-distance",
            "0.1",
            "--count",
            "1",
            "--max-attempts",
            "5",
            "--report",
            "genmer-report.txt",
            "--assembly-table",
            "assembly-table.tsv",
            "--rejection-audit",
            "rejection-audit.tsv",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("accepted 0 of 1"));
    assert!(stderr.contains("rejected_distance_constraint=5"));
    assert!(stderr.contains("wrote diagnostic report genmer-report.txt"));
    assert!(stderr.contains("wrote assembly table assembly-table.tsv"));
    assert!(stderr.contains("wrote rejection audit rejection-audit.tsv"));
    assert!(!dir.join("traj.xyz").exists());

    let report = fs::read_to_string(dir.join("genmer-report.txt")).unwrap();
    assert!(report.contains("accepted_frames: 0"));
    assert!(report.contains("partial_output: true"));
    assert!(report.contains("generation_summary:"));
    assert!(report
        .contains("  requested=1 accepted=0 attempts=5 total_rejected=5 acceptance_rate=0.00%"));
    assert!(report.contains("  dominant_rejections: distance_constraint=5"));
    assert!(report.contains("host_guest_distance_max_rejected: 5"));
    assert!(report.contains("adaptive_attempt_hints:"));
    let table = fs::read_to_string(dir.join("assembly-table.tsv")).unwrap();
    assert_eq!(table, "frame\tattempt\tatom_count\n");
    let rejection_audit = fs::read_to_string(dir.join("rejection-audit.tsv")).unwrap();
    assert!(rejection_audit.starts_with("attempt\tcategory\treason\tdetail\n"));
    assert_eq!(rejection_audit.lines().count(), 6);
    assert!(rejection_audit.contains("1\tdistance_constraint\thost_guest_max_distance\t\n"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_genmer_loads_config_fragment_arrays() {
    let dir = temp_dir("cli-generate-genmer-config");
    fs::write(dir.join("h.xyz"), hydrogen_xyz()).unwrap();
    fs::write(dir.join("cl.xyz"), chlorine_xyz()).unwrap();
    fs::write(
        dir.join("genmer.toml"),
        "[generate]\noutput = \"traj.xyz\"\ncount = 2\nseed = 19\n\n[genmer]\nfragments = [\"h.xyz\", \"cl.xyz\"]\ncopies = [2, 1]\nhost_fragment = 2\nmin_radius = 2.0\nmax_radius = 2.0\nhost_guest_min_distance = 1.5\nhost_guest_max_distance = 2.5\nhost_guest_distance_windows = [\"0.5-1.0\", \"1.5-2.5\"]\nhost_guest_hosts = [2]\nhost_guest_guests = [1]\npair_min_distances = [\"1-2:1.5\"]\npair_max_distances = [\"1-2:2.5\"]\npair_centroid_min_distances = [\"1-2:1.5\"]\npair_centroid_max_distances = [\"1-2:2.5\"]\npair_distance_windows = [\"1-2:0.5-1.0\", \"1-2:1.5-2.5\"]\npair_centroid_distance_windows = [\"1-2:0.5-1.0\", \"1-2:1.5-2.5\"]\nbox_size = 6.0\nmin_distance = 0.1\ndedup_thresh = 0.001\ndedup_mode = \"fragment\"\ndedup_quantize = 0.000001\ndedup_audit = \"duplicate-audit.tsv\"\nassembly_table = \"assembly-table.tsv\"\nrejection_audit = \"rejection-audit.tsv\"\nfragment_labels = [\"1:guest\", \"2:host\"]\nhost_guest_regions = [\"0,0,0:0.0-10.0\"]\nhost_guest_region_labels = [\"1:pocket\"]\nhost_guest_region_requirements = [\"site:pocket=1\"]\nacceptance_quotas = [\"all=2\", \"region:1=2\"]\nallow_partial = true\nreport = \"genmer-report.txt\"\n",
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
    assert!(stdout.contains("Dedup quantize: 0.000001"));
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
    assert!(stdout.contains("Wrote duplicate audit duplicate-audit.tsv"));
    assert!(stdout.contains("Wrote assembly table assembly-table.tsv"));
    assert!(stdout.contains("Wrote rejection audit rejection-audit.tsv"));

    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert_eq!(traj.matches("generator=genmer").count(), 2);
    assert!(traj.contains("genmer_total_copies=3"));
    assert!(traj.contains("genmer_dedup_mode=fragment"));
    assert!(traj.contains("genmer_dedup_quantize=0.000001"));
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
    assert!(report.contains("dedup_quantize: 0.000001"));
    assert!(report.contains("dedup_audit: duplicate-audit.tsv"));
    assert!(report.contains("assembly_table: assembly-table.tsv"));
    assert!(report.contains("rejection_audit: rejection-audit.tsv"));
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
    let audit = fs::read_to_string(dir.join("duplicate-audit.tsv")).unwrap();
    assert_eq!(
        audit,
        "attempt\taccepted_frame\trms_delta\tthreshold\tmode\tfingerprint_len\n"
    );
    let table = fs::read_to_string(dir.join("assembly-table.tsv")).unwrap();
    let lines = table.lines().collect::<Vec<_>>();
    assert_eq!(lines[0], "frame\tattempt\tatom_count");
    assert_eq!(lines.len(), 3);
    assert!(lines[1].starts_with("1\t"));
    assert!(lines[1].ends_with("\t3"));
    assert!(lines[2].starts_with("2\t"));
    assert!(lines[2].ends_with("\t3"));
    let first_attempt = lines[1].split('\t').nth(1).unwrap();
    let second_attempt = lines[2].split('\t').nth(1).unwrap();
    assert!(traj.contains(&format!("genmer_index=1 genmer_attempt={}", first_attempt)));
    assert!(traj.contains(&format!("genmer_index=2 genmer_attempt={}", second_attempt)));
    let rejection_audit = fs::read_to_string(dir.join("rejection-audit.tsv")).unwrap();
    assert!(rejection_audit.starts_with("attempt\tcategory\treason\tdetail\n"));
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
fn cli_generate_genmer_accepts_shape_dedup_mode() {
    let dir = temp_dir("cli-generate-genmer-shape-dedup");
    fs::write(dir.join("host.xyz"), hydrogen_xyz()).unwrap();
    fs::write(
        dir.join("guest.xyz"),
        "2\n0 1\nCl 0.0 0.0 0.0\nBr 1.8 0.0 0.0\n",
    )
    .unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "gen",
            "assemble",
            "--fragment",
            "host.xyz",
            "--fragment",
            "guest.xyz",
            "--dedup-mode",
            "shape",
            "--dedup-thresh",
            "0.001",
            "--fragment-label",
            "1:site,2:guest",
            "--min-distance",
            "0.0",
            "--count",
            "1",
            "--seed",
            "37",
            "-o",
            "traj.xyz",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Dedup mode: shape"));
    assert!(stdout.contains("Fragment labels: 2"));
    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert!(traj.contains("genmer_dedup_mode=shape"));
    assert!(traj.contains("genmer_fragment_labels='1:site,2:guest'"));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_genmer_rejects_invalid_dedup_quantize() {
    let dir = temp_dir("cli-generate-genmer-invalid-dedup-quantize");
    fs::write(dir.join("h.xyz"), hydrogen_xyz()).unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "gen",
            "assemble",
            "--fragment",
            "h.xyz",
            "--dedup-quantize",
            "0",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--dedup-quantize must be a positive finite number"));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_generate_genmer_reports_duplicate_match_audit() {
    let dir = temp_dir("cli-generate-genmer-duplicate-audit");
    fs::write(dir.join("h.xyz"), hydrogen_xyz()).unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "gen",
            "assemble",
            "--fragment",
            "h.xyz",
            "--count",
            "2",
            "--max-attempts",
            "3",
            "--min-radius",
            "0.0",
            "--max-radius",
            "0.0",
            "--min-distance",
            "0.0",
            "--dedup-thresh",
            "0.0",
            "--allow-partial",
            "--report",
            "genmer-report.txt",
            "--dedup-audit",
            "duplicate-audit.tsv",
            "--assembly-table",
            "assembly-table.tsv",
            "--rejection-audit",
            "rejection-audit.tsv",
            "-o",
            "traj.xyz",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Partial output: accepted 1 of 2 requested frame"));
    assert!(stdout.contains("Wrote assembly table assembly-table.tsv"));
    assert!(stdout.contains("Wrote rejection audit rejection-audit.tsv"));
    let report = fs::read_to_string(dir.join("genmer-report.txt")).unwrap();
    assert!(report.contains("generation_summary:"));
    assert!(report
        .contains("  requested=2 accepted=1 attempts=3 total_rejected=2 acceptance_rate=33.33%"));
    assert!(report.contains("  dominant_rejections: geometry_duplicate=2"));
    assert!(report.contains("rejected_geometry_duplicate: 2"));
    assert!(report.contains("dedup_duplicate_audit: showing 2 of 2"));
    assert!(report.contains("assembly_table: assembly-table.tsv"));
    assert!(report.contains("rejection_audit: rejection-audit.tsv"));
    assert!(report.contains("dedup_duplicate_audit_limit: 20"));
    assert!(report.contains("duplicate_match_summary:"));
    assert!(
        report.contains("accepted_frame=1 count=2 first_attempt=2 last_attempt=3 min_rms_delta=0.000000 mean_rms_delta=0.000000 max_rms_delta=0.000000 threshold=0.000000 mode=distance fingerprint_len=0")
    );
    assert!(report.contains("duplicate_matches:"));
    assert!(
        report.contains("attempt=2 accepted_frame=1 rms_delta=0.000000 threshold=0.000000 mode=distance fingerprint_len=0")
    );
    assert!(
        report.contains("attempt=3 accepted_frame=1 rms_delta=0.000000 threshold=0.000000 mode=distance fingerprint_len=0")
    );
    let audit = fs::read_to_string(dir.join("duplicate-audit.tsv")).unwrap();
    assert!(
        audit.starts_with("attempt\taccepted_frame\trms_delta\tthreshold\tmode\tfingerprint_len\n")
    );
    assert!(audit.contains("2\t1\t0.000000\t0.000000\tdistance\t0\n"));
    assert!(audit.contains("3\t1\t0.000000\t0.000000\tdistance\t0\n"));
    let table = fs::read_to_string(dir.join("assembly-table.tsv")).unwrap();
    assert_eq!(table.lines().collect::<Vec<_>>().len(), 2);
    assert!(table.starts_with("frame\tattempt\tatom_count\n1\t1\t1\n"));
    let rejection_audit = fs::read_to_string(dir.join("rejection-audit.tsv")).unwrap();
    assert!(rejection_audit.starts_with("attempt\tcategory\treason\tdetail\n"));
    assert!(
        rejection_audit.contains("2\tgeometry_duplicate\tdistance_fingerprint\taccepted_frame=1;")
    );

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
fn cli_generate_genmer_accepts_seed_assemble_alias() {
    let dir = temp_dir("cli-generate-genmer-seed-alias");
    fs::write(dir.join("h.xyz"), hydrogen_xyz()).unwrap();
    fs::write(dir.join("cl.xyz"), chlorine_xyz()).unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "gen",
            "assemble",
            "--fragment",
            "h.xyz",
            "--copies",
            "1",
            "--fragment",
            "cl.xyz",
            "--copies",
            "1",
            "-o",
            "traj.xyz",
            "--count",
            "1",
            "--seed",
            "5",
            "--box-size",
            "5.0",
            "--min-distance",
            "0.0",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Genmer generated 1 assembly frame"));
    let traj = fs::read_to_string(dir.join("traj.xyz")).unwrap();
    assert!(traj.contains("generator=genmer"));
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

// An assembly larger than one XYZ frame may hold is refused before any is built,
// whatever `--copies` says; a page that sent 2^64 - 1 copies used to run the
// assembler out of memory.
#[test]
fn genmer_refuses_an_assembly_larger_than_a_frame() {
    let dir = temp_dir("cli-generate-genmer-too-large");
    fs::write(dir.join("h.xyz"), hydrogen_xyz()).unwrap();
    for copies in ["1000001", "18446744073709551615"] {
        let output = Command::new(bin())
            .current_dir(&dir)
            .args([
                "gen",
                "assemble",
                "--fragment",
                "h.xyz",
                "--copies",
                copies,
                "-o",
                "traj.xyz",
                "--count",
                "1",
            ])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "--copies {copies}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("more than 1000000 atoms"),
            "--copies {copies}: {stderr}"
        );
        assert!(!dir.join("traj.xyz").exists());
    }
    fs::remove_dir_all(dir).unwrap();
}

// Issue #31: an assembly's charge is the sum of its fragments', and its
// multiplicity is written when the spins can couple only one way; `new` then
// reads both. Two doublets leave the multiplicity to a person, but not the charge.
#[test]
fn cli_generate_genmer_keeps_the_state_the_fragments_fix() {
    let dir = temp_dir("cli-generate-genmer-state");
    fs::write(dir.join("ion.xyz"), "2\n1 2\nH 0 0 0\nH 0 0 0.74\n").unwrap();
    fs::write(dir.join("he.xyz"), "1\n0 1\nHe 0 0 0\n").unwrap();
    fs::write(dir.join("radical.xyz"), "1\n0 2\nH 0 0 0\n").unwrap();
    let assemble = |fragments: &[&str], output: &str| {
        let mut args = vec!["gen", "assemble", "--count", "1", "--seed", "3"];
        for fragment in fragments {
            args.extend(["--fragment", fragment]);
        }
        args.extend(["--box-size", "8", "-o", output]);
        let run = Command::new(bin())
            .current_dir(&dir)
            .args(&args)
            .output()
            .unwrap();
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        fs::read_to_string(dir.join(output)).unwrap()
    };

    let seed = assemble(&["ion.xyz", "he.xyz"], "seed.xyz");
    assert!(seed.lines().nth(1).unwrap().starts_with("1 2 "), "{seed}");
    let new = Command::new(bin())
        .current_dir(&dir)
        .args(["new", "seed.xyz", "-o", "next-job"])
        .output()
        .unwrap();
    assert!(
        new.status.success(),
        "{}",
        String::from_utf8_lossy(&new.stderr)
    );
    let job = fs::read_to_string(dir.join("next-job/job.toml")).unwrap();
    assert!(job.contains("# charge is read from seed.xyz"), "{job}");
    assert!(
        job.contains("# multiplicity is read from seed.xyz"),
        "{job}"
    );

    let pair = assemble(&["radical.xyz", "radical.xyz", "ion.xyz"], "pair.xyz");
    let comment = pair.lines().nth(1).unwrap();
    assert!(comment.starts_with("charge=1 "), "{comment}");
    let _ = fs::remove_dir_all(dir);
}
