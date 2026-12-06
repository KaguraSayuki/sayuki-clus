mod common;

use common::{bin, temp_dir};
use sayuki_engine::xyz::read_xyz;
use std::fs;
use std::process::Command;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

#[test]
fn cli_stage_rejects_action_specific_options_before_running() {
    let dir = temp_dir("cli-stage-action-options");
    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"action-option-guard\"\n\n[stage.guarded]\norder = 10\ncommand = \"workflow\"\nconfig = \"guarded.toml\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("guarded.toml"),
        "[workflow]\nsource = \"run\"\nisomers_output = \"isomers.xyz\"\noutput = \"cluster.xyz\"\n\n[run]\ninput = \"traj.xyz\"\noutput = \"isomers.xyz\"\ncommand = \"touch executed.marker; cp input.xyz result.xyz; echo E=-1.0\"\nresult_xyz = \"result.xyz\"\nenergy_regex = \"E=([-+0-9.]+)\"\nworkdir = \".sayukiclus/guarded\"\n\n[isostat]\nenergy_key = \"E\"\n",
    )
    .unwrap();
    fs::write(dir.join("traj.xyz"), "1\nframe1\nH 0 0 0\n").unwrap();

    let go = Command::new(bin())
        .current_dir(&dir)
        .args(["go", "guarded", "--dry-run"])
        .output()
        .unwrap();
    assert!(!go.status.success());
    let go_stderr = String::from_utf8_lossy(&go.stderr);
    assert!(go_stderr.contains("--dry-run is not valid with stage run"));
    assert!(go_stderr.contains("use `sayukiclus plan <stage>`"));
    assert!(!dir.join(".sayukiclus/guarded").exists());

    // Every recognized stage-only flag must be rejected before dispatch when
    // it belongs to another action. Values are included for value-taking flags
    // to ensure the parser does not consume and silently ignore them.
    let invalid_run_options = [
        ("--no-query", None),
        ("--path-only", None),
        ("--lines", Some("10")),
        ("--force", None),
        ("--dry-run", None),
        ("--preview", None),
        ("--include-active", None),
        ("--status", Some("failed")),
        ("--statuses", Some("failed")),
        ("--failed", None),
        ("--cancelled", None),
        ("--canceled", None),
        ("--lost", None),
        ("--missing-result", None),
        ("--missing", None),
        ("--ok", None),
        ("--done", None),
        ("--all", None),
        ("--bad", None),
        ("--abnormal", None),
        ("--archive-dir", Some("archive")),
        ("--older-than", Some("1")),
        ("--frame", Some("1")),
        ("--frames", Some("1-2")),
    ];
    for (option, value) in invalid_run_options {
        let mut args = vec![
            "stage".to_string(),
            "run".to_string(),
            "guarded".to_string(),
            option.to_string(),
        ];
        if let Some(value) = value {
            args.push(value.to_string());
        }
        let output = Command::new(bin())
            .current_dir(&dir)
            .args(&args)
            .output()
            .unwrap();
        assert!(
            !output.status.success(),
            "{option} unexpectedly allowed stage execution"
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains(&format!("{option} is not valid with stage run")),
            "unexpected error for {option}: {stderr}"
        );
        if matches!(option, "--dry-run" | "--preview") {
            assert!(stderr.contains("use `sayukiclus plan <stage>`"));
        }
        assert!(!dir.join(".sayukiclus/guarded").exists());
    }

    let clean_archive_dir = Command::new(bin())
        .current_dir(&dir)
        .args(["stage", "clean", "guarded", "--archive-dir", "archive"])
        .output()
        .unwrap();
    assert!(!clean_archive_dir.status.success());
    assert!(String::from_utf8_lossy(&clean_archive_dir.stderr)
        .contains("--archive-dir is not valid with stage clean"));
    assert!(!dir.join(".sayukiclus/guarded").exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_stage_lists_dry_runs_and_runs_project_stages() {
    let dir = temp_dir("cli-stage-project");
    let project = dir.join("dopamine-job");
    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["project", "init", "lab-gaussian-orca", "-o", "dopamine-job"])
        .output()
        .unwrap();
    assert!(output.status.success());

    let list = Command::new(bin())
        .current_dir(&project)
        .args(["stage", "list"])
        .output()
        .unwrap();
    assert!(list.status.success());
    let list_stdout = String::from_utf8_lossy(&list.stdout);
    assert!(list_stdout.contains("crest 00-crest-100c.toml workflow"));
    assert!(list_stdout.contains("gaussian-optfreq 01-gaussian-optfreq.toml workflow slurm"));
    assert!(list_stdout.contains("final-isostat 05-final-isostat.toml isostat"));

    fs::write(project.join("input.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();
    let dry_run = Command::new(bin())
        .current_dir(&dir)
        .args([
            "stage",
            "dry-run",
            "crest",
            "--project",
            "dopamine-job/sayuki.project.toml",
        ])
        .output()
        .unwrap();
    assert!(dry_run.status.success());
    let dry_stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(dry_stdout.contains("Stage crest: workflow --config 00-crest-100c.toml"));
    assert!(dry_stdout.contains("CREST_INPUT templates/crest-imtd-gc-100c.toml"));

    let final_dry_run = Command::new(bin())
        .current_dir(&project)
        .args(["stage", "dry-run", "final"])
        .output()
        .unwrap();
    assert!(final_dry_run.status.success());
    let final_dry_stdout = String::from_utf8_lossy(&final_dry_run.stdout);
    assert!(final_dry_stdout
        .contains("Stage chain final: gaussian-thermo -> combine-free-energy -> final-isostat"));
    assert!(final_dry_stdout
        .contains("Stage gaussian-thermo: workflow --config 03-gaussian-thermo.toml"));
    assert!(final_dry_stdout.contains(
        "Stage combine-free-energy: thermo combine --config 04-combine-free-energy.toml"
    ));
    assert!(
        final_dry_stdout.contains("Stage final-isostat: isostat --config 05-final-isostat.toml")
    );

    fs::create_dir_all(project.join("outputs")).unwrap();
    fs::write(
        project.join("outputs/isomers.final-free-energy.xyz"),
        "1\nG=-100.0 thermo_source=sp-thermo-combine\nH 0 0 0\n",
    )
    .unwrap();
    let run = Command::new(bin())
        .current_dir(&project)
        .args(["stage", "run", "final-isostat"])
        .output()
        .unwrap();
    assert!(run.status.success());
    let run_stdout = String::from_utf8_lossy(&run.stdout);
    assert!(run_stdout.contains("Stage final-isostat: isostat --config 05-final-isostat.toml"));
    assert!(project
        .join("outputs/cluster.final-free-energy.xyz")
        .exists());
    assert!(project
        .join("outputs/isostat.final-free-energy.txt")
        .exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_stage_noninteractive_suggests_coordinate_candidate() {
    let dir = temp_dir("cli-stage-input-candidate");
    let project = dir.join("candidate-job");
    let output = Command::new(bin())
        .current_dir(&dir)
        .args(["project", "init", "lab-quick", "-o", "candidate-job"])
        .output()
        .unwrap();
    assert!(output.status.success());
    fs::write(
        project.join("molecule.gjf"),
        "#p pm6\n\nM\n\n0 1\nH 0.0 0.0 0.0\n\n",
    )
    .unwrap();

    let dry_run = Command::new(bin())
        .current_dir(&project)
        .args(["stage", "dry-run", "crest-xtb"])
        .output()
        .unwrap();
    assert!(!dry_run.status.success());
    let stderr = String::from_utf8_lossy(&dry_run.stderr);
    assert!(stderr.contains("not an interactive terminal"));
    assert!(stderr.contains("[sample].input = \"molecule.gjf\""));
    let task = fs::read_to_string(project.join("00-crest-xtb.toml")).unwrap();
    assert!(task.contains("input = \"input.xyz\""));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_stage_runs_generate_stage_and_doctor_links_output() {
    let dir = temp_dir("cli-stage-generate");
    fs::write(
        dir.join("input.xyz"),
        "4\n0 1\nC 0.0 0.0 0.0\nC 1.5 0.0 0.0\nC 3.0 0.0 0.0\nC 4.2 1.0 0.0\n",
    )
    .unwrap();
    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"generate-smoke\"\n\n[stage.gentor]\norder = 10\ncommand = \"seed torsion\"\nconfig = \"00-gentor.toml\"\nsummary = \"make torsion seeds\"\n\n[stage.cleanup]\norder = 20\ncommand = \"workflow\"\nconfig = \"01-isostat.toml\"\nsummary = \"cluster generated seeds\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("00-gentor.toml"),
        "[gentor]\ninput = \"input.xyz\"\noutput = \"traj.xyz\"\ntorsions = [\"1-2-3-4\"]\ncount = 2\nseed = 3\nangle_step = 90\ncollision_min_distance = 0.0\nreport = \"gentor-report.txt\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("01-isostat.toml"),
        "[workflow]\nsource = \"isostat\"\noutput = \"cluster.xyz\"\nreport = \"isostat-report.txt\"\n\n[isostat]\ninput = \"traj.xyz\"\ngeom_thresh = 0.01\nenergy_thresh = 1000.0\n",
    )
    .unwrap();

    let doctor = Command::new(bin())
        .current_dir(&dir)
        .args(["doctor", "--project", "--strict"])
        .output()
        .unwrap();
    assert!(doctor.status.success());
    let doctor_stdout = String::from_utf8_lossy(&doctor.stdout);
    assert!(doctor_stdout.contains("stage:gentor"));
    assert!(doctor_stdout.contains("generator_output will write"));
    assert!(doctor_stdout.contains("isostat input linked from earlier stage"));

    let dry_run = Command::new(bin())
        .current_dir(&dir)
        .args(["stage", "dry-run", "gentor"])
        .output()
        .unwrap();
    assert!(dry_run.status.success());
    let dry_stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(dry_stdout.contains("Stage gentor: seed torsion --config 00-gentor.toml"));
    assert!(dry_stdout.contains("Dry run only; gentor output would write traj.xyz"));
    assert!(!dir.join("traj.xyz").exists());

    let run = Command::new(bin())
        .current_dir(&dir)
        .args(["stage", "run", "gentor"])
        .output()
        .unwrap();
    assert!(run.status.success());
    assert_eq!(read_xyz(dir.join("traj.xyz"), None).unwrap().len(), 2);
    assert!(dir.join("gentor-report.txt").exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_stage_runs_seed_assemble_stage() {
    let dir = temp_dir("cli-stage-seed-assemble");
    fs::write(dir.join("h.xyz"), "1\nH\nH 0.0 0.0 0.0\n").unwrap();
    fs::write(dir.join("cl.xyz"), "1\nCl\nCl 0.0 0.0 0.0\n").unwrap();
    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"assemble-smoke\"\n\n[stage.assemble]\norder = 10\ncommand = \"seed assemble\"\nconfig = \"00-genmer.toml\"\nsummary = \"make cluster seeds\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("00-genmer.toml"),
        "[genmer]\nfragments = [\"h.xyz\", \"cl.xyz\"]\noutput = \"traj.xyz\"\ncount = 1\nseed = 5\nbox_size = 4.0\nmin_distance = 0.1\n",
    )
    .unwrap();

    let doctor = Command::new(bin())
        .current_dir(&dir)
        .args(["doctor", "--project", "--strict"])
        .output()
        .unwrap();
    assert!(doctor.status.success());
    let doctor_stdout = String::from_utf8_lossy(&doctor.stdout);
    assert!(doctor_stdout.contains("stage:assemble"));
    assert!(doctor_stdout.contains("generator_output will write"));

    let dry_run = Command::new(bin())
        .current_dir(&dir)
        .args(["stage", "dry-run", "assemble"])
        .output()
        .unwrap();
    assert!(dry_run.status.success());
    let dry_stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(dry_stdout.contains("Stage assemble: seed assemble --config 00-genmer.toml"));
    assert!(dry_stdout.contains("Dry run only; genmer output would write traj.xyz"));

    let run = Command::new(bin())
        .current_dir(&dir)
        .args(["stage", "run", "assemble"])
        .output()
        .unwrap();
    assert!(run.status.success());
    assert_eq!(read_xyz(dir.join("traj.xyz"), None).unwrap().len(), 1);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_doctor_project_seed_torsion_suggests_coordinate_candidate() {
    let dir = temp_dir("cli-doctor-seed-torsion-input-candidate");
    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"seed-input-smoke\"\n\n[stage.gentor]\norder = 10\ncommand = \"seed torsion\"\nconfig = \"00-gentor.toml\"\nsummary = \"make torsion seeds\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("00-gentor.toml"),
        "[gentor]\ninput = \"input.xyz\"\noutput = \"traj.xyz\"\nauto_torsions = true\n",
    )
    .unwrap();
    fs::write(
        dir.join("molecule.gjf"),
        "#p pm6\n\nM\n\n0 1\nH 0.0 0.0 0.0\n\n",
    )
    .unwrap();

    let doctor = Command::new(bin())
        .current_dir(&dir)
        .args(["doctor", "--project"])
        .output()
        .unwrap();
    assert!(!doctor.status.success());
    let stderr = String::from_utf8_lossy(&doctor.stderr);
    assert!(stderr.contains("not an interactive terminal"));
    assert!(stderr.contains("[gentor].input = \"molecule.gjf\""));
    let task = fs::read_to_string(dir.join("00-gentor.toml")).unwrap();
    assert!(task.contains("input = \"input.xyz\""));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_stage_reports_and_retries_failed_run_frames() {
    let dir = temp_dir("cli-stage-retry-failed");
    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"retry-smoke\"\n\n[stage.fake]\norder = 10\ncommand = \"workflow\"\nconfig = \"fake.toml\"\nsummary = \"fake retry stage\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("fake.toml"),
        "[workflow]\nsource = \"run\"\nisomers_output = \"isomers.xyz\"\noutput = \"cluster.xyz\"\n\n[run]\ninput = \"traj.xyz\"\noutput = \"isomers.xyz\"\ncommand = \"if grep -q FAIL input.xyz; then exit 2; fi; cp input.xyz result.xyz; echo E=-{index}.0\"\nresult_xyz = \"result.xyz\"\nenergy_regex = \"E=([-+0-9.]+)\"\nworkdir = \".sayukiclus/fake\"\n\n[isostat]\nenergy_key = \"E\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("traj.xyz"),
        "1\nframe1\nH 0 0 0\n1\nFAIL frame2\nH 0 0 1\n1\nframe3\nH 0 0 2\n",
    )
    .unwrap();

    let failed_run = Command::new(bin())
        .current_dir(&dir)
        .args(["stage", "run", "fake"])
        .output()
        .unwrap();
    assert!(!failed_run.status.success());
    let partial = read_xyz(dir.join("isomers.xyz"), None).unwrap();
    assert_eq!(partial.len(), 2);
    assert!(partial[0].comment.contains("frame1"));
    assert!(partial[1].comment.contains("frame3"));
    assert!(dir.join(".sayukiclus/fake/frame_000003").exists());

    let failed = Command::new(bin())
        .current_dir(&dir)
        .args(["stage", "failed", "fake"])
        .output()
        .unwrap();
    assert!(failed.status.success());
    let failed_stdout = String::from_utf8_lossy(&failed.stdout);
    assert!(failed_stdout.contains("Total: 3  ok: 2  failed: 1"));
    assert!(failed_stdout.contains("    2 failed"));
    assert!(failed_stdout.contains("stage retry fake --failed"));

    let top_failed = Command::new(bin())
        .current_dir(&dir)
        .args(["failed", "fake"])
        .output()
        .unwrap();
    assert!(top_failed.status.success());
    assert!(String::from_utf8_lossy(&top_failed.stdout).contains("    2 failed"));

    let log = Command::new(bin())
        .current_dir(&dir)
        .args(["log", "fake", "1", "--lines", "1"])
        .output()
        .unwrap();
    assert!(log.status.success());
    let log_stdout = String::from_utf8_lossy(&log.stdout);
    assert!(log_stdout.contains("Log: .sayukiclus/fake/frame_000001/run.log"));
    assert!(log_stdout.contains("Frame: 1  Status: ok"));
    assert!(log_stdout.contains("E=-1.0"));

    let log_path = Command::new(bin())
        .current_dir(&dir)
        .args(["stage", "log", "fake", "2", "--path-only"])
        .output()
        .unwrap();
    assert!(log_path.status.success());
    assert!(String::from_utf8_lossy(&log_path.stdout)
        .trim()
        .ends_with(".sayukiclus/fake/frame_000002/run.log"));

    fs::write(
        dir.join("traj.xyz"),
        "1\nframe1\nH 0 0 0\n1\nframe2\nH 0 0 1\n1\nframe3\nH 0 0 2\n",
    )
    .unwrap();

    let retry = Command::new(bin())
        .current_dir(&dir)
        .args(["stage", "retry", "fake", "--failed"])
        .output()
        .unwrap();
    assert!(retry.status.success());
    let retry_stdout = String::from_utf8_lossy(&retry.stdout);
    assert!(retry_stdout.contains("Retrying failed frame(s): 2"));
    let frames = read_xyz(dir.join("isomers.xyz"), None).unwrap();
    assert_eq!(frames.len(), 3);
    // Retry uses the established append contract, so recovered frame 2 is
    // appended after the successful 1/3 frames from the failed first pass.
    assert!(frames[0].comment.contains("frame1"));
    assert!(frames[1].comment.contains("frame3"));
    assert!(frames[2].comment.contains("frame2"));
    assert!(dir.join("cluster.xyz").exists());

    let no_failed = Command::new(bin())
        .current_dir(&dir)
        .args(["stage", "failed", "fake"])
        .output()
        .unwrap();
    assert!(no_failed.status.success());
    let no_failed_stdout = String::from_utf8_lossy(&no_failed.stdout);
    assert!(no_failed_stdout.contains("No failed frame jobs."));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_stage_cleans_failed_frame_dirs_only_after_force() {
    let dir = temp_dir("cli-stage-clean-failed");
    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"clean-smoke\"\n\n[stage.fake]\norder = 10\ncommand = \"workflow\"\nconfig = \"fake.toml\"\nsummary = \"fake clean stage\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("fake.toml"),
        "[workflow]\nsource = \"run\"\nisomers_output = \"isomers.xyz\"\noutput = \"cluster.xyz\"\n\n[run]\ninput = \"traj.xyz\"\noutput = \"isomers.xyz\"\ncommand = \"if grep -q FAIL input.xyz; then exit 2; fi; cp input.xyz result.xyz; echo E=-{index}.0\"\nresult_xyz = \"result.xyz\"\nenergy_regex = \"E=([-+0-9.]+)\"\nworkdir = \".sayukiclus/fake-clean\"\n\n[isostat]\nenergy_key = \"E\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("traj.xyz"),
        "1\nframe1\nH 0 0 0\n1\nFAIL frame2\nH 0 0 1\n",
    )
    .unwrap();

    let failed_run = Command::new(bin())
        .current_dir(&dir)
        .args(["stage", "run", "fake"])
        .output()
        .unwrap();
    assert!(!failed_run.status.success());
    let workdir = dir.join(".sayukiclus/fake-clean");
    assert!(workdir.join("frame_000001").exists());
    assert!(workdir.join("frame_000002").exists());

    let preview = Command::new(bin())
        .current_dir(&dir)
        .args(["clean", "fake"])
        .output()
        .unwrap();
    assert!(preview.status.success());
    let preview_stdout = String::from_utf8_lossy(&preview.stdout);
    assert!(preview_stdout.contains("Cleanup action: remove (dry-run)"));
    assert!(preview_stdout.contains("Preview only; add --force"));
    assert!(preview_stdout.contains("remove      2 failed"));
    assert!(workdir.join("frame_000002").exists());

    let clean = Command::new(bin())
        .current_dir(&dir)
        .args(["clean", "fake", "--force"])
        .output()
        .unwrap();
    assert!(clean.status.success());
    let clean_stdout = String::from_utf8_lossy(&clean.stdout);
    assert!(clean_stdout.contains("Cleanup action: remove (apply)"));
    assert!(workdir.join("frame_000001").exists());
    assert!(!workdir.join("frame_000002").exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_stage_archives_cancelled_and_lost_frame_dirs() {
    let dir = temp_dir("cli-stage-archive-bad");
    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"archive-smoke\"\n\n[stage.fake]\norder = 10\ncommand = \"workflow\"\nconfig = \"fake.toml\"\nsummary = \"fake archive stage\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("fake.toml"),
        "[workflow]\nsource = \"run\"\nisomers_output = \"isomers.xyz\"\noutput = \"cluster.xyz\"\n\n[run]\ninput = \"traj.xyz\"\noutput = \"isomers.xyz\"\ncommand = \"cp input.xyz result.xyz\"\nresult_xyz = \"result.xyz\"\nworkdir = \".sayukiclus/fake-archive\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("traj.xyz"),
        "1\nframe1\nH 0 0 0\n1\nframe2\nH 0 0 1\n1\nframe3\nH 0 0 2\n",
    )
    .unwrap();
    let workdir = dir.join(".sayukiclus/fake-archive");
    fs::create_dir_all(workdir.join("frame_000001")).unwrap();
    fs::create_dir_all(workdir.join("frame_000002")).unwrap();
    fs::create_dir_all(workdir.join("frame_000003")).unwrap();
    fs::write(
        workdir.join("frame_000001/status.json"),
        "{\"index\":1,\"workdir\":\".sayukiclus/fake-archive/frame_000001\",\"command\":\"fake\",\"status\":130,\"result_xyz\":null,\"reused\":false,\"charge\":0,\"multiplicity\":1,\"uhf\":0}\n",
    )
    .unwrap();
    fs::write(
        workdir.join("frame_000002/status.json"),
        "{\"index\":2,\"workdir\":\".sayukiclus/fake-archive/frame_000002\",\"command\":\"fake\",\"status\":124,\"result_xyz\":null,\"reused\":false,\"charge\":0,\"multiplicity\":1,\"uhf\":0}\n",
    )
    .unwrap();
    fs::write(
        workdir.join("frame_000003/status.json"),
        "{\"index\":3,\"workdir\":\".sayukiclus/fake-archive/frame_000003\",\"command\":\"fake\",\"status\":-100,\"result_xyz\":null,\"reused\":false,\"charge\":0,\"multiplicity\":1,\"uhf\":0}\n",
    )
    .unwrap();
    fs::write(
        workdir.join("manifest.json"),
        "[\n  {\"index\":1,\"workdir\":\".sayukiclus/fake-archive/frame_000001\",\"command\":\"fake\",\"status\":130,\"result_xyz\":null,\"reused\":false,\"charge\":0,\"multiplicity\":1,\"uhf\":0},\n  {\"index\":2,\"workdir\":\".sayukiclus/fake-archive/frame_000002\",\"command\":\"fake\",\"status\":124,\"result_xyz\":null,\"reused\":false,\"charge\":0,\"multiplicity\":1,\"uhf\":0},\n  {\"index\":3,\"workdir\":\".sayukiclus/fake-archive/frame_000003\",\"command\":\"fake\",\"status\":-100,\"result_xyz\":null,\"reused\":false,\"charge\":0,\"multiplicity\":1,\"uhf\":0}\n]\n",
    )
    .unwrap();

    let archive = Command::new(bin())
        .current_dir(&dir)
        .args([
            "archive",
            "fake",
            "--archive-dir",
            "archived-failures",
            "--force",
        ])
        .output()
        .unwrap();
    assert!(archive.status.success());
    let archive_stdout = String::from_utf8_lossy(&archive.stdout);
    assert!(archive_stdout.contains("Cleanup action: archive (apply)"));
    assert!(archive_stdout.contains("archive     1 cancelled"));
    assert!(archive_stdout.contains("archive     2 lost"));
    assert!(!workdir.join("frame_000001").exists());
    assert!(!workdir.join("frame_000002").exists());
    assert!(workdir.join("frame_000003").exists());
    assert!(dir.join("archived-failures/frame_000001").exists());
    assert!(dir.join("archived-failures/frame_000002").exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_stage_stop_marks_prepared_pool_frame_cancelled() {
    let dir = temp_dir("cli-stage-stop-pool");
    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"stop-smoke\"\n\n[stage.fake]\norder = 10\ncommand = \"workflow\"\nconfig = \"fake.toml\"\nsummary = \"fake stop stage\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("fake.toml"),
        format!(
            "[workflow]\nsource = \"run\"\nisomers_output = \"isomers.xyz\"\noutput = \"cluster.xyz\"\n\n[run]\ninput = \"traj.xyz\"\noutput = \"isomers.xyz\"\ncommand = \"cp input.xyz result.xyz; echo E=-{{index}}.0\"\nresult_xyz = \"result.xyz\"\nenergy_regex = \"E=([-+0-9.]+)\"\nworkdir = \".sayukiclus/fake-pool\"\n\n[scheduler]\nkind = \"slurm\"\nmode = \"pool\"\nbin = \"{}\"\n\n[isostat]\nenergy_key = \"E\"\n",
            bin()
        ),
    )
    .unwrap();
    fs::write(
        dir.join("traj.xyz"),
        "1\nframe1\nH 0 0 0\n1\nframe2\nH 0 0 1\n",
    )
    .unwrap();

    let prepare = Command::new(bin())
        .current_dir(&dir)
        .args(["run", "--config", "fake.toml", "-q"])
        .output()
        .unwrap();
    assert!(prepare.status.success());

    let stop = Command::new(bin())
        .current_dir(&dir)
        .args(["stage", "stop", "fake", "--frame", "2"])
        .output()
        .unwrap();
    assert!(stop.status.success());
    let stop_stdout = String::from_utf8_lossy(&stop.stdout);
    assert!(stop_stdout.contains("Requested stop for frame(s): 2"));
    assert!(dir
        .join(".sayukiclus/fake-pool/frame_000002/cancel")
        .exists());

    let status = Command::new(bin())
        .current_dir(&dir)
        .args(["status", "fake"])
        .output()
        .unwrap();
    assert!(status.status.success());
    let status_stdout = String::from_utf8_lossy(&status.stdout);
    assert!(status_stdout.contains("Scheduler: slurm"));
    assert!(status_stdout.contains("Total: 2  ok: 0  failed: 1"));
    assert!(status_stdout.contains("    1 pending"));
    assert!(status_stdout.contains("    2 cancelled"));

    let failed = Command::new(bin())
        .current_dir(&dir)
        .args(["stage", "failed", "fake"])
        .output()
        .unwrap();
    assert!(failed.status.success());
    let failed_stdout = String::from_utf8_lossy(&failed.stdout);
    assert!(failed_stdout.contains("Scheduler: slurm"));
    assert!(failed_stdout.contains("Total: 2  ok: 0  failed: 1"));
    assert!(failed_stdout.contains("    2 cancelled"));
    let _ = fs::remove_dir_all(dir);
}

// A job can die before any worker runs, in its prelude for example. Nothing then
// writes a frame record, so only the queue shows the frames will never start. The
// empty squeue stands for a job that has left the queue.
#[test]
fn cli_stage_reports_frames_whose_job_died_before_starting() {
    let dir = temp_dir("cli-stage-job-died");
    let fake_bin_dir = dir.join("bin");
    fs::create_dir_all(&fake_bin_dir).unwrap();
    for (name, body) in [
        ("sbatch", "#!/bin/sh\necho Submitted batch job 4242\n"),
        ("squeue", "#!/bin/sh\n"),
    ] {
        let program = fake_bin_dir.join(name);
        fs::write(&program, body).unwrap();
        let mut perms = fs::metadata(&program).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&program, perms).unwrap();
    }
    let path = format!(
        "{}:{}",
        fake_bin_dir.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"slurm-smoke\"\n\n[stage.fake-slurm]\norder = 10\ncommand = \"workflow\"\nconfig = \"fake-slurm.toml\"\nsummary = \"fake slurm stage\"\nscheduler = \"slurm\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("fake-slurm.toml"),
        format!(
            "[workflow]\nsource = \"run\"\nisomers_output = \"isomers.xyz\"\noutput = \"cluster.xyz\"\n\n[run]\ninput = \"traj.xyz\"\noutput = \"isomers.xyz\"\ncommand = \"cp input.xyz result.xyz; echo E=-{{index}}.0\"\nresult_xyz = \"result.xyz\"\nenergy_regex = \"E=([-+0-9.]+)\"\nworkdir = \".sayukiclus/fake-slurm\"\n\n[scheduler]\nkind = \"slurm\"\narray_throttle = 2\ncpus_per_task = 1\nbin = \"{}\"\n\n[isostat]\nenergy_key = \"E\"\n",
            bin()
        ),
    )
    .unwrap();
    fs::write(
        dir.join("traj.xyz"),
        "1\nframe1\nH 0 0 0\n1\nframe2\nH 0 0 1\n",
    )
    .unwrap();
    let run = |args: &[&str]| {
        let output = Command::new(bin())
            .current_dir(&dir)
            .env("PATH", &path)
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{:?}", output);
        String::from_utf8_lossy(&output.stdout).to_string()
    };
    run(&["stage", "submit", "fake-slurm"]);
    let workdir = dir.join(".sayukiclus/fake-slurm");
    assert!(fs::read_to_string(workdir.join("submit.slurm"))
        .unwrap()
        .contains("/.sayukiclus/fake-slurm/slurm-%A_%a.out\n"));
    fs::write(
        workdir.join("slurm-4242_1.out"),
        "\nslurm_script: 9: module: not found\n\n",
    )
    .unwrap();

    let status = run(&["status"]);
    assert!(status.contains("ok=0/2,never-started=2"), "{status}");
    let row = status.lines().find(|line| line.starts_with("fake-slurm"));
    assert!(row.unwrap().trim_end().ends_with("retry"), "{status}");
    assert!(
        status.contains("fake-slurm: job 4242 ended before 2 frame(s) started"),
        "{status}"
    );
    assert!(
        status.contains("slurm-4242_1.out: slurm_script: 9: module: not found"),
        "{status}"
    );

    // Without the queue nothing proves the job has ended.
    let offline = run(&["status", "--no-query"]);
    assert!(offline.contains("ok=0/2,pending=2"), "{offline}");
    assert!(!offline.contains("ended before"), "{offline}");

    let failed = run(&["failed", "fake-slurm"]);
    assert!(
        failed.contains("ended before frame(s) 1,2 started"),
        "{failed}"
    );
    assert!(failed.contains("Retry with:"), "{failed}");
    assert!(!failed.contains("No failed frame jobs"), "{failed}");

    // `inspect` never asks the queue, so its record of the frames is unchanged.
    let inspected = run(&["inspect", workdir.to_str().unwrap()]);
    assert!(inspected.contains("    1 pending"), "{inspected}");

    let retry = run(&["stage", "retry", "fake-slurm", "--failed"]);
    assert!(retry.contains("Retrying failed frame(s): 1,2"), "{retry}");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cli_stage_submits_and_collects_fake_slurm_stage() {
    let dir = temp_dir("cli-stage-submit-collect-slurm");
    let fake_bin_dir = dir.join("bin");
    fs::create_dir_all(&fake_bin_dir).unwrap();
    let fake_sbatch = fake_bin_dir.join("sbatch");
    fs::write(&fake_sbatch, "#!/bin/sh\necho Submitted batch job 4242\n").unwrap();
    let fake_squeue = fake_bin_dir.join("squeue");
    fs::write(&fake_squeue, "#!/bin/sh\necho RUNNING\n").unwrap();
    let mut perms = fs::metadata(&fake_sbatch).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&fake_sbatch, perms).unwrap();
    let mut perms = fs::metadata(&fake_squeue).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&fake_squeue, perms).unwrap();
    let path = format!(
        "{}:{}",
        fake_bin_dir.display(),
        std::env::var("PATH").unwrap_or_default()
    );

    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"slurm-smoke\"\n\n[stage.fake-slurm]\norder = 10\ncommand = \"workflow\"\nconfig = \"fake-slurm.toml\"\nsummary = \"fake slurm stage\"\nscheduler = \"slurm\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("fake-slurm.toml"),
        format!(
            "[workflow]\nsource = \"run\"\nisomers_output = \"isomers.xyz\"\noutput = \"cluster.xyz\"\n\n[run]\ninput = \"traj.xyz\"\noutput = \"isomers.xyz\"\ncommand = \"cp input.xyz result.xyz; echo E=-{{index}}.0\"\nresult_xyz = \"result.xyz\"\nenergy_regex = \"E=([-+0-9.]+)\"\nworkdir = \".sayukiclus/fake-slurm\"\n\n[scheduler]\nkind = \"slurm\"\narray_throttle = 2\ncpus_per_task = 1\nbin = \"{}\"\n\n[isostat]\nenergy_key = \"E\"\n",
            bin()
        ),
    )
    .unwrap();
    fs::write(
        dir.join("traj.xyz"),
        "1\nframe1\nH 0 0 0\n1\nframe2\nH 0 0 1\n",
    )
    .unwrap();

    // `go` cannot run a Slurm stage on this machine, and names the commands that do.
    let go = Command::new(bin())
        .current_dir(&dir)
        .env("PATH", &path)
        .args(["go", "fake-slurm"])
        .output()
        .unwrap();
    assert!(!go.status.success());
    let go_stderr = String::from_utf8_lossy(&go.stderr);
    assert!(
        go_stderr.contains(
            "submit them with 'sayukiclus submit fake-slurm', then run 'sayukiclus collect fake-slurm' once they finish"
        ),
        "{go_stderr}"
    );
    assert!(!dir.join(".sayukiclus/fake-slurm").exists());

    // The bare workflow command keeps its long-form collect line, which scripts read.
    let standalone = Command::new(bin())
        .current_dir(&dir)
        .env("PATH", &path)
        .args([
            "workflow",
            "--config",
            "fake-slurm.toml",
            "--scheduler-submit",
            "--workdir",
            ".sayukiclus/standalone",
        ])
        .output()
        .unwrap();
    assert!(standalone.status.success());
    let standalone_stdout = String::from_utf8_lossy(&standalone.stdout);
    assert!(
        standalone_stdout.contains(
            "After the array finishes, collect with: sayukiclus run --scheduler slurm --scheduler-collect"
        ),
        "{standalone_stdout}"
    );
    assert!(
        standalone_stdout.contains("Collect with --scheduler-collect after scheduler jobs finish.")
    );

    let submit = Command::new(bin())
        .current_dir(&dir)
        .env("PATH", &path)
        .args(["stage", "submit", "fake-slurm"])
        .output()
        .unwrap();
    assert!(submit.status.success());
    let submit_stdout = String::from_utf8_lossy(&submit.stdout);
    assert!(submit_stdout.contains("Stage fake-slurm: workflow --config fake-slurm.toml"));
    assert!(submit_stdout.contains("Submitted batch job 4242"));
    // A project stage names its own production commands, not workflow's flags.
    assert!(
        submit_stdout.contains("Check it with: sayukiclus status"),
        "{submit_stdout}"
    );
    assert!(
        submit_stdout
            .contains("Once the jobs finish, collect them with: sayukiclus collect fake-slurm"),
        "{submit_stdout}"
    );
    assert!(
        !submit_stdout.contains("--scheduler-collect"),
        "{submit_stdout}"
    );
    let workdir = dir.join(".sayukiclus/fake-slurm");
    assert!(workdir.join("submit.slurm").exists());
    assert!(workdir.join("frame_000001/worker.json").exists());
    let scheduler_state = fs::read_to_string(workdir.join("scheduler.json")).unwrap();
    assert!(scheduler_state.contains("\"scheduler\":\"slurm\""));
    assert!(scheduler_state.contains("\"job_id\":\"4242\""));
    assert!(scheduler_state.contains("Submitted batch job 4242"));

    let status = Command::new(bin())
        .current_dir(&dir)
        .env("PATH", &path)
        .args(["stage", "status", "fake-slurm"])
        .output()
        .unwrap();
    assert!(status.status.success());
    let status_stdout = String::from_utf8_lossy(&status.stdout);
    assert!(status_stdout.contains("Scheduler: slurm  Job: 4242  Queue: running"));
    assert!(status_stdout.contains("    1 pending"));

    let offline_status = Command::new(bin())
        .current_dir(&dir)
        .env("PATH", &path)
        .args(["stage", "status", "fake-slurm", "--no-query"])
        .output()
        .unwrap();
    assert!(offline_status.status.success());
    assert!(String::from_utf8_lossy(&offline_status.stdout)
        .contains("Scheduler: slurm  Job: 4242  Queue: -"));

    for index in 1..=2 {
        let frame_dir = workdir.join(format!("frame_{:06}", index));
        let worker = Command::new(bin())
            .args(["run-worker", "--frame-dir", frame_dir.to_str().unwrap()])
            .status()
            .unwrap();
        assert!(worker.success());
    }

    let collect = Command::new(bin())
        .current_dir(&dir)
        .args(["stage", "collect", "fake-slurm"])
        .output()
        .unwrap();
    assert!(collect.status.success());
    let collect_stdout = String::from_utf8_lossy(&collect.stdout);
    assert!(collect_stdout.contains("Stage fake-slurm: workflow --config fake-slurm.toml"));
    assert!(dir.join("cluster.xyz").exists());
    let frames = read_xyz(dir.join("isomers.xyz"), None).unwrap();
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[0].energy_hartree, Some(-1.0));
    let scheduler_state = fs::read_to_string(workdir.join("scheduler.json")).unwrap();
    assert!(scheduler_state.contains("\"last_collect_at\":"));
    assert!(scheduler_state.contains("\"collect_ok\":2"));
    let _ = fs::remove_dir_all(dir);
}

// `collect` writes the frames that worked even when it stops on a failed one, and
// `--allow-failed` does so on purpose. After `retry` and a successful job, every
// frame is ok and the output exists, yet the retried frame is not in it. Status must
// ask for `collect` there rather than call the stage done, or the next stage starts
// without the structure the user just rescued.
#[test]
fn cli_status_asks_to_collect_frames_retried_after_a_partial_collect() {
    let dir = temp_dir("cli-stage-retry-then-collect");
    let fake_bin_dir = dir.join("bin");
    fs::create_dir_all(&fake_bin_dir).unwrap();
    let fake_sbatch = fake_bin_dir.join("sbatch");
    fs::write(&fake_sbatch, "#!/bin/sh\necho Submitted batch job 4343\n").unwrap();
    let mut perms = fs::metadata(&fake_sbatch).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&fake_sbatch, perms).unwrap();
    let path = format!(
        "{}:{}",
        fake_bin_dir.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    fs::write(
        dir.join("sayuki.project.toml"),
        "[project]\nname = \"retry-collect\"\n\n[stage.opt]\norder = 10\ncommand = \"workflow\"\nconfig = \"opt.toml\"\nscheduler = \"slurm\"\n",
    )
    .unwrap();
    // Frame 2 fails until the test lets it pass, as an SCF failure would until the
    // route is fixed.
    fs::write(
        dir.join("opt.toml"),
        format!(
            "[workflow]\nsource = \"run\"\nisomers_output = \"isomers.xyz\"\noutput = \"cluster.xyz\"\n\n[run]\ninput = \"traj.xyz\"\noutput = \"isomers.xyz\"\ncommand = \"if [ {{index}} = 2 ] && [ -z \\\"$LET_FRAME_2_PASS\\\" ]; then exit 3; fi; cp input.xyz result.xyz; echo E=-{{index}}.0\"\nresult_xyz = \"result.xyz\"\nenergy_regex = \"E=([-+0-9.]+)\"\nworkdir = \".sayukiclus/opt\"\n\n[scheduler]\nkind = \"slurm\"\ncpus_per_task = 1\nbin = \"{}\"\n\n[isostat]\nenergy_key = \"E\"\n",
            bin()
        ),
    )
    .unwrap();
    fs::write(
        dir.join("traj.xyz"),
        "1\nframe1\nH 0 0 0\n1\nframe2\nH 0 0 1\n",
    )
    .unwrap();
    let workdir = dir.join(".sayukiclus/opt");
    let sayukiclus = |args: &[&str]| {
        Command::new(bin())
            .current_dir(&dir)
            .env("PATH", &path)
            .env_remove("LET_FRAME_2_PASS")
            .args(args)
            .output()
            .unwrap()
    };
    let run_worker = |index: usize, pass: bool| {
        let frame_dir = workdir.join(format!("frame_{:06}", index));
        let mut command = Command::new(bin());
        command.args(["run-worker", "--frame-dir", frame_dir.to_str().unwrap()]);
        if pass {
            command.env("LET_FRAME_2_PASS", "1");
        } else {
            command.env_remove("LET_FRAME_2_PASS");
        }
        command.output().unwrap();
    };
    let next_step = || {
        let status = sayukiclus(&["status", "--no-query"]);
        assert!(status.status.success());
        let stdout = String::from_utf8_lossy(&status.stdout).to_string();
        let row = stdout
            .lines()
            .find(|line| line.starts_with("opt "))
            .unwrap_or_else(|| panic!("{stdout}"))
            .to_string();
        row.split_whitespace().last().unwrap().to_string()
    };

    assert!(sayukiclus(&["submit", "opt"]).status.success());
    run_worker(1, false);
    run_worker(2, false);
    let partial = sayukiclus(&["collect", "opt", "--allow-failed"]);
    assert!(
        partial.status.success(),
        "{}",
        String::from_utf8_lossy(&partial.stderr)
    );
    assert_eq!(read_xyz(dir.join("isomers.xyz"), None).unwrap().len(), 1);
    assert_eq!(next_step(), "retry");

    assert!(sayukiclus(&["retry", "opt"]).status.success());
    run_worker(2, true);
    assert_eq!(next_step(), "collect");

    assert!(sayukiclus(&["collect", "opt"]).status.success());
    assert_eq!(read_xyz(dir.join("isomers.xyz"), None).unwrap().len(), 2);
    assert_eq!(next_step(), "done");
    let _ = fs::remove_dir_all(dir);
}

// `run-worker` records each frame's absolute directory in its status.json, because
// the Slurm script passes an absolute `--frame-dir`. A project copied after its
// workers ran still carries the original paths. Here collect in the copy has since
// failed frame 2; status, failed, log, and clean in the copy must all read the
// copy's frames rather than the original project's.
#[test]
fn cli_stage_reads_a_copied_scheduler_project_from_its_own_frames() {
    let dir = temp_dir("cli-stage-copied-scheduler");
    let original = dir.join("original");
    let fake_bin_dir = dir.join("bin");
    fs::create_dir_all(&original).unwrap();
    fs::create_dir_all(&fake_bin_dir).unwrap();
    for (name, body) in [
        ("sbatch", "#!/bin/sh\necho Submitted batch job 4242\n"),
        ("squeue", "#!/bin/sh\nexit 0\n"),
    ] {
        let path = fake_bin_dir.join(name);
        fs::write(&path, body).unwrap();
        let mut perms = fs::metadata(&path).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&path, perms).unwrap();
    }
    let path = format!(
        "{}:{}",
        fake_bin_dir.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    fs::write(
        original.join("sayuki.project.toml"),
        "[project]\nname = \"copied\"\n\n[stage.fake]\norder = 10\ncommand = \"workflow\"\nconfig = \"fake.toml\"\nsummary = \"fake slurm stage\"\nscheduler = \"slurm\"\n",
    )
    .unwrap();
    fs::write(
        original.join("fake.toml"),
        format!(
            "[workflow]\nsource = \"run\"\nisomers_output = \"isomers.xyz\"\noutput = \"cluster.xyz\"\n\n[run]\ninput = \"traj.xyz\"\noutput = \"isomers.xyz\"\ncommand = \"cp input.xyz result.xyz; echo E=-{{index}}.0\"\nresult_xyz = \"result.xyz\"\nenergy_regex = \"E=([-+0-9.]+)\"\nworkdir = \".sayukiclus/fake\"\n\n[scheduler]\nkind = \"slurm\"\ncpus_per_task = 1\nbin = \"{}\"\n\n[isostat]\nenergy_key = \"E\"\n",
            bin()
        ),
    )
    .unwrap();
    fs::write(
        original.join("traj.xyz"),
        "1\nframe1\nH 0 0 0\n1\nframe2\nH 0 0 1\n",
    )
    .unwrap();
    let submit = Command::new(bin())
        .current_dir(&original)
        .env("PATH", &path)
        .args(["stage", "submit", "fake"])
        .output()
        .unwrap();
    assert!(submit.status.success());
    for index in 1..=2 {
        let frame_dir = original.join(format!(".sayukiclus/fake/frame_{:06}", index));
        let worker = Command::new(bin())
            .args(["run-worker", "--frame-dir", frame_dir.to_str().unwrap()])
            .status()
            .unwrap();
        assert!(worker.success());
    }

    let copy = dir.join("copy");
    assert!(Command::new("cp")
        .args(["-a", original.to_str().unwrap(), copy.to_str().unwrap()])
        .status()
        .unwrap()
        .success());
    let status_path = copy.join(".sayukiclus/fake/frame_000002/status.json");
    let status_text = fs::read_to_string(&status_path).unwrap();
    assert!(status_text.contains(original.to_str().unwrap()));
    fs::write(
        &status_path,
        status_text.replace("\"status\":0", "\"status\":1"),
    )
    .unwrap();

    let run_in_copy = |args: &[&str]| {
        let output = Command::new(bin())
            .current_dir(&copy)
            .env("PATH", &path)
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    let failed = run_in_copy(&["failed", "fake"]);
    assert!(failed.contains("Total: 2  ok: 1  failed: 1"), "{failed}");
    assert!(failed.contains("    2 failed"), "{failed}");
    let log = run_in_copy(&["log", "fake", "2", "--lines", "1"]);
    assert!(log.contains("Frame: 2  Status: failed"), "{log}");
    assert!(!log.contains(original.to_str().unwrap()), "{log}");
    let clean = run_in_copy(&["clean", "fake"]);
    assert!(
        clean.contains(copy.join(".sayukiclus/fake/frame_000002").to_str().unwrap()),
        "{clean}"
    );

    // The original project is untouched and still reads as it was.
    let original_failed = Command::new(bin())
        .current_dir(&original)
        .env("PATH", &path)
        .args(["failed", "fake"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&original_failed.stdout).contains("No failed frame jobs."));
    let _ = fs::remove_dir_all(dir);
}
