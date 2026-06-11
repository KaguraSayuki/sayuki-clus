mod common;

use common::{bin, temp_dir};
use std::fs;
use std::process::Command;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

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
