//! The 1.0 job model (docs/v1-overhaul.zh.md, sections 6 and 7).
//!
//! A job is a directory with a `job.toml`, its structure file, and the hidden
//! `.sayuki/` that holds state and the calculations' work directories. This module
//! and its children replaced the 0.4 project and stage files in milestone M4; the
//! top-level commands `new`, `go`, `status`, `results`, `retry`, `accept`, `drop`,
//! `stop`, `check`, and `site` reach them. The 0.4 `run`, `sample`, and `config`
//! modules beside them stay for `sayukiclus dev` and must not be used here.
//!
//! - `spec`: `job.toml`, presets, and everything checked before a program starts.
//! - `site`: `site.toml`, its lookup order, `site import` and `site export`.
//! - `state`: `.sayuki/state.json`, structure IDs, and the job lock.
//! - `method`: method templates and their placeholders.
//! - `program`: the adapters for CREST, xTB, Gaussian, and ORCA.
//! - `keep`: selection after a step, through isostat.
//! - `check`: the checks `check` prints and `go` runs first.
//! - `edit`: the few settings the menu changes in `job.toml`, comments kept.
//! - `migrate`: `dev migrate`, which turns a 0.4 project's definition into a
//!   `job.toml`, and the 0.4 menu's `defaults.toml` into `site.toml`.
//! - `executor`: `go` on this machine: batches, the wrap-up after each, and the
//!   advance. Slurm and PBS reuse the same wrap-up.
//! - `review`: a person's `retry`, `accept`, and `drop` on held structures.
//! - `report`: `status` and the summaries the other commands print.
//! - `results`: `results/`, rebuilt from the state after every wrap-up and review.
//! - `scheduler`: Slurm and PBS scripts, submission, and queue lookups.
//! - `probe`: `site init`'s test job, which checks the site on a compute node.

pub mod bundle;
pub mod check;
pub mod edit;
pub mod evidence_report;
pub mod executor;
pub mod keep;
pub mod method;
pub mod migrate;
pub mod probe;
pub mod program;
pub mod report;
pub mod results;
pub mod review;
pub mod scheduler;
pub mod site;
pub mod spec;
pub mod state;

use crate::safe_write::atomic_write;
use crate::text_file::read_user_text;
use sayuki_core::solvent::find_solvent;
use sayuki_core::xyz::Frame;
use sayuki_core::{Result, SayukiError};
use site::Site;
use spec::{preset_name, JobFile, JobSpec, Preset};
use std::fs;
use std::path::{Path, PathBuf};

pub const JOB_FILE: &str = "job.toml";

/// A job read from its directory, with the site settings it runs under.
#[derive(Clone)]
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
    /// Exports and manual decisions on an existing calculation use its recorded
    /// electronic state. Normally this borrows the loaded job. If the user
    /// changed the molecule since it ran, restore the recorded settings for this
    /// operation, including the solvent-dependent standard-state default.
    fn for_recorded_molecule(&self, state: &state::JobState) -> Result<std::borrow::Cow<'_, Self>> {
        use std::borrow::Cow;
        let Some(molecule) = &state.molecule else {
            return Ok(Cow::Borrowed(self));
        };
        let solvent = self.spec.solvent.map(|solvent| solvent.name);
        if self.charge == molecule.charge
            && self.multiplicity == molecule.multiplicity
            && solvent == molecule.solvent.as_deref()
            && self.spec.checks.protected_centers == molecule.protected_centers
        {
            return Ok(Cow::Borrowed(self));
        }
        let mut recorded = self.clone();
        recorded
            .spec
            .checks
            .protected_centers
            .clone_from(&molecule.protected_centers);
        recorded.charge = molecule.charge;
        recorded.multiplicity = molecule.multiplicity;
        if solvent != molecule.solvent.as_deref() {
            recorded.spec.solvent = find_solvent(molecule.solvent.as_deref().unwrap_or("gas"))?;
            let file = JobFile::parse(&read_job_text(&self.dir)?)?;
            recorded.spec.thermo = file.thermo_settings(recorded.spec.solvent.is_some())?;
        }
        Ok(Cow::Owned(recorded))
    }

    pub fn load(dir: &Path) -> Result<Self> {
        Self::load_with_site(dir, Site::load()?)
    }

    pub fn load_with_site(dir: &Path, site: Site) -> Result<Self> {
        Self::from_text(dir, &read_job_text(dir)?, site)
    }

    /// A job from the text of its `job.toml`, which need not be the file on disk:
    /// `edit` checks a change this way before it writes it.
    pub fn from_text(dir: &Path, text: &str, site: Site) -> Result<Self> {
        let file = JobFile::parse(text)?;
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
        for &center in &spec.checks.protected_centers {
            for (index, frame) in structures.iter().enumerate() {
                if let Some(problem) = sayuki_core::topology::stereo_problem(
                    &structures[0].atoms,
                    &frame.atoms,
                    center,
                    &spec.checks.bonds,
                ) {
                    return Err(SayukiError::new(format!(
                        "input frame {}: {problem}",
                        index + 1
                    )));
                }
            }
        }
        let first = stated_state(&spec.structure, &structures)?;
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

/// The text of a job's `job.toml`, decoded as a person may have saved it.
pub fn read_job_text(dir: &Path) -> Result<String> {
    let job_file = dir.join(JOB_FILE);
    if !job_file.is_file() {
        return Err(SayukiError::new(format!(
            "{} has no {JOB_FILE}; run this in a job directory or name one",
            dir.display()
        )));
    }
    Ok(read_user_text(&job_file)
        .map_err(|error| {
            SayukiError::new(format!("failed to read {}: {error}", job_file.display()))
        })?
        .text)
}

/// What `new` is given.
#[derive(Clone, Debug)]
pub struct NewJob {
    pub structure: PathBuf,
    /// The job directory; the structure file's name without its extension when not
    /// given.
    pub dir: Option<PathBuf>,
    pub preset: Preset,
    pub charge: Option<i32>,
    pub multiplicity: Option<i32>,
    pub solvent: Option<String>,
    pub force: bool,
}

// TOML basic strings: file names and solvent names need only these escapes.
fn toml_string(value: &str) -> String {
    let mut out = String::from("\"");
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// `new`: a job directory with a copy of the structure file and a `job.toml`
/// that names it. Charge and multiplicity are written only when the structure file
/// does not carry them, so they live in one place (section 6.2); an `.xyz` without
/// them gets 0 and 1, written out where a person sees them. The job is read back
/// before this returns, so a structure or setting that `go` would refuse fails here.
pub fn create_job(options: &NewJob) -> Result<Job> {
    if options.preset == Preset::Custom {
        return Err(SayukiError::new(
            "job new writes the quick or standard route; for a custom route, start from one of them and edit job.toml",
        ));
    }
    let structure = &options.structure;
    let file_name = structure
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .ok_or_else(|| SayukiError::new(format!("{} is not a file name", structure.display())))?;
    let text = read_user_text(structure)
        .map_err(|error| {
            SayukiError::new(format!("failed to read {}: {error}", structure.display()))
        })?
        .text;
    let frames = program::read_structures(structure, &text)?;
    if frames.is_empty() {
        return Err(SayukiError::new(format!(
            "{} holds no structure",
            structure.display()
        )));
    }
    let first = stated_state(&file_name, &frames)?;
    if let Some(solvent) = &options.solvent {
        find_solvent(solvent)?;
    }
    for (name, given, in_file) in [
        ("charge", options.charge, first.charge),
        ("multiplicity", options.multiplicity, first.multiplicity),
    ] {
        if let (Some(given), Some(in_file)) = (given, in_file) {
            if given != in_file {
                return Err(SayukiError::new(format!(
                    "--{name} {given} disagrees with {file_name}, which says {in_file}; edit the file or leave the option out"
                )));
            }
        }
    }

    let dir = match &options.dir {
        Some(dir) => dir.clone(),
        None => PathBuf::from(
            structure
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_else(|| "job".to_string()),
        ),
    };
    let job_file = dir.join(JOB_FILE);
    if job_file.exists() && !options.force {
        return Err(SayukiError::new(format!(
            "{} already exists; pass --force to replace it",
            job_file.display()
        )));
    }
    fs::create_dir_all(&dir)?;
    let copy = dir.join(&file_name);
    let same_file = match (copy.canonicalize(), structure.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if !same_file {
        if copy.exists() && !options.force && fs::read(&copy)? != fs::read(structure)? {
            return Err(SayukiError::new(format!(
                "{} already exists and differs from {}; pass --force to replace it",
                copy.display(),
                structure.display()
            )));
        }
        fs::copy(structure, &copy)?;
    }

    let mut toml = format!(
        "# SayukiClus job. `sayukiclus check` reads it back; `sayukiclus go` runs the next step.\nschema = 1\n\n[molecule]\nstructure = {}\n",
        toml_string(&file_name)
    );
    for (name, given, in_file, default) in [
        ("charge", options.charge, first.charge, 0),
        ("multiplicity", options.multiplicity, first.multiplicity, 1),
    ] {
        match (given, in_file) {
            (_, Some(_)) => toml.push_str(&format!("# {name} is read from {file_name}\n")),
            (Some(value), None) => toml.push_str(&format!("{name} = {value}\n")),
            (None, None) => toml.push_str(&format!(
                "{name} = {default}  # {file_name} does not say; check this\n"
            )),
        }
    }
    match &options.solvent {
        Some(solvent) => toml.push_str(&format!("solvent = {}\n", toml_string(solvent))),
        None => toml.push_str("# solvent = \"water\"  # gas phase while this is not set\n"),
    }
    toml.push_str(&format!(
        "\n[route]\npreset = {}  # quick: CREST, or xTB optimization of each structure of a file with several; standard: CREST, Gaussian opt+freq, ORCA single point\nadvance = \"review\"  # stop after every step until the next `sayukiclus go`; \"auto\" goes on while at most max_held (0.1) of a step's structures are held\n",
        toml_string(preset_name(options.preset))
    ));
    atomic_write(&job_file, toml.as_bytes())?;
    Job::load(&dir)
}

/// The charge and multiplicity a structure file states, from every frame that
/// states them. A job computes all its structures with one charge and
/// multiplicity, so frames that state different ones are refused, rather than
/// the first frame's being applied to all of them (issue #27).
struct StatedState {
    charge: Option<i32>,
    multiplicity: Option<i32>,
}

fn stated_state(file_name: &str, frames: &[sayuki_core::xyz::Frame]) -> Result<StatedState> {
    let mut stated = StatedState {
        charge: None,
        multiplicity: None,
    };
    let mut first_frame = [0usize; 2];
    for (index, frame) in frames.iter().enumerate() {
        for (slot, (name, value)) in [
            ("charge", frame.charge),
            ("multiplicity", frame.multiplicity),
        ]
        .into_iter()
        .enumerate()
        {
            let Some(value) = value else {
                continue;
            };
            let known = if slot == 0 {
                &mut stated.charge
            } else {
                &mut stated.multiplicity
            };
            match *known {
                None => {
                    *known = Some(value);
                    first_frame[slot] = index + 1;
                }
                Some(earlier) if earlier != value => {
                    return Err(SayukiError::new(format!(
                        "{file_name} gives frame {} {name} {earlier} and frame {} {name} {value}; a job computes all its structures with one charge and multiplicity, so give each state its own file",
                        first_frame[slot],
                        index + 1
                    )))
                }
                Some(_) => {}
            }
        }
    }
    Ok(stated)
}
