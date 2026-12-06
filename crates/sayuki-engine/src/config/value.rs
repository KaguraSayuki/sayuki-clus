use super::parser::ConfigValue;
use sayuki_core::SayukiError;

// Parser values are intentionally weakly typed so the lightweight parser can
// stay syntax-focused. These helpers are the narrow coercion layer used by
// SayukiConfig accessors: strings keep the historical scalar-to-string
// behavior, string lists accept either arrays or whitespace/comma-separated
// strings, and numeric accessors reject accidental booleans or arrays.
pub(super) fn typed_error(
    section: &str,
    keys: &[&str],
    expected: &str,
    message: String,
) -> SayukiError {
    SayukiError::new(format!(
        "[{}].{} expects {}; {}",
        section,
        keys.first().unwrap_or(&"<unknown>"),
        expected,
        message
    ))
}

pub(super) fn config_string(value: &ConfigValue) -> std::result::Result<String, String> {
    match value {
        ConfigValue::String(value) => Ok(value.clone()),
        ConfigValue::Integer(value) => Ok(value.to_string()),
        ConfigValue::Float(value) => Ok(value.to_string()),
        ConfigValue::Bool(value) => Ok(value.to_string()),
        ConfigValue::Array(_) => Err("got array".to_string()),
    }
}

pub(super) fn config_string_list(value: &ConfigValue) -> std::result::Result<Vec<String>, String> {
    match value {
        ConfigValue::Array(items) => items.iter().map(config_string).collect(),
        ConfigValue::String(value) => Ok(value
            .replace(',', " ")
            .split_whitespace()
            .map(|item| item.to_string())
            .collect()),
        _ => Err("got scalar that cannot be used as a string list".to_string()),
    }
}

pub(super) fn config_bool(value: &ConfigValue) -> std::result::Result<bool, String> {
    match value {
        ConfigValue::Bool(value) => Ok(*value),
        _ => Err("got non-boolean value".to_string()),
    }
}

pub(super) fn config_i64(value: &ConfigValue) -> std::result::Result<i64, String> {
    match value {
        ConfigValue::Integer(value) => Ok(*value),
        _ => Err("got non-integer value".to_string()),
    }
}

pub(super) fn config_f64(value: &ConfigValue) -> std::result::Result<f64, String> {
    match value {
        ConfigValue::Integer(value) => Ok(*value as f64),
        ConfigValue::Float(value) => Ok(*value),
        _ => Err("got non-numeric value".to_string()),
    }
}
