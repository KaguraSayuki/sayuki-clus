mod common;

use common::{bin, temp_dir};
use sayuki_engine::xyz::read_xyz;
use std::fs;
use std::process::Command;

#[test]
fn cli_sample_ase_md_collects_fake_sampler_output() {
    let dir = temp_dir("cli-sample-ase-md");
    let input = dir.join("input.xyz");
    let output = dir.join("sampled.xyz");
    let workdir = dir.join("sample-work");
    let script = dir.join("ase_sampler.sh");
    fs::write(&input, "1\n0 1\nH 0 0 0\n").unwrap();
    fs::write(
        &script,
        "test \"$SAYUKICLUS_ENGINE\" = ase-md\n\
         test \"$SAYUKICLUS_INPUT\" = input.xyz\n\
         test \"$SAYUKICLUS_OUTPUT\" = nested/ase_sampled.xyz\n\
         test \"$SAYUKICLUS_TEMPERATURE_K\" = 310.000000\n\
         test \"$SAYUKICLUS_TIMESTEP_FS\" = 0.500000\n\
         test \"$SAYUKICLUS_FRICTION\" = 0.010000\n\
         test \"$SAYUKICLUS_MODEL\" = mace-small\n\
         test \"$SAYUKICLUS_SEED\" = 7\n\
         test \"$SAYUKICLUS_DEVICE\" = cpu\n\
         mkdir -p nested\n\
         printf '1\\nE=-1.000000\\nH 0 0 0\\n1\\nE=-0.999000\\nH 0 0 0.25\\n1\\nE=-0.998000\\nH 0 0 0.50\\n1\\nE=-0.997000\\nH 0 0 0.75\\n' > \"$SAYUKICLUS_OUTPUT\"\n\
         echo \"ASE_SAMPLE threads=$SAYUKICLUS_THREADS charge=$SAYUKICLUS_CHARGE uhf=$SAYUKICLUS_UHF\"\n",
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
            "--engine",
            "ase-md",
            "--ase-python",
            "sh",
            "--ase-script",
            script.to_str().unwrap(),
            "--ase-output",
            "nested/ase_sampled.xyz",
            "--sample-stride",
            "2",
            "--ase-temperature",
            "310",
            "--ase-timestep",
            "0.5",
            "--ase-friction",
            "0.01",
            "--ase-model",
            "mace-small",
            "--ase-seed",
            "7",
            "--ase-device",
            "cpu",
            "--workdir",
            workdir.to_str().unwrap(),
            "--threads",
            "3",
            "--charge",
            "-1",
            "--uhf",
            "2",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let frames = read_xyz(&output, None).unwrap();
    assert_eq!(frames.len(), 2);
    assert!(frames[0].comment.contains("sample_engine=ase-md"));
    assert!(frames[0].comment.contains("sample_stride=2"));
    assert!(frames[0]
        .comment
        .contains("sample_temperature_K=310.000000"));
    assert!(frames[0].comment.contains("sample_timestep_fs=0.500000"));
    assert!(frames[0].comment.contains("sample_friction=0.010000"));
    assert!(frames[0].comment.contains("sample_model=mace-small"));
    assert!(frames[0].comment.contains("sample_seed=7"));
    assert!(frames[0].comment.contains("sample_device=cpu"));
    assert_eq!(
        frames[1].metadata.get("E").map(String::as_str),
        Some("-0.998000")
    );
    assert!(workdir.join("ase_sampler.sh").exists());
    let log = fs::read_to_string(workdir.join("sample.log")).unwrap();
    assert!(log.contains("ASE_SAMPLE threads=3 charge=-1 uhf=2"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_sample_ase_md_dry_run_uses_config() {
    let dir = temp_dir("cli-sample-ase-md-config");
    let input = dir.join("input.xyz");
    let output = dir.join("sampled.xyz");
    let workdir = dir.join("sample-work");
    let script = dir.join("ase_sampler.sh");
    let config = dir.join("sayuki.toml");
    fs::write(&input, "1\n0 1\nH 0 0 0\n").unwrap();
    fs::write(&script, "echo dry\n").unwrap();
    fs::write(
        &config,
        format!(
            "[sample]\ninput = \"{}\"\noutput = \"{}\"\nengine = \"ase-md\"\ndry_run = true\nworkdir = \"{}\"\nthreads = 2\nsample_stride = 3\n\n[ase]\nsetup = '''\nsource /opt/miniconda/etc/profile.d/conda.sh\n'''\n\n[ase_sample]\nsetup = '''\nconda activate ase-cpu\n'''\npython = \"sh\"\nscript = \"{}\"\noutput = \"generated/ase sampled.xyz\"\nargs = \"--nsteps 5\"\ntemperature = 298.15\ntimestep = 1.0\nfriction = 0.02\nmodel = \"mace-test\"\nseed = 11\ndevice = \"cpu\"\n",
            input.display(),
            output.display(),
            workdir.display(),
            script.display()
        ),
    )
    .unwrap();

    let output_run = Command::new(bin())
        .args(["dev", "sample", "--config", config.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(output_run.status.success());
    let stdout = String::from_utf8_lossy(&output_run.stdout);
    assert!(stdout.contains("Dry run: ASE-MD sampling"));
    assert!(stdout.contains("ASE_SCRIPT"));
    assert!(stdout.contains("RUNTYPE n/a"));
    assert!(stdout.contains("SAMPLE_STRIDE 3"));
    assert!(stdout.contains("source /opt/miniconda/etc/profile.d/conda.sh"));
    assert!(stdout.contains("conda activate ase-cpu"));
    assert!(stdout.contains("SAYUKICLUS_OUTPUT='generated/ase sampled.xyz'"));
    assert!(stdout.contains("SAYUKICLUS_TEMPERATURE_K=298.150000"));
    assert!(stdout.contains("SAYUKICLUS_TIMESTEP_FS=1.000000"));
    assert!(stdout.contains("SAYUKICLUS_FRICTION=0.020000"));
    assert!(stdout.contains("SAYUKICLUS_MODEL=mace-test"));
    assert!(stdout.contains("SAYUKICLUS_SEED=11"));
    assert!(stdout.contains("SAYUKICLUS_DEVICE=cpu"));
    assert!(stdout.contains("--nsteps 5"));
    assert!(!workdir.exists());
    assert!(!output.exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_workflow_runs_ase_md_sample_then_isostat() {
    let dir = temp_dir("cli-workflow-ase-md");
    let input = dir.join("input.xyz");
    let sampled = dir.join("sampled.xyz");
    let cluster = dir.join("cluster.xyz");
    let workdir = dir.join("sample-work");
    let script = dir.join("ase_sampler.sh");
    fs::write(&input, "2\n0 1\nH 0 0 0\nH 0 0 1\n").unwrap();
    fs::write(
        &script,
        "printf '2\\nE=-1.000000\\nH 0 0 0\\nH 0 0 1\\n2\\nE=-0.999990\\nH 0 0 0\\nH 0 0 2\\n' > \"$SAYUKICLUS_OUTPUT\"\n",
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
            "--engine",
            "ase-md",
            "--ase-python",
            "sh",
            "--ase-script",
            script.to_str().unwrap(),
            "--energy-thresh",
            "100",
            "-q",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(read_xyz(&sampled, None).unwrap().len(), 2);
    assert_eq!(read_xyz(&cluster, None).unwrap().len(), 2);
    let _ = fs::remove_dir_all(dir);
}
