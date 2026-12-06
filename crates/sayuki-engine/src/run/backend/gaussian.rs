use super::diagnose::{find_known, line_before, FailureDiagnosis, FailureRemedy, KnownFailure};
use super::{generated_input_path, render_input_template, shell_word, FrameSpinState};
use crate::run::RunOptions;
use sayuki_core::text_file::read_user_text;
use sayuki_core::xyz::{parse_float, Atom, Frame};
use sayuki_core::{Result, SayukiError};
use std::path::PathBuf;

pub(super) const ENERGY_REGEX: &str = r"(?i)(?:SCF Done:\s+E\([^)]+\)\s*=|EUMP[23]\s*=|UMP4\([^)]*\)\s*=|\bMP5\s*=|E\(CORR\)\s*=|CCSD\(T\)\s*=|Total Energy,\s*E\(TD-HF/TD-DFT\)\s*=)\s*([-+0-9.EeDd]+)";

fn route(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(SayukiError::new("--gaussian-route cannot be empty"));
    }
    if trimmed.starts_with('#') {
        Ok(trimmed.to_string())
    } else {
        Ok(format!("#P {}", trimmed))
    }
}

fn push_link0_line(text: &mut String, name: &str, value: &str) -> Result<()> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(SayukiError::new(format!("{} cannot be empty", name)));
    }
    text.push('%');
    text.push_str(name);
    text.push('=');
    text.push_str(trimmed);
    text.push('\n');
    Ok(())
}

pub(super) fn validate_options(options: &RunOptions) -> Result<()> {
    if matches!(options.gaussian_nprocshared, Some(0)) {
        return Err(SayukiError::new("--gaussian-nprocshared must be positive"));
    }
    generated_input_path(&options.gaussian_input, "--gaussian-input-name")?;
    if options.gaussian_template.is_none() {
        route(&options.gaussian_route)?;
    }
    Ok(())
}

// Gaussian reads each input section up to a blank line, the last section too.
// A template saved without that final blank line ends the molecule section at
// the end of the file, and every frame stops with "End of file in ZSymb". Editors
// and scripts drop trailing blank lines easily, so a rendered template always
// gets one; a template that already ends with a blank line is left as it is.
fn end_with_blank_line(mut text: String) -> String {
    let body = text.trim_end_matches(['\n', '\r', ' ', '\t']).len();
    match text[body..].matches('\n').count() {
        0 => text.push_str("\n\n"),
        1 => text.push('\n'),
        _ => {}
    }
    text
}

fn build_input(options: &RunOptions, frame: &Frame, spin: FrameSpinState) -> Result<String> {
    validate_options(options)?;

    if let Some(template_path) = &options.gaussian_template {
        let template = read_user_text(template_path)
            .map_err(|err| {
                SayukiError::new(format!(
                    "failed to read Gaussian template {}: {}",
                    template_path.display(),
                    err
                ))
            })?
            .text;
        return Ok(end_with_blank_line(render_input_template(
            &template,
            Some(frame),
            spin,
            &[
                ("route", route(&options.gaussian_route)?),
                ("title", options.gaussian_title.clone()),
                ("mem", options.gaussian_mem.clone().unwrap_or_default()),
                (
                    "nprocshared",
                    options
                        .gaussian_nprocshared
                        .map(|value| value.to_string())
                        .unwrap_or_default(),
                ),
                (
                    "nproc",
                    options
                        .gaussian_nprocshared
                        .map(|value| value.to_string())
                        .unwrap_or_default(),
                ),
                ("chk", options.gaussian_chk.clone().unwrap_or_default()),
                ("link0", options.gaussian_link0.clone()),
                ("extra_sections", options.gaussian_extra_sections.clone()),
            ],
        )));
    }

    let mut text = String::new();
    if let Some(chk) = &options.gaussian_chk {
        push_link0_line(&mut text, "Chk", chk)?;
    }
    if let Some(mem) = &options.gaussian_mem {
        push_link0_line(&mut text, "Mem", mem)?;
    }
    if let Some(nproc) = options.gaussian_nprocshared {
        text.push_str(&format!("%NProcShared={}\n", nproc));
    }
    let link0 = options.gaussian_link0.trim();
    if !link0.is_empty() {
        text.push_str(link0);
        if !link0.ends_with('\n') {
            text.push('\n');
        }
    }

    text.push_str(&route(&options.gaussian_route)?);
    text.push_str("\n\n");
    let title = options.gaussian_title.trim();
    if title.is_empty() {
        text.push_str("SayukiClus frame\n\n");
    } else {
        text.push_str(title);
        text.push_str("\n\n");
    }
    text.push_str(&format!("{} {}\n", spin.charge, spin.multiplicity));
    for atom in &frame.atoms {
        text.push_str(&format!(
            "{:<3} {:>16.8} {:>16.8} {:>16.8}\n",
            atom.symbol, atom.x, atom.y, atom.z
        ));
    }
    text.push('\n');

    let sections = options.gaussian_extra_sections.trim();
    if !sections.is_empty() {
        text.push_str(sections);
        if !sections.ends_with('\n') {
            text.push('\n');
        }
        text.push('\n');
    }
    Ok(text)
}

pub(super) fn build_command(options: &RunOptions) -> Result<String> {
    let input = generated_input_path(&options.gaussian_input, "--gaussian-input-name")?;
    let mut command = options.gaussian_bin.trim().to_string();
    if command.is_empty() {
        return Err(SayukiError::new("--gaussian-bin cannot be empty"));
    }
    command.push_str(" < ");
    command.push_str(&shell_word(&input.to_string_lossy()));
    Ok(command)
}

pub(super) fn input_files(
    options: &RunOptions,
    frame: &Frame,
    spin: FrameSpinState,
) -> Result<Vec<(PathBuf, String)>> {
    Ok(vec![(
        generated_input_path(&options.gaussian_input, "--gaussian-input-name")?,
        build_input(options, frame, spin)?,
    )])
}

// Text from Gaussian's own messages. Each is the line it prints just before
// terminating, so these match real logs rather than a paraphrase.
const KNOWN_FAILURES: &[KnownFailure] = &[
    KnownFailure {
        text: "combination of multiplicity",
        advice: "The charge and multiplicity do not fit this structure's electron count. Correct them, then rerun.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "Convergence failure",
        advice: "The SCF did not converge. Add SCF=XQC to the route in the Gaussian template, then rerun.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "Number of steps exceeded",
        advice: "The optimization ran out of steps. Continue from its last geometry, or raise MaxCycle with Opt=(MaxCycle=N).",
        remedy: FailureRemedy::ContinueFromLastGeometry,
    },
    KnownFailure {
        text: "Error in internal coordinate system",
        advice: "Internal coordinates broke down, usually at a nearly linear angle. Add Opt=Cartesian to the route, then rerun.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "FormBX had a problem",
        advice: "Internal coordinates broke down, usually at a nearly linear angle. Add Opt=Cartesian to the route, then rerun.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "Erroneous write",
        advice: "Gaussian could not write its scratch file, usually because the disk is full. Free space or point GAUSS_SCRDIR at a larger disk.",
        remedy: FailureRemedy::ChangeSettings,
    },
    // Gaussian's Fortran runtime failing to open a file, before Gaussian prints
    // any termination line of its own. The line after it names the file; seen
    // with a GAUSS_SCRDIR that did not exist inside the job.
    KnownFailure {
        text: "FIO-F-/OPEN/",
        advice: "Gaussian could not open a file; run.log names it on the next line. Usually GAUSS_SCRDIR does not exist in the job: create it in [gaussian].setup, for example mkdir -p \"$GAUSS_SCRDIR\".",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "could not allocate memory",
        advice: "Gaussian could not get the memory in %Mem. Lower [gaussian].mem or raise memory_per_job.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "Out-of-memory error",
        advice: "Gaussian needs more memory than %Mem gives it. Raise [gaussian].mem and memory_per_job.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "Small interatomic distances",
        advice: "Two atoms are too close together. Check the starting structure.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "Problem with the distance matrix",
        advice: "Two atoms are too close together. Check the starting structure.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "Atomic number out of range",
        advice: "The basis set does not cover an element in this molecule. Choose another basis set.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "QPERR",
        advice: "Gaussian could not read the route line. Check its keywords in the Gaussian template.",
        remedy: FailureRemedy::ChangeSettings,
    },
    // Input reached its end inside the molecule section. Rendered templates now
    // always end with a blank line, so what is left is a template that has no
    // coordinate placeholder, or one whose sections are out of order.
    KnownFailure {
        text: "End of file in ZSymb",
        advice: "Gaussian reached the end of the input inside the molecule section. Check that the Gaussian template has {coordinates} after the charge and multiplicity line.",
        remedy: FailureRemedy::ChangeSettings,
    },
    KnownFailure {
        text: "Charge and multiplicity card seems defective",
        advice: "Gaussian could not read the charge and multiplicity line. Check the Gaussian template.",
        remedy: FailureRemedy::ChangeSettings,
    },
];

const TERMINATION_BOOKKEEPING: &[&str] = &[
    "Error termination",
    "Job cpu time",
    "Elapsed time",
    "File lengths",
];

pub(super) fn diagnose(log_text: &str) -> Option<FailureDiagnosis> {
    find_known(log_text, KNOWN_FAILURES)
        .or_else(|| line_before(log_text, "Error termination", TERMINATION_BOOKKEEPING))
}

// Convergence evidence. A frame is finished only when Gaussian prints
//
//    Normal termination of Gaussian 16 at Sun Jun  7 13:45:23 2026.
//
// after the start of its last job step, and an optimization also needs
//
//    -- Stationary point found.
//
// Without an Error termination line, a log can still be one that a walltime or the
// node cut short, and in an `Opt Freq` job the first step's Normal termination is
// followed by the second step, which is the one that has to finish. That step starts
// with `Link1:  Proceeding to internal job step number  2.` and no second
// `Entering Link 1` line. Output with none of these lines holds the frame instead of
// passing it. These lines, and the fixtures below, are taken from Gaussian 16 A.03,
// B.01 and C.01 logs.
const NORMAL_TERMINATION: &str = "Normal termination of Gaussian";
const STEP_STARTS: &[&str] = &["Entering Link 1", "Proceeding to internal job step"];
const STATIONARY_POINT: &str = "Stationary point found";

// Whether the job optimized the geometry, read from the route it echoes, because a
// template can write any route and a worker spec does not carry it. Gaussian echoes
// the route between dashed lines, starting with `#`, and wraps it at a fixed width
// even inside a word, so continuation lines are joined without a space. The
// `Berny optimization.` banner is no help: the Freq step of an `Opt Freq` job prints
// it too.
fn runs_optimization(log_text: &str) -> bool {
    echoed_routes(log_text).iter().any(|route| {
        route.split_whitespace().any(|word| {
            let word = word.trim_start_matches('#').to_ascii_lowercase();
            word == "opt" || word.starts_with("opt=") || word.starts_with("opt(")
        })
    })
}

fn echoed_routes(log_text: &str) -> Vec<String> {
    let mut routes = Vec::new();
    let mut lines = log_text.lines();
    while let Some(line) = lines.next() {
        if !line.trim_start().starts_with('#') {
            continue;
        }
        let mut route = line.trim().to_string();
        for next in lines.by_ref() {
            let trimmed = next.trim();
            if trimmed.is_empty() || trimmed.chars().all(|c| c == '-') {
                break;
            }
            route.push_str(next.strip_prefix(' ').unwrap_or(next).trim_end());
        }
        routes.push(route);
    }
    routes
}

pub(super) fn log_failure(log_text: &str) -> Option<String> {
    if log_text.contains("Error termination") {
        return Some(match diagnose(log_text) {
            Some(found) => format!("Gaussian reported Error termination: {}", found.reason),
            None => "Gaussian reported Error termination".to_string(),
        });
    }
    let Some(finished) = log_text.rfind(NORMAL_TERMINATION) else {
        return Some(
            "Gaussian printed no Normal termination line, so the job is not known to have finished"
                .to_string(),
        );
    };
    let last_step = STEP_STARTS
        .iter()
        .filter_map(|text| log_text.rfind(text))
        .max();
    if last_step.is_some_and(|start| start > finished) {
        return Some("Gaussian started another job step and did not finish it".to_string());
    }
    if runs_optimization(log_text) && !log_text.contains(STATIONARY_POINT) {
        return Some(
            "Gaussian printed no Stationary point found line, so the structure is not known to be converged"
                .to_string(),
        );
    }
    None
}

pub(super) fn frame_from_log(log_text: &str, input_frame: &Frame) -> Option<Frame> {
    let atoms = last_orientation(log_text, input_frame)?;
    let mut frame = input_frame.clone();
    frame.atoms = atoms;
    Some(frame)
}

fn last_orientation(log_text: &str, input_frame: &Frame) -> Option<Vec<Atom>> {
    let lines = log_text.lines().collect::<Vec<_>>();
    let mut last = None;
    for (index, line) in lines.iter().enumerate() {
        if line.contains("Standard orientation:") || line.contains("Input orientation:") {
            if let Some(atoms) = parse_orientation_block(&lines, index, input_frame) {
                last = Some(atoms);
            }
        }
    }
    last
}

fn parse_orientation_block(
    lines: &[&str],
    header_index: usize,
    input_frame: &Frame,
) -> Option<Vec<Atom>> {
    let mut rows = Vec::new();
    let mut dash_count = 0usize;
    let mut in_rows = false;
    for line in lines.iter().skip(header_index + 1) {
        if line.trim_start().starts_with("-----") {
            dash_count += 1;
            if dash_count == 2 {
                in_rows = true;
                continue;
            }
            if dash_count >= 3 {
                break;
            }
            continue;
        }
        if !in_rows {
            continue;
        }
        let parts = line.split_whitespace().collect::<Vec<_>>();
        if parts.len() < 6 {
            continue;
        }
        let atomic_number = parts[1].parse::<usize>().ok()?;
        let x = parse_float(parts[3]).ok()?;
        let y = parse_float(parts[4]).ok()?;
        let z = parse_float(parts[5]).ok()?;
        rows.push((atomic_number, x, y, z));
    }
    if rows.is_empty() {
        return None;
    }

    let use_input_symbols = rows.len() == input_frame.atoms.len();
    rows.into_iter()
        .enumerate()
        .map(|(index, (atomic_number, x, y, z))| {
            let symbol = if use_input_symbols {
                input_frame.atoms[index].symbol.clone()
            } else {
                atomic_number_symbol(atomic_number)
                    .unwrap_or("X")
                    .to_string()
            };
            Atom {
                symbol,
                x,
                y,
                z,
                extra: Vec::new(),
            }
        })
        .collect::<Vec<_>>()
        .into()
}

fn atomic_number_symbol(number: usize) -> Option<&'static str> {
    const SYMBOLS: [&str; 119] = [
        "", "H", "He", "Li", "Be", "B", "C", "N", "O", "F", "Ne", "Na", "Mg", "Al", "Si", "P", "S",
        "Cl", "Ar", "K", "Ca", "Sc", "Ti", "V", "Cr", "Mn", "Fe", "Co", "Ni", "Cu", "Zn", "Ga",
        "Ge", "As", "Se", "Br", "Kr", "Rb", "Sr", "Y", "Zr", "Nb", "Mo", "Tc", "Ru", "Rh", "Pd",
        "Ag", "Cd", "In", "Sn", "Sb", "Te", "I", "Xe", "Cs", "Ba", "La", "Ce", "Pr", "Nd", "Pm",
        "Sm", "Eu", "Gd", "Tb", "Dy", "Ho", "Er", "Tm", "Yb", "Lu", "Hf", "Ta", "W", "Re", "Os",
        "Ir", "Pt", "Au", "Hg", "Tl", "Pb", "Bi", "Po", "At", "Rn", "Fr", "Ra", "Ac", "Th", "Pa",
        "U", "Np", "Pu", "Am", "Cm", "Bk", "Cf", "Es", "Fm", "Md", "No", "Lr", "Rf", "Db", "Sg",
        "Bh", "Hs", "Mt", "Ds", "Rg", "Cn", "Nh", "Fl", "Mc", "Lv", "Ts", "Og",
    ];
    SYMBOLS
        .get(number)
        .copied()
        .filter(|symbol| !symbol.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Lines copied from Gaussian 16 logs, with paths replaced.
    const DASHES: &str =
        " ----------------------------------------------------------------------\n";
    const STEP_ONE: &str = " Entering Link 1 = /PATH PID=   3248430.\n";
    const STEP_TWO: &str = " Link1:  Proceeding to internal job step number  2.\n";
    const BERNY: &str = " Berny optimization.\n";
    const STATIONARY: &str = "    -- Stationary point found.\n";
    const NORMAL: &str = " Normal termination of Gaussian 16 at Sun Jun  7 13:45:23 2026.\n";

    fn route(text: &str) -> String {
        format!("{DASHES} {text}\n{DASHES}")
    }

    #[test]
    fn end_of_input_in_the_molecule_section_points_at_the_template() {
        // Lines from a Gaussian 16 C.02 log, with the path replaced.
        let log = " H                    -0.83478  -2.47602   0.15414 \n End of file in ZSymb.\n Error termination via Lnk1e in /PATH/l101.exe at Sun Dec  6 17:55:15 2026.\n";
        let found = diagnose(log).unwrap();
        assert!(found.advice.unwrap().contains("{coordinates}"), "{found:?}");
    }

    #[test]
    fn a_missing_scratch_directory_is_explained() {
        // Lines from a Gaussian 16 C.02 run under /bin/sh, with paths replaced.
        let log = "sh: 93: ulimit: Illegal option -u\nFIO/stdio: No such file or directory\nFIO-F-/OPEN/unit=11/error code returned by host stdio - 2.\n File name = /PATH/Gau-1234.inp\n In source file ml0.f, at line number 197\nAborted (core dumped)\n";
        let found = diagnose(log).unwrap();
        assert!(found.advice.unwrap().contains("GAUSS_SCRDIR"), "{found:?}");
    }

    #[test]
    fn a_rendered_template_always_ends_with_a_blank_line() {
        let atoms = "0 1\nH 0 0 0";
        assert_eq!(
            end_with_blank_line(atoms.to_string()),
            format!("{atoms}\n\n")
        );
        assert_eq!(
            end_with_blank_line(format!("{atoms}\n")),
            format!("{atoms}\n\n")
        );
        assert_eq!(
            end_with_blank_line(format!("{atoms}\r\n")),
            format!("{atoms}\r\n\n")
        );
        assert_eq!(
            end_with_blank_line(format!("{atoms}\n\n")),
            format!("{atoms}\n\n")
        );
        assert_eq!(
            end_with_blank_line(format!("{atoms}\n\n\n")),
            format!("{atoms}\n\n\n")
        );
    }

    #[test]
    fn opt_freq_needs_a_stationary_point_and_a_finished_last_step() {
        let opt = route("# opt=(calcfc,ts,noeigen) freq b3lyp/genecp scrf=(smd,solvent=dichloro");
        let freq = route("#N Geom=AllCheck Guess=TCheck SCRF=Check GenChk RB3LYP/GenECP Freq");
        let step_one = format!("{STEP_ONE}{opt}{BERNY}{STATIONARY}{NORMAL}");
        let converged = format!("{step_one}{STEP_TWO}{freq}{BERNY}{STATIONARY}{NORMAL}");
        assert_eq!(log_failure(&converged), None);

        // Cut short during the frequency step: the first Normal termination is not enough.
        let cut_short = format!("{step_one}{STEP_TWO}{freq}{BERNY}");
        assert!(log_failure(&cut_short)
            .unwrap()
            .contains("did not finish it"));
    }

    #[test]
    fn optimization_needs_a_stationary_point() {
        let route = route("#p rmp2/3-21g test opt=calchffc optcyc=2");
        assert_eq!(
            log_failure(&format!("{STEP_ONE}{route}{BERNY}{STATIONARY}{NORMAL}")),
            None
        );
        assert!(log_failure(&format!("{STEP_ONE}{route}{BERNY}{NORMAL}"))
            .unwrap()
            .contains("not known to be converged"));
        // A walltime kill: optimizer steps and then nothing.
        assert!(log_failure(&format!("{STEP_ONE}{route}{BERNY}{BERNY}"))
            .unwrap()
            .contains("not known to have finished"));
    }

    #[test]
    fn frequency_job_needs_no_stationary_point_line() {
        let freq = route("#N Geom=AllCheck Guess=TCheck SCRF=Check GenChk RB3LYP/GenECP Freq");
        assert_eq!(
            log_failure(&format!("{STEP_ONE}{freq}{BERNY}{NORMAL}")),
            None
        );
    }

    #[test]
    fn step_limit_and_scf_failure_name_their_cause() {
        let route = route("#p oniom=(hf/lanl2dz:am1:amber) opt geom=connect test optcyc=3");
        let out_of_steps = format!(
            "{STEP_ONE}{route}{BERNY}    -- Number of steps exceeded,  NStep=   3\n Error termination request processed by link 9999.\n Error termination via Lnk1e in /PATH at Sun Jun  7 14:39:51 2026.\n"
        );
        assert_eq!(
            log_failure(&out_of_steps).as_deref(),
            Some("Gaussian reported Error termination: Number of steps exceeded, NStep= 3")
        );
        assert_eq!(
            diagnose(&out_of_steps).unwrap().remedy,
            FailureRemedy::ContinueFromLastGeometry
        );
        let scf = " Convergence failure -- run terminated.\n Error termination via Lnk1e in /PATH at Fri May  1 03:54:59 2026.\n";
        assert_eq!(
            log_failure(scf).as_deref(),
            Some("Gaussian reported Error termination: Convergence failure -- run terminated.")
        );
    }

    #[test]
    fn optimization_is_read_from_a_wrapped_route_echo() {
        assert!(runs_optimization(&route(
            "#p Opt=(Restart,NoMicro,Tight,MaxCycles=200,NoDownHill,MaxStep=10,NoTr"
        )));
        assert!(runs_optimization(&route(
            "#p oniom=(hf/lanl2dz:am1:amber) opt geom=connect test optcyc=3"
        )));
        // Gaussian wraps the echo at a fixed width, even inside a word.
        assert!(runs_optimization(&format!(
            "{DASHES} #p b3lyp/def2svp em=gd3bj scrf=(smd,solvent=water) op\n t\n{DASHES}"
        )));
        assert!(!runs_optimization(&route(
            "#N Geom=AllCheck Guess=TCheck SCRF=Check GenChk RB3LYP/GenECP Freq"
        )));
        assert!(!runs_optimization(&route(
            "# b3lyp/def2TZVP scrf=(smd,solvent=dichloroethane) empiricaldispersion"
        )));
        assert!(!runs_optimization(BERNY));
    }
}
