use std::fmt::Write as _;

// JSON string escaping shared by isostat exports in core and the run-state files
// in the engine, so the two cannot drift on control-character handling. Only the
// escape lives here; each format owns its own schema.
pub fn json_escape(raw: &str) -> String {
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
