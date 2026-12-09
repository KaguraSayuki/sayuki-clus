//! Thermochemistry on files and run directories.
//!
//! Log parsing, RRHO/qRRHO, combination, import, and ensembles are
//! `sayuki_core::thermo`, which takes text and frames. This module finds each
//! frame's frequency log in a run's `frame_NNNNNN` directories, reads the files,
//! and writes the labeled XYZ and the ensemble report. It re-exports core's thermo
//! so callers import one module.

use crate::text_file::read_user_text;
use crate::xyz::{read_xyz, write_xyz, Frame};
use sayuki_core::{Result, SayukiError};
use std::fs;
use std::path::{Path, PathBuf};

pub use sayuki_core::thermo::*;

pub fn run_thermo(options: &ThermoOptions) -> Result<ThermoRunResult> {
    validate_thermo_options(options)?;
    if options.dry_run {
        return Ok(ThermoRunResult {
            input_path: options.input_path.clone(),
            output_path: options.output_path.clone(),
            frame_count: 0,
            dry_run: true,
            frames: Vec::new(),
        });
    }
    let frames = read_xyz(&options.input_path, None)?;
    let mut outputs = Vec::with_capacity(frames.len());
    let mut results = Vec::with_capacity(frames.len());

    for frame in frames {
        let (log_index, log_path) = locate_frame_log(options, &frame)?;
        let log_text = fs::read_to_string(&log_path).map_err(|err| {
            SayukiError::new(format!("failed to read {}: {}", log_path.display(), err))
        })?;
        let (output_frame, properties) = thermo_frame(&frame, &log_text, options)?;
        results.push(ThermoFrameResult {
            index: log_index,
            log_path,
            properties,
        });
        outputs.push((output_frame, None));
    }

    write_xyz(&options.output_path, &outputs)?;

    Ok(ThermoRunResult {
        input_path: options.input_path.clone(),
        output_path: options.output_path.clone(),
        frame_count: outputs.len(),
        dry_run: false,
        frames: results,
    })
}

pub fn run_orca_thermo(options: &ThermoOptions) -> Result<ThermoRunResult> {
    let mut options = options.clone();
    options.engine = ThermoEngine::Orca;
    run_thermo(&options)
}

pub fn import_thermo_table(options: &ThermoImportOptions) -> Result<ThermoImportResult> {
    validate_import_options(options)?;
    let frames = read_xyz(&options.input_path, None)?;
    let table_text = read_user_text(&options.table_path)
        .map_err(|err| {
            SayukiError::new(format!(
                "failed to read {}: {}",
                options.table_path.display(),
                err
            ))
        })?
        .text;
    let (outputs, results) = import_thermo_frames(frames, &table_text, options)?;

    if !options.dry_run {
        write_xyz(&options.output_path, &outputs)?;
    }

    Ok(ThermoImportResult {
        input_path: options.input_path.clone(),
        output_path: options.output_path.clone(),
        table_path: options.table_path.clone(),
        energy_key: options.energy_key.clone(),
        align_by: options.align_by.clone(),
        frame_count: outputs.len(),
        dry_run: options.dry_run,
        frames: results,
    })
}

pub fn combine_sp_thermo(options: &ThermoCombineOptions) -> Result<ThermoCombineResult> {
    validate_combine_options(options)?;
    if options.dry_run {
        return Ok(ThermoCombineResult {
            input_path: options.input_path.clone(),
            correction_path: options.correction_path.clone(),
            output_path: options.output_path.clone(),
            sp_energy_key: options.sp_energy_key.clone(),
            correction_key: options.correction_key.clone(),
            output_key: options.output_key.clone(),
            align_by: options.align_by.clone(),
            frame_count: 0,
            dry_run: true,
            frames: Vec::new(),
        });
    }
    let sp_keys = vec![options.sp_energy_key.clone()];
    let sp_frames = read_xyz(&options.input_path, Some(&sp_keys))?;
    let correction_frames = read_xyz(&options.correction_path, None)?;
    let (outputs, results) = combine_thermo_frames(sp_frames, &correction_frames, options)?;

    write_xyz(&options.output_path, &outputs)?;

    Ok(ThermoCombineResult {
        input_path: options.input_path.clone(),
        correction_path: options.correction_path.clone(),
        output_path: options.output_path.clone(),
        sp_energy_key: options.sp_energy_key.clone(),
        correction_key: options.correction_key.clone(),
        output_key: options.output_key.clone(),
        align_by: options.align_by.clone(),
        frame_count: outputs.len(),
        dry_run: false,
        frames: results,
    })
}

pub fn run_thermo_ensemble(options: &ThermoEnsembleOptions) -> Result<ThermoEnsembleResult> {
    validate_ensemble_options(options)?;
    if options.dry_run {
        return Ok(ThermoEnsembleResult {
            recorded_degeneracy: options.recorded_degeneracy,
            input_path: options.input_path.clone(),
            report_path: options.report_path.clone(),
            energy_key: options.energy_key.clone(),
            temperature: options
                .temperature
                .unwrap_or(sayuki_core::isostat::DEFAULT_TEMPERATURE_K),
            frame_count: 0,
            min_frame_index: None,
            min_energy_hartree: None,
            ensemble_average_hartree: None,
            ensemble_free_energy_hartree: None,
            partition_sum: None,
            dry_run: true,
            frames: Vec::new(),
        });
    }

    let energy_keys = vec![options.energy_key.clone()];
    let frames = read_xyz(&options.input_path, Some(&energy_keys))?;
    let result = thermo_ensemble(&frames, options)?;

    if let Some(report_path) = &options.report_path {
        write_text_file(report_path, &thermo_ensemble_report_text(&result))?;
    }

    Ok(result)
}

// The run frame whose directory holds this frame's log. `run_frame` is that
// number, written by `run` when it collects. `source_frame` is where the structure
// came from, and it names a frame of this run only when nothing renumbered the
// structures before the run: after CREST and `isostat` it is a position in the
// sampled ensemble, so the Gaussian stage's eighth frame can say 9. Files without
// `run_frame`, from an older collect or rewritten by `isostat`, fall back to it and
// then to the frame's position; `locate_frame_log` checks whichever is used.
// Returns the key that supplied the number, for the error message.
fn log_index_for_frame(frame: &Frame) -> (usize, &'static str) {
    for key in ["run_frame", "source_frame"] {
        if let Some(index) = frame
            .metadata
            .get(key)
            .and_then(|value| value.trim().parse::<usize>().ok())
        {
            return (index, key);
        }
    }
    (frame.source_index, "position in the file")
}

// A wrong frame number pairs a structure with another conformer's frequencies,
// and nothing later can tell: the free energy looks normal and sorts like any
// other. So the directory a number points to has to hold this frame's
// coordinates. When it holds another structure, or does not exist, the frame
// directory that does hold them is used instead, and with none the frame stops
// with an error. A directory with no coordinates to compare is trusted as before.
// A `log_pattern` names its own files and is not checked.
fn locate_frame_log(options: &ThermoOptions, frame: &Frame) -> Result<(usize, PathBuf)> {
    let (index, key) = log_index_for_frame(frame);
    let path = resolve_log_path(options, index)?;
    if options.log_pattern.is_some() {
        return Ok((index, path));
    }
    let named_dir = options.work_root.join(format!("frame_{index:06}"));
    if named_dir.is_dir() && frame_directory_holds(options, frame, &named_dir) != Some(false) {
        return Ok((index, path));
    }
    for (other, dir) in frame_directories(&options.work_root) {
        if other != index && frame_directory_holds(options, frame, &dir) == Some(true) {
            return Ok((other, dir.join("run.log")));
        }
    }
    Err(SayukiError::new(format!(
        "{} frame {}: no frame directory in {} holds this structure. Its {} points to {}, which {}. Check that the thermo work_dir is the stage that computed {}.",
        options.input_path.display(),
        frame.source_index,
        options.work_root.display(),
        key,
        named_dir.display(),
        if named_dir.is_dir() {
            "holds another structure"
        } else {
            "does not exist"
        },
        options.input_path.display()
    )))
}

// Every `frame_NNNNNN` directory of a run, by frame number.
fn frame_directories(work_root: &Path) -> Vec<(usize, PathBuf)> {
    let mut dirs = fs::read_dir(work_root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let index = name
                .to_str()?
                .strip_prefix("frame_")?
                .parse::<usize>()
                .ok()?;
            entry.path().is_dir().then(|| (index, entry.path()))
        })
        .collect::<Vec<_>>();
    dirs.sort();
    dirs
}

// Whether a frame directory holds this frame: Some(true) or Some(false) when it
// has coordinates to compare, None when it has none. The run collected the frame
// from its result geometry, or from its input when the job wrote none, so either
// counts.
fn frame_directory_holds(options: &ThermoOptions, frame: &Frame, frame_dir: &Path) -> Option<bool> {
    let mut candidates = Vec::new();
    if let Ok(text) = fs::read_to_string(frame_dir.join("status.json")) {
        if let Ok(Some(run)) = crate::run::parse_frame_run_json(&text) {
            // Only the file name: a copied or moved project keeps the absolute
            // path of the directory where the frame first ran.
            if let Some(name) = run.result_xyz.as_deref().and_then(Path::file_name) {
                candidates.push(frame_dir.join(name));
            }
        }
    }
    candidates.push(frame_dir.join(match options.engine {
        ThermoEngine::Gaussian => "gaussian.xyz",
        ThermoEngine::Orca => "orca.xyz",
    }));
    candidates.push(frame_dir.join("input.xyz"));

    let mut compared = false;
    for path in candidates.iter().filter(|path| path.is_file()) {
        let Ok(mut stored) = read_xyz(path, None) else {
            continue;
        };
        if stored.is_empty() {
            continue;
        }
        compared = true;
        if same_structure(frame, &stored.remove(0)) {
            return Some(true);
        }
    }
    compared.then_some(false)
}

// Collected coordinates are a copy of the stored file, so only print rounding
// separates them; 1e-4 Angstrom is far below any difference between conformers.
fn same_structure(frame: &Frame, stored: &Frame) -> bool {
    const TOLERANCE_ANGSTROM: f64 = 1.0e-4;
    frame.atoms.len() == stored.atoms.len()
        && frame.atoms.iter().zip(&stored.atoms).all(|(a, b)| {
            a.symbol.eq_ignore_ascii_case(&b.symbol)
                && (a.x - b.x).abs() < TOLERANCE_ANGSTROM
                && (a.y - b.y).abs() < TOLERANCE_ANGSTROM
                && (a.z - b.z).abs() < TOLERANCE_ANGSTROM
        })
}

fn resolve_log_path(options: &ThermoOptions, index: usize) -> Result<PathBuf> {
    if let Some(pattern) = &options.log_pattern {
        return Ok(PathBuf::from(render_log_pattern(pattern, index)));
    }
    Ok(options
        .work_root
        .join(format!("frame_{index:06}"))
        .join("run.log"))
}

fn render_log_pattern(pattern: &str, index: usize) -> String {
    pattern
        .replace("{index:06}", &format!("{index:06}"))
        .replace("{source_index:06}", &format!("{index:06}"))
        .replace("{frame:06}", &format!("{index:06}"))
        .replace("{index}", &index.to_string())
        .replace("{source_index}", &index.to_string())
        .replace("{frame}", &index.to_string())
}

fn write_text_file(path: &Path, contents: &str) -> Result<()> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(|err| {
            SayukiError::new(format!("failed to create {}: {}", parent.display(), err))
        })?;
    }
    fs::write(path, contents)
        .map_err(|err| SayukiError::new(format!("failed to write {}: {}", path.display(), err)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thermo_dry_run_does_not_require_inputs_or_logs() {
        let root =
            std::env::temp_dir().join(format!("sayuki-thermo-dry-run-{}", std::process::id()));
        let input = root.join("missing-isomers.xyz");
        let output = root.join("free-energy.xyz");
        let work_root = root.join("missing-workdir");
        fs::create_dir_all(&root).unwrap();

        let result = run_thermo(&ThermoOptions {
            engine: ThermoEngine::Gaussian,
            input_path: input.clone(),
            output_path: output.clone(),
            work_root,
            dry_run: true,
            ..ThermoOptions::default()
        })
        .unwrap();

        assert_eq!(result.frame_count, 0);
        assert!(result.frames.is_empty());
        assert!(!output.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn thermo_combine_dry_run_does_not_require_inputs() {
        let root = std::env::temp_dir().join(format!(
            "sayuki-thermo-combine-dry-run-{}",
            std::process::id()
        ));
        let input = root.join("missing-orca-sp.xyz");
        let corrections = root.join("missing-gaussian-thermo.xyz");
        let output = root.join("final-g.xyz");
        fs::create_dir_all(&root).unwrap();

        let result = combine_sp_thermo(&ThermoCombineOptions {
            input_path: input.clone(),
            correction_path: corrections,
            output_path: output.clone(),
            dry_run: true,
            ..ThermoCombineOptions::default()
        })
        .unwrap();

        assert_eq!(result.frame_count, 0);
        assert!(result.frames.is_empty());
        assert!(!output.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn thermo_output_keys_must_round_trip_through_xyz_metadata() {
        let options = ThermoCombineOptions {
            output_key: "2G".to_string(),
            dry_run: true,
            ..ThermoCombineOptions::default()
        };
        let error = combine_sp_thermo(&options).unwrap_err();
        assert!(error
            .to_string()
            .contains("must start with an ASCII letter or '_'"));
    }
}
