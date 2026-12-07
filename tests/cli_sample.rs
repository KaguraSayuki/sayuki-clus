mod common;

use common::{bin, temp_dir};
use sayuki_engine::xyz::read_xyz;
use std::fs;
use std::process::Command;

#[test]
fn cli_sample_engine_override_selects_matching_resource_section() {
    let dir = temp_dir("cli-sample-engine-resource-override");
    let input = dir.join("input.xyz");
    let config = dir.join("sayuki.toml");
    let script = dir.join("ase_bridge.sh");
    let workdir = dir.join("sample-work");
    fs::write(&input, "1\nframe1\nH 0 0 0\n").unwrap();
    fs::write(&script, "#!/bin/sh\n").unwrap();
    fs::write(
        &config,
        format!(
            "[resources.crest]\ncores_per_job = 5\n\n[resources.ase_sample]\ncores_per_job = 9\n\n[sample]\ninput = \"{}\"\nengine = \"crest\"\ndry_run = true\nworkdir = \"{}\"\n\n[ase_sample]\npython = \"sh\"\nscript = \"{}\"\n",
            input.display(),
            workdir.display(),
            script.display()
        ),
    )
    .unwrap();

    let output = Command::new(bin())
        .args([
            "dev",
            "sample",
            "--config",
            config.to_str().unwrap(),
            "--engine",
            "ase-md",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Dry run: ASE-MD sampling"));
    assert!(stdout.contains("SAYUKICLUS_THREADS=9"));
    assert!(!workdir.exists());

    let cli_override = Command::new(bin())
        .args([
            "dev",
            "sample",
            "--config",
            config.to_str().unwrap(),
            "--engine",
            "ase-md",
            "--threads",
            "12",
        ])
        .output()
        .unwrap();
    assert!(cli_override.status.success());
    let stdout = String::from_utf8_lossy(&cli_override.stdout);
    assert!(stdout.contains("SAYUKICLUS_THREADS=12"));
    assert!(!stdout.contains("SAYUKICLUS_THREADS=9"));
    assert!(!workdir.exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_sample_keeps_engine_token_when_it_is_another_options_value() {
    let dir = temp_dir("cli-sample-engine-token-value");
    let input = dir.join("input.xyz");
    let workdir = dir.join("sample-work");
    fs::write(&input, "1\nframe1\nH 0 0 0\n").unwrap();

    let output = Command::new(bin())
        .args([
            "dev",
            "sample",
            "--input",
            input.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--crest-args",
            "--engine",
            "--dry-run",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Dry run: CREST sampling"));
    assert!(stdout.contains("--engine"));
    assert!(!workdir.exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_sample_dry_run_prints_plan_without_side_effects() {
    let dir = temp_dir("cli-sample-dry-run");
    let input = dir.join("input.xyz");
    let output = dir.join("sampled.xyz");
    let workdir = dir.join("sample-work");
    fs::write(&input, "1\n0 1\nH 0 0 0\n").unwrap();

    let output_run = Command::new(bin())
        .args([
            "dev",
            "sample",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--dry-run",
            "--threads",
            "4",
            "--crest-mtd-routes",
            "2",
            "--crest-threads-per-route",
            "2",
            "--charge",
            "-1",
            "--uhf",
            "2",
            "--keepdir",
            "--crest-args",
            "--gfn2 --gbsa h2o",
        ])
        .output()
        .unwrap();
    assert!(output_run.status.success());
    let stdout = String::from_utf8_lossy(&output_run.stdout);
    assert!(stdout.contains("Dry run: CREST sampling"));
    assert!(stdout.contains("-T 4"));
    assert!(stdout.contains("-nmtd 2"));
    assert!(stdout.contains("SAYUKICLUS_CREST_MTD_ROUTES=2"));
    assert!(stdout.contains("SAYUKICLUS_CREST_THREADS_PER_ROUTE=2"));
    assert!(stdout.contains("SAYUKICLUS_CREST_TOTAL_THREADS=4"));
    assert!(stdout.contains("--chrg -1"));
    assert!(stdout.contains("--uhf 2"));
    assert!(stdout.contains("--keepdir"));
    assert!(stdout.contains("--gfn2 --gbsa h2o"));
    assert!(!workdir.exists());
    assert!(!output.exists());
    let _ = fs::remove_dir_all(dir);
}
// crest_rotamers.xyz writes the energy, the Boltzmann weight, and `!` followed by
// the origin of the structure (empty in CREST 3, `MTD3` and the like in CREST 2).
// Collection must turn that into an explicit E label, as it does for the bare
// number in crest_conformers.xyz, so isostat can read the collected file.
#[test]
fn cli_sample_preserves_crest_rotamer_energy_for_isostat() {
    let dir = temp_dir("cli-sample-rotamers");
    let input = dir.join("input.xyz");
    let output = dir.join("sampled.xyz");
    let cluster = dir.join("cluster.xyz");
    let workdir = dir.join("sample-work");
    fs::write(
        &input,
        "1\n  -1.0000000000000000        5.0000000000000000E-001 !\nH 0 0 0\n\
         1\n  -0.99000000   0.50000000 !MTD3\nH 0 0 1.5\n",
    )
    .unwrap();

    let status = Command::new(bin())
        .args([
            "dev",
            "sample",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--crest-bin",
            "sh -c 'cp input.xyz crest_rotamers.xyz'",
            "--collect",
            "rotamers",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let frames = read_xyz(&output, None).unwrap();
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[0].energy_hartree, Some(-1.0));
    assert_eq!(frames[1].energy_hartree, Some(-0.99));
    assert_eq!(
        frames[1].metadata.get("E").map(String::as_str),
        Some("-0.990000000000")
    );
    assert_eq!(
        frames[1]
            .metadata
            .get("original_comment")
            .map(String::as_str),
        Some("-0.99000000   0.50000000 !MTD3")
    );

    for xyz in [&input, &output] {
        let isostat = Command::new(bin())
            .args([
                "isostat",
                "-i",
                xyz.to_str().unwrap(),
                "-o",
                cluster.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(
            isostat.status.success(),
            "{}",
            String::from_utf8_lossy(&isostat.stderr)
        );
        assert_eq!(read_xyz(&cluster, None).unwrap().len(), 2);
    }
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_sample_preserves_numeric_crest_energy_for_isostat() {
    let dir = temp_dir("cli-sample");
    let input = dir.join("input.xyz");
    let output = dir.join("sampled.xyz");
    let cluster = dir.join("cluster.xyz");
    let workdir = dir.join("sample-work");
    fs::write(&input, "1\n-1.0\nH 0 0 0\n").unwrap();

    let status = Command::new(bin())
        .args([
            "dev",
            "sample",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--crest-bin",
            "sh -c 'cp input.xyz crest_conformers.xyz && echo crest-ok'",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let frames = read_xyz(&output, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].energy_hartree, Some(-1.0));
    assert!(frames[0].comment.contains("E=-1.000000000000"));
    assert!(frames[0].comment.contains("original_comment=-1.0"));
    assert_eq!(
        frames[0].metadata.get("E").map(String::as_str),
        Some("-1.000000000000")
    );
    assert_eq!(
        frames[0].metadata.get("sample_engine").map(String::as_str),
        Some("crest")
    );
    assert_eq!(
        frames[0].metadata.get("sample_stride").map(String::as_str),
        Some("1")
    );
    assert_eq!(
        frames[0]
            .metadata
            .get("original_comment")
            .map(String::as_str),
        Some("-1.0")
    );
    let log = fs::read_to_string(workdir.join("sample.log")).unwrap();
    assert!(log.contains("crest-ok"));

    let isostat = Command::new(bin())
        .args([
            "isostat",
            "-i",
            output.to_str().unwrap(),
            "-o",
            cluster.to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(isostat.success());
    assert_eq!(read_xyz(&cluster, None).unwrap().len(), 1);

    let resumed = Command::new(bin())
        .args([
            "dev",
            "sample",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--crest-bin",
            "sh -c 'exit 7'",
            "--resume",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(resumed.success());
    assert_eq!(read_xyz(&output, None).unwrap().len(), 1);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_sample_normalizes_gaussian_input_to_workdir_xyz() {
    let dir = temp_dir("cli-sample-gjf-input");
    let input = dir.join("molecule.gjf");
    let output = dir.join("sampled.xyz");
    let workdir = dir.join("sample-work");
    fs::write(
        &input,
        "#p pm6\n\nSample\n\n0 1\nC 0.0 0.0 0.0\nH 0.0 0.0 1.0\nH 1.0 0.0 0.0\nH 0.0 1.0 0.0\n\n",
    )
    .unwrap();

    let status = Command::new(bin())
        .args([
            "dev",
            "sample",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--crest-bin",
            "sh -c 'test -f input.xyz && cp input.xyz crest_conformers.xyz && echo normalized-ok' sh",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let frames = read_xyz(&output, None).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].atom_count(), 4);
    let copied = fs::read_to_string(workdir.join("input.xyz")).unwrap();
    assert!(copied.contains("source_format=gjf"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_sample_crest_applies_multiline_setup() {
    let dir = temp_dir("cli-sample-crest-setup");
    let input = dir.join("input.xyz");
    let output = dir.join("sampled.xyz");
    let workdir = dir.join("sample-work");
    let config = dir.join("crest.toml");
    fs::write(&input, "1\nE=-1.0\nH 0 0 0\n").unwrap();
    fs::write(
        &config,
        format!(
            "[sample]\ninput = \"{}\"\noutput = \"{}\"\nworkdir = \"{}\"\nsetup = '''\nexport SAYUKI_SAMPLE_ROOT=/opt/sample\n'''\n\n[crest]\nsetup = '''\nexport CREST_HOME=/opt/fake-crest\n'''\nbin = \"sh -c 'test \\\"$SAYUKI_SAMPLE_ROOT\\\" = /opt/sample && test \\\"$CREST_HOME\\\" = /opt/fake-crest && cp input.xyz crest_conformers.xyz && echo CREST_HOME=$CREST_HOME' sh\"\n",
            input.display(),
            output.display(),
            workdir.display()
        ),
    )
    .unwrap();

    let status = Command::new(bin())
        .args(["dev", "sample", "--config", config.to_str().unwrap(), "-q"])
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(read_xyz(&output, None).unwrap().len(), 1);
    let log = fs::read_to_string(workdir.join("sample.log")).unwrap();
    assert!(log.contains("CREST_HOME=/opt/fake-crest"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_sample_collects_both_conformers_and_rotamers() {
    let dir = temp_dir("cli-sample-both");
    let input = dir.join("input.xyz");
    let output = dir.join("sampled.xyz");
    let conformers = dir.join("sampled.conformers.xyz");
    let rotamers = dir.join("sampled.rotamers.xyz");
    let workdir = dir.join("sample-work");
    fs::write(&input, "1\nE=-1.0\nH 0 0 0\n").unwrap();

    let status = Command::new(bin())
        .args([
            "dev",
            "sample",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--crest-bin",
            "sh -c 'printf \"1\\nE=-1.0\\nH 0 0 0\\n\" > crest_conformers.xyz && printf \"1\\nE=-0.9\\nH 0 0 1\\n\" > crest_rotamers.xyz'",
            "--collect",
            "both",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(read_xyz(&output, None).unwrap().len(), 2);
    let conformer_frames = read_xyz(&conformers, None).unwrap();
    let rotamer_frames = read_xyz(&rotamers, None).unwrap();
    assert_eq!(conformer_frames.len(), 1);
    assert_eq!(rotamer_frames.len(), 1);
    assert_eq!(conformer_frames[0].energy_hartree, Some(-1.0));
    assert_eq!(rotamer_frames[0].energy_hartree, Some(-0.9));
    let _ = fs::remove_dir_all(dir);
}
#[test]
fn cli_sample_config_dry_run_applies_crest_sections_and_cli_overrides() {
    let dir = temp_dir("cli-sample-config-dry-run");
    let input = dir.join("input.xyz");
    let output = dir.join("sampled.xyz");
    let conformers = dir.join("conf.xyz");
    let rotamers = dir.join("rot.xyz");
    let workdir = dir.join("sample-work");
    let config = dir.join("sayuki.toml");
    let crest_input = dir.join("crest.toml");
    let constraints = dir.join("constraints.inp");
    fs::write(&input, "1\n0 1\nH 0 0 0\n").unwrap();
    fs::write(&crest_input, "[calculation]\n").unwrap();
    fs::write(&constraints, "$constrain\n$end\n").unwrap();
    fs::write(
        &config,
        format!(
            "[sample]\ninput = \"{}\"\noutput = \"{}\"\nconformers_output = \"{}\"\nrotamers_output = \"{}\"\nworkdir = \"{}\"\nthreads = 2\ncollect = \"both\"\ndry_run = true\n\n[crest]\nbin = \"crest\"\nargs = \"--gfn2\"\ninput = \"{}\"\ncinp = \"{}\"\nfix_atoms = \"1\"\nconstrain_atoms = \"2\"\nforce_constant = 0.5\nwall = \"auto\"\ncma = true\nruntype = \"v4\"\n",
            input.display(),
            output.display(),
            conformers.display(),
            rotamers.display(),
            workdir.display(),
            crest_input.display(),
            constraints.display()
        ),
    )
    .unwrap();

    let output_run = Command::new(bin())
        .args([
            "dev",
            "sample",
            "--config",
            config.to_str().unwrap(),
            "--threads",
            "6",
        ])
        .output()
        .unwrap();
    assert!(output_run.status.success());
    let stdout = String::from_utf8_lossy(&output_run.stdout);
    assert!(stdout.contains("Dry run: CREST sampling"));
    assert!(stdout.contains("CREST_INPUT"));
    assert!(stdout.contains("CREST_CINP"));
    assert!(stdout.contains("CREST_CINP_HELPER"));
    assert!(stdout.contains("RUNTYPE v4"));
    assert!(stdout.contains("COLLECT both"));
    assert!(stdout.contains("SPLIT_OUTPUTS"));
    assert!(stdout.contains(&format!("conformers={}", conformers.display())));
    assert!(stdout.contains(&format!("rotamers={}", rotamers.display())));
    assert!(stdout.contains("--v4"));
    assert!(stdout.contains("-T 6"));
    assert!(stdout.contains("--input crest-input.toml"));
    assert!(stdout.contains("--cinp crest-constraints.inp"));
    assert!(stdout.contains("--gfn2"));
    assert!(!workdir.exists());
    assert!(!output.exists());
    assert!(!conformers.exists());
    assert!(!rotamers.exists());
    let _ = fs::remove_dir_all(dir);
}
#[test]
fn cli_sample_copies_crest_input_and_constraints() {
    let dir = temp_dir("cli-sample-copy-inputs");
    let input = dir.join("input.xyz");
    let output = dir.join("sampled.xyz");
    let workdir = dir.join("sample-work");
    let crest_input = dir.join("crest.toml");
    let constraints = dir.join("constraints.inp");
    fs::write(&input, "1\nE=-1.0\nH 0 0 0\n").unwrap();
    fs::write(&crest_input, "[calculation]\n").unwrap();
    fs::write(&constraints, "$constrain\n$end\n").unwrap();

    let status = Command::new(bin())
        .args([
            "dev",
            "sample",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--crest-input",
            crest_input.to_str().unwrap(),
            "--crest-cinp",
            constraints.to_str().unwrap(),
            "--crest-runtype",
            "nci",
            "--crest-bin",
            "sh -c 'test -f crest-input.toml && test -f crest-constraints.inp && cp input.xyz crest_conformers.xyz'",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    assert!(workdir.join("crest-input.toml").exists());
    assert!(workdir.join("crest-constraints.inp").exists());
    let log = fs::read_to_string(workdir.join("sample.log")).unwrap();
    assert_eq!(log, "");
    assert_eq!(read_xyz(&output, None).unwrap().len(), 1);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_sample_generates_crest_constraint_helper() {
    let dir = temp_dir("cli-sample-generated-constraints");
    let input = dir.join("input.xyz");
    let output = dir.join("sampled.xyz");
    let workdir = dir.join("sample-work");
    let constraints = dir.join("base-constraints.inp");
    fs::write(&input, "4\nE=-1.0\nC 0 0 0\nH 1 0 0\nH 0 1 0\nH 0 0 1\n").unwrap();
    fs::write(&constraints, "$comment\n   base=true\n$end\n").unwrap();

    let status = Command::new(bin())
        .args([
            "dev",
            "sample",
            "-i",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--workdir",
            workdir.to_str().unwrap(),
            "--crest-cinp",
            constraints.to_str().unwrap(),
            "--crest-fix-atoms",
            "1-2",
            "--crest-constrain-atoms",
            "3,4",
            "--crest-force-constant",
            "0.7",
            "--crest-wall",
            "auto",
            "--crest-cma",
            "--crest-bin",
            "sh -c 'test -f crest-constraints.inp && cp input.xyz crest_conformers.xyz'",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let generated = fs::read_to_string(workdir.join("crest-constraints.inp")).unwrap();
    assert!(generated.contains("$comment"));
    assert!(generated.contains("$fix\n   atoms: 1,2\n$end"));
    assert!(generated.contains("$constrain\n   force constant=0.7\n   atoms: 3,4\n$end"));
    assert!(generated.contains("$wall\n   potential=logfermi\n   sphere: auto, all\n$end"));
    assert!(generated.contains("$cma\n$end"));
    assert_eq!(read_xyz(&output, None).unwrap().len(), 1);
    let _ = fs::remove_dir_all(dir);
}
