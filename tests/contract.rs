//! The 1.x contract (docs/v1-overhaul.zh.md, section 11; "The 1.x contract" in
//! docs/job-reference.en.md and .zh.md), pinned in one place: the command set and
//! exit codes, the names `job.toml` and `site.toml` take under `schema = 1`, the
//! layout of `results/` with the columns of `summary.csv` and the keys of its XYZ
//! comments, the four structure states, and the energy keys an XYZ reader still
//! recognizes.
//!
//! Through 1.x a name may be added, but none in these lists may be renamed or
//! removed, and a file 1.0 reads is read the same way. A failure here is a break
//! of that promise, so the fix belongs in the code; a list changes only for the
//! next major version. Each list is also checked against both job references, so
//! the documentation cannot drop a name the code keeps.
//!
//! The field names come from the code itself: every table refuses an unknown
//! field, and serde's refusal names the fields it expected, so a test feeds each
//! table a field that does not exist and reads the list back.

mod common;

use common::job::*;
use common::{bin, temp_dir};
use sayuki_core::evidence::StructureState;
use sayuki_core::keep::KeepTable;
use sayuki_core::solvent::find_solvent;
use sayuki_core::xyz::parse_comment;
use sayuki_engine::job::site::{MethodTable, SiteFile};
use sayuki_engine::job::spec::JobFile;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::Command;

const JOB_REFERENCES: [&str; 2] = [
    include_str!("../docs/job-reference.en.md"),
    include_str!("../docs/job-reference.zh.md"),
];

/// The words in backquotes after "expected" in a serde refusal: the fields a
/// table takes, or the values an enumeration does.
fn expected_names(error: &str) -> BTreeSet<String> {
    let Some((_, list)) = error.split_once("expected") else {
        panic!("not a refusal that names what it expected: {error}");
    };
    list.split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_string)
        .collect()
}

/// Whether a job reference names `name`: in backquotes, as a TOML key
/// (`name =`), or as a table (`[name]`, `[[name]]`, `[name.`).
fn names(reference: &str, name: &str) -> bool {
    [
        format!("`{name}`"),
        format!("{name} ="),
        format!("[{name}]"),
        format!("[{name}."),
    ]
    .iter()
    .any(|form| reference.contains(form.as_str()))
}

/// Every name in `pinned` is still taken, and both references name it.
fn assert_kept(what: &str, taken: &BTreeSet<String>, pinned: &[&str]) {
    for name in pinned {
        assert!(
            taken.contains(*name),
            "{what}: `{name}` is part of the 1.x contract and is no longer taken; taken: {taken:?}"
        );
        for reference in JOB_REFERENCES {
            assert!(
                names(reference, name),
                "{what}: `{name}` is missing from a job reference"
            );
        }
    }
}

fn job_refusal(text: &str) -> String {
    match JobFile::parse(text).and_then(|job| job.resolve(false)) {
        Ok(_) => panic!("job.toml was taken:\n{text}"),
        Err(error) => error.to_string(),
    }
}

const MOLECULE: &str = "schema = 1\n[molecule]\nstructure = \"a.xyz\"\n";

// job.toml, schema 1: each table's field names, and the values its words take.
#[test]
fn job_toml_keeps_its_names() {
    let tables: &[(&str, &str, &[&str])] = &[
        (
            "the top level",
            "schema = 1\nzzz = 1\n[molecule]\nstructure = \"a.xyz\"\n",
            &[
                "schema",
                "molecule",
                "route",
                "step",
                "final",
                "checks",
                "thermo",
                "resources",
                "results",
            ],
        ),
        (
            "[molecule]",
            "schema = 1\n[molecule]\nstructure = \"a.xyz\"\nzzz = 1\n",
            &["structure", "charge", "multiplicity", "solvent"],
        ),
        (
            "[route]",
            "[route]\nzzz = 1\n",
            &["preset", "advance", "max_held"],
        ),
        (
            "[[step]]",
            "[[step]]\nname = \"dft\"\nzzz = 1\n",
            &[
                "name",
                "kind",
                "program",
                "method",
                "keep",
                "pilot",
                "cores",
                "memory_gb",
                "walltime",
                "options",
            ],
        ),
        (
            "[final]",
            "[final]\nenergy = \"sp.E\"\nzzz = 1\n",
            &["energy", "keep"],
        ),
        (
            "[checks]",
            "[checks]\nzzz = 1\n",
            &[
                "topology",
                "protected_centers",
                "bond_scale",
                "metal_bond_scale",
                "bonds",
                "imaginary",
                "imaginary_cutoff",
                "spin",
                "spin_tolerance",
                "stability",
            ],
        ),
        (
            "[thermo]",
            "[thermo]\nzzz = 1\n",
            &[
                "temperature",
                "model",
                "standard_state",
                "freq_scale",
                "qrrho_cutoff",
            ],
        ),
        (
            "[resources]",
            "[resources]\nzzz = 1\n",
            &["cores", "memory_gb", "parallel", "walltime"],
        ),
        ("[results]", "[results]\nzzz = 1\n", &["structures"]),
        (
            "[route] preset",
            "[route]\npreset = \"zzz\"\n",
            &["quick", "standard", "custom"],
        ),
        (
            "[route] advance",
            "[route]\nadvance = \"zzz\"\n",
            &["review", "auto"],
        ),
        (
            "[[step]] kind",
            "[[step]]\nname = \"dft\"\nkind = \"zzz\"\n",
            &["sample", "opt", "freq", "optfreq", "sp"],
        ),
        (
            "[[step]] program",
            "[[step]]\nname = \"dft\"\nprogram = \"zzz\"\n",
            &["crest", "xtb", "gaussian", "orca"],
        ),
        (
            "[thermo] model",
            "[thermo]\nmodel = \"zzz\"\n",
            &["rrho", "qrrho"],
        ),
    ];
    for (what, text, pinned) in tables {
        // Tables after [molecule] need it to be read at all.
        let text = if text.starts_with("schema") {
            text.to_string()
        } else {
            format!("{MOLECULE}{text}")
        };
        assert_kept(what, &expected_names(&job_refusal(&text)), pinned);
    }

    // `keep`, in a step or in [final], as a table; its words are presets.
    let keep = serde_json::from_str::<KeepTable>(r#"{"zzz": 1}"#)
        .unwrap_err()
        .to_string();
    assert_kept(
        "a keep table",
        &expected_names(&keep),
        &[
            "preset",
            "quantity",
            "energy_window",
            "rmsd",
            "energy_threshold",
            "population",
            "max_structures",
        ],
    );
    for preset in ["wide", "standard", "final", "all"] {
        let table = KeepTable {
            preset: Some(preset.to_string()),
            ..KeepTable::default()
        };
        assert!(table.rules().is_ok(), "keep preset {preset}");
        for reference in JOB_REFERENCES {
            assert!(reference.contains(&format!("`{preset}`")), "{preset}");
        }
    }

    // Solvents are one name for every program, with their aliases.
    for solvent in [
        "water",
        "h2o",
        "dichloromethane",
        "dcm",
        "ch2cl2",
        "methanol",
        "meoh",
        "acetonitrile",
        "mecn",
        "acn",
        "chloroform",
        "chcl3",
        "toluene",
        "tetrahydrofuran",
        "thf",
        "dmso",
        "gas",
    ] {
        assert!(find_solvent(solvent).is_ok(), "solvent {solvent}");
    }

    // The schema is 1, and nothing else is read as it.
    assert!(job_refusal(&MOLECULE.replace("schema = 1", "schema = 2")).contains("schema 2"));
}

// Both job references' example job.toml is a job this version reads.
#[test]
fn the_documented_job_toml_is_read() {
    for reference in JOB_REFERENCES {
        let example = reference
            .split("```toml\n")
            .nth(1)
            .and_then(|rest| rest.split("```").next())
            .unwrap();
        assert!(example.contains("[molecule]"), "{example}");
        let job = JobFile::parse(example).unwrap();
        job.resolve(false).unwrap();
    }
}

// site.toml, schema 1.
#[test]
fn site_toml_keeps_its_names() {
    let refusal = |text: &str| {
        SiteFile::parse(text, Path::new("site.toml"))
            .unwrap_err()
            .to_string()
    };
    let tables: &[(&str, &str, &[&str])] = &[
        (
            "the top level",
            "schema = 1\nzzz = 1\n",
            &[
                "schema",
                "scheduler",
                "programs",
                "methods",
                "default_methods",
            ],
        ),
        (
            "[scheduler]",
            "schema = 1\n[scheduler]\nzzz = 1\n",
            &[
                "kind",
                "queue",
                "account",
                "cores",
                "memory_gb",
                "walltime",
                "max_queued_jobs",
                "notify",
            ],
        ),
        (
            "[programs.orca]",
            "schema = 1\n[programs.orca]\nzzz = 1\n",
            &["load", "command"],
        ),
        (
            "[programs] names",
            "schema = 1\n[programs.zzz]\nload = \"x\"\n",
            &["crest", "xtb", "gaussian", "orca"],
        ),
        (
            "[default_methods] names",
            "schema = 1\n[default_methods]\nzzz = \"m\"\n",
            &["crest", "xtb", "gaussian", "orca"],
        ),
        (
            "[scheduler] kind",
            "schema = 1\n[scheduler]\nkind = \"zzz\"\n",
            &["local", "slurm", "pbs"],
        ),
    ];
    for (what, text, pinned) in tables {
        assert_kept(what, &expected_names(&refusal(text)), pinned);
    }
    let method = serde_json::from_str::<MethodTable>(r#"{"zzz": 1}"#)
        .unwrap_err()
        .to_string();
    assert_kept(
        "a [methods] table",
        &expected_names(&method),
        &["program", "keywords"],
    );
    assert!(refusal("schema = 2\n").contains("schema 2"));
    for reference in JOB_REFERENCES {
        let example = reference
            .split("```toml\n")
            .find(|block| block.starts_with("schema = 1\n\n[scheduler]"))
            .and_then(|block| block.split("```").next())
            .unwrap();
        SiteFile::parse(example, Path::new("site.toml")).unwrap();
    }
}

/// The commands under "Commands:" in `--help`.
fn listed_commands(help: &str) -> Vec<String> {
    help.split("Commands:\n")
        .nth(1)
        .unwrap()
        .lines()
        .take_while(|line| line.starts_with("  "))
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_string)
        .collect()
}

fn run(args: &[&str], dir: &Path) -> std::process::Output {
    Command::new(bin())
        .args(args)
        .current_dir(dir)
        .env("SAYUKICLUS_HOME", dir.join("home"))
        .env_remove("SAYUKICLUS_SITE")
        .output()
        .unwrap()
}

// The command set, and the exit codes: 0 done, 1 could not, 2 the command line
// is wrong.
#[test]
fn the_command_set_and_exit_codes_are_kept() {
    let dir = temp_dir("contract-commands");
    let help = run(&["--help"], &dir);
    assert_eq!(help.status.code(), Some(0));
    let commands = listed_commands(&String::from_utf8_lossy(&help.stdout));
    let pinned = [
        "new", "go", "status", "results", "retry", "accept", "drop", "stop", "check", "site",
        "isostat", "gen", "thermo",
    ];
    for command in pinned {
        assert!(
            commands.iter().any(|listed| listed == command),
            "`{command}` is part of the 1.x contract and is gone from --help: {commands:?}"
        );
        for reference in JOB_REFERENCES {
            assert!(
                reference.contains(&format!("`{command}")),
                "`{command}` is missing from a job reference"
            );
        }
    }
    let site = run(&["site", "--help"], &dir);
    let site_commands = listed_commands(&String::from_utf8_lossy(&site.stdout));
    for command in ["init", "probe", "show", "export", "import"] {
        assert!(
            site_commands.iter().any(|listed| listed == command),
            "`site {command}` is gone: {site_commands:?}"
        );
    }

    assert_eq!(run(&["--version"], &dir).status.code(), Some(0));
    // Nothing to do here is a failure, not a command-line error.
    assert_eq!(run(&["status"], &dir).status.code(), Some(1));
    assert_eq!(run(&["check"], &dir).status.code(), Some(1));
    for wrong in [
        &["go", "--no-such-option"][..],
        &["status", "--no-such-option"][..],
        &["frobnicate"][..],
        &["isostat", "--no-such-option"][..],
        &["gen", "torsion", "--no-such-option"][..],
        &["thermo", "orca", "--no-such-option"][..],
    ] {
        assert_eq!(run(wrong, &dir).status.code(), Some(2), "{wrong:?}");
    }
    for reference in JOB_REFERENCES {
        for code in ["`0`", "`1`", "`2`"] {
            assert!(
                reference.contains(code),
                "exit code {code} is missing from a job reference"
            );
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

// The four structure states, by the names the state, `held.xyz`, and `status`
// print.
#[test]
fn the_four_states_keep_their_names() {
    let names = [
        StructureState::Converged,
        StructureState::Unconverged,
        StructureState::Suspicious,
        StructureState::Failed,
    ]
    .map(|state| {
        let serialized = serde_json::to_string(&state).unwrap();
        assert_eq!(serialized, format!("\"{}\"", state.name()));
        state.name()
    });
    assert_eq!(names, ["converged", "unconverged", "suspicious", "failed"]);
    for name in names {
        for reference in JOB_REFERENCES {
            assert!(
                reference.contains(&format!("`{name}`")),
                "the state `{name}` is missing from a job reference"
            );
        }
    }
}

// An XYZ reader still recognizes the energy keys files written before 1.0 use,
// and the bare numbers of CREST and the `energy:` of xTB.
#[test]
fn xyz_comments_keep_their_energy_keys() {
    for (comment, key) in [
        ("G=-1.5", "G"),
        ("FreeEnergy=-1.5", "FreeEnergy"),
        ("free_energy=-1.5", "free_energy"),
        ("Gibbs=-1.5", "Gibbs"),
        ("E=-1.5", "E"),
        ("Energy=-1.5", "Energy"),
        ("energy=-1.5", "energy"),
        (" energy: -1.5 gnorm: 0.0001 xtb: 6.7.1", "energy"),
        ("Coordinates from ORCA-job orca E -1.5", "E"),
        ("id=c001 step=dft E=-1.5 dE_kcal=0.000", "E"),
    ] {
        let parsed = parse_comment(comment, None).unwrap();
        assert_eq!(parsed.energy_hartree, Some(-1.5), "{comment}");
        assert_eq!(parsed.energy_key.as_deref(), Some(key), "{comment}");
    }
    let crest = parse_comment("  -1.50000000", None).unwrap();
    assert_eq!(crest.energy_hartree, Some(-1.5));
}

/// The `key=value` words of an XYZ comment.
fn comment_keys(comment: &str) -> BTreeSet<String> {
    comment
        .split_whitespace()
        .filter_map(|word| word.split_once('=').map(|(key, _)| key.to_string()))
        .collect()
}

/// The comment lines of a multi-frame XYZ file.
fn comments(text: &str) -> Vec<String> {
    let lines = text.lines().collect::<Vec<_>>();
    let mut found = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let atoms = lines[index].trim().parse::<usize>().unwrap();
        found.push(lines[index + 1].to_string());
        index += atoms + 2;
    }
    found
}

fn assert_comment_keys(file: &Path, pinned: &[&str]) {
    let text = fs::read_to_string(file).unwrap();
    let found = comments(&text);
    assert!(!found.is_empty(), "{} has no frames", file.display());
    for comment in found {
        let keys = comment_keys(&comment);
        for key in pinned {
            assert!(
                keys.contains(*key),
                "{}: `{key}=` is part of the 1.x contract and is missing from {comment:?}",
                file.display()
            );
        }
    }
}

// results/ after the standard route with fake programs: its files and folders,
// the columns of summary.csv, and the keys of each XYZ comment.
#[cfg(unix)]
#[test]
fn results_keep_their_layout_columns_and_keys() {
    let (home, job) = standard_job("contract-results", |toml| toml);
    for _ in 0..3 {
        stdout(&sayukiclus(&job, &home, &["go"]));
    }
    let results = job.join("results");
    let entries = fs::read_dir(&results)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect::<BTreeSet<_>>();
    for entry in [
        "summary.csv",
        "ensemble.xyz",
        "structures",
        "steps",
        "held",
        "logs",
        "methods.txt",
        "report.html",
    ] {
        assert!(
            entries.contains(entry),
            "results/{entry} is gone: {entries:?}"
        );
        for reference in JOB_REFERENCES {
            assert!(
                reference.contains(entry),
                "results/{entry} is missing from a job reference"
            );
        }
    }

    // The columns: rank, ID, the final energy relative to the lowest, its
    // population, the final energy, each step's energies in route order, the
    // imaginary modes, and the frame in ensemble.xyz counted from 1 and from 0.
    let summary = fs::read_to_string(results.join("summary.csv")).unwrap();
    let header = summary.lines().next().unwrap();
    assert_eq!(
        header,
        "\u{feff}rank,id,dG_kcal,population_pct,G_hartree,sample_E_hartree,dft_E_hartree,dft_G_hartree,sp_E_hartree,imaginary,frame,vmd_frame"
    );
    for column in [
        "rank",
        "id",
        "dG_kcal",
        "population_pct",
        "G_hartree",
        "imaginary",
        "frame",
        "vmd_frame",
    ] {
        for reference in JOB_REFERENCES {
            assert!(
                reference.contains(&format!("`{column}`")),
                "the column `{column}` is missing from a job reference"
            );
        }
    }

    assert_comment_keys(
        &results.join("ensemble.xyz"),
        &[
            "id",
            "G",
            "dG_kcal",
            "population",
            "rank",
            "T",
            "standard_state",
        ],
    );
    assert_comment_keys(
        &results.join("steps/2-dft.xyz"),
        &["id", "step", "E", "G", "T", "standard_state"],
    );
    // Every comment starts with the job's charge and multiplicity, which XYZ
    // readers take from there, so a file of results/ keeps its electrons.
    for file in ["ensemble.xyz", "steps/2-dft.xyz", "held/held.xyz"] {
        let text = fs::read_to_string(results.join(file)).unwrap();
        for comment in comments(&text) {
            assert!(comment.starts_with("0 1 id="), "{file}: {comment:?}");
        }
    }
    let structure = fs::read_to_string(results.join("structures/01_c001_dG0.00.xyz")).unwrap();
    assert!(structure.starts_with("14\n0 1 c001"), "{structure}");
    assert_comment_keys(
        &results.join("held/held.xyz"),
        &["id", "step", "state", "geometry", "reason"],
    );
    assert_comment_keys(
        &results.join("held/c002_dft_trj.xyz"),
        &["id", "step", "geometry"],
    );
    let held = fs::read_to_string(results.join("held/held.xyz")).unwrap();
    for comment in comments(&held) {
        let state = comment
            .split_whitespace()
            .find_map(|word| word.strip_prefix("state="))
            .unwrap();
        assert!(
            ["unconverged", "suspicious", "failed"].contains(&state),
            "{comment}"
        );
        let geometry = comment
            .split_whitespace()
            .find_map(|word| word.strip_prefix("geometry="))
            .unwrap();
        assert!(["last", "step-input"].contains(&geometry), "{comment}");
    }
    for key in [
        "id",
        "step",
        "state",
        "geometry",
        "reason",
        "population",
        "rank",
        "T",
    ] {
        for reference in JOB_REFERENCES {
            assert!(
                reference.contains(&format!("`{key}=`")),
                "the comment key `{key}=` is missing from a job reference"
            );
        }
    }
    assert!(results.join("structures/01_c001_dG0.00.gjf").exists());
    assert!(results.join("logs/01_c001_dft.log").exists());
}
