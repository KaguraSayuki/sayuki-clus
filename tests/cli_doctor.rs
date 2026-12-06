mod common;

use common::{bin, path_with_only_stub_programs, path_with_stub_programs, temp_dir};
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

#[test]
fn cli_doctor_project_checks_stage_links() {
    let dir = temp_dir("cli-doctor-project");
    let project = dir.join("dopamine-job");
    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["project", "init", "lab-gaussian-orca", "-o", "dopamine-job"])
        .output()
        .unwrap();
    assert!(output.status.success());
    fs::write(project.join("input.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();

    let doctor = Command::new(bin())
        .current_dir(&project)
        .env("MODULESHOME", "/usr/share/modules")
        .env(
            "PATH",
            path_with_stub_programs(&dir, &["crest", "g16", "orca", "sbatch"]),
        )
        .args(["doctor", "--project", "--strict"])
        .output()
        .unwrap();
    assert!(doctor.status.success());
    let stdout = String::from_utf8_lossy(&doctor.stdout);
    assert!(stdout.contains("project"));
    assert!(stdout.contains("loaded sayuki.project.toml with 6 stage(s)"));
    assert!(stdout.contains("CREST TOML chrg=0 is used"));
    assert!(stdout.contains("CREST TOML uhf=0 is used"));
    assert!(stdout.contains("charge consistent: crest sample.crest TOML=0"));
    assert!(stdout.contains("multiplicity consistent: crest sample.crest TOML=1"));
    assert!(stdout.contains("uhf consistent: crest sample.crest TOML=0"));
    assert!(stdout.contains("stage:gaussian-optfreq"));
    assert!(stdout.contains("input linked from earlier stage"));
    assert!(stdout.contains("gaussian template file"));
    assert!(stdout.contains("Gaussian %NProc uses template core placeholder = 24"));
    assert!(stdout.contains("Gaussian %Mem=240GB is within scheduler memory 240G"));
    assert!(stdout.contains("stage:combine-free-energy"));
    assert!(stdout.contains("corrections linked from earlier stage"));
    assert!(stdout.contains("ORCA %pal uses {pal} = 24"));
    assert!(stdout.contains("ORCA %maxcore 10000 MB * pal 24 fits scheduler memory 240G"));
    assert!(stdout
        .contains("ORCA single-point input comes from gaussian optfreq stage gaussian-optfreq"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_doctor_project_fails_on_cross_stage_charge_mismatch() {
    let dir = temp_dir("cli-doctor-project-spin-mismatch");
    fs::write(dir.join("input.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();
    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"spin-mismatch\"\n\n[stage.gaussian]\norder = 10\ncommand = \"workflow\"\nconfig = \"gaussian.toml\"\n\n[stage.orca]\norder = 20\ncommand = \"workflow\"\nconfig = \"orca.toml\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("gaussian.toml"),
        "[workflow]\nsource = \"run\"\nisomers_output = \"outputs/gaussian.xyz\"\noutput = \"outputs/gaussian-cluster.xyz\"\n\n[run]\ninput = \"input.xyz\"\noutput = \"outputs/gaussian.xyz\"\nbackend = \"gaussian\"\nworkdir = \".sayukiclus/gaussian\"\ncharge = 0\nmultiplicity = 1\n\n[isostat]\nenergy_key = \"E\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("orca.toml"),
        "[workflow]\nsource = \"run\"\nisomers_output = \"outputs/orca.xyz\"\noutput = \"outputs/orca-cluster.xyz\"\n\n[run]\ninput = \"outputs/gaussian.xyz\"\noutput = \"outputs/orca.xyz\"\nbackend = \"orca\"\nworkdir = \".sayukiclus/orca\"\ncharge = 1\nmultiplicity = 1\n\n[isostat]\nenergy_key = \"E\"\n",
    )
    .unwrap();

    let doctor = Command::new(bin())
        .current_dir(&dir)
        .args(["doctor", "--project", "--strict"])
        .output()
        .unwrap();
    assert!(!doctor.status.success());
    let stdout = String::from_utf8_lossy(&doctor.stdout);
    assert!(stdout.contains("charge mismatch across stages"));
    assert!(stdout.contains("gaussian run.gaussian=0"));
    assert!(stdout.contains("orca run.orca=1"));
    assert!(stdout.contains("multiplicity consistent"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_doctor_project_compares_gjf_charge_with_stages() {
    let dir = temp_dir("cli-doctor-project-input-charge");
    let project = dir.join("job");
    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["new", "job"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let gjf = |charge: i32| format!("# hf/3-21g\n\nion\n\n{} 1\nH 0 0 0\nH 0 0 0.74\n\n", charge);
    let path = path_with_stub_programs(&dir, &["crest", "g16", "orca", "sbatch"]);
    let config = fs::read_to_string(project.join("00-crest-100c.toml")).unwrap();
    fs::write(
        project.join("00-crest-100c.toml"),
        config.replacen("input = \"input.xyz\"", "input = \"mol.gjf\"", 1),
    )
    .unwrap();

    // A neutral .gjf is the manual's first path, and must pass as written.
    fs::write(project.join("mol.gjf"), gjf(0)).unwrap();
    let matched = Command::new(bin())
        .current_dir(&project)
        .env("MODULESHOME", "/usr/share/modules")
        .env("PATH", &path)
        .arg("check")
        .output()
        .unwrap();
    assert!(
        matched.status.success(),
        "{}",
        String::from_utf8_lossy(&matched.stdout)
    );
    let stdout = String::from_utf8_lossy(&matched.stdout);
    assert!(stdout.contains("charge consistent: input mol.gjf=0"));
    assert!(stdout.contains("topology_reference linked from earlier stage"));

    fs::write(project.join("mol.gjf"), gjf(1)).unwrap();
    let mismatched = Command::new(bin())
        .current_dir(&project)
        .env("MODULESHOME", "/usr/share/modules")
        .env("PATH", &path)
        .arg("check")
        .output()
        .unwrap();
    assert!(!mismatched.status.success());
    let stdout = String::from_utf8_lossy(&mismatched.stdout);
    assert!(stdout.contains("charge mismatch across stages: input mol.gjf=1"));
    assert!(stdout.contains("crest sample.crest TOML=0"));
    let _ = fs::remove_dir_all(dir);
}

// Ubuntu desktops put the GNOME screen reader at /usr/bin/orca. The stub carries the
// start of that real file, so this breaks if the signature stops matching it.
const GNOME_ORCA_HEAD: &str = "#! /usr/bin/python3\n#\n# Orca\n#\n# Copyright 2010-2012 The Orca Team\n# Copyright 2012 Igalia, S.L.\n#\n";

#[test]
fn cli_doctor_rejects_the_gnome_screen_reader_as_orca() {
    let dir = temp_dir("cli-doctor-gnome-orca");
    let project = dir.join("job");
    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["new", "job"])
        .output()
        .unwrap();
    assert!(output.status.success());
    fs::write(project.join("input.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();
    let path = path_with_stub_programs(&dir, &["crest", "g16", "orca", "sbatch"]);
    let orca = dir.join("stub-bin/orca");
    fs::write(&orca, GNOME_ORCA_HEAD).unwrap();
    let check = || {
        Command::new(bin())
            .current_dir(&project)
            .env("MODULESHOME", "/usr/share/modules")
            .env("MODULESHOME", "/usr/share/modules")
            .env("PATH", &path)
            .arg("check")
            .output()
            .unwrap()
    };

    // The template's `module load orca` may put real ORCA first, so this only warns.
    let provided = check();
    let stdout = String::from_utf8_lossy(&provided.stdout);
    assert!(provided.status.success(), "{stdout}");
    assert!(
        stdout.contains("is the GNOME screen reader, not the ORCA chemistry program; expected [scheduler].prelude to put ORCA first"),
        "{stdout}"
    );

    // Nothing else can replace it, so the stage would start the screen reader.
    let config = fs::read_to_string(project.join("02-orca-final-sp.toml")).unwrap();
    fs::write(
        project.join("02-orca-final-sp.toml"),
        config.replace("prelude = \"module load orca\"\n", ""),
    )
    .unwrap();
    let unprovided = check();
    let stdout = String::from_utf8_lossy(&unprovided.stdout);
    assert!(!unprovided.status.success(), "{stdout}");
    assert!(stdout.contains("FAIL   stage:orca-final-sp"), "{stdout}");
    assert!(
        stdout.contains(
            "not the ORCA chemistry program; install it, add it to PATH, or set [orca].bin"
        ),
        "{stdout}"
    );

    // A site's own wrapper around real ORCA is still a script, and must pass.
    fs::write(&orca, "#!/bin/sh\nexec /opt/orca/orca \"$@\"\n").unwrap();
    let wrapper = check();
    let stdout = String::from_utf8_lossy(&wrapper.stdout);
    assert!(wrapper.status.success(), "{stdout}");
    assert!(!stdout.contains("screen reader"), "{stdout}");

    // Standalone doctor runs the same test and must not start the reader to probe it.
    fs::write(&orca, GNOME_ORCA_HEAD).unwrap();
    let standalone = Command::new(bin())
        .current_dir(&project)
        .env("MODULESHOME", "/usr/share/modules")
        .env("PATH", &path)
        .args([
            "doctor",
            "--backend",
            "orca",
            "-i",
            "input.xyz",
            "--probe-executables",
        ])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&standalone.stdout);
    assert!(stdout.contains("FAIL   orca"), "{stdout}");
    assert!(!stdout.contains("orca version"), "{stdout}");
    let _ = fs::remove_dir_all(dir);
}

// A queued stage without a memory or time limit is submitted with the queue's
// defaults. The job script just lacks the line, so `check` is where it shows.
#[cfg(unix)]
#[test]
fn cli_check_warns_when_a_queued_stage_sets_no_memory_or_time() {
    let dir = temp_dir("cli-doctor-job-limits");
    let project = dir.join("job");
    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["new", "job"])
        .output()
        .unwrap();
    assert!(output.status.success());
    fs::write(project.join("input.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();
    let path = path_with_stub_programs(&dir, &["crest", "g16", "orca", "sbatch"]);
    let check = || {
        let output = Command::new(bin())
            .current_dir(&project)
            .env("MODULESHOME", "/usr/share/modules")
            .env("PATH", &path)
            .arg("check")
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).to_string()
    };
    let crest = project.join("00-crest-100c.toml");
    let template = fs::read_to_string(&crest).unwrap();
    assert!(template.contains("memory_per_job = \"240G\""), "{template}");
    assert!(template.contains("walltime = \"48:00:00\""), "{template}");
    let queued = format!(
        "{}\n[scheduler]\nkind = \"slurm\"\nqueue = \"cpu\"\n",
        template
    );

    // The templates set both, for the CREST stage as for the others.
    fs::write(&crest, &queued).unwrap();
    let stdout = check();
    assert!(!stdout.contains("the job script sets no"), "{stdout}");

    fs::write(
        &crest,
        queued
            .replace("memory_per_job = \"240G\"\n", "")
            .replace("walltime = \"48:00:00\"\n", ""),
    )
    .unwrap();
    let stdout = check();
    assert!(
        stdout.contains(
            "WARN   stage:crest    the job script sets no memory or time limit, so the queue's default applies; set memory_per_job and walltime in [resources.crest]"
        ),
        "{stdout}"
    );
    assert!(
        !stdout.contains("stage:gaussian-optfreq: the job script sets no"),
        "{stdout}"
    );

    fs::write(&crest, queued.replace("walltime = \"48:00:00\"\n", "")).unwrap();
    let stdout = check();
    assert!(
        stdout.contains(
            "sets no time limit, so the queue's default applies; set walltime in [resources.crest]"
        ),
        "{stdout}"
    );
    let _ = fs::remove_dir_all(dir);
}

// The stub prints what `sinfo -h -N -o %P|%c|%m` prints on a one-node cluster. It
// sits first on PATH, so this test does not depend on the machine's real Slurm.
#[cfg(unix)]
#[test]
fn cli_doctor_compares_slurm_stages_with_sinfo() {
    use std::os::unix::fs::PermissionsExt;

    let dir = temp_dir("cli-doctor-slurm-limits");
    let project = dir.join("job");
    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["new", "job"])
        .output()
        .unwrap();
    assert!(output.status.success());
    fs::write(project.join("input.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();
    let path = path_with_stub_programs(&dir, &["crest", "g16", "orca", "sbatch"]);
    let check = || {
        Command::new(bin())
            .current_dir(&project)
            .env("MODULESHOME", "/usr/share/modules")
            .env("MODULESHOME", "/usr/share/modules")
            .env("PATH", &path)
            .arg("check")
            .output()
            .unwrap()
    };

    // No sinfo on PATH is not a reason to refuse the project.
    let unknown = check();
    let stdout = String::from_utf8_lossy(&unknown.stdout);
    assert!(unknown.status.success(), "{stdout}");
    assert!(stdout.contains("Slurm limits not checked"), "{stdout}");

    let sinfo = dir.join("stub-bin/sinfo");
    fs::write(&sinfo, "#!/bin/sh\necho 'local*|20|90000'\n").unwrap();
    fs::set_permissions(&sinfo, fs::Permissions::from_mode(0o755)).unwrap();

    // The templates describe another cluster, so the queue name is the first miss.
    // Their size is wrong for this one too, and the same check says so, judged
    // against the largest node of any partition.
    let wrong_queue = check();
    let stdout = String::from_utf8_lossy(&wrong_queue.stdout);
    assert!(!wrong_queue.status.success(), "{stdout}");
    assert!(
        stdout
            .contains("partition cpu does not exist here; set [scheduler].queue to one of: local"),
        "{stdout}"
    );
    assert!(
        stdout.contains("job asks for 24 CPUs, but no partition here has a node with more than 20"),
        "{stdout}"
    );
    assert!(
        stdout.contains(
            "job asks for 240G of memory, but no partition here has a node with more than 90000 MB"
        ),
        "{stdout}"
    );

    let configs = ["01-gaussian-optfreq.toml", "02-orca-final-sp.toml"];
    let edit = |from: &str, to: &str| {
        for name in configs {
            let text = fs::read_to_string(project.join(name)).unwrap();
            fs::write(project.join(name), text.replace(from, to)).unwrap();
        }
    };
    edit("queue = \"cpu\"", "queue = \"local\"");
    let too_large = check();
    let stdout = String::from_utf8_lossy(&too_large.stdout);
    assert!(!too_large.status.success(), "{stdout}");
    assert!(
        stdout.contains("job asks for 24 CPUs, but partition local has at most 20 on a node"),
        "{stdout}"
    );
    assert!(
        stdout.contains("job asks for 240G of memory, but partition local has at most 90000 MB"),
        "{stdout}"
    );

    edit("cores_per_job = 24", "cores_per_job = 8");
    edit("memory_per_job = \"240G\"", "memory_per_job = \"80G\"");
    edit("mem = \"240GB\"", "mem = \"70GB\"");
    edit("%maxcore 10000", "%maxcore 8000");
    let fitted = check();
    let stdout = String::from_utf8_lossy(&fitted.stdout);
    assert!(
        stdout.contains("Slurm partition local fits 8 CPUs"),
        "{stdout}"
    );
    assert!(!stdout.contains("job asks for"), "{stdout}");
    assert!(!stdout.contains("does not exist here"), "{stdout}");

    // A job that fits some node is not blamed for the queue name alone.
    edit("queue = \"local\"", "queue = \"cpu\"");
    let fits_elsewhere = check();
    let stdout = String::from_utf8_lossy(&fits_elsewhere.stdout);
    assert!(
        stdout.contains("partition cpu does not exist here"),
        "{stdout}"
    );
    assert!(!stdout.contains("job asks for"), "{stdout}");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_doctor_project_reports_missing_stage_programs() {
    let dir = temp_dir("cli-doctor-project-programs");
    let project = dir.join("job");
    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["new", "job"])
        .output()
        .unwrap();
    assert!(output.status.success());
    fs::write(project.join("input.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();

    // Nothing installed: crest has no setup to rescue it, and the scheduler stages
    // cannot submit. g16 and orca only warn, because the templates load them
    // through [scheduler].prelude, which a login shell cannot verify.
    let missing = Command::new(bin())
        .current_dir(&project)
        .env("MODULESHOME", "/usr/share/modules")
        .env("PATH", path_with_only_stub_programs(&dir, &[]))
        .arg("check")
        .output()
        .unwrap();
    assert!(!missing.status.success());
    let stdout = String::from_utf8_lossy(&missing.stdout);
    assert!(stdout.contains("FAIL   stage:crest"));
    assert!(stdout.contains("crest: not found in PATH; install it, add it to PATH"));
    assert!(stdout.contains("sbatch: not found in PATH; submit this stage from a machine"));
    assert!(stdout.contains("g16: not found in PATH here; expected from [scheduler].prelude"));
    assert!(stdout.contains("orca: not found in PATH here; expected from [scheduler].prelude"));

    // Those warnings alone must not fail the check.
    let available = Command::new(bin())
        .current_dir(&project)
        .env("MODULESHOME", "/usr/share/modules")
        .env(
            "PATH",
            path_with_only_stub_programs(&dir, &["crest", "sbatch"]),
        )
        .arg("check")
        .output()
        .unwrap();
    assert!(available.status.success());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_doctor_project_fails_on_unreadable_topology_reference() {
    let dir = temp_dir("cli-doctor-project-bad-reference");
    fs::write(dir.join("input.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();
    fs::write(dir.join("notes.txt"), "not coordinates\n").unwrap();
    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"bad-reference\"\n\n[stage.clean]\ncommand = \"isostat\"\nconfig = \"clean.toml\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("clean.toml"),
        "[isostat]\ninput = \"input.xyz\"\noutput = \"cluster.xyz\"\ntopology_reference = \"notes.txt\"\n",
    )
    .unwrap();

    let doctor = Command::new(bin())
        .current_dir(&dir)
        .args(["doctor", "--project", "--strict"])
        .output()
        .unwrap();
    assert!(!doctor.status.success());
    let stdout = String::from_utf8_lossy(&doctor.stdout);
    assert!(stdout.contains("topology_reference cannot be read"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_doctor_project_fails_when_orca_sp_skips_optfreq_geometry() {
    let dir = temp_dir("cli-doctor-project-orca-sp-source");
    fs::write(dir.join("input.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();
    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"bad-orca-sp-source\"\n\n[stage.xtb]\norder = 10\ncommand = \"workflow\"\nconfig = \"xtb.toml\"\n\n[stage.orca]\norder = 20\ncommand = \"workflow\"\nconfig = \"orca.toml\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("xtb.toml"),
        "[workflow]\nsource = \"run\"\nisomers_output = \"outputs/xtb.xyz\"\noutput = \"outputs/xtb-cluster.xyz\"\n\n[run]\ninput = \"input.xyz\"\noutput = \"outputs/xtb.xyz\"\nbackend = \"xtb\"\nworkdir = \".sayukiclus/xtb\"\n\n[isostat]\nenergy_key = \"E\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("orca.toml"),
        "[workflow]\nsource = \"run\"\nisomers_output = \"outputs/orca.xyz\"\noutput = \"outputs/orca-cluster.xyz\"\n\n[run]\ninput = \"outputs/xtb.xyz\"\noutput = \"outputs/orca.xyz\"\nbackend = \"orca\"\nworkdir = \".sayukiclus/orca\"\n\n[orca]\nkeywords = \"wB97M-V def2-TZVPP TightSCF XYZFILE\"\n\n[isostat]\nenergy_key = \"E\"\n",
    )
    .unwrap();

    let doctor = Command::new(bin())
        .current_dir(&dir)
        .args(["doctor", "--project", "--strict"])
        .output()
        .unwrap();
    assert!(!doctor.status.success());
    let stdout = String::from_utf8_lossy(&doctor.stdout);
    assert!(stdout.contains("ORCA single-point input comes from xtb (workflow run.xtb)"));
    assert!(stdout.contains("instead of optfreq geometry"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_doctor_project_accepts_orca_sp_from_orca_optfreq_geometry() {
    let dir = temp_dir("cli-doctor-project-orca-optfreq-sp");
    fs::write(dir.join("input.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();
    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"orca-optfreq-sp\"\n\n[stage.orca-optfreq]\norder = 10\ncommand = \"workflow\"\nconfig = \"orca-optfreq.toml\"\n\n[stage.orca-sp]\norder = 20\ncommand = \"workflow\"\nconfig = \"orca-sp.toml\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("orca-optfreq.toml"),
        "[workflow]\nsource = \"run\"\nisomers_output = \"outputs/orca-optfreq.xyz\"\noutput = \"outputs/orca-optfreq-cluster.xyz\"\n\n[run]\ninput = \"input.xyz\"\noutput = \"outputs/orca-optfreq.xyz\"\nbackend = \"orca\"\nworkdir = \".sayukiclus/orca-optfreq\"\n\n[orca]\nkeywords = \"B97-3c Opt Freq XYZFILE\"\n\n[isostat]\nenergy_key = \"E\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("orca-sp.toml"),
        "[workflow]\nsource = \"run\"\nisomers_output = \"outputs/orca-sp.xyz\"\noutput = \"outputs/orca-sp-cluster.xyz\"\n\n[run]\ninput = \"outputs/orca-optfreq.xyz\"\noutput = \"outputs/orca-sp.xyz\"\nbackend = \"orca\"\nworkdir = \".sayukiclus/orca-sp\"\n\n[orca]\nkeywords = \"wB97M-V def2-TZVPP TightSCF XYZFILE\"\n\n[isostat]\nenergy_key = \"E\"\n",
    )
    .unwrap();

    let doctor = Command::new(bin())
        .current_dir(&dir)
        .env("PATH", path_with_stub_programs(&dir, &["orca"]))
        .args(["doctor", "--project", "--strict"])
        .output()
        .unwrap();
    assert!(doctor.status.success());
    let stdout = String::from_utf8_lossy(&doctor.stdout);
    assert!(stdout.contains("ORCA single-point input comes from orca optfreq stage orca-optfreq"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_doctor_project_accepts_gaussian_optfreq_direct_thermo() {
    let dir = temp_dir("cli-doctor-project-gaussian-thermo");
    fs::write(dir.join("input.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();
    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"gaussian-thermo\"\n\n[stage.gaussian-optfreq]\norder = 10\ncommand = \"workflow\"\nconfig = \"gaussian-optfreq.toml\"\n\n[stage.gaussian-thermo]\norder = 20\ncommand = \"workflow\"\nconfig = \"gaussian-thermo.toml\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("gaussian-optfreq.toml"),
        "[workflow]\nsource = \"run\"\nisomers_output = \"outputs/gaussian-optfreq.xyz\"\noutput = \"outputs/gaussian-optfreq-cluster.xyz\"\n\n[run]\ninput = \"input.xyz\"\noutput = \"outputs/gaussian-optfreq.xyz\"\nbackend = \"gaussian\"\nworkdir = \".sayukiclus/gaussian-optfreq\"\n\n[gaussian]\nroute = \"#p opt freq pbe1pbe/6-31G(d)\"\n\n[isostat]\nenergy_key = \"E\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("gaussian-thermo.toml"),
        "[workflow]\nsource = \"thermo\"\nisomers_output = \"outputs/gaussian-thermo.xyz\"\noutput = \"outputs/gaussian-thermo-cluster.xyz\"\n\n[thermo]\nengine = \"gaussian\"\ninput = \"outputs/gaussian-optfreq.xyz\"\noutput = \"outputs/gaussian-thermo.xyz\"\nworkdir = \".sayukiclus/gaussian-optfreq\"\n\n[isostat]\nenergy_key = \"G\"\n",
    )
    .unwrap();

    let doctor = Command::new(bin())
        .current_dir(&dir)
        .env("PATH", path_with_stub_programs(&dir, &["g16"]))
        .args(["doctor", "--project", "--strict"])
        .output()
        .unwrap();
    assert!(doctor.status.success());
    let stdout = String::from_utf8_lossy(&doctor.stdout);
    assert!(stdout.contains("thermo input linked from earlier stage"));
    assert!(stdout.contains("thermo workdir linked from earlier stage"));
    assert!(!stdout.contains("ORCA single-point"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_doctor_project_warns_when_sample_overrides_crest_toml_charge() {
    let dir = temp_dir("cli-doctor-project-crest-override");
    fs::create_dir_all(dir.join("templates")).unwrap();
    fs::write(dir.join("input.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();
    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"crest-override\"\n\n[stage.crest]\ncommand = \"workflow\"\nconfig = \"crest.toml\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("templates/crest.toml"),
        "[calculation]\n[[calculation.level]]\nmethod = \"gfn2\"\nchrg = 0\nuhf = 0\n",
    )
    .unwrap();
    fs::write(
        dir.join("crest.toml"),
        "[workflow]\nsource = \"sample\"\nsample_output = \"sampled.xyz\"\noutput = \"cluster.xyz\"\n\n[sample]\ninput = \"input.xyz\"\nengine = \"crest\"\nworkdir = \".sayukiclus/crest\"\ncharge = 1\nuhf = 2\n\n[crest]\ninput = \"templates/crest.toml\"\n\n[isostat]\nenergy_key = \"E\"\n",
    )
    .unwrap();

    let doctor = Command::new(bin())
        .current_dir(&dir)
        .env("PATH", path_with_stub_programs(&dir, &["crest"]))
        .args(["doctor", "--project", "--strict"])
        .output()
        .unwrap();
    assert!(doctor.status.success());
    let stdout = String::from_utf8_lossy(&doctor.stdout);
    assert!(stdout.contains("[sample].charge=1 overrides CREST TOML chrg=0"));
    assert!(stdout.contains("[sample].uhf=2 overrides CREST TOML uhf=0"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_doctor_project_fails_on_template_resource_mismatch() {
    let dir = temp_dir("cli-doctor-project-resource-mismatch");
    fs::create_dir_all(dir.join("templates")).unwrap();
    fs::write(dir.join("input.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();
    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"resource-mismatch\"\n\n[stage.gaussian]\ncommand = \"workflow\"\nconfig = \"gaussian.toml\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("templates/bad.gjf"),
        "%NProcShared=4\n%Mem=8GB\n#P HF/STO-3G\n\nbad\n\n{charge} {multiplicity}\n{coordinates}\n",
    )
    .unwrap();
    fs::write(
        dir.join("gaussian.toml"),
        "[workflow]\nsource = \"run\"\nisomers_output = \"isomers.xyz\"\noutput = \"cluster.xyz\"\n\n[resources.gaussian]\ncores_per_job = 8\nmemory_per_job = \"16GB\"\n\n[run]\ninput = \"input.xyz\"\nbackend = \"gaussian\"\nworkdir = \".sayukiclus/g16\"\n\n[gaussian]\ntemplate = \"templates/bad.gjf\"\nmem = \"16GB\"\n\n[isostat]\nenergy_key = \"E\"\n",
    )
    .unwrap();

    let doctor = Command::new(bin())
        .current_dir(&dir)
        .args(["doctor", "--project", "--strict"])
        .output()
        .unwrap();
    assert!(!doctor.status.success());
    let stdout = String::from_utf8_lossy(&doctor.stdout);
    assert!(stdout.contains("Gaussian template literal %NProc=4 differs"));
    assert!(stdout.contains("Gaussian template literal %Mem=8GB differs"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_doctor_project_accepts_common_gaussian_link0_prefixes() {
    let dir = temp_dir("cli-doctor-project-gaussian-prefixes");
    fs::create_dir_all(dir.join("templates")).unwrap();
    fs::write(dir.join("input.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();
    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"gaussian-prefixes\"\n\n[stage.gaussian]\ncommand = \"workflow\"\nconfig = \"gaussian.toml\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("templates/common.gjf"),
        "%nproc 8\n%mem 16GB\n#p opt freq pbe1pbe genecp em=gd3bj\n\ncommon\n\n{charge} {multiplicity}\n{coordinates}\n",
    )
    .unwrap();
    fs::write(
        dir.join("gaussian.toml"),
        "[workflow]\nsource = \"run\"\nisomers_output = \"isomers.xyz\"\noutput = \"cluster.xyz\"\n\n[resources.gaussian]\ncores_per_job = 8\nmemory_per_job = \"16GB\"\n\n[run]\ninput = \"input.xyz\"\nbackend = \"gaussian\"\nworkdir = \".sayukiclus/g16\"\n\n[gaussian]\ntemplate = \"templates/common.gjf\"\n\n[isostat]\nenergy_key = \"E\"\n",
    )
    .unwrap();

    let doctor = Command::new(bin())
        .current_dir(&dir)
        .env("PATH", path_with_stub_programs(&dir, &["g16"]))
        .args(["doctor", "--project", "--strict"])
        .output()
        .unwrap();
    assert!(doctor.status.success());
    let stdout = String::from_utf8_lossy(&doctor.stdout);
    assert!(stdout.contains("Gaussian template literal %NProc=8 matches config"));
    assert!(stdout.contains("Gaussian template uses literal %Mem=16GB"));
    assert!(stdout.contains("Gaussian %Mem=16GB is within scheduler memory 16GB"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_doctor_project_accepts_genecp_sdd_for_period4_plus_elements() {
    let dir = temp_dir("cli-doctor-project-genecp-ok");
    fs::create_dir_all(dir.join("templates")).unwrap();
    fs::write(dir.join("input.xyz"), "1\n0 1\nBr 0 0 0\n").unwrap();
    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"genecp-ok\"\n\n[stage.gaussian]\ncommand = \"workflow\"\nconfig = \"gaussian.toml\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("templates/genecp.gjf"),
        "%nproc 8\n%mem 16GB\n#p opt freq pbe1pbe genecp em=gd3bj\n\ncommon\n\n{charge} {multiplicity}\n{coordinates}\n\n{extra_sections}\n",
    )
    .unwrap();
    fs::write(
        dir.join("gaussian.toml"),
        "[workflow]\nsource = \"run\"\nisomers_output = \"isomers.xyz\"\noutput = \"cluster.xyz\"\n\n[resources.gaussian]\ncores_per_job = 8\nmemory_per_job = \"16GB\"\n\n[run]\ninput = \"input.xyz\"\nbackend = \"gaussian\"\nworkdir = \".sayukiclus/g16\"\n\n[gaussian]\ntemplate = \"templates/genecp.gjf\"\nextra_sections = \"C H O N 0\\n6-31G(d,p)\\n****\\nBr 0\\nSDD\\n****\\nBr 0\\nSDD\\n\"\n\n[isostat]\nenergy_key = \"E\"\n",
    )
    .unwrap();

    let doctor = Command::new(bin())
        .current_dir(&dir)
        .env("PATH", path_with_stub_programs(&dir, &["g16"]))
        .args(["doctor", "--project", "--strict"])
        .output()
        .unwrap();
    assert!(doctor.status.success());
    let stdout = String::from_utf8_lossy(&doctor.stdout);
    assert!(stdout.contains("Gaussian GenECP SDD/ECP groups contain only period >= 4 elements"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_doctor_project_rejects_genecp_sdd_for_light_elements() {
    let dir = temp_dir("cli-doctor-project-genecp-bad-light");
    fs::create_dir_all(dir.join("templates")).unwrap();
    fs::write(dir.join("input.xyz"), "1\n0 1\nC 0 0 0\n").unwrap();
    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"genecp-bad-light\"\n\n[stage.gaussian]\ncommand = \"workflow\"\nconfig = \"gaussian.toml\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("templates/genecp.gjf"),
        "%nproc 8\n%mem 16GB\n#p opt freq pbe1pbe genecp em=gd3bj\n\nbad\n\n{charge} {multiplicity}\n{coordinates}\n\n{extra_sections}\n",
    )
    .unwrap();
    fs::write(
        dir.join("gaussian.toml"),
        "[workflow]\nsource = \"run\"\nisomers_output = \"isomers.xyz\"\noutput = \"cluster.xyz\"\n\n[resources.gaussian]\ncores_per_job = 8\nmemory_per_job = \"16GB\"\n\n[run]\ninput = \"input.xyz\"\nbackend = \"gaussian\"\nworkdir = \".sayukiclus/g16\"\n\n[gaussian]\ntemplate = \"templates/genecp.gjf\"\nextra_sections = \"C Br 0\\nSDD\\n****\\n\"\n\n[isostat]\nenergy_key = \"E\"\n",
    )
    .unwrap();

    let doctor = Command::new(bin())
        .current_dir(&dir)
        .args(["doctor", "--project", "--strict"])
        .output()
        .unwrap();
    assert!(!doctor.status.success());
    let stdout = String::from_utf8_lossy(&doctor.stdout);
    assert!(stdout.contains("Gaussian GenECP SDD/ECP group includes 1-3 period element(s): C"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_doctor_project_fails_on_missing_stage_config() {
    let dir = temp_dir("cli-doctor-project-missing-config");
    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"broken\"\n\n[stage.missing]\ncommand = \"workflow\"\nconfig = \"missing.toml\"\n",
    )
    .unwrap();

    let doctor = Command::new(bin())
        .current_dir(&dir)
        .args(["doctor", "--project", "--strict"])
        .output()
        .unwrap();
    assert!(!doctor.status.success());
    let stdout = String::from_utf8_lossy(&doctor.stdout);
    assert!(stdout.contains("FAIL"));
    assert!(stdout.contains("stage:missing"));
    assert!(stdout.contains("config not found"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_doctor_checks_ase_backend_script() {
    let dir = temp_dir("cli-doctor-ase-run");
    let traj = dir.join("traj.xyz");
    let script = dir.join("ase_runner.sh");
    let config = dir.join("ase.toml");
    fs::write(&traj, "1\n0 1\nH 0 0 0\n").unwrap();
    fs::write(
        &script,
        "cp \"${SAYUKICLUS_INPUT:-input.xyz}\" \"${SAYUKICLUS_OUTPUT:-ase.xyz}\"\necho ASE_ENERGY=-1.0\n",
    )
    .unwrap();
    fs::write(
        &config,
        format!(
            "[workflow]\nsource = \"run\"\n\n[run]\ninput = \"{}\"\nbackend = \"ase\"\nworkdir = \".sayukiclus/ase\"\n\n[ase]\npython = \"sh\"\nscript = \"{}\"\nresult = \"ase.xyz\"\n",
            traj.display(),
            script.display()
        ),
    )
    .unwrap();

    let output = Command::new(bin())
        .args(["doctor", "--config", config.to_str().unwrap(), "--ase"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("ase-script"));
    assert!(stdout.contains("active-probes"));
    assert!(!stdout.contains("ase-import"));
    assert!(stdout.contains("plan"));
    assert!(!stdout.contains("no ASE script configured"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_doctor_checks_ase_md_sample_workflow() {
    let dir = temp_dir("cli-doctor-ase-sample");
    let input = dir.join("input.xyz");
    let script = dir.join("ase_sampler.sh");
    let config = dir.join("ase-sample.toml");
    fs::write(&input, "1\n0 1\nH 0 0 0\n").unwrap();
    fs::write(
        &script,
        "printf '1\\nE=-1.0\\nH 0 0 0\\n' > \"${SAYUKICLUS_OUTPUT:-ase_sampled.xyz}\"\n",
    )
    .unwrap();
    fs::write(
        &config,
        format!(
            "[workflow]\nsource = \"sample\"\n\n[sample]\ninput = \"{}\"\noutput = \"sampled.xyz\"\nengine = \"ase-md\"\nworkdir = \".sayukiclus/ase-sample\"\n\n[ase]\npython = \"sh\"\nscript = \"{}\"\nsample_output = \"ase_sampled.xyz\"\n",
            input.display(),
            script.display()
        ),
    )
    .unwrap();

    let output = Command::new(bin())
        .args(["doctor", "--config", config.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("sample-input"));
    assert!(stdout.contains("active-probes"));
    assert!(!stdout.contains("ase-import"));
    assert!(stdout.contains("ase-sample-script"));
    assert!(stdout.contains("sample-plan"));
    assert!(!stdout.contains("generic backend needs --command"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_doctor_checks_maple_backend_plan() {
    let dir = temp_dir("cli-doctor-maple-run");
    let traj = dir.join("traj.xyz");
    let config = dir.join("maple.toml");
    fs::write(&traj, "1\n0 1\nH 0 0 0\n").unwrap();
    fs::write(
        &config,
        format!(
            "[workflow]\nsource = \"run\"\n\n[run]\ninput = \"{}\"\nbackend = \"maple\"\nworkdir = \".sayukiclus/maple\"\n\n[maple]\nbin = \"sh -c 'echo maple fake' sh\"\nmodel = \"ani2x\"\ntask = \"opt\"\ndevice = \"cpu\"\nopt_method = \"lbfgs\"\nopt_level = \"medium\"\nopt_max_iter = 5\n",
            traj.display()
        ),
    )
    .unwrap();

    let output = Command::new(bin())
        .args(["doctor", "--config", config.to_str().unwrap(), "--maple"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("custom command"));
    assert!(stdout.contains("plan"));
    assert!(stdout.contains("1 frame job"));
    let _ = fs::remove_dir_all(dir);
}

#[cfg(unix)]
#[test]
fn cli_doctor_checks_rdkit_import_with_custom_python() {
    let dir = temp_dir("cli-doctor-rdkit");
    let fake_python = dir.join("python-rdkit-ok");
    fs::write(
        &fake_python,
        "#!/bin/sh\nif [ \"$1\" = \"-I\" ] && [ \"$2\" = \"-c\" ]; then\n  echo 2024.09.1\n  exit 0\nfi\nif [ \"$1\" = \"-I\" ] && [ \"$2\" = \"--version\" ]; then\n  echo Python fake\n  exit 0\nfi\nexit 1\n",
    )
    .unwrap();
    let mut permissions = fs::metadata(&fake_python).unwrap().permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&fake_python, permissions).unwrap();

    let output = Command::new(bin())
        .args([
            "doctor",
            "--no-plan",
            "--rdkit",
            "--rdkit-python",
            fake_python.to_str().unwrap(),
            "--probe-executables",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("rdkit-import"));
    assert!(stdout.contains("RDKit import ok, version 2024.09.1"));

    let _ = fs::remove_dir_all(dir);
}

#[cfg(unix)]
#[test]
fn cli_doctor_strict_fails_when_rdkit_import_fails() {
    let dir = temp_dir("cli-doctor-rdkit-missing");
    let fake_python = dir.join("python-rdkit-missing");
    fs::write(
        &fake_python,
        "#!/bin/sh\nif [ \"$1\" = \"-I\" ] && [ \"$2\" = \"-c\" ]; then\n  echo 'No module named rdkit' >&2\n  exit 1\nfi\nif [ \"$1\" = \"-I\" ] && [ \"$2\" = \"--version\" ]; then\n  echo Python fake\n  exit 0\nfi\nexit 1\n",
    )
    .unwrap();
    let mut permissions = fs::metadata(&fake_python).unwrap().permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&fake_python, permissions).unwrap();

    let output = Command::new(bin())
        .args([
            "doctor",
            "--no-plan",
            "--rdkit",
            "--rdkit-python",
            fake_python.to_str().unwrap(),
            "--strict",
            "--probe-executables",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("FAIL"));
    assert!(stdout.contains("rdkit-import"));
    assert!(stdout.contains("No module named rdkit"));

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

#[cfg(unix)]
#[test]
fn cli_check_only_executes_configured_backend_after_explicit_opt_in() {
    let dir = temp_dir("cli-check-static-backend");
    let input = dir.join("input.xyz");
    let backend = dir.join("xtb-from-task");
    let marker = dir.join("backend-executed");
    fs::write(&input, "1\n0 1\nH 0 0 0\n").unwrap();
    fs::write(
        &backend,
        format!(
            "#!/bin/sh\nprintf executed > '{}'\necho xtb-test\n",
            marker.display()
        ),
    )
    .unwrap();
    let mut permissions = fs::metadata(&backend).unwrap().permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&backend, permissions).unwrap();
    fs::write(
        dir.join("sayuki.toml"),
        format!(
            "[run]\ninput = \"{}\"\nbackend = \"xtb\"\n\n[xtb]\nbin = \"{}\"\n",
            input.display(),
            backend.display()
        ),
    )
    .unwrap();

    let check = Command::new(bin())
        .current_dir(&dir)
        .args(["check", "--config", "sayuki.toml"])
        .output()
        .unwrap();
    assert!(check.status.success());
    assert!(!marker.exists());
    let stdout = String::from_utf8_lossy(&check.stdout);
    assert!(stdout.contains("active-probes"));
    assert!(stdout.contains("disabled"));

    let active = Command::new(bin())
        .current_dir(&dir)
        .args(["check", "--probe-executables"])
        .output()
        .unwrap();
    assert!(active.status.success());
    assert!(marker.exists());
    let stdout = String::from_utf8_lossy(&active.stdout);
    assert!(stdout.contains("enabled explicitly"));
    assert!(stdout.contains("xtb-test"));
    let _ = fs::remove_dir_all(dir);
}

#[cfg(unix)]
#[test]
fn cli_python_import_probe_ignores_project_local_ase_module() {
    if !Command::new("python3")
        .arg("--version")
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false)
    {
        return;
    }

    let dir = temp_dir("cli-doctor-isolated-python");
    let marker = dir.join("local-ase-imported");
    fs::write(
        dir.join("ase.py"),
        "import os\nwith open(os.environ['SAYUKICLUS_TEST_ASE_MARKER'], 'w') as stream:\n    stream.write('imported')\n__version__ = 'project-shadow'\n",
    )
    .unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .env("SAYUKICLUS_TEST_ASE_MARKER", &marker)
        .args([
            "doctor",
            "--no-plan",
            "--ase",
            "--ase-python",
            "python3",
            "--probe-executables",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(!marker.exists());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("ase-import"));
    assert!(!stdout.contains("project-shadow"));
    let _ = fs::remove_dir_all(dir);
}

#[cfg(unix)]
#[test]
fn cli_doctor_verifies_gxtb_capability_separately_from_version() {
    let dir = temp_dir("cli-doctor-gxtb");
    let traj = dir.join("traj.xyz");
    let supported = dir.join("xtb-gxtb");
    let unsupported = dir.join("xtb-plain");
    fs::write(&traj, "1\n0 1\nH 0 0 0\n").unwrap();
    fs::write(
        &supported,
        "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo 'xtb 6.7.1'; exit 0; fi\nif [ \"$1\" = \"--help\" ]; then echo '  --gxtb'; exit 0; fi\nexit 1\n",
    )
    .unwrap();
    fs::write(
        &unsupported,
        "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo 'xtb 6.7.1'; exit 0; fi\nif [ \"$1\" = \"--help\" ]; then echo '  --gfn'; exit 0; fi\nexit 1\n",
    )
    .unwrap();
    for path in [&supported, &unsupported] {
        let mut permissions = fs::metadata(path).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(path, permissions).unwrap();
    }

    let config = dir.join("sayuki.toml");
    fs::write(
        &config,
        format!(
            "[run]\ninput = \"{}\"\nbackend = \"xtb\"\n\n[xtb]\nbin = \"{}\"\nmethod = \"gxtb\"\n",
            traj.display(),
            supported.display()
        ),
    )
    .unwrap();
    let ok = Command::new(bin())
        .args([
            "doctor",
            "--config",
            config.to_str().unwrap(),
            "--strict",
            "--probe-executables",
        ])
        .output()
        .unwrap();
    assert!(ok.status.success());
    let stdout = String::from_utf8_lossy(&ok.stdout);
    assert!(stdout.contains("g-xTB"));
    assert!(stdout.contains("advertises --gxtb"));

    fs::write(
        &config,
        format!(
            "[run]\ninput = \"{}\"\nbackend = \"xtb\"\n\n[xtb]\nbin = \"{}\"\nmethod = \"gxtb\"\n",
            traj.display(),
            unsupported.display()
        ),
    )
    .unwrap();
    let bad = Command::new(bin())
        .args([
            "doctor",
            "--config",
            config.to_str().unwrap(),
            "--strict",
            "--probe-executables",
        ])
        .output()
        .unwrap();
    assert!(!bad.status.success());
    let stdout = String::from_utf8_lossy(&bad.stdout);
    assert!(stdout.contains("does not advertise --gxtb"));
    let _ = fs::remove_dir_all(dir);
}
