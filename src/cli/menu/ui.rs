use sayuki_clus::SayukiError;
use std::io::{self, BufRead, Write};
use std::ops::RangeInclusive;
use std::str::FromStr;

// The menu is plain numbered lines, not a full-screen interface. That is what
// works in every terminal this audience reaches a cluster through, stays in the
// scrollback for a screenshot, needs no raw terminal mode or dependency, and can be
// driven by a test through a pipe. Everything the user types goes through this
// module, so closed input ends the menu from any depth instead of looping.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Lang {
    Zh,
    En,
}

impl Lang {
    pub(super) fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "zh" | "zh-cn" | "cn" => Some(Self::Zh),
            "en" | "en-us" => Some(Self::En),
            _ => None,
        }
    }

    pub(super) fn code(self) -> &'static str {
        match self {
            Self::Zh => "zh",
            Self::En => "en",
        }
    }
}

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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Choice {
    Number(usize),
    SwitchLanguage,
}

pub(super) struct Ui {
    pub(super) lang: Lang,
}

impl Ui {
    pub(super) fn t<'a>(&self, zh: &'a str, en: &'a str) -> &'a str {
        match self.lang {
            Lang::Zh => zh,
            Lang::En => en,
        }
    }

    pub(super) fn say(&self, zh: &str, en: &str) {
        println!("{}", self.t(zh, en));
    }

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
        loop {
            if let Choice::Number(number) = self.pick_or_switch(range.clone(), default, false)? {
                return Ok(number);
            }
        }
    }

    // Chinese cannot be read at all when the terminal's encoding is wrong, so the
    // way out has to be typed in ASCII and offered on every screen.
    pub(super) fn pick_or_switch(
        &self,
        range: RangeInclusive<usize>,
        default: usize,
        allow_switch: bool,
    ) -> MenuResult<Choice> {
        let prompt = format!("{} [{}]: ", self.t("请输入编号", "Enter a number"), default);
        loop {
            let line = self.read_line(&prompt)?;
            if line.is_empty() {
                return Ok(Choice::Number(default));
            }
            if allow_switch && line.eq_ignore_ascii_case("e") {
                return Ok(Choice::SwitchLanguage);
            }
            match line.parse::<usize>() {
                Ok(number) if range.contains(&number) => return Ok(Choice::Number(number)),
                _ => self.say(
                    "没有这个编号，请看上面的列表。",
                    "That is not on the list above.",
                ),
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
                _ => self.say("这个数字不合适，请重新输入。", "That number will not work."),
            }
        }
    }
}
