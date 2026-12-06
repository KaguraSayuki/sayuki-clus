use super::SayukiConfig;
use sayuki_core::{Result, SayukiError};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum ConfigValue {
    String(String),
    Bool(bool),
    Integer(i64),
    Float(f64),
    Array(Vec<ConfigValue>),
}

// This parser intentionally accepts only the lightweight TOML subset used by
// SayukiClus task files. Keeping it small preserves the current dependency-free
// CLI startup path, while the parent config module remains responsible for
// section-specific aliases, precedence, resource compatibility checks, and
// typed option application. If a future TOML dependency is introduced, keep the
// same separation: syntax here, Sayuki semantics outside this module.
pub(super) fn normalize_config_key(raw: &str) -> String {
    raw.trim().to_ascii_lowercase().replace('-', "_")
}

pub(super) fn line_with_undecoded_value(text: &str) -> Option<usize> {
    text.lines()
        .position(|line| strip_comment(line).contains('\u{FFFD}'))
        .map(|index| index + 1)
}

pub(super) fn parse_config(text: &str) -> Result<SayukiConfig> {
    let mut config = SayukiConfig::default();
    let mut section = String::new();
    let mut key_origins = HashMap::<(String, String), usize>::new();
    let lines = text.lines().collect::<Vec<_>>();
    let mut line_index = 0usize;
    while line_index < lines.len() {
        let raw_line = lines[line_index];
        let line_no = line_index + 1;
        let line = strip_comment(raw_line).trim().to_string();
        if line.is_empty() {
            line_index += 1;
            continue;
        }
        if line.starts_with('[') {
            if !line.ends_with(']') {
                return Err(SayukiError::new(format!(
                    "{}: malformed section header",
                    line_no
                )));
            }
            section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            if section.is_empty() {
                return Err(SayukiError::new(format!("{}: empty section", line_no)));
            }
            config.sections.entry(section.clone()).or_default();
            line_index += 1;
            continue;
        }
        let Some((key, value)) = split_key_value(&line) else {
            return Err(SayukiError::new(format!(
                "{}: expected key = value",
                line_no
            )));
        };
        if section.is_empty() {
            return Err(SayukiError::new(format!(
                "{}: key appears before any [section]",
                line_no
            )));
        }
        let key = normalize_config_key(key);
        if key.is_empty() {
            return Err(SayukiError::new(format!("{}: empty key", line_no)));
        }
        // Hyphen and case compatibility normalization can make two different
        // spellings address the same setting. Reject that ambiguity instead of
        // allowing the later spelling to silently overwrite the earlier one.
        if let Some(first_line) = key_origins.get(&(section.clone(), key.clone())) {
            return Err(SayukiError::new(format!(
                "{}: duplicate key [{}].{} after normalization (first defined on line {})",
                line_no, section, key, first_line
            )));
        }
        let (value, next_line_index) = collect_multiline_value(&lines, line_index, value.trim())
            .map_err(|err| SayukiError::new(format!("{}: {}", line_no, err)))?;
        let parsed = parse_value(value.trim())
            .map_err(|err| SayukiError::new(format!("{}: {}", line_no, err)))?;
        key_origins.insert((section.clone(), key.clone()), line_no);
        config
            .sections
            .entry(section.clone())
            .or_default()
            .insert(key, parsed);
        line_index = next_line_index;
    }
    Ok(config)
}

fn collect_multiline_value<'a>(
    lines: &[&'a str],
    start_index: usize,
    value: &'a str,
) -> std::result::Result<(String, usize), String> {
    let Some(delimiter) = multiline_string_delimiter(value) else {
        return Ok((value.to_string(), start_index + 1));
    };
    if value[delimiter.len()..].contains(delimiter) {
        return Ok((value.to_string(), start_index + 1));
    }
    let mut collected = value.to_string();
    let mut index = start_index + 1;
    while index < lines.len() {
        collected.push('\n');
        collected.push_str(lines[index]);
        if collected[delimiter.len()..].contains(delimiter) {
            return Ok((collected, index + 1));
        }
        index += 1;
    }
    Err("unterminated multiline string".to_string())
}

fn multiline_string_delimiter(raw: &str) -> Option<&'static str> {
    if raw.starts_with("\"\"\"") {
        Some("\"\"\"")
    } else if raw.starts_with("'''") {
        Some("'''")
    } else {
        None
    }
}

fn strip_comment(raw: &str) -> String {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut out = String::new();
    for ch in raw.chars() {
        if escaped {
            out.push(ch);
            escaped = false;
            continue;
        }
        if in_double && ch == '\\' {
            out.push(ch);
            escaped = true;
            continue;
        }
        match ch {
            '\'' if !in_double => {
                in_single = !in_single;
                out.push(ch);
            }
            '"' if !in_single => {
                in_double = !in_double;
                out.push(ch);
            }
            '#' if !in_single && !in_double => break,
            _ => out.push(ch),
        }
    }
    out
}

fn split_key_value(line: &str) -> Option<(&str, &str)> {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_double && ch == '\\' {
            escaped = true;
            continue;
        }
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '=' if !in_single && !in_double => return Some((&line[..idx], &line[idx + 1..])),
            _ => {}
        }
    }
    None
}

fn parse_value(raw: &str) -> std::result::Result<ConfigValue, String> {
    if raw.starts_with('"') || raw.starts_with('\'') {
        return parse_string(raw).map(ConfigValue::String);
    }
    if raw.starts_with('[') {
        return parse_array(raw).map(ConfigValue::Array);
    }
    match raw {
        "true" => return Ok(ConfigValue::Bool(true)),
        "false" => return Ok(ConfigValue::Bool(false)),
        _ => {}
    }
    if raw.contains('.') || raw.contains('e') || raw.contains('E') {
        let value = raw
            .parse::<f64>()
            .map_err(|_| format!("invalid value {:?}", raw))?;
        if !value.is_finite() {
            return Err(format!(
                "non-finite numeric value {:?} is not supported",
                raw
            ));
        }
        return Ok(ConfigValue::Float(value));
    }
    raw.parse::<i64>()
        .map(ConfigValue::Integer)
        .map_err(|_| format!("invalid value {:?}", raw))
}

fn parse_string(raw: &str) -> std::result::Result<String, String> {
    if let Some(delimiter) = multiline_string_delimiter(raw) {
        if !raw.ends_with(delimiter) || raw.len() < delimiter.len() * 2 {
            return Err("unterminated multiline string".to_string());
        }
        let mut inner = &raw[delimiter.len()..raw.len() - delimiter.len()];
        if let Some(stripped) = inner.strip_prefix('\n') {
            inner = stripped;
        }
        if delimiter == "'''" {
            return Ok(inner.to_string());
        }
        return parse_escaped_string(inner);
    }
    let quote = raw.chars().next().unwrap_or('"');
    if !matches!(quote, '"' | '\'') {
        return Err("expected string".to_string());
    }
    if !raw.ends_with(quote) || raw.len() < 2 {
        return Err("unterminated string".to_string());
    }
    let inner = &raw[1..raw.len() - 1];
    if quote == '\'' {
        return Ok(inner.to_string());
    }
    parse_escaped_string(inner)
}

fn parse_escaped_string(inner: &str) -> std::result::Result<String, String> {
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    Ok(out)
}

fn parse_array(raw: &str) -> std::result::Result<Vec<ConfigValue>, String> {
    if !raw.ends_with(']') {
        return Err("unterminated array".to_string());
    }
    let inner = &raw[1..raw.len() - 1];
    let mut values = Vec::new();
    for item in split_array_items(inner) {
        let item = item.trim();
        if !item.is_empty() {
            values.push(parse_value(item)?);
        }
    }
    Ok(values)
}

fn split_array_items(raw: &str) -> Vec<&str> {
    let mut items = Vec::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut start = 0usize;
    for (idx, ch) in raw.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_double && ch == '\\' {
            escaped = true;
            continue;
        }
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            ',' if !in_single && !in_double => {
                items.push(&raw[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    items.push(&raw[start..]);
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_finite_config_numbers() {
        let error = parse_config("[run]\nenergy = 1e999\n").unwrap_err();
        assert!(error.to_string().contains("non-finite numeric value"));
    }
}
