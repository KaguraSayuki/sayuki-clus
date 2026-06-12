mod common;

use common::{bin, temp_dir};
use std::fs;
use std::process::Command;

#[test]
fn cli_production_new_and_stage_shortcuts_work() {
    let dir = temp_dir("cli-production-new");
    let project = dir.join("dopamine-job");

    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["new", "dopamine-job"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Wrote lab-gaussian-orca project"));
    assert!(stdout.contains("sayukiclus check"));
    assert!(stdout.contains("sayukiclus plan crest"));
    assert!(project.join("sayuki.project.toml").exists());

    fs::write(project.join("input.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();
    let check = Command::new(bin())
        .current_dir(&project)
        .arg("check")
        .output()
        .unwrap();
    assert!(check.status.success());
    let check_stdout = String::from_utf8_lossy(&check.stdout);
    assert!(check_stdout.contains("loaded sayuki.project.toml"));

    let status = Command::new(bin())
        .current_dir(&project)
        .arg("status")
        .output()
        .unwrap();
    assert!(status.status.success());
    let status_stdout = String::from_utf8_lossy(&status.stdout);
    assert!(status_stdout.contains("crest 00-crest-100c.toml workflow"));

    let project_plan = Command::new(bin())
        .current_dir(&project)
        .arg("plan")
        .output()
        .unwrap();
    assert!(project_plan.status.success());
    let project_plan_stdout = String::from_utf8_lossy(&project_plan.stdout);
    assert!(project_plan_stdout.contains("crest 00-crest-100c.toml workflow"));

    let plan = Command::new(bin())
        .current_dir(&project)
        .args(["plan", "crest"])
        .output()
        .unwrap();
    assert!(plan.status.success());
    let plan_stdout = String::from_utf8_lossy(&plan.stdout);
    assert!(plan_stdout.contains("Stage crest: workflow --config 00-crest-100c.toml"));
    assert!(plan_stdout.contains("CREST_INPUT templates/crest-imtd-gc-100c.toml"));

    let final_plan = Command::new(bin())
        .current_dir(&project)
        .args(["final", "--dry-run"])
        .output()
        .unwrap();
    assert!(final_plan.status.success());
    let final_stdout = String::from_utf8_lossy(&final_plan.stdout);
    assert!(final_stdout.contains("Stage chain final"));
    assert!(final_stdout.contains("combine-free-energy"));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_production_quick_new_and_task_plan_work() {
    let dir = temp_dir("cli-production-quick");
    let project = dir.join("quick-job");

    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["new", "--quick", "quick-job"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Wrote lab-quick project"));
    assert!(stdout.contains("sayukiclus go crest-xtb"));
    assert!(project.join("00-crest-xtb.toml").exists());

    fs::write(project.join("input.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();
    let plan = Command::new(bin())
        .current_dir(&project)
        .args(["plan", "crest-xtb"])
        .output()
        .unwrap();
    assert!(plan.status.success());
    assert!(String::from_utf8_lossy(&plan.stdout).contains("Stage crest-xtb"));

    let task_dir = temp_dir("cli-production-task-plan");
    fs::write(task_dir.join("traj.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();
    let init = Command::new(bin())
        .current_dir(&task_dir)
        .args(["init", "--template", "xtb"])
        .output()
        .unwrap();
    assert!(init.status.success());
    assert!(String::from_utf8_lossy(&init.stdout).contains("sayukiclus plan sayuki.toml"));

    let task_plan = Command::new(bin())
        .current_dir(&task_dir)
        .args(["plan", "sayuki.toml"])
        .output()
        .unwrap();
    assert!(task_plan.status.success());
    assert!(String::from_utf8_lossy(&task_plan.stdout).contains("Dry run: 1 frame job"));

    let _ = fs::remove_dir_all(dir);
    let _ = fs::remove_dir_all(task_dir);
}
