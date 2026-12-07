//! The 1.0 job model (docs/v1-overhaul.zh.md, sections 6 and 7).
//!
//! A job is a directory with a `job.toml`, its structure file, and the hidden
//! `.sayuki/` that holds state and the calculations' work directories. This module
//! and its children replace the 0.4 project and stage files; until milestone M4
//! swaps the command set, they are reached through `sayukiclus job` and
//! `sayukiclus site`, and the 0.4 modules beside them are untouched.
//!
//! - `spec`: `job.toml`, presets, and everything checked before a program starts.
//! - `site`: `site.toml`, its lookup order, `site import` and `site export`.

pub mod site;
pub mod spec;
