use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_sayukiclus")
}

#[test]
fn cli_top_help_points_to_config_first_flow() {
    let output = Command::new(bin()).arg("--help").output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("PRODUCTION QUICK START"));
    assert!(stdout.contains("sayukiclus new dopamine-job"));
    assert!(stdout.contains("sayukiclus check"));
    assert!(stdout.contains("sayukiclus plan crest"));
    assert!(stdout.contains("PRODUCTION COMMANDS"));
    assert!(stdout.contains("seed      Generate initial traj.xyz"));
    assert!(stdout.contains("failed    Show failed/cancelled/lost frames"));
    assert!(stdout.contains("log       Show the path and tail"));
    assert!(stdout.contains("DEVELOPMENT AND TEST COMMANDS"));
    assert!(stdout.contains("BUILDING BLOCKS"));
}

#[test]
fn cli_seed_help_shows_user_friendly_aliases() {
    let output = Command::new(bin())
        .args(["seed", "--help"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("sayukiclus seed <SUBCOMMAND>"));
    assert!(stdout.contains("torsion, gentor"));
    assert!(stdout.contains("assemble, genmer, cluster"));
    assert!(stdout.contains("sayukiclus seed torsion --config gentor.toml"));
}

#[test]
fn cli_seed_torsion_help_lists_rdkit_strict_rotor_mode() {
    let output = Command::new(bin())
        .args(["seed", "torsion", "--help"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("simple, rdkit-like, rdkit-strict, chemical"));
}

#[test]
fn cli_workflow_help_is_compact_but_help_all_keeps_advanced_options() {
    let compact = Command::new(bin())
        .args(["workflow", "--help"])
        .output()
        .unwrap();
    assert!(compact.status.success());
    let stdout = String::from_utf8_lossy(&compact.stdout);
    assert!(stdout.contains("RECOMMENDED FLOW"));
    assert!(stdout.contains("--help-all"));
    assert!(!stdout.contains("SAMPLE SOURCE OPTIONS"));
    assert!(!stdout.contains("RUN SCHEDULER OPTIONS"));

    let full = Command::new(bin())
        .args(["workflow", "--help-all"])
        .output()
        .unwrap();
    assert!(full.status.success());
    let stdout = String::from_utf8_lossy(&full.stdout);
    assert!(stdout.contains("SAMPLE SOURCE OPTIONS"));
    assert!(stdout.contains("RUN SCHEDULER OPTIONS"));
    assert!(stdout.contains("THERMO SCALE OPTIONS"));
    assert!(stdout.contains("--xtb-*"));
    assert!(!stdout.contains("Harmonic frequency scale factor"));
}

#[test]
fn cli_run_help_is_compact_but_help_all_keeps_backend_options() {
    let compact = Command::new(bin())
        .args(["run", "--help"])
        .output()
        .unwrap();
    assert!(compact.status.success());
    let stdout = String::from_utf8_lossy(&compact.stdout);
    assert!(stdout.contains("per-frame execution building block"));
    assert!(stdout.contains("--help-all"));
    assert!(!stdout.contains("--xtb-bin"));
    assert!(!stdout.contains("OPEN BABEL PRESET OPTIONS"));

    let full = Command::new(bin())
        .args(["run", "--help-all"])
        .output()
        .unwrap();
    assert!(full.status.success());
    let stdout = String::from_utf8_lossy(&full.stdout);
    assert!(stdout.contains("--xtb-bin"));
    assert!(stdout.contains("--xtb-method gxtb"));
    assert!(stdout.contains("OPEN BABEL PRESET OPTIONS"));
}

#[test]
fn cli_isostat_help_lists_result_file_options() {
    let output = Command::new(bin())
        .args(["isostat", "--help"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    for option in [
        "--json <PATH>",
        "--tsv <PATH>",
        "--html <PATH>",
        "--html-max-members <N>",
        "--sweep ",
        "--no-sweep",
        "--sweep-energy <LIST>",
        "--sweep-geom <LIST>",
        "--sweep-rmsd <LIST>",
        "--sweep-output <PATH>",
        "--extract-clusters <LIST>",
        "--extract-output <PATH>",
        "--extract-align <on|off>",
    ] {
        assert!(stdout.contains(option), "help is missing {option}");
    }
}
