//! The numbered menu, driven through stdin with the hidden `menu` command (bare
//! `sayukiclus` opens it only at a terminal). The jobs run fake programs from
//! `common::job`. Each answer is one line; an empty line takes the value in
//! brackets, and the end of input closes the menu, so a test that runs out of
//! answers ends instead of hanging.

mod common;

use common::job::*;
use common::{bin, temp_dir};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn menu(dir: &Path, home: &Path, answers: &[&str]) -> String {
    let mut child = Command::new(bin())
        .arg("menu")
        .current_dir(dir)
        .env("SAYUKICLUS_HOME", home)
        .env_remove("SAYUKICLUS_SITE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = answers.join("\n");
    input.push('\n');
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    stdout(&child.wait_with_output().unwrap())
}

// First use: no site settings, so the menu asks where they come from and imports
// the file a group member gave. Then Enter makes a job of every structure file,
// and Enter again runs the first step of both.
#[cfg(unix)]
#[test]
fn first_use_imports_the_site_and_makes_and_runs_a_batch() {
    let dir = temp_dir("menu-batch");
    let home = dir.join("home");
    let given = dir.join("given");
    let crest = fake_crest(&dir);
    write_site(&given, &[("crest", &crest)]);
    let work = dir.join("work");
    fs::create_dir_all(&work).unwrap();
    fs::write(work.join("butane.xyz"), xyz(&butane(), "butane")).unwrap();
    fs::write(work.join("other.xyz"), xyz(&butane(), "other")).unwrap();
    let site_file = given.join("site.toml").display().to_string();

    let printed = menu(
        &work,
        &home,
        &[
            "2", &site_file, // no site yet: import the given file
            "",         // main: make jobs, the suggestion with no job here
            "",         // every structure file
            "2",        // quick route
            "",         // gas phase
            "", "", // charge 0, multiplicity 1: .xyz files do not say
            "", // main: run the next step, now the suggestion
            "", // of every job
            "", // main: nothing left to do, so Enter quits
        ],
    );
    assert!(printed.contains("No site settings yet"), "{printed}");
    assert!(printed.contains("Imported "), "{printed}");
    assert!(home.join("site.toml").is_file());
    assert!(
        printed.contains("Structure files without a job: butane.xyz, other.xyz"),
        "{printed}"
    );
    assert!(
        printed.contains("butane.xyz, other.xyz do not say charge and multiplicity."),
        "{printed}"
    );
    assert!(printed.contains("Created butane/job.toml"), "{printed}");
    assert!(printed.contains("Created other/job.toml"), "{printed}");
    assert!(
        printed.contains("butane  0/1 sample next  -       you: sayukiclus go butane"),
        "{printed}"
    );
    assert!(printed.contains("== butane\n"), "{printed}");
    assert_eq!(
        printed.matches("The route is finished.").count(),
        2,
        "{printed}"
    );
    assert!(printed.contains("finished: other/results/"), "{printed}");
    let job = fs::read_to_string(work.join("butane/job.toml")).unwrap();
    assert!(job.contains("charge = 0\n"), "{job}");
    assert!(job.contains("preset = \"quick\""), "{job}");
}

// A molecule with a transition metal: the menu suggests a pilot of the first
// calculation step and does not offer automatic advance. Settings change
// structured fields of job.toml.
#[cfg(unix)]
#[test]
fn a_transition_metal_gets_a_pilot_and_settings_go_into_job_toml() {
    let dir = temp_dir("menu-metal");
    let home = dir.join("home");
    write_site(&home, &[]);
    fs::write(
        dir.join("cucl.xyz"),
        "2\ncopper chloride\nCu 0.000 0.000 0.000\nCl 2.050 0.000 0.000\n",
    )
    .unwrap();

    let printed = menu(
        &dir,
        &home,
        &[
            "",      // main: make jobs
            "",      // the one file
            "",      // standard route
            "water", // solvent
            "",
            "",  // charge 0, multiplicity 1
            "",  // run a pilot first: yes
            "5", // main: change settings of the one job
            "3", // advance: refused, it has a transition metal
            "5", // step dft
            "1", // its method
            "2", // type the keywords
            "B3LYP/6-31G(d) EmpiricalDispersion=GD3BJ",
            "1", // solvent
            "gas",
            "0", // back
            "0", // quit
        ],
    );
    assert!(
        printed.contains("cucl has a transition metal (Cu). A pilot runs the 3 lowest structures"),
        "{printed}"
    );
    assert!(
        printed.contains("cucl: Step dft: run the 3 lowest structures first, then stop."),
        "{printed}"
    );
    assert!(!printed.contains("Go on by itself?"), "{printed}");
    assert!(
        printed.contains(
            "offers automatic advance only for closed-shell molecules without a transition metal"
        ),
        "{printed}"
    );
    assert!(
        printed.contains("Step dft: method B3LYP/6-31G(d) EmpiricalDispersion=GD3BJ."),
        "{printed}"
    );
    assert!(printed.contains("Solvent: gas phase."), "{printed}");
    let job = fs::read_to_string(dir.join("cucl/job.toml")).unwrap();
    assert!(
        job.contains("[[step]]\nname = \"dft\"\npilot = 3\nmethod = \"B3LYP/6-31G(d) EmpiricalDispersion=GD3BJ\"\n"),
        "{job}"
    );
    assert!(!job.contains("solvent = \""), "{job}");
    // The comments `new` wrote are still there.
    assert!(job.starts_with("# SayukiClus job."), "{job}");
}

// Held structures: drop the unconverged one with a reason, then accept the
// suspicious one, which is the only one left that can be accepted.
#[cfg(unix)]
#[test]
fn held_structures_are_dropped_and_accepted_from_the_menu() {
    let (home, job) = standard_job("menu-held", |toml| toml);
    stdout(&sayukiclus(&job, &home, &["go"]));
    let dft = stdout(&sayukiclus(&job, &home, &["go"]));
    assert!(dft.contains("1 unconverged, 1 suspicious"), "{dft}");

    let printed = menu(
        &job,
        &home,
        &[
            "4",        // held structures
            "2",        // drop
            "2",        // the second, c003
            "too slow", // why
            "4",        // held structures again
            "3",        // accept
            "the imaginary mode is a methyl rotation",
            "0",
        ],
    );
    assert!(printed.contains("Held in step dft of butane:"), "{printed}");
    assert!(
        printed.contains("  1  c002  suspicious  1 imaginary frequency"),
        "{printed}"
    );
    assert!(
        printed.contains("  2  c003  unconverged Gaussian optimization ran out of cycles"),
        "{printed}"
    );
    let state = state(&job);
    let units = &state["steps"][1]["results"];
    assert_eq!(units["c003"]["dropped"], "too slow");
    assert_eq!(
        units["c002"]["accepted"],
        "the imaginary mode is a methyl rotation"
    );
}

// Piped, bare `sayukiclus` cannot be answered, so it prints the help instead.
#[test]
fn bare_sayukiclus_without_a_terminal_prints_the_help() {
    let output = Command::new(bin()).stdin(Stdio::null()).output().unwrap();
    assert!(output.status.success());
    let printed = String::from_utf8_lossy(&output.stdout);
    assert!(printed.contains("sayukiclus new molecule.gjf"), "{printed}");
}
