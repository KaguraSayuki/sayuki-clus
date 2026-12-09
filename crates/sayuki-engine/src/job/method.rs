//! Method templates: how a step's method becomes a program's input
//! (docs/v1-overhaul.zh.md, section 6.2, decision D6).
//!
//! The method is the person's: a template from the site, a template file, the
//! route of the uploaded `.gjf`, or a line of keywords. SayukiClus fills in only
//! the geometry, charge and multiplicity, solvent, and resources, through
//! placeholders, and never edits the template file itself:
//!
//! - `{charge}`, `{multiplicity}`, `{coordinates}` (one `El x y z` line per atom)
//! - `{nproc}`, `{mem}` (Gaussian, `6144MB` of 8 GB), `{maxcore}` (ORCA, MB per core)
//! - `{solvent}`: `SCRF=(IEFPCM,Solvent=Dichloromethane)` for Gaussian,
//!   `CPCM(CH2Cl2)` for ORCA, nothing in the gas phase
//! - `{title}`: job, step, and structure, for the Gaussian title line
//!
//! An unknown `{name}` is an error, so a misspelled placeholder never reaches a
//! program. A template that sets no core count or memory gets them from the site:
//! `%NProcShared`/`%Mem` lines for Gaussian, `%pal`/`%maxcore` for ORCA.
//!
//! The step's kind must match what the template asks the program to do: an `opt`
//! step whose route has no `Opt` would never print a converged line, and a
//! single point with `Opt` would change the geometry it is meant to price.
//! `check_job_keywords` reports that before anything runs.

mod orca;
pub use orca::{
    gpu_note, gpu_problem, gxtb_note, moist_conflict, moist_double, moist_solvent, pal_keyword,
};

use super::site::{Site, SiteMethod};
use super::spec::{MethodChoice, Step};
use crate::text_file::read_user_text;
use sayuki_core::evidence::{Program, Task};
use sayuki_core::solvent::Solvent;
use sayuki_core::xyz::Atom;
use sayuki_core::{Result, SayukiError};
use std::path::Path;

/// The built-in methods, the ones the 0.4 standard project used: PBE0-D3(BJ)/
/// 6-31G(d,p) with an ultrafine grid for the Gaussian optimization and
/// frequencies, and wB97M-V/def2-TZVPP for the ORCA single point.
pub const BUILTIN_GAUSSIAN: &str = "PBE1PBE/6-31G(d,p) EmpiricalDispersion=GD3BJ Int=UltraFine";
pub const BUILTIN_ORCA: &str = "wB97M-V def2-TZVPP TightSCF";
pub const BUILTIN_XTB: &str = "gfn2";

/// A method, resolved and ready to fill in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Method {
    /// Gaussian or ORCA input with placeholders.
    Template { text: String, origin: String },
    /// A GFN level for xTB or CREST.
    Level(String),
}

impl Method {
    pub fn origin(&self) -> String {
        match self {
            Self::Template { origin, .. } => origin.clone(),
            Self::Level(level) => level.clone(),
        }
    }
}

/// What a template is filled with.
pub struct Fill<'a> {
    pub charge: i32,
    pub multiplicity: i32,
    pub atoms: &'a [Atom],
    pub solvent: Option<&'static Solvent>,
    pub cores: u32,
    pub memory_gb: u32,
    pub title: &'a str,
}

/// Resolves a step's method. `structure_file` and `structure_text` are the job's
/// uploaded structure, for `from-input`.
pub fn resolve_method(
    step: &Step,
    site: &Site,
    job_dir: &Path,
    structure_file: &str,
    structure_text: Option<&str>,
    solvent: Option<&'static Solvent>,
) -> Result<Method> {
    let context = |message: String| SayukiError::new(format!("step {}: {message}", step.name));
    let lower = structure_file.to_ascii_lowercase();
    let input_program = if lower.ends_with(".gjf") || lower.ends_with(".com") {
        Some(Program::Gaussian)
    } else if lower.ends_with(".inp") {
        Some(Program::Orca)
    } else {
        None
    };
    let program = step.program;
    if matches!(program, Program::Crest | Program::Xtb) {
        let level = match &step.method {
            MethodChoice::Default => BUILTIN_XTB.to_string(),
            MethodChoice::Keywords(level) => level.trim().to_ascii_lowercase(),
            MethodChoice::Site(_) => {
                return Err(context(format!(
                    "{} takes a method name such as gfn2, not a site method",
                    program.name()
                )))
            }
            MethodChoice::FromInput | MethodChoice::File(_) => unreachable!("refused by spec"),
        };
        let allowed: &[&str] = match program {
            Program::Crest => &["gfn2", "gfn1", "gfnff", "gfn2//gfnff"],
            _ => &["gfn2", "gfn1", "gfn0", "gfnff"],
        };
        if !allowed.contains(&level.as_str()) {
            return Err(context(format!(
                "{} method {level} is not one of {}",
                program.name(),
                allowed.join(", ")
            )));
        }
        return Ok(Method::Level(level));
    }

    let from_keywords = |keywords: &str, origin: String| Method::Template {
        text: keywords_template(program, step.task, keywords, solvent),
        origin,
    };
    let from_site = |name: &str| -> Result<Method> {
        match site
            .method(name)
            .map_err(|error| context(error.to_string()))?
        {
            SiteMethod::Template {
                program: wanted,
                text,
            } => {
                if wanted != program {
                    return Err(context(format!(
                        "site method {name} is a {} template, but the step runs {}",
                        wanted.label(),
                        program.label()
                    )));
                }
                Ok(Method::Template {
                    text,
                    origin: format!("site:{name}"),
                })
            }
            SiteMethod::Keywords {
                program: wanted,
                keywords,
            } => {
                if wanted != program {
                    return Err(context(format!(
                        "site method {name} is for {}, but the step runs {}",
                        wanted.label(),
                        program.label()
                    )));
                }
                Ok(from_keywords(&keywords, format!("site:{name}")))
            }
        }
    };
    let from_input = || -> Result<Method> {
        if input_program != Some(program) {
            return Err(context(format!(
                "method = \"from-input\" needs a {} structure file, but the job's is {structure_file}",
                match program {
                    Program::Gaussian => ".gjf",
                    _ => ".inp",
                }
            )));
        }
        let text =
            structure_text.ok_or_else(|| context("the structure file was not read".to_string()))?;
        let template = match program {
            Program::Gaussian => gaussian_template_from_input(text),
            _ => orca_template_from_input(text),
        }
        .map_err(|error| context(format!("{structure_file}: {error}")))?;
        Ok(Method::Template {
            text: template,
            origin: format!("from-input ({structure_file})"),
        })
    };

    match &step.method {
        MethodChoice::FromInput => from_input(),
        MethodChoice::Site(name) => from_site(name),
        MethodChoice::File(path) => {
            let full = job_dir.join(path);
            let text = read_user_text(&full)
                .map(|decoded| decoded.text)
                .map_err(|error| {
                    context(format!(
                        "failed to read method template {}: {error}",
                        full.display()
                    ))
                })?;
            Ok(Method::Template {
                text,
                origin: path.clone(),
            })
        }
        MethodChoice::Keywords(keywords) => Ok(from_keywords(keywords, keywords.clone())),
        MethodChoice::Default => {
            if program == Program::Gaussian && input_program == Some(Program::Gaussian) {
                if let Some(text) = structure_text {
                    if gaussian_route(text).is_some() {
                        return from_input();
                    }
                }
            }
            if let Some(name) = site.default_method(program) {
                return from_site(name);
            }
            let builtin = match program {
                Program::Gaussian => BUILTIN_GAUSSIAN,
                _ => BUILTIN_ORCA,
            };
            Ok(from_keywords(builtin, format!("built-in {builtin}")))
        }
    }
}

fn gaussian_job_keywords(task: Task) -> &'static str {
    match task {
        Task::Opt => "Opt",
        Task::Optfreq => "Opt Freq",
        Task::Freq => "Freq",
        Task::Sp | Task::Sample => "",
    }
}

pub(super) fn keywords_template(
    program: Program,
    task: Task,
    keywords: &str,
    solvent: Option<&'static Solvent>,
) -> String {
    let job = gaussian_job_keywords(task);
    match program {
        Program::Gaussian => {
            let mut route = format!("#P {}", keywords.trim());
            if !job.is_empty() {
                route.push(' ');
                route.push_str(job);
            }
            route.push_str(" {solvent}");
            format!(
                "%NProcShared={{nproc}}\n%Mem={{mem}}\n{}\n\n{{title}}\n\n{{charge}} {{multiplicity}}\n{{coordinates}}\n\n",
                route.trim_end()
            )
        }
        _ => {
            let mut bang = format!("! {}", keywords.trim());
            if !job.is_empty() {
                bang.push(' ');
                bang.push_str(job);
            }
            // SMD needs a block; `{solvent}` on the ! line gives CPCM only. The
            // built-in single point follows the 0.4 project and uses SMD.
            let block = solvent.map_or_else(String::new, |solvent| {
                format!(
                    "%cpcm\n  smd true\n  SMDsolvent \"{}\"\nend\n",
                    solvent.orca
                )
            });
            format!(
                "{bang}\n%pal nprocs {{nproc}} end\n%maxcore {{maxcore}}\n{block}* xyz {{charge}} {{multiplicity}}\n{{coordinates}}\n*\n"
            )
        }
    }
}

/// The route section of a `.gjf`: the lines from the first `#` line to the next
/// blank line, joined.
pub fn gaussian_route(text: &str) -> Option<String> {
    let lines = text.lines().map(str::trim).collect::<Vec<_>>();
    let start = lines.iter().position(|line| line.starts_with('#'))?;
    let route = lines[start..]
        .iter()
        .take_while(|line| !line.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
    Some(route)
}

// A `.gjf` becomes a template by keeping its route and everything after the
// coordinates (basis sets, ECPs, ModRedundant lines), and replacing the Link 0
// lines, title, charge, multiplicity, and coordinates with placeholders. Link 0
// lines are dropped because cores, memory, and checkpoint files are the site's.
fn gaussian_template_from_input(text: &str) -> Result<String> {
    if text.to_ascii_lowercase().contains("--link1--") {
        return Err(SayukiError::new(
            "has several jobs (--Link1--); from-input reads one job, so write the method as a template file",
        ));
    }
    let lines = text.lines().map(|line| line.trim_end()).collect::<Vec<_>>();
    let start = lines
        .iter()
        .position(|line| line.trim_start().starts_with('#'))
        .ok_or_else(|| SayukiError::new("has no route line starting with #"))?;
    let mut sections = Vec::new();
    let mut current = Vec::new();
    for line in &lines[start..] {
        if line.trim().is_empty() {
            if !current.is_empty() {
                sections.push(std::mem::take(&mut current));
            }
            continue;
        }
        current.push(*line);
    }
    if !current.is_empty() {
        sections.push(current);
    }
    // route, title, molecule, then any further input.
    if sections.len() < 3 {
        return Err(SayukiError::new(
            "needs a route, a title, and a charge, multiplicity, and coordinates section",
        ));
    }
    let mut template = String::from("%NProcShared={nproc}\n%Mem={mem}\n");
    template.push_str(&sections[0].join("\n"));
    template.push_str("\n\n{title}\n\n{charge} {multiplicity}\n{coordinates}\n\n");
    for section in &sections[3..] {
        template.push_str(&section.join("\n"));
        template.push_str("\n\n");
    }
    Ok(template)
}

/// Method settings outside the route line(s). Both the rendered template and
/// the retained input of an older pilot go through this reader. Leave geometry,
/// title and per-job resources out so different conformers remain comparable.
pub(super) fn input_details(program: Program, input: &str) -> String {
    let mut details = Vec::new();
    let mut lines = input.lines().map(str::trim);
    match program {
        Program::Gaussian => {
            // Link 0 may supply scientific inputs, e.g. an old checkpoint.
            for line in lines.by_ref() {
                if line.starts_with('#') {
                    break;
                }
                let lower = line.to_ascii_lowercase();
                if line.starts_with('%')
                    && !["%nproc", "%mem", "%cpu"]
                        .iter()
                        .any(|key| lower.starts_with(key))
                {
                    details.push(line);
                }
            }
            // End of route, title, and molecule. Preserve the remaining sections,
            // including Gen/GenECP basis definitions and solvent parameters.
            for _ in 0..3 {
                lines
                    .by_ref()
                    .take_while(|line| !line.is_empty())
                    .for_each(drop);
            }
            details.extend(lines);
        }
        Program::Orca => {
            while let Some(line) = lines.next() {
                let lower = line.to_ascii_lowercase();
                if line.starts_with('!') || lower.starts_with("%maxcore") {
                    continue;
                }
                if lower.starts_with("%pal") {
                    if !lower.split_whitespace().any(|word| word == "end") {
                        lines
                            .by_ref()
                            .take_while(|line| !line.eq_ignore_ascii_case("end"))
                            .for_each(drop);
                    }
                    continue;
                }
                if line.starts_with('*') && !lower.contains("file") {
                    lines
                        .by_ref()
                        .take_while(|line| *line != "*")
                        .for_each(drop);
                    continue;
                }
                // A %coords block can embed Cartesian rows instead of * xyz.
                if lower == "coords" {
                    details.push(line);
                    lines
                        .by_ref()
                        .take_while(|line| !line.eq_ignore_ascii_case("end"))
                        .for_each(drop);
                    details.push("end");
                    continue;
                }
                details.push(line);
            }
        }
        _ => {}
    }
    details.join("\n").trim().to_string()
}

// An `.inp` becomes a template by keeping its ! lines and % blocks, except the
// %pal and %maxcore that belong to the site, and replacing its coordinates with
// placeholders. A `PALn` word on a ! line is a process count too, and goes with
// %pal (`orca::is_pal`); a ! line left with no keyword goes as well.
fn orca_template_from_input(text: &str) -> Result<String> {
    let mut kept = Vec::new();
    let mut lines = text.lines().peekable();
    let mut saw_coordinates = false;
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with('*') {
            saw_coordinates = true;
            if lower.contains("xyzfile") {
                continue;
            }
            for inner in lines.by_ref() {
                if inner.trim() == "*" {
                    break;
                }
            }
            continue;
        }
        if lower.starts_with("%maxcore") {
            continue;
        }
        if lower.starts_with("%pal") {
            if !lower.split_whitespace().any(|word| word == "end") {
                for inner in lines.by_ref() {
                    if inner.trim().eq_ignore_ascii_case("end") {
                        break;
                    }
                }
            }
            continue;
        }
        if let Some(keywords) = trimmed.strip_prefix('!') {
            let (code, comment) = match keywords.split_once('#') {
                Some((code, comment)) => (code, Some(comment)),
                None => (keywords, None),
            };
            if code.split_whitespace().any(orca::is_pal) {
                let words = code
                    .split_whitespace()
                    .filter(|word| !orca::is_pal(word))
                    .collect::<Vec<_>>();
                if !words.is_empty() {
                    let mut line = format!("! {}", words.join(" "));
                    if let Some(comment) = comment {
                        line.push_str(" #");
                        line.push_str(comment);
                    }
                    kept.push(std::borrow::Cow::Owned(line));
                }
                continue;
            }
        }
        kept.push(std::borrow::Cow::Borrowed(line.trim_end()));
    }
    if !saw_coordinates {
        return Err(SayukiError::new("has no coordinate block starting with *"));
    }
    if !kept.iter().any(|line| line.trim_start().starts_with('!')) {
        return Err(SayukiError::new("has no ! keyword line"));
    }
    let mut template = kept.join("\n").trim_end().to_string();
    template.push_str("\n%pal nprocs {nproc} end\n%maxcore {maxcore}\n* xyz {charge} {multiplicity}\n{coordinates}\n*\n");
    Ok(template)
}

fn words(text: &str) -> Vec<String> {
    text.split(|ch: char| ch.is_whitespace() || ch == '=' || ch == '(' || ch == ')' || ch == ',')
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

/// Checks that the template asks the program for what the step's kind needs.
pub fn check_job_keywords(program: Program, task: Task, text: &str) -> Result<()> {
    let (optimizes, frequencies, label) = match program {
        Program::Gaussian => {
            let route = gaussian_route(text).ok_or_else(|| {
                SayukiError::new("the Gaussian template has no route line starting with #")
            })?;
            // The route is split at the separators so `Opt=(CalcFC)`, `opt(ts)`,
            // and `Freq=NoRaman` count, and words such as `optcyc` do not.
            let route_words = words(&route.replace('/', " "));
            (
                route_words.iter().any(|word| word == "opt"),
                route_words.iter().any(|word| word == "freq"),
                "route",
            )
        }
        Program::Orca => {
            let bang = text
                .lines()
                .map(str::trim)
                .filter(|line| line.starts_with('!'))
                .map(|line| line.trim_start_matches('!'))
                .collect::<Vec<_>>()
                .join(" ");
            let bang_words = words(&bang);
            (
                // Opt, TightOpt, LooseOpt, VeryTightOpt, COpt, ZOpt, OptTS; not
                // ExtOpt, which only selects an external program.
                bang_words.iter().any(|word| {
                    (word.ends_with("opt") || word.starts_with("opt")) && word != "extopt"
                }),
                bang_words
                    .iter()
                    .any(|word| matches!(word.as_str(), "freq" | "numfreq" | "anfreq")),
                "! line",
            )
        }
        _ => return Ok(()),
    };
    let wants_opt = task.optimizes();
    let wants_freq = task.has_frequencies();
    let mut problems = Vec::new();
    if wants_opt && !optimizes {
        problems.push("has no Opt");
    }
    if !wants_opt && optimizes {
        problems.push("has Opt");
    }
    if wants_freq && !frequencies {
        problems.push("has no Freq");
    }
    if !wants_freq && frequencies {
        problems.push("has Freq");
    }
    if problems.is_empty() {
        return Ok(());
    }
    Err(SayukiError::new(format!(
        "the {} {label} {}, but the step is kind = \"{}\"; change the template or the step's kind",
        program.label(),
        problems.join(" and "),
        task.name()
    )))
}

/// A method written as a paper writes it, which the program refuses, with what to
/// write instead. Both cases were seen when agents wrote methods for the rc.1
/// validation, and both stopped the real programs before the first SCF cycle:
/// Gaussian 16 C.02 ended `B3LYP/def2-SVP` with QPErr, because its def2 basis
/// sets are named without the hyphen (`Def2SVP`), and ORCA 6.1.1 refused
/// `B3LYP-D3(BJ)/def2-TZVP`, whose `D3(BJ)` is no ORCA keyword. `D3(BJ)` is
/// refused in either program; ORCA's own def2 names keep their hyphen, and its
/// functionals with built-in dispersion (`wB97M-D3BJ`) are left alone. Only the
/// words that reach the program are read: Gaussian's route and ORCA's `!` lines.
pub fn paper_notation(program: Program, text: &str) -> Option<String> {
    let keywords = match program {
        Program::Gaussian => gaussian_route(text)?,
        Program::Orca => text
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with('!'))
            .map(|line| line.trim_start_matches('!'))
            .collect::<Vec<_>>()
            .join(" "),
        _ => return None,
    };
    if keywords.to_ascii_lowercase().contains("d3(bj)") {
        return Some(match program {
            Program::Gaussian => "writes D3(BJ), which Gaussian does not read; write EmpiricalDispersion=GD3BJ, as in B3LYP/Def2SVP EmpiricalDispersion=GD3BJ".to_string(),
            _ => "writes D3(BJ), which ORCA does not read; write D3BJ as a word of its own, as in B3LYP D3BJ def2-TZVP".to_string(),
        });
    }
    if program == Program::Gaussian {
        let basis = keywords
            .split(|ch: char| ch.is_whitespace() || ch == '/')
            .find(|word| word.to_ascii_lowercase().starts_with("def2-"))?;
        return Some(format!(
            "writes {basis}, which Gaussian stops on with QPErr; Gaussian names def2 basis sets without the hyphen, so write Def2{}",
            &basis[5..]
        ));
    }
    None
}

/// Fills a template. Gaussian and ORCA templates without core or memory lines get
/// them here.
/// The charge and multiplicity a rendered input asks the program for, where it
/// writes them: ORCA's `* xyz C M` line (or `xyzfile`, `int`, `gzmt`, `pdbfile`) or
/// `Charge` and `Mult` in a `%coords` block, and Gaussian's first line after the
/// route and title sections. `None` when the input does not say in a form read
/// here. `check` compares it with the job's, because a template that writes
/// numbers where `{charge} {multiplicity}` belong would compute another species
/// than the job records (issue #28).
pub fn rendered_state(program: Program, input: &str) -> Option<(i32, i32)> {
    let pair = |words: &mut dyn Iterator<Item = &str>| -> Option<(i32, i32)> {
        let charge = words.next()?.parse().ok()?;
        let multiplicity = words.next()?.parse().ok()?;
        Some((charge, multiplicity))
    };
    match program {
        Program::Orca => {
            let mut coords = (None, None);
            let mut in_coords = false;
            for line in input.lines() {
                let line = line.trim();
                let lower = line.to_ascii_lowercase();
                if let Some(rest) = lower.strip_prefix('*') {
                    let mut words = rest.split_whitespace();
                    if let Some(kind) = words.next() {
                        if ["xyz", "xyzfile", "int", "internal", "gzmt", "pdbfile"].contains(&kind)
                        {
                            return pair(&mut words);
                        }
                    }
                } else if lower.starts_with("%coords") {
                    in_coords = true;
                } else if in_coords {
                    let mut words = lower.split_whitespace();
                    match words.next() {
                        Some("charge") => coords.0 = words.next().and_then(|w| w.parse().ok()),
                        Some("mult") => coords.1 = words.next().and_then(|w| w.parse().ok()),
                        Some("end") if coords.0.is_some() || coords.1.is_some() => break,
                        _ => {}
                    }
                }
            }
            coords.0.zip(coords.1)
        }
        Program::Gaussian => {
            // Link 0 lines, the route (from its `#` line to a blank line), the
            // title (to a blank line), then the charge and multiplicity.
            let mut lines = input
                .lines()
                .map(str::trim)
                .skip_while(|line| !line.starts_with('#'));
            lines
                .by_ref()
                .take_while(|line| !line.is_empty())
                .for_each(drop);
            lines
                .by_ref()
                .take_while(|line| !line.is_empty())
                .for_each(drop);
            let line = lines.next()?;
            pair(
                &mut line
                    .split(|c: char| c.is_whitespace() || c == ',')
                    .filter(|w| !w.is_empty()),
            )
        }
        _ => None,
    }
}

pub fn render(program: Program, template: &str, fill: &Fill<'_>) -> Result<String> {
    // Core frames are always in angstroms. Preserve the template's unit directive
    // and emit the numbers the backend will interpret in that unit.
    use sayuki_core::coordinates::{gaussian_route_in_bohr, orca_input_in_bohr, BOHR_ANGSTROM};
    let header = template
        .split("{coordinates}")
        .next()
        .unwrap_or(template)
        .lines()
        .collect::<Vec<_>>();
    let bohr = match program {
        Program::Gaussian => gaussian_route_in_bohr(&header),
        Program::Orca => orca_input_in_bohr(&header),
        _ => false,
    };
    let unit = if bohr { BOHR_ANGSTROM } else { 1.0 };
    let coordinates = fill
        .atoms
        .iter()
        .map(|atom| {
            format!(
                "{:<2} {:>14.8} {:>14.8} {:>14.8}",
                atom.symbol,
                atom.x / unit,
                atom.y / unit,
                atom.z / unit
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let solvent = match (program, fill.solvent) {
        (_, None) => String::new(),
        (Program::Gaussian, Some(solvent)) => format!("SCRF=(IEFPCM,Solvent={})", solvent.gaussian),
        (_, Some(solvent)) => format!("CPCM({})", solvent.orca),
    };
    // `memory_gb` is what the scheduler gives the calculation, and a job that uses
    // more is killed. Both programs take more than their own setting: ORCA's
    // %maxcore is per core and its manual advises leaving a quarter for the program
    // itself, and Gaussian's %Mem sizes only its work arrays. Each gets three
    // quarters. ORCA's share is divided among its ranks with no floor: a floor of
    // 500 MB asked 24 ranks on a 4 GB allocation for 12 GB on a real cluster, and
    // a small %maxcore only makes ORCA slower, while too large a one gets the job
    // killed.
    let program_mb = u64::from(fill.memory_gb) * 1024 * 3 / 4;
    let maxcore = program_mb / u64::from(fill.cores.max(1));
    if program == Program::Orca && maxcore == 0 {
        return Err(SayukiError::new(
            "ORCA needs at least 1 MB per rank for %maxcore; increase memory or reduce cores",
        ));
    }
    let mut text = template.to_string();
    let lower = text.to_ascii_lowercase();
    match program {
        Program::Gaussian => {
            let mut link0 = String::new();
            if !lower.contains("%nprocshared")
                && !lower.contains("%nproc")
                && !lower.contains("%cpu")
            {
                link0.push_str("%NProcShared={nproc}\n");
            }
            if !lower.contains("%mem") {
                link0.push_str("%Mem={mem}\n");
            }
            text.insert_str(0, &link0);
        }
        Program::Orca => {
            let mut blocks = String::new();
            if !lower.contains("%pal") {
                blocks.push_str("%pal nprocs {nproc} end\n");
            }
            if !lower.contains("%maxcore") {
                blocks.push_str("%maxcore {maxcore}\n");
            }
            if !blocks.is_empty() {
                let at = text
                    .lines()
                    .take_while(|line| line.trim_start().starts_with('!'))
                    .map(|line| line.len() + 1)
                    .sum::<usize>()
                    .min(text.len());
                text.insert_str(at, &blocks);
            }
        }
        _ => {}
    }
    let mut out = String::with_capacity(text.len() + coordinates.len());
    let mut rest = text.as_str();
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            out.push_str(&rest[open..]);
            rest = "";
            break;
        };
        let name = &after[..close];
        let value = match name {
            "charge" => fill.charge.to_string(),
            "multiplicity" => fill.multiplicity.to_string(),
            "coordinates" => coordinates.clone(),
            "nproc" => fill.cores.to_string(),
            "mem" => format!("{program_mb}MB"),
            "maxcore" => maxcore.to_string(),
            "solvent" => solvent.clone(),
            "title" => fill.title.to_string(),
            other if other.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_') && !other.is_empty() => {
                return Err(SayukiError::new(format!(
                    "the method template has an unknown placeholder {{{other}}}; known: charge, multiplicity, coordinates, nproc, mem, maxcore, solvent, title"
                )))
            }
            _ => {
                out.push('{');
                rest = after;
                continue;
            }
        };
        out.push_str(&value);
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    if !template.contains("{coordinates}") {
        return Err(SayukiError::new(
            "the method template has no {coordinates} placeholder, so the structure would not reach the program",
        ));
    }
    // An empty placeholder, such as `{solvent}` in the gas phase, leaves spaces at
    // the end of its line. Neither program needs them, and a person reading the
    // input should not wonder about them; blank lines, which Gaussian needs, stay.
    let mut trimmed = out
        .lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n");
    if out.ends_with('\n') {
        trimmed.push('\n');
    }
    Ok(trimmed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sayuki_core::solvent::find_solvent;

    fn fill<'a>(atoms: &'a [Atom]) -> Fill<'a> {
        Fill {
            charge: 0,
            multiplicity: 1,
            atoms,
            solvent: find_solvent("dcm").unwrap(),
            cores: 8,
            memory_gb: 16,
            title: "dopamine dft c001",
        }
    }

    fn atoms() -> Vec<Atom> {
        vec![Atom {
            symbol: "O".to_string(),
            x: 0.0,
            y: 0.0,
            z: 0.1,
            extra: Vec::new(),
        }]
    }

    // Paper notation that stopped real Gaussian and ORCA runs in the rc.1
    // validation is caught before a step starts; the programs' own names pass.
    #[test]
    fn paper_notation_is_caught_and_native_keywords_pass() {
        let gaussian = |method: &str| {
            paper_notation(
                Program::Gaussian,
                &keywords_template(Program::Gaussian, Task::Optfreq, method, None),
            )
        };
        let orca = |method: &str| {
            paper_notation(
                Program::Orca,
                &keywords_template(Program::Orca, Task::Sp, method, None),
            )
        };
        let def2 = gaussian("B3LYP/def2-SVP").unwrap();
        assert!(def2.contains("writes def2-SVP"), "{def2}");
        assert!(def2.ends_with("write Def2SVP"), "{def2}");
        assert!(gaussian("B3LYP-D3(BJ)/Def2SVP")
            .unwrap()
            .contains("EmpiricalDispersion=GD3BJ"));
        assert!(orca("B3LYP-D3(BJ)/def2-TZVP")
            .unwrap()
            .contains("write D3BJ as a word of its own"));
        assert_eq!(gaussian("B3LYP/Def2SVP EmpiricalDispersion=GD3BJ"), None);
        assert_eq!(gaussian(BUILTIN_GAUSSIAN), None);
        assert_eq!(orca("B3LYP D3BJ def2-TZVP def2/J RIJCOSX"), None);
        assert_eq!(orca("wB97M-D3BJ def2-TZVPP"), None);
        assert_eq!(orca(BUILTIN_ORCA), None);
    }

    #[test]
    fn keyword_methods_get_job_keywords_solvent_and_resources() {
        let template = keywords_template(Program::Gaussian, Task::Optfreq, BUILTIN_GAUSSIAN, None);
        check_job_keywords(Program::Gaussian, Task::Optfreq, &template).unwrap();
        let atoms = atoms();
        let input = render(Program::Gaussian, &template, &fill(&atoms)).unwrap();
        assert!(input.starts_with("%NProcShared=8\n%Mem=12288MB\n#P PBE1PBE/6-31G(d,p) EmpiricalDispersion=GD3BJ Int=UltraFine Opt Freq SCRF=(IEFPCM,Solvent=Dichloromethane)\n"));
        assert!(input.contains("\n0 1\nO "));

        let solvent = find_solvent("dcm").unwrap();
        let orca = keywords_template(Program::Orca, Task::Sp, BUILTIN_ORCA, solvent);
        check_job_keywords(Program::Orca, Task::Sp, &orca).unwrap();
        let input = render(Program::Orca, &orca, &fill(&atoms)).unwrap();
        assert!(input.contains("! wB97M-V def2-TZVPP TightSCF\n%pal nprocs 8 end\n%maxcore 1536\n%cpcm\n  smd true\n  SMDsolvent \"CH2Cl2\"\nend\n* xyz 0 1\nO "));
    }

    #[test]
    fn orca_shares_the_memory_budget_across_all_ranks() {
        let atoms = atoms();
        let resources = Fill {
            cores: 24,
            memory_gb: 4,
            ..fill(&atoms)
        };
        let template = keywords_template(Program::Orca, Task::Sp, "HF-3c", None);
        let input = render(Program::Orca, &template, &resources).unwrap();
        assert!(input.contains("%pal nprocs 24 end\n%maxcore 128\n"));
    }

    #[test]
    fn templates_must_match_the_step_kind() {
        let route = "#P B3LYP/6-31G(d) Opt=(CalcFC,MaxCycles=50) SCRF=(SMD,Solvent=Water)\n\nt\n\n{charge} {multiplicity}\n{coordinates}\n\n";
        check_job_keywords(Program::Gaussian, Task::Opt, route).unwrap();
        let error = check_job_keywords(Program::Gaussian, Task::Optfreq, route).unwrap_err();
        assert!(error
            .to_string()
            .contains("route has no Freq, but the step is kind = \"optfreq\""));
        let optcyc = "# rmp2/3-21g test optcyc=2\n";
        check_job_keywords(Program::Gaussian, Task::Sp, optcyc).unwrap();
        let orca = "! B97-3c ExtOpt\n";
        check_job_keywords(Program::Orca, Task::Sp, orca).unwrap();
        assert!(check_job_keywords(Program::Orca, Task::Sp, "! B97-3c TightOpt\n").is_err());
        check_job_keywords(Program::Orca, Task::Optfreq, "! r2SCAN-3c Opt NumFreq\n").unwrap();
    }

    #[test]
    fn from_input_keeps_the_route_and_extra_sections() {
        let gjf = "%chk=old.chk\n%mem=4GB\n# opt freq b3lyp/genecp\n\ntitle line\n\n0 1\nPd 0 0 0\nN 2 0 0\n\nN 0\n6-31G(d)\n****\nPd 0\nLANL2DZ\n****\n\nPd 0\nLANL2DZ\n\n";
        let template = gaussian_template_from_input(gjf).unwrap();
        assert!(template.starts_with("%NProcShared={nproc}\n%Mem={mem}\n# opt freq b3lyp/genecp\n\n{title}\n\n{charge} {multiplicity}\n{coordinates}\n\nN 0\n6-31G(d)\n****"));
        assert!(template.contains("\n\nPd 0\nLANL2DZ\n\n"));
        assert!(!template.contains("old.chk"));

        let inp = "! B3LYP D3BJ def2-SVP Opt\n%pal nprocs 4 end\n%maxcore 3000\n%scf\n  maxiter 300\nend\n* xyz 2 1\nPd 0 0 0\n*\n";
        let template = orca_template_from_input(inp).unwrap();
        assert_eq!(
            template,
            "! B3LYP D3BJ def2-SVP Opt\n%scf\n  maxiter 300\nend\n%pal nprocs {nproc} end\n%maxcore {maxcore}\n* xyz {charge} {multiplicity}\n{coordinates}\n*\n"
        );

        // PALn goes with %pal, and a ! line of nothing else goes with it.
        let inp =
            "! B3LYP D3BJ def2-SVP PAL8(4x2) Opt # from the paper\n!PAL4\n* xyz 0 1\nH 0 0 0\n*\n";
        let template = orca_template_from_input(inp).unwrap();
        assert!(
            template.starts_with(
                "! B3LYP D3BJ def2-SVP Opt # from the paper\n%pal nprocs {nproc} end\n"
            ),
            "{template}"
        );
        assert_eq!(pal_keyword(&template), None);
    }

    #[test]
    fn unknown_placeholders_are_errors() {
        let atoms = atoms();
        let error = render(
            Program::Gaussian,
            "# sp\n\n{titel}\n\n{charge} {multiplicity}\n{coordinates}\n",
            &fill(&atoms),
        );
        assert!(error
            .unwrap_err()
            .to_string()
            .contains("unknown placeholder {titel}"));
        let missing = render(Program::Gaussian, "# sp\n\nt\n\n0 1\n", &fill(&atoms));
        assert!(missing
            .unwrap_err()
            .to_string()
            .contains("no {coordinates}"));
    }

    // The charge and multiplicity an input asks for, where `check` compares them
    // with the job's (issue #28).
    #[test]
    fn rendered_state_reads_the_charge_line() {
        let orca = "! HF-3c\n%pal nprocs 4 end\n* xyz -1 2\nC 0 0 0\n*\n";
        assert_eq!(rendered_state(Program::Orca, orca), Some((-1, 2)));
        let file = "! HF-3c\n*xyzfile 0 3 input.xyz\n";
        assert_eq!(rendered_state(Program::Orca, file), Some((0, 3)));
        let coords =
            "! HF-3c\n%coords\n  CTyp xyz\n  Charge 1\n  Mult 1\n  coords\n  C 0 0 0\n  end\nend\n";
        assert_eq!(rendered_state(Program::Orca, coords), Some((1, 1)));
        assert_eq!(rendered_state(Program::Orca, "! HF-3c\n"), None);
        let gaussian = "%NProcShared=4\n#P HF/3-21G\n Opt\n\ntitle\nline two\n\n2,1\nC 0 0 0\n\n";
        assert_eq!(rendered_state(Program::Gaussian, gaussian), Some((2, 1)));
        assert_eq!(
            rendered_state(Program::Gaussian, "#P HF/3-21G\n\ntitle\n\n"),
            None
        );
    }

    #[test]
    fn from_input_round_trips_coordinates_in_bohr() {
        use sayuki_core::coordinates::parse_structure_text;
        for (program, name, input) in [
            (
                Program::Gaussian,
                "h2.gjf",
                "# HF/STO-3G Units=AU\n\nH2\n\n0 1\nH 0 0 0\nH 0 0 1.4\n\n",
            ),
            (
                Program::Orca,
                "h2.inp",
                "! HF STO-3G Bohrs\n* xyz 0 1\nH 0 0 0\nH 0 0 1.4\n*\n",
            ),
        ] {
            let (_, source) = parse_structure_text(name, input).unwrap();
            let template = match program {
                Program::Gaussian => gaussian_template_from_input(input),
                _ => orca_template_from_input(input),
            }
            .unwrap();
            let generated = render(program, &template, &fill(&source[0].atoms)).unwrap();
            let (_, actual) = parse_structure_text(name, &generated).unwrap();
            assert!(
                (actual[0].atoms[1].z - 0.7408480953).abs() < 1e-9,
                "{generated}"
            );
        }
    }
}
