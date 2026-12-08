mod common;

use std::fs;
use std::process::Command;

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

// The help lists the job commands and the tools, and keeps `dev` out of sight.
#[test]
fn cli_top_help_lists_the_job_commands() {
    let output = Command::new(bin()).arg("--help").output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    for command in [
        "new", "go", "status", "results", "retry", "accept", "drop", "stop", "check", "site",
        "isostat", "gen", "thermo",
    ] {
        assert!(
            stdout.contains(&format!("\n  {command} ")),
            "help is missing {command}:\n{stdout}"
        );
    }
    assert!(!stdout.contains("\n  dev "), "{stdout}");
    assert!(stdout.contains("sayukiclus new molecule.gjf"), "{stdout}");
    assert!(stdout.contains("Exit codes: 0 done"), "{stdout}");
}

// A 0.4 command gets the 1.0 word for it and fails with 1; an unknown word is a
// command-line error, 2.
#[test]
fn cli_retired_commands_name_their_replacement() {
    let collect = Command::new(bin())
        .args(["collect", "dft"])
        .output()
        .unwrap();
    assert_eq!(collect.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&collect.stderr);
    assert!(
        stderr.contains("`sayukiclus go` submits a step"),
        "{stderr}"
    );

    let run = Command::new(bin())
        .args(["run", "-i", "x.xyz"])
        .output()
        .unwrap();
    assert_eq!(run.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("`sayukiclus dev run`"), "{stderr}");

    let unknown = Command::new(bin()).arg("frobnicate").output().unwrap();
    assert_eq!(unknown.status.code(), Some(2));
}

// The tools and `dev` commands keep their hand-written parsers, and a wrong option
// is still a command-line error, 2; a file they cannot read is a failure, 1.
#[test]
fn cli_tools_exit_2_on_a_wrong_option_and_1_on_a_failure() {
    for args in [
        &["isostat", "--no-such-option"][..],
        &["gen", "torsion", "--no-such-option"],
        &["thermo", "ensemble", "--no-such-option"],
        &["dev", "inspect", "--no-such-option"],
    ] {
        let output = Command::new(bin()).args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("--no-such-option"), "{args:?}: {stderr}");
    }
    let missing = Command::new(bin())
        .args([
            "isostat",
            "-i",
            "/nonexistent/isomers.xyz",
            "-o",
            "/nonexistent/cluster.xyz",
        ])
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(1));
}

#[test]
fn cli_gen_help_shows_user_friendly_aliases() {
    let output = Command::new(bin())
        .args(["gen", "--help"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("sayukiclus gen <SUBCOMMAND>"));
    assert!(stdout.contains("torsion, gentor"));
    assert!(stdout.contains("assemble, genmer, cluster"));
    assert!(stdout.contains("sayukiclus gen torsion --config gentor.toml"));
}

#[test]
fn cli_gen_torsion_help_lists_rdkit_strict_rotor_mode() {
    let output = Command::new(bin())
        .args(["gen", "torsion", "--help"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("simple, rdkit-like, rdkit-strict, chemical"));
}

#[test]
fn cli_workflow_help_is_compact_but_help_all_keeps_advanced_options() {
    let compact = Command::new(bin())
        .args(["dev", "workflow", "--help"])
        .output()
        .unwrap();
    assert!(compact.status.success());
    let stdout = String::from_utf8_lossy(&compact.stdout);
    assert!(stdout.contains("RECOMMENDED FLOW"));
    assert!(stdout.contains("--help-all"));
    assert!(!stdout.contains("SAMPLE SOURCE OPTIONS"));
    assert!(!stdout.contains("RUN SCHEDULER OPTIONS"));

    let full = Command::new(bin())
        .args(["dev", "workflow", "--help-all"])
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
        .args(["dev", "run", "--help"])
        .output()
        .unwrap();
    assert!(compact.status.success());
    let stdout = String::from_utf8_lossy(&compact.stdout);
    assert!(stdout.contains("per-frame execution building block"));
    assert!(stdout.contains("--help-all"));
    assert!(!stdout.contains("--xtb-bin"));
    assert!(!stdout.contains("OPEN BABEL PRESET OPTIONS"));

    let full = Command::new(bin())
        .args(["dev", "run", "--help-all"])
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

// `dev build-info` says whether this build carries each of the pages' two wasm
// modules, and `dev workbench` writes workbench.html only with its module. CI and
// the release build the modules first; a plain `cargo test` may not, so this
// checks whichever build it is given.
#[test]
fn cli_dev_workbench_writes_the_page_its_build_can_run() {
    let info = Command::new(bin())
        .args(["dev", "build-info"])
        .output()
        .unwrap();
    assert!(info.status.success());
    let info = String::from_utf8_lossy(&info.stdout).into_owned();
    assert!(info.starts_with("sayukiclus "), "{info}");
    assert!(info.contains("\nreport module: "), "{info}");
    let has_workbench =
        info.contains("\nworkbench module: ") && !info.contains("\nworkbench module: none");

    let dir = common::temp_dir("workbench");
    let page = dir.join("workbench.html");
    let output = Command::new(bin())
        .args(["dev", "workbench", "-o"])
        .arg(&page)
        .output()
        .unwrap();
    if has_workbench {
        assert!(output.status.success(), "{output:?}");
        let html = fs::read_to_string(&page).unwrap();
        assert!(html.contains("function sayukiWasm("));
        assert!(html.contains(env!("CARGO_PKG_VERSION")));
        assert!(!html.contains("__SAYUKI_WASM__"));
    } else {
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("scripts/build-wasm.sh"), "{stderr}");
        assert!(!page.exists());
    }
    fs::remove_dir_all(&dir).unwrap();
}

// docs/command-reference.md is the help of every visible command, written by the
// binary. A changed option or help line changes the page: regenerate it with
// `cargo run -- dev reference -o docs/command-reference.md` rather than edit it.
#[test]
fn cli_command_reference_matches_the_help() {
    let output = Command::new(bin())
        .args(["dev", "reference"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let written = String::from_utf8(output.stdout).unwrap();
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/docs/command-reference.md");
    let committed = fs::read_to_string(path).unwrap().replace("\r\n", "\n");
    assert!(
        written == committed,
        "docs/command-reference.md is stale; run `cargo run -- dev reference -o docs/command-reference.md`"
    );
    // The page's own help agrees with what the commands print.
    let help = Command::new(bin())
        .args(["isostat", "--help"])
        .output()
        .unwrap();
    let help = String::from_utf8_lossy(&help.stdout);
    let first_option = help.lines().find(|line| line.contains("--config")).unwrap();
    assert!(written.contains(first_option.trim_end()));
}
