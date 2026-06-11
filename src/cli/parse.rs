use sayuki_clus::config::SayukiConfig;
use sayuki_clus::{Result, SayukiError};
use std::path::PathBuf;

// The hand-written parser advances before reading option values; keep that
// convention stable while command parsers are split into smaller modules.
pub(crate) fn parse_value(args: &[String], index: &mut usize, name: &str) -> Result<String> {
    *index += 1;
    args.get(*index)
        .cloned()
        .ok_or_else(|| SayukiError::new(format!("{} requires a value", name)))
}

pub(crate) fn config_path_arg(args: &[String]) -> Result<Option<PathBuf>> {
    let mut index = 0usize;
    while index < args.len() {
        if args[index] == "--config" {
            index += 1;
            let value = args
                .get(index)
                .cloned()
                .ok_or_else(|| SayukiError::new("--config requires a value"))?;
            return Ok(Some(PathBuf::from(value)));
        }
        index += 1;
    }
    Ok(None)
}

// Config is loaded before command-specific loops so later CLI flags keep
// overriding task-file defaults exactly as they did before the refactor.
pub(crate) fn load_config_arg(args: &[String]) -> Result<Option<SayukiConfig>> {
    config_path_arg(args)?.map(SayukiConfig::load).transpose()
}

pub(crate) fn parse_f64(raw: &str, name: &str) -> Result<f64> {
    raw.parse::<f64>()
        .map_err(|_| SayukiError::new(format!("{} expects a number, got {}", name, raw)))
}

pub(crate) fn parse_usize(raw: &str, name: &str) -> Result<usize> {
    raw.parse::<usize>()
        .map_err(|_| SayukiError::new(format!("{} expects an integer, got {}", name, raw)))
}

pub(crate) fn parse_u64(raw: &str, name: &str) -> Result<u64> {
    raw.parse::<u64>()
        .map_err(|_| SayukiError::new(format!("{} expects an integer, got {}", name, raw)))
}

pub(crate) fn parse_i32(raw: &str, name: &str) -> Result<i32> {
    raw.parse::<i32>()
        .map_err(|_| SayukiError::new(format!("{} expects an integer, got {}", name, raw)))
}
