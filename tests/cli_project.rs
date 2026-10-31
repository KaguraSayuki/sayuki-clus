mod common;

use common::{bin, temp_dir};
use std::fs;
use std::process::Command;

const WATER_XYZ: &str = "3\nwater\nO 0.0 0.0 0.0\nH 0.0 0.0 0.9\nH 0.8 0.0 -0.3\n";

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
    // PBE1PBE is Gaussian's name for PBE0. Gaussian reads a bare `PBE0` as the PBE0-DH
    // double hybrid, and then stops because D3BJ has no parameters for that.
    let route = fs::read_to_string(project.join("templates/gaussian-pbe0-631gdp-dcm.gjf")).unwrap();
    assert!(route.contains("#P PBE1PBE/6-31G(d,p) "), "{route}");
    assert!(project
        .join("templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp")
        .exists());
    assert!(project.join("templates/xtb-preopt.xcontrol").exists());
    fs::write(project.join("input.xyz"), WATER_XYZ).unwrap();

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
    assert!(stdout.contains("sayukiclus plan 00-crest-xtb.toml"));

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
    fs::write(project.join("input.xyz"), WATER_XYZ).unwrap();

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
