//! The wasm module the pages embed, and the script that loads it.
//!
//! `build.rs` puts `crates/sayuki-wasm`'s module here when the build has one; a
//! build without it has an empty module, and the pages say so where they would
//! compute. A page carries the module as base64 in an inert script element
//! (`<script type="application/octet-stream">`), which the loader decodes and
//! instantiates. Instantiating needs `'wasm-unsafe-eval'` in the page's
//! Content-Security-Policy, and nothing more: the module has no imports.

/// The module's bytes; empty when this build has none.
pub const PAGE_WASM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sayuki.wasm"));

/// The loader every page that computes includes: `sayukiWasm(base64, version)`.
pub const WASM_LOADER: &str = include_str!("wasm_loader.js");

/// Whether this build carries the module.
pub fn has_wasm() -> bool {
    !PAGE_WASM.is_empty()
}

/// The module as base64 for the page, empty when this build has none.
pub fn wasm_base64() -> String {
    base64(PAGE_WASM)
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
