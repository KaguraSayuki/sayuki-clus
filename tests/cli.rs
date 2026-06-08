use sayuki_clus::xyz::read_xyz;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(name: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "sayuki-clus-{}-{}-{}",
        std::process::id(),
        stamp,
        name
    ));
    fs::create_dir_all(&path).unwrap();
    path
}

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_sayukiclus")
}

#[test]
fn cli_prints_version() {
    let output = Command::new(bin()).arg("--version").output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.starts_with("sayukiclus "));
}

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

#[test]
fn cli_run_collects_fake_backend_results() {
    let dir = temp_dir("cli-run");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "1\nframe1\nH 0 0 0\n1\nframe2\nH 0 0 1\n").unwrap();
    let status = Command::new(bin())
        .args([
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--command",
            "cp input.xyz result.xyz && echo E=-1.0",
            "--result-xyz",
            "result.xyz",
            "--energy-regex",
            r"E=([-+0-9.]+)",
            "--jobs",
            "2",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let frames = read_xyz(isomers, None).unwrap();
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[0].energy_hartree, Some(-1.0));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_resumes_completed_frame_directories() {
    let dir = temp_dir("cli-run-resume");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "1\nframe1\nH 0 0 0\n1\nframe2\nH 0 0 1\n").unwrap();

    let first = Command::new(bin())
        .args([
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--command",
            "cp input.xyz result.xyz && echo E=-1.0",
            "--result-xyz",
            "result.xyz",
            "--energy-regex",
            r"E=([-+0-9.]+)",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(first.success());

    let second = Command::new(bin())
        .args([
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--command",
            "exit 7",
            "--result-xyz",
            "result.xyz",
            "--energy-regex",
            r"E=([-+0-9.]+)",
            "--resume",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(second.success());

    let frames = read_xyz(isomers, None).unwrap();
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[0].energy_hartree, Some(-1.0));
    let manifest = fs::read_to_string(workdir.join("manifest.json")).unwrap();
    assert!(manifest.contains("\"reused\":true"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_renders_spin_placeholders_and_inspects_manifest() {
    let dir = temp_dir("cli-run-spin-inspect");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "1\n-1 3\nH 0 0 0\n").unwrap();

    let status = Command::new(bin())
        .args([
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--command",
            "cp input.xyz result.xyz && echo Q={charge} M={multiplicity} U={uhf} E=-3.0",
            "--result-xyz",
            "result.xyz",
            "--energy-regex",
            r"E=([-+0-9.]+)",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let log = fs::read_to_string(workdir.join("frame_000001").join("run.log")).unwrap();
    assert!(log.contains("Q=-1 M=3 U=2"));
    let manifest = fs::read_to_string(workdir.join("manifest.json")).unwrap();
    assert!(manifest.contains("\"charge\":-1"));
    assert!(manifest.contains("\"multiplicity\":3"));
    assert!(manifest.contains("\"uhf\":2"));

    let output = Command::new(bin())
        .args(["inspect", workdir.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Total: 1  ok: 1"));
    assert!(stdout.contains("result.xyz"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_xtb_backend_uses_preset_defaults() {
    let dir = temp_dir("cli-run-xtb");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "1\nframe1\nH 0 0 0\n").unwrap();

    let status = Command::new(bin())
        .args([
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "xtb",
            "--xtb-bin",
            "sh -c 'cp input.xyz xtbopt.xyz && echo TOTAL ENERGY -2.0'",
            "--xtb-gfn",
            "2",
            "--xtb-opt-level",
            "tight",
            "--xtb-acc",
            "0.5",
            "--xtb-etemp",
            "500",
            "--xtb-cycles",
            "200",
            "--xtb-parallel",
            "4",
            "--xtb-solvent",
            "water",
            "--xtb-solvent-model",
            "alpb",
            "--xtb-solvent-reference",
            "bar1M",
            "--xtb-namespace",
            "sayuki",
            "--xtb-strict",
            "--xtb-copy-input",
            "--xtb-no-restart",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let frames = read_xyz(isomers, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].energy_hartree, Some(-2.0));
    let manifest = fs::read_to_string(workdir.join("manifest.json")).unwrap();
    assert!(manifest.contains("xtbopt.xyz"));
    assert!(manifest.contains("--opt tight"));
    assert!(manifest.contains("--gfn 2"));
    assert!(manifest.contains("--alpb water bar1M"));
    assert!(manifest.contains("--namespace sayuki"));
    assert!(manifest.contains("--strict"));
    assert!(manifest.contains("--copy"));
    assert!(manifest.contains("--norestart"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_orca_backend_generates_input_and_collects_energy() {
    let dir = temp_dir("cli-run-orca");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "2\n-1 2\nH 0 0 0\nH 0 0 1\n").unwrap();

    let status = Command::new(bin())
        .args([
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "orca",
            "--orca-bin",
            "sh -c 'test -f orca.inp && cp input.xyz orca.xyz && echo FINAL SINGLE POINT ENERGY -3.0'",
            "--orca-keywords",
            "PBE0 def2-SVP Opt",
            "--orca-blocks",
            "%scf\n  maxiter 500\nend",
            "--orca-pal",
            "4",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let frames = read_xyz(isomers, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].energy_hartree, Some(-3.0));
    let orca_input = fs::read_to_string(workdir.join("frame_000001").join("orca.inp")).unwrap();
    assert!(orca_input.contains("! PBE0 def2-SVP Opt XYZFILE"));
    assert!(orca_input.contains("%pal nprocs 4 end"));
    assert!(orca_input.contains("%scf"));
    assert!(orca_input.contains("* xyzfile -1 2 input.xyz"));
    let manifest = fs::read_to_string(workdir.join("manifest.json")).unwrap();
    assert!(manifest.contains("orca.inp"));
    assert!(manifest.contains("orca.xyz"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_mopac_backend_generates_input_collects_arc_and_converts_energy() {
    let dir = temp_dir("cli-run-mopac");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "2\n-1 2\nH 0 0 0\nH 0 0 1\n").unwrap();
    let fake_mopac = "sh -c 'test -f \"$1\" && printf \"FINAL HEAT OF FORMATION = -10.00000 KCAL = -41.84000 KJ\\n\" > mopac.out && printf \"PM7\\nSayuki fake archive\\nsource_index=1\\nH 0.000000 1 0.000000 1 0.200000 1\\nH 0.000000 1 0.000000 1 1.400000 1\\n\" > mopac.arc' sh";

    let status = Command::new(bin())
        .args([
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "mopac",
            "--mopac-bin",
            fake_mopac,
            "--mopac-keywords",
            "PM6 PRECISE",
            "--mopac-title",
            "Sayuki MOPAC",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let frames = read_xyz(isomers, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert!((frames[0].energy_hartree.unwrap() - (-10.0 / 627.5094740631)).abs() < 1e-12);
    assert_eq!(frames[0].atoms[0].z, 0.2);
    assert_eq!(frames[0].atoms[1].z, 1.4);
    let mopac_input = fs::read_to_string(workdir.join("frame_000001").join("mopac.mop")).unwrap();
    assert!(mopac_input.contains("PM6 PRECISE CHARGE=-1 MS=0.5 UHF"));
    assert!(mopac_input.contains("Sayuki MOPAC"));
    let manifest = fs::read_to_string(workdir.join("manifest.json")).unwrap();
    assert!(manifest.contains("mopac.mop"));
    assert!(manifest.contains("mopac.xyz"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_openbabel_backend_generates_command_and_collects_xyz() {
    let dir = temp_dir("cli-run-openbabel");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "2\nframe1\nH 0 0 0\nH 0 0 1\n").unwrap();
    let fake_obabel = "sh -c 'test \"$1\" = input.xyz && test \"$2\" = -O && test \"$3\" = obabel.xyz && cp input.xyz obabel.xyz && echo \"1 molecule converted\"' sh";

    let status = Command::new(bin())
        .args([
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "openbabel",
            "--obabel-bin",
            fake_obabel,
            "--obabel-gen3d",
            "--obabel-minimize",
            "--obabel-ff",
            "UFF",
            "--obabel-steps",
            "250",
            "--obabel-sd",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let frames = read_xyz(isomers, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].atoms[1].z, 1.0);
    let manifest = fs::read_to_string(workdir.join("manifest.json")).unwrap();
    assert!(manifest.contains("obabel.xyz"));
    assert!(manifest.contains("--gen3d"));
    assert!(manifest.contains("--minimize"));
    assert!(manifest.contains("--ff UFF"));
    assert!(manifest.contains("--steps 250"));
    assert!(manifest.contains("--sd"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_ase_backend_copies_bridge_script_and_collects_ev_energy() {
    let dir = temp_dir("cli-run-ase");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    let bridge = dir.join("ase_bridge.sh");
    fs::write(&traj, "1\n-1 3\nH 0 0 0\n").unwrap();
    fs::write(
        &bridge,
        "test \"$SAYUKICLUS_INPUT\" = input.xyz\n\
         test \"$SAYUKICLUS_OUTPUT\" = ase.xyz\n\
         test \"$SAYUKICLUS_CHARGE\" = -1\n\
         test \"$SAYUKICLUS_MULTIPLICITY\" = 3\n\
         test \"$SAYUKICLUS_UHF\" = 2\n\
         cp \"$SAYUKICLUS_INPUT\" \"$SAYUKICLUS_OUTPUT\"\n\
         echo \"ASE_ENERGY=-27.211386245988\"\n\
         echo \"ASE_META index=$SAYUKICLUS_FRAME_INDEX\"\n",
    )
    .unwrap();

    let status = Command::new(bin())
        .args([
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "ase",
            "--ase-python",
            "sh",
            "--ase-script",
            bridge.to_str().unwrap(),
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let frames = read_xyz(isomers, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert!((frames[0].energy_hartree.unwrap() + 1.0).abs() < 1e-12);
    assert!(workdir.join("frame_000001").join("ase_bridge.sh").exists());
    let log = fs::read_to_string(workdir.join("frame_000001").join("run.log")).unwrap();
    assert!(log.contains("ASE_META index=1"));
    let manifest = fs::read_to_string(workdir.join("manifest.json")).unwrap();
    assert!(manifest.contains("SAYUKICLUS_INPUT"));
    assert!(manifest.contains("ase.xyz"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_gaussian_backend_handles_mp2_optimization() {
    let dir = temp_dir("cli-run-gaussian-mp2-opt");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "2\n-1 2\nH 0 0 0\nH 0 0 1\n").unwrap();
    let fake_gaussian = "sh -c 'cat >/dev/null; echo \" SCF Done:  E(RHF) =  -1.000000 A.U. after 1 cycles\"; echo \" E2 = -0.100000D+00 EUMP2 = -1.500000D+00\"; echo \" Standard orientation:\"; echo \" ---------------------------------------------------------------------\"; echo \" Center     Atomic      Atomic             Coordinates (Angstroms)\"; echo \" Number     Number       Type             X           Y           Z\"; echo \" ---------------------------------------------------------------------\"; echo \"      1          1           0        0.000000    0.000000    0.200000\"; echo \"      2          1           0        0.000000    0.000000    1.250000\"; echo \" ---------------------------------------------------------------------\"; echo \" E2 = -0.200000D+00 EUMP2 = -2.000000D+00\"; echo \" Normal termination of Gaussian\"'";

    let status = Command::new(bin())
        .args([
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "gaussian",
            "--gaussian-bin",
            fake_gaussian,
            "--gaussian-route",
            "MP2/6-31G(d) Opt",
            "--gaussian-mem",
            "2GB",
            "--gaussian-nprocshared",
            "4",
            "--gaussian-chk",
            "sayuki.chk",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let frames = read_xyz(isomers, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].energy_hartree, Some(-2.0));
    assert_eq!(frames[0].atoms[1].z, 1.25);
    let gaussian_input =
        fs::read_to_string(workdir.join("frame_000001").join("gaussian.gjf")).unwrap();
    assert!(gaussian_input.contains("%Chk=sayuki.chk"));
    assert!(gaussian_input.contains("%Mem=2GB"));
    assert!(gaussian_input.contains("%NProcShared=4"));
    assert!(gaussian_input.contains("#P MP2/6-31G(d) Opt"));
    assert!(gaussian_input.contains("-1 2"));
    let manifest = fs::read_to_string(workdir.join("manifest.json")).unwrap();
    assert!(manifest.contains("gaussian.gjf"));
    assert!(manifest.contains("gaussian.xyz"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_gaussian_backend_handles_mp2_single_point_without_coordinates() {
    let dir = temp_dir("cli-run-gaussian-mp2-sp");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "2\n0 1\nH 0 0 0\nH 0 0 1\n").unwrap();
    let fake_gaussian =
        "sh -c 'cat >/dev/null; echo \" E2 = -0.200000D+00 EUMP2 = -3.000000D+00\"'";

    let status = Command::new(bin())
        .args([
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "gaussian",
            "--gaussian-bin",
            fake_gaussian,
            "--gaussian-route",
            "MP2/6-31G(d)",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let frames = read_xyz(isomers, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].energy_hartree, Some(-3.0));
    assert_eq!(frames[0].atoms[1].z, 1.0);
    assert!(workdir.join("frame_000001").join("gaussian.xyz").exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_gaussian_backend_rejects_error_termination() {
    let dir = temp_dir("cli-run-gaussian-fail");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "1\n0 1\nH 0 0 0\n").unwrap();
    let fake_gaussian =
        "sh -c 'cat >/dev/null; echo \" Error termination via Lnk1e in g16/l9999.exe\"'";

    let output = Command::new(bin())
        .args([
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "gaussian",
            "--gaussian-bin",
            fake_gaussian,
            "-q",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Gaussian reported Error termination"));
    assert!(!isomers.exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_sample_dry_run_prints_plan_without_side_effects() {
    let dir = temp_dir("cli-sample-dry-run");
    let input = dir.join("input.xyz");
    let output = dir.join("sampled.xyz");
    let workdir = dir.join("sample-work");
    fs::write(&input, "1\n0 1\nH 0 0 0\n").unwrap();

    let output_run = Command::new(bin())
        .args([
            "sample",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--dry-run",
            "--threads",
            "4",
            "--charge",
            "-1",
            "--uhf",
            "2",
            "--keepdir",
            "--crest-args",
            "--gfn2 --gbsa h2o",
        ])
        .output()
        .unwrap();
    assert!(output_run.status.success());
    let stdout = String::from_utf8_lossy(&output_run.stdout);
    assert!(stdout.contains("Dry run: CREST sampling"));
    assert!(stdout.contains("-T 4"));
    assert!(stdout.contains("--chrg -1"));
    assert!(stdout.contains("--uhf 2"));
    assert!(stdout.contains("--keepdir"));
    assert!(stdout.contains("--gfn2 --gbsa h2o"));
    assert!(!workdir.exists());
    assert!(!output.exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_sample_collects_fake_crest_conformers() {
    let dir = temp_dir("cli-sample");
    let input = dir.join("input.xyz");
    let output = dir.join("sampled.xyz");
    let workdir = dir.join("sample-work");
    fs::write(&input, "1\nE=-1.0\nH 0 0 0\n").unwrap();

    let status = Command::new(bin())
        .args([
            "sample",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--crest-bin",
            "sh -c 'cp input.xyz crest_conformers.xyz && echo crest-ok'",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let frames = read_xyz(&output, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].energy_hartree, Some(-1.0));
    let log = fs::read_to_string(workdir.join("sample.log")).unwrap();
    assert!(log.contains("crest-ok"));

    let resumed = Command::new(bin())
        .args([
            "sample",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--crest-bin",
            "sh -c 'exit 7'",
            "--resume",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(resumed.success());
    assert_eq!(read_xyz(&output, None).unwrap().len(), 1);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_sample_collects_both_conformers_and_rotamers() {
    let dir = temp_dir("cli-sample-both");
    let input = dir.join("input.xyz");
    let output = dir.join("sampled.xyz");
    let conformers = dir.join("sampled.conformers.xyz");
    let rotamers = dir.join("sampled.rotamers.xyz");
    let workdir = dir.join("sample-work");
    fs::write(&input, "1\nE=-1.0\nH 0 0 0\n").unwrap();

    let status = Command::new(bin())
        .args([
            "sample",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--crest-bin",
            "sh -c 'printf \"1\\nE=-1.0\\nH 0 0 0\\n\" > crest_conformers.xyz && printf \"1\\nE=-0.9\\nH 0 0 1\\n\" > crest_rotamers.xyz'",
            "--collect",
            "both",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(read_xyz(&output, None).unwrap().len(), 2);
    let conformer_frames = read_xyz(&conformers, None).unwrap();
    let rotamer_frames = read_xyz(&rotamers, None).unwrap();
    assert_eq!(conformer_frames.len(), 1);
    assert_eq!(rotamer_frames.len(), 1);
    assert_eq!(conformer_frames[0].energy_hartree, Some(-1.0));
    assert_eq!(rotamer_frames[0].energy_hartree, Some(-0.9));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_sample_config_dry_run_applies_crest_sections_and_cli_overrides() {
    let dir = temp_dir("cli-sample-config-dry-run");
    let input = dir.join("input.xyz");
    let output = dir.join("sampled.xyz");
    let conformers = dir.join("conf.xyz");
    let rotamers = dir.join("rot.xyz");
    let workdir = dir.join("sample-work");
    let config = dir.join("sayuki.toml");
    let crest_input = dir.join("crest.toml");
    let constraints = dir.join("constraints.inp");
    fs::write(&input, "1\n0 1\nH 0 0 0\n").unwrap();
    fs::write(&crest_input, "[calculation]\n").unwrap();
    fs::write(&constraints, "$constrain\n$end\n").unwrap();
    fs::write(
        &config,
        format!(
            "[sample]\ninput = \"{}\"\noutput = \"{}\"\nconformers_output = \"{}\"\nrotamers_output = \"{}\"\nworkdir = \"{}\"\nthreads = 2\ncollect = \"both\"\ndry_run = true\n\n[crest]\nbin = \"crest\"\nargs = \"--gfn2\"\ninput = \"{}\"\ncinp = \"{}\"\nruntype = \"v4\"\n",
            input.display(),
            output.display(),
            conformers.display(),
            rotamers.display(),
            workdir.display(),
            crest_input.display(),
            constraints.display()
        ),
    )
    .unwrap();

    let output_run = Command::new(bin())
        .args([
            "sample",
            "--config",
            config.to_str().unwrap(),
            "--threads",
            "6",
        ])
        .output()
        .unwrap();
    assert!(output_run.status.success());
    let stdout = String::from_utf8_lossy(&output_run.stdout);
    assert!(stdout.contains("Dry run: CREST sampling"));
    assert!(stdout.contains("CREST_INPUT"));
    assert!(stdout.contains("CREST_CINP"));
    assert!(stdout.contains("RUNTYPE v4"));
    assert!(stdout.contains("COLLECT both"));
    assert!(stdout.contains("SPLIT_OUTPUTS"));
    assert!(stdout.contains(&format!("conformers={}", conformers.display())));
    assert!(stdout.contains(&format!("rotamers={}", rotamers.display())));
    assert!(stdout.contains("--v4"));
    assert!(stdout.contains("-T 6"));
    assert!(stdout.contains("--input crest-input.toml"));
    assert!(stdout.contains("--cinp crest-constraints.inp"));
    assert!(stdout.contains("--gfn2"));
    assert!(!workdir.exists());
    assert!(!output.exists());
    assert!(!conformers.exists());
    assert!(!rotamers.exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_sample_copies_crest_input_and_constraints() {
    let dir = temp_dir("cli-sample-copy-inputs");
    let input = dir.join("input.xyz");
    let output = dir.join("sampled.xyz");
    let workdir = dir.join("sample-work");
    let crest_input = dir.join("crest.toml");
    let constraints = dir.join("constraints.inp");
    fs::write(&input, "1\nE=-1.0\nH 0 0 0\n").unwrap();
    fs::write(&crest_input, "[calculation]\n").unwrap();
    fs::write(&constraints, "$constrain\n$end\n").unwrap();

    let status = Command::new(bin())
        .args([
            "sample",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--crest-input",
            crest_input.to_str().unwrap(),
            "--crest-cinp",
            constraints.to_str().unwrap(),
            "--crest-runtype",
            "nci",
            "--crest-bin",
            "sh -c 'test -f crest-input.toml && test -f crest-constraints.inp && cp input.xyz crest_conformers.xyz'",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    assert!(workdir.join("crest-input.toml").exists());
    assert!(workdir.join("crest-constraints.inp").exists());
    let log = fs::read_to_string(workdir.join("sample.log")).unwrap();
    assert_eq!(log, "");
    assert_eq!(read_xyz(&output, None).unwrap().len(), 1);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_workflow_config_dry_run_prints_plan_without_side_effects() {
    let dir = temp_dir("cli-config-dry-run");
    let traj = dir.join("traj.xyz");
    let reference = dir.join("reference.xyz");
    let config = dir.join("sayuki.toml");
    let isomers = dir.join("from-config-isomers.xyz");
    let cluster = dir.join("from-config-cluster.xyz");
    let report = dir.join("from-config-report.txt");
    let workdir = dir.join("dry-work");
    fs::write(&traj, "1\n0 1\nH 0 0 0\n1\n0 1\nH 0 0 1\n").unwrap();
    fs::write(&reference, "1\nreference\nH 0 0 0\n").unwrap();
    fs::write(
        &config,
        format!(
            "[run]\ninput = \"{}\"\noutput = \"{}\"\nbackend = \"xtb\"\njobs = 3\nworkdir = \"{}\"\n\n[xtb]\nbin = \"xtb\"\ngfn = \"1\"\nopt_level = \"loose\"\nsolvent = \"water\"\n\n[isostat]\ngeom_thresh = 0.2\nenergy_thresh = 0.5\n\n[workflow]\noutput = \"{}\"\nreport = \"{}\"\n",
            traj.display(),
            isomers.display(),
            workdir.display(),
            cluster.display(),
            report.display()
        ),
    )
    .unwrap();

    let output = Command::new(bin())
        .args([
            "workflow",
            "--config",
            config.to_str().unwrap(),
            "--dry-run",
            "--xtb-gfn",
            "2",
            "--mode",
            "cregen",
            "--topology-reference",
            reference.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Dry run: 2 frame job(s)"));
    assert!(stdout.contains("--gfn 2"));
    assert!(stdout.contains("--opt loose"));
    assert!(stdout.contains("Workflow dry run"));
    assert!(stdout.contains("report would write"));
    assert!(stdout.contains("Isostat mode: cregen"));
    assert!(stdout.contains("Isostat topology reference"));
    assert!(!workdir.exists());
    assert!(!isomers.exists());
    assert!(!cluster.exists());
    assert!(!report.exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_workflow_ase_config_dry_run_prints_bridge_plan_without_side_effects() {
    let dir = temp_dir("cli-workflow-ase-config-dry-run");
    let traj = dir.join("traj.xyz");
    let bridge = dir.join("ase_bridge.sh");
    let config = dir.join("sayuki.toml");
    let isomers = dir.join("ase-isomers.xyz");
    let cluster = dir.join("ase-cluster.xyz");
    let workdir = dir.join("ase-work");
    fs::write(&traj, "1\n0 1\nH 0 0 0\n").unwrap();
    fs::write(&bridge, "cp \"$SAYUKICLUS_INPUT\" \"$SAYUKICLUS_OUTPUT\"\n").unwrap();
    fs::write(
        &config,
        format!(
            "[run]\ninput = \"{}\"\noutput = \"{}\"\nbackend = \"ase\"\ndry_run = true\nworkdir = \"{}\"\n\n[ase]\npython = \"sh\"\nscript = \"{}\"\nresult = \"ase-out.xyz\"\n\n[workflow]\noutput = \"{}\"\n",
            traj.display(),
            isomers.display(),
            workdir.display(),
            bridge.display(),
            cluster.display()
        ),
    )
    .unwrap();

    let output = Command::new(bin())
        .args(["workflow", "--config", config.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Dry run: 1 frame job(s)"));
    assert!(stdout.contains("SAYUKICLUS_INPUT"));
    assert!(stdout.contains("ase_bridge.sh"));
    assert!(stdout.contains("ase-out.xyz"));
    assert!(stdout.contains(&format!("isostat would read {}", isomers.display())));
    assert!(!workdir.exists());
    assert!(!isomers.exists());
    assert!(!cluster.exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_workflow_sample_config_dry_run_prints_plan_without_side_effects() {
    let dir = temp_dir("cli-workflow-sample-config-dry-run");
    let input = dir.join("input.xyz");
    let sampled = dir.join("workflow-sampled.xyz");
    let cluster = dir.join("cluster.xyz");
    let workdir = dir.join("sample-work");
    let config = dir.join("sayuki.toml");
    fs::write(&input, "1\nE=-1.0\nH 0 0 0\n").unwrap();
    fs::write(
        &config,
        format!(
            "[workflow]\nsource = \"sample\"\noutput = \"{}\"\nsample_output = \"{}\"\n\n[sample]\ninput = \"{}\"\nworkdir = \"{}\"\ndry_run = true\nthreads = 2\n\n[crest]\nbin = \"crest\"\nruntype = \"v3\"\n",
            cluster.display(),
            sampled.display(),
            input.display(),
            workdir.display()
        ),
    )
    .unwrap();

    let output = Command::new(bin())
        .args([
            "workflow",
            "--config",
            config.to_str().unwrap(),
            "--threads",
            "5",
            "--collect",
            "both",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Dry run: CREST sampling"));
    assert!(stdout.contains("Workflow source: sample"));
    assert!(stdout.contains("COLLECT both"));
    assert!(stdout.contains("-T 5"));
    assert!(stdout.contains(&format!("isostat would read {}", sampled.display())));
    assert!(!workdir.exists());
    assert!(!sampled.exists());
    assert!(!cluster.exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_doctor_reports_config_and_plan_status() {
    let dir = temp_dir("cli-doctor");
    let traj = dir.join("traj.xyz");
    let config = dir.join("sayuki.toml");
    fs::write(&traj, "1\n0 1\nH 0 0 0\n").unwrap();
    fs::write(
        &config,
        format!(
            "[run]\ninput = \"{}\"\nbackend = \"xtb\"\n\n[xtb]\nbin = \"sh -c 'echo xtb fake'\"\n",
            traj.display()
        ),
    )
    .unwrap();

    let output = Command::new(bin())
        .args(["doctor", "--config", config.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("OK"));
    assert!(stdout.contains("config"));
    assert!(stdout.contains("plan"));
    assert!(stdout.contains("custom command"));

    let strict = Command::new(bin())
        .args([
            "doctor",
            "--config",
            dir.join("missing.toml").to_str().unwrap(),
            "--strict",
        ])
        .output()
        .unwrap();
    assert!(!strict.status.success());
    let stdout = String::from_utf8_lossy(&strict.stdout);
    assert!(stdout.contains("FAIL"));
    assert!(stdout.contains("config"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_workflow_runs_batch_then_isostat() {
    let dir = temp_dir("cli-workflow");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let cluster = dir.join("cluster.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "1\nframe1\nH 0 0 0\n1\nframe2\nH 0 0 0.01\n").unwrap();
    let status = Command::new(bin())
        .args([
            "workflow",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            cluster.to_str().unwrap(),
            "--isomers-output",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--command",
            "cp input.xyz result.xyz && echo E=-1.0",
            "--result-xyz",
            "result.xyz",
            "--energy-regex",
            r"E=([-+0-9.]+)",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(read_xyz(isomers, None).unwrap().len(), 2);
    assert_eq!(read_xyz(cluster, None).unwrap().len(), 1);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_workflow_runs_sample_then_isostat() {
    let dir = temp_dir("cli-workflow-sample");
    let input = dir.join("input.xyz");
    let sampled = dir.join("sampled.xyz");
    let cluster = dir.join("cluster.xyz");
    let workdir = dir.join("sample-work");
    fs::write(
        &input,
        "1\nE=-1.000000\nH 0 0 0\n1\nE=-0.999990\nH 0 0 0.01\n",
    )
    .unwrap();
    let status = Command::new(bin())
        .args([
            "workflow",
            "--source",
            "sample",
            "-i",
            input.to_str().unwrap(),
            "--sample-output",
            sampled.to_str().unwrap(),
            "-o",
            cluster.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--crest-bin",
            "sh -c 'cp input.xyz crest_conformers.xyz && echo sample-ok'",
            "--geom-thresh",
            "10",
            "--energy-thresh",
            "10",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(read_xyz(sampled, None).unwrap().len(), 2);
    assert_eq!(read_xyz(cluster, None).unwrap().len(), 1);
    let log = fs::read_to_string(workdir.join("sample.log")).unwrap();
    assert!(log.contains("sample-ok"));
    let _ = fs::remove_dir_all(dir);
}
