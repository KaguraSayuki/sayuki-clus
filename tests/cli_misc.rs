mod common;

use common::{bin, temp_dir};
use sayuki_clus::xyz::read_xyz;
use std::fs;
use std::process::Command;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

#[test]
fn cli_prints_version() {
    let output = Command::new(bin()).arg("--version").output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.starts_with("sayukiclus "));
}

#[test]
fn cli_init_writes_xtb_template_and_refuses_overwrite() {
    let dir = temp_dir("cli-init-xtb");
    fs::write(dir.join("traj.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["init", "--template", "xtb"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let config = dir.join("sayuki.toml");
    let text = fs::read_to_string(&config).unwrap();
    assert!(text.contains("backend = \"xtb\""));
    assert!(text.contains("[scheduler]"));

    let dry_run = Command::new(bin())
        .current_dir(&dir)
        .args(["workflow", "--config", "sayuki.toml", "--dry-run"])
        .output()
        .unwrap();
    assert!(dry_run.status.success());
    let stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(stdout.contains("Dry run: 1 frame job"));

    let second = Command::new(bin())
        .current_dir(&dir)
        .args(["init", "--template", "xtb"])
        .output()
        .unwrap();
    assert!(!second.status.success());
    let stderr = String::from_utf8_lossy(&second.stderr);
    assert!(stderr.contains("already exists"));

    let forced = Command::new(bin())
        .current_dir(&dir)
        .args(["init", "--template", "xtb", "--force"])
        .output()
        .unwrap();
    assert!(forced.status.success());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_init_writes_crest_template_from_positional_name() {
    let dir = temp_dir("cli-init-crest");
    fs::write(dir.join("input.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["init", "crest", "-o", "crest.toml"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = fs::read_to_string(dir.join("crest.toml")).unwrap();
    assert!(text.contains("source = \"sample\""));
    assert!(text.contains("engine = \"crest\""));

    let dry_run = Command::new(bin())
        .current_dir(&dir)
        .args(["workflow", "--config", "crest.toml", "--dry-run"])
        .output()
        .unwrap();
    assert!(dry_run.status.success());
    let stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(stdout.contains("Workflow source: sample"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_init_prints_ase_template_without_writing() {
    let dir = temp_dir("cli-init-print");
    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["init", "--template", "ase", "--print"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("backend = \"ase\""));
    assert!(!dir.join("sayuki.toml").exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_project_init_writes_lab_gaussian_orca_project() {
    let dir = temp_dir("cli-project-init");
    let project = dir.join("dopamine-job");

    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["project", "init", "lab-gaussian-orca", "-o", "dopamine-job"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Wrote lab-gaussian-orca project"));

    let project_text = fs::read_to_string(project.join("sayuki.project.toml")).unwrap();
    assert!(project_text.contains("[stage.crest]"));
    assert!(project_text.contains("01-gaussian-optfreq.toml"));
    assert!(project_text.contains("thermo combine"));
    assert!(project.join("00-crest-100c.toml").exists());
    assert!(project.join("templates/crest-imtd-gc-100c.toml").exists());
    assert!(project
        .join("templates/gaussian-pbe0-631gdp-dcm.gjf")
        .exists());
    assert!(project
        .join("templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp")
        .exists());
    assert!(project.join("templates/xtb-preopt.xcontrol").exists());

    let dry_run = Command::new(bin())
        .current_dir(&project)
        .args(["workflow", "--config", "00-crest-100c.toml", "--dry-run"])
        .output()
        .unwrap();
    assert!(dry_run.status.success());
    let dry_stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(dry_stdout.contains("CREST_INPUT templates/crest-imtd-gc-100c.toml"));

    let second = Command::new(bin())
        .current_dir(&dir)
        .args(["project", "init", "lab-gaussian-orca", "-o", "dopamine-job"])
        .output()
        .unwrap();
    assert!(!second.status.success());
    let stderr = String::from_utf8_lossy(&second.stderr);
    assert!(stderr.contains("already exists"));

    let forced = Command::new(bin())
        .current_dir(&dir)
        .args([
            "project",
            "init",
            "lab-gaussian-orca",
            "-o",
            "dopamine-job",
            "--force",
        ])
        .output()
        .unwrap();
    assert!(forced.status.success());

    let printed = Command::new(bin())
        .current_dir(&dir)
        .args(["project", "init", "--print"])
        .output()
        .unwrap();
    assert!(printed.status.success());
    let printed_stdout = String::from_utf8_lossy(&printed.stdout);
    assert!(printed_stdout.contains("[project]"));
    assert!(!dir.join("sayuki-lab-gaussian-orca").exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_project_init_writes_lab_quick_project() {
    let dir = temp_dir("cli-project-init-quick");
    let project = dir.join("quick-job");

    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["project", "init", "lab-quick", "-o", "quick-job"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Wrote lab-quick project"));
    assert!(stdout.contains("00-crest-xtb.toml --dry-run"));

    let project_text = fs::read_to_string(project.join("sayuki.project.toml")).unwrap();
    assert!(project_text.contains("[stage.crest-xtb]"));
    assert!(!project_text.contains("[stage.gaussian"));
    assert!(!project_text.contains("[stage.orca"));
    assert!(project.join("00-crest-xtb.toml").exists());
    assert!(project.join("templates/crest-imtd-gc-100c.toml").exists());
    assert!(project.join("templates/xtb-preopt.xcontrol").exists());
    assert!(!project
        .join("templates/gaussian-pbe0-631gdp-dcm.gjf")
        .exists());
    assert!(!project
        .join("templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp")
        .exists());

    let dry_run = Command::new(bin())
        .current_dir(&project)
        .args(["workflow", "--config", "00-crest-xtb.toml", "--dry-run"])
        .output()
        .unwrap();
    assert!(dry_run.status.success());
    let dry_stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(dry_stdout.contains("CREST_INPUT templates/crest-imtd-gc-100c.toml"));

    let printed = Command::new(bin())
        .current_dir(&dir)
        .args(["project", "init", "quick", "--print"])
        .output()
        .unwrap();
    assert!(printed.status.success());
    let printed_stdout = String::from_utf8_lossy(&printed.stdout);
    assert!(printed_stdout.contains("template = \"lab-quick\""));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_stage_lists_dry_runs_and_runs_project_stages() {
    let dir = temp_dir("cli-stage-project");
    let project = dir.join("dopamine-job");
    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["project", "init", "lab-gaussian-orca", "-o", "dopamine-job"])
        .output()
        .unwrap();
    assert!(output.status.success());

    let list = Command::new(bin())
        .current_dir(&project)
        .args(["stage", "list"])
        .output()
        .unwrap();
    assert!(list.status.success());
    let list_stdout = String::from_utf8_lossy(&list.stdout);
    assert!(list_stdout.contains("crest 00-crest-100c.toml workflow"));
    assert!(list_stdout.contains("gaussian-optfreq 01-gaussian-optfreq.toml workflow slurm"));
    assert!(list_stdout.contains("final-isostat 05-final-isostat.toml isostat"));

    let dry_run = Command::new(bin())
        .current_dir(&dir)
        .args([
            "stage",
            "dry-run",
            "crest",
            "--project",
            "dopamine-job/sayuki.project.toml",
        ])
        .output()
        .unwrap();
    assert!(dry_run.status.success());
    let dry_stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(dry_stdout.contains("Stage crest: workflow --config 00-crest-100c.toml"));
    assert!(dry_stdout.contains("CREST_INPUT templates/crest-imtd-gc-100c.toml"));

    let final_dry_run = Command::new(bin())
        .current_dir(&project)
        .args(["stage", "dry-run", "final"])
        .output()
        .unwrap();
    assert!(final_dry_run.status.success());
    let final_dry_stdout = String::from_utf8_lossy(&final_dry_run.stdout);
    assert!(final_dry_stdout
        .contains("Stage chain final: gaussian-thermo -> combine-free-energy -> final-isostat"));
    assert!(final_dry_stdout
        .contains("Stage gaussian-thermo: workflow --config 03-gaussian-thermo.toml"));
    assert!(final_dry_stdout.contains(
        "Stage combine-free-energy: thermo combine --config 04-combine-free-energy.toml"
    ));
    assert!(
        final_dry_stdout.contains("Stage final-isostat: isostat --config 05-final-isostat.toml")
    );

    fs::create_dir_all(project.join("outputs")).unwrap();
    fs::write(
        project.join("outputs/isomers.final-free-energy.xyz"),
        "1\nG=-100.0 thermo_source=sp-thermo-combine\nH 0 0 0\n",
    )
    .unwrap();
    let run = Command::new(bin())
        .current_dir(&project)
        .args(["stage", "run", "final-isostat"])
        .output()
        .unwrap();
    assert!(run.status.success());
    let run_stdout = String::from_utf8_lossy(&run.stdout);
    assert!(run_stdout.contains("Stage final-isostat: isostat --config 05-final-isostat.toml"));
    assert!(project
        .join("outputs/cluster.final-free-energy.xyz")
        .exists());
    assert!(project
        .join("outputs/isostat.final-free-energy.txt")
        .exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_stage_runs_generate_stage_and_doctor_links_output() {
    let dir = temp_dir("cli-stage-generate");
    fs::write(
        dir.join("input.xyz"),
        "4\n0 1\nC 0.0 0.0 0.0\nC 1.5 0.0 0.0\nC 3.0 0.0 0.0\nC 4.2 1.0 0.0\n",
    )
    .unwrap();
    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"generate-smoke\"\n\n[stage.gentor]\norder = 10\ncommand = \"generate gentor\"\nconfig = \"00-gentor.toml\"\nsummary = \"make torsion seeds\"\n\n[stage.cleanup]\norder = 20\ncommand = \"workflow\"\nconfig = \"01-isostat.toml\"\nsummary = \"cluster generated seeds\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("00-gentor.toml"),
        "[gentor]\ninput = \"input.xyz\"\noutput = \"traj.xyz\"\ntorsions = [\"1-2-3-4\"]\ncount = 2\nseed = 3\nangle_step = 90\ncollision_min_distance = 0.0\nreport = \"gentor-report.txt\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("01-isostat.toml"),
        "[workflow]\nsource = \"isostat\"\noutput = \"cluster.xyz\"\nreport = \"isostat-report.txt\"\n\n[isostat]\ninput = \"traj.xyz\"\ngeom_thresh = 0.01\nenergy_thresh = 1000.0\n",
    )
    .unwrap();

    let doctor = Command::new(bin())
        .current_dir(&dir)
        .args(["doctor", "--project", "--strict"])
        .output()
        .unwrap();
    assert!(doctor.status.success());
    let doctor_stdout = String::from_utf8_lossy(&doctor.stdout);
    assert!(doctor_stdout.contains("stage:gentor"));
    assert!(doctor_stdout.contains("generator_output will write"));
    assert!(doctor_stdout.contains("isostat input linked from earlier stage"));

    let dry_run = Command::new(bin())
        .current_dir(&dir)
        .args(["stage", "dry-run", "gentor"])
        .output()
        .unwrap();
    assert!(dry_run.status.success());
    let dry_stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(dry_stdout.contains("Stage gentor: generate gentor --config 00-gentor.toml"));
    assert!(dry_stdout.contains("Dry run only; gentor output would write traj.xyz"));
    assert!(!dir.join("traj.xyz").exists());

    let run = Command::new(bin())
        .current_dir(&dir)
        .args(["stage", "run", "gentor"])
        .output()
        .unwrap();
    assert!(run.status.success());
    assert_eq!(read_xyz(dir.join("traj.xyz"), None).unwrap().len(), 2);
    assert!(dir.join("gentor-report.txt").exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_stage_reports_and_retries_failed_run_frames() {
    let dir = temp_dir("cli-stage-retry-failed");
    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"retry-smoke\"\n\n[stage.fake]\norder = 10\ncommand = \"workflow\"\nconfig = \"fake.toml\"\nsummary = \"fake retry stage\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("fake.toml"),
        "[workflow]\nsource = \"run\"\nisomers_output = \"isomers.xyz\"\noutput = \"cluster.xyz\"\n\n[run]\ninput = \"traj.xyz\"\noutput = \"isomers.xyz\"\ncommand = \"if grep -q FAIL input.xyz; then exit 2; fi; cp input.xyz result.xyz; echo E=-{index}.0\"\nresult_xyz = \"result.xyz\"\nenergy_regex = \"E=([-+0-9.]+)\"\nworkdir = \".sayukiclus/fake\"\n\n[isostat]\nenergy_key = \"E\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("traj.xyz"),
        "1\nframe1\nH 0 0 0\n1\nFAIL frame2\nH 0 0 1\n",
    )
    .unwrap();

    let failed_run = Command::new(bin())
        .current_dir(&dir)
        .args(["stage", "run", "fake"])
        .output()
        .unwrap();
    assert!(!failed_run.status.success());

    let failed = Command::new(bin())
        .current_dir(&dir)
        .args(["stage", "failed", "fake"])
        .output()
        .unwrap();
    assert!(failed.status.success());
    let failed_stdout = String::from_utf8_lossy(&failed.stdout);
    assert!(failed_stdout.contains("Total: 2  ok: 1  failed: 1"));
    assert!(failed_stdout.contains("    2 failed"));
    assert!(failed_stdout.contains("stage retry fake --failed"));

    fs::write(
        dir.join("isomers.xyz"),
        "1\nframe1 E=-1.0 source_frame=1\nH 0 0 0\n",
    )
    .unwrap();
    fs::write(
        dir.join("traj.xyz"),
        "1\nframe1\nH 0 0 0\n1\nframe2\nH 0 0 1\n",
    )
    .unwrap();

    let retry = Command::new(bin())
        .current_dir(&dir)
        .args(["stage", "retry", "fake", "--failed"])
        .output()
        .unwrap();
    assert!(retry.status.success());
    let retry_stdout = String::from_utf8_lossy(&retry.stdout);
    assert!(retry_stdout.contains("Retrying failed frame(s): 2"));
    let frames = read_xyz(dir.join("isomers.xyz"), None).unwrap();
    assert_eq!(frames.len(), 2);
    assert!(frames[1].comment.contains("frame2"));
    assert!(dir.join("cluster.xyz").exists());

    let no_failed = Command::new(bin())
        .current_dir(&dir)
        .args(["stage", "failed", "fake"])
        .output()
        .unwrap();
    assert!(no_failed.status.success());
    let no_failed_stdout = String::from_utf8_lossy(&no_failed.stdout);
    assert!(no_failed_stdout.contains("No failed frame jobs."));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_stage_submits_and_collects_fake_slurm_stage() {
    let dir = temp_dir("cli-stage-submit-collect-slurm");
    let fake_bin_dir = dir.join("bin");
    fs::create_dir_all(&fake_bin_dir).unwrap();
    let fake_sbatch = fake_bin_dir.join("sbatch");
    fs::write(&fake_sbatch, "#!/bin/sh\necho Submitted batch job 4242\n").unwrap();
    let mut perms = fs::metadata(&fake_sbatch).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&fake_sbatch, perms).unwrap();
    let path = format!(
        "{}:{}",
        fake_bin_dir.display(),
        std::env::var("PATH").unwrap_or_default()
    );

    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"slurm-smoke\"\n\n[stage.fake-slurm]\norder = 10\ncommand = \"workflow\"\nconfig = \"fake-slurm.toml\"\nsummary = \"fake slurm stage\"\nscheduler = \"slurm\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("fake-slurm.toml"),
        format!(
            "[workflow]\nsource = \"run\"\nisomers_output = \"isomers.xyz\"\noutput = \"cluster.xyz\"\n\n[run]\ninput = \"traj.xyz\"\noutput = \"isomers.xyz\"\ncommand = \"cp input.xyz result.xyz; echo E=-{{index}}.0\"\nresult_xyz = \"result.xyz\"\nenergy_regex = \"E=([-+0-9.]+)\"\nworkdir = \".sayukiclus/fake-slurm\"\n\n[scheduler]\nkind = \"slurm\"\narray_throttle = 2\ncpus_per_task = 1\nbin = \"{}\"\n\n[isostat]\nenergy_key = \"E\"\n",
            bin()
        ),
    )
    .unwrap();
    fs::write(
        dir.join("traj.xyz"),
        "1\nframe1\nH 0 0 0\n1\nframe2\nH 0 0 1\n",
    )
    .unwrap();

    let submit = Command::new(bin())
        .current_dir(&dir)
        .env("PATH", &path)
        .args(["stage", "submit", "fake-slurm"])
        .output()
        .unwrap();
    assert!(submit.status.success());
    let submit_stdout = String::from_utf8_lossy(&submit.stdout);
    assert!(submit_stdout.contains("Stage fake-slurm: workflow --config fake-slurm.toml"));
    assert!(submit_stdout.contains("Submitted batch job 4242"));
    let workdir = dir.join(".sayukiclus/fake-slurm");
    assert!(workdir.join("submit.slurm").exists());
    assert!(workdir.join("frame_000001/worker.json").exists());

    for index in 1..=2 {
        let frame_dir = workdir.join(format!("frame_{:06}", index));
        let worker = Command::new(bin())
            .args(["run-worker", "--frame-dir", frame_dir.to_str().unwrap()])
            .status()
            .unwrap();
        assert!(worker.success());
    }

    let collect = Command::new(bin())
        .current_dir(&dir)
        .args(["stage", "collect", "fake-slurm"])
        .output()
        .unwrap();
    assert!(collect.status.success());
    let collect_stdout = String::from_utf8_lossy(&collect.stdout);
    assert!(collect_stdout.contains("Stage fake-slurm: workflow --config fake-slurm.toml"));
    assert!(dir.join("cluster.xyz").exists());
    let frames = read_xyz(dir.join("isomers.xyz"), None).unwrap();
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[0].energy_hartree, Some(-1.0));
    let _ = fs::remove_dir_all(dir);
}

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
fn cli_recipe_lists_available_recipes() {
    let output = Command::new(bin())
        .args(["recipe", "list"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("xtb-preopt"));
    assert!(stdout.contains("xtb-preopt.toml"));
    assert!(stdout.contains("crest-sample"));
    assert!(stdout.contains("crest-sample.toml"));
    assert!(stdout.contains("orca-opt"));
    assert!(stdout.contains("orca-opt.toml"));
    assert!(stdout.contains("orca-sp"));
    assert!(stdout.contains("orca-sp.toml"));
    assert!(stdout.contains("orca-freq"));
    assert!(stdout.contains("orca-freq.toml"));
    assert!(stdout.contains("gaussian-optfreq"));
    assert!(stdout.contains("gaussian-optfreq.toml"));
    assert!(stdout.contains("orca-final-sp"));
    assert!(stdout.contains("orca-final-sp.toml"));
    assert!(stdout.contains("final-free-energy"));
    assert!(stdout.contains("final-free-energy.toml"));
    assert!(stdout.contains("standard-free-energy"));
    assert!(stdout.contains("standard-free-energy.toml"));
}

#[test]
fn cli_recipe_write_xtb_preopt_and_refuses_overwrite() {
    let dir = temp_dir("cli-recipe-write");
    fs::write(dir.join("traj.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["recipe", "write", "xtb-preopt"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let config = dir.join("xtb-preopt.toml");
    let text = fs::read_to_string(&config).unwrap();
    assert!(text.contains("outputs/cluster.xtb.xyz"));
    assert!(text.contains("workdir = \".sayukiclus/xtb-preopt\""));

    let dry_run = Command::new(bin())
        .current_dir(&dir)
        .args(["workflow", "--config", "xtb-preopt.toml", "--dry-run"])
        .output()
        .unwrap();
    assert!(dry_run.status.success());
    let stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(stdout.contains("outputs/isomers.xtb.xyz"));

    let second = Command::new(bin())
        .current_dir(&dir)
        .args(["recipe", "write", "xtb-preopt"])
        .output()
        .unwrap();
    assert!(!second.status.success());
    let stderr = String::from_utf8_lossy(&second.stderr);
    assert!(stderr.contains("already exists"));

    let forced = Command::new(bin())
        .current_dir(&dir)
        .args(["recipe", "write", "xtb-preopt", "--force"])
        .output()
        .unwrap();
    assert!(forced.status.success());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_recipe_write_crest_sample_dry_runs_workflow() {
    let dir = temp_dir("cli-recipe-crest-sample");
    fs::write(dir.join("input.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["recipe", "write", "crest-sample"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let config = dir.join("crest-sample.toml");
    let text = fs::read_to_string(&config).unwrap();
    assert!(text.contains("source = \"sample\""));
    assert!(text.contains("outputs/sampled.crest.xyz"));
    assert!(text.contains("workdir = \".sayukiclus/crest-sample\""));

    let dry_run = Command::new(bin())
        .current_dir(&dir)
        .args(["workflow", "--config", "crest-sample.toml", "--dry-run"])
        .output()
        .unwrap();
    assert!(dry_run.status.success());
    let stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(stdout.contains("Dry run: CREST sampling"));
    assert!(stdout.contains("Workflow source: sample"));
    assert!(stdout.contains("outputs/cluster.crest.xyz"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_recipe_write_orca_opt_dry_runs_workflow() {
    let dir = temp_dir("cli-recipe-orca-opt");
    let outputs = dir.join("outputs");
    fs::create_dir_all(&outputs).unwrap();
    fs::write(outputs.join("cluster.xtb.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["recipe", "write", "orca-opt"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let config = dir.join("orca-opt.toml");
    let text = fs::read_to_string(&config).unwrap();
    assert!(text.contains("backend = \"orca\""));
    assert!(text.contains("input = \"outputs/cluster.xtb.xyz\""));
    assert!(text.contains("outputs/cluster.orca.xyz"));

    let dry_run = Command::new(bin())
        .current_dir(&dir)
        .args(["workflow", "--config", "orca-opt.toml", "--dry-run"])
        .output()
        .unwrap();
    assert!(dry_run.status.success());
    let stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(stdout.contains("Dry run: 1 frame job"));
    assert!(stdout.contains("orca orca.inp"));
    assert!(stdout.contains("outputs/isomers.orca.xyz"));
    assert!(stdout.contains("outputs/cluster.orca.xyz"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_recipe_write_orca_sp_dry_runs_workflow() {
    let dir = temp_dir("cli-recipe-orca-sp");
    let outputs = dir.join("outputs");
    fs::create_dir_all(&outputs).unwrap();
    fs::write(outputs.join("cluster.orca.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["recipe", "write", "orca-sp"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let config = dir.join("orca-sp.toml");
    let text = fs::read_to_string(&config).unwrap();
    assert!(text.contains("input = \"outputs/cluster.orca.xyz\""));
    assert!(text.contains("input = \"orca-sp.inp\""));
    assert!(text.contains("outputs/cluster.orca-sp.xyz"));

    let dry_run = Command::new(bin())
        .current_dir(&dir)
        .args(["workflow", "--config", "orca-sp.toml", "--dry-run"])
        .output()
        .unwrap();
    assert!(dry_run.status.success());
    let stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(stdout.contains("Dry run: 1 frame job"));
    assert!(stdout.contains("orca orca-sp.inp"));
    assert!(stdout.contains("outputs/isomers.orca-sp.xyz"));
    assert!(stdout.contains("outputs/cluster.orca-sp.xyz"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_recipe_write_orca_freq_dry_runs_workflow() {
    let dir = temp_dir("cli-recipe-orca-freq");
    let outputs = dir.join("outputs");
    fs::create_dir_all(&outputs).unwrap();
    fs::write(outputs.join("cluster.orca.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["recipe", "write", "orca-freq"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let config = dir.join("orca-freq.toml");
    let text = fs::read_to_string(&config).unwrap();
    assert!(text.contains("input = \"outputs/cluster.orca.xyz\""));
    assert!(text.contains("input = \"orca-freq.inp\""));
    assert!(text.contains("Freq XYZFILE"));
    assert!(text.contains("outputs/cluster.orca-freq.xyz"));

    let dry_run = Command::new(bin())
        .current_dir(&dir)
        .args(["workflow", "--config", "orca-freq.toml", "--dry-run"])
        .output()
        .unwrap();
    assert!(dry_run.status.success());
    let stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(stdout.contains("Dry run: 1 frame job"));
    assert!(stdout.contains("orca orca-freq.inp"));
    assert!(stdout.contains("outputs/isomers.orca-freq.xyz"));
    assert!(stdout.contains("outputs/cluster.orca-freq.xyz"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_recipe_write_gaussian_optfreq_dry_runs_workflow() {
    let dir = temp_dir("cli-recipe-gaussian-optfreq");
    let outputs = dir.join("outputs");
    fs::create_dir_all(&outputs).unwrap();
    fs::write(outputs.join("cluster.xtb.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["recipe", "write", "gaussian-optfreq"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let config = dir.join("gaussian-optfreq.toml");
    let text = fs::read_to_string(&config).unwrap();
    assert!(text.contains("backend = \"gaussian\""));
    assert!(text.contains("input = \"outputs/cluster.xtb.xyz\""));
    assert!(text.contains("input = \"gaussian-optfreq.gjf\""));
    assert!(text.contains("Opt Freq"));
    assert!(text.contains("outputs/cluster.gaussian-optfreq.xyz"));

    let dry_run = Command::new(bin())
        .current_dir(&dir)
        .args(["workflow", "--config", "gaussian-optfreq.toml", "--dry-run"])
        .output()
        .unwrap();
    assert!(dry_run.status.success());
    let stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(stdout.contains("Dry run: 1 frame job"));
    assert!(stdout.contains("g16 < gaussian-optfreq.gjf"));
    assert!(stdout.contains("outputs/isomers.gaussian-optfreq.xyz"));
    assert!(stdout.contains("outputs/cluster.gaussian-optfreq.xyz"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_recipe_write_orca_final_sp_dry_runs_workflow() {
    let dir = temp_dir("cli-recipe-orca-final-sp");
    let outputs = dir.join("outputs");
    fs::create_dir_all(&outputs).unwrap();
    fs::write(
        outputs.join("cluster.gaussian-optfreq.xyz"),
        "1\n0 1\nH 0 0 0\n",
    )
    .unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["recipe", "write", "orca-final-sp"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let config = dir.join("orca-final-sp.toml");
    let text = fs::read_to_string(&config).unwrap();
    assert!(text.contains("input = \"outputs/cluster.gaussian-optfreq.xyz\""));
    assert!(text.contains("input = \"orca-final-sp.inp\""));
    assert!(text.contains("outputs/cluster.orca-final-sp.xyz"));

    let dry_run = Command::new(bin())
        .current_dir(&dir)
        .args(["workflow", "--config", "orca-final-sp.toml", "--dry-run"])
        .output()
        .unwrap();
    assert!(dry_run.status.success());
    let stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(stdout.contains("Dry run: 1 frame job"));
    assert!(stdout.contains("orca orca-final-sp.inp"));
    assert!(stdout.contains("outputs/isomers.orca-final-sp.xyz"));
    assert!(stdout.contains("outputs/cluster.orca-final-sp.xyz"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_recipe_write_final_free_energy_dry_runs_workflow() {
    let dir = temp_dir("cli-recipe-final-free-energy");
    let outputs = dir.join("outputs");
    let frame_dir = dir.join(".sayukiclus/orca-freq/frame_000001");
    fs::create_dir_all(&outputs).unwrap();
    fs::create_dir_all(&frame_dir).unwrap();
    fs::write(
        outputs.join("isomers.orca-freq.xyz"),
        "3\nE=-76.0\nO 0 0 0\nH 0 0.757 0.586\nH 0 -0.757 0.586\n",
    )
    .unwrap();
    fs::write(
        frame_dir.join("run.log"),
        "FINAL SINGLE POINT ENERGY     -76.100000\nVIBRATIONAL FREQUENCIES\n-----------------------\n   0:        0.00 cm**-1\n   1:     1595.00 cm**-1\n   2:     3657.00 cm**-1\n   3:     3756.00 cm**-1\nNORMAL MODES\n",
    )
    .unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["recipe", "write", "final-free-energy"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let config = dir.join("final-free-energy.toml");
    let text = fs::read_to_string(&config).unwrap();
    assert!(text.contains("source = \"thermo\""));
    assert!(text.contains("[thermo]"));
    assert!(text.contains("input = \"outputs/isomers.orca-freq.xyz\""));
    assert!(text.contains("input = \"outputs/isomers.free-energy.xyz\""));
    assert!(text.contains("energy_key = \"G\""));
    assert!(text.contains("outputs/cluster.free-energy.xyz"));

    let dry_run = Command::new(bin())
        .current_dir(&dir)
        .args([
            "workflow",
            "--config",
            "final-free-energy.toml",
            "--dry-run",
        ])
        .output()
        .unwrap();
    assert!(dry_run.status.success());
    let stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(stdout.contains("Workflow source: thermo"));
    assert!(stdout.contains("thermo would read outputs/isomers.orca-freq.xyz"));
    assert!(stdout.contains("outputs/isomers.free-energy.xyz"));
    assert!(stdout.contains("outputs/cluster.free-energy.xyz"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_recipe_write_standard_free_energy_dry_runs_workflow() {
    let dir = temp_dir("cli-recipe-standard-free-energy");
    let outputs = dir.join("outputs");
    fs::create_dir_all(&outputs).unwrap();
    fs::write(
        outputs.join("isomers.final-free-energy.xyz"),
        "1\nG=-76.0 thermo_source=sp-thermo-combine\nH 0 0 0\n",
    )
    .unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["recipe", "write", "standard-free-energy"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let config = dir.join("standard-free-energy.toml");
    let text = fs::read_to_string(&config).unwrap();
    assert!(text.contains("source = \"isostat\""));
    assert!(text.contains("thermo combine"));
    assert!(text.contains("input = \"outputs/isomers.final-free-energy.xyz\""));
    assert!(text.contains("energy_key = \"G\""));

    let dry_run = Command::new(bin())
        .current_dir(&dir)
        .args([
            "workflow",
            "--config",
            "standard-free-energy.toml",
            "--dry-run",
        ])
        .output()
        .unwrap();
    assert!(dry_run.status.success());
    let stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(stdout.contains("Workflow source: isostat"));
    assert!(stdout.contains("isostat would read outputs/isomers.final-free-energy.xyz"));
    assert!(stdout.contains("outputs/cluster.final-free-energy.xyz"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_recipe_write_supports_output_and_print() {
    let dir = temp_dir("cli-recipe-print");
    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["recipe", "write", "xtb", "-o", "custom.toml"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(dir.join("custom.toml").exists());

    let printed = Command::new(bin())
        .current_dir(&dir)
        .args(["recipe", "write", "crest-sample", "--print"])
        .output()
        .unwrap();
    assert!(printed.status.success());
    let stdout = String::from_utf8_lossy(&printed.stdout);
    assert!(stdout.contains("SayukiClus recipe: crest-sample"));
    assert!(!dir.join("crest-sample.toml").exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_script_write_creates_executable_wrapper_and_refuses_overwrite() {
    let dir = temp_dir("cli-script-write");
    let traj = dir.join("traj.xyz");
    let config = dir.join("sayuki.toml");
    fs::write(&traj, "1\n0 1\nH 0 0 0\n").unwrap();
    fs::write(
        &config,
        "[workflow]\nsource = \"run\"\noutput = \"cluster.xyz\"\nisomers_output = \"isomers.xyz\"\n\n[run]\ninput = \"traj.xyz\"\noutput = \"isomers.xyz\"\ncommand = \"cp input.xyz result.xyz && echo E=-1.0\"\nresult_xyz = \"result.xyz\"\nenergy_regex = \"E=([-+0-9.]+)\"\nworkdir = \".sayukiclus/script\"\n\n[isostat]\nmode = \"fast\"\n",
    )
    .unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["script", "write", "--config", "sayuki.toml"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let script = dir.join("run-sayuki.sh");
    let text = fs::read_to_string(&script).unwrap();
    assert!(text.contains("doctor --config 'sayuki.toml' --strict"));
    assert!(text.contains("workflow --config 'sayuki.toml'"));

    #[cfg(unix)]
    assert_ne!(
        fs::metadata(&script).unwrap().permissions().mode() & 0o111,
        0
    );

    let dry_run = Command::new("sh")
        .current_dir(&dir)
        .args(["run-sayuki.sh", "--dry-run"])
        .env("SAYUKICLUS_BIN", bin())
        .output()
        .unwrap();
    assert!(dry_run.status.success());
    let stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(stdout.contains("Dry run: 1 frame job"));

    let second = Command::new(bin())
        .current_dir(&dir)
        .args(["script", "write", "--config", "sayuki.toml"])
        .output()
        .unwrap();
    assert!(!second.status.success());
    let stderr = String::from_utf8_lossy(&second.stderr);
    assert!(stderr.contains("already exists"));

    let forced = Command::new(bin())
        .current_dir(&dir)
        .args(["script", "write", "--config", "sayuki.toml", "--force"])
        .output()
        .unwrap();
    assert!(forced.status.success());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_script_write_supports_print_and_no_doctor() {
    let dir = temp_dir("cli-script-print");
    let output = Command::new(bin())
        .current_dir(&dir)
        .args([
            "script",
            "write",
            "--config",
            "xtb-preopt.toml",
            "--no-doctor",
            "--print",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("workflow --config 'xtb-preopt.toml'"));
    assert!(!stdout.contains("doctor --config"));
    assert!(!dir.join("run-sayuki.sh").exists());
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
    assert!(stdout.contains("ase-import"));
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
    assert!(stdout.contains("ase-import"));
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
