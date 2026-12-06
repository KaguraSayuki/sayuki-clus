use crate::xyz::Frame;
use crate::Result;
use std::path::Path;

// The generators read their source structures, then write `traj.xyz` and their
// reports, and they recheck the paths before every write phase because a long
// run gives a shared directory time to change. Core may not touch files, so all
// of that goes through `GeneratorFiles`, which the caller implements: the
// engine with the disk and its path-safety checks, a browser page with the
// files dropped onto it. The generators decide when to read, check, and write;
// the implementation decides only how.

/// One path a generator command was given, with the option that named it, so a
/// path conflict can say which two options collide.
#[derive(Clone, Copy, Debug)]
pub struct GeneratorPath<'a> {
    role: &'static str,
    path: &'a Path,
}

impl<'a> GeneratorPath<'a> {
    pub fn new(role: &'static str, path: &'a Path) -> Self {
        Self { role, path }
    }

    /// The option that named the path, such as `--output`.
    pub fn role(&self) -> &'static str {
        self.role
    }

    pub fn path(&self) -> &'a Path {
        self.path
    }
}

/// File access for `generate_gentor` and `generate_genmer`.
pub trait GeneratorFiles {
    /// Refuse paths that may not be used together: an output that is also an
    /// input, two outputs naming one file, or an output reached through a link.
    /// Called before reading and again before each write phase.
    fn check_paths(
        &self,
        command: &str,
        inputs: &[GeneratorPath<'_>],
        outputs: &[GeneratorPath<'_>],
    ) -> Result<()>;

    /// The frames of a coordinate file (`--input`, `--fragment`), in any format
    /// the coordinate reader accepts. Errors name the file.
    fn read_frames(&self, path: &Path) -> Result<Vec<Frame>>;

    /// The decoded text of a file a person wrote, such as a torsion file.
    fn read_text(&self, path: &Path) -> std::io::Result<String>;

    /// Write generated frames as XYZ; `None` keeps a frame's own comment.
    fn write_frames(&self, path: &Path, frames: &[(Frame, Option<String>)]) -> Result<()>;

    /// Write a report or audit table, creating its directory.
    fn write_text(&self, path: &Path, text: &str) -> Result<()>;
}
