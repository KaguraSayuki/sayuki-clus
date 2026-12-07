//! Execution for SayukiClus: task files, external programs, schedulers, run state.
//!
//! Everything that reads task files, starts programs, or talks to Slurm/PBS lives
//! here. Chemistry that needs no process or file belongs in `sayuki-core`.
//!
//! `coordinates`, `generate`, `isostat`, `text_file`, `thermo`, and `xyz` share
//! their names with core modules: each re-exports the core module and adds the
//! file reading and writing core may not do, so callers import one module.

pub mod config;
pub mod coordinates;
pub mod doctor;
pub mod generate;
pub mod init;
pub mod isostat;
pub mod job;
pub mod project;
pub mod recipe;
pub mod run;
pub mod safe_write;
pub mod sample;
pub mod script;
pub mod text_file;
pub mod thermo;
pub mod xyz;

mod taskfile;
