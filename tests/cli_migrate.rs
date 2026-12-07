//! `sayukiclus dev migrate` and the move of the 0.4 menu's `defaults.toml`.
//!
//! The 0.4 projects are built from `examples/lab-production` and
//! `examples/lab-quick`, which are the files `sayukiclus new` copied into every
//! project, plus the project file it wrote (`*_PROJECT` below, copied from the 0.4
//! source). Edits to them stand for what the 0.4 menu or a person changed. The jobs
//! run the fake programs of `common::job`.

mod common;

use common::job::*;
use common::temp_dir;
use std::fs;
use std::path::Path;

const STANDARD_PROJECT: &str = r#"# SayukiClus project file.
[project]
name = "lab-gaussian-orca"
template = "lab-gaussian-orca"
description = "CREST/GFN2-xTB sampling -> Gaussian optfreq -> ORCA high-level SP -> combined G"
default_input = "input.xyz"

[stage.crest]
order = 10
command = "workflow"
config = "00-crest-100c.toml"

[stage.gaussian-optfreq]
order = 20
command = "workflow"
config = "01-gaussian-optfreq.toml"
scheduler = "slurm"

[stage.orca-final-sp]
order = 30
command = "workflow"
config = "02-orca-final-sp.toml"
scheduler = "slurm"

[stage.gaussian-thermo]
order = 40
command = "workflow"
config = "03-gaussian-thermo.toml"

[stage.combine-free-energy]
order = 50
command = "thermo combine"
config = "04-combine-free-energy.toml"

[stage.final-isostat]
order = 60
command = "isostat"
config = "05-final-isostat.toml"
"#;

const QUICK_PROJECT: &str = r#"# SayukiClus quick project file.
[project]
name = "lab-quick"
template = "lab-quick"
default_input = "input.xyz"

[stage.crest-xtb]
order = 10
command = "workflow"
config = "00-crest-xtb.toml"
"#;

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_dir(&path, &target);
        } else {
            fs::copy(&path, &target).unwrap();
        }
    }
}

fn example(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples")
        .join(name)
}

// Replaces the first `old` in a project file, as the 0.4 menu or a person did.
fn edit(path: &Path, old: &str, new: &str) {
    let text = fs::read_to_string(path).unwrap();
    assert!(text.contains(old), "{} has no {old}", path.display());
    fs::write(path, text.replacen(old, new, 1)).unwrap();
}

fn standard_project(dir: &Path) {
    copy_dir(&example("lab-production"), dir);
    fs::write(dir.join("sayuki.project.toml"), STANDARD_PROJECT).unwrap();
    // The 0.4 menu copied the molecule in under its own name.
    fs::write(dir.join("butane.xyz"), xyz(&butane(), "butane")).unwrap();
    edit(
        &dir.join("00-crest-100c.toml"),
        "input = \"input.xyz\"",
        "input = \"butane.xyz\"",
    );
}

fn quick_project(dir: &Path) {
    copy_dir(&example("lab-quick"), dir);
    fs::write(dir.join("sayuki.project.toml"), QUICK_PROJECT).unwrap();
    fs::write(dir.join("input.xyz"), xyz(&butane(), "butane")).unwrap();
}

// A standard project becomes a job that keeps what a person changed, leaves the
// template's own numbers to the 1.0 presets and the site, and runs.
#[cfg(unix)]
#[test]
fn a_standard_project_becomes_a_job_that_runs() {
    let dir = temp_dir("migrate-standard");
    let home = dir.join("home");
    let crest = fake_crest(&dir);
    let gaussian = fake_gaussian_optfreq(&dir);
    let orca = fake_orca(&dir);
    write_site(
        &home,
        &[("crest", &crest), ("gaussian", &gaussian), ("orca", &orca)],
    );
    let project = dir.join("butane");
    standard_project(&project);
    // A person's choices: a narrower window and more cores after DFT, and a
    // warmer temperature for the free energies.
    edit(
        &project.join("01-gaussian-optfreq.toml"),
        "energy_window = 5.0",
        "energy_window = 4.0",
    );
    edit(
        &project.join("01-gaussian-optfreq.toml"),
        "cores_per_job = 24",
        "cores_per_job = 32",
    );
    edit(
        &project.join("03-gaussian-thermo.toml"),
        "temperature = 298.15",
        "temperature = 310.0",
    );
    fs::create_dir_all(project.join(".sayukiclus")).unwrap();

    let dry = stdout(&sayukiclus(
        &dir,
        &home,
        &["dev", "migrate", "butane", "--dry-run"],
    ));
    assert!(
        dry.contains("butane: the lab-gaussian-orca project would become butane/job.toml:"),
        "{dry}"
    );
    assert!(dry.contains("Nothing was written (--dry-run)."), "{dry}");
    assert!(!project.join("job.toml").exists());

    let printed = stdout(&sayukiclus(&dir, &home, &["dev", "migrate", "butane"]));
    assert!(
        printed.contains("butane: converted the lab-gaussian-orca project into butane/job.toml."),
        "{printed}"
    );
    for note in [
        "1.0 runs CREST with the job's level, charge, multiplicity, and solvent, and CREST's own sampling settings: templates/crest-imtd-gc-100c.toml is not read.",
        "now come from the site settings",
        "0.4 took free energies at the gas-phase standard state (1 atm)",
        "The project made Gaussian available with `module load gaussian`",
        "The project submitted to slurm queue cpu, but the site settings run jobs on this machine.",
        "The 0.4 runs in .sayukiclus/ and outputs/ are not carried over",
        "Next: `sayukiclus check butane`, then `sayukiclus go butane`.",
    ] {
        assert!(printed.contains(note), "{note}\n{printed}");
    }
    let job = fs::read_to_string(project.join("job.toml")).unwrap();
    for line in [
        "structure = \"butane.xyz\"\ncharge = 0\nmultiplicity = 1\nsolvent = \"dichloromethane\"\n",
        "preset = \"standard\"\n",
        "[[step]]\nname = \"dft\"\nmethod = \"PBE1PBE/6-31G(d,p) EmpiricalDispersion=GD3BJ Int=UltraFine\"  # from templates/gaussian-pbe0-631gdp-dcm.gjf\nkeep = { preset = \"standard\", energy_window = 4.0 }\ncores = 32\n",
        "[[step]]\nname = \"sp\"\nmethod = \"wB97M-V def2-TZVPP TightSCF\"  # from templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp\n",
        "[thermo]\ntemperature = 310.0\n",
    ] {
        assert!(job.contains(line), "{line}\n{job}");
    }
    // The template's own numbers stay with the presets: no sample step, no [final].
    assert!(!job.contains("name = \"sample\""), "{job}");
    assert!(!job.contains("[final]"), "{job}");

    // Once written, a second run asks before replacing it.
    let again = refused(&sayukiclus(&dir, &home, &["dev", "migrate", "butane"]));
    assert!(again.contains("pass --force to replace it"), "{again}");

    // The job runs: its first step samples with CREST.
    stdout(&sayukiclus(&project, &home, &["go"]));
    assert_eq!(state(&project)["steps"][0]["name"], "sample");
}

// From a folder of projects, each converts on its own: a standard and a quick one
// become jobs, and one a person put together gets a report and a proposal.
#[cfg(unix)]
#[test]
fn a_folder_of_projects_converts_each_and_reports_the_rest() {
    let dir = temp_dir("migrate-folder");
    let home = dir.join("home");
    write_site(&home, &[]);
    standard_project(&dir.join("standard"));
    quick_project(&dir.join("quick"));
    let odd = dir.join("odd");
    standard_project(&odd);
    edit(
        &odd.join("sayuki.project.toml"),
        "template = \"lab-gaussian-orca\"",
        "template = \"my-route\"",
    );
    fs::write(
        odd.join("sayuki.project.toml"),
        format!(
            "{}\n[stage.xtb-preopt]\norder = 15\ncommand = \"workflow\"\nconfig = \"00b-xtb.toml\"\n",
            fs::read_to_string(odd.join("sayuki.project.toml")).unwrap()
        ),
    )
    .unwrap();
    fs::write(
        odd.join("00b-xtb.toml"),
        "[workflow]\nsource = \"run\"\n\n[run]\nbackend = \"xtb\"\n",
    )
    .unwrap();

    // Before: a 1.0 command here names the projects and the way over.
    let before = refused(&sayukiclus(&dir, &home, &["status"]));
    assert!(
        before.contains(
            "this directory has no job, but odd, quick, standard are SayukiClus 0.4 projects; `sayukiclus dev migrate` here"
        ),
        "{before}"
    );

    let output = sayukiclus(&dir, &home, &["dev", "migrate"]);
    let printed = String::from_utf8_lossy(&output.stdout);
    let error = refused(&output);
    assert!(
        error.contains("not converted: odd; see each report above"),
        "{error}"
    );
    assert!(
        printed.contains("== odd\nodd: the my-route project was not converted, because\n"),
        "{printed}"
    );
    assert!(
        printed.contains("  - its template is my-route, not lab-gaussian-orca or lab-quick, the two that `sayukiclus new` and the 0.4 menu made\n  - stage xtb-preopt runs xtb on each structure, which no step of a 1.0 route does\n"),
        "{printed}"
    );
    assert!(
        printed.contains("A job.toml that follows the project, to check and save by hand:"),
        "{printed}"
    );
    assert!(!odd.join("job.toml").exists());
    assert!(
        printed.contains("quick: converted the lab-quick project into quick/job.toml."),
        "{printed}"
    );
    let quick = fs::read_to_string(dir.join("quick/job.toml")).unwrap();
    assert!(quick.contains("preset = \"quick\""), "{quick}");
    assert!(quick.contains("structure = \"input.xyz\""), "{quick}");
    assert!(quick.contains("solvent = \"dichloromethane\""), "{quick}");
    assert!(dir.join("standard/job.toml").is_file());

    // After: the converted ones are jobs, side by side in one table.
    let table = stdout(&sayukiclus(&dir, &home, &["status"]));
    assert!(table.contains("quick "), "{table}");
    assert!(table.contains("standard "), "{table}");
}

// What disagrees between a project's files is for a person, not a guess.
#[test]
fn disagreeing_files_are_reported_not_guessed() {
    let dir = temp_dir("migrate-disagree");
    let home = dir.join("home");
    write_site(&home, &[]);
    standard_project(&dir);
    edit(
        &dir.join("02-orca-final-sp.toml"),
        "charge = 0",
        "charge = 1",
    );
    edit(
        &dir.join("templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp"),
        "SMDsolvent \"CH2Cl2\"",
        "SMDsolvent \"water\"",
    );
    let output = sayukiclus(&dir, &home, &["dev", "migrate"]);
    let printed = String::from_utf8_lossy(&output.stdout);
    let error = refused(&output);
    assert!(
        error.contains("this directory was not converted"),
        "{error}"
    );
    assert!(
        printed.contains("the solvent differs between files: dichloromethane in templates/crest-imtd-gc-100c.toml, dichloromethane in templates/gaussian-pbe0-631gdp-dcm.gjf, water in templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp"),
        "{printed}"
    );
    assert!(
        printed.contains("the charge differs between files: 0 in 01-gaussian-optfreq.toml, 1 in 02-orca-final-sp.toml, 0 in templates/crest-imtd-gc-100c.toml"),
        "{printed}"
    );
    assert!(!dir.join("job.toml").exists());
}

// The 0.4 menu's saved queue settings become site.toml the first time a 1.0
// command reads the site, once, and the old file stays for a 0.4 binary.
#[test]
fn the_menu_defaults_become_site_toml_once() {
    let dir = temp_dir("migrate-defaults");
    let home = dir.join("home");
    fs::create_dir_all(&home).unwrap();
    let defaults = "[cluster]\nscheduler = \"slurm\"\nqueue = \"cpu\"\naccount = \"\"\nwalltime = \"48:00:00\"\ngaussian_load = \"module load gaussian/16\"\norca_load = \"\"\ncrest_load = \"\"\ncores = 24\nmemory_gb = 120\n";
    fs::write(home.join("defaults.toml"), defaults).unwrap();

    let output = sayukiclus(&dir, &home, &["site", "show"]);
    let printed = stdout(&output);
    let note = String::from_utf8_lossy(&output.stderr);
    assert!(
        note.contains("defaults.toml, saved by the 0.4 menu, into"),
        "{note}"
    );
    assert!(printed.contains("module load gaussian/16"), "{printed}");
    let site = fs::read_to_string(home.join("site.toml")).unwrap();
    assert!(site.contains("kind = \"slurm\""), "{site}");
    assert!(site.contains("queue = \"cpu\""), "{site}");
    assert!(site.contains("memory_gb = 120"), "{site}");
    assert!(!site.contains("account"), "{site}");
    assert_eq!(
        fs::read_to_string(home.join("defaults.toml")).unwrap(),
        defaults
    );

    let again = sayukiclus(&dir, &home, &["site", "show"]);
    stdout(&again);
    assert!(String::from_utf8_lossy(&again.stderr).is_empty());
}
