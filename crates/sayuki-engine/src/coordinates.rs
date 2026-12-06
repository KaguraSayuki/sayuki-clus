//! Reading user coordinate files (.xyz, .gjf, .inp). Format detection and
//! parsing are `crate::coordinates`; this module adds the read and keeps
//! the "<format> file not found" messages users already know.

use crate::text_file::read_user_text;
use crate::xyz::{read_xyz, Frame};
use sayuki_core::{Result, SayukiError};
use std::path::Path;

pub use sayuki_core::coordinates::*;

pub fn read_coordinate_frames(path: impl AsRef<Path>) -> Result<Vec<Frame>> {
    let path = path.as_ref();
    match CoordinateFormat::from_path(path)? {
        CoordinateFormat::Xyz => read_xyz(path, None),
        format => {
            let text = read_text(path, format.label())?;
            parse_coordinate_text(format, &text, path)
        }
    }
}

fn read_text(path: &Path, label: &str) -> Result<String> {
    read_user_text(path)
        .map(|decoded| decoded.text)
        .map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                SayukiError::new(format!("{} file not found: {}", label, path.display()))
            } else {
                SayukiError::new(format!(
                    "failed to read {} {}: {}",
                    label,
                    path.display(),
                    err
                ))
            }
        })
}
