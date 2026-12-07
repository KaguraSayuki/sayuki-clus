//! `sayukiclus job` and `sayukiclus site`, end to end with fake programs.
//!
//! Each test makes its own `SAYUKICLUS_HOME` with a `site.toml` whose
//! `[programs.X] command` points at a fake program written by the test, so nothing
//! depends on the machine's PATH and `SAYUKICLUS_SITE` is cleared. The fakes print
//! lines cut from real program output (the markers in `sayuki_core::evidence`, which
//! were checked against xTB 6.7.1, ORCA 6.1.1, Gaussian 16, and the CREST 3 source)
//! and decide what to print from the structure ID, which is the name of the
//! calculation's work directory. No real log, structure, path, or host enters the
//! repository: the molecules are butane, an allyl radical, and a bare Pd(N)5 core,
//! built here.

mod common;

use common::{bin, temp_dir};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[cfg(unix)]
fn write_program(path: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt;
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

type Atoms = Vec<(&'static str, [f64; 3])>;

// Anti n-butane: C1-C2-C3-C4, then the hydrogens of C1, C2, C3, and C4.
fn butane() -> Atoms {
    vec![
        ("C", [0.000000, 0.000000, 0.000000]),
        ("C", [1.530000, 0.000000, 0.000000]),
        ("C", [2.040724, 1.442241, 0.000000]),
        ("C", [3.570724, 1.442241, 0.000000]),
        ("H", [-0.363849, 0.513740, -0.889823]),
        ("H", [-0.363849, -1.027479, 0.000000]),
        ("H", [-0.363849, 0.513740, 0.889823]),
        ("H", [1.892817, -0.514469, 0.889823]),
        ("H", [1.892817, -0.514469, -0.889823]),
        ("H", [1.677908, 1.956711, 0.889823]),
        ("H", [1.677908, 1.956711, -0.889823]),
        ("H", [3.934574, 0.928502, -0.889823]),
        ("H", [3.934574, 2.469721, 0.000000]),
        ("H", [3.934574, 0.928502, 0.889823]),
    ]
}

// Turns the C3 end of butane about the C2-C3 bond, which changes the C1-C2-C3-C4
// torsion and no bond.
fn rotate_c3_end(atoms: &Atoms, degrees: f64) -> Atoms {
    let origin = atoms[2].1;
    let axis = {
        let raw = [
            origin[0] - atoms[1].1[0],
            origin[1] - atoms[1].1[1],
            origin[2] - atoms[1].1[2],
        ];
        let norm = (raw[0] * raw[0] + raw[1] * raw[1] + raw[2] * raw[2]).sqrt();
        [raw[0] / norm, raw[1] / norm, raw[2] / norm]
    };
    let (sin, cos) = degrees.to_radians().sin_cos();
    atoms
        .iter()
        .enumerate()
        .map(|(index, (symbol, position))| {
            if ![3, 9, 10, 11, 12, 13].contains(&index) {
                return (*symbol, *position);
            }
            let v = [
                position[0] - origin[0],
                position[1] - origin[1],
                position[2] - origin[2],
            ];
            let dot = axis[0] * v[0] + axis[1] * v[1] + axis[2] * v[2];
            let cross = [
                axis[1] * v[2] - axis[2] * v[1],
                axis[2] * v[0] - axis[0] * v[2],
                axis[0] * v[1] - axis[1] * v[0],
            ];
            let mut out = [0.0; 3];
            for k in 0..3 {
                out[k] = origin[k] + v[k] * cos + cross[k] * sin + axis[k] * dot * (1.0 - cos);
            }
            (*symbol, out)
        })
        .collect()
}

fn xyz(atoms: &Atoms, comment: &str) -> String {
    let mut text = format!("{}\n{comment}\n", atoms.len());
    for (symbol, [x, y, z]) in atoms {
        text.push_str(&format!("{symbol} {x:.6} {y:.6} {z:.6}\n"));
    }
    text
}

// Five CREST conformers of butane: four torsions, then one whose C4 end is pulled
// 1.6 A away, which the topology check must hold.
fn crest_ensemble() -> String {
    let base = butane();
    let mut text = String::new();
    for (degrees, energy) in [
        (0.0, -13.10000000),
        (-120.0, -13.09856574),
        (-80.0, -13.09700000),
        (-40.0, -13.09500000),
    ] {
        text.push_str(&xyz(
            &rotate_c3_end(&base, degrees),
            &format!("  {energy:.8}"),
        ));
    }
    let mut broken = base.clone();
    for index in [3, 11, 12, 13] {
        broken[index].1[0] += 1.6;
    }
    text.push_str(&xyz(&broken, "  -13.09400000"));
    text
}

// CREST 3 ends with "CREST terminated normally." (src/sigterm.f90) and writes its
// ranked ensemble with the energy as the whole comment line.
fn fake_crest(dir: &Path) -> PathBuf {
    let ensemble = dir.join("conformers.xyz");
    fs::write(&ensemble, crest_ensemble()).unwrap();
    let path = dir.join("fake-crest");
    write_program(
        &path,
        &format!(
            "#!/bin/sh\ncp '{}' crest_conformers.xyz\necho ' CREST terminated normally.'\n",
            ensemble.display()
        ),
    );
    path
}

// The orientation table Gaussian prints, built from the coordinates of the input
// it reads on stdin, or from `$geometry` when the test moves atoms.
const GAUSSIAN_ORIENTATION: &str = r#"orientation() {
  echo "                          Input orientation:"
  echo " ---------------------------------------------------------------------"
  echo " Center     Atomic      Atomic             Coordinates (Angstroms)"
  echo " Number     Number       Type             X           Y           Z"
  echo " ---------------------------------------------------------------------"
  printf '%s\n' "$1" | awk 'BEGIN{n["H"]=1;n["C"]=6;n["N"]=7;n["O"]=8;n["Pd"]=46}{printf " %6d %10d %11d %15.6f %11.6f %11.6f\n", NR, n[$1], 0, $2, $3, $4}'
  echo " ---------------------------------------------------------------------"
}
input=$(cat)
coords=$(printf '%s\n' "$input" | awk 'f&&NF==0{exit} f{print} /^-?[0-9]+ +[0-9]+ *$/{f=1}')
id=$(basename "$PWD")
"#;

// Gaussian 16 for the standard route's `Opt Freq` step: c001 and c004 converge,
// c002 converges to a saddle point with one imaginary frequency, and c003 runs out
// of optimization cycles, with the lines Gaussian prints for each. A retry of c003
// converges: its first attempt's directory, `c003.attempt1`, is then beside it.
fn fake_gaussian_optfreq(dir: &Path) -> PathBuf {
    let path = dir.join("fake-g16");
    let script = format!(
        r#"#!/bin/sh
{GAUSSIAN_ORIENTATION}
case "$id" in
  c001) e=-158.123456 ;;
  c002) e=-158.122900 ;;
  c003) e=-158.122500 ;;
  *) e=-158.121500 ;;
esac
echo " Berny optimization."
orientation "$coords"
echo " SCF Done:  E(RPBE1PBE) =  $e     A.U. after   10 cycles"
if [ "$id" = c003 ] && [ ! -d ../c003.attempt1 ]; then
  echo " Optimization stopped."
  echo "    -- Number of steps exceeded,  NStep=   3"
  echo " Error termination via Lnk1e in /opt/g16/l103.exe at Mon Jan  5 10:00:00 2026."
  exit 1
fi
echo "    -- Stationary point found."
orientation "$coords"
echo " SCF Done:  E(RPBE1PBE) =  $e     A.U. after    1 cycles"
low=120.5
if [ "$id" = c002 ]; then
  echo " ******    1 imaginary frequencies (negative Signs) ****** "
  low=-303.7296
fi
echo " Harmonic frequencies (cm**-1), IR intensities (KM/Mole), Raman scattering"
awk -v low="$low" 'BEGIN{{for(i=1;i<=36;i++){{f[i]=(i==1)?low:100+i*85}}; for(i=1;i<=36;i+=3) printf " Frequencies --  %10.4f  %10.4f  %10.4f\n", f[i], f[i+1], f[i+2]}}'
echo " Normal termination of Gaussian 16 at Mon Jan  5 10:00:00 2026."
"#
    );
    write_program(&path, &script);
    path
}

// ORCA 6 single points; the counter file records each calculation that ran.
fn fake_orca(dir: &Path) -> PathBuf {
    let path = dir.join("fake-orca");
    write_program(
        &path,
        &format!(
            r#"#!/bin/sh
id=$(basename "$PWD")
echo "$id" >> '{}'
case "$id" in
  c001) e=-158.512345678 ;;
  *) e=-158.510845678 ;;
esac
echo "               *                SCF CONVERGED AFTER  12 CYCLES     *"
echo "FINAL SINGLE POINT ENERGY      $e"
echo "                             ****ORCA TERMINATED NORMALLY****"
"#,
            dir.join("orca-runs").display()
        ),
    );
    path
}

fn write_site(home: &Path, programs: &[(&str, &Path)]) {
    fs::create_dir_all(home).unwrap();
    let mut text = String::from("schema = 1\n");
    for (program, path) in programs {
        text.push_str(&format!(
            "\n[programs.{program}]\ncommand = '{}'\n",
            path.display()
        ));
    }
    fs::write(home.join("site.toml"), text).unwrap();
}

fn sayukiclus(dir: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new(bin())
        .args(args)
        .current_dir(dir)
        .env("SAYUKICLUS_HOME", home)
        .env_remove("SAYUKICLUS_SITE")
        .output()
        .unwrap()
}

fn stdout(output: &Output) -> String {
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

// A command that must refuse; returns what it said on stderr.
fn refused(output: &Output) -> String {
    assert!(
        !output.status.success(),
        "stdout:\n{}",
        String::from_utf8_lossy(&output.stdout)
    );
    String::from_utf8_lossy(&output.stderr).into_owned()
}

// A standard-route butane job with fake CREST, Gaussian, and ORCA. `edit` changes
// the job.toml that `job new` wrote. Returns the home and the job directory.
#[cfg(unix)]
fn standard_job(name: &str, edit: impl FnOnce(String) -> String) -> (PathBuf, PathBuf) {
    let dir = temp_dir(name);
    let home = dir.join("home");
    let crest = fake_crest(&dir);
    let gaussian = fake_gaussian_optfreq(&dir);
    let orca = fake_orca(&dir);
    write_site(
        &home,
        &[("crest", &crest), ("gaussian", &gaussian), ("orca", &orca)],
    );
    fs::write(dir.join("butane.xyz"), xyz(&butane(), "butane")).unwrap();
    stdout(&sayukiclus(&dir, &home, &["job", "new", "butane.xyz"]));
    let job = dir.join("butane");
    let toml = fs::read_to_string(job.join("job.toml")).unwrap();
    fs::write(job.join("job.toml"), edit(toml)).unwrap();
    (home, job)
}

fn state(job: &Path) -> serde_json::Value {
    serde_json::from_str(&fs::read_to_string(job.join(".sayuki/state.json")).unwrap()).unwrap()
}

#[cfg(unix)]
#[test]
fn quick_route_holds_a_broken_conformer_and_ranks_the_rest() {
    let dir = temp_dir("job-quick");
    let home = dir.join("home");
    let crest = fake_crest(&dir);
    write_site(&home, &[("crest", &crest)]);
    fs::write(dir.join("butane.xyz"), xyz(&butane(), "butane")).unwrap();

    let created = stdout(&sayukiclus(
        &dir,
        &home,
        &["job", "new", "butane.xyz", "--quick"],
    ));
    assert!(
        created.contains("Route: sample (crest sample)"),
        "{created}"
    );
    let job = dir.join("butane");
    let toml = fs::read_to_string(job.join("job.toml")).unwrap();
    assert!(
        toml.contains("charge = 0  # butane.xyz does not say"),
        "{toml}"
    );
    assert!(toml.contains("preset = \"quick\""), "{toml}");

    let check = stdout(&sayukiclus(&job, &home, &["job", "check"]));
    assert!(
        check.contains("ok    step sample (crest sample): method gfn2, keep wide"),
        "{check}"
    );
    assert!(check.contains("ok    CREST: found"), "{check}");

    let ran = stdout(&sayukiclus(&job, &home, &["job", "go"]));
    assert!(
        ran.contains("5 conformers: 4 converged, 1 suspicious; kept 4"),
        "{ran}"
    );
    assert!(
        ran.contains("sample c005 suspicious  bond C3-C4 broken (1.53 -> 3.13 A)"),
        "{ran}"
    );
    // The final keep has a 3 kcal/mol window, so c004 at 3.1 kcal/mol is dropped
    // there, after passing the sampling step's 6 kcal/mol window.
    assert!(
        ran.contains("Final (E = sample.E, 298.15 K): 3 structures"),
        "{ran}"
    );
    assert!(ran.contains("The route is finished."), "{ran}");

    let script = fs::read_to_string(job.join(".sayuki/sample/input/run.sh")).unwrap();
    assert!(
        script.contains("input.xyz --gfn2 --chrg 0 --uhf 0 -T 1 > run.log 2>&1"),
        "{script}"
    );

    let ensemble = fs::read_to_string(job.join("results/ensemble.xyz")).unwrap();
    let ids = ensemble
        .lines()
        .filter_map(|line| line.strip_prefix("id="))
        .map(|line| line.split_whitespace().next().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(ids, ["c001", "c002", "c003"]);
    assert!(
        ensemble.contains("id=c001 E=-13.1000000000 dE_kcal=0.000"),
        "{ensemble}"
    );

    let state = state(&job);
    assert_eq!(state["structures"]["c005"]["parent"], "input");
    assert_eq!(state["steps"][0]["results"]["c005"]["state"], "suspicious");
    assert_eq!(state["steps"][0]["kept"].as_array().unwrap().len(), 4);
    assert!(state["final_result"]["dropped"]["c004"]
        .as_str()
        .unwrap()
        .contains("final"));

    let again = stdout(&sayukiclus(&job, &home, &["job", "go"]));
    assert!(again.contains("Every step of butane has run"), "{again}");
    let status = stdout(&sayukiclus(&job, &home, &["job", "status"]));
    assert!(
        status.contains("done     sample (crest sample)"),
        "{status}"
    );
    assert!(status.contains("Held structures:"), "{status}");
}

#[cfg(unix)]
#[test]
fn standard_route_holds_saddle_points_and_unconverged_structures() {
    let dir = temp_dir("job-standard");
    let home = dir.join("home");
    let crest = fake_crest(&dir);
    let gaussian = fake_gaussian_optfreq(&dir);
    let orca = fake_orca(&dir);
    write_site(
        &home,
        &[("crest", &crest), ("gaussian", &gaussian), ("orca", &orca)],
    );
    fs::write(dir.join("butane.xyz"), xyz(&butane(), "butane")).unwrap();
    stdout(&sayukiclus(
        &dir,
        &home,
        &["job", "new", "butane.xyz", "--solvent", "water"],
    ));
    let job = dir.join("butane");

    let first = stdout(&sayukiclus(&job, &home, &["job", "go"]));
    assert!(first.contains("for step dft (4 structures)"), "{first}");
    let status = stdout(&sayukiclus(&job, &home, &["job", "status"]));
    assert!(
        status.contains("next     dft (gaussian optfreq): 4 structures to run"),
        "{status}"
    );

    let dft = stdout(&sayukiclus(&job, &home, &["job", "go"]));
    assert!(
        dft.contains("2 converged, 1 unconverged, 1 suspicious; kept 2"),
        "{dft}"
    );
    assert!(
        dft.contains("dft c002 suspicious  1 imaginary frequency, lowest -303.7 cm-1"),
        "{dft}"
    );
    assert!(
        dft.contains("dft c003 unconverged Gaussian optimization ran out of cycles"),
        "{dft}"
    );
    let input = fs::read_to_string(job.join(".sayuki/dft/c001/input.gjf")).unwrap();
    assert!(
        input.contains("#P PBE1PBE/6-31G(d,p) EmpiricalDispersion=GD3BJ Int=UltraFine Opt Freq SCRF=(IEFPCM,Solvent=Water)"),
        "{input}"
    );
    assert!(input.contains("butane dft c001\n\n0 1\n"), "{input}");

    let sp = stdout(&sayukiclus(&job, &home, &["job", "go"]));
    assert!(
        sp.contains("Final (G = sp.E + dft.Gcorr, 298.15 K): 2 structures"),
        "{sp}"
    );
    // Only the structures that passed the Gaussian step reach ORCA.
    assert_eq!(
        fs::read_to_string(dir.join("orca-runs")).unwrap(),
        "c001\nc004\n"
    );
    let input = fs::read_to_string(job.join(".sayuki/sp/c001/input.inp")).unwrap();
    assert!(
        input.starts_with("! wB97M-V def2-TZVPP TightSCF\n%pal nprocs 1 end\n"),
        "{input}"
    );
    assert!(input.contains("SMDsolvent \"water\""), "{input}");

    let state = state(&job);
    let dft = &state["steps"][1]["results"];
    assert_eq!(dft["c002"]["state"], "suspicious");
    assert_eq!(dft["c003"]["state"], "unconverged");
    let gcorr = dft["c001"]["thermo"]["gcorr"].as_f64().unwrap();
    let final_g = state["final_result"]["entries"][0]["energy_hartree"]
        .as_f64()
        .unwrap();
    assert!((final_g - (-158.512345678 + gcorr)).abs() < 1e-9);

    let ensemble = fs::read_to_string(job.join("results/ensemble.xyz")).unwrap();
    assert!(ensemble.contains("id=c001 G="), "{ensemble}");
    assert!(ensemble.contains("id=c004 G="), "{ensemble}");
    assert!(
        !ensemble.contains("c002") && !ensemble.contains("c003"),
        "{ensemble}"
    );
}

// An interrupted `go` runs again only the calculations that did not finish. The
// fake Gaussian kills the sayukiclus process (its grandparent) the first time it
// reaches c003, as a lost login session would.
#[cfg(unix)]
#[test]
fn an_interrupted_step_reruns_only_unfinished_calculations() {
    let dir = temp_dir("job-resume");
    let home = dir.join("home");
    let crest = fake_crest(&dir);
    let real = fake_gaussian_optfreq(&dir);
    let gaussian = dir.join("interrupting-g16");
    write_program(
        &gaussian,
        &format!(
            r#"#!/bin/sh
id=$(basename "$PWD")
echo "$id" >> '{runs}'
if [ "$id" = c003 ] && [ ! -e '{marker}' ]; then
  touch '{marker}'
  kill -9 "$(ps -o ppid= -p $PPID | tr -d ' ')"
  exit 1
fi
exec '{real}'
"#,
            runs = dir.join("gaussian-runs").display(),
            marker = dir.join("interrupted").display(),
            real = real.display()
        ),
    );
    write_site(&home, &[("crest", &crest), ("gaussian", &gaussian)]);
    fs::write(dir.join("butane.xyz"), xyz(&butane(), "butane")).unwrap();
    stdout(&sayukiclus(&dir, &home, &["job", "new", "butane.xyz"]));
    let job = dir.join("butane");
    stdout(&sayukiclus(&job, &home, &["job", "go"]));

    let killed = sayukiclus(&job, &home, &["job", "go"]);
    assert!(!killed.status.success());
    assert!(job.join(".sayuki/dft/c002/exit_code").exists());
    assert!(!job.join(".sayuki/dft/c003/exit_code").exists());
    // The batch was saved before its first calculation, so the next go finds it.
    let batch = &state(&job)["steps"][1]["running"]["ids"];
    assert_eq!(batch.as_array().unwrap().len(), 4, "{batch}");
    let stopped = stdout(&sayukiclus(&job, &home, &["job", "status"]));
    assert!(
        stopped.contains("stopped  dft (gaussian optfreq): 2 of 4 calculations finished"),
        "{stopped}"
    );
    assert!(
        stopped
            .contains("Next: run `sayukiclus job go` to finish step dft, which was interrupted."),
        "{stopped}"
    );

    let resumed = stdout(&sayukiclus(&job, &home, &["job", "go"]));
    assert!(
        resumed.contains("2 converged, 1 unconverged, 1 suspicious; kept 2"),
        "{resumed}"
    );
    assert_eq!(
        fs::read_to_string(dir.join("gaussian-runs")).unwrap(),
        "c001\nc002\nc003\nc003\nc004\n"
    );
}

// A person settles the held structures of the dft step. The unconverged c003 cannot
// be accepted; a retry runs it again from its last geometry and it converges. The
// saddle point c002 is dropped. Converged structures have nothing to retry, and
// once the sp step has started, the dft step can no longer change.
#[cfg(unix)]
#[test]
fn held_structures_are_retried_or_dropped_and_the_gate_still_rules() {
    let (home, job) = standard_job("job-review", |toml| toml);
    stdout(&sayukiclus(&job, &home, &["job", "go"]));
    stdout(&sayukiclus(&job, &home, &["job", "go"]));

    let unconverged = refused(&sayukiclus(
        &job,
        &home,
        &["job", "accept", "c003", "--reason", "close enough"],
    ));
    assert!(
        unconverged.contains("c003 is unconverged in step dft")
            && unconverged.contains("Retry it (`sayukiclus job retry c003`) or drop it."),
        "{unconverged}"
    );
    let converged = refused(&sayukiclus(&job, &home, &["job", "retry", "c001"]));
    assert!(
        converged.contains("c001 converged in step dft; there is nothing to retry"),
        "{converged}"
    );
    let earlier = refused(&sayukiclus(&job, &home, &["job", "drop", "c005"]));
    assert!(
        earlier.contains("c005 is in step sample, but only the latest step, dft, can change"),
        "{earlier}"
    );
    let no_reason = refused(&sayukiclus(&job, &home, &["job", "accept", "c002"]));
    assert!(no_reason.contains("accept needs a reason"), "{no_reason}");

    let retried = stdout(&sayukiclus(
        &job,
        &home,
        &["job", "retry", "--all-unconverged"],
    ));
    assert!(
        retried.contains("Retrying c003 in step dft from the last geometry."),
        "{retried}"
    );
    assert!(
        retried.contains("3 converged, 1 suspicious; kept 3"),
        "{retried}"
    );
    assert!(retried.contains("for step sp (3 structures)"), "{retried}");
    let first_attempt = fs::read_to_string(job.join(".sayuki/dft/c003.attempt1/run.log")).unwrap();
    assert!(first_attempt.contains("NStep"), "{first_attempt}");
    let dft = &state(&job)["steps"][1]["units"];
    assert_eq!(dft["c003"]["attempts"], 2);
    assert_eq!(dft["c003"]["state"], "converged");

    let dropped = stdout(&sayukiclus(
        &job,
        &home,
        &["job", "drop", "c002", "--reason", "saddle point"],
    ));
    assert!(
        dropped.contains("Dropped c002 in step dft: saddle point"),
        "{dropped}"
    );
    assert!(
        dropped.contains("3 converged, 1 suspicious, 1 dropped; kept 3"),
        "{dropped}"
    );
    assert!(!dropped.contains("Held, not passed"), "{dropped}");
    let status = stdout(&sayukiclus(&job, &home, &["job", "status"]));
    assert!(
        status.contains("Decided by hand:\n  dft c002 dropped: saddle point"),
        "{status}"
    );

    let sp = stdout(&sayukiclus(&job, &home, &["job", "go"]));
    assert!(
        sp.contains("Final (G = sp.E + dft.Gcorr, 298.15 K): 3 structures"),
        "{sp}"
    );
    let late = refused(&sayukiclus(
        &job,
        &home,
        &["job", "accept", "c002", "--reason", "after all"],
    ));
    assert!(
        late.contains("c002 is in step dft, but only the latest step, sp, can change"),
        "{late}"
    );
}

// `pilot = 2` on the dft step runs the two lowest conformers and stops, whatever
// the advance mode; the next go runs the other two.
#[cfg(unix)]
#[test]
fn a_pilot_runs_the_lowest_structures_first_and_stops() {
    let (home, job) = standard_job("job-pilot", |toml| {
        toml + "\n[[step]]\nname = \"dft\"\npilot = 2\n"
    });
    stdout(&sayukiclus(&job, &home, &["job", "go"]));

    let pilot = stdout(&sayukiclus(&job, &home, &["job", "go"]));
    assert!(
        pilot.contains("1 converged, 1 suspicious; kept 1"),
        "{pilot}"
    );
    assert!(
        pilot.contains("Pilot: 2 of the 4 structures of step dft ran. Check them, then run `sayukiclus job go` for the other 2."),
        "{pilot}"
    );
    assert!(job.join(".sayuki/dft/c002").exists());
    assert!(!job.join(".sayuki/dft/c003").exists());
    let status = stdout(&sayukiclus(&job, &home, &["job", "status"]));
    assert!(
        status.contains(
            "pilot    dft (gaussian optfreq): 1 converged, 1 suspicious; kept 1; 2 waiting"
        ),
        "{status}"
    );
    assert!(status.contains("later    sp (orca sp)"), "{status}");
    let waiting = refused(&sayukiclus(&job, &home, &["job", "retry", "c003"]));
    assert!(
        waiting.contains("c003 has not run in step dft yet"),
        "{waiting}"
    );

    let rest = stdout(&sayukiclus(&job, &home, &["job", "go"]));
    assert!(
        rest.contains("2 converged, 1 unconverged, 1 suspicious; kept 2"),
        "{rest}"
    );
    assert!(rest.contains("for step sp (2 structures)"), "{rest}");
}

// With advance = "auto", one go runs on until a step holds more than max_held of
// its structures. The sampling step holds 1 of 5 (the broken conformer), which the
// default 0.1 does not allow; at 0.3 the route goes on, retries the unconverged
// c003 once by itself, passes 1 of 4 held in dft, and finishes.
#[cfg(unix)]
#[test]
fn automatic_advance_goes_on_only_while_few_structures_are_held() {
    let (home, job) = standard_job("job-auto", |toml| {
        toml.replacen("advance = \"review\"", "advance = \"auto\"", 1)
    });
    let first = stdout(&sayukiclus(&job, &home, &["job", "go"]));
    assert!(
        first.contains("Automatic advance stopped: step sample holds 1 of its 5 structures, more than max_held 0.10 allows."),
        "{first}"
    );
    assert!(!job.join(".sayuki/dft").exists());

    let toml = fs::read_to_string(job.join("job.toml")).unwrap();
    fs::write(
        job.join("job.toml"),
        toml.replacen(
            "advance = \"auto\"",
            "advance = \"auto\"\nmax_held = 0.3",
            1,
        ),
    )
    .unwrap();
    let rest = stdout(&sayukiclus(&job, &home, &["job", "go"]));
    assert!(
        rest.contains("Retrying 1 unconverged structure once from its last geometry: c003"),
        "{rest}"
    );
    assert!(
        rest.contains("Advancing automatically to step sp (3 structures)."),
        "{rest}"
    );
    assert!(
        rest.contains("Final (G = sp.E + dft.Gcorr, 298.15 K): 3 structures"),
        "{rest}"
    );
    assert!(rest.contains("The route is finished."), "{rest}");
    let dft = &state(&job)["steps"][1]["units"];
    assert_eq!(dft["c003"]["attempts"], 2);
    assert_eq!(dft["c002"]["state"], "suspicious");
    let ensemble = fs::read_to_string(job.join("results/ensemble.xyz")).unwrap();
    assert!(!ensemble.contains("c002"), "{ensemble}");
}

// A custom route on a transition-metal core: the optimization converges with the
// apical Pd-N bond stretched from 2.20 to 3.05 A, as a real [Pd(NH3)5]2+ run did.
// Gaussian's own converged line is not enough; the topology check holds it.
#[cfg(unix)]
#[test]
fn a_converged_optimization_that_breaks_a_metal_bond_is_held() {
    let dir = temp_dir("job-pd");
    let home = dir.join("home");
    let gaussian = dir.join("fake-g16");
    write_program(
        &gaussian,
        &format!(
            r#"#!/bin/sh
{GAUSSIAN_ORIENTATION}
moved=$(printf '%s\n' "$coords" | awk 'NR==6{{$4="3.050000"}}{{print}}')
echo " Berny optimization."
orientation "$coords"
echo " SCF Done:  E(RPBE1PBE) =  -380.101000     A.U. after   15 cycles"
echo "    -- Stationary point found."
orientation "$moved"
echo " Normal termination of Gaussian 16 at Mon Jan  5 10:00:00 2026."
"#
        ),
    );
    write_site(&home, &[("gaussian", &gaussian)]);
    let job = dir.join("pd");
    fs::create_dir_all(&job).unwrap();
    fs::write(
        job.join("pd.gjf"),
        "%NProcShared=4\n#P PBE1PBE/def2SVP Opt\n\nPd core\n\n2 1\nPd 0.000 0.000 0.000\nN 2.050 0.000 0.000\nN -2.050 0.000 0.000\nN 0.000 2.050 0.000\nN 0.000 -2.050 0.000\nN 0.000 0.000 2.200\n\n",
    )
    .unwrap();
    fs::write(
        job.join("job.toml"),
        "schema = 1\n\n[molecule]\nstructure = \"pd.gjf\"\n\n[route]\npreset = \"custom\"\n\n[[step]]\nname = \"opt\"\nkind = \"opt\"\nprogram = \"gaussian\"\n\n[final]\nenergy = \"opt.E\"\n",
    )
    .unwrap();

    let check = stdout(&sayukiclus(&job, &home, &["job", "check"]));
    assert!(check.contains("charge 2, multiplicity 1"), "{check}");
    assert!(check.contains("method from-input (pd.gjf)"), "{check}");

    let ran = stdout(&sayukiclus(&job, &home, &["job", "go"]));
    assert!(
        ran.contains(
            "opt input suspicious  bond Pd1-N6 broken (2.20 -> 3.05 A); Pd1 coordination 5 -> 4"
        ),
        "{ran}"
    );
    assert!(
        ran.contains("no structure reached the end of the route"),
        "{ran}"
    );
    assert!(!job.join("results/ensemble.xyz").exists());

    // A person who knows the apical ammine leaves in this intermediate accepts it,
    // which finishes the route; a drop takes the ensemble away again, and a second
    // accept undoes the drop.
    let accepted = stdout(&sayukiclus(
        &job,
        &home,
        &[
            "job",
            "accept",
            "input",
            "--reason",
            "the apical ammine leaves here",
        ],
    ));
    assert!(
        accepted.contains("Accepted input in step opt: the apical ammine leaves here"),
        "{accepted}"
    );
    assert!(
        accepted.contains("1 suspicious, 1 accepted; kept 1"),
        "{accepted}"
    );
    assert!(
        accepted.contains("Final (E = opt.E, 298.15 K): 1 structures"),
        "{accepted}"
    );
    assert!(job.join("results/ensemble.xyz").exists());
    stdout(&sayukiclus(&job, &home, &["job", "drop", "input"]));
    assert!(!job.join("results/ensemble.xyz").exists());
    stdout(&sayukiclus(
        &job,
        &home,
        &["job", "accept", "input", "--reason", "dropped by mistake"],
    ));
    assert!(job.join("results/ensemble.xyz").exists());

    let input = fs::read_to_string(job.join(".sayuki/opt/input/input.gjf")).unwrap();
    // Link 0 lines of the uploaded file are dropped: cores and memory are the site's.
    assert!(
        input.starts_with(
            "%NProcShared=1\n%Mem=4GB\n#P PBE1PBE/def2SVP Opt\n\npd opt input\n\n2 1\n"
        ),
        "{input}"
    );
}

// An open-shell single point whose <S**2> is far from S(S+1): 0.9594 is what UHF
// gave for the allyl radical, against 0.75.
#[cfg(unix)]
#[test]
fn spin_contamination_holds_an_open_shell_structure() {
    let dir = temp_dir("job-spin");
    let home = dir.join("home");
    let gaussian = dir.join("fake-g16");
    write_program(
        &gaussian,
        "#!/bin/sh\ncat >/dev/null\necho ' SCF Done:  E(UHF) =  -115.873000     A.U. after   20 cycles'\necho ' <Sx>= 0.0000 <Sy>= 0.0000 <Sz>= 0.5000 <S**2>= 0.9594 S= 0.5997'\necho ' Normal termination of Gaussian 16 at Mon Jan  5 10:00:00 2026.'\n",
    );
    write_site(&home, &[("gaussian", &gaussian)]);
    let job = dir.join("allyl");
    fs::create_dir_all(&job).unwrap();
    fs::write(
        job.join("allyl.xyz"),
        "8\nallyl radical\nC 0.000 0.000 0.000\nC 1.230 0.700 0.000\nC -1.230 0.700 0.000\nH 0.000 -1.080 0.000\nH 2.150 0.130 0.000\nH 1.280 1.780 0.000\nH -2.150 0.130 0.000\nH -1.280 1.780 0.000\n",
    )
    .unwrap();
    fs::write(
        job.join("job.toml"),
        "schema = 1\n\n[molecule]\nstructure = \"allyl.xyz\"\ncharge = 0\nmultiplicity = 2\n\n[route]\npreset = \"custom\"\n\n[[step]]\nname = \"sp\"\nkind = \"sp\"\nprogram = \"gaussian\"\nmethod = \"UHF/3-21G\"\n\n[final]\nenergy = \"sp.E\"\n",
    )
    .unwrap();
    let ran = stdout(&sayukiclus(&job, &home, &["job", "go"]));
    assert!(
        ran.contains("sp input suspicious  <S**2> 0.9594, expected 0.7500 for multiplicity 2"),
        "{ran}"
    );
    let input = fs::read_to_string(job.join(".sayuki/sp/input/input.gjf")).unwrap();
    assert!(
        input.contains("#P UHF/3-21G\n\nallyl sp input\n\n0 2\n"),
        "{input}"
    );
}

#[cfg(unix)]
#[test]
fn go_refuses_to_start_a_program_it_cannot_find() {
    let dir = temp_dir("job-missing");
    let home = dir.join("home");
    write_site(&home, &[("crest", &dir.join("no-such-crest"))]);
    fs::write(dir.join("butane.xyz"), xyz(&butane(), "butane")).unwrap();
    stdout(&sayukiclus(
        &dir,
        &home,
        &["job", "new", "butane.xyz", "--quick"],
    ));
    let job = dir.join("butane");
    let output = sayukiclus(&job, &home, &["job", "go"]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("step sample cannot start"), "{stderr}");
    assert!(stderr.contains("FAIL  CREST:"), "{stderr}");
    assert!(!job.join(".sayuki/sample").exists());

    let again = sayukiclus(&dir, &home, &["job", "new", "butane.xyz", "--quick"]);
    assert!(!again.status.success());
    assert!(String::from_utf8_lossy(&again.stderr).contains("already exists; pass --force"));
}

#[test]
fn site_export_carries_templates_to_another_user() {
    let dir = temp_dir("site-export");
    let home = dir.join("home");
    fs::create_dir_all(home.join("methods")).unwrap();
    fs::write(
        home.join("methods/pbe0.gjf"),
        "#P PBE1PBE/def2SVP Opt Freq\n\n{title}\n\n{charge} {multiplicity}\n{coordinates}\n\n",
    )
    .unwrap();
    fs::write(
        home.join("site.toml"),
        "schema = 1\n\n[programs.gaussian]\nload = \"module load gaussian/16\"\n\n[methods]\n\"PBE0/def2-SVP\" = \"methods/pbe0.gjf\"\n",
    )
    .unwrap();
    let shown = stdout(&sayukiclus(&dir, &home, &["site", "show"]));
    assert!(shown.contains("module load gaussian/16"), "{shown}");
    assert!(shown.contains("#P PBE1PBE/def2SVP Opt Freq"), "{shown}");

    let exported = stdout(&sayukiclus(
        &dir,
        &home,
        &["site", "export", "-o", "group-site.toml"],
    ));
    assert!(
        exported.contains("sayukiclus site import group-site.toml"),
        "{exported}"
    );

    let other = dir.join("other-home");
    let imported = stdout(&sayukiclus(
        &dir,
        &other,
        &["site", "import", "group-site.toml"],
    ));
    assert!(imported.contains("Imported group-site.toml"), "{imported}");
    let copy = fs::read_to_string(other.join("site.toml")).unwrap();
    assert!(copy.contains("#P PBE1PBE/def2SVP Opt Freq"), "{copy}");
    let shown = stdout(&sayukiclus(&dir, &other, &["site", "show"]));
    assert!(shown.contains("module load gaussian/16"), "{shown}");
}

// A custom route from a multi-structure file through the xTB and ORCA adapters. The
// frames become c001.. in file order. xTB leaves `xtbopt.xyz`, an energy, and a
// normal termination behind when it runs out of cycles, as 6.7.1 does, so only its
// own "FAILED TO CONVERGE" line tells c002 apart; the result file must not pass it
// on. ORCA's optimized geometry is read from its log.
#[cfg(unix)]
#[test]
fn xtb_and_orca_optimizations_need_their_converged_lines() {
    let dir = temp_dir("job-xtb-orca");
    let home = dir.join("home");
    let xtb = dir.join("fake-xtb");
    write_program(
        &xtb,
        r#"#!/bin/sh
id=$(basename "$PWD")
cp "$1" xtbopt.xyz
case "$id" in
  c001) e=-13.100000000000 ;;
  c002) e=-13.098000000000 ;;
  *) e=-13.097000000000 ;;
esac
if [ "$id" = c002 ]; then
  echo "   *** FAILED TO CONVERGE GEOMETRY OPTIMIZATION IN 3 ITERATIONS ***"
else
  echo "   *** GEOMETRY OPTIMIZATION CONVERGED AFTER 12 ITERATIONS ***"
fi
echo "          | TOTAL ENERGY              $e Eh   |"
echo " normal termination of xtb"
"#,
    );
    let orca = dir.join("fake-orca");
    write_program(
        &orca,
        r#"#!/bin/sh
id=$(basename "$PWD")
coords=$(awk '/^\* *xyz/{f=1;next} f&&/^\*/{exit} f{print}' "$1")
case "$id" in
  c001) e=-158.300000000 ;;
  *) e=-158.299000000 ;;
esac
echo "                     *       Geometry Optimization Run      *"
echo "               *                SCF CONVERGED AFTER  10 CYCLES     *"
echo "                    ***        THE OPTIMIZATION HAS CONVERGED     ***"
echo "---------------------------------"
echo "CARTESIAN COORDINATES (ANGSTROEM)"
echo "---------------------------------"
printf '%s\n' "$coords" | awk '{printf "  %-2s %12.6f %12.6f %12.6f\n", $1, $2, $3 + 0.01, $4}'
echo ""
echo "FINAL SINGLE POINT ENERGY      $e"
echo "                             ****ORCA TERMINATED NORMALLY****"
"#,
    );
    write_site(&home, &[("xtb", &xtb), ("orca", &orca)]);
    let job = dir.join("frames");
    fs::create_dir_all(&job).unwrap();
    let ensemble = crest_ensemble();
    let three = ensemble.lines().take(3 * 16).collect::<Vec<_>>().join("\n") + "\n";
    fs::write(job.join("frames.xyz"), three).unwrap();
    fs::write(
        job.join("job.toml"),
        "schema = 1\n\n[molecule]\nstructure = \"frames.xyz\"\ncharge = 0\nmultiplicity = 1\n\n[route]\npreset = \"custom\"\n\n[[step]]\nname = \"pre\"\nkind = \"opt\"\nprogram = \"xtb\"\nkeep = \"all\"\n\n[[step]]\nname = \"dft\"\nkind = \"opt\"\nprogram = \"orca\"\nmethod = \"r2SCAN-3c\"\n\n[final]\nenergy = \"dft.E\"\n",
    )
    .unwrap();

    let pre = stdout(&sayukiclus(&job, &home, &["job", "go"]));
    assert!(
        pre.contains("pre (xtb opt): 2 converged, 1 unconverged; kept 2"),
        "{pre}"
    );
    assert!(
        pre.contains("pre c002 unconverged xTB optimization ran out of cycles"),
        "{pre}"
    );
    let script = fs::read_to_string(job.join(".sayuki/pre/c001/run.sh")).unwrap();
    assert!(
        script.contains("input.xyz --opt --gfn 2 --chrg 0 --uhf 0 -P 1 > run.log 2>&1"),
        "{script}"
    );

    let dft = stdout(&sayukiclus(&job, &home, &["job", "go"]));
    assert!(dft.contains("dft (orca opt): 2 converged; kept 2"), "{dft}");
    assert!(!job.join(".sayuki/dft/c002").exists());
    let input = fs::read_to_string(job.join(".sayuki/dft/c001/input.inp")).unwrap();
    assert!(
        input.starts_with("! r2SCAN-3c Opt\n%pal nprocs 1 end\n"),
        "{input}"
    );

    let state = state(&job);
    assert_eq!(state["structures"]["c003"]["origin"], "input frame 3");
    let moved = state["steps"][1]["results"]["c001"]["atoms"][0]["y"]
        .as_f64()
        .unwrap();
    assert!((moved - 0.01).abs() < 1e-9, "{moved}");
    let ensemble = fs::read_to_string(job.join("results/ensemble.xyz")).unwrap();
    assert!(ensemble.contains("id=c001 E=-158.3000000000"), "{ensemble}");
}
