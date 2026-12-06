//! Execution for SayukiClus: task files, external programs, schedulers, run state.
//!
//! Everything that reads task files, starts programs, or talks to Slurm/PBS lives
//! here. Chemistry that needs no process or file belongs in `sayuki-core`.

pub mod config;
pub mod doctor;
pub mod init;
pub mod project;
pub mod recipe;
pub mod run;
pub mod sample;
pub mod script;
pub mod thermo;

mod taskfile;
