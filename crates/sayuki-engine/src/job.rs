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
//! - `state`: `.sayuki/state.json`, structure IDs, and the job lock.
//! - `method`: method templates and their placeholders.
//! - `program`: the adapters for CREST, xTB, Gaussian, and ORCA.
//! - `keep`: selection after a step, through isostat.
//! - `executor`: `go` and `status` on this machine, with the wrap-up after each
//!   step. Slurm and PBS arrive in M3 and reuse the same wrap-up.

pub mod executor;
pub mod keep;
pub mod method;
pub mod program;
pub mod site;
pub mod spec;
pub mod state;

use crate::text_file::read_user_text;
use sayuki_core::xyz::Frame;
use sayuki_core::{Result, SayukiError};
use site::Site;
use spec::{JobFile, JobSpec};
use std::path::{Path, PathBuf};

pub const JOB_FILE: &str = "job.toml";

/// A job read from its directory, with the site settings it runs under.
pub struct Job {
    pub dir: PathBuf,
    pub name: String,
    pub spec: JobSpec,
    pub site: Site,
    /// The structures of the structure file.
    pub structures: Vec<Frame>,
    /// The structure file's text, for `method = "from-input"`.
    pub structure_text: String,
    pub charge: i32,
    pub multiplicity: i32,
}

impl Job {
    pub fn load(dir: &Path) -> Result<Self> {
        Self::load_with_site(dir, Site::load()?)
    }

    pub fn load_with_site(dir: &Path, site: Site) -> Result<Self> {
        let job_file = dir.join(JOB_FILE);
        if !job_file.is_file() {
            return Err(SayukiError::new(format!(
                "{} has no {JOB_FILE}; run this in a job directory or name one",
                dir.display()
            )));
        }
        let text = read_user_text(&job_file)
            .map_err(|error| {
                SayukiError::new(format!("failed to read {}: {error}", job_file.display()))
            })?
            .text;
        let file = JobFile::parse(&text)?;
        let structure_path = dir.join(file.molecule.structure.trim());
        let structure_text = read_user_text(&structure_path)
            .map_err(|error| {
                SayukiError::new(format!(
                    "job.toml: [molecule] structure {}: {error}",
                    structure_path.display()
                ))
            })?
            .text;
        let structures = program::read_structures(&structure_path, &structure_text)?;
        if structures.is_empty() {
            return Err(SayukiError::new(format!(
                "{} holds no structure",
                structure_path.display()
            )));
        }
        let spec = file.resolve(structures.len() > 1)?;
        let first = &structures[0];
        let resolve = |name: &str, from_toml: Option<i32>, from_file: Option<i32>| match (
            from_toml, from_file,
        ) {
            (Some(toml), Some(file)) if toml != file => Err(SayukiError::new(format!(
                "job.toml sets {name} {toml}, but {} says {file}; make them agree",
                spec.structure
            ))),
            (Some(value), _) | (None, Some(value)) => Ok(value),
            (None, None) => Err(SayukiError::new(format!(
                "job.toml: set {name} in [molecule]; {} does not say it",
                spec.structure
            ))),
        };
        let charge = resolve("charge", spec.charge, first.charge)?;
        let multiplicity = resolve("multiplicity", spec.multiplicity, first.multiplicity)?;
        if multiplicity < 1 {
            return Err(SayukiError::new("multiplicity must be at least 1"));
        }
        let name = dir
            .canonicalize()
            .ok()
            .and_then(|path| {
                path.file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| "job".to_string());
        Ok(Self {
            dir: dir.to_path_buf(),
            name,
            spec,
            site,
            structures,
            structure_text,
            charge,
            multiplicity,
        })
    }
}
