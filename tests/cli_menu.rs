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

// The failure prints as real Gaussian prints it: the cause, the termination line,
// and then a crash dump, so anything reading the tail of the log sees only registers.
// Reaches a new geometry and runs out of steps once, then converges from wherever it
// was restarted. Each run records the input it was given.
const GAUSSIAN_OUT_OF_STEPS_ONCE: &str = r#"#!/bin/sh
cat > received.gjf
if [ ! -f first-run ]; then
  touch first-run
  echo '                         Standard orientation:'
  echo ' ---------------------------------------------------------------------'
  echo ' Center     Atomic      Atomic             Coordinates (Angstroms)'
  echo ' Number     Number       Type             X           Y           Z'
  echo ' ---------------------------------------------------------------------'
  echo '      1          8           0        7.000000    7.000000    7.000000'
  echo '      2          1           0        7.000000    7.000000    7.960000'
  echo '      3          1           0        7.930000    7.000000    6.760000'
  echo ' ---------------------------------------------------------------------'
  echo ' Optimization stopped.'
  echo '    -- Number of steps exceeded,  NStep= 100'
  echo ' Error termination via Lnk1e in /opt/g16/l9999.exe'
  exit 1
fi
echo ' SCF Done:  E(RPBE1PBE) =  -76.200000     A.U. after   10 cycles'
echo ' Normal termination of Gaussian'
"#;

// One saddle point among the collected frames, with a Gaussian-style frequency table.
// Frame 2 is a saddle point. Frame 1 is a minimum whose "Low frequencies ---" line,
// which also lists rotations and translations, holds a negative value, as many real
// minima do: it must not be counted.
const GAUSSIAN_WITH_A_SADDLE_POINT: &str = r#"#!/bin/sh
cat >/dev/null
first=1595.00
case "$PWD" in *frame_000002) first=-120.00;; esac
echo ' SCF Done:  E(RPBE1PBE) =  -76.200000     A.U. after   10 cycles'
echo ' Low frequencies ---  -45.7600   -0.0011    0.0009    0.0012   12.3000   20.1000'
echo ' Harmonic frequencies (cm**-1)'
echo " Frequencies --  $first   3657.00   3756.00"
echo ' Normal termination of Gaussian'
"#;

const GAUSSIAN_FAILING_ON_FRAME_TWO: &str = r#"#!/bin/sh
cat >/dev/null
case "$PWD" in
  *frame_000002)
    echo ' The combination of multiplicity 1 and     1 electrons is impossible.'
    echo ' Error termination via Lnk1e in /opt/g16/l301.exe'
    echo 'Error: segmentation violation'
    echo '   rax 0x0000000000000000, rbx 0x000000005a14f498'
    exit 1;;
esac
echo ' SCF Done:  E(RPBE1PBE) =  -76.200000     A.U. after   10 cycles'
echo ' Harmonic frequencies (cm**-1)'
echo ' Frequencies --  1595.00   3657.00   3756.00'
echo ' Normal termination of Gaussian'
"#;

// The smallest molecule with a rotatable bond: the H-O-O-H torsion.
const PEROXIDE_XYZ: &str = "4\n\nO 0 0.7 0\nO 0 -0.7 0\nH 0.9 0.9 0.1\nH -0.5 -0.9 0.8\n";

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
            .arg("menu")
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

// Tests of the no-modules path cannot make a host forget a module system it has.
fn host_has_modules() -> bool {
    ["MODULESHOME", "MODULEPATH", "LMOD_CMD", "LMOD_DIR"]
        .iter()
        .any(|name| std::env::var_os(name).is_some())
        || fs::read_dir("/etc/profile.d").is_ok_and(|entries| {
            entries.filter_map(|entry| entry.ok()).any(|entry| {
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                name.contains("module") || name.contains("lmod")
            })
        })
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
fn a_multi_structure_file_starts_at_the_gaussian_step() {
    let lab = Lab::new("menu-ensemble");
    fs::write(
        lab.work.join("many.xyz"),
        "2\n\nH 0 0 0\nH 0 0 0.74\n2\n\nH 0 0 0\nH 0 0 0.80\n",
    )
    .unwrap();
    fs::write(lab.work.join("broken.gjf"), "no coordinates here\n").unwrap();
    // Charge, multiplicity, solvent, then the cluster questions, then exit.
    let text = stdout(&lab.menu(&lab.work, "1\n\n\n\n1\n\n\n\n\n\n\n\n0\n"));
    assert!(text.contains("many.xyz (2 structures"), "{text}");
    assert!(text.contains("Could not read: broken.gjf"), "{text}");
    assert!(text.contains("CREST sampling is skipped"), "{text}");
    assert!(
        text.contains("1. Gaussian optimization and frequencies"),
        "{text}"
    );

    let project = lab.work.join("many");
    let index = read(project.join("sayuki.project.toml"));
    assert!(!index.contains("[stage.crest]"), "{index}");
    assert!(index.contains("[stage.gaussian-optfreq]"), "{index}");
    let gaussian = read(project.join("01-gaussian-optfreq.toml"));
    assert!(gaussian.contains("input = \"many.xyz\""), "{gaussian}");
    assert!(!gaussian.contains("topology_"), "{gaussian}");
    assert!(!project.join("00-crest-100c.toml").exists());
    assert!(!project.join("run-fast.sh").exists());
    // The project still reads back, with its solvent taken from the Gaussian template.
    let again = stdout(&lab.menu(&project, "0\n"));
    assert!(again.contains("solvent Dichloromethane"), "{again}");
    assert!(!again.contains("CREST at"), "{again}");
}

#[test]
fn bonds_of_a_molecule_can_be_rotated_into_a_new_start_file() {
    let lab = Lab::new("menu-gentor");
    fs::write(lab.work.join("peroxide.xyz"), PEROXIDE_XYZ).unwrap();
    // Generate, rotate bonds, Enter for the count. One torsion has few distinct
    // states, so this must stop short of the count without failing.
    let text = stdout(&lab.menu(&lab.work, "2\n1\n\n0\n"));
    assert!(text.contains("Gentor generated 2 frame(s)"), "{text}");
    assert!(
        text.contains("peroxide-conformers.xyz (2 structures"),
        "{text}"
    );
}

#[test]
fn a_molecule_with_nothing_to_rotate_is_explained_in_the_menu() {
    let lab = Lab::new("menu-gentor-rigid");
    fs::write(lab.work.join("water.gjf"), WATER_GJF).unwrap();
    let output = lab.menu(&lab.work, "2\n1\n\n0\n");
    assert!(output.status.success());
    assert!(
        stdout(&output).contains("That did not work"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn molecules_can_be_assembled_into_clusters() {
    let lab = Lab::new("menu-genmer");
    fs::write(
        lab.work.join("water.xyz"),
        "3\n\nO 0 0 0\nH 0 0 0.96\nH 0.93 0 -0.24\n",
    )
    .unwrap();
    // Generate, assemble, two copies of the one molecule, at most 2, then exit.
    let text = stdout(&lab.menu(&lab.work, "2\n2\n2\n2\n0\n"));
    assert!(
        text.contains("water-cluster.xyz (2 structures, 6 atoms each)"),
        "{text}"
    );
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
    // The reason is on the screen without asking for a log.
    assert!(
        text.contains(
            "Frame(s) 2: The combination of multiplicity 1 and 1 electrons is impossible."
        ),
        "{text}"
    );
    assert!(
        text.contains("The charge and multiplicity do not fit"),
        "{text}"
    );

    let log = stdout(
        &lab.command(&project)
            .args(["log", "gaussian-optfreq", "2"])
            .output()
            .unwrap(),
    );
    assert!(log.contains("Reason: The combination"), "{log}");
    assert!(log.contains("Advice: The charge"), "{log}");
    let failed = stdout(
        &lab.command(&project)
            .args(["failed", "gaussian-optfreq"])
            .output()
            .unwrap(),
    );
    assert!(failed.contains("Why they failed:"), "{failed}");
    let retry = stdout(
        &lab.command(&project)
            .args(["retry", "gaussian-optfreq"])
            .output()
            .unwrap(),
    );
    assert!(retry.contains("will fail the same way"), "{retry}");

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
    let text = stdout(&lab.menu(&project, "2\n1\n2\n3\n6\n9\ngpu\n11\n16\n0\n0\n"));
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
fn a_method_change_reaches_the_template_and_every_record_of_it() {
    let lab = Lab::new("menu-method");
    fs::write(lab.work.join("water.gjf"), WATER_GJF).unwrap();
    let project = lab.work.join("water");
    let answers = format!("{}0\n", NEW_PROJECT_WITH_DEFAULTS);
    lab.menu(&lab.work, &answers);

    // Settings, Gaussian level, ORCA level, then toluene.
    let text = stdout(&lab.menu(
        &project,
        "2\n4\nM062X\ndef2SVP\nnone\n5\nr2SCAN-3c\nnone\n3\n6\n0\n0\n",
    ));
    assert!(
        text.contains("Gaussian method/basis: M062X/def2SVP"),
        "{text}"
    );
    assert!(text.contains("ORCA method/basis: r2SCAN-3c"), "{text}");
    assert!(
        text.contains("Gaussian M062X/def2SVP, ORCA r2SCAN-3c"),
        "{text}"
    );

    let gjf = read(project.join("templates/gaussian-pbe0-631gdp-dcm.gjf"));
    assert!(gjf.contains("#P M062X/def2SVP Opt Freq"), "{gjf}");
    assert!(
        gjf.contains("SayukiClus M062X optfreq IEFPCM Toluene"),
        "{gjf}"
    );
    let inp = read(project.join("templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp"));
    assert!(inp.contains("! r2SCAN-3c TightSCF"), "{inp}");

    // What ends up in the final XYZ comments has to name what was computed.
    let combine = read(project.join("04-combine-free-energy.toml"));
    assert!(
        combine.contains("E_ORCA(r2SCAN-3c/SMD-toluene)"),
        "{combine}"
    );
    assert!(
        combine.contains("Gcorr_Gaussian(M062X/def2SVP/IEFPCM-Toluene)"),
        "{combine}"
    );
    let index = read(project.join("sayuki.project.toml"));
    assert!(index.contains("Gaussian M062X/def2SVP optfreq"), "{index}");
    assert!(index.contains("ORCA r2SCAN-3c single points"), "{index}");
}

#[test]
fn sampling_temperature_and_length_can_be_set() {
    let lab = Lab::new("menu-sampling");
    fs::write(lab.work.join("water.gjf"), WATER_GJF).unwrap();
    let project = lab.work.join("water");
    let answers = format!("{}0\n", NEW_PROJECT_WITH_DEFAULTS);
    let text = stdout(&lab.menu(&lab.work, &answers));
    assert!(text.contains("CREST at 373.15 K"), "{text}");
    assert!(!read(project.join("00-crest-100c.toml")).contains("\nargs ="));

    let text = stdout(&lab.menu(&project, "2\n6\n298.15\n7\n2\n50\n0\n0\n"));
    assert!(text.contains("Sampling temperature (K): 298.15"), "{text}");
    assert!(text.contains("Sampling length (ps): 50"), "{text}");
    assert!(read(project.join("templates/crest-imtd-gc-100c.toml")).contains("temp = 298.15"));
    let stage = read(project.join("00-crest-100c.toml"));
    assert!(stage.contains("temperature = 298.15"), "{stage}");
    assert!(stage.contains("args = \"-mdlen 50\""), "{stage}");
    assert!(read(project.join("sayuki.project.toml")).contains("sampling at 298.15 K"));

    // And back to CREST's own choice.
    let text = stdout(&lab.menu(&project, "2\n7\n1\n0\n0\n"));
    assert!(
        text.contains("Sampling length (ps): chosen by CREST"),
        "{text}"
    );
    assert!(read(project.join("00-crest-100c.toml")).contains("args = \"\""));
}

#[test]
fn a_failed_optimization_can_continue_from_its_last_geometry() {
    let lab = Lab::new("menu-continue");
    lab.program("sbatch", SBATCH_RUNNING_THE_JOB);
    lab.program("crest", CREST_WRITING_TWO_CONFORMERS);
    lab.program("g16", GAUSSIAN_OUT_OF_STEPS_ONCE);
    fs::write(lab.work.join("water.gjf"), WATER_GJF).unwrap();
    let project = lab.work.join("water");

    let answers = format!("{}1\n1\n0\n", NEW_PROJECT_WITH_DEFAULTS);
    let text = stdout(&lab.menu(&lab.work, &answers));
    assert!(text.contains("Number of steps exceeded"), "{text}");
    assert!(text.contains("from their last geometry"), "{text}");

    // The first choice continues; a job runs at once under this fake scheduler.
    let text = stdout(&lab.menu(&project, "1\n0\n"));
    assert!(text.contains("Retrying failed frame(s)"), "{text}");
    let frame = project.join(".sayukiclus/gaussian-optfreq/frame_000001");
    let received = read(frame.join("received.gjf"));
    assert!(received.contains("7.00000000"), "{received}");
    assert!(frame.join("restart.used.xyz").exists());
    assert!(!frame.join("restart.xyz").exists());
}

#[test]
fn a_resubmitted_frame_is_waiting_rather_than_failed() {
    let lab = Lab::new("menu-resubmit");
    lab.program("sbatch", SBATCH_RUNNING_THE_JOB);
    lab.program("crest", CREST_WRITING_TWO_CONFORMERS);
    lab.program("g16", GAUSSIAN_FAILING_ON_FRAME_TWO);
    fs::write(lab.work.join("water.gjf"), WATER_GJF).unwrap();
    let project = lab.work.join("water");
    let answers = format!("{}1\n1\n0\n", NEW_PROJECT_WITH_DEFAULTS);
    lab.menu(&lab.work, &answers);

    // The next job stays in the queue, and a second Enter must not submit again.
    lab.program("sbatch", SBATCH_QUEUEING_THE_JOB);
    lab.program(
        "squeue",
        "#!/bin/sh\ncase \"$*\" in *4242*) echo 'PENDING';; esac\n",
    );
    let text = stdout(&lab.menu(&project, "1\n0\n"));
    assert!(text.contains("Retrying failed frame(s): 2"), "{text}");
    assert!(text.contains("is queued or running"), "{text}");
}

#[test]
fn a_saddle_point_is_pointed_out_when_its_stage_is_collected() {
    let lab = Lab::new("menu-saddle");
    lab.program("sbatch", SBATCH_RUNNING_THE_JOB);
    lab.program("crest", CREST_WRITING_TWO_CONFORMERS);
    lab.program("g16", GAUSSIAN_WITH_A_SADDLE_POINT);
    fs::write(lab.work.join("water.gjf"), WATER_GJF).unwrap();
    let answers = format!("{}1\n1\n1\n0\n", NEW_PROJECT_WITH_DEFAULTS);
    let text = stdout(&lab.menu(&lab.work, &answers));
    assert!(
        text.contains("Warning: frame(s) 2 have imaginary frequencies"),
        "{text}"
    );
    assert!(
        text.contains("Frequencies: read 2 frame(s) from the \"Frequencies --\" table"),
        "{text}"
    );
    assert!(
        text.contains("frame 2 has 1 imaginary, lowest -120.0 cm^-1."),
        "{text}"
    );
    assert!(!text.contains("frame 1 has"), "{text}");
}

#[test]
fn collecting_minima_says_that_none_has_an_imaginary_frequency() {
    let lab = Lab::new("menu-minima");
    lab.program("sbatch", SBATCH_RUNNING_THE_JOB);
    lab.program("crest", CREST_WRITING_TWO_CONFORMERS);
    lab.program(
        "g16",
        &GAUSSIAN_WITH_A_SADDLE_POINT.replace("first=-120.00", "first=88.00"),
    );
    fs::write(lab.work.join("water.gjf"), WATER_GJF).unwrap();
    let answers = format!("{}1\n1\n1\n0\n", NEW_PROJECT_WITH_DEFAULTS);
    let text = stdout(&lab.menu(&lab.work, &answers));
    assert!(
        text.contains("read 2 frame(s)") && text.contains("none has an imaginary frequency"),
        "{text}"
    );
    assert!(!text.contains("have imaginary frequencies"), "{text}");
}

#[test]
fn a_machine_with_no_module_system_gets_no_module_lines() {
    if host_has_modules() {
        return;
    }
    let lab = Lab::new("menu-no-modules");
    fs::remove_file(lab.fake_bin.join("module")).unwrap();
    lab.program("crest", "#!/bin/sh\nexit 0\n");
    fs::write(lab.work.join("water.gjf"), WATER_GJF).unwrap();
    fs::write(
        lab.work.join("job.sh"),
        "#!/bin/bash\n#SBATCH -p local\n#SBATCH -c 4\ng16 < a.gjf\n",
    )
    .unwrap();
    // Molecule, route, spin, solvent, then use the job script.
    let text = stdout(&lab.menu(&lab.work, "1\n\n\n\n1\n1\n0\n"));
    let project = lab.work.join("water");
    for file in [
        "00-crest-100c.toml",
        "01-gaussian-optfreq.toml",
        "02-orca-final-sp.toml",
    ] {
        let task = read(project.join(file));
        assert!(task.contains("prelude = \"\""), "{file}: {task}");
    }
    // Without a load line, a program that is not here is reported before queueing.
    let text2 = stdout(
        &lab.command(&project)
            .args(["check", "--warn-only"])
            .output()
            .unwrap(),
    );
    assert!(text2.contains("g16: not found in PATH"), "{text}\n{text2}");

    // A project from `new` keeps its template lines, and `check` refuses them here.
    let scaffold = lab.work.join("scaffold");
    lab.command(&lab.work)
        .args(["new", "scaffold"])
        .output()
        .unwrap();
    fs::write(scaffold.join("input.xyz"), "1\n0 1\nH 0 0 0\n").unwrap();
    let check = lab.command(&scaffold).arg("check").output().unwrap();
    assert!(!check.status.success());
    let text = stdout(&check);
    assert!(text.contains("no module system"), "{text}");
}

#[test]
fn a_job_script_next_to_the_project_can_be_read_from_settings() {
    let lab = Lab::new("menu-script-later");
    fs::write(lab.work.join("water.gjf"), WATER_GJF).unwrap();
    let answers = format!("{}0\n", NEW_PROJECT_WITH_DEFAULTS);
    lab.menu(&lab.work, &answers);
    let project = lab.work.join("water");
    fs::write(lab.work.join("job.sh"), "#!/bin/bash\n#SBATCH -p later\n").unwrap();

    lab.menu(&project, "2\n17\n\n0\n0\n");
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

// The stage job already ran CREST on a compute node and wrote its ensemble.
// Collecting the stage used to start CREST again on the login node, where a
// real search runs for minutes with no output and looks like a hang.
#[test]
fn collecting_a_sampling_stage_reads_its_job_output_without_running_crest_again() {
    let lab = Lab::new("collect-sample");
    lab.program("sbatch", SBATCH_RUNNING_THE_JOB);
    let runs = lab.root.join("crest-runs");
    lab.program(
        "crest",
        &format!(
            "#!/bin/sh\necho run >> '{}'\n{}",
            runs.display(),
            CREST_WRITING_TWO_CONFORMERS.trim_start_matches("#!/bin/sh\n")
        ),
    );
    fs::write(lab.work.join("water.gjf"), WATER_GJF).unwrap();
    let answers = format!("{}1\n0\n", NEW_PROJECT_WITH_DEFAULTS);
    lab.menu(&lab.work, &answers);
    let project = lab.work.join("water");
    assert_eq!(read(runs.clone()).lines().count(), 1);

    let collect = lab
        .command(&project)
        .args(["collect", "crest"])
        .output()
        .unwrap();
    assert!(collect.status.success(), "{:?}", collect);
    assert!(stdout(&collect).contains("Reused existing CREST output"));
    assert_eq!(read(runs.clone()).lines().count(), 1);

    lab.program("squeue", "#!/bin/sh\necho RUNNING\n");
    let queued = lab
        .command(&project)
        .args(["collect", "crest"])
        .output()
        .unwrap();
    assert!(!queued.status.success());
    let stderr = String::from_utf8_lossy(&queued.stderr);
    assert!(stderr.contains("still in the queue"), "{stderr}");

    lab.program("squeue", "#!/bin/sh\nexit 0\n");
    fs::remove_file(project.join(".sayukiclus/crest-100c/crest_conformers.xyz")).unwrap();
    let missing = lab
        .command(&project)
        .args(["collect", "crest"])
        .output()
        .unwrap();
    assert!(!missing.status.success());
    let stderr = String::from_utf8_lossy(&missing.stderr);
    assert!(stderr.contains("nothing to collect"), "{stderr}");
    assert_eq!(read(runs).lines().count(), 1);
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
    let stderr = String::from_utf8_lossy(&strict.stderr);
    assert!(
        stderr.contains("The combination of multiplicity 1 and 1 electrons is impossible."),
        "{stderr}"
    );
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
        .args(["menu", "--nonsense"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let output = lab
        .command(&lab.work)
        .args(["menu", "--help"])
        .output()
        .unwrap();
    assert!(stdout(&output).contains("guided menu"));
}
