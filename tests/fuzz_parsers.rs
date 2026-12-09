//! Release gate 8 (docs/v1-overhaul.zh.md, section 13): no input makes a reader
//! panic. Every file SayukiClus reads comes from a program or a person, and a
//! panic is the one answer that is never right: on the command line it prints a
//! Rust message instead of the file and line at fault, and in a page it traps the
//! wasm module, which loses what the page held.
//!
//! This is a mutation fuzzer, deterministic so that a failure reproduces. A fixed
//! linear congruential generator mutates a small corpus of synthetic files, each
//! made only of the lines the readers look for (no real log enters the
//! repository), and every reader runs on every mutation inside `catch_unwind`.
//! Mutations work on lines, as the readers do: lines are deleted, repeated,
//! swapped, spliced in from another file of the corpus, and cut short, and words
//! give way to program markers, separators, and the numbers that break
//! line-oriented parsers (NaN, infinities, exponents and integers that overflow,
//! Fortran `D` exponents). Every input goes to every reader, not only the one its
//! name suggests, because a person can hand any file to any command.
//!
//! A panic fails the test with the reader, the seed, the panic message, and the
//! input cut down to the lines and characters that still panic; both inputs are
//! written to the test's temp directory as well.
//!
//! `SAYUKICLUS_FUZZ_CASES` sets the mutations of each corpus file, by default
//! few enough for the debug run of `cargo test`, and `SAYUKICLUS_FUZZ_SEED`
//! picks another sequence. CI runs more cases on its release build with a seed
//! that changes with every run, so the corpus is explored further over time and a
//! failure names the seed that reproduces it. A longer run by hand:
//! `SAYUKICLUS_FUZZ_CASES=20000 SAYUKICLUS_FUZZ_SEED=7 cargo test --release --test fuzz_parsers -- --nocapture`.
//!
//! Out of reach here is the reader of `site init --from`'s job script, which
//! lives in the binary, where an integration test cannot call it; it indexes only
//! within what it has checked, and its unit tests are in `src/cli/job_script.rs`.

mod common;

use common::temp_dir;
use sayuki_core::coordinates::parse_structure_text;
use sayuki_core::diagnose::diagnose;
use sayuki_core::evidence::{
    gaussian_geometries, gaussian_last_geometry, gaussian_path, orca_last_geometry, orca_path,
    Evidence, Program, Task,
};
use sayuki_core::isostat::{
    cluster_frames, distance_fingerprint, rotational_constants, IsostatMode, IsostatOptions,
};
use sayuki_core::text_file::decode_user_text;
use sayuki_core::thermo::{
    gaussian_electronic_energy, imaginary_frequency_warning, parse_thermo_log, thermo_frame,
    ThermoEngine, ThermoModel, ThermoOptions,
};
use sayuki_core::topology::{bonds, BondRules};
use sayuki_core::xyz::{
    crest_comment_energy, parse_comment, parse_xyz, parse_xyz_in_unit, CommentReader, EnergyUnit,
    Frame,
};
use sayuki_engine::config::SayukiConfig;
use sayuki_engine::job::site::SiteFile;
use sayuki_engine::job::spec::{
    parse_energy_expression, program_options, JobFile, MethodChoice, Quantity,
};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::fs;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Once, OnceLock};
use std::time::{Duration, Instant};

/// Mutations of each corpus file in a plain `cargo test`. Each runs every reader,
/// about a hundred calls, and a debug build compiles the readers' regular
/// expressions slowly, so this keeps the debug run to about fifteen seconds.
const DEFAULT_CASES: usize = 12;

// ---------------------------------------------------------------------------
// The corpus: one synthetic file of each kind SayukiClus reads.

const XYZ: &str = "3
E=-76.123456 G=-76.100000 charge=0 multiplicity=1 source_frame=1 T=298.15
O 0.000000 0.000000 0.117300
H 0.000000 0.757200 -0.469200
H 0.000000 -0.757200 -0.469200
3
 energy: -76.120000 gnorm: 0.000100 xtb: 6.6.1 (8d0f1dd)
O 0.000000 0.000000 0.127300
H 0.000000 0.767200 -0.469200
H 0.000000 -0.757200 -0.479200
3
  -76.11800000
O 0.000000 0.010000 0.117300
H 0.000000 0.757200 -0.469200
H 0.010000 -0.757200 -0.469200
";

const GJF: &str = "%nprocshared=4
%mem=4GB
%chk=water.chk
# opt freq b3lyp/6-31g(d) scrf=(smd,solvent=water)

water

0 1
O 0.000000 0.000000 0.117300
H 0.000000 0.757200 -0.469200
H 0.000000 -0.757200 -0.469200

";

const ORCA_INPUT: &str = "! B97-3c Opt Freq
%pal nprocs 4 end
%maxcore 1000
* xyz 0 1
O 0.000000 0.000000 0.117300
H 0.000000 0.757200 -0.469200
H 0.000000 -0.757200 -0.469200
*
";

const GAUSSIAN_LOG: &str = " Charge =  0 Multiplicity = 1
 Berny optimization.
                          Input orientation:
 ---------------------------------------------------------------------
 Center     Atomic      Atomic             Coordinates (Angstroms)
 Number     Number       Type             X           Y           Z
 ---------------------------------------------------------------------
      1          8           0        0.000000    0.000000    0.117300
      2          1           0        0.000000    0.757200   -0.469200
      3          1           0        0.000000   -0.757200   -0.469200
 ---------------------------------------------------------------------
 SCF Done:  E(UB3LYP) =  -76.4089651     A.U. after   10 cycles
 <S**2>= 0.7532 S= 0.5013
 The wavefunction is stable under the perturbations considered.
    -- Stationary point found.
                         Standard orientation:
 ---------------------------------------------------------------------
 Center     Atomic      Atomic             Coordinates (Angstroms)
 Number     Number       Type             X           Y           Z
 ---------------------------------------------------------------------
      1          8           0        0.000000    0.000000    0.119300
      2          1           0        0.000000    0.759200   -0.471200
      3          1           0        0.000000   -0.759200   -0.471200
 ---------------------------------------------------------------------
 SCF Done:  E(UB3LYP) =  -76.4089700     A.U. after    1 cycles
 Atom     1 has atomic number  8 and mass  15.99491
 Atom     2 has atomic number  1 and mass   1.00783
 Atom     3 has atomic number  1 and mass   1.00783
 Rotational symmetry number  2.
 ******    1 imaginary frequencies (negative Signs) ******
 Harmonic frequencies (cm**-1), IR intensities (KM/Mole), Raman scattering
 Frequencies --  -120.5000              1650.1200              3800.4500
 Red. masses --     1.0800                 1.0800                 1.0400
 Frequencies --  3900.0000
 Normal termination of Gaussian 16 at Mon Jan  5 10:00:00 2026.
";

const GAUSSIAN_ERROR_LOG: &str = " Optimization stopped.
    -- Number of steps exceeded,  NStep=   3
 Convergence failure -- run terminated.
 Error in internal coordinate system.
 FormBX had a problem.
 Erroneous write. Write -1 instead of 4096.
 FIO-F-/OPEN/unit=11/error code 2.
 Out-of-memory error in routine
 The combination of multiplicity 1 and   9 electrons is impossible.
 Error termination via Lnk1e in /opt/g16/l103.exe at Mon Jan  5 10:00:00 2026.
";

const ORCA_LOG: &str = "                       *    Geometry Optimization Run    *
CARTESIAN COORDINATES (ANGSTROEM)
---------------------------------
  O      0.000000    0.000000    0.117300
  H      0.000000    0.757200   -0.469200
  H      0.000000   -0.757200   -0.469200

               *                SCF CONVERGED AFTER  12 CYCLES     *
FINAL SINGLE POINT ENERGY       -76.320000000
                    ***        THE OPTIMIZATION HAS CONVERGED     ***
CARTESIAN COORDINATES (ANGSTROEM)
---------------------------------
  O      0.000000    0.000000    0.119300
  H      0.000000    0.759200   -0.471200
  H      0.000000   -0.759200   -0.471200

FINAL SINGLE POINT ENERGY       -76.320100000
VIBRATIONAL FREQUENCIES
-----------------------
   0:         0.00 cm**-1
   6:      -120.50 cm**-1 ***imaginary mode***
   7:      1650.12 cm**-1
   8:      3800.45 cm**-1
NORMAL MODES
Expectation value of <S**2>     :     0.752000
Ideal value S*(S+1) for S=0.5   :     0.750000
Stability Analysis indicates a stable HF/KS wave function.
Lowest Eigenvalue of the stability matrix:  -0.168739640061
                  * The wavefunction in try  1/ 5 is unstable.     *
The lowest eigenvalue of the stability matrix of 2.234e-01 indicates that the wavefunction is stable
Point Group:  C2v, Symmetry Number:   2
|  sn= 2 | S(rot)= 0.005 Eh|
                             ****ORCA TERMINATED NORMALLY****
";

const ORCA_ERROR_LOG: &str = "INPUT ERROR
UNRECOGNIZED OR DUPLICATED KEYWORD(S) IN SIMPLE INPUT LINE
 The optimization did not converge but reached the maximum number of
                 SCF NOT CONVERGED AFTER 125 CYCLES
 The wavefunction IS NOT FULLY CONVERGED!
FINAL SINGLE POINT ENERGY       -76.3 (SCF not fully converged!)
ORCA finished by error termination in SCF
[file orca_tools/qcmsg.cpp, line 465]: ORCA SCF did not converge
MPI_Type_match_size
";

const XTB_LOG: &str = "          ...................................................
          :                      SETUP                      :
          ...................................................
   *** GEOMETRY OPTIMIZATION CONVERGED AFTER 12 ITERATIONS ***
          | TOTAL ENERGY               -5.070544440612 Eh   |
 normal termination of xtb
";

const XTB_ERROR_LOG: &str = "   *** FAILED TO CONVERGE GEOMETRY OPTIMIZATION ***
###############################################################################
-1- scf: Self consistent charge iterator did not converge
[ERROR] Program stopped due to fatal error
-1- Program stopped due to fatal error
 abnormal termination of xtb
sh: 1: xtb: not found
error while loading shared libraries: libgfortran.so.5: cannot open shared object file
No space left on device
Permission denied
";

const CREST_LOG: &str = " CREST terminated normally.
 CREST terminated abnormally.
";

// The examples of docs/job-reference.en.md, which every key of the two files
// passes through.
const JOB_TOML: &str = r#"schema = 1

[molecule]
structure = "dopamine.gjf"
charge = 1
multiplicity = 1
solvent = "water"

[route]
preset = "standard"
advance = "review"
max_held = 0.1

[[step]]
name = "dft"
method = "B3LYP/6-31G(d) EmpiricalDispersion=GD3BJ"
keep = { preset = "standard", energy_window = 5.0 }
pilot = 3
cores = 32
memory_gb = 64
walltime = "48:00:00"

[[step]]
name = "sample"
options = "--gfnff --ewin 6"

[final]
energy = "sp.E + dft.Gcorr"
keep = "final"

[checks]
bonds = { "Pd-N" = 2.6 }

[thermo]
temperature = 298.15

[resources]
parallel = 4

[results]
structures = ["gjf", "xyz"]
"#;

const SITE_TOML: &str = r#"schema = 1

[scheduler]
kind = "slurm"
queue = "cpu"
account = "grp"
cores = 32
memory_gb = 120
walltime = "24:00:00"
max_queued_jobs = 20
notify = "mail"

[programs.gaussian]
load = "module load gaussian/16"
[programs.orca]
load = """
export PATH=$HOME/apps/orca:$PATH
"""
command = "orca"

[methods]
"PBE0-D3BJ/6-31G(d,p)" = "methods/pbe0.gjf"
"r2SCAN-3c" = { program = "orca", keywords = "r2SCAN-3c TightSCF" }

[default_methods]
gaussian = "PBE0-D3BJ/6-31G(d,p)"
"#;

const CORPUS: &[(&str, &str)] = &[
    ("ensemble.xyz", XYZ),
    ("molecule.gjf", GJF),
    ("molecule.inp", ORCA_INPUT),
    ("gaussian.log", GAUSSIAN_LOG),
    ("gaussian-error.log", GAUSSIAN_ERROR_LOG),
    ("orca.out", ORCA_LOG),
    ("orca-error.out", ORCA_ERROR_LOG),
    ("xtb.log", XTB_LOG),
    ("xtb-error.log", XTB_ERROR_LOG),
    ("crest.log", CREST_LOG),
    ("job.toml", JOB_TOML),
    ("site.toml", SITE_TOML),
    // The 0.4 task file, which `dev` commands still read.
    ("sayuki.toml", include_str!("../examples/sayuki.toml")),
];

/// Words a mutation puts in: the readers' markers, so a mutation reaches the
/// branches behind them, and the separators and characters of the formats.
const TOKENS: &[&str] = &[
    "Input orientation:",
    "Standard orientation:",
    " ---------------------------------------------------------------------",
    "SCF Done:  E(RB3LYP) =",
    " E2 =    -0.3000000000D-01 EUMP2 =    -0.11300000000D+01",
    "Harmonic frequencies (cm**-1)",
    "Frequencies --",
    "Normal termination of Gaussian 16",
    "Error termination via Lnk1e",
    "Stationary point found.",
    "Optimization completed.",
    "Number of steps exceeded",
    "Berny optimization.",
    "Convergence failure -- run terminated.",
    "<S**2>=",
    "The wavefunction has an RHF -> UHF instability.",
    "Rotational symmetry number",
    " Charge =  0 Multiplicity = ",
    "Properties=species:S:1:forces:R:3:pos:R:3",
    "Properties=Z:I:1:pos:R:3",
    " has atomic number  1 and mass ",
    "CARTESIAN COORDINATES (ANGSTROEM)",
    "---------------------------------",
    "FINAL SINGLE POINT ENERGY",
    "THE OPTIMIZATION HAS CONVERGED",
    "Geometry Optimization Run",
    "did not converge but reached the maximum number of",
    "SCF CONVERGED AFTER",
    "SCF NOT CONVERGED",
    "iterations have converged",
    "iterations have NOT",
    "IS NOT FULLY CONVERGED",
    "not fully converged",
    "VIBRATIONAL FREQUENCIES",
    "NORMAL MODES",
    "THERMOCHEMISTRY",
    "IR SPECTRUM",
    "cm**-1",
    "***imaginary mode***",
    "Expectation value of <S**2>     :",
    "Stability Analysis indicates an UNSTABLE HF/KS wave function",
    "The lowest eigenvalue of the stability matrix of -1.0e-02",
    "indicates that the wavefunction is stable",
    "Lowest Eigenvalue of the stability matrix:  -0.168739640061",
    "* The wavefunction in try  1/ 5 is unstable.     *",
    "[file orca_tools/Tool-Moist/moist_input.cpp, line 561]: Error (ORCA/MOIST): SMD is not available with moist",
    "[file orca_tools/qcmsg.cpp, line 394]:",
    "-1- prog_main_parseArguments: Unknown option '--gxtb' provided",
    "Symmetry Number:",
    "ORCA TERMINATED NORMALLY",
    "ORCA finished by error termination",
    "TOTAL ENERGY",
    "Eh",
    "GEOMETRY OPTIMIZATION CONVERGED",
    "FAILED TO CONVERGE GEOMETRY OPTIMIZATION",
    "normal termination of xtb",
    "abnormal termination of xtb",
    "[ERROR] Program stopped",
    "#####",
    "CREST terminated normally.",
    "CREST terminated abnormally.",
    "* xyz 0 1",
    "*xyzfile 0 1 other.xyz",
    "* int 0 1",
    "%pal nprocs 4 end",
    "#p opt",
    "0 1",
    "-1 2",
    "energy:",
    "E=",
    "G=",
    "charge=",
    "multiplicity=",
    "source_frame=",
    "T=",
    "kcal/mol",
    "eV",
    "[molecule]",
    "[route]",
    "[[step]]",
    "[final]",
    "[programs.orca]",
    "[scheduler]",
    "[methods]",
    "schema = 1",
    "preset = \"custom\"",
    "keep = { preset = \"all\" }",
    "energy = \"sp.E + dft.G\"",
    "=",
    ",",
    ":",
    "\"",
    "'''",
    "[",
    "]",
    "{",
    "}",
    "(",
    ")",
    "#",
    "%",
    "*",
    "--",
    "\t",
    "\r",
    "\u{feff}",
    "\u{0}",
    "Å",
    "é",
    "\u{1d538}",
    "",
];

/// Numbers a mutation puts in place of one.
const NUMBERS: &[&str] = &[
    "NaN",
    "nan",
    "inf",
    "-inf",
    "infinity",
    "1e400",
    "-1e400",
    "1e-400",
    "1e308",
    "-1e308",
    "1.0D+05",
    "1.0d-300",
    "0",
    "-0",
    "-1",
    "1",
    "2",
    "3",
    "120",
    "65536",
    "4294967296",
    "9223372036854775807",
    "-9223372036854775808",
    "18446744073709551616",
    "99999999999999999999999",
    "0.0001",
    "1.2.3",
    "1_000",
    "0x10",
    "e5",
    "-",
    "+",
    ".",
];

// ---------------------------------------------------------------------------
// Randomness and mutation.

// Numerical Recipes' 64-bit LCG, as in tests/isostat_scale.rs.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 11
    }

    /// Uniform in `0..n`; `n` must be positive.
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn pick<'a>(&mut self, choices: &[&'a str]) -> &'a str {
        choices[self.below(choices.len())]
    }
}

fn setting(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

fn cases() -> usize {
    setting("SAYUKICLUS_FUZZ_CASES", DEFAULT_CASES as u64) as usize
}

fn seed() -> u64 {
    setting("SAYUKICLUS_FUZZ_SEED", 1)
}

fn random(salt: u64) -> Lcg {
    Lcg(seed() ^ salt)
}

/// A char boundary of `text` at random, from 0 to its length.
fn boundary(random: &mut Lcg, text: &str) -> usize {
    let mut at = random.below(text.len() + 1);
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// Byte ranges of the words of `line`, split at white space and at the
/// separators of comments and TOML, so `E=-76.1` offers `-76.1`.
fn words(line: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = None;
    for (at, ch) in line.char_indices() {
        if ch.is_whitespace() || matches!(ch, '=' | ',' | ':' | '(' | ')' | '"' | '[' | ']') {
            if let Some(begin) = start.take() {
                spans.push((begin, at));
            }
        } else if start.is_none() {
            start = Some(at);
        }
    }
    if let Some(begin) = start {
        spans.push((begin, line.len()));
    }
    spans
}

fn replace_word(random: &mut Lcg, line: &mut String, numeric: bool, choices: &[&str]) {
    let spans = words(line)
        .into_iter()
        .filter(|&(start, end)| !numeric || line[start..end].bytes().any(|b| b.is_ascii_digit()))
        .collect::<Vec<_>>();
    if spans.is_empty() {
        return;
    }
    let (start, end) = spans[random.below(spans.len())];
    line.replace_range(start..end, random.pick(choices));
}

/// One to four line-level changes to `text`.
fn mutate(random: &mut Lcg, text: &str) -> String {
    let mut lines = text
        .split_inclusive('\n')
        .map(str::to_string)
        .collect::<Vec<_>>();
    for _ in 0..1 + random.below(4) {
        if lines.is_empty() {
            lines.push(String::new());
        }
        let at = random.below(lines.len());
        match random.below(12) {
            // Delete a few lines.
            0 => {
                let end = (at + 1 + random.below(4)).min(lines.len());
                lines.drain(at..end);
            }
            // Repeat a few lines, up to three more times.
            1 => {
                let end = (at + 1 + random.below(4)).min(lines.len());
                let copy = lines[at..end].to_vec();
                for _ in 0..1 + random.below(3) {
                    lines.splice(at..at, copy.iter().cloned());
                }
            }
            2 => {
                let other = random.below(lines.len());
                lines.swap(at, other);
            }
            // A marker or separator inside a line.
            3 => {
                let token = random.pick(TOKENS);
                let position = boundary(random, &lines[at]);
                lines[at].insert_str(position, token);
            }
            4 | 5 => replace_word(random, &mut lines[at], true, NUMBERS),
            6 => replace_word(random, &mut lines[at], false, TOKENS),
            // Lines of another file of the corpus.
            7 => {
                let (_, other) = CORPUS[random.below(CORPUS.len())];
                let others = other.split_inclusive('\n').collect::<Vec<_>>();
                let from = random.below(others.len());
                let end = (from + 1 + random.below(8)).min(others.len());
                lines.splice(
                    at..at,
                    others[from..end].iter().map(|line| line.to_string()),
                );
            }
            // Cut a line short, losing its newline as a file cut off mid-write
            // does when it is the last.
            8 => {
                let position = boundary(random, &lines[at]);
                lines[at].truncate(position);
            }
            9 => {
                let (left, right) = (boundary(random, &lines[at]), boundary(random, &lines[at]));
                lines[at].replace_range(left.min(right)..left.max(right), "");
            }
            10 => lines.insert(at, format!("{}\n", random.pick(TOKENS))),
            // The file ends early.
            _ => {
                lines.truncate(at + 1);
                let position = boundary(random, &lines[at]);
                lines[at].truncate(position);
            }
        }
    }
    lines.concat()
}

// ---------------------------------------------------------------------------
// Catching panics.

thread_local! {
    static CATCHING: Cell<bool> = const { Cell::new(false) };
    static LAST_PANIC: RefCell<Option<String>> = const { RefCell::new(None) };
}

// The panic hook is global and tests run on several threads, so a caught panic
// is recorded for the thread that raised it, and every other panic, such as a
// failing assertion, still reaches the default hook and is printed.
fn install_hook() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let default = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            if CATCHING.with(Cell::get) {
                LAST_PANIC.with(|last| *last.borrow_mut() = Some(info.to_string()));
            } else {
                default(info);
            }
        }));
    });
}

/// Writes what is about to run to the file `SAYUKICLUS_FUZZ_TRACE` names, with the
/// test's name added, when that is set. A panic is caught and reported, but a
/// reader that loops or allocates without end is stopped from outside, by a
/// timeout or the kernel; the file then holds the input it was given.
fn trace(what: &str, input: &[u8]) {
    let Some(base) = std::env::var_os("SAYUKICLUS_FUZZ_TRACE") else {
        return;
    };
    let thread = std::thread::current();
    let mut path = PathBuf::from(base).into_os_string();
    path.push(format!(".{}", thread.name().unwrap_or("main")));
    let mut text = format!("{what}\n").into_bytes();
    text.extend_from_slice(input);
    fs::write(path, text).unwrap();
}

/// The panic `run` raised, with its location, or `None`.
fn panic_of(run: impl FnOnce()) -> Option<String> {
    CATCHING.with(|catching| catching.set(true));
    let outcome = panic::catch_unwind(AssertUnwindSafe(run));
    CATCHING.with(|catching| catching.set(false));
    outcome.err().map(|_| {
        LAST_PANIC
            .with(|last| last.borrow_mut().take())
            .unwrap_or_else(|| "a panic".to_string())
    })
}

/// Removes pieces of `input` while `reader` still panics on what is left: halves,
/// then quarters, and so on, first of the lines, then of the characters.
fn minimize(input: &str, reader: &dyn Fn(&str)) -> String {
    let still_panics = |text: &str| panic_of(|| reader(text)).is_some();
    let mut units = input
        .split_inclusive('\n')
        .map(str::to_string)
        .collect::<Vec<_>>();
    units = shrink(units, &still_panics);
    let text = units.concat();
    if text.len() > 4000 {
        return text;
    }
    shrink(text.chars().map(String::from).collect(), &still_panics).concat()
}

fn shrink(mut units: Vec<String>, still_panics: &dyn Fn(&str) -> bool) -> Vec<String> {
    let mut size = units.len().div_ceil(2);
    while size > 0 {
        let mut start = 0;
        while start < units.len() {
            let end = (start + size).min(units.len());
            let candidate = units[..start].concat() + &units[end..].concat();
            if still_panics(&candidate) {
                units.drain(start..end);
            } else {
                start += size;
            }
        }
        size /= 2;
    }
    units
}

/// A reader that takes text, with the name a failure reports.
struct Reader {
    name: &'static str,
    read: fn(&str),
}

/// The slowest call of a run, reported at its end. A call that takes seconds on
/// a file of fifty lines is work that grows faster than its input, which is a
/// bug of its own even where nothing panics.
#[derive(Default)]
struct Slowest {
    elapsed: Duration,
    reader: &'static str,
    input: String,
}

fn check(
    origin: &str,
    input: &str,
    readers: &[Reader],
    totals: &mut [Duration],
    slowest: &mut Slowest,
) {
    for (reader, total) in readers.iter().zip(totals.iter_mut()) {
        trace(reader.name, input.as_bytes());
        let started = Instant::now();
        let caught = panic_of(|| (reader.read)(input));
        let elapsed = started.elapsed();
        *total += elapsed;
        if elapsed > slowest.elapsed {
            *slowest = Slowest {
                elapsed,
                reader: reader.name,
                input: input.to_string(),
            };
        }
        if let Some(message) = caught {
            let small = minimize(input, &|text| (reader.read)(text));
            let dir = temp_dir(&format!("fuzz-{}", reader.name));
            fs::write(dir.join("input.txt"), input).unwrap();
            fs::write(dir.join("minimized.txt"), &small).unwrap();
            panic!(
                "{} panicked on a mutation of {origin} (SAYUKICLUS_FUZZ_SEED={}):\n{message}\n\nminimized input: {small:?}\n\nboth inputs are in {}",
                reader.name,
                seed(),
                dir.display()
            );
        }
    }
}

/// Every reader on each corpus file as it is, then on `cases()` mutations of it.
fn fuzz(salt: u64, readers: &[Reader]) {
    install_hook();
    let mut random = random(salt);
    let mut slowest = Slowest::default();
    let mut totals = vec![Duration::ZERO; readers.len()];
    let cases = cases();
    for (name, text) in CORPUS {
        check(name, text, readers, &mut totals, &mut slowest);
        for _ in 0..cases {
            let input = mutate(&mut random, text);
            check(name, &input, readers, &mut totals, &mut slowest);
        }
    }
    let times = readers
        .iter()
        .zip(&totals)
        .map(|(reader, total)| format!("{} {total:.1?}", reader.name))
        .collect::<Vec<_>>();
    println!(
        "{} cases of {} files; time in each reader: {}; slowest call: {} in {:.1?} on {:?}",
        cases * CORPUS.len(),
        CORPUS.len(),
        times.join(", "),
        slowest.reader,
        slowest.elapsed,
        slowest.input.chars().take(300).collect::<String>()
    );
}

// ---------------------------------------------------------------------------
// The readers.

const PROGRAMS: [Program; 4] = [
    Program::Crest,
    Program::Xtb,
    Program::Gaussian,
    Program::Orca,
];
const TASKS: [Task; 5] = [Task::Sample, Task::Opt, Task::Freq, Task::Optfreq, Task::Sp];

/// What a command does with frames it has read, on ensembles small enough to
/// keep each case fast: isostat in both modes and with the RMSD and rotational
/// tests, bonds, and the fingerprints.
fn use_frames(frames: &[Frame]) {
    let atoms = frames.iter().map(|frame| frame.atoms.len()).sum::<usize>();
    if frames.len() > 12 || atoms > 200 {
        return;
    }
    for frame in frames {
        let _ = bonds(&frame.atoms, &BondRules::default());
        let _ = rotational_constants(frame);
        let _ = distance_fingerprint(frame);
    }
    let fast = IsostatOptions::default();
    let cregen = IsostatOptions {
        mode: IsostatMode::Cregen,
        ..IsostatOptions::default()
    };
    let filtered = IsostatOptions {
        rmsd_threshold_angstrom: Some(0.125),
        rotational_threshold: Some(0.01),
        energy_window_kcal: Some(3.0),
        boltzmann_threshold: Some(0.01),
        ..IsostatOptions::default()
    };
    for options in [fast, cregen, filtered] {
        let _ = cluster_frames(frames, &options);
    }
}

fn read_xyz(text: &str) {
    for unit in [
        EnergyUnit::Hartree,
        EnergyUnit::KcalMol,
        EnergyUnit::KjMol,
        EnergyUnit::Ev,
    ] {
        let _ = parse_xyz_in_unit(text, "fuzz.xyz", None, unit);
    }
    let keys = ["G".to_string(), "E".to_string()];
    if let Ok(frames) = parse_xyz(text, "fuzz.xyz", Some(&keys)) {
        use_frames(&frames);
    }
    if let Ok(frames) = parse_xyz(text, "fuzz.xyz", None) {
        use_frames(&frames);
    }
    // Every line as a comment, through one reader for each set of keys as a file
    // is read, and the first few through `parse_comment`, which makes a reader
    // for each.
    let readers = [
        CommentReader::new(None, EnergyUnit::Hartree),
        CommentReader::new(Some(&keys), EnergyUnit::Ev),
    ];
    for (index, line) in text.lines().enumerate() {
        for reader in &readers {
            let _ = reader.read(line);
        }
        let _ = crest_comment_energy(line);
        if index < 3 {
            let _ = parse_comment(line, None);
        }
    }
}

fn read_structure_file(text: &str) {
    for name in [
        "fuzz.xyz", "fuzz.gjf", "fuzz.com", "fuzz.inp", "fuzz.log", "fuzz.out", "fuzz",
    ] {
        if let Ok((_, frames)) = parse_structure_text(name, text) {
            use_frames(&frames);
        }
    }
}

fn read_evidence(text: &str) {
    for program in PROGRAMS {
        for task in TASKS {
            if let Ok(evidence) = Evidence::read(program, task, text) {
                let _ = evidence.verdict(program, task);
                let _ = evidence.imaginary_frequencies();
            }
        }
        let _ = diagnose(program, text);
    }
}

fn read_geometries(text: &str) {
    let _ = orca_path(text);
    let _ = orca_last_geometry(text);
    let _ = gaussian_path(text);
    let _ = gaussian_last_geometry(text);
    let _ = gaussian_geometries(text);
}

fn read_thermo(text: &str) {
    let water = parse_xyz(XYZ, "water.xyz", None).unwrap().remove(0);
    let _ = gaussian_electronic_energy(text);
    let _ = imaginary_frequency_warning(text);
    for engine in [ThermoEngine::Gaussian, ThermoEngine::Orca] {
        let _ = parse_thermo_log(engine, text);
        for model in [ThermoModel::Rrho, ThermoModel::Qrrho] {
            let options = ThermoOptions {
                engine,
                model,
                ..ThermoOptions::default()
            };
            let _ = thermo_frame(&water, text, &options);
        }
    }
}

fn read_user_text(text: &str) {
    let decoded = decode_user_text(text.as_bytes());
    let _ = parse_xyz(&decoded.text, "fuzz.xyz", None);
}

fn read_job_files(text: &str) {
    if let Ok(job) = JobFile::parse(text) {
        let _ = job.resolve(false);
        let _ = job.resolve(true);
    }
    let _ = SiteFile::parse(text, Path::new("/nonexistent/site.toml"));
    for line in text.lines().take(40) {
        let _ = parse_energy_expression(line);
        let _ = Quantity::parse(line);
        let _ = MethodChoice::parse(Some(line));
        for program in PROGRAMS {
            let _ = program_options(program, line, "fuzz");
        }
    }
}

// The 0.4 reader takes a path, so each input is written to one file first.
fn read_old_config(text: &str) {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    let path = DIR
        .get_or_init(|| temp_dir("fuzz-config"))
        .join("sayuki.toml");
    fs::write(&path, text).unwrap();
    let _ = SayukiConfig::load(&path);
}

const TEXT_READERS: &[Reader] = &[
    Reader {
        name: "xyz",
        read: read_xyz,
    },
    Reader {
        name: "structure-file",
        read: read_structure_file,
    },
    Reader {
        name: "evidence",
        read: read_evidence,
    },
    Reader {
        name: "geometries",
        read: read_geometries,
    },
    Reader {
        name: "thermo",
        read: read_thermo,
    },
    Reader {
        name: "user-text",
        read: read_user_text,
    },
    Reader {
        name: "job-files",
        read: read_job_files,
    },
    Reader {
        name: "old-config",
        read: read_old_config,
    },
];

#[test]
fn readers_never_panic_on_mutated_files() {
    fuzz(0x5a17_c1a5, TEXT_READERS);
}

/// Bytes a person's editor may have written: byte order marks, odd lengths of
/// UTF-16, and bytes that are no UTF-8 at all.
#[test]
fn decoding_never_panics_on_mutated_bytes() {
    install_hook();
    let mut random = random(0xb17e5);
    let prefixes: [&[u8]; 5] = [
        b"",
        b"\xef\xbb\xbf",
        b"\xff\xfe",
        b"\xfe\xff",
        b"\x00\x00\xfe\xff",
    ];
    for (name, text) in CORPUS {
        for case in 0..cases() {
            let mut bytes = prefixes[case % prefixes.len()].to_vec();
            if case % 3 == 0 {
                // As UTF-16, little or big endian.
                for unit in text.encode_utf16() {
                    let pair = if case % 2 == 0 {
                        unit.to_le_bytes()
                    } else {
                        unit.to_be_bytes()
                    };
                    bytes.extend_from_slice(&pair);
                }
            } else {
                bytes.extend_from_slice(text.as_bytes());
            }
            for _ in 0..1 + random.below(6) {
                let at = random.below(bytes.len() + 1);
                match random.below(3) {
                    0 => bytes.insert(at, random.next() as u8),
                    1 if at < bytes.len() => {
                        bytes.remove(at);
                    }
                    _ => bytes.truncate(at),
                }
            }
            trace("decoding", &bytes);
            if let Some(message) = panic_of(|| {
                let decoded = decode_user_text(&bytes);
                let _ = parse_xyz(&decoded.text, "fuzz.xyz", None);
            }) {
                panic!(
                    "decoding a mutation of {name} panicked (SAYUKICLUS_FUZZ_SEED={}):\n{message}\n\nbytes: {bytes:?}",
                    seed()
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The pages' calls.

/// A request of each kind the workbench and the report send, around `text` as
/// the file the page holds.
fn page_requests(name: &str, text: &str) -> Vec<(&'static str, Value)> {
    let file = |extra: Value| {
        let mut request = json!({ "name": name, "text": text });
        if let (Some(request), Some(extra)) = (request.as_object_mut(), extra.as_object()) {
            request.extend(extra.clone());
        }
        request
    };
    vec![
        ("read", file(json!({}))),
        ("frames", file(json!({ "frames": [0, 1] }))),
        ("rotors", file(json!({ "frame": 0 }))),
        (
            "torsions",
            file(json!({
                "frame": 0, "bonds": [[0, 1]], "count": 3, "seed": 7,
                "angle_step": 120.0, "collision_min_distance": 0.7,
                "dedup_threshold": 0.05, "allow_partial": true
            })),
        ),
        (
            "assemble",
            json!({
                "fragments": [
                    file(json!({ "frame": 0, "copies": 2, "fixed": false })),
                    { "name": "water.xyz", "text": XYZ, "frame": 0, "copies": 1, "fixed": true }
                ],
                "count": 2, "seed": 3, "box_size": 8.0, "min_distance": 1.5,
                "min_radius": null, "max_radius": 6.0, "dedup_threshold": 0.1,
                "allow_partial": true
            }),
        ),
        (
            "dedup",
            file(json!({
                "mode": "cregen", "energy_threshold": 0.05, "energy_window": 6.0,
                "rmsd": 0.125, "energy_unit": "kcal/mol"
            })),
        ),
        (
            "select",
            json!({
                "symbols": ["O", "H", "H"], "scale": 1000,
                "candidates": [
                    { "id": "c001", "energy_hartree": -76.0, "xyz": [0, 0, 0, 960, 0, 0, -240, 930, 0] },
                    { "id": "c002", "energy_hartree": -75.999999, "xyz": [0, 0, 0, 960, 0, 0, -240, 930, 0] },
                    { "id": "c003", "energy_hartree": -75.99, "xyz": [0, 0, 0, 960, 0, 0, -900, 400, 0] }
                ],
                "keep": { "preset": "standard", "energy_window": 5.0, "rmsd": 0.125,
                          "energy_threshold": 0.05, "population": 0.99, "max_structures": 10 },
                "free_energy": false, "temperature": 298.15
            }),
        ),
        ("version", json!(null)),
    ]
}

/// Values a mutation puts in place of one in a request. Counts stay small or go
/// past the page's limit, so a case is never a long generation that passes; a
/// generation that is slow by design is not what this test looks for.
fn odd_value(random: &mut Lcg) -> Value {
    match random.below(16) {
        0 => json!(0),
        1 => json!(-1),
        2 => json!(1),
        3 => json!(2.5),
        4 => json!(1e308),
        5 => json!(-1e308),
        6 => json!(1e-308),
        7 => json!(u64::MAX),
        8 => json!(i64::MIN),
        9 => json!(5001),
        10 => json!(null),
        11 => json!("fast"),
        12 => json!([]),
        13 => json!({}),
        14 => json!([[0, 0], [2, 99], [u64::MAX, 1]]),
        _ => json!(""),
    }
}

/// Every value in `request`, as paths of keys and indices, so a mutation can
/// reach a number inside the candidates as well as a top-level field.
fn value_paths(value: &Value, path: &mut Vec<Value>, out: &mut Vec<Vec<Value>>) {
    out.push(path.clone());
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                path.push(json!(key));
                value_paths(child, path, out);
                path.pop();
            }
        }
        Value::Array(items) => {
            for (index, child) in items.iter().enumerate() {
                path.push(json!(index));
                value_paths(child, path, out);
                path.pop();
            }
        }
        _ => {}
    }
}

fn at_path<'a>(value: &'a mut Value, path: &[Value]) -> Option<&'a mut Value> {
    path.iter().try_fold(value, |value, step| match step {
        Value::String(key) => value.get_mut(key.as_str()),
        Value::Number(index) => value.get_mut(index.as_u64()? as usize),
        _ => None,
    })
}

fn mutate_request(random: &mut Lcg, request: &mut Value) {
    for _ in 0..1 + random.below(3) {
        let mut paths = Vec::new();
        value_paths(request, &mut Vec::new(), &mut paths);
        let path = &paths[random.below(paths.len())];
        let removal = random.below(5) == 0;
        if removal && !path.is_empty() {
            let (last, parent) = path.split_last().unwrap();
            match (at_path(request, parent), last) {
                (Some(Value::Object(map)), Value::String(key)) => {
                    map.remove(key);
                }
                (Some(Value::Array(items)), Value::Number(index)) => {
                    let index = index.as_u64().unwrap() as usize;
                    if index < items.len() {
                        items.remove(index);
                    }
                }
                _ => {}
            }
        } else if let Some(slot) = at_path(request, path) {
            *slot = odd_value(random);
        }
    }
}

fn check_page_call(op: &str, input: &str, calls: &mut usize) {
    for (module, call) in [
        (
            "workbench",
            sayuki_web::api::call as fn(&str, &str) -> String,
        ),
        ("report", sayuki_web::api::report_call),
    ] {
        *calls += 1;
        trace(&format!("{module} {op}"), input.as_bytes());
        let mut answer = String::new();
        if let Some(message) = panic_of(|| answer = call(op, input)) {
            panic!(
                "{module} call {op} panicked (SAYUKICLUS_FUZZ_SEED={}):\n{message}\n\nrequest: {input}",
                seed()
            );
        }
        let parsed: Value = serde_json::from_str(&answer).unwrap_or_else(|error| {
            panic!("{module} call {op} answered no JSON ({error}): {answer}")
        });
        assert!(
            parsed.get("ok").is_some() != parsed.get("error").is_some(),
            "{module} call {op} answered neither ok nor error: {answer}"
        );
    }
}

/// The pages' calls on mutated files, on requests with odd values, and on
/// request texts cut short, never panic and always answer `ok` or `error`: a
/// panic would trap the page's module.
#[test]
fn page_calls_never_panic() {
    install_hook();
    let mut random = random(0x9a6e);
    let mut calls = 0;
    let readable = [
        "ensemble.xyz",
        "molecule.gjf",
        "molecule.inp",
        "gaussian.log",
        "orca.out",
    ];
    for (name, text) in CORPUS.iter().filter(|(name, _)| readable.contains(name)) {
        for (op, request) in page_requests(name, text) {
            check_page_call(op, &request.to_string(), &mut calls);
        }
        for case in 0..cases() / 3 {
            let mutated = mutate(&mut random, text);
            for (op, mut request) in page_requests(name, &mutated) {
                if case % 2 == 1 {
                    mutate_request(&mut random, &mut request);
                }
                let mut input = request.to_string();
                if case % 7 == 3 {
                    let cut = boundary(&mut random, &input);
                    input.truncate(cut);
                }
                check_page_call(op, &input, &mut calls);
            }
        }
    }
    check_page_call("no-such-call", "{}", &mut calls);
    println!("{calls} page calls");
}
