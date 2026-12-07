use std::error::Error;
use std::fmt::{Display, Formatter};

#[derive(Debug, Clone)]
pub struct SayukiError {
    message: String,
    /// The command line, or the `--config` file it names, could not be read as
    /// options. The binary exits 2 for these and 1 for everything else, the 1.x
    /// exit codes (docs/v1-overhaul.zh.md, section 11).
    usage: bool,
}

impl SayukiError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            usage: false,
        }
    }

    /// Marks an error from reading the command line. The hand-written parsers of
    /// the tools and `dev` commands return ordinary errors; their callers mark
    /// every error of the parse step, which reads options and the `--config` file
    /// and starts no work.
    pub fn into_usage(mut self) -> Self {
        self.usage = true;
        self
    }

    pub fn is_usage(&self) -> bool {
        self.usage
    }
}

impl Display for SayukiError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl Error for SayukiError {}

impl From<std::io::Error> for SayukiError {
    fn from(value: std::io::Error) -> Self {
        Self::new(value.to_string())
    }
}

impl From<regex::Error> for SayukiError {
    fn from(value: regex::Error) -> Self {
        Self::new(value.to_string())
    }
}

impl From<std::num::ParseFloatError> for SayukiError {
    fn from(value: std::num::ParseFloatError) -> Self {
        Self::new(value.to_string())
    }
}

pub type Result<T> = std::result::Result<T, SayukiError>;
