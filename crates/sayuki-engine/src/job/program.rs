//! Program adapters: one calculation of one structure in one step
//! (docs/v1-overhaul.zh.md, section 10.3, the `Program` interface).
//!
//! An adapter does four things: write the input into the calculation's work
//! directory, give the shell command that runs it, read the log back into
//! convergence evidence, and find the geometry the program produced. Deciding what
//! the evidence means is `sayuki_core::evidence` and `sayuki_core::gate`; running
//! commands is the executor's.
//!
//! The command reads its input from the work directory and writes everything the
//! program prints to `run.log`, which is the log the evidence is read from for
//! Gaussian, ORCA, and xTB. CREST also writes `run.log`; its conformers come from
//! `crest_conformers.xyz`.
//!
//! Geometries. Gaussian and ORCA print their final geometry in the log, which is
//! read from there. xTB writes `xtbopt.xyz`. A program never "falls back" to the
//! input geometry: an optimization without a result geometry is failed, and a
//! single point or frequency step keeps the geometry it was given, which is the
//! one it priced.

use super::method::{check_job_keywords, render, Fill, Method};
use sayuki_core::coordinates::parse_coordinate_text;
use sayuki_core::evidence::{gaussian_last_geometry, orca_last_geometry, Program, Task};
use sayuki_core::xyz::{parse_xyz, Atom, Frame};
use sayuki_core::{Result, SayukiError};
use std::fs;
use std::path::Path;

pub const LOG_FILE: &str = "run.log";
pub const CREST_ENSEMBLE: &str = "crest_conformers.xyz";
const XTB_RESULT: &str = "xtbopt.xyz";

/// What one calculation is given.
pub struct Calculation<'a> {
    pub program: Program,
    pub task: Task,
    pub method: &'a Method,
    pub fill: Fill<'a>,
    /// The site's command for the program, without arguments.
    pub command: &'a str,
    /// The step's `options`, checked by `spec::program_options`; CREST and xTB only.
    pub options: &'a [String],
}

/// Writes the program's input into `workdir` and returns the shell command that
/// runs it there.
pub fn prepare(calculation: &Calculation<'_>, workdir: &Path) -> Result<String> {
    let fill = &calculation.fill;
    let uhf = (fill.multiplicity - 1).max(0);
    match (calculation.program, calculation.method) {
        (Program::Gaussian | Program::Orca, Method::Template { text, origin }) => {
            check_job_keywords(calculation.program, calculation.task, text)
                .map_err(|error| SayukiError::new(format!("method {origin}: {error}")))?;
            let input = render(calculation.program, text, fill)
                .map_err(|error| SayukiError::new(format!("method {origin}: {error}")))?;
            if calculation.program == Program::Gaussian {
                fs::write(workdir.join("input.gjf"), input)?;
                Ok(format!(
                    "{} < input.gjf > {LOG_FILE} 2>&1",
                    calculation.command
                ))
            } else {
                fs::write(workdir.join("input.inp"), input)?;
                Ok(format!(
                    "{} input.inp > {LOG_FILE} 2>&1",
                    orca_program_word(calculation.command)
                ))
            }
        }
        (Program::Xtb | Program::Crest, Method::Level(level)) => {
            fs::write(workdir.join("input.xyz"), plain_xyz(fill.atoms, fill.title))?;
            let mut command = format!("{} input.xyz", calculation.command);
            if calculation.program == Program::Xtb && calculation.task == Task::Opt {
                command.push_str(" --opt");
            }
            command.push_str(&level_flag(calculation.program, level));
            command.push_str(&format!(" --chrg {} --uhf {uhf}", fill.charge));
            if calculation.program == Program::Crest {
                command.push_str(&format!(" -T {}", fill.cores));
            } else {
                command.push_str(&format!(" -P {}", fill.cores));
            }
            if let Some(solvent) = fill.solvent {
                command.push_str(&format!(" --alpb {}", solvent.crest));
            }
            // After the job's own words, so a person reading run.sh sees them last.
            for word in calculation.options {
                command.push(' ');
                command.push_str(word);
            }
            command.push_str(&format!(" > {LOG_FILE} 2>&1"));
            Ok(command)
        }
        (program, method) => Err(SayukiError::new(format!(
            "{} cannot run method {}",
            program.label(),
            method.origin()
        ))),
    }
}

fn level_flag(program: Program, level: &str) -> String {
    match (program, level) {
        (_, "gfnff") => " --gfnff".to_string(),
        (Program::Crest, "gfn2//gfnff") => " --gfn2//gfnff".to_string(),
        (Program::Crest, level) => format!(" --{level}"),
        (_, level) => format!(" --gfn {}", level.trim_start_matches("gfn")),
    }
}

// ORCA refuses a parallel run unless it was started by its full path, so a bare
// name is looked up in the shell, after the site's load lines have set PATH. The
// same rule as the 0.4 adapter.
fn orca_program_word(command: &str) -> String {
    let command = command.trim();
    if command.contains('/') || command.contains('$') || command.contains(' ') {
        command.to_string()
    } else {
        format!("\"$(command -v {command} || echo {command})\"")
    }
}

fn plain_xyz(atoms: &[Atom], title: &str) -> String {
    let mut text = format!("{}\n{title}\n", atoms.len());
    for atom in atoms {
        text.push_str(&format!(
            "{:<2} {:>14.8} {:>14.8} {:>14.8}\n",
            atom.symbol, atom.x, atom.y, atom.z
        ));
    }
    text
}

/// The geometry a calculation produced. `None` when the program left none; the
/// caller decides what that means for the step.
pub fn result_geometry(
    program: Program,
    task: Task,
    workdir: &Path,
    log: &str,
    input: &[Atom],
) -> Result<Option<Vec<Atom>>> {
    if !task.optimizes() {
        return Ok(Some(input.to_vec()));
    }
    let atoms = match program {
        Program::Gaussian => gaussian_last_geometry(log),
        Program::Orca => orca_last_geometry(log),
        Program::Xtb => {
            let path = workdir.join(XTB_RESULT);
            if !path.exists() {
                return Ok(None);
            }
            // Named by file alone, because the message becomes the structure's
            // held reason.
            let text = fs::read(&path)?;
            parse_xyz(&String::from_utf8_lossy(&text), XTB_RESULT, None)?
                .pop()
                .map(|frame| frame.atoms)
        }
        Program::Crest => None,
    };
    // Programs print element labels their own way (Gaussian by atomic number);
    // the input's labels are kept when the elements agree, and the gate reports
    // a result whose atoms differ.
    Ok(atoms.map(|mut atoms| {
        if atoms.len() == input.len() {
            for (atom, original) in atoms.iter_mut().zip(input) {
                if atom.symbol.eq_ignore_ascii_case(&original.symbol) {
                    atom.symbol.clone_from(&original.symbol);
                }
            }
        }
        atoms
    }))
}

pub fn ensemble_file(program: Program) -> &'static str {
    match program {
        Program::Orca => "input.finalensemble.xyz",
        _ => CREST_ENSEMBLE,
    }
}

/// GOAT writes Hartree as the first word, followed by the local optimization
/// status. CREST's existing XYZ conventions belong to the generic reader.
pub fn sample_ensemble(workdir: &Path, program: Program) -> Result<Vec<Frame>> {
    let name = ensemble_file(program);
    let path = workdir.join(name);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = fs::read(&path)?;
    let mut frames = parse_xyz(&String::from_utf8_lossy(&text), name, None)?;
    if program == Program::Orca {
        for frame in &mut frames {
            frame.energy_hartree = frame
                .comment
                .split_whitespace()
                .next()
                .and_then(|word| word.parse::<f64>().ok())
                .filter(|energy| energy.is_finite());
        }
    }
    Ok(frames)
}

/// Reads a job's structure file.
pub fn read_structures(path: &Path, text: &str) -> Result<Vec<Frame>> {
    let format = sayuki_core::coordinates::CoordinateFormat::from_path(path)?;
    parse_coordinate_text(format, text, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_flags_follow_each_program() {
        assert_eq!(level_flag(Program::Xtb, "gfn2"), " --gfn 2");
        assert_eq!(level_flag(Program::Xtb, "gfnff"), " --gfnff");
        assert_eq!(level_flag(Program::Crest, "gfn2"), " --gfn2");
        assert_eq!(level_flag(Program::Crest, "gfn2//gfnff"), " --gfn2//gfnff");
        assert_eq!(
            orca_program_word("orca"),
            "\"$(command -v orca || echo orca)\""
        );
        assert_eq!(orca_program_word("/opt/orca/orca"), "/opt/orca/orca");
    }
}
