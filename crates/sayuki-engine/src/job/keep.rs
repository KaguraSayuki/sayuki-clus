//! Selection after a step: `sayuki_core::keep`, which the pages share through
//! wasm. The job model imports it from here, beside the other job modules.

pub use sayuki_core::keep::{relative_kcal, select_for_job, Candidate, KeepRules, Selection};
