//! What an ORCA method asks for that `check` must catch before a step runs:
//! keywords that contradict the lines SayukiClus writes itself, and combinations
//! that ORCA 7.0 stops on or computes wrongly. `check` and `go` refuse a step on a
//! problem here, before anything is queued, and warn on a note.
//!
//! The rules come from the ORCA 7.0 manual (the parallel, solvation, GPU,
//! semiempirical, and density functional pages). Real ORCA 7.0.0 logs
//! (tests/fixtures/orca7) have since shown the MOIST and SMD stop and the g-xTB
//! fallback to GFN2-xTB; the GPU rules are the manual's alone. Each check reads
//! only what reaches ORCA: the words of the simple-input (`!`) lines, with `#`
//! comments cut, the lines that open blocks, and for settings such as `UseGPU`
//! the assignments in the active %method block. They are word lists, not ORCA's parser: a check
//! names a word it found, so a false alarm is one a person can see and answer,
//! and a word it does not know passes, as it did before.

/// ORCA comments end at the next # or at the end of this line. Keep each
/// comment as one token so an imported ! line can retain it. Quoted strings
/// may contain whitespace and literal # characters. Only block assignments
/// treat equals and semicolon as separators; simple keywords retain both.
fn line_tokens(mut line: &str, block: bool) -> impl Iterator<Item = &str> {
    let separator = move |ch: char| ch.is_whitespace() || (block && matches!(ch, '=' | ';'));
    std::iter::from_fn(move || {
        line = line.trim_start_matches(separator);
        if line.is_empty() {
            return None;
        }
        let end = if let Some(comment) = line.strip_prefix('#') {
            comment.find('#').map_or(line.len(), |i| i + 2)
        } else {
            let mut quoted = false;
            line.find(|ch| {
                if ch == '"' {
                    quoted = !quoted;
                }
                !quoted && (ch == '#' || separator(ch))
            })
            .unwrap_or(line.len())
        };
        let (token, rest) = line.split_at(end);
        line = rest;
        Some(token)
    })
}

pub(super) fn simple_words(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|line| line.trim_start().strip_prefix('!'))
        .flat_map(|line| line_tokens(line, false))
        .filter(|word| !word.starts_with('#'))
        .collect()
}

/// Imports a simple-input line, dropping only active PAL keywords. The rest
/// stays in order, including the code after a closed inline comment.
pub(super) fn import_keywords(line: &str) -> Option<std::borrow::Cow<'_, str>> {
    let tokens = line_tokens(line.trim_start().strip_prefix('!')?, false).collect::<Vec<_>>();
    if !tokens.iter().any(|word| is_pal(word)) {
        return Some(line.trim_end().into());
    }
    let kept: Vec<_> = tokens.into_iter().filter(|word| !is_pal(word)).collect();
    kept.iter()
        .any(|word| !word.starts_with('#'))
        .then(|| format!("! {}", kept.join(" ")).into())
}

// ---- Process count ----

/// `PALn`, or ORCA 7's `PALn(ixj)`, `i` groups of `j` processes (the manual's
/// "Parallel" page; 7.0 generalized both). The step's cores are what SayukiClus
/// asks the scheduler for (Slurm `--ntasks`, because ORCA starts its ranks
/// through `mpirun`) and write as `%pal nprocs {nproc} end` when a template has
/// no `%pal` block of its own (`fill`).
pub fn is_pal(word: &str) -> bool {
    let lower = word.to_ascii_lowercase();
    let Some(rest) = lower.strip_prefix("pal") else {
        return false;
    };
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    match rest.split_once('(') {
        None => digits(rest),
        Some((count, groups)) => {
            digits(count)
                && groups
                    .strip_suffix(')')
                    .and_then(|groups| groups.split_once('x'))
                    .is_some_and(|(groups, size)| digits(groups) && digits(size))
        }
    }
}

/// A `PALn` word on a `!` line. It is a second process count beside the
/// `%pal nprocs` that follows the step's cores, so ORCA would start a number of
/// ranks the scheduler did not give, or the step's cores would do nothing. An
/// uploaded `.inp` used `from-input` loses the word instead, as it loses its
/// `%pal` block (`orca_template_from_input`); this refuses only a method written
/// for SayukiClus: keywords, a site method, or a template file.
pub fn pal_keyword(text: &str) -> Option<String> {
    let word = simple_words(text).into_iter().find(|word| is_pal(word))?;
    Some(format!(
        "writes {word}, a process count of its own beside the %pal nprocs SayukiClus writes from the step's cores; leave it out and set cores on the step or in [resources], or, for ORCA 7's process groups, write a %pal block with nprocs {{nproc}} and nprocs_group N in a template"
    ))
}

// ---- MOIST solvation ----

/// A keyword's name without its argument, lowercased: `CPCM(water)` is `cpcm`.
fn base(word: &str) -> String {
    word.split('(')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}

/// Simple-input words that switch ORCA 7.0 to MOIST, its new solvation library,
/// from the manual's MOIST "Getting Started": the cavities (`SVDW-DROP` ...), the
/// continuum models (`IEFPCM` ...), the pressure models (`PV`, `GOSTSHYP`), and
/// the switches themselves. `SOLVENT(name)` counts only with its argument, and a
/// `%moist` block counts as well (`moist_word`). With MOIST on, ORCA hands
/// `CPCM(solvent)`, `CPCMC(solvent)`, and `COSMO(solvent)` to MOIST too.
const MOIST_WORDS: &[&str] = &[
    "svdw-drop",
    "isodensity",
    "cfc-drop",
    "iswig",
    "svdw-mt",
    "cfc-mt",
    "iefpcm",
    "ssvpe",
    "lpb",
    "slic",
    "nonlocal",
    "dpcm",
    "dpcm-original",
    "pv",
    "gostshyp",
    "moist",
    "fastmoist",
    "veryfastmoist",
    "gsolv",
];

/// The MOIST words that put the molecule in a solvent: the continuum models and
/// `GSOLV`. A cavity or a pressure model alone does not; the manual runs the
/// pressure models in the gas phase too.
const MOIST_SOLVENT_WORDS: &[&str] = &[
    "iefpcm",
    "ssvpe",
    "lpb",
    "slic",
    "nonlocal",
    "dpcm",
    "dpcm-original",
    "gsolv",
];

fn moist_block(text: &str) -> bool {
    text.lines()
        .any(|line| line.trim_start().to_ascii_lowercase().starts_with("%moist"))
}

fn solvent_word(word: &str) -> bool {
    base(word) == "solvent" && word.contains('(')
}

/// The first thing in an ORCA input that turns MOIST on, as written: a word of
/// `MOIST_WORDS`, `SOLVENT(name)`, or `%moist` for the block.
pub fn moist_word(text: &str) -> Option<String> {
    if let Some(word) = simple_words(text)
        .into_iter()
        .find(|word| MOIST_WORDS.contains(&base(word).as_str()) || solvent_word(word))
    {
        return Some(word.to_string());
    }
    moist_block(text).then(|| "%moist".to_string())
}

/// Whether an ORCA input puts the molecule in a solvent through MOIST: a MOIST
/// continuum model, `GSOLV`, `SOLVENT(name)`, or a `%moist` block. `check`'s
/// solvent comparison reads these as a template's own solvent, beside the native
/// `CPCM`, `SMD`, and `COSMO` it already knew.
pub fn moist_solvent(text: &str) -> bool {
    moist_block(text)
        || simple_words(text)
            .into_iter()
            .any(|word| MOIST_SOLVENT_WORDS.contains(&base(word).as_str()) || solvent_word(word))
}

/// MOIST combined with the native solvation that ORCA 7.0 stops on: "ORCA will
/// stop with an error if it is combined with SMD, DRACO or a %cpcm block".
/// Read on the rendered input, because SayukiClus itself writes [molecule]
/// solvent into a keyword method as SMD in a `%cpcm` block (`keywords_template`).
/// `{solvent}` writes `CPCM(name)`, which MOIST takes over, so it is no conflict
/// here (`moist_double` warns when it comes beside a MOIST continuum model).
pub fn moist_conflict(input: &str) -> Option<String> {
    let moist = moist_word(input)?;
    let native = if input
        .lines()
        .any(|line| line.trim_start().to_ascii_lowercase().starts_with("%cpcm"))
    {
        "a %cpcm block".to_string()
    } else {
        simple_words(input)
            .into_iter()
            .find(|word| matches!(base(word).as_str(), "smd" | "draco"))?
            .to_string()
    };
    Some(format!(
        "combines ORCA 7's MOIST solvation ({moist}) with {native}, which ORCA 7 stops on. A method given as keywords gets [molecule] solvent as SMD in a %cpcm block; write a MOIST method as an .inp template instead, with the solvent in its MOIST keyword, such as IEFPCM(water), and no SMD, DRACO, or %cpcm block"
    ))
}

/// `{solvent}` beside a MOIST continuum model: `{solvent}` writes
/// `CPCM(name)`, which MOIST takes over as one more model, and MOIST adds one
/// solvation term for each model on the cavity. With a MOIST cavity alone,
/// `CPCM(name)` is the manual's own first example and passes.
pub fn moist_double(text: &str, solvent: &str) -> Option<String> {
    if !text.contains("{solvent}") || !moist_solvent(text) {
        return None;
    }
    let moist = moist_word(text)?;
    Some(format!(
        "the template's {{solvent}} adds CPCM({solvent}) beside its MOIST solvation ({moist}), and MOIST adds a solvation term for each model; keep one of them"
    ))
}

// ---- GPU ----

/// The last assignment to a named variable in %method. ORCA also accepts
/// one-line blocks and optional equals and semicolons between assignments.
fn method_setting<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let mut in_method = false;
    let mut value = None;
    let mut words = text
        .lines()
        .flat_map(|line| line_tokens(line, true))
        .filter(|word| !word.starts_with('#'))
        .peekable();
    while let Some(word) = words.next() {
        if word.starts_with('%') {
            in_method = word.eq_ignore_ascii_case("%method");
        } else if word.eq_ignore_ascii_case("end") {
            in_method = false;
        } else if in_method && word.eq_ignore_ascii_case(name) {
            value = words.peek().copied();
        }
    }
    value
}

fn setting_true(text: &str, name: &str) -> bool {
    method_setting(text, name).is_some_and(|value| value.eq_ignore_ascii_case("true"))
}

/// Range-separated hybrids and double hybrids of ORCA 7.0's functional tables:
/// the ωB97 family (`WB97`, `WB97X-3C`, `WB97M-V`, ...), `WR2SCAN`, `CAM-B3LYP`,
/// `LC-BLYP`, `LRC-PBE`, and the double hybrids `WB2PLYP`, `WB2GP-PLYP`,
/// `WB88PP86`, `WPBEPP86`, `WPR2SCAN50`, `RSX-QIDH`, and `RSX-0DH`, matched by
/// prefix after an `SCS-`, `SOS-`, or `DLPNO-` in front. `COACH` is one too.
const RANGE_SEPARATED: &[&str] = &[
    "wb97", "wb2", "wb88", "wpbe", "wpr2scan", "wr2scan", "cam-", "lc-", "lrc-", "rsx",
];

/// Parts of LibXC names that mean range separation: the ωB97 family, CAM-,
/// LC- and LRC-, and the screened HSE and HJS functionals.
const LIBXC_RANGE_SEPARATED: &[&str] = &[
    "wb97", "wb88", "wpbe", "cam", "lc_", "lc-", "lcy_", "lcy-", "lrc", "hse", "hjs",
];

/// The range-separated functional an ORCA input asks for, as written, or
/// `RangeSepEXX`, the `%method` switch that makes any hybrid one.
fn range_separated(text: &str) -> Option<String> {
    let is_libxc_range_separated = |name: &str| {
        let lower = name.to_ascii_lowercase();
        LIBXC_RANGE_SEPARATED
            .iter()
            .any(|part| lower.contains(part))
    };
    let found = simple_words(text).into_iter().find(|word| {
        let lower = word.to_ascii_lowercase();
        if let Some(inner) = lower.strip_prefix("libxc(") {
            return is_libxc_range_separated(inner);
        }
        let mut name = lower.as_str();
        for prefix in ["dlpno-", "scs/sos-", "scs-", "sos-"] {
            name = name.strip_prefix(prefix).unwrap_or(name);
        }
        name == "coach"
            || RANGE_SEPARATED
                .iter()
                .any(|prefix| name.starts_with(prefix))
    });
    if let Some(word) = found {
        return Some(word.to_string());
    }
    for setting in ["Functional", "Exchange"] {
        if let Some(word) =
            method_setting(text, setting).filter(|name| is_libxc_range_separated(name))
        {
            return Some(word.to_string());
        }
    }
    setting_true(text, "rangesepexx").then(|| "RangeSepEXX true".to_string())
}

/// `UseGPU true` with a range-separated hybrid. ORCA 7.0.0's GPU page: such
/// functionals "can be configured with UseGPU true, however the energies are not
/// correct. Please use the CPU-only version". The run would end normally with a
/// wrong energy, which no check after it could see, so it is refused here.
/// Revisit when an ORCA release says the GPU computes them.
pub fn gpu_problem(text: &str) -> Option<String> {
    if !setting_true(text, "usegpu") {
        return None;
    }
    let functional = range_separated(text)?;
    Some(format!(
        "runs {functional}, a range-separated hybrid, with UseGPU true; ORCA 7.0.0's manual says such energies are not correct on the GPU, so remove UseGPU and run this method on the CPU"
    ))
}

/// What a person using `UseGPU true` needs to know: ORCA 7.0.0 computes only the
/// RI-JK part of the SCF on the GPU, so a method without `RIJK` or `RI-JK` gains
/// nothing from it; it needs ORCA's separate CUDA build; and SayukiClus asks the
/// scheduler for no GPU, so the job can instead use the local executor inside a GPU allocation.
pub fn gpu_note(text: &str) -> Option<String> {
    if !setting_true(text, "usegpu") {
        return None;
    }
    let rijk = simple_words(text)
        .into_iter()
        .any(|word| matches!(base(word).as_str(), "rijk" | "ri-jk"));
    let mut note = String::from("sets UseGPU true: ");
    if !rijk {
        note.push_str(
            "ORCA 7.0.0 computes only RI-JK on the GPU, and this method names no RIJK or RI-JK; ",
        );
    }
    note.push_str("it needs ORCA's CUDA build, and SayukiClus asks the scheduler for no GPU, so reserve a GPU in the outer allocation and run `go` there with [scheduler] kind = \"local\"");
    Some(note)
}

// ---- g-xTB ----

/// `! g-xTB` in ORCA 7.0 runs only through the g-xTB binary from the Grimme
/// group, installed as `otool_xtb` or named by `XTBEXE` (manual, "Semiempirical
/// Methods"). The regular xtb ignores the `--gxtb` ORCA gives it and computes
/// GFN2-xTB, which a real ORCA 7.0.0 log shows ends normally; the evidence then
/// fails the calculation (`sayuki_core::diagnose::orca_ignored_xtb_option`). The
/// note is given unless the site's `[programs.orca] load` lines set `XTBEXE`;
/// whether `otool_xtb` is the g-xTB binary cannot be told from here. The manual
/// also says this g-xTB has no solvation, which a job in a solvent would ask for.
pub fn gxtb_solvent_problem(text: &str, job_solvent: bool) -> Option<String> {
    let keywords = simple_words(text);
    let gxtb = keywords.iter().any(|w| w.eq_ignore_ascii_case("g-xtb"));
    let solvent = job_solvent
        || moist_solvent(text)
        || keywords.iter().any(|w| {
            matches!(
                base(w).as_str(),
                "smd" | "cpcm" | "cosmo" | "alpb" | "ddcosmo"
            )
        })
        || text
            .lines()
            .any(|l| l.trim_start().to_ascii_lowercase().starts_with("%cpcm"));
    (gxtb && solvent).then(|| {
        "requests solvated g-xTB; ORCA 7.0 g-xTB requires a gas-phase job and method".to_string()
    })
}

pub fn gxtb_note(text: &str, load: &str) -> Option<String> {
    let word = simple_words(text)
        .into_iter()
        .find(|word| word.eq_ignore_ascii_case("g-xtb"))?;
    if load.contains("XTBEXE") {
        return None;
    }
    Some(format!("asks for {word}: ORCA 7 runs it only through the g-xTB binary from the Grimme group, as otool_xtb or named by XTBEXE, and [programs.orca] load sets no XTBEXE; a regular xtb runs GFN2-xTB instead, and the step fails. Add `export XTBEXE=/path/to/that/binary` to the load lines unless otool_xtb is that binary"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn g_xtb_needs_its_own_binary_and_has_no_solvent() {
        let note = gxtb_note("! g-xTB Opt\n", "module load orca/7.0.0\n").unwrap();
        assert!(note.starts_with("asks for g-xTB: "), "{note}");
        assert!(note.contains("XTBEXE"), "{note}");
        assert_eq!(
            gxtb_note("! g-xTB\n", "export XTBEXE=/opt/gxtb/gxtb\n"),
            None
        );
        assert!(gxtb_solvent_problem("! g-xTB\n", true).is_some());
        assert!(gxtb_solvent_problem("! g-xTB CPCM(water)\n", false).is_some());
        assert_eq!(gxtb_solvent_problem("! XTB2 Opt # not g-xTB\n", true), None);
    }

    #[test]
    fn pal_words_are_found_on_bang_lines_only() {
        for word in ["PAL8", "pal4", "PAL8(4x2)", "Pal16(2X8)"] {
            assert!(is_pal(word), "{word}");
        }
        for word in ["PAL", "PALx", "PAL8(4x)", "PAL8(4x2", "Palladium", "pal8x"] {
            assert!(!is_pal(word), "{word}");
        }
        let problem = pal_keyword("! B3LYP def2-SVP PAL8(4x2) TightSCF\n").unwrap();
        assert!(problem.starts_with("writes PAL8(4x2), "), "{problem}");
        assert!(problem.contains("nprocs_group"), "{problem}");
        // A comment and a block line are not simple input.
        assert_eq!(
            pal_keyword("! B3LYP def2-SVP # PAL8\n%pal nprocs 8 end\n"),
            None
        );
        assert_eq!(pal_keyword("! B3LYP def2-SVP\n"), None);
    }

    #[test]
    fn moist_is_recognised_and_its_conflicts_refused() {
        assert_eq!(
            moist_word("! r2SCAN-3c IEFPCM(water)\n").as_deref(),
            Some("IEFPCM(water)")
        );
        assert_eq!(
            moist_word("! r2SCAN-3c\n%moist\n  PCMType iefpcm\nend\n").as_deref(),
            Some("%moist")
        );
        assert_eq!(
            moist_word("! r2SCAN-3c IEFPCM SOLVENT(acetonitrile)\n").as_deref(),
            Some("IEFPCM")
        );
        assert_eq!(moist_word("! r2SCAN-3c CPCM(water)\n"), None);
        assert_eq!(moist_word("! r2SCAN-3c NOMOIST\n"), None);
        // A cavity or a pressure model alone is MOIST without a solvent.
        assert!(!moist_solvent("! r2SCAN-3c GOSTSHYP(10GPa)\n"));
        assert!(!moist_solvent("! r2SCAN-3c SVDW-DROP\n"));
        assert!(moist_solvent("! r2SCAN-3c SVDW-DROP SOLVENT(water)\n"));
        assert!(moist_solvent("! r2SCAN-3c DPCM-ORIGINAL(water)\n"));

        // What SayukiClus writes for a keyword method in a solvent.
        let keywords =
            "! r2SCAN-3c IEFPCM(water)\n%cpcm\n  smd true\n  SMDsolvent \"water\"\nend\n";
        let problem = moist_conflict(keywords).unwrap();
        assert!(
            problem.starts_with(
                "combines ORCA 7's MOIST solvation (IEFPCM(water)) with a %cpcm block"
            ),
            "{problem}"
        );
        assert!(moist_conflict("! r2SCAN-3c ISODENSITY SMD(water)\n")
            .unwrap()
            .contains("with SMD(water)"));
        assert!(moist_conflict("! r2SCAN-3c DRACO CPCM(water) SVDW-DROP\n")
            .unwrap()
            .contains("with DRACO"));
        // The manual's first MOIST example, and native solvation without MOIST.
        assert_eq!(
            moist_conflict("! wr2SCAN D4 def2-TZVP CPCM(water) SVDW-DROP Opt\n"),
            None
        );
        assert_eq!(
            moist_conflict("! r2SCAN-3c CPCM(water)\n%cpcm\n  smd true\nend\n"),
            None
        );

        assert!(
            moist_double("! r2SCAN-3c {solvent} IEFPCM(water)\n", "water")
                .unwrap()
                .contains("adds CPCM(water) beside its MOIST solvation (IEFPCM(water))")
        );
        assert_eq!(
            moist_double("! r2SCAN-3c {solvent} SVDW-DROP\n", "water"),
            None
        );
        assert_eq!(moist_double("! r2SCAN-3c IEFPCM(water)\n", "water"), None);
    }

    #[test]
    fn range_separated_hybrids_are_refused_on_the_gpu() {
        let gpu = |line: &str| format!("! {line} def2-SVP RIJK\n%method\n  UseGPU true\nend\n");
        for functional in [
            "wB97M-V",
            "WB97X-3C",
            "wr2SCAN",
            "CAM-B3LYP",
            "LC-BLYP",
            "LRC-PBE",
            "COACH",
            "wB2PLYP",
            "DLPNO-wPr2SCAN50",
            "SCS-wB2GP-PLYP",
            "RSX-QIDH",
            "LibXC(hyb_gga_xc_hse06)",
        ] {
            let problem = gpu_problem(&gpu(functional)).unwrap_or_default();
            assert!(
                problem.starts_with(&format!("runs {functional}, ")),
                "{functional}: {problem}"
            );
        }
        for functional in ["PBE0", "B3LYP", "r2SCAN-3c", "LibXC(TPSS)", "B2PLYP"] {
            assert_eq!(gpu_problem(&gpu(functional)), None, "{functional}");
        }
        assert!(
            gpu_problem("! PBE0 RIJK\n%method UseGPU true RangeSepEXX true end\n")
                .unwrap()
                .starts_with("runs RangeSepEXX true, ")
        );
        // Without the GPU, a range-separated hybrid is the built-in method.
        assert_eq!(gpu_problem("! wB97M-V def2-TZVPP TightSCF\n"), None);
        assert_eq!(gpu_problem("! wB97M-V\n%method UseGPU false end\n"), None);
    }

    #[test]
    fn the_gpu_note_names_a_missing_rijk() {
        let note = gpu_note("! PBE0 def2-SVP\n%method UseGPU true end\n").unwrap();
        assert!(note.contains("names no RIJK or RI-JK"), "{note}");
        assert!(
            note.contains("reserve a GPU in the outer allocation"),
            "{note}"
        );
        let note = gpu_note("! PBE0 def2-SVP RI-JK\n%method UseGPU true end\n").unwrap();
        assert!(!note.contains("RIJK or RI-JK"), "{note}");
        assert_eq!(gpu_note("! PBE0 def2-SVP RI-JK\n"), None);
    }
}
