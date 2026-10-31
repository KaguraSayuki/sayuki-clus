mod common;

use common::{bin, temp_dir};
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

// The menu is driven through `sayukiclus menu` with answers on stdin, which is how
// a test can reach a surface otherwise meant for a terminal. Every test gets its own
// SAYUKICLUS_HOME so saved answers cannot leak between tests, and its own fake
// scheduler on PATH. Each stdin script ends without a final answer on purpose where
// the test is about closed input.

// Runs the submitted script at once, as if the queue were empty, including each
// task of an array, so a stage's real worker path runs inside the test.
const SBATCH_RUNNING_THE_JOB: &str = r#"#!/bin/sh
script=$1
array=$(sed -n 's/^#SBATCH --array=//p' "$script" | sed 's/%.*//')
if [ -n "$array" ]; then
  for part in $(echo "$array" | tr ',' ' '); do
    case $part in *-*) a=${part%-*}; b=${part#*-};; *) a=$part; b=$part;; esac
    i=$a
    while [ "$i" -le "$b" ]; do
      SLURM_ARRAY_TASK_ID=$i SLURM_CPUS_PER_TASK=2 sh "$script" >/dev/null 2>&1
      i=$((i+1))
    done
  done
else
  sh "$script" >"${script%/*}/stage-1.out" 2>&1
fi
echo "Submitted batch job 4242"
"#;

const SBATCH_QUEUEING_THE_JOB: &str = "#!/bin/sh\necho 'Submitted batch job 4242'\n";

const CREST_WRITING_TWO_CONFORMERS: &str = r#"#!/bin/sh
cat > crest_conformers.xyz <<'X'
3
-5.070
O 0 0 0
H 0 0 0.96
H 0.93 0 -0.24
3
-5.069
O 0 0 0
H 0 0.5 0.86
H 0.93 0 -0.24
X
"#;

const GAUSSIAN_FAILING_ON_FRAME_TWO: &str = r#"#!/bin/sh
cat >/dev/null
case "$PWD" in
  *frame_000002) echo ' Error termination via Lnk1e'; exit 1;;
esac
echo ' SCF Done:  E(RPBE1PBE) =  -76.200000     A.U. after   10 cycles'
echo ' Harmonic frequencies (cm**-1)'
echo ' Frequencies --  1595.00   3657.00   3756.00'
echo ' Normal termination of Gaussian'
"#;

const WATER_GJF: &str = "%nproc=8\n# opt\n\ntitle\n\n0 1\nO 0 0 0\nH 0 0 0.96\nH 0.93 0 -0.24\n\n";

struct Lab {
    root: PathBuf,
    work: PathBuf,
    fake_bin: PathBuf,
}

impl Lab {
    fn new(name: &str) -> Self {
        let root = temp_dir(name);
        let work = root.join("work");
        let fake_bin = root.join("bin");
        fs::create_dir_all(&work).unwrap();
        fs::create_dir_all(&fake_bin).unwrap();
        fs::create_dir_all(root.join("home")).unwrap();
        let lab = Self {
            root,
            work,
            fake_bin,
        };
        lab.program("module", "#!/bin/sh\nexit 0\n");
        lab.program("squeue", "#!/bin/sh\nexit 0\n");
        lab.program("sbatch", SBATCH_QUEUEING_THE_JOB);
        lab
    }

    fn program(&self, name: &str, script: &str) {
        let path = self.fake_bin.join(name);
        fs::write(&path, script).unwrap();
        let mut permissions = fs::metadata(&path).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&path, permissions).unwrap();
    }

    fn path(&self) -> String {
        format!(
            "{}:{}",
            self.fake_bin.display(),
            std::env::var("PATH").unwrap_or_default()
        )
    }

    fn command(&self, dir: &Path) -> Command {
        let mut command = Command::new(bin());
        command
            .current_dir(dir)
            .env("PATH", self.path())
            .env("SAYUKICLUS_HOME", self.root.join("home"));
        command
    }

    fn menu(&self, dir: &Path, answers: &str) -> Output {
        let mut child = self
            .command(dir)
            .args(["menu", "--lang", "en"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(answers.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn read(path: PathBuf) -> String {
    fs::read_to_string(&path).unwrap_or_else(|err| panic!("{}: {}", path.display(), err))
}

// Answers for a new standard project with every default: molecule 1, then Enter for
// route, charge, solvent, and the cluster questions.
const NEW_PROJECT_WITH_DEFAULTS: &str = "1\n\n\n\n1\n\n\n\n\n\n\n\n";

#[test]
fn a_bare_command_outside_a_terminal_still_prints_help() {
    let lab = Lab::new("menu-help");
    let output = lab
        .command(&lab.work)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(stdout(&output).contains("PRODUCTION QUICK START"));
    assert!(stdout(&output).contains("Guided menu"));
}

#[test]
fn an_empty_folder_says_what_to_upload() {
    let lab = Lab::new("menu-empty");
    let output = lab.menu(&lab.work, "");
    assert!(output.status.success());
    let text = stdout(&output);
    assert!(text.contains("no molecule file yet"), "{text}");
    assert!(text.contains(".gjf"), "{text}");
}

#[test]
fn closed_input_ends_the_menu_from_any_question() {
    let lab = Lab::new("menu-eof");
    fs::write(lab.work.join("water.gjf"), WATER_GJF).unwrap();
    for answers in ["", "1\n", "1\n\n", "1\n\n\n", "1\n\n\n\n"] {
        let output = lab.menu(&lab.work, answers);
        assert!(output.status.success(), "{answers:?}");
    }
    assert!(!lab.work.join("water").exists());
}

#[test]
fn answers_off_the_list_ask_again() {
    let lab = Lab::new("menu-invalid");
    fs::write(lab.work.join("water.gjf"), WATER_GJF).unwrap();
    let text = stdout(&lab.menu(&lab.work, "9\nabc\n0\n"));
    assert_eq!(text.matches("not on the list").count(), 2, "{text}");
}

#[test]
fn a_notepad_saved_molecule_and_job_script_become_a_project() {
    let lab = Lab::new("menu-create");
    // A GBK title and CRLF line ends, as a Windows machine saves them.
    let gjf = "%nproc=8\r\n# opt\r\n\r\n\u{6c34}\r\n\r\n1 2\r\nO 0 0 0\r\nH 0 0 0.96\r\nH 0.93 0 -0.24\r\n\r\n";
    let mut bytes = gjf.replace('\u{6c34}', "").into_bytes();
    let title = bytes
        .windows(4)
        .position(|item| item == b"\r\n\r\n")
        .unwrap();
    bytes.splice(title + 4..title + 4, [0xD6, 0xD0]);
    fs::write(lab.work.join("water.gjf"), bytes).unwrap();
    fs::write(
        lab.work.join("job.sh"),
        "#!/bin/bash\r\n#SBATCH -p chem\r\n#SBATCH -n 32\r\n#SBATCH --mem=128G\r\n#SBATCH -t 72:00:00\r\nmodule load intel\r\nmodule load gaussian/16\r\ng16 < a.gjf\r\n",
    )
    .unwrap();

    // Molecule, full route, charge as stated, water, use the job script, exit.
    let output = lab.menu(&lab.work, "1\n\n\n2\n\n0\n");
    let text = stdout(&output);
    assert!(output.status.success(), "{text}");
    assert!(text.contains("charge 1, multiplicity 2"), "{text}");
    assert!(
        text.contains("slurm queue chem, 32 cores, 128 GB, 72:00:00"),
        "{text}"
    );
    assert!(text.contains("cd water"), "{text}");

    let project = lab.work.join("water");
    assert!(project.join("water.gjf").exists());
    assert!(lab.work.join("water.gjf").exists(), "the original stays");

    let gaussian = read(project.join("01-gaussian-optfreq.toml"));
    for line in [
        "charge = 1",
        "multiplicity = 2",
        "cores_per_job = 32",
        "memory_per_job = \"128G\"",
        "walltime = \"72:00:00\"",
        "queue = \"chem\"",
        "mem = \"115GB\"",
        "prelude = \"module load intel\\nmodule load gaussian/16\"",
    ] {
        assert!(
            gaussian.lines().any(|item| item == line),
            "{line}\n{gaussian}"
        );
    }
    let crest = read(project.join("templates/crest-imtd-gc-100c.toml"));
    assert!(
        crest.contains("chrg = 1\nuhf = 1\nalpb = \"water\""),
        "{crest}"
    );
    let route = read(project.join("templates/gaussian-pbe0-631gdp-dcm.gjf"));
    assert!(route.contains("Solvent=Water"), "{route}");
    assert!(route.contains("IEFPCM Water"), "{route}");
    let orca = read(project.join("templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp"));
    assert!(orca.contains("SMDsolvent \"water\""), "{orca}");
    assert!(orca.contains("%maxcore 3072"), "{orca}");
    let sampling = read(project.join("00-crest-100c.toml"));
    assert!(sampling.contains("input = \"water.gjf\""), "{sampling}");
    assert!(sampling.contains("mtd_routes = 8"), "{sampling}");
    assert!(sampling.contains("threads_per_route = 4"), "{sampling}");

    // The menu's own files must satisfy the same checks a typed project gets.
    let check = lab
        .command(&project)
        .args(["check", "--warn-only"])
        .output()
        .unwrap();
    let report = stdout(&check);
    assert!(report.contains("charge consistent"), "{report}");
    assert!(report.contains("multiplicity consistent"), "{report}");
    assert!(!report.contains("FAIL"), "{report}");
}

#[test]
fn cluster_answers_are_only_asked_once() {
    let lab = Lab::new("menu-profile");
    fs::write(lab.work.join("one.gjf"), WATER_GJF).unwrap();
    let first = stdout(&lab.menu(&lab.work, "1\n\n\n\n1\nmyqueue\n\n\n\n\n\n\n0\n"));
    assert!(first.contains("Queue [cpu]"), "{first}");

    fs::write(lab.work.join("two.gjf"), WATER_GJF).unwrap();
    // `one` is now a project and sorts first, so `two` is the third entry after
    // the project and `one.gjf`.
    let second = stdout(&lab.menu(&lab.work, "3\n\n\n\n\n0\n"));
    assert!(second.contains("settings from last time"), "{second}");
    assert!(!second.contains("Queue [cpu]"), "{second}");
    assert!(read(lab.work.join("two/01-gaussian-optfreq.toml")).contains("queue = \"myqueue\""));
}

#[test]
fn an_impossible_spin_state_is_refused() {
    let lab = Lab::new("menu-parity");
    fs::write(
        lab.work.join("water.xyz"),
        "3\n\nO 0 0 0\nH 0 0 0.96\nH 0.93 0 -0.24\n",
    )
    .unwrap();
    // Ten electrons cannot be a doublet; charge 0 multiplicity 1 is then accepted.
    let answers = format!("1\n\n0\n2\n0\n1\n{}", "\n".repeat(9));
    let text = stdout(&lab.menu(&lab.work, &answers));
    assert!(text.contains("do not fit"), "{text}");
    assert!(lab.work.join("water").exists(), "{text}");
}

#[test]
fn the_standard_route_warns_about_elements_its_basis_does_not_cover() {
    let lab = Lab::new("menu-heavy");
    fs::write(lab.work.join("salt.xyz"), "2\n\nBr 0 0 0\nH 0 0 1.4\n").unwrap();
    let text = stdout(&lab.menu(&lab.work, "1\n\n"));
    assert!(text.contains("contains Br"), "{text}");
}

#[test]
fn multi_structure_files_are_named_and_not_offered() {
    let lab = Lab::new("menu-ensemble");
    fs::write(lab.work.join("many.xyz"), "1\n\nH 0 0 0\n1\n\nH 0 0 1\n").unwrap();
    fs::write(lab.work.join("broken.gjf"), "no coordinates here\n").unwrap();
    let text = stdout(&lab.menu(&lab.work, ""));
    assert!(text.contains("many.xyz (2 structures)"), "{text}");
    assert!(text.contains("Could not read: broken.gjf"), "{text}");
    assert!(text.contains("no molecule file yet"), "{text}");
}

#[test]
fn the_quick_route_runs_from_molecule_to_report() {
    let lab = Lab::new("menu-quick");
    lab.program("sbatch", SBATCH_RUNNING_THE_JOB);
    lab.program("crest", CREST_WRITING_TWO_CONFORMERS);
    fs::write(lab.work.join("water.gjf"), WATER_GJF).unwrap();

    // Molecule, quick route, defaults, submit CREST, exit.
    let text = stdout(&lab.menu(&lab.work, "1\n2\n\n\n1\n\n\n\n\n\n\n\n1\n0\n"));
    let project = lab.work.join("water");
    assert!(project.join("outputs/report.html").exists(), "{text}");
    assert!(text.contains("All steps are done"), "{text}");
    assert!(text.contains("outputs/report.html"), "{text}");
}

#[test]
fn a_structure_that_fails_can_be_retried_or_left_out() {
    let lab = Lab::new("menu-failed");
    lab.program("sbatch", SBATCH_RUNNING_THE_JOB);
    lab.program("crest", CREST_WRITING_TWO_CONFORMERS);
    lab.program("g16", GAUSSIAN_FAILING_ON_FRAME_TWO);
    fs::write(lab.work.join("water.gjf"), WATER_GJF).unwrap();
    let project = lab.work.join("water");

    let answers = format!("{}1\n1\n0\n", NEW_PROJECT_WITH_DEFAULTS);
    let text = stdout(&lab.menu(&lab.work, &answers));
    assert!(text.contains("1 structure(s) failed"), "{text}");
    assert!(text.contains("Rerun the failed structures"), "{text}");

    // The option after the status and log entries leaves the structure out.
    let text = stdout(&lab.menu(&project, "4\n0\n"));
    assert!(text.contains("Next: submit to the queue: ORCA"), "{text}");
    assert!(text.contains("Rerun 1 failed structure(s)"), "{text}");
    assert!(project
        .join("outputs/cluster.gaussian-optfreq.xyz")
        .exists());
}

#[test]
fn a_queued_stage_is_waited_for_and_not_started_twice() {
    let lab = Lab::new("menu-wait");
    lab.program("squeue", "#!/bin/sh\necho RUNNING\n");
    lab.program("crest", "#!/bin/sh\ntouch ran-here\n");
    fs::write(lab.work.join("water.gjf"), WATER_GJF).unwrap();
    let project = lab.work.join("water");

    let answers = format!("{}1\n0\n", NEW_PROJECT_WITH_DEFAULTS);
    let text = stdout(&lab.menu(&lab.work, &answers));
    assert!(text.contains("Submitted batch job 4242"), "{text}");
    assert!(text.contains("is queued or running"), "{text}");
    assert!(text.contains("You can exit now"), "{text}");
    assert!(!project.join(".sayukiclus/crest-100c/ran-here").exists());
}

#[test]
fn a_stage_job_that_left_no_result_shows_its_log() {
    let lab = Lab::new("menu-inspect");
    fs::write(lab.work.join("water.gjf"), WATER_GJF).unwrap();
    let project = lab.work.join("water");
    let answers = format!("{}1\n0\n", NEW_PROJECT_WITH_DEFAULTS);
    lab.menu(&lab.work, &answers);
    fs::write(
        project.join(".sayukiclus/crest-100c/stage-4242.out"),
        "crest: out of memory\n",
    )
    .unwrap();

    // squeue reports nothing: the job has gone without writing an output.
    let text = stdout(&lab.menu(&project, "1\n0\n"));
    assert!(text.contains("gave no result"), "{text}");
    assert!(text.contains("crest: out of memory"), "{text}");
    assert!(text.contains("Submit it again"), "{text}");
}

#[test]
fn settings_reach_every_file_that_holds_them() {
    let lab = Lab::new("menu-settings");
    fs::write(lab.work.join("water.gjf"), WATER_GJF).unwrap();
    let project = lab.work.join("water");
    let answers = format!("{}0\n", NEW_PROJECT_WITH_DEFAULTS);
    lab.menu(&lab.work, &answers);

    // Settings, charge to 2, solvent to toluene, queue to gpu, core count to 16.
    let text = stdout(&lab.menu(&project, "2\n1\n2\n3\n6\n5\ngpu\n7\n16\n0\n0\n"));
    assert!(text.contains("Solvent: Toluene"), "{text}");
    assert!(text.contains("Queue: gpu"), "{text}");

    for file in ["01-gaussian-optfreq.toml", "02-orca-final-sp.toml"] {
        let task = read(project.join(file));
        assert!(task.contains("charge = 2"), "{task}");
        assert!(task.contains("queue = \"gpu\""), "{task}");
        assert!(task.contains("cores_per_job = 16"), "{task}");
    }
    assert!(read(project.join("templates/crest-imtd-gc-100c.toml")).contains("alpb = \"toluene\""));
    assert!(
        read(project.join("templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp"))
            .contains("SMDsolvent \"toluene\"")
    );
    let sampling = read(project.join("00-crest-100c.toml"));
    assert!(sampling.contains("mtd_routes = 8"), "{sampling}");
    assert!(sampling.contains("threads_per_route = 2"), "{sampling}");
}

#[test]
fn a_job_script_next_to_the_project_can_be_read_from_settings() {
    let lab = Lab::new("menu-script-later");
    fs::write(lab.work.join("water.gjf"), WATER_GJF).unwrap();
    let answers = format!("{}0\n", NEW_PROJECT_WITH_DEFAULTS);
    lab.menu(&lab.work, &answers);
    let project = lab.work.join("water");
    fs::write(lab.work.join("job.sh"), "#!/bin/bash\n#SBATCH -p later\n").unwrap();

    lab.menu(&project, "2\n13\n\n0\n0\n");
    assert!(read(project.join("01-gaussian-optfreq.toml")).contains("queue = \"later\""));
}

#[test]
fn a_template_with_no_solvent_line_is_named_when_the_solvent_changes() {
    let lab = Lab::new("menu-gas-phase");
    fs::write(lab.work.join("water.gjf"), WATER_GJF).unwrap();
    let answers = format!("{}0\n", NEW_PROJECT_WITH_DEFAULTS);
    lab.menu(&lab.work, &answers);
    let project = lab.work.join("water");
    fs::write(
        project.join("templates/gaussian-pbe0-631gdp-dcm.gjf"),
        "#P PBE1PBE/6-31G(d,p) Opt Freq\n\ngas\n\n{charge} {multiplicity}\n{coordinates}\n\n",
    )
    .unwrap();

    let text = stdout(&lab.menu(&project, "2\n3\n2\n0\n0\n"));
    assert!(text.contains("no solvent line"), "{text}");
    assert!(text.contains("gaussian-pbe0-631gdp-dcm.gjf"), "{text}");
}

#[test]
fn a_project_from_new_says_how_to_use_a_queue_for_crest() {
    let lab = Lab::new("menu-from-new");
    let init = lab
        .command(&lab.work)
        .args(["new", "job"])
        .output()
        .unwrap();
    assert!(init.status.success());
    let project = lab.work.join("job");
    fs::write(project.join("input.xyz"), "1\n\nH 0 0 0\n").unwrap();

    let text = stdout(&lab.menu(&project, "0\n"));
    assert!(text.contains("Next: run CREST"), "{text}");
    assert!(
        text.contains("choose a scheduler in Change settings"),
        "{text}"
    );
}

#[test]
fn a_failing_check_stops_the_step_before_it_is_queued() {
    let lab = Lab::new("menu-preflight");
    fs::write(lab.work.join("water.gjf"), WATER_GJF).unwrap();
    let answers = format!("{}0\n", NEW_PROJECT_WITH_DEFAULTS);
    lab.menu(&lab.work, &answers);
    let project = lab.work.join("water");
    fs::remove_file(lab.fake_bin.join("sbatch")).unwrap();

    let text = stdout(&lab.menu(&project, "1\n0\n"));
    assert!(text.contains("A check failed"), "{text}");
    assert!(text.contains("sbatch"), "{text}");
}

#[test]
fn the_language_choice_is_typed_in_ascii_and_remembered() {
    let lab = Lab::new("menu-language");
    fs::write(lab.work.join("water.gjf"), WATER_GJF).unwrap();
    let mut child = lab
        .command(&lab.work)
        .arg("menu")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"e\n0\n").unwrap();
    let first = stdout(&child.wait_with_output().unwrap());
    assert!(first.contains("退出"), "{first}");
    assert!(first.contains("Exit"), "{first}");

    let output = lab
        .command(&lab.work)
        .arg("menu")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(stdout(&output).contains("Exit"));
}

#[test]
fn submit_refuses_a_sampling_stage_with_no_scheduler_instead_of_running_it_here() {
    let lab = Lab::new("submit-local");
    lab.program("crest", "#!/bin/sh\ntouch ran-here\n");
    let init = lab
        .command(&lab.work)
        .args(["new", "--quick", "job"])
        .output()
        .unwrap();
    assert!(init.status.success());
    let project = lab.work.join("job");
    fs::write(project.join("input.xyz"), "1\n\nH 0 0 0\n").unwrap();

    let output = lab
        .command(&project)
        .args(["submit", "crest-xtb"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("has no scheduler"), "{stderr}");
    assert!(stderr.contains("sayukiclus go crest-xtb"), "{stderr}");
    assert!(!project.join(".sayukiclus/crest-100c/ran-here").exists());
}

#[test]
fn a_sampling_stage_in_the_queue_is_not_submitted_twice() {
    let lab = Lab::new("submit-twice");
    lab.program("squeue", "#!/bin/sh\necho RUNNING\n");
    fs::write(lab.work.join("water.gjf"), WATER_GJF).unwrap();
    let answers = format!("{}1\n0\n", NEW_PROJECT_WITH_DEFAULTS);
    lab.menu(&lab.work, &answers);
    let project = lab.work.join("water");

    let status = stdout(&lab.command(&project).arg("status").output().unwrap());
    let crest = status
        .lines()
        .find(|line| line.starts_with("crest"))
        .unwrap();
    assert!(crest.contains("4242"), "{status}");
    assert!(crest.contains("running"), "{status}");
    assert!(crest.ends_with("wait"), "{status}");

    let again = lab
        .command(&project)
        .args(["submit", "crest"])
        .output()
        .unwrap();
    assert!(!again.status.success());
    let stderr = String::from_utf8_lossy(&again.stderr);
    assert!(stderr.contains("already in the queue"), "{stderr}");
}

#[test]
fn collect_stops_on_failed_frames_unless_told_to_continue() {
    let lab = Lab::new("collect-failed");
    lab.program("sbatch", SBATCH_RUNNING_THE_JOB);
    lab.program("crest", CREST_WRITING_TWO_CONFORMERS);
    lab.program("g16", GAUSSIAN_FAILING_ON_FRAME_TWO);
    fs::write(lab.work.join("water.gjf"), WATER_GJF).unwrap();
    let answers = format!("{}1\n1\n0\n", NEW_PROJECT_WITH_DEFAULTS);
    lab.menu(&lab.work, &answers);
    let project = lab.work.join("water");

    let strict = lab
        .command(&project)
        .args(["collect", "gaussian-optfreq"])
        .output()
        .unwrap();
    assert!(!strict.status.success());
    assert!(!project
        .join("outputs/cluster.gaussian-optfreq.xyz")
        .exists());

    let lenient = lab
        .command(&project)
        .args(["collect", "gaussian-optfreq", "--allow-failed"])
        .output()
        .unwrap();
    assert!(lenient.status.success(), "{:?}", lenient);
    let stderr = String::from_utf8_lossy(&lenient.stderr);
    assert!(
        stderr.contains("continuing without failed frames"),
        "{stderr}"
    );
    assert!(project
        .join("outputs/cluster.gaussian-optfreq.xyz")
        .exists());

    let misplaced = lab
        .command(&project)
        .args(["failed", "gaussian-optfreq", "--allow-failed"])
        .output()
        .unwrap();
    assert!(!misplaced.status.success());
}

#[test]
fn unknown_menu_options_are_rejected() {
    let lab = Lab::new("menu-options");
    let output = lab
        .command(&lab.work)
        .args(["menu", "--lang", "fr"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let output = lab
        .command(&lab.work)
        .args(["menu", "--help"])
        .output()
        .unwrap();
    assert!(stdout(&output).contains("--lang"));
}
