//! What an ORCA method asks for that `check` must catch before a step runs:
//! keywords that contradict the lines SayukiClus writes itself, and combinations
//! that ORCA 7.0 stops on. `check` and `go` refuse a step on a problem here,
//! before anything is queued, and warn on a note.
//!
//! The rules come from the ORCA 7.0 manual (the parallel and solvation pages),
//! not yet from real ORCA 7 logs. Each check reads only what reaches ORCA: the
//! words of the simple-input (`!`) lines, with `#` comments cut, and the lines
//! that open blocks. They are word lists, not ORCA's parser: a check names a word
//! it found, so a false alarm is one a person can see and answer, and a word it
//! does not know passes, as it did before.

/// The words of an ORCA input's `!` lines, as written. ORCA reads every `!` line,
/// and `#` starts a comment.
fn simple_words(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|line| line.trim_start().strip_prefix('!'))
        .flat_map(|line| {
            line.split('#')
                .next()
                .unwrap_or_default()
                .split_whitespace()
        })
        .collect()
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
