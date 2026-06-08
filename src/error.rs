use std::error::Error;
use std::fmt::{Display, Formatter};

#[derive(Debug, Clone)]
pub struct SayukiError {
    message: String,
}

impl SayukiError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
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
