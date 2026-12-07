//! The settings the menu changes in `job.toml` (docs/v1-overhaul.zh.md, section
//! 8.2): solvent, charge and multiplicity, the advance mode, a step's pilot, and a
//! step's method.
//!
//! Every change goes into the structured field that holds it, through `toml_edit`,
//! so a person's comments, order, and other fields stay as they wrote them; nothing
//! here rewrites template text. A change is checked before it is written: the new
//! text is read back as a whole job (`Job::from_text`), so the menu can never leave
//! a `job.toml` that `go` would refuse. The job's lock is held while it is written,
//! so a running `go` and a change never cross.
//!
//! What a change may touch depends on what has run, because the state records
//! results made with the old settings:
//!
//! - The molecule (solvent, charge, multiplicity) is fixed once any step has
//!   started. A changed molecule is a new job.
//! - A pilot only applies before its step's first batch.
//! - A method may change at any time: results that exist keep the method they ran
//!   with, and `retry` and later batches use the new one (section 7.5 suggests
//!   editing the method before a retry).
//! - The advance mode may change at any time; it only decides what happens after
//!   the next wrap-up.

use super::executor::{load_state, step_method};
use super::spec::{Advance, MethodChoice};
use super::state::JobLock;
use super::{read_job_text, Job, JOB_FILE};
use crate::safe_write::atomic_write;
use sayuki_core::evidence::{Program, Task};
use sayuki_core::solvent::find_solvent;
use sayuki_core::topology::is_transition_metal;
use sayuki_core::{Result, SayukiError};
use std::path::Path;
use toml_edit::{value, ArrayOfTables, DocumentMut, Item, Table};

/// One change to `job.toml`.
#[derive(Clone, Debug, PartialEq)]
pub enum Setting {
    /// A solvent name, or `None` for gas phase.
    Solvent(Option<String>),
    Charge(i32),
    Multiplicity(i32),
    Advance(Advance),
    /// Run the N lowest structures of a step first, or `None` to run them all.
    Pilot {
        step: String,
        count: Option<u32>,
    },
    /// A step's method as `job.toml` writes it (see `MethodChoice::parse`), or
    /// `None` for the program's default.
    Method {
        step: String,
        method: Option<String>,
    },
}

/// Applies one change and says what it did. Nothing is written when the change is
/// refused or would make a job that does not load.
pub fn change(dir: &Path, setting: &Setting) -> Result<String> {
    let _lock = JobLock::try_acquire(dir)?.ok_or_else(|| {
        SayukiError::new(format!(
            "a command is working on {}; change its settings once it ends",
            dir.display()
        ))
    })?;
    let job = Job::load(dir)?;
    let state = load_state(&job)?;
    let started = state.steps.len();
    let text = read_job_text(dir)?;
    let mut document = text
        .parse::<DocumentMut>()
        .map_err(|error| SayukiError::new(format!("{JOB_FILE}: {error}")))?;

    let refuse_molecule = |what: &str| -> Result<()> {
        match state.steps.first() {
            Some(first) => Err(SayukiError::new(format!(
                "step {} has run with this job's {what}, so it cannot change now; make a new job with `sayukiclus new`",
                first.name
            ))),
            None => Ok(()),
        }
    };
    let message = match setting {
        Setting::Solvent(solvent) => {
            refuse_molecule("solvent")?;
            let found = find_solvent(solvent.as_deref().unwrap_or(""))?;
            let molecule = table(&mut document, "molecule")?;
            match found {
                None => {
                    molecule.remove("solvent");
                    "Solvent: gas phase.".to_string()
                }
                Some(found) => {
                    molecule["solvent"] = value(found.name.to_ascii_lowercase());
                    format!("Solvent: {}.", found.name)
                }
            }
        }
        Setting::Charge(number) | Setting::Multiplicity(number) => {
            let name = if matches!(setting, Setting::Charge(_)) {
                "charge"
            } else {
                "multiplicity"
            };
            refuse_molecule(name)?;
            let first = &job.structures[0];
            let in_file = if name == "charge" {
                first.charge
            } else {
                first.multiplicity
            };
            if let Some(in_file) = in_file {
                if in_file != *number {
                    return Err(SayukiError::new(format!(
                        "{} says {name} {in_file}; change it in that file, which the job reads it from",
                        job.spec.structure
                    )));
                }
            }
            let molecule = table(&mut document, "molecule")?;
            if in_file.is_some() {
                molecule.remove(name);
            } else {
                molecule[name] = value(i64::from(*number));
            }
            format!("{}: {number}.", capitalize(name))
        }
        Setting::Advance(advance) => {
            let route = table(&mut document, "route")?;
            match advance {
                Advance::Review => {
                    route["advance"] = value("review");
                    "Advance: stop for review after every step.".to_string()
                }
                Advance::Auto => {
                    route["advance"] = value("auto");
                    "Advance: go on by itself while few structures are held.".to_string()
                }
            }
        }
        Setting::Pilot { step, count } => {
            let index = step_index(&job, step)?;
            if index < started {
                return Err(SayukiError::new(format!(
                    "step {step} has started, and a pilot only applies before a step's first batch"
                )));
            }
            let section = step_table(&mut document, step)?;
            match count {
                Some(count) => {
                    section["pilot"] = value(i64::from(*count));
                    format!("Step {step}: run the {count} lowest structures first, then stop.")
                }
                None => {
                    section.remove("pilot");
                    format!("Step {step}: no pilot.")
                }
            }
        }
        Setting::Method { step, method } => {
            let index = step_index(&job, step)?;
            let section = step_table(&mut document, step)?;
            let method = method
                .as_deref()
                .map(str::trim)
                .filter(|raw| !raw.is_empty());
            let described = match method {
                Some(raw) => {
                    section["method"] = value(raw);
                    describe_method(&MethodChoice::parse(Some(raw)))
                }
                None => {
                    section.remove("method");
                    "the program's default".to_string()
                }
            };
            let mut message = format!("Step {step}: method {described}.");
            if index < started {
                message.push_str(" Results that exist keep the method they ran with; `sayukiclus retry` and later batches use this one.");
            }
            message
        }
    };
    drop_empty_steps(&mut document);
    let new_text = document.to_string();
    Job::from_text(dir, &new_text, job.site.clone())
        .map_err(|error| SayukiError::new(format!("{JOB_FILE} was not changed: {error}")))?;
    atomic_write(&dir.join(JOB_FILE), new_text.as_bytes())?;
    Ok(message)
}

/// A job's settings as the menu shows them, read from the loaded job.
#[derive(Clone, Debug)]
pub struct Settings {
    pub structure: String,
    /// The solvent's name, or `None` for gas phase.
    pub solvent: Option<String>,
    pub charge: i32,
    pub multiplicity: i32,
    /// The structure file carries charge and multiplicity, so they change there.
    pub charge_in_file: bool,
    /// The first step that has run, which fixes the molecule settings.
    pub molecule_fixed_by: Option<String>,
    pub advance: Advance,
    pub steps: Vec<StepSettings>,
}

#[derive(Clone, Debug)]
pub struct StepSettings {
    pub name: String,
    pub program: Program,
    pub task: Task,
    pub started: bool,
    /// The method as `check` names it, or why it does not resolve.
    pub method: String,
    pub pilot: Option<usize>,
}

pub fn settings(job: &Job) -> Result<Settings> {
    let state = load_state(job)?;
    let first = &job.structures[0];
    let steps = job
        .spec
        .steps
        .iter()
        .enumerate()
        .map(|(index, step)| StepSettings {
            name: step.name.clone(),
            program: step.program,
            task: step.task,
            started: index < state.steps.len(),
            method: step_method(job, step)
                .map(|method| method.origin())
                .unwrap_or_else(|error| error.to_string()),
            pilot: step.pilot,
        })
        .collect();
    Ok(Settings {
        structure: job.spec.structure.clone(),
        solvent: job.spec.solvent.map(|solvent| solvent.name.to_string()),
        charge: job.charge,
        multiplicity: job.multiplicity,
        charge_in_file: first.charge.is_some() || first.multiplicity.is_some(),
        molecule_fixed_by: state.steps.first().map(|step| step.name.clone()),
        advance: job.spec.advance,
        steps,
    })
}

/// The methods a step may choose besides its program's default and typed
/// keywords: the site's methods for its program, then the structure file's own
/// route when it is that program's input. Each is a label and the value `method`
/// takes in `job.toml`.
pub fn method_options(job: &Job, step: &str) -> Result<Vec<(String, String)>> {
    let index = step_index(job, step)?;
    let program = job.spec.steps[index].program;
    let mut options = Vec::new();
    if matches!(program, Program::Crest | Program::Xtb) {
        return Ok(options);
    }
    for name in job.site.file.methods.keys() {
        if job
            .site
            .method(name)
            .is_ok_and(|method| method.program() == program)
        {
            options.push((format!("{name} (site)"), format!("site:{name}")));
        }
    }
    let lower = job.spec.structure.to_ascii_lowercase();
    let is_input = match program {
        Program::Gaussian => lower.ends_with(".gjf") || lower.ends_with(".com"),
        Program::Orca => lower.ends_with(".inp"),
        _ => false,
    };
    if is_input {
        options.push((
            format!("from {}", job.spec.structure),
            "from-input".to_string(),
        ));
    }
    Ok(options)
}

/// The distinct d- and f-block elements of a job's first structure, in order of
/// appearance. The menu suggests a pilot for a job with any (section 7.4) and
/// offers automatic advance only to a closed-shell job with none (section 7.3).
pub fn transition_metals(job: &Job) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for atom in &job.structures[0].atoms {
        if is_transition_metal(&atom.symbol) && !found.contains(&atom.symbol) {
            found.push(atom.symbol.clone());
        }
    }
    found
}

/// The first step that runs a calculation on each structure, where a pilot goes.
pub fn first_calculation_step(job: &Job) -> Option<String> {
    job.spec
        .steps
        .iter()
        .find(|step| step.task != Task::Sample)
        .map(|step| step.name.clone())
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// A method choice in words.
pub fn describe_method(choice: &MethodChoice) -> String {
    match choice {
        MethodChoice::Default => "the program's default".to_string(),
        MethodChoice::FromInput => "from the structure file".to_string(),
        MethodChoice::Site(name) => format!("{name} (site)"),
        MethodChoice::File(path) => format!("template {path}"),
        MethodChoice::Keywords(keywords) => keywords.clone(),
    }
}

fn step_index(job: &Job, step: &str) -> Result<usize> {
    job.spec
        .steps
        .iter()
        .position(|candidate| candidate.name == step)
        .ok_or_else(|| {
            SayukiError::new(format!(
                "this job's route has no step {step}; its steps are {}",
                job.spec
                    .steps
                    .iter()
                    .map(|step| step.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        })
}

// A top-level table, made when the file has none.
fn table<'a>(document: &'a mut DocumentMut, name: &str) -> Result<&'a mut Table> {
    if !document.contains_key(name) {
        document[name] = Item::Table(Table::new());
    }
    document[name]
        .as_table_mut()
        .ok_or_else(|| SayukiError::new(format!("{JOB_FILE}: {name} is not a table")))
}

// The `[[step]]` table that overrides `name`, appended when there is none.
fn step_table<'a>(document: &'a mut DocumentMut, name: &str) -> Result<&'a mut Table> {
    if !document.contains_key("step") {
        document["step"] = Item::ArrayOfTables(ArrayOfTables::new());
    }
    let steps = document["step"].as_array_of_tables_mut().ok_or_else(|| {
        SayukiError::new(format!("{JOB_FILE}: step is not a list of [[step]] tables"))
    })?;
    let found = steps
        .iter()
        .position(|table| table.get("name").and_then(Item::as_str) == Some(name));
    let index = match found {
        Some(index) => index,
        None => {
            let mut table = Table::new();
            table["name"] = value(name);
            steps.push(table);
            steps.len() - 1
        }
    };
    Ok(steps.get_mut(index).expect("index is in range"))
}

// A `[[step]]` left with only its name overrides nothing; it goes, and so does an
// empty list of them, so undoing a change leaves the file as it was.
fn drop_empty_steps(document: &mut DocumentMut) {
    let Some(steps) = document
        .get_mut("step")
        .and_then(Item::as_array_of_tables_mut)
    else {
        return;
    };
    steps.retain(|table| table.iter().any(|(key, _)| key != "name"));
    if steps.is_empty() {
        document.remove("step");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::site::Site;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    // Each test gets its own directory, and a job with no site file: `Job::load`
    // reads the site from SAYUKICLUS_HOME, which these tests do not set, so they
    // build the job through `from_text` where it matters.
    fn job_dir(name: &str, toml: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("sayuki-edit-{}-{stamp}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("water.xyz"),
            "3\nwater\nO 0 0 0.117\nH 0 0.757 -0.467\nH 0 -0.757 -0.467\n",
        )
        .unwrap();
        fs::write(dir.join(JOB_FILE), toml).unwrap();
        dir
    }

    const JOB: &str = "# my notes stay\nschema = 1\n\n[molecule]\nstructure = \"water.xyz\"\ncharge = 0  # checked by hand\nmultiplicity = 1\n\n[route]\npreset = \"standard\"\n";

    #[test]
    fn changes_keep_comments_and_undo_cleanly() {
        let dir = job_dir("undo", JOB);
        change(&dir, &Setting::Solvent(Some("water".to_string()))).unwrap();
        change(
            &dir,
            &Setting::Pilot {
                step: "dft".to_string(),
                count: Some(3),
            },
        )
        .unwrap();
        let message = change(
            &dir,
            &Setting::Method {
                step: "dft".to_string(),
                method: Some("B3LYP/6-31G(d)".to_string()),
            },
        )
        .unwrap();
        assert_eq!(message, "Step dft: method B3LYP/6-31G(d).");
        change(&dir, &Setting::Advance(Advance::Auto)).unwrap();
        let text = fs::read_to_string(dir.join(JOB_FILE)).unwrap();
        assert!(text.starts_with("# my notes stay\n"), "{text}");
        assert!(text.contains("charge = 0  # checked by hand\n"), "{text}");
        assert!(text.contains("solvent = \"water\"\n"), "{text}");
        assert!(
            text.contains("[[step]]\nname = \"dft\"\npilot = 3\nmethod = \"B3LYP/6-31G(d)\"\n"),
            "{text}"
        );
        assert!(text.contains("advance = \"auto\""), "{text}");
        let job = Job::from_text(&dir, &text, Site::default()).unwrap();
        assert_eq!(job.spec.step("dft").unwrap().pilot, Some(3));

        change(&dir, &Setting::Solvent(None)).unwrap();
        for step_change in [
            Setting::Pilot {
                step: "dft".to_string(),
                count: None,
            },
            Setting::Method {
                step: "dft".to_string(),
                method: None,
            },
        ] {
            change(&dir, &step_change).unwrap();
        }
        let text = fs::read_to_string(dir.join(JOB_FILE)).unwrap();
        assert!(!text.contains("[[step]]"), "{text}");
        assert!(!text.contains("solvent"), "{text}");
    }

    #[test]
    fn a_change_that_breaks_the_job_is_not_written() {
        let dir = job_dir("refuse", JOB);
        let before = fs::read_to_string(dir.join(JOB_FILE)).unwrap();
        let unknown = change(&dir, &Setting::Solvent(Some("unobtainium".to_string())));
        assert!(unknown.is_err());
        let sample_pilot = change(
            &dir,
            &Setting::Pilot {
                step: "sample".to_string(),
                count: Some(2),
            },
        )
        .unwrap_err()
        .to_string();
        assert!(
            sample_pilot.contains("job.toml was not changed"),
            "{sample_pilot}"
        );
        assert!(sample_pilot.contains("no pilot"), "{sample_pilot}");
        let missing = change(
            &dir,
            &Setting::Method {
                step: "opt".to_string(),
                method: Some("PBE0".to_string()),
            },
        )
        .unwrap_err()
        .to_string();
        assert!(
            missing.contains("its steps are sample, dft, sp"),
            "{missing}"
        );
        let multiplicity = change(&dir, &Setting::Multiplicity(0))
            .unwrap_err()
            .to_string();
        assert!(multiplicity.contains("at least 1"), "{multiplicity}");
        assert_eq!(fs::read_to_string(dir.join(JOB_FILE)).unwrap(), before);
    }

    #[test]
    fn a_charge_the_structure_file_carries_is_changed_there() {
        let dir = job_dir("gjf", "schema = 1\n[molecule]\nstructure = \"water.gjf\"\n");
        fs::write(
            dir.join("water.gjf"),
            "# HF/3-21G\n\nwater\n\n0 1\nO 0 0 0.117\nH 0 0.757 -0.467\nH 0 -0.757 -0.467\n\n",
        )
        .unwrap();
        let refused = change(&dir, &Setting::Charge(1)).unwrap_err().to_string();
        assert!(
            refused.contains("water.gjf says charge 0; change it in that file"),
            "{refused}"
        );
        // The value the file already has is no change, and job.toml stays without it.
        change(&dir, &Setting::Charge(0)).unwrap();
        let text = fs::read_to_string(dir.join(JOB_FILE)).unwrap();
        assert!(!text.contains("charge"), "{text}");
    }
}
