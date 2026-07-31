use crate::{Result, SayukiError};
use std::fmt::Write as _;

// Run-state files share this small JSON string codec so manifests, per-frame
// statuses, worker specifications, and scheduler state cannot drift on control
// character handling. The surrounding state formats remain intentionally
// lightweight and missing-field tolerant; this module owns only JSON string
// encoding/decoding, not the schema or lifecycle of any one state file.
pub(crate) fn json_escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if ch <= '\u{001f}' => {
                // Writing into a String cannot fail. Keep all remaining JSON
                // control characters valid instead of emitting raw bytes.
                let _ = write!(out, "\\u{:04x}", ch as u32);
            }
            ch => out.push(ch),
        }
    }
    out
}

pub(crate) fn json_unescape(raw: &str) -> Result<String> {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            // Accept raw controls from pre-fix state files for backward
            // compatibility. New writers always escape them.
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('/') => out.push('/'),
            Some('b') => out.push('\u{0008}'),
            Some('f') => out.push('\u{000c}'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('u') => {
                let high = read_hex_quad(&mut chars)?;
                let scalar = if (0xd800..=0xdbff).contains(&high) {
                    if chars.next() != Some('\\') || chars.next() != Some('u') {
                        return Err(SayukiError::new(
                            "JSON high surrogate is not followed by a low surrogate",
                        ));
                    }
                    let low = read_hex_quad(&mut chars)?;
                    if !(0xdc00..=0xdfff).contains(&low) {
                        return Err(SayukiError::new("JSON low surrogate is invalid"));
                    }
                    0x10000 + ((high - 0xd800) << 10) + (low - 0xdc00)
                } else if (0xdc00..=0xdfff).contains(&high) {
                    return Err(SayukiError::new(
                        "JSON low surrogate has no preceding high surrogate",
                    ));
                } else {
                    high
                };
                out.push(
                    char::from_u32(scalar)
                        .ok_or_else(|| SayukiError::new("JSON unicode escape is invalid"))?,
                );
            }
            // Older hand-written operational files were parsed permissively.
            // Preserve that compatibility while all newly written files use
            // only the valid escape sequences handled above.
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    Ok(out)
}

fn read_hex_quad<I>(chars: &mut I) -> Result<u32>
where
    I: Iterator<Item = char>,
{
    let mut value = 0u32;
    for _ in 0..4 {
        let ch = chars
            .next()
            .ok_or_else(|| SayukiError::new("truncated JSON unicode escape"))?;
        let digit = ch
            .to_digit(16)
            .ok_or_else(|| SayukiError::new("invalid JSON unicode escape"))?;
        value = value * 16 + digit;
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_string_codec_round_trips_multiline_and_control_text() {
        let raw = "setup=\"quoted\"\\path\nnext\r\t\u{0008}\u{000c}\u{0000}雪";
        let encoded = json_escape(raw);
        assert_eq!(
            encoded,
            "setup=\\\"quoted\\\"\\\\path\\nnext\\r\\t\\b\\f\\u0000雪"
        );
        assert!(!encoded.chars().any(char::is_control));
        assert_eq!(json_unescape(&encoded).unwrap(), raw);
        assert_eq!(json_unescape("\\ud83d\\ude80").unwrap(), "🚀");
    }
}
