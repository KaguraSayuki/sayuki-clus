use super::{gaussian, orca, xtb};
use crate::run::RunBackend;

// Turns a failed frame's log into the line that says why, and what to do about it.
// External programs print the cause and then keep going: Gaussian's own crash
// handler can bury the real message under register dumps, so the end of a log is
// often the least useful part of it. This module only reads text. Whether a frame
// failed stays decided by exit status and each backend's `log_failure`, because a
// line that matches here can also appear in a successful run's log.
//
// Tables are ordered by program and searched from the end of the log, so the line
// closest to the termination wins when an earlier step recovered from a problem.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FailureRemedy {
    // Nothing is known to be wrong with the input, so a plain rerun may work.
    Unknown,
    // The same input will fail the same way.
    ChangeSettings,
    // The job made progress, so its last geometry is a better start than the first.
    ContinueFromLastGeometry,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FailureDiagnosis {
    pub reason: String,
    pub advice: Option<&'static str>,
    pub remedy: FailureRemedy,
}

pub(super) struct KnownFailure {
    pub(super) text: &'static str,
    pub(super) advice: &'static str,
    pub(super) remedy: FailureRemedy,
}

const COMMON_FAILURES: &[KnownFailure] = &[
    KnownFailure {
        text: "command not found",
        advice: "The program did not start here. Check the load commands in [scheduler].prelude.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "cannot open shared object file",
        advice: "A library the program needs is missing. Check the load commands in [scheduler].prelude.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "DUE TO TIME LIMIT",
        advice: "The job reached its time limit. Raise the walltime in [resources].",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "No space left on device",
        advice: "The disk is full. Free space or move the scratch directory to a larger disk.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "oom-kill",
        advice: "The job used more memory than it requested. Raise memory_per_job or lower the program's own memory setting.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "Out Of Memory",
        advice: "The job used more memory than it requested. Raise memory_per_job or lower the program's own memory setting.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "Permission denied",
        advice: "A file or program could not be opened. Check its permissions and the path.",
        remedy: FailureRemedy::ChangeSettings,
    },
];

// Program output pads numbers into columns, which reads badly in a sentence. ORCA
// prefixes its messages with the source file that raised them, xTB and ORCA frame
// them in asterisks (`*** FAILED TO CONVERGE ... ***`), and Gaussian starts some with
// `-- `. Only that framing is removed, never text inside the message.
fn readable(line: &str) -> String {
    let message = match line.trim().strip_prefix("[file ") {
        Some(rest) => rest.split_once("]: ").map_or(line, |(_, message)| message),
        None => line,
    };
    let message = message.trim().trim_matches('*').trim();
    // ORCA frames some results in dashes,
    // `--- The Coupled-Cluster iterations have NOT converged ---`.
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

// xTB numbers its error stack, `-2- Single point calculation terminated` above
// `-1- tblite_calculator_singlepoint: SCF not converged in 250 cycles`; the number
// says nothing to a user. Gaussian's `-- Stationary point found.` has no number and
// is handled above.
fn without_stack_number(message: &str) -> &str {
    message
        .strip_prefix('-')
        .and_then(|rest| rest.split_once("- "))
        .filter(|(number, _)| !number.is_empty() && number.chars().all(|ch| ch.is_ascii_digit()))
        .map_or(message, |(_, rest)| rest)
}

// Programs wrap long messages at a fixed width. ORCA 6.1.1 prints
//
//        The optimization did not converge but reached the maximum number of
//        optimization cycles.
//
// so the line a table entry matches can stop mid-sentence. Open MPI wraps the same
// way without indenting:
//
//    There are not enough slots available in the system to satisfy the 8
//    slots that were requested by the application:
//
// A line that ends on a letter or digit, followed by a line that starts in lower
// case, is read as one sentence with it. A line that ends in punctuation stands
// alone, and so does one followed by a capitalized line, such as Gaussian's
// `-- Number of steps exceeded,  NStep=   3` above `Error termination request`.
fn unwrapped(lines: &[&str], index: usize) -> String {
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
    text
}

pub(super) fn find_known(log_text: &str, table: &[KnownFailure]) -> Option<FailureDiagnosis> {
    let lines = log_text.lines().collect::<Vec<_>>();
    lines.iter().enumerate().rev().find_map(|(index, line)| {
        table
            .iter()
            .find(|known| line.contains(known.text))
            .map(|known| FailureDiagnosis {
                reason: readable(&unwrapped(&lines, index)),
                advice: Some(known.advice),
                remedy: known.remedy,
            })
    })
}

// For an error no table knows: the program's last words before `marker`, skipping
// the bookkeeping lines it prints around a termination and rules made only of
// punctuation, such as the dashed box Open MPI draws around its messages, which
// once stood in as the reason for an ORCA startup failure. Returns the marker line
// itself when nothing precedes it, since that still names the failing module.
pub(super) fn line_before(
    log_text: &str,
    marker: &str,
    bookkeeping: &[&str],
) -> Option<FailureDiagnosis> {
    let lines = log_text.lines().collect::<Vec<_>>();
    let end = lines.iter().rposition(|line| line.contains(marker))?;
    let reason = lines[..end]
        .iter()
        .rev()
        .map(|line| line.trim())
        .find(|line| {
            line.chars().any(|ch| ch.is_alphanumeric())
                && !bookkeeping.iter().any(|skip| line.contains(skip))
        })
        .unwrap_or(lines[end]);
    Some(FailureDiagnosis {
        reason: readable(reason),
        advice: None,
        remedy: FailureRemedy::Unknown,
    })
}

pub fn diagnose_log(backend: &RunBackend, log_text: &str) -> Option<FailureDiagnosis> {
    let specific = match backend {
        RunBackend::Gaussian => gaussian::diagnose(log_text),
        RunBackend::Orca => orca::diagnose(log_text),
        RunBackend::Xtb => xtb::diagnose(log_text),
        _ => None,
    };
    specific.or_else(|| find_known(log_text, COMMON_FAILURES))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Copied from a real g16 run: the cause, then a crash dump that fills the tail.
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
        let found = diagnose_log(&RunBackend::Gaussian, GAUSSIAN_IMPOSSIBLE_SPIN).unwrap();
        assert_eq!(
            found.reason,
            "The combination of multiplicity 1 and 1 electrons is impossible."
        );
        assert_eq!(found.remedy, FailureRemedy::ChangeSettings);
        assert!(found.advice.unwrap().contains("charge and multiplicity"));
    }

    // Also real: ORCA exits here with status 55 and prints no termination banner.
    #[test]
    fn orca_impossible_spin_loses_its_source_file_prefix() {
        let log = "Atom   1H    basis set group =>   1\n[file orca_main/main_util_tools.cpp, line 749]: Error : multiplicity (1) is odd and number of electrons (1) is odd -> impossible\n\n";
        let found = diagnose_log(&RunBackend::Orca, log).unwrap();
        assert_eq!(
            found.reason,
            "Error : multiplicity (1) is odd and number of electrons (1) is odd -> impossible"
        );
        assert_eq!(found.remedy, FailureRemedy::ChangeSettings);
    }

    #[test]
    fn an_unknown_gaussian_error_falls_back_to_its_last_message() {
        let log = " Some new complaint from link 502.\n Job cpu time: 1\n Error termination via Lnk1e in l502.exe\n";
        let found = diagnose_log(&RunBackend::Gaussian, log).unwrap();
        assert_eq!(found.reason, "Some new complaint from link 502.");
        assert_eq!(found.remedy, FailureRemedy::Unknown);
        assert_eq!(found.advice, None);
    }

    #[test]
    fn an_optimization_out_of_steps_can_continue() {
        let log = " Optimization stopped.\n    -- Number of steps exceeded,  NStep= 100\n Error termination request processed by link 9999.\n Error termination via Lnk1e in l9999.exe\n";
        let found = diagnose_log(&RunBackend::Gaussian, log).unwrap();
        assert!(found.reason.contains("Number of steps exceeded"));
        assert_eq!(found.remedy, FailureRemedy::ContinueFromLastGeometry);
    }

    #[test]
    fn every_backend_recognises_a_program_that_never_started() {
        let found = diagnose_log(&RunBackend::Xtb, "sh: 1: xtb: command not found\n").unwrap();
        assert_eq!(found.reason, "sh: 1: xtb: command not found");
        assert_eq!(found.remedy, FailureRemedy::ChangeSettings);
    }

    #[test]
    fn a_log_with_no_recognisable_line_gives_no_reason() {
        assert_eq!(
            diagnose_log(&RunBackend::Gaussian, "partial output\n"),
            None
        );
        assert_eq!(diagnose_log(&RunBackend::Xtb, ""), None);
    }
}
