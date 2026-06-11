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
