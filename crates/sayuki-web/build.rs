//! Puts the pages' wasm module into this crate (`page_wasm.rs`).
//!
//! The module is `crates/sayuki-wasm`, built for the browser by
//! `scripts/build-wasm.sh`. A native build reads it from `SAYUKI_WASM`, or from
//! where that script writes it, and a build without it gets an empty module: the
//! pages then say that their build cannot compute, and everything else works. The
//! release workflow builds the module first, so released binaries always carry it.
//!
//! A build for wasm itself, which is how the module is made, embeds nothing.

// A build script runs on the build machine, where reading files is its job; the
// crate's clippy.toml keeps them out of the library, which runs in the browser.
#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use std::env;
use std::fs;
use std::path::PathBuf;

const MODULE: &str = "wasm32-unknown-unknown/wasm/sayuki_wasm.wasm";

fn main() {
    println!("cargo:rerun-if-env-changed=SAYUKI_WASM");
    println!("cargo:rerun-if-env-changed=CARGO_TARGET_DIR");
    println!("cargo:rerun-if-changed=build.rs");
    let out =
        PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR")).join("sayuki.wasm");
    let for_wasm = env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32");
    let path = env::var_os("SAYUKI_WASM")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets it"));
            env::var_os("CARGO_TARGET_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| manifest.join("../../target"))
                .join(MODULE)
        });
    // Watching a file that does not exist would rerun this script, and rebuild
    // every crate above this one, on every build; build-wasm.sh touches this file
    // instead when it makes the module the first time.
    let bytes = if for_wasm {
        Vec::new()
    } else if path.is_file() {
        println!("cargo:rerun-if-changed={}", path.display());
        fs::read(&path).unwrap_or_default()
    } else {
        Vec::new()
    };
    fs::write(&out, bytes).expect("OUT_DIR is writable");
}
