//! Pages for SayukiClus: the offline isostat report, a job's `results/report.html`,
//! and `workbench.html`.
//!
//! Pages display; `sayuki-core` computes. This crate builds the single-file HTML
//! pages from core results and, from milestone M5 of the 1.0 overhaul, holds the
//! wasm bindings that let a page call core directly. It reads and writes no
//! files: the engine writes the page it returns. Like core, it must build for
//! `wasm32-unknown-unknown`.

pub mod api;
pub mod isostat_html;
pub mod job_report;
pub mod page_wasm;
pub mod workbench;

pub use isostat_html::{isostat_html, DEFAULT_HTML_MAX_MEMBERS};
pub use job_report::{job_report_html, JobReport};
pub use workbench::workbench_html;
