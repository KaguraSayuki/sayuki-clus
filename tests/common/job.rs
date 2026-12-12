#![allow(dead_code)]

//! Fake programs, structures, and site files for the tests that run jobs:
//! `cli_job.rs` and `cli_menu.rs`.
//!
//! Each test makes its own `SAYUKICLUS_HOME` with a `site.toml` whose
//! `[programs.X] command` points at a fake program written by the test, so nothing
//! depends on the machine's PATH and `SAYUKICLUS_SITE` is cleared. The fakes print
//! lines cut from real program output (the markers in `sayuki_core::evidence`, which
//! were checked against xTB 6.7.1, ORCA 6.1.1, Gaussian 16, and the CREST 3 source)
//! and decide what to print from the structure ID, which is the name of the
//! calculation's work directory. No real log, structure, path, or host enters the
//! repository: the molecules are butane, an allyl radical, and a bare Pd(N)5 core,
//! built in the tests. Each integration target compiles its own copy of this
//! module, so a helper one target does not use is allowed to look dead there.

use super::{bin, temp_dir};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[cfg(unix)]
pub fn write_program(path: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt;
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

pub type Atoms = Vec<(&'static str, [f64; 3])>;

// Anti n-butane: C1-C2-C3-C4, then the hydrogens of C1, C2, C3, and C4.
pub fn butane() -> Atoms {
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
pub fn rotate_c3_end(atoms: &Atoms, degrees: f64) -> Atoms {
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

pub fn xyz(atoms: &Atoms, comment: &str) -> String {
    let mut text = format!("{}\n{comment}\n", atoms.len());
    for (symbol, [x, y, z]) in atoms {
        text.push_str(&format!("{symbol} {x:.6} {y:.6} {z:.6}\n"));
    }
    text
}

// Five CREST conformers of butane: four torsions, then one whose C4 end is pulled
// 1.6 A away, which the topology check must hold.
pub fn crest_ensemble() -> String {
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
pub fn fake_crest(dir: &Path) -> PathBuf {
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
pub const GAUSSIAN_ORIENTATION: &str = r#"orientation() {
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
pub fn fake_gaussian_optfreq(dir: &Path) -> PathBuf {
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
pub fn fake_orca(dir: &Path) -> PathBuf {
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

pub fn write_site(home: &Path, programs: &[(&str, &Path)]) {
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

pub fn sayukiclus(dir: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new(bin())
        .args(args)
        .current_dir(dir)
        .env("SAYUKICLUS_HOME", home)
        .env_remove("SAYUKICLUS_SITE")
        .output()
        .unwrap()
}

pub fn stdout(output: &Output) -> String {
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

// A command that must refuse; returns what it said on stderr.
pub fn refused(output: &Output) -> String {
    assert!(
        !output.status.success(),
        "stdout:\n{}",
        String::from_utf8_lossy(&output.stdout)
    );
    String::from_utf8_lossy(&output.stderr).into_owned()
}

// A standard-route butane job with fake CREST, Gaussian, and ORCA. `edit` changes
// the job.toml that `new` wrote. Returns the home and the job directory.
#[cfg(unix)]
pub fn standard_job(name: &str, edit: impl FnOnce(String) -> String) -> (PathBuf, PathBuf) {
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
    stdout(&sayukiclus(&dir, &home, &["new", "butane.xyz"]));
    let job = dir.join("butane");
    let toml = fs::read_to_string(job.join("job.toml")).unwrap();
    fs::write(job.join("job.toml"), edit(toml)).unwrap();
    (home, job)
}

pub fn state(job: &Path) -> serde_json::Value {
    serde_json::from_str(&fs::read_to_string(job.join(".sayuki/state.json")).unwrap()).unwrap()
}

// The data a results/report.html page embeds, as the page's script reads it.
pub fn report_data(page: &str) -> serde_json::Value {
    let start = page
        .find("id=\"report-data\">")
        .map(|at| at + "id=\"report-data\">".len())
        .expect("report data block");
    let end = start + page[start..].find("</script>").expect("end of report data");
    serde_json::from_str(&page[start..end]).expect("report data is JSON")
}
