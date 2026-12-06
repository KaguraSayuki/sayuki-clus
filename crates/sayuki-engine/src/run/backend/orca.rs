use super::diagnose::{find_known, line_before, FailureDiagnosis, FailureRemedy, KnownFailure};
use super::{generated_input_path, render_input_template, shell_word, FrameSpinState};
use crate::run::RunOptions;
use sayuki_core::text_file::read_user_text;
use sayuki_core::xyz::Frame;
use sayuki_core::{Result, SayukiError};
use std::path::{Path, PathBuf};

pub(super) const ENERGY_REGEX: &str = r"(?i)FINAL SINGLE POINT ENERGY\s+([-+0-9.EeDd]+)";

fn keywords_with_xyzfile(keywords: &str) -> String {
    let trimmed = keywords.trim();
    if trimmed
        .split_whitespace()
        .any(|item| item.eq_ignore_ascii_case("xyzfile"))
    {
        trimmed.to_string()
    } else if trimmed.is_empty() {
        "XYZFILE".to_string()
    } else {
        format!("{} XYZFILE", trimmed)
    }
}

pub(super) fn validate_options(options: &RunOptions) -> Result<()> {
    if matches!(options.orca_pal, Some(0)) {
        return Err(SayukiError::new("--orca-pal must be positive"));
    }
    generated_input_path(&options.orca_input, "--orca-input-name")?;
    Ok(())
}

fn build_input(options: &RunOptions, frame: &Frame, spin: FrameSpinState) -> Result<String> {
    validate_options(options)?;

    if let Some(template_path) = &options.orca_template {
        let template = read_user_text(template_path)
            .map_err(|err| {
                SayukiError::new(format!(
                    "failed to read ORCA template {}: {}",
                    template_path.display(),
                    err
                ))
            })?
            .text;
        return Ok(render_input_template(
            &template,
            Some(frame),
            spin,
            &[
                ("keywords", keywords_with_xyzfile(&options.orca_keywords)),
                ("blocks", options.orca_blocks.clone()),
                (
                    "pal",
                    options
                        .orca_pal
                        .map(|value| value.to_string())
                        .unwrap_or_default(),
                ),
            ],
        ));
    }

    let mut text = String::new();
    text.push_str("! ");
    text.push_str(&keywords_with_xyzfile(&options.orca_keywords));
    text.push('\n');
    if let Some(nprocs) = options.orca_pal {
        text.push_str(&format!("%pal nprocs {} end\n", nprocs));
    }
    let blocks = options.orca_blocks.trim();
    if !blocks.is_empty() {
        text.push_str(blocks);
        if !blocks.ends_with('\n') {
            text.push('\n');
        }
    }
    text.push_str(&format!(
        "* xyzfile {} {} input.xyz\n",
        spin.charge, spin.multiplicity
    ));
    Ok(text)
}

// ORCA stops a parallel run unless it was started by full pathname, so a bare name
// from PATH has to become one. The shell does this, because `[orca].setup` or a
// scheduler prelude may only put ORCA on PATH on the compute node. `|| echo` keeps
// the shell's plain "not found" error when the lookup fails. Custom commands and
// explicit paths, including `$ORCA_HOME/orca`, pass through unchanged.
//
// Resume compares rendered commands, so frames that finished under the older bare
// `orca input` form run again once after this change.
fn program_word(bin: &str) -> String {
    let bare_name = !bin.is_empty()
        && bin
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | '+'));
    if bare_name {
        format!("\"$(command -v {bin} || echo {bin})\"")
    } else {
        bin.to_string()
    }
}

pub(super) fn build_command(options: &RunOptions) -> Result<String> {
    let input = generated_input_path(&options.orca_input, "--orca-input-name")?;
    let bin = options.orca_bin.trim();
    if bin.is_empty() {
        return Err(SayukiError::new("--orca-bin cannot be empty"));
    }
    let mut command = program_word(bin);
    command.push(' ');
    command.push_str(&shell_word(&input.to_string_lossy()));
    Ok(command)
}

// Text from ORCA's own messages; see `diagnose` in the Gaussian adapter for the rule.
const KNOWN_FAILURES: &[KnownFailure] = &[
    KnownFailure {
        text: "-> impossible",
        advice: "The charge and multiplicity do not fit this structure's electron count. Correct them, then rerun.",
        remedy: FailureRemedy::ChangeSettings,
    },
    // Open MPI's message when %pal nprocs asks for more processes than the job has
    // slots; ORCA then stops in Startup, below Open MPI's dashed box.
    KnownFailure {
        text: "not enough slots available",
        advice: "MPI had fewer slots than %pal nprocs asks for. Set [resources].cores_per_job and let SayukiClus write %pal, or lower nprocs in the ORCA template, then rerun.",
        remedy: FailureRemedy::ChangeSettings,
    },
    // With %pal, ORCA starts its parallel modules through `mpirun` from PATH, and
    // /bin/sh reports it missing. The job's environment, not the login shell's,
    // decides this, so `check` can only warn about it when a prelude exists.
    KnownFailure {
        text: "mpirun: not found",
        advice: "ORCA runs in parallel through mpirun, and the job could not find it. Put Open MPI's bin and lib directories on PATH and LD_LIBRARY_PATH in [scheduler].prelude, then rerun.",
        remedy: FailureRemedy::ChangeSettings,
    },
    // Open MPI aborting inside an ORCA module. Seen with ORCA 6.1.1 under Open MPI
    // builds other than the one that site used for ORCA, while a small test
    // molecule ran with every build; a Fortran-enabled build fixed it there. The
    // advice stays general because the matching build is a fact of each site.
    KnownFailure {
        text: "MPI_Type_match_size",
        advice: "Open MPI stopped ORCA's parallel run. This happens with an Open MPI build that does not match ORCA's; one built with Fortran support has fixed it. Put a matching build first on PATH and LD_LIBRARY_PATH in [scheduler].prelude, and test with this structure: a small molecule can run with a mismatched build.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "SCF NOT CONVERGED",
        advice: "The SCF did not converge. Add SlowConv or KDIIS to the ! line in the ORCA template, then rerun.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: CORRELATION_NOT_CONVERGED,
        advice: "The coupled-cluster iterations did not converge. Raise MaxIter in a %mdci block of the ORCA template, then rerun.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: OPTIMIZATION_OUT_OF_CYCLES,
        advice: "The optimization ran out of cycles. Continue from its last geometry.",
        remedy: FailureRemedy::ContinueFromLastGeometry,
    },
    KnownFailure {
        text: "UNRECOGNIZED OR DUPLICATED KEYWORD",
        advice: "ORCA could not read the ! line. Check its keywords in the ORCA template.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "INPUT ERROR",
        advice: "ORCA could not read its input. Check the ORCA template.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "increase MaxCore",
        advice: "ORCA ran out of memory. Raise %maxcore in the ORCA template and memory_per_job together.",
        remedy: FailureRemedy::ChangeSettings,
    },
];

const TERMINATION_BOOKKEEPING: &[&str] = &["ORCA finished by error", "Calling Command", "[file "];

// ORCA's general abort for a wavefunction that did not converge,
//
//        This wavefunction IS NOT FULLY CONVERGED!
//        You can't use it for properties or numerical calculations !
//        Aborting the run ...
//
// It follows the line that names the calculation, so it is read only when the table
// above finds nothing; otherwise, as the last match, it would hide that line.
const UNCONVERGED_ABORT: &[KnownFailure] = &[KnownFailure {
    text: "IS NOT FULLY CONVERGED",
    advice: "ORCA stopped because a wavefunction did not converge. The lines above this message in run.log name the calculation; raise its iteration limit or change its convergence settings, then rerun.",
    remedy: FailureRemedy::ChangeSettings,
}];

pub(super) fn diagnose(log_text: &str) -> Option<FailureDiagnosis> {
    find_known(log_text, KNOWN_FAILURES)
        .or_else(|| find_known(log_text, UNCONVERGED_ABORT))
        .or_else(|| line_before(log_text, "ORCA finished by error", TERMINATION_BOOKKEEPING))
        .or_else(|| unconverged_optimization(log_text))
}

// ORCA 6.1.1 ends an optimization that ran out of cycles with a normal termination
// after the message the table above matches. For a log without that message, as
// from a version that words it differently, an optimization that terminated
// normally without converging has still stopped early, and its last geometry,
// which ORCA writes to the result XYZ each cycle, is the place to continue from.
fn unconverged_optimization(log_text: &str) -> Option<FailureDiagnosis> {
    let stopped_early = runs_optimization(log_text)
        && log_text.contains(NORMAL_TERMINATION)
        && !log_text.contains(OPTIMIZATION_CONVERGED);
    stopped_early.then(|| FailureDiagnosis {
        reason: "ORCA optimization ended without converging".to_string(),
        advice: Some("The optimization stopped before converging, usually at its cycle limit. Continue from its last geometry, or raise MaxIter in %geom."),
        remedy: FailureRemedy::ContinueFromLastGeometry,
    })
}

// Convergence evidence. A frame is finished only when ORCA says so itself. These
// lines, and the fixtures below, are taken from ORCA 6.1.1 logs:
//
//                             ****ORCA TERMINATED NORMALLY****
//
// and, for an optimization, also
//
//                    ***        THE OPTIMIZATION HAS CONVERGED     ***
//
// with the optimized structure in the result XYZ. ORCA runs on after some failures:
// an optimization out of cycles still terminates normally, without the converged
// line, and an SCF that does not converge can be carried into the next geometry
// step. Exit status zero is therefore not evidence, and neither is a result XYZ,
// which ORCA rewrites after every optimization cycle. Output with none of these
// lines holds the frame instead of passing it.
//
// An optimization out of cycles also prints, wrapped over two lines,
//
//        The optimization did not converge but reached the maximum number of
//        optimization cycles.
//
// so only the first line's words are matched. SCF results read
//
//               *           SCF CONVERGED AFTER  13 CYCLES          *
//               *        SCF NOT CONVERGED AFTER 124 CYCLES         *
//
// ORCA 6.1.1's SCF has no third, nearly converged result. "NOT FULLY CONVERGED"
// comes from coupled cluster instead (MDCI, also used for CEPA, CISD, and QCISD):
//
//               --- The Coupled-Cluster iterations have converged ---
//               --- The Coupled-Cluster iterations have NOT converged ---
//      The MDCI iterations HAVE NOT FULLY CONVERGED!
//      However the calculation shows signs of convergence (DE < 1.0e-06)
//  FINAL SINGLE POINT ENERGY      -113.876169309302   (Wavefunction not fully converged!)
//
// QCI and coupled-pair runs print two spaces before "converged", so only the words
// before it are matched. Unconverged, ORCA 6.1.1 then aborts with "This wavefunction
// IS NOT FULLY CONVERGED!" and no termination line, even after the nearly converged
// message, which says results "are printed nevertheless". A final energy so marked is
// never a result. None of these lines can pass a frame on its own.
const NORMAL_TERMINATION: &str = "ORCA TERMINATED NORMALLY";
const OPTIMIZATION_CONVERGED: &str = "THE OPTIMIZATION HAS CONVERGED";
const OPTIMIZATION_OUT_OF_CYCLES: &str = "did not converge but reached the maximum number of";
const OPTIMIZATION_BANNER: &str = "Geometry Optimization Run";
const SCF_CONVERGED: &str = "SCF CONVERGED AFTER";
const SCF_NOT_CONVERGED: &str = "SCF NOT CONVERGED";
const CORRELATION_CONVERGED: &str = "iterations have converged";
const CORRELATION_NOT_CONVERGED: &str = "iterations have NOT";
const FINAL_ENERGY: &str = "FINAL SINGLE POINT ENERGY";
const ENERGY_NOT_CONVERGED: &str = "not fully converged";

// Whether the job optimized the geometry, read from its log rather than from the
// options, because a template can write any ! line and a worker spec does not carry
// the keywords. ORCA echoes its input as `|  1> ! ExtOpt Opt TightOpt`, and prints
// `* Geometry Optimization Run *` when the optimizer starts. Opt, TightOpt, COpt,
// OptTS and OptH all start or end with "opt". ExtOpt is the exception: it selects an
// external program for energies and gradients and runs no optimization by itself.
fn runs_optimization(log_text: &str) -> bool {
    log_text.contains(OPTIMIZATION_BANNER)
        || log_text.lines().any(|line| {
            echoed_keywords(line).is_some_and(|keywords| {
                keywords.split_whitespace().any(|word| {
                    let word = word.to_ascii_lowercase();
                    word != "extopt" && (word.starts_with("opt") || word.ends_with("opt"))
                })
            })
        })
}

fn echoed_keywords(line: &str) -> Option<&str> {
    let (_, input) = line.trim_start().strip_prefix('|')?.split_once('>')?;
    input.trim_start().strip_prefix('!')
}

// The SCF of the last geometry decides. One that needed a second attempt earlier in
// an optimization does not matter once a later one converged, but a final energy
// from an unconverged SCF is not a result. No SCF line at all, as in a job whose
// energies come from an external program through ExtOpt, leaves the decision to the
// termination checks.
fn last_scf_failed(log_text: &str) -> bool {
    log_text
        .lines()
        .rev()
        .find_map(|line| {
            if line.contains(SCF_NOT_CONVERGED) {
                Some(true)
            } else if line.contains(SCF_CONVERGED) {
                Some(false)
            } else {
                None
            }
        })
        .unwrap_or(false)
}

// Coupled cluster is judged the same way, by its last result, since a job can run
// MDCI more than once. A job without MDCI prints neither line.
fn last_correlation_failed(log_text: &str) -> bool {
    log_text
        .lines()
        .rev()
        .find_map(|line| {
            if line.contains(CORRELATION_NOT_CONVERGED) {
                Some(true)
            } else if line.contains(CORRELATION_CONVERGED) {
                Some(false)
            } else {
                None
            }
        })
        .unwrap_or(false)
}

// ORCA marks the energy line itself when the wavefunction behind it did not
// converge, whichever method that was.
fn final_energy_marked_unconverged(log_text: &str) -> bool {
    log_text
        .lines()
        .rev()
        .find(|line| line.contains(FINAL_ENERGY))
        .is_some_and(|line| line.contains(ENERGY_NOT_CONVERGED))
}

pub(super) fn log_failure(log_text: &str, result_path: &Path) -> Option<String> {
    if log_text.contains("ORCA finished by error") {
        return Some(match diagnose(log_text) {
            Some(found) => format!("ORCA reported error termination: {}", found.reason),
            None => "ORCA reported error termination".to_string(),
        });
    }
    if last_scf_failed(log_text) {
        return Some("ORCA's last SCF did not converge".to_string());
    }
    if last_correlation_failed(log_text) {
        return Some("ORCA's coupled-cluster iterations did not converge".to_string());
    }
    if final_energy_marked_unconverged(log_text) {
        return Some("ORCA marked its final energy as not fully converged".to_string());
    }
    let optimization = runs_optimization(log_text);
    if optimization && log_text.contains(OPTIMIZATION_OUT_OF_CYCLES) {
        return Some("ORCA optimization did not converge".to_string());
    }
    if !log_text.contains(NORMAL_TERMINATION) {
        return Some(
            "ORCA printed no ORCA TERMINATED NORMALLY line, so the job is not known to have finished"
                .to_string(),
        );
    }
    if optimization {
        if !log_text.contains(OPTIMIZATION_CONVERGED) {
            return Some("ORCA optimization ended without converging".to_string());
        }
        if !result_path.exists() {
            return Some(format!(
                "ORCA optimization left no {}",
                result_path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| result_path.display().to_string())
            ));
        }
    }
    None
}

// Single points may finish without a result XYZ, and then the input geometry is the
// result. An optimization never may: `log_failure` holds it first.
pub(super) fn uses_input_geometry(log_text: &str) -> bool {
    !runs_optimization(log_text)
}

pub(super) fn input_files(
    options: &RunOptions,
    frame: &Frame,
    spin: FrameSpinState,
) -> Result<Vec<(PathBuf, String)>> {
    Ok(vec![(
        generated_input_path(&options.orca_input, "--orca-input-name")?,
        build_input(options, frame, spin)?,
    )])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    // Lines copied from ORCA 6.1.1 logs.
    const ECHO_OPT: &str = "|  1> ! ExtOpt Opt TightOpt\n";
    const ECHO_OPTTS: &str = "|  1> ! ExtOpt OptTS TightOpt\n";
    const ECHO_SP: &str =
        "|  1> ! PBE0 ma-def2-SVP def2/J RIJCOSX TightSCF DefGrid2 CPCM(Toluene) NoAutoStart\n";
    const BANNER: &str = "                       * Geometry Optimization Run *\n";
    const HURRAY: &str = "                    ***        THE OPTIMIZATION HAS CONVERGED     ***\n";
    const NORMAL: &str = "                             ****ORCA TERMINATED NORMALLY****\n";
    const SCF_OK: &str = "               *           SCF CONVERGED AFTER  13 CYCLES          *\n";
    const SCF_BAD: &str = "               *        SCF NOT CONVERGED AFTER 124 CYCLES         *\n";
    const SCF_ERROR: &str = "ORCA finished by error termination in LEANSCF\n";
    const MAX_CYCLES: &str = "       The optimization did not converge but reached the maximum number of\n       optimization cycles.\n";
    // DLPNO-CCSD(T) on formaldehyde, with %mdci MaxIter lowered to stop it early.
    const ECHO_CC: &str = "|  1> ! DLPNO-CCSD(T) cc-pVDZ cc-pVDZ/C TightSCF\n";
    const CC_OK: &str = "               --- The Coupled-Cluster iterations have converged ---\n";
    const CC_BAD: &str =
        "               --- The Coupled-Cluster iterations have NOT converged ---\n";
    const CC_NEARLY: &str = "     The MDCI iterations HAVE NOT FULLY CONVERGED! \n     However the calculation shows signs of convergence (DE < 1.0e-06)\n     Therefore 'results' are printed nevertheless. \n";
    const ENERGY_OK: &str = "FINAL SINGLE POINT ENERGY      -114.218123383788\n";
    const ENERGY_BAD: &str =
        "FINAL SINGLE POINT ENERGY      -113.876169309302   (Wavefunction not fully converged!)\n";
    const WAVEFUNCTION_ABORT: &str = "     This wavefunction IS NOT FULLY CONVERGED! \n     You can't use it for properties or numerical calculations !\n     Aborting the run ...\n     Please restart calculation (with larger maxiter/different convergence flags)\n";

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sayuki-orca-unit-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn optimization_needs_its_converged_banner_and_result() {
        let dir = scratch("opt");
        let result = dir.join("orca.xyz");
        let converged = format!("{ECHO_OPT}{BANNER}{HURRAY}{NORMAL}");
        assert!(log_failure(&converged, &result)
            .unwrap()
            .contains("left no orca.xyz"));
        fs::write(&result, "1\n\nH 0 0 0\n").unwrap();
        assert_eq!(log_failure(&converged, &result), None);

        // ORCA 6.1.1 out of cycles: the wrapped message, then a normal termination.
        let out_of_cycles = format!("{ECHO_OPTTS}{BANNER}{MAX_CYCLES}{NORMAL}");
        assert_eq!(
            log_failure(&out_of_cycles, &result).as_deref(),
            Some("ORCA optimization did not converge")
        );
        let found = diagnose(&out_of_cycles).unwrap();
        assert_eq!(
            found.reason,
            "The optimization did not converge but reached the maximum number of optimization cycles."
        );
        assert_eq!(found.remedy, FailureRemedy::ContinueFromLastGeometry);
        assert!(diagnose(&converged).is_none());

        // Without that message, a normal termination without convergence still holds.
        let unexplained = format!("{ECHO_OPTTS}{BANNER}{NORMAL}");
        assert_eq!(
            log_failure(&unexplained, &result).as_deref(),
            Some("ORCA optimization ended without converging")
        );
        assert_eq!(
            diagnose(&unexplained).unwrap().remedy,
            FailureRemedy::ContinueFromLastGeometry
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn single_point_needs_normal_termination_and_a_converged_last_scf() {
        let missing = Path::new("/nonexistent/orca.xyz");
        assert_eq!(
            log_failure(&format!("{ECHO_SP}{SCF_OK}{NORMAL}"), missing),
            None
        );
        assert!(uses_input_geometry(&format!("{ECHO_SP}{SCF_OK}{NORMAL}")));
        // Cut short by the walltime: no termination line at all.
        assert!(log_failure(ECHO_SP, missing)
            .unwrap()
            .contains("not known to have finished"));
        assert_eq!(
            log_failure(&format!("{ECHO_SP}{SCF_BAD}{NORMAL}"), missing).as_deref(),
            Some("ORCA's last SCF did not converge")
        );
        // A struggling SCF early in an optimization does not matter once a later one converged.
        assert_eq!(
            log_failure(&format!("{ECHO_SP}{SCF_BAD}{SCF_OK}{NORMAL}"), missing),
            None
        );
    }

    // Shaped like a real ORCA 6.1.1 startup failure under Open MPI: the cause sits
    // inside a dashed box, and the last line above the termination is the box's rule.
    #[test]
    fn mpi_startup_failure_names_the_missing_slots() {
        let rule = "-".repeat(74);
        let log = format!(
            "{rule}\nThere are not enough slots available in the system to satisfy the 8\nslots that were requested by the application:\n\n  /PATH/orca_startup_mpi\n\nEither request fewer slots for your application, or make more slots\navailable for use.\n{rule}\n\nORCA finished by error termination in Startup\nCalling Command: mpirun -np 8  /PATH/orca_startup_mpi orca.int.tmp orca\n[file orca_tools/qcmsg.cpp, line 394]:\n  .... aborting the run\n"
        );
        let found = diagnose(&log).unwrap();
        assert_eq!(
            found.reason,
            "There are not enough slots available in the system to satisfy the 8 slots that were requested by the application"
        );
        assert_eq!(found.remedy, FailureRemedy::ChangeSettings);
        assert!(log_failure(&log, Path::new("/nonexistent/orca.xyz"))
            .unwrap()
            .starts_with("ORCA reported error termination: There are not enough slots"));
    }

    // Lines from ORCA 6.1.1 logs under Slurm, with paths, host names and process
    // numbers replaced; lines between the quoted ones are left out.
    #[test]
    fn a_missing_mpirun_is_named_with_where_to_add_it() {
        let log = "Atom  23H    basis set group =>   3\nsh: 1: mpirun: not found\n\nORCA finished by error termination in Startup\nCalling Command: mpirun -np 4  /PATH/orca_startup_mpi orca-final-sp.int.tmp orca-final-sp\n";
        let found = diagnose(log).unwrap();
        assert_eq!(found.reason, "sh: 1: mpirun: not found");
        assert!(found.advice.unwrap().contains("[scheduler].prelude"));
    }

    #[test]
    fn an_open_mpi_abort_points_at_the_mpi_build() {
        let log = "Performing Cholesky decomposition & store         ...        [HOST:1234] *** An error occurred in MPI_Type_match_size\n[HOST:1234] *** MPI_ERRORS_ARE_FATAL (processes in this communicator will now abort,\nORCA finished by error termination in LEANSCF\nCalling Command: mpirun -np 4  /PATH/orca_leanscf_mpi orca-final-sp.gbw orca-final-sp\n  .... aborting the run\n";
        let found = diagnose(log).unwrap();
        assert!(found.reason.contains("MPI_Type_match_size"), "{found:?}");
        assert!(found.advice.unwrap().contains("Fortran"));
        assert_eq!(found.remedy, FailureRemedy::ChangeSettings);
    }

    // An error no table knows still never reports a dashed rule as its reason.
    #[test]
    fn an_unknown_startup_failure_skips_the_rule_above_it() {
        let rule = "-".repeat(74);
        let log = format!(
            "Some launcher complaint\n{rule}\n\nORCA finished by error termination in Startup\n"
        );
        assert_eq!(diagnose(&log).unwrap().reason, "Some launcher complaint");
    }

    // ORCA 6.1.1 aborts after unconverged coupled cluster, nearly converged or not.
    // Its SCF converged, so the reason must not be the SCF.
    #[test]
    fn unconverged_coupled_cluster_is_not_an_scf_failure() {
        let missing = Path::new("/nonexistent/orca.xyz");
        assert_eq!(
            log_failure(
                &format!("{ECHO_CC}{SCF_OK}{CC_OK}{ENERGY_OK}{NORMAL}"),
                missing
            ),
            None
        );
        for log in [
            format!("{ECHO_CC}{SCF_OK}{CC_BAD}{ENERGY_BAD}{WAVEFUNCTION_ABORT}"),
            format!("{ECHO_CC}{SCF_OK}{CC_BAD}{CC_NEARLY}{ENERGY_BAD}{WAVEFUNCTION_ABORT}"),
        ] {
            assert_eq!(
                log_failure(&log, missing).as_deref(),
                Some("ORCA's coupled-cluster iterations did not converge")
            );
            let found = diagnose(&log).unwrap();
            assert_eq!(
                found.reason,
                "The Coupled-Cluster iterations have NOT converged"
            );
            assert!(found.advice.unwrap().contains("%mdci"));
            assert_eq!(found.remedy, FailureRemedy::ChangeSettings);
        }
    }

    // Without a line naming the calculation, ORCA's own abort and energy mark still
    // hold the frame and give the reason.
    #[test]
    fn an_energy_marked_unconverged_holds_the_frame() {
        let log = format!("{ECHO_SP}{SCF_OK}{ENERGY_BAD}{WAVEFUNCTION_ABORT}");
        assert_eq!(
            log_failure(&log, Path::new("/nonexistent/orca.xyz")).as_deref(),
            Some("ORCA marked its final energy as not fully converged")
        );
        let found = diagnose(&log).unwrap();
        assert_eq!(found.reason, "This wavefunction IS NOT FULLY CONVERGED!");
        assert!(!found.advice.unwrap().contains("SCF"));
    }

    #[test]
    fn scf_failure_names_its_banner() {
        let log = format!("|  1> ! B97-3c TightSCF DefGrid3 Engrad Bohrs KDIIS NoTRAH MORead\n{SCF_BAD}{SCF_ERROR}");
        assert_eq!(
            log_failure(&log, Path::new("/nonexistent/orca.xyz")).as_deref(),
            Some("ORCA reported error termination: SCF NOT CONVERGED AFTER 124 CYCLES")
        );
    }

    #[test]
    fn optimization_is_read_from_the_echoed_keywords_or_the_optimizer_banner() {
        assert!(runs_optimization(ECHO_OPT));
        assert!(runs_optimization(ECHO_OPTTS));
        assert!(runs_optimization("|  1> ! r2SCAN-3c TightOpt Freq\n"));
        assert!(runs_optimization(BANNER));
        // ExtOpt alone picks an external method; it is a single point.
        assert!(!runs_optimization("|  1> ! ExtOpt\n"));
        assert!(!runs_optimization(ECHO_SP));
        assert!(!runs_optimization(
            "Opt keyword mentioned outside the input echo\n"
        ));
    }
}
