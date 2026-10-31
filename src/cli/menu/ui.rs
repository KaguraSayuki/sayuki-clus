use sayuki_clus::SayukiError;
use std::io::{self, BufRead, Write};
use std::ops::RangeInclusive;
use std::str::FromStr;

// The menu is plain numbered lines, not a full-screen interface. That is what
// works in every terminal this audience reaches a cluster through, stays in the
// scrollback for a screenshot, needs no raw terminal mode or dependency, and can be
// driven by a test through a pipe. Everything the user types goes through this
// module, so closed input ends the menu from any depth instead of looping.
pub(super) enum MenuStop {
    InputClosed,
    Failed(SayukiError),
}

impl From<SayukiError> for MenuStop {
    fn from(err: SayukiError) -> Self {
        Self::Failed(err)
    }
}

impl From<io::Error> for MenuStop {
    fn from(err: io::Error) -> Self {
        Self::Failed(err.into())
    }
}

pub(super) type MenuResult<T> = Result<T, MenuStop>;

// Typed to clear a value, because Enter keeps the one in brackets.
const CLEAR_WORD: &str = "none";

pub(super) struct Ui;

impl Ui {
    fn read_line(&self, prompt: &str) -> MenuResult<String> {
        print!("{}", prompt);
        io::stdout().flush()?;
        let mut line = String::new();
        if io::stdin().lock().read_line(&mut line)? == 0 {
            println!();
            return Err(MenuStop::InputClosed);
        }
        Ok(line.trim().to_string())
    }

    // Enter takes the default, so the recommended path is only ever the Enter key.
    pub(super) fn pick(&self, range: RangeInclusive<usize>, default: usize) -> MenuResult<usize> {
        let prompt = format!("Enter a number [{}]: ", default);
        loop {
            let line = self.read_line(&prompt)?;
            if line.is_empty() {
                return Ok(default);
            }
            match line.parse::<usize>() {
                Ok(number) if range.contains(&number) => return Ok(number),
                _ => println!("That is not on the list above."),
            }
        }
    }

    pub(super) fn ask_text(&self, label: &str, current: &str) -> MenuResult<String> {
        let line = self.read_line(&format!("{} [{}]: ", label, current))?;
        Ok(if line.is_empty() {
            current.to_string()
        } else {
            line
        })
    }

    pub(super) fn ask_clearable(&self, label: &str, current: &str) -> MenuResult<String> {
        let line = self.ask_text(&format!("{} ({} to clear)", label, CLEAR_WORD), current)?;
        Ok(if line.eq_ignore_ascii_case(CLEAR_WORD) {
            String::new()
        } else {
            line
        })
    }

    // Method and basis names go into a program's input as one token each.
    pub(super) fn ask_word(&self, label: &str, current: &str) -> MenuResult<String> {
        loop {
            let line = self.ask_text(label, current)?;
            if !line.is_empty() && !line.contains(char::is_whitespace) {
                return Ok(line);
            }
            println!("Enter one word with no spaces.");
        }
    }

    pub(super) fn ask_value<T>(
        &self,
        label: &str,
        current: T,
        accepts: impl Fn(&T) -> bool,
    ) -> MenuResult<T>
    where
        T: FromStr + ToString,
    {
        loop {
            let line = self.read_line(&format!("{} [{}]: ", label, current.to_string()))?;
            if line.is_empty() {
                return Ok(current);
            }
            match line.parse::<T>() {
                Ok(value) if accepts(&value) => return Ok(value),
                _ => println!("That number will not work."),
            }
        }
    }
}
