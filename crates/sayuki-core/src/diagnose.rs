//! Why a calculation of the job model failed, in the program's own words, and
//! what to change (section 6.4 of docs/v1-overhaul.zh.md).
//!
//! Evidence (`evidence.rs`) decides whether a calculation converged; this module
//! only explains a calculation that did not end normally. It reads text and never
//! passes a structure: a line that matches here can also appear in a successful
//! run's log, so `Evidence::read` asks for a diagnosis only when the program's own
//! normal-termination line is missing or not the last one.
//!
//! Every marker is a line from a real log or from the program's source, the same
//! lines the 0.4 runner's tables (`engine/run/backend/`) match. The advice is
//! separate from 0.4's because it names the 1.0 settings: the `load` lines and
//! `command` under `[programs.NAME]` in `site.toml`, a step's `method` and
//! `memory_gb` in `job.toml`, and the commands `retry`, `drop`, and `site init`.
//! A failure the job cannot fix by itself, such as a missing library on the
//! compute node, is still worth a sentence, because the log's last line rarely
//! names it: Gaussian's crash handler buries its message under register dumps, and
//! ORCA's last line names only the module that stopped.
//!
//! One cause is read in a log that did end normally: an option the xtb under
//! ORCA ignored (`orca_ignored_xtb_option`), because the result then belongs to
//! another method.
//!
//! Tables are searched from the end of the log, so the line closest to the end
//! wins when an earlier step recovered from a problem. A program's own table comes
//! before the lines every program can print, so ORCA's `mpirun: not found` is not
//! taken for a missing program.

use crate::evidence::Program;

/// A failed calculation's cause: the program's line, made readable, and what to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnosis {
    pub reason: String,
    /// `None` for a message no table knows, quoted so a person can look it up.
    pub advice: Option<&'static str>,
}

impl Diagnosis {
    /// One sentence for `status`, `held/`, and the report.
    pub fn sentence(&self, program: Program) -> String {
        let quoted = self.reason.trim_end_matches('.');
        match self.advice {
            Some(advice) => format!("{} log: \"{quoted}\". {advice}", program.label()),
            None => format!("{} log: \"{quoted}\"", program.label()),
        }
    }
}

#[derive(Clone, Copy)]
enum Marker {
    /// Anywhere in the line.
    Contains(&'static str),
    /// At the end of the trimmed line. dash words a missing program as
    /// `./run.sh: 4: g16: not found`, from its source's `%s: %d: %s: not found`,
    /// and only its end is fixed.
    EndsWith(&'static str),
}

impl Marker {
    fn matches(self, line: &str) -> bool {
        match self {
            Self::Contains(text) => line.contains(text),
            Self::EndsWith(text) => line.trim_end().ends_with(text),
        }
    }
}

struct KnownFailure {
    marker: Marker,
    advice: &'static str,
}

const fn known(text: &'static str, advice: &'static str) -> KnownFailure {
    KnownFailure {
        marker: Marker::Contains(text),
        advice,
    }
}

const CHARGE_ADVICE: &str = "The charge and multiplicity do not fit this structure's electron count. They are fixed once a step has run, so make a new job with the right --charge and --multiplicity.";
const LOAD_ADVICE: &str = "The program did not start in the job. Check its load lines and command under [programs] in site.toml; `sayukiclus site init` tests them on a compute node.";

// Lines the shell or the system prints for any program. bash says `command not
// found`; dash, /bin/sh on Debian and Ubuntu, says `not found` at the end.
const COMMON_FAILURES: &[KnownFailure] = &[
    known("command not found", LOAD_ADVICE),
    KnownFailure {
        marker: Marker::EndsWith(": not found"),
        advice: LOAD_ADVICE,
    },
    known(
        "cannot open shared object file",
        "A library the program needs was not found in the job. Check the load lines under [programs] in site.toml; `sayukiclus site init` tests them on a compute node.",
    ),
    known(
        "No space left on device",
        "The disk is full. Free space, or move the program's scratch directory to a larger disk in its load lines in site.toml.",
    ),
    known(
        "Permission denied",
        "A file or program could not be opened. `sayukiclus site init` names a directory the job cannot enter, with the chmod that fixes it.",
    ),
];

// Gaussian's own messages, each the line it prints just before terminating.
const GAUSSIAN_FAILURES: &[KnownFailure] = &[
    known("combination of multiplicity", CHARGE_ADVICE),
    known(
        "Error in internal coordinate system",
        "Internal coordinates broke down, usually at a nearly linear angle. Make the step's method a Gaussian template file whose route has Opt=Cartesian, then retry.",
    ),
    known(
        "FormBX had a problem",
        "Internal coordinates broke down, usually at a nearly linear angle. Make the step's method a Gaussian template file whose route has Opt=Cartesian, then retry.",
    ),
    known(
        "Erroneous write",
        "Gaussian could not write its scratch file, usually because the disk is full. Free space, or point GAUSS_SCRDIR at a larger disk in the load lines of [programs.gaussian] in site.toml.",
    ),
    // Gaussian's Fortran runtime failing to open a file, before Gaussian prints any
    // termination line of its own. The line after it names the file; seen with a
    // GAUSS_SCRDIR that did not exist inside the job.
    known(
        "FIO-F-/OPEN/",
        "Gaussian could not open a file; run.log names it on the next line. Usually GAUSS_SCRDIR does not exist in the job: create it in the load lines of [programs.gaussian] in site.toml, for example mkdir -p \"$GAUSS_SCRDIR\".",
    ),
    known(
        "could not allocate memory",
        "Gaussian could not get the memory its %Mem asks for, which SayukiClus sets from memory_gb. Lower memory_gb, or check that the queue gives a job that much.",
    ),
    known(
        "Out-of-memory error",
        "Gaussian needs more memory than %Mem gives it. Raise memory_gb for the step; SayukiClus sets %Mem from it.",
    ),
    known(
        "Small interatomic distances",
        "Two atoms are too close together. Look at this structure, and drop it if it is broken.",
    ),
    known(
        "Problem with the distance matrix",
        "Two atoms are too close together. Look at this structure, and drop it if it is broken.",
    ),
    known(
        "Atomic number out of range",
        "The basis set does not cover an element in this molecule. Choose another basis set in the step's method.",
    ),
    known(
        "QPERR",
        "Gaussian could not read the route. Check the step's method keywords or Gaussian template.",
    ),
    // Input that ends inside the molecule section: a template without
    // {coordinates}, or with its sections out of order.
    known(
        "End of file in ZSymb",
        "Gaussian reached the end of the input inside the molecule section. Check that the Gaussian template has {coordinates} after the charge and multiplicity line.",
    ),
    known(
        "Charge and multiplicity card seems defective",
        "Gaussian could not read the charge and multiplicity line. Check the Gaussian template.",
    ),
];

const GAUSSIAN_ERROR: &str = "Error termination";
// Lines Gaussian prints around a termination; the message is above them.
const GAUSSIAN_BOOKKEEPING: &[&str] = &[
    "Error termination",
    "Job cpu time",
    "Elapsed time",
    "File lengths",
];

// ORCA's own messages, and Open MPI's when ORCA runs through it.
const ORCA_FAILURES: &[KnownFailure] = &[
    known("-> impossible", CHARGE_ADVICE),
    // %pal asking for more processes than the job has slots; ORCA then stops in
    // Startup, below Open MPI's dashed box.
    known(
        "not enough slots available",
        "MPI had fewer slots than ORCA's %pal asks for. Leave %pal out of the ORCA template so SayukiClus writes it from the step's cores, or lower cores.",
    ),
    // With %pal, ORCA starts its parallel modules through `mpirun` from PATH, and
    // /bin/sh reports it missing. The job's environment decides this, not the
    // login shell's.
    known(
        "mpirun: not found",
        "ORCA runs in parallel through mpirun, and the job could not find it. Put Open MPI's bin and lib directories on PATH and LD_LIBRARY_PATH in the load lines of [programs.orca] in site.toml; `sayukiclus site init` tests them on a compute node.",
    ),
    // Seen with ORCA 6.1.1 under Open MPI builds other than the one that site
    // used for ORCA, while a small test molecule ran with every build; a
    // Fortran-enabled build fixed it there.
    known(
        "MPI_Type_match_size",
        "Open MPI stopped ORCA's parallel run. This happens with an Open MPI build that does not match ORCA's; one built with Fortran support has fixed it. Load a matching build in [programs.orca] in site.toml and test it with this molecule (`sayukiclus site init --molecule`): a small molecule can run with a mismatched build.",
    ),
    known(
        "UNRECOGNIZED OR DUPLICATED KEYWORD",
        "ORCA could not read the ! line. Check the step's method keywords or ORCA template.",
    ),
    known(
        "INPUT ERROR",
        "ORCA could not read its input. Check the step's method or ORCA template.",
    ),
    known(
        "increase MaxCore",
        "ORCA ran out of memory per core. Raise memory_gb for the step; SayukiClus sets %maxcore from it.",
    ),
    // ORCA 7.0.0 stops this way, with exit status 55 and no termination line, when
    // MOIST solvation meets SMD, as a keyword method in a solvent writes it.
    // `check` refuses the combination on the rendered input (job/method/orca.rs).
    known(
        "SMD is not available with moist",
        "ORCA 7's MOIST solvation does not run beside SMD, which SayukiClus writes for [molecule] solvent in a method given as keywords. Write a MOIST method as an .inp template with the solvent in its MOIST keyword, such as IEFPCM(water), or leave the MOIST keywords out.",
    ),
];

// ORCA 6.1.1 and 7.0.0 print an error as `[file <source>, line <n>]: Error ...`,
// such as `Error : multiplicity (1) is odd ...` or `Error (ORCA/MOIST): SMD is not
// available with moist`. One no table knows is quoted without advice. ORCA 7.0.0
// can stop on one without printing `ORCA finished by error termination`, and the
// log then gives no other cause.
const ORCA_SOURCE_PREFIX: &str = "[file ";
const ORCA_ERROR_WORD: &str = "Error";

fn orca_error_line(lines: &[&str]) -> Option<Diagnosis> {
    lines.iter().rev().find_map(|line| {
        if !line.trim_start().starts_with(ORCA_SOURCE_PREFIX) {
            return None;
        }
        let reason = readable(line);
        reason.starts_with(ORCA_ERROR_WORD).then_some(Diagnosis {
            reason,
            advice: None,
        })
    })
}

// ORCA runs its xTB methods through an xtb binary, `otool_xtb` beside ORCA or the
// one `XTBEXE` names, with options of ORCA's choosing. An xtb that does not know
// one warns and carries on without it, and ORCA still ends normally. ORCA 7.0.0
// asks for g-xTB with `--gxtb`, which only the g-xTB binary knows: with the
// regular xtb 6.8.0 the real log (tests/fixtures/orca7/gxtb.out) reads
// `-1- prog_main_parseArguments: Unknown option '--gxtb' provided` and goes on
// with GFN2-xTB. The result is then not the method the step asks for, so it is
// failed even after a normal termination; running it again gives the same.
const XTB_UNKNOWN_OPTION: &str = "prog_main_parseArguments: Unknown option";
const XTB_UNKNOWN_OPTION_ADVICE: &str = "The xtb that ORCA runs did not know an option ORCA gave it and ran without it, so the result is not the method this step asks for; for g-xTB it runs GFN2-xTB. ORCA 7 runs g-xTB only through the g-xTB binary from the Grimme group: name it in the load lines of [programs.orca] in site.toml, as `export XTBEXE=/path/to/that/binary`.";

/// An option the xtb under ORCA ignored, for a log that may have ended normally.
pub fn orca_ignored_xtb_option(log: &str) -> Option<Diagnosis> {
    let lines = log.lines().collect::<Vec<_>>();
    find_known(
        &lines,
        &[known(XTB_UNKNOWN_OPTION, XTB_UNKNOWN_OPTION_ADVICE)],
    )
}

/// The cause of a calculation that did not end normally, if its log names one.
pub fn diagnose(program: Program, log: &str) -> Option<Diagnosis> {
    let lines = log.lines().collect::<Vec<_>>();
    let own: &[KnownFailure] = match program {
        Program::Gaussian => GAUSSIAN_FAILURES,
        Program::Orca => ORCA_FAILURES,
        Program::Crest | Program::Xtb => &[],
    };
    find_known(&lines, own)
        .or_else(|| find_known(&lines, COMMON_FAILURES))
        .or_else(|| match program {
            // `Error termination via Lnk1e in l502.exe` names only the link; the
            // message is the line above, often hidden under a crash dump.
            Program::Gaussian => line_before(&lines, GAUSSIAN_ERROR, GAUSSIAN_BOOKKEEPING),
            // ORCA's `finished by error termination` line already names the module,
            // and the line above it is as often a progress line as a cause; its
            // own `[file ...]: Error` line is the cause. xTB's cause is read by
            // its evidence, and CREST prints none of its own.
            Program::Orca => orca_error_line(&lines),
            _ => None,
        })
}

fn find_known(lines: &[&str], table: &[KnownFailure]) -> Option<Diagnosis> {
    lines.iter().enumerate().rev().find_map(|(index, line)| {
        table
            .iter()
            .find(|known| known.marker.matches(line))
            .map(|known| Diagnosis {
                reason: message_at(lines, index),
                advice: Some(known.advice),
            })
    })
}

// For an error no table knows: the program's last words before `marker`, skipping
// the bookkeeping lines around a termination and rules made only of punctuation.
fn line_before(lines: &[&str], marker: &str, bookkeeping: &[&str]) -> Option<Diagnosis> {
    let end = lines.iter().rposition(|line| line.contains(marker))?;
    let index = (0..end).rev().find(|&index| {
        let line = lines[index].trim();
        line.chars().any(char::is_alphanumeric)
            && !bookkeeping.iter().any(|skip| line.contains(skip))
    })?;
    Some(Diagnosis {
        reason: readable(lines[index]),
        advice: None,
    })
}

/// The message on line `index`, joined with the lines it wraps onto and with
/// the program's framing removed.
///
/// Programs wrap long messages at a fixed width. ORCA 6.1.1 prints
///
/// ```text
///        The optimization did not converge but reached the maximum number of
///        optimization cycles.
/// ```
///
/// and Open MPI wraps the same way without indenting. A line that ends on a
/// letter or digit, followed by a line that starts in lower case, is read as one
/// sentence with it. A line that ends in punctuation stands alone, and so does
/// one followed by a capitalized line, such as Gaussian's `-- Number of steps
/// exceeded,  NStep=   3` above `Error termination request`.
pub fn message_at(lines: &[&str], index: usize) -> String {
    let mut text = lines[index].trim_end().to_string();
    for line in &lines[index + 1..] {
        let continues = text.ends_with(|ch: char| ch.is_ascii_alphanumeric())
            && line
                .trim_start()
                .starts_with(|ch: char| ch.is_ascii_lowercase());
        if !continues {
            break;
        }
        text.push(' ');
        text.push_str(line.trim());
    }
    readable(&text)
}

/// A program's message without its framing, for a sentence.
///
/// Program output pads numbers into columns, which reads badly in a sentence.
/// ORCA prefixes its messages with the source file that raised them, xTB and
/// ORCA frame them in asterisks (`*** FAILED TO CONVERGE ... ***`) or dashes, xTB
/// numbers its error stack (`-1- ...`), and Gaussian starts some with `-- `. Only
/// that framing is removed, never text inside the message.
pub fn readable(line: &str) -> String {
    let message = match line.trim().strip_prefix("[file ") {
        Some(rest) => rest.split_once("]: ").map_or(line, |(_, message)| message),
        None => line,
    };
    let message = message.trim().trim_matches('*').trim();
    // `--- The Coupled-Cluster iterations have NOT converged ---`
    let message = match message
        .strip_prefix("---")
        .and_then(|inner| inner.strip_suffix("---"))
    {
        Some(inner) => inner.trim(),
        None => message,
    };
    let message = message.strip_prefix("-- ").unwrap_or(message);
    let message = without_stack_number(message);
    let message = message.trim_end_matches(':');
    message.split_whitespace().collect::<Vec<_>>().join(" ")
}

// `-2- Single point calculation terminated` above `-1- tblite_calculator_
// singlepoint: SCF not converged in 250 cycles`; the number says nothing to a
// person. Gaussian's `-- Stationary point found.` has no number and is handled
// by the caller.
fn without_stack_number(message: &str) -> &str {
    message
        .strip_prefix('-')
        .and_then(|rest| rest.split_once("- "))
        .filter(|(number, _)| !number.is_empty() && number.chars().all(|ch| ch.is_ascii_digit()))
        .map_or(message, |(_, rest)| rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    // From a real g16 run: the cause, then a crash dump that fills the tail.
    const GAUSSIAN_IMPOSSIBLE_SPIN: &str = " Leave Link  101 at Sat Oct 31 03:33:30 2026, MaxMem=  8000000000 cpu:               0.0 elap:               0.0
 The combination of multiplicity 1 and     1 electrons is impossible.
 Error termination via Lnk1e in /opt/g16/l301.exe at Sat Oct 31 03:33:30 2026.
 Job cpu time:       0 days  0 hours  0 minutes  0.2 seconds.
 Elapsed time:       0 days  0 hours  0 minutes  0.2 seconds.
 File lengths (MBytes):  RWF=      6 Int=      0 D2E=      0 Chk=      1 Scr=      1
Error: segmentation violation
   rax 0x0000000000000000, rbx 0x000000005a14f498, rcx 0x00007e244c645ebb
Aborted (core dumped)
";

    #[test]
    fn gaussian_cause_is_found_above_its_crash_dump() {
        let found = diagnose(Program::Gaussian, GAUSSIAN_IMPOSSIBLE_SPIN).unwrap();
        assert_eq!(
            found.reason,
            "The combination of multiplicity 1 and 1 electrons is impossible."
        );
        assert_eq!(found.advice, Some(CHARGE_ADVICE));
        assert_eq!(
            found.sentence(Program::Gaussian),
            format!("Gaussian log: \"The combination of multiplicity 1 and 1 electrons is impossible\". {CHARGE_ADVICE}")
        );
    }

    // Lines from ORCA 6.1.1 logs under Slurm, with paths, host names and process
    // numbers replaced; lines between the quoted ones are left out. The same
    // fixtures as the 0.4 runner's.
    #[test]
    fn orca_without_mpirun_is_not_taken_for_a_missing_orca() {
        let log = "Atom  23H    basis set group =>   3\nsh: 1: mpirun: not found\n\nORCA finished by error termination in Startup\nCalling Command: mpirun -np 4  /PATH/orca_startup_mpi orca-final-sp.int.tmp orca-final-sp\n";
        let found = diagnose(Program::Orca, log).unwrap();
        assert_eq!(found.reason, "sh: 1: mpirun: not found");
        assert!(found.advice.unwrap().contains("[programs.orca]"));
    }

    #[test]
    fn an_open_mpi_abort_points_at_the_mpi_build() {
        let log = "Performing Cholesky decomposition & store         ...        [HOST:1234] *** An error occurred in MPI_Type_match_size\n[HOST:1234] *** MPI_ERRORS_ARE_FATAL (processes in this communicator will now abort,\nORCA finished by error termination in LEANSCF\nCalling Command: mpirun -np 4  /PATH/orca_leanscf_mpi orca-final-sp.gbw orca-final-sp\n  .... aborting the run\n";
        let found = diagnose(Program::Orca, log).unwrap();
        assert!(found.reason.contains("MPI_Type_match_size"), "{found:?}");
        assert!(found.advice.unwrap().contains("Fortran"));
    }

    #[test]
    fn orca_impossible_spin_loses_its_source_file_prefix() {
        let log = "Atom   1H    basis set group =>   1\n[file orca_main/main_util_tools.cpp, line 749]: Error : multiplicity (1) is odd and number of electrons (1) is odd -> impossible\n\n";
        let found = diagnose(Program::Orca, log).unwrap();
        assert_eq!(
            found.reason,
            "Error : multiplicity (1) is odd and number of electrons (1) is odd -> impossible"
        );
        assert_eq!(found.advice, Some(CHARGE_ADVICE));
    }

    #[test]
    fn open_mpi_wrapped_message_is_read_as_one_sentence() {
        let rule = "-".repeat(74);
        let log = format!(
            "{rule}\nThere are not enough slots available in the system to satisfy the 8\nslots that were requested by the application:\n\n  /PATH/orca_startup_mpi\n\nEither request fewer slots for your application, or make more slots\navailable for use.\n{rule}\n\nORCA finished by error termination in Startup\nCalling Command: mpirun -np 8  /PATH/orca_startup_mpi orca.int.tmp orca\n[file orca_tools/qcmsg.cpp, line 394]:\n  .... aborting the run\n"
        );
        let found = diagnose(Program::Orca, &log).unwrap();
        assert_eq!(
            found.reason,
            "There are not enough slots available in the system to satisfy the 8 slots that were requested by the application"
        );
    }

    // Lines from a Gaussian 16 C.02 run under /bin/sh, with paths replaced.
    #[test]
    fn gaussian_scratch_directory_that_does_not_exist() {
        let log = "sh: 93: ulimit: Illegal option -u\nFIO/stdio: No such file or directory\nFIO-F-/OPEN/unit=11/error code returned by host stdio - 2.\n File name = /PATH/Gau-1234.inp\n In source file ml0.f, at line number 197\nAborted (core dumped)\n";
        let found = diagnose(Program::Gaussian, log).unwrap();
        assert!(found.reason.starts_with("FIO-F-/OPEN/"));
        assert!(found.advice.unwrap().contains("GAUSS_SCRDIR"));
    }

    #[test]
    fn a_missing_program_is_named_by_bash_and_by_dash() {
        let bash = diagnose(
            Program::Gaussian,
            "./run.sh: line 4: g16: command not found\n",
        )
        .unwrap();
        assert_eq!(bash.advice, Some(LOAD_ADVICE));
        let dash = diagnose(Program::Xtb, "./run.sh: 4: xtb: not found\n").unwrap();
        assert_eq!(dash.reason, "./run.sh: 4: xtb: not found");
        assert_eq!(dash.advice, Some(LOAD_ADVICE));
    }

    #[test]
    fn an_unknown_gaussian_error_is_quoted_without_advice() {
        let log = " Some new complaint from link 502.\n Job cpu time: 1\n Error termination via Lnk1e in l502.exe\n";
        let found = diagnose(Program::Gaussian, log).unwrap();
        assert_eq!(found.reason, "Some new complaint from link 502.");
        assert_eq!(found.advice, None);
        assert_eq!(
            found.sentence(Program::Gaussian),
            "Gaussian log: \"Some new complaint from link 502\""
        );
    }

    // From a real ORCA 7.0.0 log (tests/fixtures/orca7/moist-smd.out): ORCA
    // printed the line twice and stopped with status 55, without a termination
    // line.
    #[test]
    fn orca_7_moist_beside_smd_is_a_known_failure() {
        let log = "[file orca_tools/Tool-Moist/moist_input.cpp, line 561]: Error (ORCA/MOIST): SMD is not available with moist\n\n  ***********************************\n  * Starting time: DATE\n  ***********************************\n\n[file orca_tools/Tool-Moist/moist_input.cpp, line 561]: Error (ORCA/MOIST): SMD is not available with moist\n";
        let found = diagnose(Program::Orca, log).unwrap();
        assert_eq!(
            found.reason,
            "Error (ORCA/MOIST): SMD is not available with moist"
        );
        assert!(found.advice.unwrap().contains("IEFPCM(water)"));
    }

    #[test]
    fn an_unknown_orca_error_line_is_quoted_without_advice() {
        let log = "Some progress line\n[file orca_tools/Tool-Moist/moist_input.cpp, line 99]: Error (ORCA/MOIST): a new complaint\n[file orca_tools/qcmsg.cpp, line 394]:\n  .... aborting the run\n";
        let found = diagnose(Program::Orca, log).unwrap();
        assert_eq!(found.reason, "Error (ORCA/MOIST): a new complaint");
        assert_eq!(found.advice, None);
        // A source prefix without an error is not a cause.
        assert_eq!(
            diagnose(Program::Orca, "[file orca_tools/qcmsg.cpp, line 394]:\n"),
            None
        );
    }

    // From a real ORCA 7.0.0 log of `! g-xTB` with the xtb 6.8.0 it ran
    // (tests/fixtures/orca7/gxtb.out).
    #[test]
    fn an_option_orca_s_xtb_ignored_is_named_with_the_way_out() {
        let log = "                       * Single Point Calculation *\n-1- prog_main_parseArguments: Unknown option '--gxtb' provided\n          :  Hamiltonian                  GFN2-xTB          :\nFINAL SINGLE POINT ENERGY        -5.070370764476\n                             ****ORCA TERMINATED NORMALLY****\n";
        let found = orca_ignored_xtb_option(log).unwrap();
        assert_eq!(
            found.reason,
            "prog_main_parseArguments: Unknown option '--gxtb' provided"
        );
        assert!(found.advice.unwrap().contains("XTBEXE"));
        assert_eq!(
            orca_ignored_xtb_option("FINAL SINGLE POINT ENERGY -1.0\n"),
            None
        );
    }

    #[test]
    fn a_log_with_no_known_line_gives_no_cause() {
        assert_eq!(diagnose(Program::Gaussian, "partial output\n"), None);
        assert_eq!(
            diagnose(Program::Orca, "ORCA finished by error termination in SCF\n"),
            None
        );
        assert_eq!(diagnose(Program::Xtb, ""), None);
    }

    #[test]
    fn framing_is_removed_but_not_the_message() {
        assert_eq!(
            readable("   -1- tblite_calculator_singlepoint: SCF not converged in 250 cycles"),
            "tblite_calculator_singlepoint: SCF not converged in 250 cycles"
        );
        assert_eq!(
            readable("  --- The Coupled-Cluster iterations have NOT converged ---"),
            "The Coupled-Cluster iterations have NOT converged"
        );
        assert_eq!(
            readable(" -- Stationary point found."),
            "Stationary point found."
        );
    }
}
