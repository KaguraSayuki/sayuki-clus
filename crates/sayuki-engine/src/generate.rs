//! Generators on files: `generate gentor` and `generate genmer` as the CLI runs
//! them.
//!
//! The algorithms are `crate::generate`, which reaches files only through
//! its `GeneratorFiles` trait. `DiskFiles` implements that trait with the disk and
//! with the path-safety checks in `path_safety`, which refuse an output that is
//! also an input, two outputs naming one file, and outputs reached through a
//! symlink. This module re-exports core's generate so callers import one module.

mod path_safety;

use crate::coordinates::read_coordinate_frames;
use crate::safe_write::atomic_write;
use crate::text_file::read_user_text;
use crate::xyz::{write_xyz, Frame};
use path_safety::validate_generator_paths;
use sayuki_core::Result;
use std::path::Path;

pub use sayuki_core::generate::*;

/// Disk access for the generators, with path-safety checks.
pub struct DiskFiles;

impl GeneratorFiles for DiskFiles {
    fn check_paths(
        &self,
        command: &str,
        inputs: &[GeneratorPath<'_>],
        outputs: &[GeneratorPath<'_>],
    ) -> Result<()> {
        validate_generator_paths(command, inputs, outputs)
    }

    fn read_frames(&self, path: &Path) -> Result<Vec<Frame>> {
        read_coordinate_frames(path)
    }

    fn read_text(&self, path: &Path) -> std::io::Result<String> {
        read_user_text(path).map(|decoded| decoded.text)
    }

    fn write_frames(&self, path: &Path, frames: &[(Frame, Option<String>)]) -> Result<()> {
        write_xyz(path, frames)
    }

    // Reports create their parent directory, like the XYZ output, and replace
    // the file atomically so a link placed at the report path is not followed.
    fn write_text(&self, path: &Path, text: &str) -> Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        atomic_write(path, text.as_bytes())
    }
}

pub fn run_gentor(options: &GentorOptions) -> Result<GentorResult> {
    generate_gentor(options, &DiskFiles)
}

pub fn run_genmer(options: &GenmerOptions) -> Result<GenmerResult> {
    generate_genmer(options, &DiskFiles)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "sayuki-clus-gentor-{}-{}-{}",
            std::process::id(),
            stamp,
            name
        ))
    }

    fn lexical_alias(path: &Path) -> PathBuf {
        path.parent()
            .unwrap()
            .join("not-created")
            .join("..")
            .join(path.file_name().unwrap())
    }

    fn chain_xyz() -> &'static str {
        "4\n0 1\nC 0.0 0.0 0.0\nC 1.5 0.0 0.0\nC 3.0 0.0 0.0\nC 4.2 1.0 0.0\n"
    }

    fn hydrogen_xyz() -> &'static str {
        "1\n0 1\nH 0.0 0.0 0.0\n"
    }

    #[test]
    fn gentor_rejects_lexically_equivalent_output_and_report_paths() {
        let input = temp_path("gentor-path-input.xyz");
        let output = temp_path("gentor-path-output.xyz");
        let report_alias = lexical_alias(&output);
        fs::write(&input, chain_xyz()).unwrap();
        let options = GentorOptions {
            input_path: input.clone(),
            output_path: output.clone(),
            report_path: Some(report_alias),
            torsions: parse_torsion_spec("1-2-3-4").unwrap(),
            count: 1,
            collision_min_distance: 0.0,
            max_attempts: Some(1),
            ..GentorOptions::default()
        };

        let error = run_gentor(&options).unwrap_err();
        assert!(error.to_string().contains("--output and --report"));
        assert!(!output.exists());
        assert_eq!(fs::read_to_string(&input).unwrap(), chain_xyz());
        let _ = fs::remove_file(input);
    }

    #[test]
    fn gentor_failure_diagnostic_cannot_overwrite_its_input() {
        let input = temp_path("gentor-diagnostic-input.xyz");
        let output = temp_path("gentor-diagnostic-output.xyz");
        fs::write(&input, hydrogen_xyz()).unwrap();
        let options = GentorOptions {
            input_path: input.clone(),
            output_path: output.clone(),
            report_path: Some(input.clone()),
            auto_torsions: true,
            count: 1,
            max_attempts: Some(1),
            ..GentorOptions::default()
        };

        let error = run_gentor(&options).unwrap_err();
        assert!(error.to_string().contains("refuses to overwrite an input"));
        assert_eq!(fs::read_to_string(&input).unwrap(), hydrogen_xyz());
        assert!(!output.exists());
        let _ = fs::remove_file(input);
    }

    #[test]
    fn genmer_rejects_lexically_equivalent_output_and_audit_paths() {
        let fragment = temp_path("genmer-path-fragment.xyz");
        let output = temp_path("genmer-path-output.xyz");
        let audit_alias = lexical_alias(&output);
        fs::write(&fragment, hydrogen_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![GenmerFragment {
                path: fragment.clone(),
                copies: 1,
            }],
            output_path: output.clone(),
            dedup_audit_path: Some(audit_alias),
            count: 1,
            min_distance: 0.0,
            max_attempts: Some(1),
            ..GenmerOptions::default()
        };

        let error = run_genmer(&options).unwrap_err();
        assert!(error.to_string().contains("--output and --dedup-audit"));
        assert!(!output.exists());
        assert_eq!(fs::read_to_string(&fragment).unwrap(), hydrogen_xyz());
        let _ = fs::remove_file(fragment);
    }

    #[test]
    fn genmer_failure_diagnostic_cannot_overwrite_a_fragment_input() {
        let fragment = temp_path("genmer-diagnostic-fragment.xyz");
        let output = temp_path("genmer-diagnostic-output.xyz");
        fs::write(&fragment, hydrogen_xyz()).unwrap();
        let options = GenmerOptions {
            fragments: vec![GenmerFragment {
                path: fragment.clone(),
                copies: 2,
            }],
            output_path: output.clone(),
            report_path: Some(fragment.clone()),
            count: 1,
            box_size: 0.1,
            min_distance: 10.0,
            max_attempts: Some(1),
            ..GenmerOptions::default()
        };

        let error = run_genmer(&options).unwrap_err();
        assert!(error.to_string().contains("refuses to overwrite an input"));
        assert_eq!(fs::read_to_string(&fragment).unwrap(), hydrogen_xyz());
        assert!(!output.exists());
        let _ = fs::remove_file(fragment);
    }
}
