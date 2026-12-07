//! All input the menu reads.
//!
//! The menu is plain numbered lines, not a full-screen interface. That is what
//! works in every terminal this audience reaches a cluster through, stays in the
//! scrollback for a screenshot, needs no raw terminal mode or dependency, and can
//! be driven by a test through a pipe. Everything typed goes through this module,
//! so closed input ends the menu from any depth instead of looping, and Enter
//! always takes the value in brackets, so the recommended path is only Enter.

use sayuki_core::SayukiError;
use std::fmt::Display;
use std::io::{self, BufRead, Write};
use std::str::FromStr;

pub(super) enum MenuStop {
    InputClosed,
    Failed(SayukiError),
}

impl From<SayukiError> for MenuStop {
    fn from(error: SayukiError) -> Self {
        Self::Failed(error)
    }
}

impl From<io::Error> for MenuStop {
    fn from(error: io::Error) -> Self {
        Self::Failed(error.into())
    }
}

pub(super) type MenuResult<T> = Result<T, MenuStop>;

pub(super) struct Ui;

impl Ui {
    fn read_line(&self, prompt: &str) -> MenuResult<String> {
        print!("{prompt}");
        io::stdout().flush()?;
        let mut line = String::new();
        if io::stdin().lock().read_line(&mut line)? == 0 {
            println!();
            return Err(MenuStop::InputClosed);
        }
        Ok(line.trim().to_string())
    }

    /// One of the numbered lines just printed, from 0 to `last`.
    pub(super) fn pick(&self, last: usize, default: usize) -> MenuResult<usize> {
        let prompt = format!("Enter a number [{default}]: ");
        loop {
            let line = self.read_line(&prompt)?;
            if line.is_empty() {
                return Ok(default);
            }
            match line.parse::<usize>() {
                Ok(number) if number <= last => return Ok(number),
                _ => println!("That is not on the list above."),
            }
        }
    }

    /// Several of `count` numbered lines, as 0-based indexes: `1,3`, `2-4`, or
    /// `all`, which Enter takes.
    pub(super) fn pick_many(&self, count: usize) -> MenuResult<Vec<usize>> {
        loop {
            let line = self.read_line("Which? Numbers such as 1,3 or 2-4, or all [all]: ")?;
            if line.is_empty() || line.eq_ignore_ascii_case("all") {
                return Ok((0..count).collect());
            }
            match parse_numbers(&line, count) {
                Some(picked) => return Ok(picked),
                None => println!("Use numbers from the list above, such as 1,3 or 2-4."),
            }
        }
    }

    pub(super) fn ask(&self, label: &str, default: &str) -> MenuResult<String> {
        let line = self.read_line(&format!("{label} [{default}]: "))?;
        Ok(if line.is_empty() {
            default.to_string()
        } else {
            line
        })
    }

    /// Text that may not be empty, with no default.
    pub(super) fn ask_required(&self, label: &str) -> MenuResult<String> {
        loop {
            let line = self.read_line(&format!("{label}: "))?;
            if !line.is_empty() {
                return Ok(line);
            }
            println!("This one cannot be empty.");
        }
    }

    pub(super) fn ask_number<T>(
        &self,
        label: &str,
        default: T,
        accepts: impl Fn(&T) -> bool,
    ) -> MenuResult<T>
    where
        T: FromStr + Display,
    {
        loop {
            let line = self.read_line(&format!("{label} [{default}]: "))?;
            if line.is_empty() {
                return Ok(default);
            }
            match line.parse::<T>() {
                Ok(value) if accepts(&value) => return Ok(value),
                _ => println!("That number will not work here."),
            }
        }
    }

    pub(super) fn confirm(&self, question: &str, default: bool) -> MenuResult<bool> {
        let hint = if default { "Y/n" } else { "y/N" };
        loop {
            let line = self.read_line(&format!("{question} [{hint}]: "))?;
            match line.to_ascii_lowercase().as_str() {
                "" => return Ok(default),
                "y" | "yes" => return Ok(true),
                "n" | "no" => return Ok(false),
                _ => println!("Answer y or n."),
            }
        }
    }
}

// `1,3,5-7` as sorted 0-based indexes, or `None` when any part is not a number
// from 1 to `count`.
fn parse_numbers(line: &str, count: usize) -> Option<Vec<usize>> {
    let mut picked = Vec::new();
    for part in line.split([',', ' ']).filter(|part| !part.is_empty()) {
        let (first, last) = match part.split_once('-') {
            Some((first, last)) => (first.trim().parse().ok()?, last.trim().parse().ok()?),
            None => {
                let number: usize = part.trim().parse().ok()?;
                (number, number)
            }
        };
        if first == 0 || last > count || first > last {
            return None;
        }
        picked.extend((first - 1)..last);
    }
    picked.sort_unstable();
    picked.dedup();
    (!picked.is_empty()).then_some(picked)
}

/// Prints numbered lines, with `0` last.
pub(super) fn options(lines: &[String], zero: &str) {
    for (index, line) in lines.iter().enumerate() {
        println!("  {}  {line}", index + 1);
    }
    println!("  0  {zero}");
}

#[cfg(test)]
mod tests {
    use super::parse_numbers;

    #[test]
    fn numbers_and_ranges_become_indexes() {
        assert_eq!(parse_numbers("1,3", 4), Some(vec![0, 2]));
        assert_eq!(parse_numbers("2-4 1", 4), Some(vec![0, 1, 2, 3]));
        assert_eq!(parse_numbers("3,3", 4), Some(vec![2]));
        assert_eq!(parse_numbers("0", 4), None);
        assert_eq!(parse_numbers("5", 4), None);
        assert_eq!(parse_numbers("x", 4), None);
    }
}
