//! The wasm modules the pages embed, and the script that loads them.
//!
//! `build.rs` puts `crates/sayuki-wasm`'s two modules here when the build has
//! them: report.html's, which answers only `select`, and workbench.html's, which
//! also reads files and generates seeds and is five times larger. A build without
//! them has empty modules, and the pages say so where they would compute. A page carries the module as base64 in an inert script element
//! (`<script type="application/octet-stream">`), which the loader decodes and
//! instantiates. Instantiating needs `'wasm-unsafe-eval'` in the page's
//! Content-Security-Policy, and nothing more: the module has no imports.

/// The loader every page that computes includes: `sayukiWasm(base64, version)`.
pub const WASM_LOADER: &str = include_str!("wasm_loader.js");

/// One of the two modules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageWasm {
    /// report.html's, over `api::report_call`.
    Report,
    /// workbench.html's, over `api::call`.
    Workbench,
}

impl PageWasm {
    /// The module's bytes; empty when this build has none.
    pub fn bytes(self) -> &'static [u8] {
        match self {
            PageWasm::Report => include_bytes!(concat!(env!("OUT_DIR"), "/sayuki_report.wasm")),
            PageWasm::Workbench => {
                include_bytes!(concat!(env!("OUT_DIR"), "/sayuki_workbench.wasm"))
            }
        }
    }

    /// Whether this build carries the module.
    pub fn available(self) -> bool {
        !self.bytes().is_empty()
    }

    /// The module as base64 for the page, empty when this build has none.
    pub fn base64(self) -> String {
        base64(self.bytes())
    }
}

// Standard base64 with padding, which the browser's `atob` reads. A few lines
// here rather than a dependency for one encoder.
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let value = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for index in 0..4 {
            if index <= chunk.len() {
                text.push(char::from(
                    ALPHABET[(value >> (18 - 6 * index) & 63) as usize],
                ));
            } else {
                text.push('=');
            }
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_standard_alphabet_and_padding() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(&[0xfb, 0xff]), "+/8=");
    }

    #[test]
    fn the_loader_builds_no_html_and_reaches_nothing_outside() {
        assert!(!WASM_LOADER.contains("innerHTML"));
        assert!(!WASM_LOADER.contains("fetch("));
        assert!(!WASM_LOADER.contains("eval("));
    }
}
