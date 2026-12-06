//! Computation for SayukiClus: structure formats, isostat clustering, generators.
//!
//! This crate is the part of SayukiClus that must also build for
//! `wasm32-unknown-unknown`, so that offline report pages can compute with the
//! same code (docs/v1-overhaul.zh.md, section 10.1). It starts no processes and
//! knows nothing about task files, schedulers, or frame directories; those
//! belong to `sayuki-engine`. Milestone M1 moves the file reading and writing
//! that some of these modules still do out to the engine.

pub mod coordinates;
pub mod error;
pub mod frame_list;
pub mod generate;
pub mod isostat;
pub mod json;
pub mod text_file;
pub mod xyz;

// Atomic file replacement for the writers that still live here. It moves to the
// engine together with them.
#[doc(hidden)]
pub mod safe_write;

pub use error::{Result, SayukiError};
