use std::fs;
use std::io;
use std::path::Path;

// Files a person edits reach the server through Notepad and an SFTP client, so
// they arrive with a byte-order mark, as UTF-16, or in a legacy code page such as
// GBK. Everything SayukiClus parses out of them is ASCII: keywords, numbers,
// element symbols. The non-ASCII text is titles and comments, which nothing reads,
// so a bad byte there must not stop a job. This module owns that decoding and has
// no encoding tables on purpose: legacy bytes become U+FFFD and `lossy` is set, so
// a caller that keeps values can refuse them instead of guessing a code page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserText {
    pub text: String,
    pub lossy: bool,
}

pub fn decode_user_text(bytes: &[u8]) -> UserText {
    let decoded = if let Some(body) = bytes.strip_prefix(b"\xEF\xBB\xBF") {
        body
    } else if let Some(body) = bytes.strip_prefix(b"\xFF\xFE") {
        return decode_utf16(body, u16::from_le_bytes);
    } else if let Some(body) = bytes.strip_prefix(b"\xFE\xFF") {
        return decode_utf16(body, u16::from_be_bytes);
    } else {
        bytes
    };
    match std::str::from_utf8(decoded) {
        Ok(text) => UserText {
            text: text.to_string(),
            lossy: false,
        },
        Err(_) => UserText {
            text: String::from_utf8_lossy(decoded).into_owned(),
            lossy: true,
        },
    }
}

fn decode_utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> UserText {
    let units = (0..bytes.len() / 2)
        .map(|index| unit([bytes[2 * index], bytes[2 * index + 1]]))
        .collect::<Vec<_>>();
    let text = String::from_utf16_lossy(&units);
    UserText {
        lossy: text.contains('\u{FFFD}'),
        text,
    }
}

pub fn read_user_text(path: impl AsRef<Path>) -> io::Result<UserText> {
    fs::read(path).map(|bytes| decode_user_text(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_utf8_is_unchanged() {
        let decoded = decode_user_text("[run]\n# 中文\n".as_bytes());
        assert_eq!(decoded.text, "[run]\n# 中文\n");
        assert!(!decoded.lossy);
    }

    #[test]
    fn byte_order_marks_do_not_reach_parsers() {
        let decoded = decode_user_text(b"\xEF\xBB\xBF[run]\r\n");
        assert_eq!(decoded.text, "[run]\r\n");
        assert!(!decoded.lossy);
    }

    #[test]
    fn notepad_unicode_is_decoded_in_both_byte_orders() {
        let little = b"\xFF\xFE[\x00r\x00]\x00";
        let big = b"\xFE\xFF\x00[\x00r\x00]";
        assert_eq!(decode_user_text(little).text, "[r]");
        assert_eq!(decode_user_text(big).text, "[r]");
    }

    #[test]
    fn legacy_bytes_are_marked_and_ascii_survives() {
        // "中" in GBK is D6 D0, which is not valid UTF-8.
        let decoded = decode_user_text(b"title \xD6\xD0\n0 1\n");
        assert!(decoded.lossy);
        assert!(decoded.text.contains("0 1"));
        assert!(decoded.text.contains('\u{FFFD}'));
    }
}
