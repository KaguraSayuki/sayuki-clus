//! The wasm modules that SayukiClus pages embed (docs/v1-overhaul.zh.md, section
//! 9.2): `sayuki_web::api::report_call`, or with the `workbench` feature
//! `sayuki_web::api::call`, behind three exports, with no bindings generator and no
//! imports, so a page instantiates it from bytes with an empty import object. The
//! two builds differ only in which function `sayuki_call` reaches, and the linker
//! leaves out everything the report's does not, the file readers above all.
//!
//! The protocol, which `crates/sayuki-web/src/wasm_loader.js` follows:
//! 1. `sayuki_alloc(n)` returns a buffer of `n` bytes; the page copies the UTF-8 of
//!    the call's name into one and its JSON request into another.
//! 2. `sayuki_call(name, name_len, request, request_len)` runs the call and frees
//!    both buffers. It returns a buffer whose first four bytes are the answer's
//!    length, little-endian, followed by the answer's UTF-8 JSON.
//! 3. The page reads the answer and gives the buffer back with
//!    `sayuki_free(buffer, 4 + length)`.
//!
//! Every buffer is a boxed byte slice, so allocation and release agree on its
//! layout from the length alone. A panic aborts, which traps in the page; the
//! calls answer bad requests with an error instead, and the page loads the module
//! again after a trap.
//!
//! Nothing here decides anything: this crate only moves bytes. It builds only for
//! `wasm32-unknown-unknown`, through `scripts/build-wasm.sh`, and is not a default
//! member of the workspace.

#[cfg(feature = "workbench")]
use sayuki_web::api::call as answer;
#[cfg(not(feature = "workbench"))]
use sayuki_web::api::report_call as answer;

/// A buffer of `len` bytes for the page to fill.
#[no_mangle]
pub extern "C" fn sayuki_alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()).cast::<u8>()
}

/// Gives back a buffer from `sayuki_alloc` or `sayuki_call`.
///
/// # Safety
///
/// `ptr` must come from one of them with this exact `len`, and must not be used
/// again.
#[no_mangle]
pub unsafe extern "C" fn sayuki_free(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)));
    }
}

/// Runs one call; see the module documentation for the buffers.
///
/// # Safety
///
/// Both buffers must come from `sayuki_alloc` with these lengths. They are freed
/// here.
#[no_mangle]
pub unsafe extern "C" fn sayuki_call(
    name: *mut u8,
    name_len: usize,
    request: *mut u8,
    request_len: usize,
) -> *mut u8 {
    let name = Box::from_raw(std::ptr::slice_from_raw_parts_mut(name, name_len));
    let request = Box::from_raw(std::ptr::slice_from_raw_parts_mut(request, request_len));
    let answer = match (std::str::from_utf8(&name), std::str::from_utf8(&request)) {
        (Ok(name), Ok(request)) => answer(name, request),
        _ => r#"{"error":"the request is not UTF-8"}"#.to_string(),
    };
    let mut bytes = Vec::with_capacity(4 + answer.len());
    bytes.extend_from_slice(&(answer.len() as u32).to_le_bytes());
    bytes.extend_from_slice(answer.as_bytes());
    Box::into_raw(bytes.into_boxed_slice()).cast::<u8>()
}
