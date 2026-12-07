mod common;

use common::{bin, temp_dir};
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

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
        .args([
            "dev",
            "doctor",
            "--config",
            config.to_str().unwrap(),
            "--ase",
        ])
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
        .args(["dev", "doctor", "--config", config.to_str().unwrap()])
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
        .args([
            "dev",
            "doctor",
            "--config",
            config.to_str().unwrap(),
            "--maple",
        ])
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
            "dev",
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
            "dev",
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
        .args(["dev", "doctor", "--config", config.to_str().unwrap()])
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
            "dev",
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
fn cli_doctor_only_executes_configured_backend_after_explicit_opt_in() {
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
        .args(["dev", "doctor", "--config", "sayuki.toml"])
        .output()
        .unwrap();
    assert!(check.status.success());
    assert!(!marker.exists());
    let stdout = String::from_utf8_lossy(&check.stdout);
    assert!(stdout.contains("active-probes"));
    assert!(stdout.contains("disabled"));

    let active = Command::new(bin())
        .current_dir(&dir)
        .args([
            "dev",
            "doctor",
            "--config",
            "sayuki.toml",
            "--probe-executables",
        ])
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
            "dev",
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
            "dev",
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
            "dev",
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
