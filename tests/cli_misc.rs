mod common;

use common::{bin, temp_dir};
use std::fs;
use std::process::Command;

#[test]
fn cli_prints_version() {
    let output = Command::new(bin()).arg("--version").output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.starts_with("sayukiclus "));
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
