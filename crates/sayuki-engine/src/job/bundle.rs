//! `sayukiclus dev bundle`: one file a group member can send to the group's
//! maintainer when a job goes wrong (docs/v1-overhaul.zh.md, section 12).
//!
//! The archive holds what a maintainer asks for first, so no second round of
//! "send me the log" is needed:
//!
//! ```text
//! dopamine-bundle/
//!   README.txt          what this is, the version, platform, time, and what was left out
//!   status.txt          `status` as the job stands, without wrapping anything up
//!   check.txt           `check` of every step
//!   job.toml, the structure file, and the job directory's other small text files
//!   sayuki/state.json   the job's `.sayuki/`, renamed so a file browser shows it
//!   sayuki/<step>/<id>/ the work directory of every held structure, attempts too,
//!                       and of a running batch's calculations
//!   sayuki/jobs/        the scheduler scripts and their output
//!   results/methods.txt, results/summary.csv
//!   site/site.toml      the combined site settings, templates inline (`site export`)
//!   site/sources.txt    which site files were read
//!   site/probe.txt      `site probe`, and the newest probe's files under site/probe/
//! ```
//!
//! Whatever cannot be read becomes a line in README.txt instead of an error: the
//! bundle is wanted most when a `job.toml`, the state, or the site is broken, so
//! only a directory without `job.toml` or an unwritable output stops it.
//!
//! It changes nothing in the job: `status` is taken as it stands
//! (`report::status_as_is`), and the scheduler is asked only what `status` asks.
//! It follows no symbolic link, takes no file that looks binary (checkpoints,
//! wavefunction files), cuts a large text file to its head and tail, where a
//! program prints its input and its error, and stops adding files at
//! `MAX_TOTAL`, saying so. The archive holds paths, user names, host names, the
//! structures, and the site settings: it is for the maintainer, and the command
//! says so; a public issue needs them taken out first.

pub mod zip;

use super::check::check_job;
use super::probe;
use super::report::status_as_is;
use super::results::RESULTS_DIR;
use super::site::{site_text, Site};
use super::state::{JobState, STATE_DIR, STATE_FILE};
use super::{Job, JOB_FILE};
use crate::safe_write::atomic_write;
use sayuki_core::{Result, SayukiError};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use zip::ZipWriter;

/// The archive stops taking files at this size, so it can still go by mail or a
/// chat program.
pub const MAX_TOTAL: usize = 64 * 1024 * 1024;
/// A text file larger than this keeps its first `HEAD` and last `TAIL` bytes.
const LARGE_FILE: u64 = 1024 * 1024;
const HEAD: u64 = 128 * 1024;
const TAIL: u64 = 768 * 1024;
/// Work directories taken at most, held structures of the latest step first.
const MAX_CALCULATIONS: usize = 40;
/// A file in the job directory itself larger than this is not the job's.
const MAX_TOP_LEVEL: u64 = 1024 * 1024;
/// How deep the walk goes below a work directory or `.sayuki/jobs/`.
const MAX_DEPTH: usize = 3;
/// What `.sayuki/` is called inside the archive.
const STATE_IN_BUNDLE: &str = "sayuki";

/// What `bundle` wrote.
pub struct Bundled {
    pub path: PathBuf,
    pub files: usize,
    pub bytes: usize,
    /// Files left out or cut, and parts that could not be read; README.txt has
    /// them too.
    pub notes: Vec<String>,
}

/// Bundles the job in `dir` into `output`, or `<job>-bundle.zip` in the current
/// directory.
pub fn bundle(dir: &Path, output: Option<&Path>) -> Result<Bundled> {
    if !dir.join(JOB_FILE).is_file() {
        return Err(SayukiError::new(format!(
            "{} has no {JOB_FILE}; run this in a job directory or name one",
            dir.display()
        )));
    }
    let name = job_name(dir);
    let output = output
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(format!("{name}-bundle.zip")));
    let mut contents = Contents::new(&format!("{name}-bundle"));

    // The job directory's own small text files: job.toml, the structure file, and
    // whatever notes a person keeps there. Archives are skipped, so an earlier
    // bundle written here is not packed into the next.
    for path in sorted_entries(dir) {
        let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !is_regular_file(&path) || file_name.ends_with(".zip") {
            continue;
        }
        if fs::metadata(&path).map_or(0, |meta| meta.len()) > MAX_TOP_LEVEL {
            contents.note(format!("{file_name}: left out, larger than 1 MB"));
            continue;
        }
        contents.add_file(&path, file_name);
    }

    let state_dir = dir.join(STATE_DIR);
    contents.add_file(
        &state_dir.join(STATE_FILE),
        &format!("{STATE_IN_BUNDLE}/{STATE_FILE}"),
    );

    match Job::load(dir) {
        Ok(job) => {
            let text = status_as_is(&job).unwrap_or_else(|error| format!("status failed: {error}"));
            contents.add_text("status.txt", &text);
            let check = check_job(&job, 0..job.spec.steps.len());
            contents.add_text("check.txt", &check.text(false));
        }
        Err(error) => contents.note(format!("the job could not be read: {error}")),
    }

    match JobState::load(dir) {
        Ok(state) => {
            let calculations = calculations(&state);
            if calculations.len() > MAX_CALCULATIONS {
                contents.note(format!(
                    "{} of {} work directories taken, held structures of the latest step first",
                    MAX_CALCULATIONS,
                    calculations.len()
                ));
            }
            for workdir in calculations.iter().take(MAX_CALCULATIONS) {
                let Some(inside) = workdir.strip_prefix(&format!("{STATE_DIR}/")) else {
                    continue;
                };
                for attempt in with_attempts(&dir.join(workdir)) {
                    let suffix = attempt
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or_default()
                        .to_string();
                    let parent = Path::new(inside)
                        .parent()
                        .map(|parent| parent.to_string_lossy().replace('\\', "/"))
                        .unwrap_or_default();
                    contents.add_tree(&attempt, &format!("{STATE_IN_BUNDLE}/{parent}/{suffix}"), 0);
                }
            }
        }
        Err(error) => contents.note(format!("the state could not be read: {error}")),
    }
    contents.add_tree(
        &state_dir.join("jobs"),
        &format!("{STATE_IN_BUNDLE}/jobs"),
        0,
    );

    for file in ["methods.txt", "summary.csv"] {
        let path = dir.join(RESULTS_DIR).join(file);
        if path.exists() {
            contents.add_file(&path, &format!("{RESULTS_DIR}/{file}"));
        }
    }

    match Site::load() {
        Ok(site) => {
            contents.add_text(
                "site/sources.txt",
                &format!("{}\n", site.describe_sources()),
            );
            match site.self_contained().and_then(|file| site_text(&file)) {
                Ok(text) => contents.add_text("site/site.toml", &text),
                Err(error) => contents.note(format!(
                    "the site settings could not be written out: {error}"
                )),
            }
        }
        Err(error) => contents.note(format!("the site settings could not be read: {error}")),
    }
    match probe::report() {
        Ok(text) => contents.add_text("site/probe.txt", &text),
        Err(error) => contents.note(format!("the site probe could not be read: {error}")),
    }
    if let Some(latest) = probe::latest_dir() {
        contents.add_tree(&latest, "site/probe", 0);
    }

    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let readme = readme(dir, &contents.notes);
    let files = contents.entries.len() + 1;
    let mut archive = ZipWriter::new(seconds);
    archive.add(&format!("{}/README.txt", contents.root), readme.as_bytes())?;
    for (name, bytes) in &contents.entries {
        archive.add(&format!("{}/{name}", contents.root), bytes)?;
    }
    let bytes = archive.finish()?;
    atomic_write(&output, &bytes)?;
    Ok(Bundled {
        path: output,
        files,
        bytes: bytes.len(),
        notes: contents.notes,
    })
}

/// The files gathered so far, with their names inside the archive.
struct Contents {
    root: String,
    entries: Vec<(String, Vec<u8>)>,
    taken: BTreeSet<String>,
    total: usize,
    notes: Vec<String>,
}

impl Contents {
    fn new(root: &str) -> Self {
        Self {
            root: root.to_string(),
            entries: Vec::new(),
            taken: BTreeSet::new(),
            total: 0,
            notes: Vec::new(),
        }
    }

    fn note(&mut self, note: String) {
        self.notes.push(note);
    }

    fn add_text(&mut self, name: &str, text: &str) {
        self.push(name, text.as_bytes().to_vec());
    }

    fn push(&mut self, name: &str, bytes: Vec<u8>) {
        if !self.taken.insert(name.to_string()) {
            return;
        }
        if self.total + bytes.len() > MAX_TOTAL {
            self.note(format!(
                "{name}: left out, the bundle reached its size limit"
            ));
            return;
        }
        self.total += bytes.len();
        self.entries.push((name.to_string(), bytes));
    }

    fn add_file(&mut self, path: &Path, name: &str) {
        if !is_regular_file(path) {
            return;
        }
        match read_capped(path) {
            Ok(Taken::Text { bytes, cut }) => {
                if cut {
                    self.note(format!(
                        "{name}: cut to its first {} KB and last {} KB",
                        HEAD / 1024,
                        TAIL / 1024
                    ));
                }
                self.push(name, bytes);
            }
            Ok(Taken::Binary) => self.note(format!("{name}: left out, not a text file")),
            Err(error) => self.note(format!("{name}: could not be read: {error}")),
        }
    }

    /// Every regular file below `dir`, to `MAX_DEPTH`, in name order.
    fn add_tree(&mut self, dir: &Path, name: &str, depth: usize) {
        if depth > MAX_DEPTH || !is_directory(dir) {
            return;
        }
        for path in sorted_entries(dir) {
            let Some(file_name) = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
            else {
                continue;
            };
            let inside = format!("{name}/{file_name}");
            if is_directory(&path) {
                self.add_tree(&path, &inside, depth + 1);
            } else {
                self.add_file(&path, &inside);
            }
        }
    }
}

enum Taken {
    Text { bytes: Vec<u8>, cut: bool },
    Binary,
}

// A file is text when its first 8 KB hold no NUL byte, the test `git` and `grep`
// use. Gaussian checkpoints and ORCA's .gbw fail it; logs, inputs, and scripts
// pass, in any encoding.
fn read_capped(path: &Path) -> Result<Taken> {
    let mut file = File::open(path)?;
    let length = file.metadata()?.len();
    let mut start = vec![0u8; length.min(8192) as usize];
    file.read_exact(&mut start)?;
    if start.contains(&0) {
        return Ok(Taken::Binary);
    }
    file.seek(SeekFrom::Start(0))?;
    if length <= LARGE_FILE {
        let mut bytes = Vec::with_capacity(length as usize);
        file.read_to_end(&mut bytes)?;
        return Ok(Taken::Text { bytes, cut: false });
    }
    let mut bytes = vec![0u8; HEAD as usize];
    file.read_exact(&mut bytes)?;
    bytes.extend_from_slice(
        format!(
            "\n[... {} bytes left out by sayukiclus dev bundle ...]\n",
            length - HEAD - TAIL
        )
        .as_bytes(),
    );
    file.seek(SeekFrom::Start(length - TAIL))?;
    let mut tail = Vec::with_capacity(TAIL as usize);
    file.read_to_end(&mut tail)?;
    bytes.extend_from_slice(&tail);
    Ok(Taken::Text { bytes, cut: true })
}

// The work directories worth a maintainer's look, most useful first: in each
// step from the latest back, the structures the gate held and no person has
// settled, then the calculations of a batch still running. The state reads only
// work directories of the form SayukiClus makes (`state::check_names`), so each
// is a path inside the job.
fn calculations(state: &JobState) -> Vec<String> {
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    let mut take = |workdir: &str, found: &mut Vec<String>| {
        if seen.insert(workdir.to_string()) {
            found.push(workdir.to_string());
        }
    };
    for step in state.steps.iter().rev() {
        for unit in step.units.values().chain(step.results.values()) {
            if unit.is_held() {
                take(&unit.workdir, &mut found);
            }
        }
        if let Some(batch) = &step.running {
            for id in &batch.ids {
                take(&format!("{STATE_DIR}/{}/{id}", step.name), &mut found);
            }
        }
    }
    found
}

// A work directory and its earlier attempts, `<id>.attemptN`, which `retry` keeps
// beside it.
fn with_attempts(workdir: &Path) -> Vec<PathBuf> {
    let mut found = vec![workdir.to_path_buf()];
    let (Some(parent), Some(id)) = (
        workdir.parent(),
        workdir.file_name().and_then(|id| id.to_str()),
    ) else {
        return found;
    };
    let prefix = format!("{id}.attempt");
    found.extend(sorted_entries(parent).into_iter().filter(|path| {
        path.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with(&prefix))
    }));
    found
}

fn readme(dir: &Path, notes: &[String]) -> String {
    let shown = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let variable = |name: &str| std::env::var(name).unwrap_or_else(|_| "not set".to_string());
    let mut text = format!(
        "A SayukiClus troubleshooting bundle, written by `sayukiclus dev bundle`.\n\n\
         sayukiclus {}\n\
         platform: {} {}\n\
         job: {}\n\
         SAYUKICLUS_HOME: {}\n\
         SAYUKICLUS_SITE: {}\n\n\
         status.txt and check.txt are what those commands printed, taken without\n\
         changing the job. sayuki/ is the job's .sayuki/: state.json, the work\n\
         directory of every held structure and of a running batch, and jobs/, the\n\
         scheduler scripts and their output. site/ holds the combined site settings\n\
         and the last site probe.\n\n\
         This bundle holds paths, user names, host names, the structures, and the\n\
         site settings. It is meant for your group's maintainer; take them out\n\
         before posting any of it publicly.\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        shown.display(),
        variable("SAYUKICLUS_HOME"),
        variable("SAYUKICLUS_SITE"),
    );
    if !notes.is_empty() {
        text.push_str("\nLeft out or cut:\n");
        for note in notes {
            text.push_str(&format!("- {note}\n"));
        }
    }
    text
}

fn job_name(dir: &Path) -> String {
    fs::canonicalize(dir)
        .ok()
        .and_then(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "job".to_string())
}

fn sorted_entries(dir: &Path) -> Vec<PathBuf> {
    let mut paths = fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok().map(|entry| entry.path()))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    paths.sort();
    paths
}

// Neither follows a symbolic link: a link in a work directory could point at any
// file of the user's, and the bundle leaves the machine.
fn is_regular_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_file())
}

fn is_directory(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_dir())
}
