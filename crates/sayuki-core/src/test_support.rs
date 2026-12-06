//! File access for core's unit tests only.
//!
//! Core code may not touch files (see `clippy.toml` in this crate), but its tests
//! read fixtures from `examples/` and write scratch files the way they did before
//! the readers moved to the engine. These helpers stand in for the engine's
//! readers and writers; they never ship, because this module only exists under
//! `cfg(test)`.

use crate::coordinates::{parse_coordinate_text, CoordinateFormat};
use crate::generate::{GeneratorFiles, GeneratorPath};
use crate::text_file::decode_user_text;
use crate::xyz::{parse_xyz, xyz_text, Frame};
use crate::{Result, SayukiError};
use std::fs;
use std::path::Path;

pub fn read_xyz(path: impl AsRef<Path>, energy_keys: Option<&[String]>) -> Result<Vec<Frame>> {
    let path = path.as_ref();
    parse_xyz(&read_text(path)?, &path.display().to_string(), energy_keys)
}

pub fn read_coordinate_frames(path: impl AsRef<Path>) -> Result<Vec<Frame>> {
    let path = path.as_ref();
    let format = CoordinateFormat::from_path(path)?;
    parse_coordinate_text(format, &read_text(path)?, path)
}

pub fn read_text(path: &Path) -> Result<String> {
    let bytes = fs::read(path)
        .map_err(|err| SayukiError::new(format!("failed to read {}: {}", path.display(), err)))?;
    Ok(decode_user_text(&bytes).text)
}

pub fn write_xyz(path: impl AsRef<Path>, frames: &[(Frame, Option<String>)]) -> Result<()> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, xyz_text(frames)?)?;
    Ok(())
}

/// Plain disk access for the generator tests, with no path-safety checks: those
/// belong to the engine and are tested there.
pub struct TestFiles;

impl GeneratorFiles for TestFiles {
    fn check_paths(
        &self,
        _command: &str,
        _inputs: &[GeneratorPath<'_>],
        _outputs: &[GeneratorPath<'_>],
    ) -> Result<()> {
        Ok(())
    }

    fn read_frames(&self, path: &Path) -> Result<Vec<Frame>> {
        read_coordinate_frames(path)
    }

    fn read_text(&self, path: &Path) -> std::io::Result<String> {
        fs::read(path).map(|bytes| decode_user_text(&bytes).text)
    }

    fn write_frames(&self, path: &Path, frames: &[(Frame, Option<String>)]) -> Result<()> {
        write_xyz(path, frames)
    }

    fn write_text(&self, path: &Path, text: &str) -> Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        fs::write(path, text)?;
        Ok(())
    }
}
