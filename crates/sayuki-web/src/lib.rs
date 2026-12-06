//! Pages for SayukiClus: the offline isostat report, later the workbench.
//!
//! Pages display; `sayuki-core` computes. This crate builds the single-file HTML
//! pages from core results and, from milestone M5 of the 1.0 overhaul, holds the
//! wasm bindings that let a page call core directly. It reads and writes no
//! files: the engine writes the page it returns. Like core, it must build for
//! `wasm32-unknown-unknown`.

pub mod isostat_html;

pub use isostat_html::{isostat_html, DEFAULT_HTML_MAX_MEMBERS};
