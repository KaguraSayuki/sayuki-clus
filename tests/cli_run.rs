mod common;

use common::{bin, temp_dir};
use sayuki_engine::xyz::read_xyz;
use std::env;
use std::fs;
use std::path::Path;
use std::process::Command;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

#[test]
fn cli_run_backend_override_selects_matching_resource_section() {
    let dir = temp_dir("cli-run-backend-resource-override");
    let input = dir.join("traj.xyz");
    let config = dir.join("sayuki.toml");
    let workdir = dir.join("run-work");
    fs::write(&input, "1\nframe1\nH 0 0 0\n").unwrap();
    fs::write(
        &config,
        format!(
            "[resources.xtb]\ncores_per_job = 7\n\n[resources.orca]\ncores_per_job = 3\n\n[run]\ninput = \"{}\"\nbackend = \"orca\"\ndry_run = true\nworkdir = \"{}\"\n\n[xtb]\nbin = \"xtb-active\"\n\n[orca]\npal = 3\n",
            input.display(),
            workdir.display()
        ),
    )
    .unwrap();

    let output = Command::new(bin())
        .args([
            "dev",
            "run",
            "--config",
            config.to_str().unwrap(),
            "--backend",
            "xtb",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("xtb-active input.xyz"));
    assert!(stdout.contains("-P 7"));
    assert!(!workdir.exists());

    let cli_override = Command::new(bin())
        .args([
            "dev",
            "run",
            "--config",
            config.to_str().unwrap(),
            "--backend",
            "xtb",
            "--xtb-parallel",
            "11",
        ])
        .output()
        .unwrap();
    assert!(cli_override.status.success());
    let stdout = String::from_utf8_lossy(&cli_override.stdout);
    assert!(stdout.contains("-P 11"));
    assert!(!stdout.contains("-P 7"));
    assert!(!workdir.exists());

    fs::write(
        &config,
        format!(
            "[resources.xtb]\ncores_per_job = 7\n\n[run]\ninput = \"{}\"\nbackend = \"orca\"\ndry_run = true\nworkdir = \"{}\"\n\n[xtb]\nbin = \"xtb-active\"\nparallel = 8\n",
            input.display(),
            workdir.display()
        ),
    )
    .unwrap();
    let conflict = Command::new(bin())
        .args([
            "dev",
            "run",
            "--config",
            config.to_str().unwrap(),
            "--backend",
            "xtb",
        ])
        .output()
        .unwrap();
    assert!(!conflict.status.success());
    let stderr = String::from_utf8_lossy(&conflict.stderr);
    assert!(stderr.contains("[resources.xtb].cores_per_job"));
    assert!(stderr.contains("[xtb].parallel"));
    assert!(!workdir.exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_keeps_backend_token_when_it_is_another_options_value() {
    let dir = temp_dir("cli-run-backend-token-value");
    let input = dir.join("traj.xyz");
    let workdir = dir.join("run-work");
    fs::write(&input, "1\nframe1\nH 0 0 0\n").unwrap();

    let output = Command::new(bin())
        .args([
            "dev",
            "run",
            "--input",
            input.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--command",
            "--backend",
            "--dry-run",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("--backend"));
    assert!(!workdir.exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_collects_fake_backend_results() {
    let dir = temp_dir("cli-run");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "1\nframe1\nH 0 0 0\n1\nframe2\nH 0 0 1\n").unwrap();
    let status = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--command",
            "cp input.xyz result.xyz && echo E=-1.0",
            "--result-xyz",
            "result.xyz",
            "--energy-regex",
            r"E=([-+0-9.]+)",
            "--jobs",
            "2",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let frames = read_xyz(isomers, None).unwrap();
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[0].energy_hartree, Some(-1.0));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_accepts_gaussian_input_as_single_frame() {
    let dir = temp_dir("cli-run-gjf-input");
    let input = dir.join("molecule.gjf");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(
        &input,
        "#p b3lyp/6-31g(d) opt\n\nWater\n\n0 1\nO 0.0 0.0 0.0\nH 0.0 0.0 0.9\nH 0.8 0.0 -0.3\n\n",
    )
    .unwrap();
    let status = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            input.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--command",
            "cp input.xyz result.xyz && echo E=-1.0",
            "--result-xyz",
            "result.xyz",
            "--energy-regex",
            r"E=([-+0-9.]+)",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let frames = read_xyz(&isomers, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].atom_count(), 3);
    assert!(workdir.join("frame_000001/input.xyz").exists());
    let input_copy = read_xyz(workdir.join("frame_000001/input.xyz"), None).unwrap();
    assert_eq!(input_copy[0].charge, Some(0));
    assert_eq!(input_copy[0].multiplicity, Some(1));
    let _ = fs::remove_dir_all(dir);
}
#[test]
fn cli_run_resumes_completed_frame_directories() {
    let dir = temp_dir("cli-run-resume");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "1\nframe1\nH 0 0 0\n1\nframe2\nH 0 0 1\n").unwrap();
    // The command succeeds once per frame but fails if it is actually run a
    // second time. Resume now requires the exact recorded command to match,
    // so this verifies reuse without relying on the older unsafe behavior of
    // reusing results after the command changed.
    let command =
        "if [ -e executed ]; then exit 7; fi; touch executed; cp input.xyz result.xyz; echo E=-1.0";

    let first = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--command",
            command,
            "--result-xyz",
            "result.xyz",
            "--energy-regex",
            r"E=([-+0-9.]+)",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(first.success());

    let second = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--command",
            command,
            "--result-xyz",
            "result.xyz",
            "--energy-regex",
            r"E=([-+0-9.]+)",
            "--resume",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(second.success());

    let frames = read_xyz(isomers, None).unwrap();
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[0].energy_hartree, Some(-1.0));
    let manifest = fs::read_to_string(workdir.join("manifest.json")).unwrap();
    assert!(manifest.contains("\"reused\":true"));

    let inspect = Command::new(bin())
        .args(["dev", "inspect", workdir.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(inspect.status.success());
    let inspect_stdout = String::from_utf8_lossy(&inspect.stdout);
    assert!(inspect_stdout.contains("reused: 2"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_frames_selects_original_indices() {
    let dir = temp_dir("cli-run-frames");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(
        &traj,
        "1\nframe1\nH 0 0 0\n1\nframe2\nH 0 0 1\n1\nframe3\nH 0 0 2\n1\nframe4\nH 0 0 3\n1\nframe5\nH 0 0 4\n",
    )
    .unwrap();

    let status = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--frames",
            "2,4-5,4",
            "--command",
            "cp input.xyz result.xyz && echo E=-{index}.0",
            "--result-xyz",
            "result.xyz",
            "--energy-regex",
            r"E=([-+0-9.]+)",
            "--jobs",
            "2",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let frames = read_xyz(&isomers, None).unwrap();
    assert_eq!(frames.len(), 3);
    assert!(frames[0].comment.contains("frame2"));
    assert!(frames[1].comment.contains("frame4"));
    assert!(frames[2].comment.contains("frame5"));
    assert_eq!(frames[0].energy_hartree, Some(-2.0));
    assert!(workdir.join("frame_000002").exists());
    assert!(!workdir.join("frame_000001").exists());
    let manifest = fs::read_to_string(workdir.join("manifest.json")).unwrap();
    assert!(manifest.contains("\"index\":2"));
    assert!(manifest.contains("\"index\":4"));
    assert!(manifest.contains("\"index\":5"));
    assert!(!manifest.contains("\"index\":1"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_append_merges_recovered_frames_and_manifest() {
    let dir = temp_dir("cli-run-append");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(
        &traj,
        "1\nframe1\nH 0 0 0\n1\nframe2\nH 0 0 1\n1\nframe3\nH 0 0 2\n",
    )
    .unwrap();

    let first = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--frames",
            "1",
            "--command",
            "cp input.xyz result.xyz && echo E=-{index}.0",
            "--result-xyz",
            "result.xyz",
            "--energy-regex",
            r"E=([-+0-9.]+)",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(first.success());

    let recovery = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--frames",
            "3",
            "--append",
            "--resume",
            "--command",
            "cp input.xyz result.xyz && echo E=-{index}.0",
            "--result-xyz",
            "result.xyz",
            "--energy-regex",
            r"E=([-+0-9.]+)",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(recovery.success());

    let frames = read_xyz(&isomers, None).unwrap();
    assert_eq!(frames.len(), 2);
    assert!(frames[0].comment.contains("frame1"));
    assert!(frames[1].comment.contains("frame3"));
    assert_eq!(frames[1].energy_hartree, Some(-3.0));
    let manifest = fs::read_to_string(workdir.join("manifest.json")).unwrap();
    assert!(manifest.contains("\"index\":1"));
    assert!(manifest.contains("\"index\":3"));

    let inspect = Command::new(bin())
        .args(["dev", "inspect", workdir.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(inspect.status.success());
    let stdout = String::from_utf8_lossy(&inspect.stdout);
    assert!(stdout.contains("Total: 2  ok: 2"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_slurm_dry_run_prints_array_worker_plan_without_side_effects() {
    let dir = temp_dir("cli-run-slurm-dry-run");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("slurm-work");
    fs::write(&traj, "1\nframe1\nH 0 0 0\n1\nframe2\nH 0 0 1\n").unwrap();

    let output = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "gaussian",
            "--gaussian-bin",
            "g16",
            "--gaussian-nprocshared",
            "2",
            "--scheduler",
            "slurm",
            "--scheduler-array-throttle",
            "4",
            "--scheduler-bin",
            "sayukiclus",
            "--dry-run",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Scheduler: slurm array with 2 frame task(s)"));
    assert!(stdout.contains("#SBATCH --array=1-2%4"));
    assert!(stdout.contains("#SBATCH --cpus-per-task=2"));
    assert!(stdout.contains("run-worker --frame-dir"));
    assert!(!workdir.exists());
    assert!(!isomers.exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_slurm_prepare_worker_and_collect_fake_gaussian() {
    let dir = temp_dir("cli-run-slurm-worker-collect");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("slurm-work");
    fs::write(&traj, "1\nframe1\nH 0 0 0\n1\nframe2\nH 0 0 1\n").unwrap();

    let fake_gaussian =
        "sh -c 'cp input.xyz gaussian.xyz && echo OMP=$OMP_NUM_THREADS SAY=$SAYUKICLUS_CPUS_PER_TASK E=-1.0 && echo Normal termination of Gaussian'";
    let prepare = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "gaussian",
            "--gaussian-bin",
            fake_gaussian,
            "--gaussian-nprocshared",
            "2",
            "--energy-regex",
            r"E=([-+0-9.]+)",
            "--scheduler",
            "slurm",
            "--scheduler-array-throttle",
            "2",
            "--scheduler-bin",
            bin(),
            "-q",
        ])
        .status()
        .unwrap();
    assert!(prepare.success());
    assert!(workdir.join("submit.slurm").exists());
    assert!(workdir.join("frame_000001").join("worker.json").exists());
    assert!(!isomers.exists());

    for index in 1..=2 {
        let frame_dir = workdir.join(format!("frame_{:06}", index));
        let worker = Command::new(bin())
            .args([
                "dev",
                "run-worker",
                "--frame-dir",
                frame_dir.to_str().unwrap(),
            ])
            .status()
            .unwrap();
        assert!(worker.success());
    }

    let collect = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "gaussian",
            "--gaussian-bin",
            fake_gaussian,
            "--gaussian-nprocshared",
            "2",
            "--energy-regex",
            r"E=([-+0-9.]+)",
            "--scheduler",
            "slurm",
            "--scheduler-collect",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(collect.success());
    let frames = read_xyz(isomers, None).unwrap();
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[0].energy_hartree, Some(-1.0));
    let log = fs::read_to_string(workdir.join("frame_000001").join("run.log")).unwrap();
    assert!(log.contains("OMP=2"));
    assert!(log.contains("SAY=2"));
    let manifest = fs::read_to_string(workdir.join("manifest.json")).unwrap();
    assert!(manifest.contains("\"status\":0"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_scheduler_collect_persists_successful_frames_before_failure() {
    let dir = temp_dir("cli-run-scheduler-partial-collect");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("slurm-work");
    fs::write(
        &traj,
        "1\nframe1\nH 0 0 0\n1\nFAIL frame2\nH 0 0 1\n1\nframe3\nH 0 0 2\n",
    )
    .unwrap();
    let command =
        "if grep -q FAIL input.xyz; then exit 2; fi; cp input.xyz result.xyz; echo E=-{index}.0";
    let prepare = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--command",
            command,
            "--result-xyz",
            "result.xyz",
            "--energy-regex",
            r"E=([-+0-9.]+)",
            "--scheduler",
            "slurm",
            "--scheduler-bin",
            bin(),
            "-q",
        ])
        .status()
        .unwrap();
    assert!(prepare.success());

    for index in 1..=3 {
        let frame_dir = workdir.join(format!("frame_{index:06}"));
        let worker = Command::new(bin())
            .args([
                "dev",
                "run-worker",
                "--frame-dir",
                frame_dir.to_str().unwrap(),
            ])
            .status()
            .unwrap();
        assert_eq!(worker.success(), index != 2);
    }

    let collect = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--command",
            command,
            "--result-xyz",
            "result.xyz",
            "--energy-regex",
            r"E=([-+0-9.]+)",
            "--scheduler",
            "slurm",
            "--scheduler-collect",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(!collect.success());
    let frames = read_xyz(&isomers, None).unwrap();
    assert_eq!(frames.len(), 2);
    assert!(frames[0].comment.contains("frame1"));
    assert!(frames[1].comment.contains("frame3"));
    let scheduler_state = fs::read_to_string(workdir.join("scheduler.json")).unwrap();
    assert!(scheduler_state.contains("\"collect_ok\":2"));
    assert!(scheduler_state.contains("\"collect_failed\":1"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_slurm_pool_prepare_supervisor_and_collect_fake_gaussian() {
    let dir = temp_dir("cli-run-slurm-pool");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("slurm-pool");
    fs::write(&traj, "1\nframe1\nH 0 0 0\n1\nframe2\nH 0 0 1\n").unwrap();
    let fake_gaussian =
        "sh -c 'cp input.xyz gaussian.xyz && echo POOL=$SAYUKICLUS_CPUS_PER_TASK && echo E=-1.0 && echo Normal termination of Gaussian'";

    let prepare = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "gaussian",
            "--gaussian-bin",
            fake_gaussian,
            "--gaussian-nprocshared",
            "2",
            "--energy-regex",
            r"E=([-+0-9.]+)",
            "--scheduler",
            "slurm",
            "--scheduler-mode",
            "pool",
            "--jobs",
            "2",
            "--scheduler-bin",
            bin(),
            "-q",
        ])
        .status()
        .unwrap();
    assert!(prepare.success());
    let script = fs::read_to_string(workdir.join("submit.slurm")).unwrap();
    assert!(!script.contains("#SBATCH --array"));
    assert!(script.contains("#SBATCH --cpus-per-task=4"));
    assert!(script.contains("SAYUKICLUS_POOL_WORKERS=2"));
    assert!(script.contains("run-pool --workdir"));

    let pool = Command::new(bin())
        .env("SAYUKICLUS_POOL_WORKERS", "2")
        .env("SAYUKICLUS_CANCEL_POLL_SECONDS", "1")
        .args(["dev", "run-pool", "--workdir", workdir.to_str().unwrap()])
        .status()
        .unwrap();
    assert!(pool.success());

    let collect = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "gaussian",
            "--gaussian-bin",
            fake_gaussian,
            "--gaussian-nprocshared",
            "2",
            "--energy-regex",
            r"E=([-+0-9.]+)",
            "--scheduler",
            "slurm",
            "--scheduler-mode",
            "pool",
            "--scheduler-collect",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(collect.success());
    let frames = read_xyz(isomers, None).unwrap();
    assert_eq!(frames.len(), 2);
    let log = fs::read_to_string(workdir.join("frame_000001").join("run.log")).unwrap();
    assert!(log.contains("POOL=2"));
    let manifest = fs::read_to_string(workdir.join("manifest.json")).unwrap();
    assert!(manifest.contains("\"status\":0"));
    let _ = fs::remove_dir_all(dir);
}
#[test]
fn cli_run_renders_spin_placeholders_and_inspects_manifest() {
    let dir = temp_dir("cli-run-spin-inspect");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "1\n-1 3\nH 0 0 0\n").unwrap();

    let status = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--command",
            "cp input.xyz result.xyz && echo Q={charge} M={multiplicity} U={uhf} E=-3.0",
            "--result-xyz",
            "result.xyz",
            "--energy-regex",
            r"E=([-+0-9.]+)",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let log = fs::read_to_string(workdir.join("frame_000001").join("run.log")).unwrap();
    assert!(log.contains("Q=-1 M=3 U=2"));
    let manifest = fs::read_to_string(workdir.join("manifest.json")).unwrap();
    assert!(manifest.contains("\"charge\":-1"));
    assert!(manifest.contains("\"multiplicity\":3"));
    assert!(manifest.contains("\"uhf\":2"));
    let fake_bin_dir = dir.join("bin");
    fs::create_dir_all(&fake_bin_dir).unwrap();
    let marker = dir.join("inspect-called-squeue");
    let fake_squeue = fake_bin_dir.join("squeue");
    fs::write(
        &fake_squeue,
        format!(
            "#!/bin/sh\necho called > \"{}\"\nexit 77\n",
            marker.display()
        ),
    )
    .unwrap();
    #[cfg(unix)]
    {
        let mut perms = fs::metadata(&fake_squeue).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&fake_squeue, perms).unwrap();
    }
    let path = format!(
        "{}:{}",
        fake_bin_dir.display(),
        std::env::var("PATH").unwrap_or_default()
    );

    let output = Command::new(bin())
        .env("PATH", path)
        .args(["dev", "inspect", workdir.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(!marker.exists());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Total: 1  ok: 1"));
    assert!(stdout.contains("result.xyz"));
    let _ = fs::remove_dir_all(dir);
}
#[test]
fn cli_run_xtb_backend_uses_preset_defaults() {
    let dir = temp_dir("cli-run-xtb");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "1\nframe1\nH 0 0 0\n").unwrap();

    let status = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "xtb",
            "--xtb-bin",
            "sh -c 'cp input.xyz xtbopt.xyz && echo \"*** GEOMETRY OPTIMIZATION CONVERGED AFTER 1 ITERATIONS ***\" && echo TOTAL ENERGY -2.0'",
            "--xtb-gfn",
            "2",
            "--xtb-opt-level",
            "tight",
            "--xtb-acc",
            "0.5",
            "--xtb-etemp",
            "500",
            "--xtb-cycles",
            "200",
            "--xtb-parallel",
            "4",
            "--xtb-solvent",
            "water",
            "--xtb-solvent-model",
            "alpb",
            "--xtb-solvent-reference",
            "bar1M",
            "--xtb-namespace",
            "sayuki",
            "--xtb-strict",
            "--xtb-copy-input",
            "--xtb-no-restart",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let frames = read_xyz(isomers, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].energy_hartree, Some(-2.0));
    let manifest = fs::read_to_string(workdir.join("manifest.json")).unwrap();
    assert!(manifest.contains("xtbopt.xyz"));
    assert!(manifest.contains("--opt tight"));
    assert!(manifest.contains("--gfn 2"));
    assert!(manifest.contains("--alpb water bar1M"));
    assert!(manifest.contains("--namespace sayuki"));
    assert!(manifest.contains("--strict"));
    assert!(manifest.contains("--copy"));
    assert!(manifest.contains("--norestart"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_gxtb_method_omits_default_zero_uhf_and_records_provenance() {
    let dir = temp_dir("cli-run-gxtb");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "1\nframe1\nH 0 0 0\n").unwrap();

    let status = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "xtb",
            "--xtb-method",
            "gxtb",
            "--xtb-bin",
            "sh -c 'cp input.xyz xtbopt.xyz && echo \"*** GEOMETRY OPTIMIZATION CONVERGED AFTER 1 ITERATIONS ***\" && echo TOTAL ENERGY -3.0'",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let frames = read_xyz(&isomers, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].energy_hartree, Some(-3.0));
    assert!(frames[0].comment.contains("method=gxtb"));
    let manifest = fs::read_to_string(workdir.join("manifest.json")).unwrap();
    assert!(manifest.contains("--gxtb"));
    assert!(!manifest.contains("--uhf 0"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_orca_backend_generates_input_and_collects_energy() {
    let dir = temp_dir("cli-run-orca");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "2\n-1 2\nH 0 0 0\nH 0 0 1\n").unwrap();

    let status = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "orca",
            "--orca-bin",
            "sh -c 'test -f orca.inp && sed \"s/^/|  1> /\" orca.inp && cp input.xyz orca.xyz && echo \"*** THE OPTIMIZATION HAS CONVERGED ***\" && echo FINAL SINGLE POINT ENERGY -3.0 && echo \"****ORCA TERMINATED NORMALLY****\"'",
            "--orca-keywords",
            "PBE0 def2-SVP Opt",
            "--orca-blocks",
            "%scf\n  maxiter 500\nend",
            "--orca-pal",
            "4",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let frames = read_xyz(isomers, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].energy_hartree, Some(-3.0));
    let orca_input = fs::read_to_string(workdir.join("frame_000001").join("orca.inp")).unwrap();
    assert!(orca_input.contains("! PBE0 def2-SVP Opt XYZFILE"));
    assert!(orca_input.contains("%pal nprocs 4 end"));
    assert!(orca_input.contains("%scf"));
    assert!(orca_input.contains("* xyzfile -1 2 input.xyz"));
    let manifest = fs::read_to_string(workdir.join("manifest.json")).unwrap();
    assert!(manifest.contains("orca.inp"));
    assert!(manifest.contains("orca.xyz"));
    let _ = fs::remove_dir_all(dir);
}

// ORCA refuses a parallel run unless it was started by full pathname. This stub
// records how it was started, and the second run proves the quoted command survives
// the round trip through status.json that resume depends on.
#[cfg(unix)]
#[test]
fn cli_run_orca_backend_starts_a_bare_program_by_full_path() {
    let dir = temp_dir("cli-run-orca-full-path");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    let programs = dir.join("programs");
    let orca = programs.join("orca");
    fs::create_dir_all(&programs).unwrap();
    fs::write(&traj, "1\nframe1\nH 0 0 0\n").unwrap();
    fs::write(
        &orca,
        "#!/bin/sh\nprintf '%s\\n' \"$0\" > started-as\ncp input.xyz orca.xyz\necho '*** THE OPTIMIZATION HAS CONVERGED ***'\necho FINAL SINGLE POINT ENERGY -3.0\necho '****ORCA TERMINATED NORMALLY****'\n",
    )
    .unwrap();
    fs::set_permissions(&orca, fs::Permissions::from_mode(0o755)).unwrap();
    let existing = env::var_os("PATH").unwrap_or_default();
    let mut paths = vec![programs.clone()];
    paths.extend(env::split_paths(&existing));
    let run = || {
        Command::new(bin())
            .args(["dev", "run", "-i", traj.to_str().unwrap()])
            .args(["-o", isomers.to_str().unwrap()])
            .args(["--workdir", workdir.to_str().unwrap()])
            .args(["--backend", "orca", "--orca-pal", "4", "--resume"])
            .env("PATH", env::join_paths(paths.clone()).unwrap())
            .output()
            .unwrap()
    };

    let first = run();
    assert!(first.status.success(), "{:?}", first);
    let started_as = fs::read_to_string(workdir.join("frame_000001").join("started-as")).unwrap();
    assert_eq!(started_as.trim(), orca.to_str().unwrap());
    let second = run();
    let stdout = String::from_utf8_lossy(&second.stdout);
    assert!(
        stdout.contains("Reused 1 completed frame job(s)"),
        "{stdout}"
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_orca_backend_applies_multiline_setup() {
    let dir = temp_dir("cli-run-orca-setup");
    let traj = dir.join("traj.xyz");
    let config = dir.join("orca.toml");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "1\n0 1\nH 0 0 0\n").unwrap();
    fs::write(
        &config,
        format!(
            "[run]\ninput = \"{}\"\noutput = \"{}\"\nbackend = \"orca\"\nworkdir = \"{}\"\n\n[orca]\nsetup = '''\nexport ORCA_HOME=/opt/fake-orca\nexport ORCA_MARKER=from_setup\n'''\nbin = \"sh -c 'test \\\"$ORCA_HOME\\\" = /opt/fake-orca && test \\\"$ORCA_MARKER\\\" = from_setup && test -f orca.inp && cp input.xyz orca.xyz && echo ORCA_HOME=$ORCA_HOME && echo FINAL SINGLE POINT ENERGY -3.0 && echo ORCA TERMINATED NORMALLY' sh\"\nkeywords = \"B97-3c SP XYZFILE\"\n",
            traj.display(),
            isomers.display(),
            workdir.display()
        ),
    )
    .unwrap();

    let status = Command::new(bin())
        .args(["dev", "run", "--config", config.to_str().unwrap(), "-q"])
        .status()
        .unwrap();
    assert!(status.success());
    let frames = read_xyz(isomers, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].energy_hartree, Some(-3.0));
    let log = fs::read_to_string(workdir.join("frame_000001/run.log")).unwrap();
    assert!(log.contains("ORCA_HOME=/opt/fake-orca"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_orca_backend_falls_back_to_input_geometry_for_single_points() {
    let dir = temp_dir("cli-run-orca-sp-fallback");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "1\n0 1\nH 0 0 0\n").unwrap();

    let status = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "orca",
            "--orca-bin",
            "sh -c 'test -f orca.inp && echo FINAL SINGLE POINT ENERGY -4.0 && echo \"****ORCA TERMINATED NORMALLY****\"'",
            "--orca-keywords",
            "PBE0 def2-TZVP D4 TightSCF",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let frames = read_xyz(&isomers, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].energy_hartree, Some(-4.0));
    assert!(frames[0].comment.contains("ORCA fallback geometry"));
    assert!(workdir.join("frame_000001").join("orca.xyz").exists());
    let manifest = fs::read_to_string(workdir.join("manifest.json")).unwrap();
    assert!(manifest.contains("orca.xyz"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_mopac_backend_generates_input_collects_arc_and_converts_energy() {
    let dir = temp_dir("cli-run-mopac");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "2\n-1 2\nH 0 0 0\nH 0 0 1\n").unwrap();
    let fake_mopac = "sh -c 'test -f \"$1\" && printf \"FINAL HEAT OF FORMATION = -10.00000 KCAL = -41.84000 KJ\\n\" > mopac.out && printf \"PM7\\nSayuki fake archive\\nsource_index=1\\nH 0.000000 1 0.000000 1 0.200000 1\\nH 0.000000 1 0.000000 1 1.400000 1\\n\" > mopac.arc' sh";

    let status = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "mopac",
            "--mopac-bin",
            fake_mopac,
            "--mopac-keywords",
            "PM6 PRECISE",
            "--mopac-title",
            "Sayuki MOPAC",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let frames = read_xyz(isomers, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert!((frames[0].energy_hartree.unwrap() - (-10.0 / 627.5094740631)).abs() < 1e-12);
    assert_eq!(frames[0].atoms[0].z, 0.2);
    assert_eq!(frames[0].atoms[1].z, 1.4);
    let mopac_input = fs::read_to_string(workdir.join("frame_000001").join("mopac.mop")).unwrap();
    assert!(mopac_input.contains("PM6 PRECISE CHARGE=-1 MS=0.5 UHF"));
    assert!(mopac_input.contains("Sayuki MOPAC"));
    let manifest = fs::read_to_string(workdir.join("manifest.json")).unwrap();
    assert!(manifest.contains("mopac.mop"));
    assert!(manifest.contains("mopac.xyz"));
    let _ = fs::remove_dir_all(dir);
}
#[test]
fn cli_run_openbabel_backend_generates_command_and_collects_xyz() {
    let dir = temp_dir("cli-run-openbabel");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "2\nframe1\nH 0 0 0\nH 0 0 1\n").unwrap();
    let fake_obabel = "sh -c 'test \"$1\" = input.xyz && test \"$2\" = -O && test \"$3\" = obabel.xyz && cp input.xyz obabel.xyz && echo \"1 molecule converted\"' sh";

    let status = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "openbabel",
            "--obabel-bin",
            fake_obabel,
            "--obabel-gen3d",
            "--obabel-minimize",
            "--obabel-ff",
            "UFF",
            "--obabel-steps",
            "250",
            "--obabel-sd",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let frames = read_xyz(isomers, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].atoms[1].z, 1.0);
    let manifest = fs::read_to_string(workdir.join("manifest.json")).unwrap();
    assert!(manifest.contains("obabel.xyz"));
    assert!(manifest.contains("--gen3d"));
    assert!(manifest.contains("--minimize"));
    assert!(manifest.contains("--ff UFF"));
    assert!(manifest.contains("--steps 250"));
    assert!(manifest.contains("--sd"));
    let _ = fs::remove_dir_all(dir);
}
#[test]
fn cli_run_ase_backend_copies_bridge_script_and_collects_ev_energy() {
    let dir = temp_dir("cli-run-ase");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    let bridge = dir.join("ase_bridge.sh");
    fs::write(&traj, "1\n-1 3\nH 0 0 0\n").unwrap();
    fs::write(
        &bridge,
        "test \"$SAYUKICLUS_INPUT\" = input.xyz\n\
         test \"$SAYUKICLUS_OUTPUT\" = ase.xyz\n\
         test \"$SAYUKICLUS_CHARGE\" = -1\n\
         test \"$SAYUKICLUS_MULTIPLICITY\" = 3\n\
         test \"$SAYUKICLUS_UHF\" = 2\n\
         cp \"$SAYUKICLUS_INPUT\" \"$SAYUKICLUS_OUTPUT\"\n\
         echo \"ASE_ENERGY=-27.211386245988\"\n\
         echo \"ASE_META index=$SAYUKICLUS_FRAME_INDEX\"\n",
    )
    .unwrap();

    let status = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "ase",
            "--ase-python",
            "sh",
            "--ase-script",
            bridge.to_str().unwrap(),
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let frames = read_xyz(isomers, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert!((frames[0].energy_hartree.unwrap() + 1.0).abs() < 1e-12);
    assert!(workdir.join("frame_000001").join("ase_bridge.sh").exists());
    let log = fs::read_to_string(workdir.join("frame_000001").join("run.log")).unwrap();
    assert!(log.contains("ASE_META index=1"));
    let manifest = fs::read_to_string(workdir.join("manifest.json")).unwrap();
    assert!(manifest.contains("SAYUKICLUS_INPUT"));
    assert!(manifest.contains("ase.xyz"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_maple_backend_generates_input_and_collects_opt_energy() {
    let dir = temp_dir("cli-run-maple-opt");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "1\n0 1\nH 0 0 0\n").unwrap();
    let fake_maple = "sh -c 'cp input.xyz maple_opt.xyz && echo \"Energy: -1.234\"' sh";

    let status = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "maple",
            "--maple-bin",
            fake_maple,
            "--maple-model",
            "ani2x",
            "--maple-device",
            "cpu",
            "--maple-opt-method",
            "lbfgs",
            "--maple-opt-level",
            "tight",
            "--maple-opt-max-iter",
            "9",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let frames = read_xyz(isomers, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].energy_hartree, Some(-1.234));
    let input = fs::read_to_string(workdir.join("frame_000001").join("maple.inp")).unwrap();
    assert!(input.contains("#model=ani2x"));
    assert!(input.contains("#device=cpu"));
    assert!(input.contains("#opt(method=lbfgs,level=tight,max_iter=9)"));
    assert!(input.contains("XYZ input.xyz"));
    let manifest = fs::read_to_string(workdir.join("manifest.json")).unwrap();
    assert!(manifest.contains("maple_opt.xyz"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_maple_single_point_falls_back_to_input_geometry() {
    let dir = temp_dir("cli-run-maple-sp");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "1\n0 1\nH 0 0 0.7\n").unwrap();
    let fake_maple = "sh -c 'echo \"Energy: -0.5\"' sh";

    let status = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "maple",
            "--maple-bin",
            fake_maple,
            "--maple-task",
            "sp",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let frames = read_xyz(isomers, None).unwrap();
    assert_eq!(frames[0].energy_hartree, Some(-0.5));
    assert_eq!(frames[0].atoms[0].z, 0.7);
    assert!(workdir.join("frame_000001").join("maple.xyz").exists());
    let input = fs::read_to_string(workdir.join("frame_000001").join("maple.inp")).unwrap();
    assert!(input.contains("#sp"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_maple_frequency_falls_back_to_input_geometry() {
    let dir = temp_dir("cli-run-maple-freq");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "1\n0 1\nH 0 0 0.4\n").unwrap();
    let fake_maple = "sh -c 'printf \"Energy: -0.8\\n\" > maple_freq.out' sh";

    let status = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "maple",
            "--maple-bin",
            fake_maple,
            "--maple-task",
            "freq",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let frames = read_xyz(isomers, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].energy_hartree, Some(-0.8));
    assert_eq!(frames[0].atoms[0].z, 0.4);
    assert!(workdir.join("frame_000001").join("maple_freq.xyz").exists());
    let input = fs::read_to_string(workdir.join("frame_000001").join("maple.inp")).unwrap();
    assert!(input.contains("#freq"));
    let manifest = fs::read_to_string(workdir.join("manifest.json")).unwrap();
    assert!(manifest.contains("maple_freq.xyz"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_maple_scan_is_not_supported_even_with_explicit_result() {
    let dir = temp_dir("cli-run-maple-scan-unsupported");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "1\n0 1\nH 0 0 0\n").unwrap();

    let output = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "maple",
            "--maple-bin",
            "sh -c 'echo Energy: -0.5' sh",
            "--maple-task",
            "scan",
            "--result-xyz",
            "maple_scan_final.xyz",
            "-q",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--maple-task expects sp, opt, or freq"));
    assert!(!isomers.exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_maple_backend_rejects_missing_energy_line() {
    let dir = temp_dir("cli-run-maple-missing-energy");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "1\n0 1\nH 0 0 0\n").unwrap();
    let fake_maple = "sh -c 'cp input.xyz maple_opt.xyz' sh";

    let output = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "maple",
            "--maple-bin",
            fake_maple,
            "-q",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("MAPLE did not report an Energy: line"));
    assert!(!isomers.exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_gaussian_backend_handles_mp2_optimization() {
    let dir = temp_dir("cli-run-gaussian-mp2-opt");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "2\n-1 2\nH 0 0 0\nH 0 0 1\n").unwrap();
    let fake_gaussian = "sh -c 'cat >/dev/null; echo \" SCF Done:  E(RHF) =  -1.000000 A.U. after 1 cycles\"; echo \" E2 = -0.100000D+00 EUMP2 = -1.500000D+00\"; echo \" Standard orientation:\"; echo \" ---------------------------------------------------------------------\"; echo \" Center     Atomic      Atomic             Coordinates (Angstroms)\"; echo \" Number     Number       Type             X           Y           Z\"; echo \" ---------------------------------------------------------------------\"; echo \"      1          1           0        0.000000    0.000000    0.200000\"; echo \"      2          1           0        0.000000    0.000000    1.250000\"; echo \" ---------------------------------------------------------------------\"; echo \" E2 = -0.200000D+00 EUMP2 = -2.000000D+00\"; echo \" Normal termination of Gaussian\"'";

    let status = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "gaussian",
            "--gaussian-bin",
            fake_gaussian,
            "--gaussian-route",
            "MP2/6-31G(d) Opt",
            "--gaussian-mem",
            "2GB",
            "--gaussian-nprocshared",
            "4",
            "--gaussian-chk",
            "sayuki.chk",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let frames = read_xyz(isomers, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].energy_hartree, Some(-2.0));
    assert_eq!(frames[0].atoms[1].z, 1.25);
    let gaussian_input =
        fs::read_to_string(workdir.join("frame_000001").join("gaussian.gjf")).unwrap();
    assert!(gaussian_input.contains("%Chk=sayuki.chk"));
    assert!(gaussian_input.contains("%Mem=2GB"));
    assert!(gaussian_input.contains("%NProcShared=4"));
    assert!(gaussian_input.contains("#P MP2/6-31G(d) Opt"));
    assert!(gaussian_input.contains("-1 2"));
    let manifest = fs::read_to_string(workdir.join("manifest.json")).unwrap();
    assert!(manifest.contains("gaussian.gjf"));
    assert!(manifest.contains("gaussian.xyz"));
    let _ = fs::remove_dir_all(dir);
}
#[test]
fn cli_run_gaussian_backend_handles_mp2_single_point_without_coordinates() {
    let dir = temp_dir("cli-run-gaussian-mp2-sp");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "2\n0 1\nH 0 0 0\nH 0 0 1\n").unwrap();
    let fake_gaussian =
        "sh -c 'cat >/dev/null; echo \" E2 = -0.200000D+00 EUMP2 = -3.000000D+00\"; echo \" Normal termination of Gaussian 16\"'";

    let status = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "gaussian",
            "--gaussian-bin",
            fake_gaussian,
            "--gaussian-route",
            "MP2/6-31G(d)",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let frames = read_xyz(isomers, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].energy_hartree, Some(-3.0));
    assert_eq!(frames[0].atoms[1].z, 1.0);
    assert!(workdir.join("frame_000001").join("gaussian.xyz").exists());
    let _ = fs::remove_dir_all(dir);
}
#[test]
fn cli_run_gaussian_backend_rejects_error_termination() {
    let dir = temp_dir("cli-run-gaussian-fail");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "1\n0 1\nH 0 0 0\n").unwrap();
    let fake_gaussian =
        "sh -c 'cat >/dev/null; echo \" Error termination via Lnk1e in g16/l9999.exe\"'";

    let output = Command::new(bin())
        .args([
            "dev",
            "run",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--backend",
            "gaussian",
            "--gaussian-bin",
            fake_gaussian,
            "-q",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Gaussian reported Error termination"));
    assert!(!isomers.exists());
    let _ = fs::remove_dir_all(dir);
}

// Positive convergence evidence. A fake program here exits 0 and leaves a result
// file, the way xTB and ORCA do when an optimization runs out of cycles. Neither is
// evidence: the frame must be held, and nothing reaches isomers.xyz.
fn run_one_frame(dir: &Path, backend_args: &[&str], extra: &[&str]) -> std::process::Output {
    let traj = dir.join("traj.xyz");
    if !traj.exists() {
        fs::write(&traj, "1\n0 1\nH 0 0 0\n").unwrap();
    }
    Command::new(bin())
        .args(["dev", "run", "-i", traj.to_str().unwrap()])
        .args(["-o", dir.join("isomers.xyz").to_str().unwrap()])
        .args(["--workdir", dir.join("work").to_str().unwrap()])
        .args(backend_args)
        .args(extra)
        .output()
        .unwrap()
}

#[test]
fn cli_run_xtb_holds_an_optimization_that_ran_out_of_cycles() {
    let dir = temp_dir("cli-run-xtb-unconverged");
    // xTB 6.7.1 prints this and keeps the last geometry in xtbopt.xyz.
    let out_of_cycles = "sh -c 'cp input.xyz xtbopt.xyz && echo \"   *** FAILED TO CONVERGE GEOMETRY OPTIMIZATION IN 1000 CYCLES ***\" && echo TOTAL ENERGY -2.0 && echo \"normal termination of xtb\"'";
    let output = run_one_frame(&dir, &["--backend", "xtb", "--xtb-bin", out_of_cycles], &[]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("xTB optimization did not converge"),
        "{stderr}"
    );
    assert!(!dir.join("isomers.xyz").exists());

    // No banner either way: still not evidence.
    let silent = "sh -c 'cp input.xyz xtbopt.xyz && echo TOTAL ENERGY -2.0'";
    let output = run_one_frame(&dir, &["--backend", "xtb", "--xtb-bin", silent], &[]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("not known to be converged"), "{stderr}");
    assert!(!dir.join("isomers.xyz").exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_orca_holds_an_optimization_without_its_converged_banner() {
    let dir = temp_dir("cli-run-orca-unconverged");
    // ORCA 6.1.1 out of cycles: a message wrapped over two lines, then a normal
    // termination.
    let out_of_cycles = "sh -c 'sed \"s/^/|  1> /\" orca.inp && echo \"* Geometry Optimization Run *\" && cp input.xyz orca.xyz && echo FINAL SINGLE POINT ENERGY -3.0 && echo \"       The optimization did not converge but reached the maximum number of\" && echo \"       optimization cycles.\" && echo \"****ORCA TERMINATED NORMALLY****\"'";
    let output = run_one_frame(
        &dir,
        &["--backend", "orca", "--orca-bin", out_of_cycles],
        &["--orca-keywords", "PBE0 def2-SVP Opt"],
    );
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("ORCA optimization did not converge"),
        "{stderr}"
    );
    assert!(!dir.join("isomers.xyz").exists());

    // An optimization that left no result XYZ never falls back to its input geometry.
    let no_result = "sh -c 'sed \"s/^/|  1> /\" orca.inp && echo \"*** THE OPTIMIZATION HAS CONVERGED ***\" && echo FINAL SINGLE POINT ENERGY -3.0 && echo \"****ORCA TERMINATED NORMALLY****\"'";
    fs::remove_dir_all(dir.join("work")).unwrap();
    let output = run_one_frame(
        &dir,
        &["--backend", "orca", "--orca-bin", no_result],
        &["--orca-keywords", "PBE0 def2-SVP Opt"],
    );
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("left no orca.xyz"), "{stderr}");
    assert!(!dir.join("isomers.xyz").exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_run_gaussian_holds_a_log_cut_short_without_error_termination() {
    let dir = temp_dir("cli-run-gaussian-cut-short");
    let cut_short =
        "sh -c 'cat >/dev/null; echo \" SCF Done:  E(RHF) =  -1.000000 A.U. after 1 cycles\"'";
    let output = run_one_frame(
        &dir,
        &["--backend", "gaussian", "--gaussian-bin", cut_short],
        &["--gaussian-route", "HF/STO-3G"],
    );
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("not known to have finished"), "{stderr}");
    assert!(!dir.join("isomers.xyz").exists());
    let _ = fs::remove_dir_all(dir);
}

// A frame recorded as successful by an older, looser rule is run again on resume
// rather than reused, because its log holds no convergence evidence.
#[test]
fn cli_run_resume_reruns_a_frame_whose_log_lacks_convergence_evidence() {
    let dir = temp_dir("cli-run-resume-recheck");
    let converged = "sh -c 'cp input.xyz xtbopt.xyz && echo \"*** GEOMETRY OPTIMIZATION CONVERGED AFTER 1 ITERATIONS ***\" && echo TOTAL ENERGY -2.0 && touch ran'";
    let args = ["--backend", "xtb", "--xtb-bin", converged];
    let first = run_one_frame(&dir, &args, &["--resume"]);
    assert!(first.status.success(), "{first:?}");
    let frame_dir = dir.join("work").join("frame_000001");

    let second = run_one_frame(&dir, &args, &["--resume"]);
    assert!(String::from_utf8_lossy(&second.stdout).contains("Reused 1 completed frame job(s)"));

    fs::write(frame_dir.join("run.log"), "TOTAL ENERGY -2.0\n").unwrap();
    fs::remove_file(frame_dir.join("ran")).unwrap();
    let third = run_one_frame(&dir, &args, &["--resume"]);
    assert!(third.status.success(), "{third:?}");
    assert!(frame_dir.join("ran").exists());
    assert!(!String::from_utf8_lossy(&third.stdout).contains("Reused 1"));
    let _ = fs::remove_dir_all(dir);
}
