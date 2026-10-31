mod common;

use common::{bin, path_with_stub_programs, temp_dir};
use std::fs;
use std::process::Command;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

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
    // Following the printed steps in order has to reach `final`.
    let steps = [
        "sayukiclus go crest",
        "sayukiclus submit gaussian-optfreq",
        "sayukiclus collect gaussian-optfreq",
        "sayukiclus submit orca-final-sp",
        "sayukiclus collect orca-final-sp",
        "sayukiclus final",
    ];
    let positions = steps
        .iter()
        .map(|step| stdout.find(step).unwrap())
        .collect::<Vec<_>>();
    assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(project.join("sayuki.project.toml").exists());

    fs::write(project.join("input.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();
    let check = Command::new(bin())
        .current_dir(&project)
        .env("MODULESHOME", "/usr/share/modules")
        .env(
            "PATH",
            path_with_stub_programs(&dir, &["crest", "g16", "orca", "sbatch"]),
        )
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
    assert!(status_stdout.contains("STAGE COMMAND SCHED JOB QUEUE FRAMES OUTPUT NEXT"));
    assert!(status_stdout.contains("crest                  workflow"));
    assert!(status_stdout.contains("gaussian-optfreq       workflow"));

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
fn cli_production_skipped_stage_names_the_stage_to_run() {
    let dir = temp_dir("cli-production-skipped-stage");
    let project = dir.join("job");
    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["new", "job"])
        .output()
        .unwrap();
    assert!(output.status.success());
    fs::write(project.join("input.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();

    let submit = Command::new(bin())
        .current_dir(&project)
        .args(["submit", "gaussian-optfreq"])
        .output()
        .unwrap();
    assert!(!submit.status.success());
    let stderr = String::from_utf8_lossy(&submit.stderr);
    assert!(stderr.contains("which stage crest writes"));
    assert!(stderr.contains("run 'sayukiclus go crest' first"));

    let finish = Command::new(bin())
        .current_dir(&project)
        .arg("final")
        .output()
        .unwrap();
    assert!(!finish.status.success());
    let stderr = String::from_utf8_lossy(&finish.stderr);
    assert!(stderr.contains(
        "run 'sayukiclus submit gaussian-optfreq' and 'sayukiclus collect gaussian-optfreq' first"
    ));

    // Review stays possible before the earlier stages have run.
    let preview = Command::new(bin())
        .current_dir(&project)
        .args(["final", "--dry-run"])
        .output()
        .unwrap();
    assert!(preview.status.success());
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

#[test]
fn cli_production_status_summarizes_mixed_run_stage_frames() {
    let dir = temp_dir("cli-production-status-summary");
    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"status-smoke\"\n\n[stage.fake]\norder = 10\ncommand = \"workflow\"\nconfig = \"fake.toml\"\nsummary = \"fake status stage\"\nscheduler = \"slurm\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("fake.toml"),
        "[workflow]\nsource = \"run\"\nensemble_output = \"isomers.xyz\"\noutput = \"cluster.xyz\"\n\n[run]\ninput = \"traj.xyz\"\noutput = \"isomers.xyz\"\ncommand = \"true\"\nresult_xyz = \"result.xyz\"\nworkdir = \".sayukiclus/fake\"\n\n[scheduler]\nkind = \"slurm\"\n",
    )
    .unwrap();
    fs::write(dir.join("traj.xyz"), "1\nframe1\nH 0 0 0\n").unwrap();
    let workdir = dir.join(".sayukiclus/fake");
    fs::create_dir_all(&workdir).unwrap();
    fs::write(workdir.join("ok.xyz"), "1\n\nH 0 0 0\n").unwrap();
    fs::write(
        workdir.join("manifest.json"),
        format!(
            "[\n  {{\"index\":1,\"workdir\":\"{}\",\"command\":\"true\",\"status\":0,\"result_xyz\":\"{}\",\"reused\":false,\"charge\":0,\"multiplicity\":1,\"uhf\":0}},\n  {{\"index\":2,\"workdir\":\"{}\",\"command\":\"false\",\"status\":1,\"result_xyz\":null,\"reused\":false,\"charge\":0,\"multiplicity\":1,\"uhf\":0}},\n  {{\"index\":3,\"workdir\":\"{}\",\"command\":\"wait\",\"status\":-101,\"result_xyz\":null,\"reused\":false,\"charge\":0,\"multiplicity\":1,\"uhf\":0}},\n  {{\"index\":4,\"workdir\":\"{}\",\"command\":\"queued\",\"status\":-100,\"result_xyz\":null,\"reused\":false,\"charge\":0,\"multiplicity\":1,\"uhf\":0}},\n  {{\"index\":5,\"workdir\":\"{}\",\"command\":\"cancel\",\"status\":130,\"result_xyz\":null,\"reused\":false,\"charge\":0,\"multiplicity\":1,\"uhf\":0}},\n  {{\"index\":6,\"workdir\":\"{}\",\"command\":\"lost\",\"status\":124,\"result_xyz\":null,\"reused\":false,\"charge\":0,\"multiplicity\":1,\"uhf\":0}},\n  {{\"index\":7,\"workdir\":\"{}\",\"command\":\"missing\",\"status\":0,\"result_xyz\":\"{}\",\"reused\":false,\"charge\":0,\"multiplicity\":1,\"uhf\":0}}\n]\n",
            workdir.join("frame_000001").display(),
            workdir.join("ok.xyz").display(),
            workdir.join("frame_000002").display(),
            workdir.join("frame_000003").display(),
            workdir.join("frame_000004").display(),
            workdir.join("frame_000005").display(),
            workdir.join("frame_000006").display(),
            workdir.join("frame_000007").display(),
            workdir.join("missing.xyz").display()
        ),
    )
    .unwrap();
    fs::write(
        workdir.join("scheduler.json"),
        "{\n  \"scheduler\":\"slurm\",\n  \"mode\":\"array\",\n  \"frame_count\":7,\n  \"job_id\":\"4242\"\n}\n",
    )
    .unwrap();
    let fake_bin_dir = dir.join("bin");
    fs::create_dir_all(&fake_bin_dir).unwrap();
    let marker = dir.join("squeue-called");
    let fake_squeue = fake_bin_dir.join("squeue");
    fs::write(
        &fake_squeue,
        format!(
            "#!/bin/sh\necho called > \"{}\"\necho RUNNING\n",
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

    let status = Command::new(bin())
        .current_dir(&dir)
        .env("PATH", &path)
        .arg("status")
        .output()
        .unwrap();
    assert!(status.status.success());
    let stdout = String::from_utf8_lossy(&status.stdout);
    assert!(stdout.contains("fake                   workflow"));
    assert!(stdout.contains("slurm   4242"));
    assert!(stdout.contains("running"));
    assert!(
        stdout.contains("ok=2/7,failed=1,running=1,pending=1,cancelled=1,lost=1,missing-result=1")
    );
    assert!(stdout.contains("missing  retry"));
    assert!(marker.exists());

    fs::remove_file(&marker).unwrap();
    let offline = Command::new(bin())
        .current_dir(&dir)
        .env("PATH", &path)
        .args(["status", "--no-query"])
        .output()
        .unwrap();
    assert!(offline.status.success());
    assert!(!marker.exists());
    let offline_stdout = String::from_utf8_lossy(&offline.stdout);
    let fake_line = offline_stdout
        .lines()
        .find(|line| line.starts_with("fake "))
        .unwrap();
    assert!(fake_line.contains(" 4242 "));
    assert!(!fake_line.contains(" running "));

    let stage_status = Command::new(bin())
        .current_dir(&dir)
        .args(["stage", "status", "fake", "--no-query"])
        .output()
        .unwrap();
    assert!(stage_status.status.success());
    let stage_stdout = String::from_utf8_lossy(&stage_status.stdout);
    assert!(stage_stdout.contains("Scheduler: slurm  Job: 4242  Queue: -"));
    assert!(stage_stdout.contains("    1 ok"));
    assert!(stage_stdout.contains("    2 failed"));
    assert!(stage_stdout.contains("    3 running"));
    assert!(stage_stdout.contains("    4 pending"));
    assert!(stage_stdout.contains("    5 cancelled"));
    assert!(stage_stdout.contains("    6 lost"));
    let _ = fs::remove_dir_all(dir);
}
