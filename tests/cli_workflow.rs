mod common;

use common::{bin, temp_dir};
use sayuki_engine::xyz::read_xyz;
use std::fs;
use std::process::Command;

#[test]
fn cli_workflow_backend_override_selects_matching_resource_section() {
    let dir = temp_dir("cli-workflow-backend-resource-override");
    let input = dir.join("traj.xyz");
    let config = dir.join("sayuki.toml");
    let workdir = dir.join("workflow-work");
    fs::write(&input, "1\nframe1\nH 0 0 0\n").unwrap();
    fs::write(
        &config,
        format!(
            "[workflow]\nsource = \"run\"\n\n[resources.xtb]\ncores_per_job = 2\n\n[resources.orca]\ncores_per_job = 6\n\n[run]\ninput = \"{}\"\nbackend = \"xtb\"\nworkdir = \"{}\"\n\n[scheduler]\nkind = \"slurm\"\n\n[orca]\nbin = \"orca-active\"\npal = 6\n",
            input.display(),
            workdir.display()
        ),
    )
    .unwrap();

    let output = Command::new(bin())
        .args([
            "dev",
            "workflow",
            "--config",
            config.to_str().unwrap(),
            "--backend",
            "orca",
            "--dry-run",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("orca-active)\" orca.inp"));
    assert!(stdout.contains("#SBATCH --ntasks=6"));
    assert!(!stdout.contains("#SBATCH --cpus-per-task=6"));
    assert!(!workdir.exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_workflow_sample_engine_override_selects_matching_resource_section() {
    let dir = temp_dir("cli-workflow-engine-resource-override");
    let input = dir.join("input.xyz");
    let config = dir.join("sayuki.toml");
    let workdir = dir.join("sample-work");
    fs::write(&input, "1\nframe1\nH 0 0 0\n").unwrap();
    fs::write(
        &config,
        format!(
            "[workflow]\nsource = \"sample\"\n\n[resources.ase_sample]\ncores_per_job = 3\n\n[resources.crest]\ncores_per_job = 8\n\n[sample]\ninput = \"{}\"\nengine = \"ase-md\"\nworkdir = \"{}\"\n\n[crest]\nbin = \"crest-active\"\n",
            input.display(),
            workdir.display()
        ),
    )
    .unwrap();

    let output = Command::new(bin())
        .args([
            "dev",
            "workflow",
            "--config",
            config.to_str().unwrap(),
            "--engine",
            "crest",
            "--dry-run",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Dry run: CREST sampling"));
    assert!(stdout.contains("crest-active input.xyz"));
    assert!(stdout.contains("-T 8"));
    assert!(!workdir.exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_workflow_keeps_backend_token_when_it_is_another_options_value() {
    let dir = temp_dir("cli-workflow-backend-token-value");
    let input = dir.join("traj.xyz");
    let workdir = dir.join("workflow-work");
    fs::write(&input, "1\nframe1\nH 0 0 0\n").unwrap();

    let output = Command::new(bin())
        .args([
            "dev",
            "workflow",
            "--source",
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
fn cli_workflow_config_dry_run_prints_plan_without_side_effects() {
    let dir = temp_dir("cli-config-dry-run");
    let traj = dir.join("traj.xyz");
    let reference = dir.join("reference.xyz");
    let config = dir.join("sayuki.toml");
    let isomers = dir.join("from-config-isomers.xyz");
    let cluster = dir.join("from-config-cluster.xyz");
    let report = dir.join("from-config-report.txt");
    let workdir = dir.join("dry-work");
    fs::write(&traj, "1\n0 1\nH 0 0 0\n1\n0 1\nH 0 0 1\n").unwrap();
    fs::write(&reference, "1\nreference\nH 0 0 0\n").unwrap();
    fs::write(
        &config,
        format!(
            "[run]\ninput = \"{}\"\noutput = \"{}\"\nbackend = \"xtb\"\njobs = 3\nworkdir = \"{}\"\n\n[xtb]\nbin = \"xtb\"\ngfn = \"1\"\nopt_level = \"loose\"\nsolvent = \"water\"\n\n[isostat]\ngeom_thresh = 0.2\nenergy_thresh = 0.5\n\n[workflow]\noutput = \"{}\"\nreport = \"{}\"\n",
            traj.display(),
            isomers.display(),
            workdir.display(),
            cluster.display(),
            report.display()
        ),
    )
    .unwrap();

    let output = Command::new(bin())
        .args([
            "dev",
            "workflow",
            "--config",
            config.to_str().unwrap(),
            "--dry-run",
            "--xtb-gfn",
            "2",
            "--mode",
            "cregen",
            "--topology-reference",
            reference.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Dry run: 2 frame job(s)"));
    assert!(stdout.contains("--gfn 2"));
    assert!(stdout.contains("--opt loose"));
    assert!(stdout.contains("Dry run: isostat would read"));
    assert!(stdout.contains("report would write"));
    assert!(stdout.contains("Isostat mode: cregen"));
    assert!(stdout.contains("Isostat topology reference"));
    assert!(!workdir.exists());
    assert!(!isomers.exists());
    assert!(!cluster.exists());
    assert!(!report.exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_workflow_config_accepts_gaussian_coordinate_input() {
    let dir = temp_dir("cli-workflow-gjf-config");
    fs::write(
        dir.join("molecule.gjf"),
        "#p pm6\n\nWater\n\n0 1\nO 0.0 0.0 0.0\nH 0.0 0.0 0.9\nH 0.8 0.0 -0.3\n\n",
    )
    .unwrap();
    fs::write(
        dir.join("sayuki.toml"),
        "[workflow]\nsource = \"run\"\n\n[run]\ninput = \"molecule.gjf\"\ncommand = \"cp input.xyz result.xyz && echo E=-1.0\"\nresult_xyz = \"result.xyz\"\nenergy_regex = \"E=([-+0-9.]+)\"\nworkdir = \".sayukiclus/gjf\"\n",
    )
    .unwrap();

    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["dev", "workflow", "--config", "sayuki.toml", "--dry-run"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Dry run: 1 frame job"));
    assert!(stdout.contains("frame_000001"));
    let _ = fs::remove_dir_all(dir);
}
#[test]
fn cli_workflow_ase_config_dry_run_prints_bridge_plan_without_side_effects() {
    let dir = temp_dir("cli-workflow-ase-config-dry-run");
    let traj = dir.join("traj.xyz");
    let bridge = dir.join("ase_bridge.sh");
    let config = dir.join("sayuki.toml");
    let isomers = dir.join("ase-isomers.xyz");
    let cluster = dir.join("ase-cluster.xyz");
    let workdir = dir.join("ase-work");
    fs::write(&traj, "1\n0 1\nH 0 0 0\n").unwrap();
    fs::write(&bridge, "cp \"$SAYUKICLUS_INPUT\" \"$SAYUKICLUS_OUTPUT\"\n").unwrap();
    fs::write(
        &config,
        format!(
            "[run]\ninput = \"{}\"\noutput = \"{}\"\nbackend = \"ase\"\ndry_run = true\nworkdir = \"{}\"\n\n[ase]\npython = \"sh\"\nscript = \"{}\"\nresult = \"ase-out.xyz\"\n\n[workflow]\noutput = \"{}\"\n",
            traj.display(),
            isomers.display(),
            workdir.display(),
            bridge.display(),
            cluster.display()
        ),
    )
    .unwrap();

    let output = Command::new(bin())
        .args(["dev", "workflow", "--config", config.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Dry run: 1 frame job(s)"));
    assert!(stdout.contains("SAYUKICLUS_INPUT"));
    assert!(stdout.contains("ase_bridge.sh"));
    assert!(stdout.contains("ase-out.xyz"));
    assert!(stdout.contains(&format!("isostat would read {}", isomers.display())));
    assert!(!workdir.exists());
    assert!(!isomers.exists());
    assert!(!cluster.exists());
    let _ = fs::remove_dir_all(dir);
}
#[test]
fn cli_workflow_sample_config_dry_run_prints_plan_without_side_effects() {
    let dir = temp_dir("cli-workflow-sample-config-dry-run");
    let input = dir.join("input.xyz");
    let sampled = dir.join("workflow-sampled.xyz");
    let cluster = dir.join("cluster.xyz");
    let workdir = dir.join("sample-work");
    let config = dir.join("sayuki.toml");
    fs::write(&input, "1\nE=-1.0\nH 0 0 0\n").unwrap();
    fs::write(
        &config,
        format!(
            "[workflow]\nsource = \"sample\"\noutput = \"{}\"\nsample_output = \"{}\"\n\n[sample]\ninput = \"{}\"\nworkdir = \"{}\"\ndry_run = true\nthreads = 2\n\n[crest]\nbin = \"crest\"\nruntype = \"v3\"\n",
            cluster.display(),
            sampled.display(),
            input.display(),
            workdir.display()
        ),
    )
    .unwrap();

    let output = Command::new(bin())
        .args([
            "dev",
            "workflow",
            "--config",
            config.to_str().unwrap(),
            "--threads",
            "10",
            "--crest-mtd-routes",
            "2",
            "--crest-threads-per-route",
            "5",
            "--collect",
            "both",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Dry run: CREST sampling"));
    assert!(stdout.contains("Workflow source: sample"));
    assert!(stdout.contains("COLLECT both"));
    assert!(stdout.contains("-T 10"));
    assert!(stdout.contains("-nmtd 2"));
    assert!(stdout.contains("SAYUKICLUS_CREST_MTD_ROUTES=2"));
    assert!(stdout.contains("SAYUKICLUS_CREST_THREADS_PER_ROUTE=5"));
    assert!(stdout.contains("SAYUKICLUS_CREST_TOTAL_THREADS=10"));
    assert!(stdout.contains(&format!("isostat would read {}", sampled.display())));
    assert!(!workdir.exists());
    assert!(!sampled.exists());
    assert!(!cluster.exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_workflow_isostat_config_dry_run_prints_plan_without_side_effects() {
    let dir = temp_dir("cli-workflow-isostat-config-dry-run");
    let input = dir.join("free-energy.xyz");
    let cluster = dir.join("cluster.free-energy.xyz");
    let report = dir.join("isostat.free-energy.txt");
    let config = dir.join("final-free-energy.toml");
    fs::write(&input, "1\nG=-1.0\nH 0 0 0\n").unwrap();
    fs::write(
        &config,
        format!(
            "[workflow]\nsource = \"isostat\"\noutput = \"{}\"\nreport = \"{}\"\n\n[isostat]\ninput = \"{}\"\nmode = \"cregen\"\nenergy_key = \"G\"\n",
            cluster.display(),
            report.display(),
            input.display()
        ),
    )
    .unwrap();

    let output = Command::new(bin())
        .args([
            "dev",
            "workflow",
            "--config",
            config.to_str().unwrap(),
            "--dry-run",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Workflow source: isostat"));
    assert!(stdout.contains(&format!("isostat would read {}", input.display())));
    assert!(stdout.contains(&format!("write {}", cluster.display())));
    assert!(stdout.contains("Isostat mode: cregen"));
    assert!(!cluster.exists());
    assert!(!report.exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_workflow_thermo_config_dry_run_does_not_require_input() {
    let dir = temp_dir("cli-workflow-thermo-config-dry-run");
    let config = dir.join("sayuki.toml");
    let input = dir.join("missing-gaussian.xyz");
    let thermo_output = dir.join("isomers.gaussian-thermo.xyz");
    let cluster = dir.join("cluster.gaussian-thermo.xyz");
    fs::write(
        &config,
        format!(
            "[workflow]\nsource = \"thermo\"\noutput = \"{}\"\nisomers_output = \"{}\"\n\n[thermo]\nengine = \"gaussian\"\ninput = \"{}\"\noutput = \"{}\"\nworkdir = \"{}\"\ndry_run = true\n\n[isostat]\nenergy_key = \"G\"\n",
            cluster.display(),
            thermo_output.display(),
            input.display(),
            thermo_output.display(),
            dir.join(".sayukiclus/gaussian-optfreq").display()
        ),
    )
    .unwrap();

    let output = Command::new(bin())
        .args(["dev", "workflow", "--config", config.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Workflow source: thermo"));
    assert!(stdout.contains("Workflow dry run: thermo would read"));
    assert!(stdout.contains("Dry run only; no thermo or isostat output was written."));
    assert!(!thermo_output.exists());
    assert!(!cluster.exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_workflow_isostat_source_sorts_by_configured_energy_key() {
    let dir = temp_dir("cli-workflow-isostat-energy-key");
    let input = dir.join("free-energy.xyz");
    let cluster = dir.join("cluster.free-energy.xyz");
    let report = dir.join("isostat.free-energy.txt");
    let config = dir.join("final-free-energy.toml");
    fs::write(
        &input,
        "1\nE=-10.0 G=-1.0\nH 0 0 0\n1\nE=-9.0 G=-2.0\nH 0 0 0.01\n",
    )
    .unwrap();
    fs::write(
        &config,
        format!(
            "[workflow]\nsource = \"isostat\"\noutput = \"{}\"\nreport = \"{}\"\n\n[isostat]\ninput = \"{}\"\nmode = \"cregen\"\nenergy_key = \"G\"\ngeom_thresh = 10.0\nenergy_thresh = 1000.0\ntop = 1\n",
            cluster.display(),
            report.display(),
            input.display()
        ),
    )
    .unwrap();

    let status = Command::new(bin())
        .args([
            "dev",
            "workflow",
            "--config",
            config.to_str().unwrap(),
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let frames = read_xyz(&cluster, Some(&["G".to_string()])).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(
        frames[0].metadata.get("source_frame").map(String::as_str),
        Some("2")
    );
    let report_text = fs::read_to_string(report).unwrap();
    assert!(report_text.contains("input:"));
    assert!(report_text.contains("clusters: 1"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_workflow_thermo_source_writes_free_energy_then_isostat() {
    let dir = temp_dir("cli-workflow-thermo");
    let outputs = dir.join("outputs");
    let frame_dir = dir.join(".sayukiclus/orca-freq/frame_000001");
    let config = dir.join("final-free-energy.toml");
    let report = outputs.join("isostat.free-energy.txt");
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
    fs::write(
        &config,
        "[workflow]\nsource = \"thermo\"\noutput = \"outputs/cluster.free-energy.xyz\"\nisomers_output = \"outputs/isomers.free-energy.xyz\"\nreport = \"outputs/isostat.free-energy.txt\"\n\n[thermo]\ninput = \"outputs/isomers.orca-freq.xyz\"\noutput = \"outputs/isomers.free-energy.xyz\"\nworkdir = \".sayukiclus/orca-freq\"\n\n[isostat]\nmode = \"cregen\"\nenergy_key = \"G\"\n",
    )
    .unwrap();

    let status = Command::new(bin())
        .current_dir(&dir)
        .args([
            "dev",
            "workflow",
            "--config",
            "final-free-energy.toml",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let keys = vec!["G".to_string()];
    let thermo = read_xyz(outputs.join("isomers.free-energy.xyz"), Some(&keys)).unwrap();
    assert_eq!(thermo.len(), 1);
    assert!(thermo[0].metadata.contains_key("G"));
    let cluster = read_xyz(outputs.join("cluster.free-energy.xyz"), Some(&keys)).unwrap();
    assert_eq!(cluster.len(), 1);
    let report_text = fs::read_to_string(report).unwrap();
    assert!(report_text.contains("[provenance]"));
    assert!(report_text.contains("energy_keys: G"));
    assert!(report_text.contains("observed_energy_keys: G"));
    assert!(report_text.contains("thermo_source: sayukiclus-thermo"));
    assert!(report_text.contains("thermo_engine: orca"));
    assert!(report_text.contains("thermo_model: rrho"));
    assert!(report_text.contains("thermo_temperature_k: 298.15"));
    assert!(report_text.contains("thermo_pressure_atm: 1.000000"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_workflow_runs_batch_then_isostat() {
    let dir = temp_dir("cli-workflow");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let cluster = dir.join("cluster.xyz");
    let workdir = dir.join("work");
    fs::write(&traj, "1\nframe1\nH 0 0 0\n1\nframe2\nH 0 0 0.01\n").unwrap();
    let status = Command::new(bin())
        .args([
            "dev",
            "workflow",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            cluster.to_str().unwrap(),
            "--isomers-output",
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
    assert_eq!(read_xyz(isomers, None).unwrap().len(), 2);
    assert_eq!(read_xyz(cluster, None).unwrap().len(), 1);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_workflow_run_source_passes_frames_and_append() {
    let dir = temp_dir("cli-workflow-run-frames-append");
    let traj = dir.join("traj.xyz");
    let isomers = dir.join("isomers.xyz");
    let cluster = dir.join("cluster.xyz");
    let workdir = dir.join("work");
    fs::write(
        &traj,
        "1\nframe1 E=-1.0\nH 0 0 0\n1\nframe2\nH 0 0 0.1\n1\nframe3\nH 0 0 2\n",
    )
    .unwrap();
    fs::write(&isomers, "1\nexisting E=-10.0\nH 0 0 9\n").unwrap();

    let status = Command::new(bin())
        .args([
            "dev",
            "workflow",
            "-i",
            traj.to_str().unwrap(),
            "-o",
            cluster.to_str().unwrap(),
            "--isomers-output",
            isomers.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--frames",
            "2-3",
            "--append",
            "--command",
            "cp input.xyz result.xyz && echo E=-{index}.0",
            "--result-xyz",
            "result.xyz",
            "--energy-regex",
            r"E=([-+0-9.]+)",
            "--geom-thresh",
            "0.01",
            "--energy-thresh",
            "100",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let frames = read_xyz(&isomers, None).unwrap();
    assert_eq!(frames.len(), 3);
    assert!(frames[0].comment.contains("existing"));
    assert!(frames[1].comment.contains("frame2"));
    assert!(frames[2].comment.contains("frame3"));
    assert_eq!(read_xyz(&cluster, None).unwrap().len(), 3);
    assert!(workdir.join("frame_000002").exists());
    assert!(workdir.join("frame_000003").exists());
    assert!(!workdir.join("frame_000001").exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_workflow_isostat_source_prefers_thermo_energy_by_default() {
    let dir = temp_dir("cli-workflow-isostat-default-thermo-key");
    let input = dir.join("free-energy.xyz");
    let cluster = dir.join("cluster.free-energy.xyz");
    let report = dir.join("isostat.free-energy.txt");
    let config = dir.join("final-free-energy.toml");
    fs::write(
        &input,
        "1\nE=-10.0 G=-1.0 thermo_source=sayukiclus-thermo\nH 0 0 0\n1\nE=-9.0 G=-2.0 thermo_source=sayukiclus-thermo\nH 0 0 0.01\n",
    )
    .unwrap();
    fs::write(
        &config,
        format!(
            "[workflow]\nsource = \"isostat\"\noutput = \"{}\"\nreport = \"{}\"\n\n[isostat]\ninput = \"{}\"\nmode = \"cregen\"\ngeom_thresh = 10.0\nenergy_thresh = 1000.0\ntop = 1\n",
            cluster.display(),
            report.display(),
            input.display()
        ),
    )
    .unwrap();

    let status = Command::new(bin())
        .args([
            "dev",
            "workflow",
            "--config",
            config.to_str().unwrap(),
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let frames = read_xyz(&cluster, Some(&["G".to_string()])).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(
        frames[0].metadata.get("source_frame").map(String::as_str),
        Some("2")
    );
    let report_text = fs::read_to_string(report).unwrap();
    assert!(report_text.contains("energy_keys: G,"));
    assert!(report_text.contains("observed_energy_keys: G"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_workflow_runs_sample_then_isostat() {
    let dir = temp_dir("cli-workflow-sample");
    let input = dir.join("input.xyz");
    let sampled = dir.join("sampled.xyz");
    let cluster = dir.join("cluster.xyz");
    let workdir = dir.join("sample-work");
    fs::write(
        &input,
        "1\nE=-1.000000\nH 0 0 0\n1\nE=-0.999990\nH 0 0 0.01\n",
    )
    .unwrap();
    let status = Command::new(bin())
        .args([
            "dev",
            "workflow",
            "--source",
            "sample",
            "-i",
            input.to_str().unwrap(),
            "--sample-output",
            sampled.to_str().unwrap(),
            "-o",
            cluster.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--crest-bin",
            "sh -c 'cp input.xyz crest_conformers.xyz && echo sample-ok'",
            "--geom-thresh",
            "10",
            "--energy-thresh",
            "10",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(read_xyz(sampled, None).unwrap().len(), 2);
    assert_eq!(read_xyz(cluster, None).unwrap().len(), 1);
    let log = fs::read_to_string(workdir.join("sample.log")).unwrap();
    assert!(log.contains("sample-ok"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_workflow_rejects_bad_topology_reference_before_running_frames() {
    let dir = temp_dir("cli-workflow-bad-reference");
    let input = dir.join("traj.xyz");
    let marker = dir.join("frame-ran");
    fs::write(&input, "1\nframe1\nH 0 0 0\n").unwrap();

    let output = Command::new(bin())
        .args([
            "dev",
            "workflow",
            "-i",
            input.to_str().unwrap(),
            "--command",
            &format!("touch {} && cp input.xyz result.xyz", marker.display()),
            "--result-xyz",
            "result.xyz",
            "--workdir",
            dir.join("work").to_str().unwrap(),
            "-o",
            dir.join("cluster.xyz").to_str().unwrap(),
            "--isomers-output",
            dir.join("isomers.xyz").to_str().unwrap(),
            "--topology-reference",
            dir.join("missing.xyz").to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("not found"));
    assert!(!marker.exists());
    let _ = fs::remove_dir_all(dir);
}
