//! Computation for SayukiClus: structure formats, isostat clustering,
//! thermochemistry, and generators.
//!
//! This crate is the part of SayukiClus that must also build for
//! `wasm32-unknown-unknown`, so that offline report pages can compute with the
//! same code (docs/v1-overhaul.zh.md, section 10.1). Its functions take text and
//! structures and return results: it opens no file, starts no process, reads no
//! environment or clock, and knows nothing about task files, schedulers, or
//! frame directories. Those belong to `sayuki-engine`, which reads the files and
//! passes their text in. Where a computation needs a file partway through, as
//! the generators do, it asks a trait the caller implements. `clippy.toml` in
//! this crate turns the file-system, process, environment, and clock calls into
//! lint errors, because a wasm build alone would not catch them: on
//! `wasm32-unknown-unknown` they compile and fail at run time.

// Unit tests may read fixtures and write scratch files. `cargo clippy
// --all-targets` lints the library twice, once without `cfg(test)`, so this
// allowance cannot hide a file call in shipped code.
#![cfg_attr(test, allow(clippy::disallowed_methods, clippy::disallowed_types))]

pub mod coordinates;
pub mod diagnose;
pub mod error;
pub mod evidence;
pub mod frame_list;
pub mod gate;
pub mod generate;
pub mod isostat;
pub mod json;
pub mod keep;
pub mod solvent;
pub mod text_file;
pub mod thermo;
pub mod topology;
pub mod xyz;

#[cfg(test)]
mod test_support;

pub use error::{Result, SayukiError};
