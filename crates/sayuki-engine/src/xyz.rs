//! XYZ files on disk.
//!
//! Parsing and formatting live in `crate::xyz`, which may not touch files
//! because it also builds for the browser. This module adds the reads and writes
//! and re-exports the rest, so engine and CLI code import one `xyz` module.

use crate::safe_write::atomic_write;
use crate::text_file::decode_user_text;
use sayuki_core::{Result, SayukiError};
use std::fs;
use std::path::Path;

pub use sayuki_core::xyz::*;

pub fn read_xyz(path: impl AsRef<Path>, energy_keys: Option<&[String]>) -> Result<Vec<Frame>> {
    read_xyz_in_unit(path, energy_keys, EnergyUnit::Hartree)
}

/// Read a multi-frame XYZ whose unlabeled energies are in `default_unit`. The
/// file is decoded like any file a person may have edited (BOM, UTF-16), and
/// parse errors name the path, as `path:line: ...`.
pub fn read_xyz_in_unit(
    path: impl AsRef<Path>,
    energy_keys: Option<&[String]>,
    default_unit: EnergyUnit,
) -> Result<Vec<Frame>> {
    let path = path.as_ref();
    let bytes = fs::read(path).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            SayukiError::new(format!("XYZ file not found: {}", path.display()))
        } else {
            SayukiError::new(format!("failed to read {}: {}", path.display(), err))
        }
    })?;
    let text = decode_user_text(&bytes).text;
    parse_xyz_in_unit(
        &text,
        &path.display().to_string(),
        energy_keys,
        default_unit,
    )
}

/// Write frames atomically, creating the parent directory first. A frame with a
/// non-finite coordinate fails before anything replaces the file.
pub fn write_xyz(path: impl AsRef<Path>, frames: &[(Frame, Option<String>)]) -> Result<()> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    atomic_write(path, xyz_text(frames)?.as_bytes())?;
    Ok(())
}

pub fn write_plain_xyz(path: impl AsRef<Path>, frames: &[Frame]) -> Result<()> {
    let items = frames
        .iter()
        .cloned()
        .map(|frame| (frame, None))
        .collect::<Vec<_>>();
    write_xyz(path, &items)
}
