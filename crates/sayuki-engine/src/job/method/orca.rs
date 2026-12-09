//! What an ORCA method asks for that `check` must catch before a step runs:
//! keywords that contradict the lines SayukiClus writes itself. `check` and `go`
//! refuse a step on a problem here, before anything is queued.
//!
//! The rules come from the ORCA 7.0 manual (the parallel page), not yet from real
//! ORCA 7 logs. Each check reads only what reaches ORCA: the words of the
//! simple-input (`!`) lines, with `#` comments cut. They are word lists, not
//! ORCA's parser: a check names a word it found, so a false alarm is one a person
//! can see and answer, and a word it does not know passes, as it did before.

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
}
