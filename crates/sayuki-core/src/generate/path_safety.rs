use crate::{Result, SayukiError};
use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};

#[cfg(unix)]
use std::os::unix::fs::MetadataExt;

// Generator commands read all source structures before they write their XYZ
// and diagnostic artifacts, but that does not make an input/output alias safe:
// a later report write can still replace the source file or the generated XYZ.
// Keep path identity and conflict reporting here so gentor and genmer apply the
// same preflight before either their success or failure-diagnostic write paths.
// Existing symlinks are rejected in every output's parent chain so directory
// creation and same-directory atomic replacement cannot escape the requested
// output tree through a pre-positioned link.
#[derive(Clone, Copy)]
pub(super) struct GeneratorPath<'a> {
    role: &'static str,
    path: &'a Path,
}

impl<'a> GeneratorPath<'a> {
    pub(super) fn new(role: &'static str, path: &'a Path) -> Self {
        Self { role, path }
    }
}

#[derive(Clone, Debug)]
struct PathIdentity {
    display: PathBuf,
    resolved: PathBuf,
    existing_file: Option<ExistingFileIdentity>,
}

#[cfg(unix)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct ExistingFileIdentity {
    device: u64,
    inode: u64,
}

#[cfg(not(unix))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct ExistingFileIdentity;

impl ExistingFileIdentity {
    fn for_path(path: &Path) -> Result<Option<Self>> {
        #[cfg(unix)]
        {
            match fs::metadata(path) {
                Ok(metadata) => Ok(Some(Self {
                    device: metadata.dev(),
                    inode: metadata.ino(),
                })),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(err) => Err(path_resolution_error(path, &err)),
            }
        }

        #[cfg(not(unix))]
        {
            let _ = path;
            Ok(None)
        }
    }
}

impl PathIdentity {
    fn for_path(path: &Path) -> Result<Self> {
        let display = absolute_path(path)?;
        let resolved = resolve_path_components(&display)?;
        let existing_file = ExistingFileIdentity::for_path(&resolved)?;
        Ok(Self {
            display,
            resolved,
            existing_file,
        })
    }

    fn matches(&self, other: &Self) -> bool {
        self.resolved == other.resolved
            || matches!(
                (self.existing_file, other.existing_file),
                (Some(left), Some(right)) if left == right
            )
    }

    fn display(&self) -> String {
        self.display.display().to_string()
    }
}

pub(super) fn validate_generator_paths(
    command: &str,
    inputs: &[GeneratorPath<'_>],
    outputs: &[GeneratorPath<'_>],
) -> Result<()> {
    reject_output_symlinks(command, outputs)?;
    let inputs = path_identities(inputs)?;
    let outputs = path_identities(outputs)?;

    for left in 0..outputs.len() {
        for right in (left + 1)..outputs.len() {
            if outputs[left].1.matches(&outputs[right].1) {
                return Err(SayukiError::new(format!(
                    "{} path conflict: {} and {} resolve to the same path {}; choose distinct output/report/audit paths",
                    command,
                    outputs[left].0.role,
                    outputs[right].0.role,
                    outputs[left].1.display()
                )));
            }
        }
    }

    for (output, output_identity) in &outputs {
        for (input, input_identity) in &inputs {
            if output_identity.matches(input_identity) {
                return Err(SayukiError::new(format!(
                    "{} refuses to overwrite an input: {} and {} resolve to the same path {}",
                    command,
                    output.role,
                    input.role,
                    output_identity.display()
                )));
            }
        }
    }

    Ok(())
}

fn reject_output_symlinks(command: &str, outputs: &[GeneratorPath<'_>]) -> Result<()> {
    for output in outputs {
        let display = absolute_path(output.path)?;
        if let Some(parent) = first_symlink_parent(&display)? {
            return Err(SayukiError::new(format!(
                "{} refuses symlink parent for {} at {}: existing parent component {} is a symlink; choose a path whose parent directories are regular directories",
                command,
                output.role,
                display.display(),
                parent.display()
            )));
        }
        match fs::symlink_metadata(&display) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(SayukiError::new(format!(
                    "{} refuses symlink output {} at {}; remove the link or choose a regular output path",
                    command,
                    output.role,
                    display.display()
                )));
            }
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(path_resolution_error(&display, &err)),
        }
    }
    Ok(())
}

fn path_identities<'a>(
    paths: &[GeneratorPath<'a>],
) -> Result<Vec<(GeneratorPath<'a>, PathIdentity)>> {
    paths
        .iter()
        .copied()
        .map(|path| Ok((path, PathIdentity::for_path(path.path)?)))
        .collect()
}

fn absolute_path(path: &Path) -> Result<PathBuf> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Ok(env::current_dir()
            .map_err(|err| {
                SayukiError::new(format!(
                    "failed to resolve generator path {} from the current directory: {}",
                    path.display(),
                    err
                ))
            })?
            .join(path))
    }
}

fn first_symlink_parent(path: &Path) -> Result<Option<PathBuf>> {
    let Some(parent) = path.parent() else {
        return Ok(None);
    };
    let mut resolved = PathBuf::new();
    let mut missing_suffix = Vec::<OsString>::new();

    // Inspect the lexical parent chain before canonicalization. Canonicalizing
    // the whole output would hide an existing `outputs -> other-directory`
    // link and make a path outside the requested tree look like an ordinary
    // destination. Missing suffixes are safe to retain virtually: no symlink
    // entry can exist below a directory that does not yet exist.
    for component in parent.components() {
        match component {
            Component::Prefix(prefix) => resolved.push(prefix.as_os_str()),
            Component::RootDir => resolved.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                if missing_suffix.pop().is_none() {
                    resolved.pop();
                }
            }
            Component::Normal(part) if !missing_suffix.is_empty() => {
                missing_suffix.push(part.to_os_string());
            }
            Component::Normal(part) => {
                let candidate = resolved.join(part);
                match fs::symlink_metadata(&candidate) {
                    Ok(metadata) if metadata.file_type().is_symlink() => {
                        // macOS exposes system-controlled compatibility paths
                        // such as `/var -> /private/var` and `/tmp ->
                        // /private/tmp`. They cannot be replaced by a project
                        // or shared-directory peer, so resolve only this
                        // root-level prefix and continue checking every
                        // descendant. Symlinks anywhere below the filesystem
                        // root remain output-controlled and are rejected.
                        if candidate.parent() == Some(Path::new("/")) {
                            resolved = fs::canonicalize(&candidate)
                                .map_err(|err| path_resolution_error(&candidate, &err))?;
                            continue;
                        }
                        return Ok(Some(candidate));
                    }
                    Ok(_) => resolved = candidate,
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                        missing_suffix.push(part.to_os_string());
                    }
                    Err(err) => return Err(path_resolution_error(&candidate, &err)),
                }
            }
        }
    }

    Ok(None)
}

fn resolve_path_components(path: &Path) -> Result<PathBuf> {
    // Resolve existing components in filesystem order so `symlink/..` follows
    // the symlink target before applying the parent component. Once a component
    // does not exist, keep a virtual suffix; `..` may remove that suffix because
    // the report/XYZ writers create missing parent directories before opening
    // the final file. If the suffix becomes empty, resume real-path resolution.
    let mut resolved = PathBuf::new();
    let mut missing_suffix = Vec::<OsString>::new();

    for component in path.components() {
        match component {
            Component::Prefix(prefix) => resolved.push(prefix.as_os_str()),
            Component::RootDir => resolved.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                if missing_suffix.pop().is_none() {
                    resolved.pop();
                }
            }
            Component::Normal(part) if !missing_suffix.is_empty() => {
                missing_suffix.push(part.to_os_string());
            }
            Component::Normal(part) => {
                let candidate = resolved.join(part);
                match fs::canonicalize(&candidate) {
                    Ok(canonical) => resolved = canonical,
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                        // A dangling symlink exists as a directory entry even
                        // though canonicalization reports NotFound. Refuse to
                        // guess its target: an output open would follow it.
                        match fs::symlink_metadata(&candidate) {
                            Ok(_) => return Err(path_resolution_error(&candidate, &err)),
                            Err(metadata_err)
                                if metadata_err.kind() == std::io::ErrorKind::NotFound =>
                            {
                                missing_suffix.push(part.to_os_string());
                            }
                            Err(metadata_err) => {
                                return Err(path_resolution_error(&candidate, &metadata_err));
                            }
                        }
                    }
                    Err(err) => return Err(path_resolution_error(&candidate, &err)),
                }
            }
        }
    }

    for component in missing_suffix {
        resolved.push(component);
    }
    Ok(resolved)
}

fn path_resolution_error(path: &Path, err: &std::io::Error) -> SayukiError {
    SayukiError::new(format!(
        "failed to resolve generator path {} safely: {}",
        path.display(),
        err
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let temp_root = fs::canonicalize(env::temp_dir()).unwrap_or_else(|_| env::temp_dir());
        temp_root.join(format!(
            "sayuki-clus-path-safety-{}-{}-{}",
            std::process::id(),
            stamp,
            name
        ))
    }

    #[test]
    fn generator_paths_match_relative_and_absolute_lexical_aliases() {
        let relative = Path::new("./generator-path/../input.xyz");
        let absolute = env::current_dir().unwrap().join("input.xyz");
        let inputs = [GeneratorPath::new("--input", relative)];
        let outputs = [GeneratorPath::new("--output", &absolute)];

        let error = validate_generator_paths("generate test", &inputs, &outputs).unwrap_err();
        assert!(error.to_string().contains("refuses to overwrite an input"));
    }

    #[cfg(unix)]
    #[test]
    fn generator_paths_reject_symlink_parent_before_resolving_parent_components() {
        use std::os::unix::fs::symlink;

        let root = temp_dir("symlink-parent");
        let source_dir = root.join("source");
        let target_dir = root.join("target");
        let child_dir = target_dir.join("child");
        fs::create_dir_all(&source_dir).unwrap();
        fs::create_dir_all(&child_dir).unwrap();
        let input = target_dir.join("input.xyz");
        fs::write(&input, "input").unwrap();
        symlink(&child_dir, source_dir.join("alias")).unwrap();
        let output = source_dir.join("alias").join("..").join("input.xyz");

        let inputs = [GeneratorPath::new("--input", &input)];
        let outputs = [GeneratorPath::new("--output", &output)];
        let error = validate_generator_paths("generate test", &inputs, &outputs).unwrap_err();
        assert!(error.to_string().contains("refuses symlink parent"));

        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn generator_paths_match_existing_hard_links() {
        let root = temp_dir("hard-link");
        fs::create_dir_all(&root).unwrap();
        let input = root.join("input.xyz");
        let output = root.join("output.xyz");
        fs::write(&input, "input").unwrap();
        fs::hard_link(&input, &output).unwrap();

        let inputs = [GeneratorPath::new("--input", &input)];
        let outputs = [GeneratorPath::new("--output", &output)];
        let error = validate_generator_paths("generate test", &inputs, &outputs).unwrap_err();
        assert!(error.to_string().contains("refuses to overwrite an input"));

        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn generator_paths_reject_existing_output_symlinks() {
        use std::os::unix::fs::symlink;

        let root = temp_dir("output-symlink");
        fs::create_dir_all(&root).unwrap();
        let input = root.join("input.xyz");
        let victim = root.join("victim.xyz");
        let output = root.join("output.xyz");
        fs::write(&input, "input").unwrap();
        fs::write(&victim, "victim").unwrap();
        symlink(&victim, &output).unwrap();

        let inputs = [GeneratorPath::new("--input", &input)];
        let outputs = [GeneratorPath::new("--output", &output)];
        let error = validate_generator_paths("generate test", &inputs, &outputs).unwrap_err();
        assert!(error.to_string().contains("refuses symlink output"));
        assert_eq!(fs::read_to_string(&victim).unwrap(), "victim");

        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn generator_paths_reject_absolute_symlink_parents() {
        use std::os::unix::fs::symlink;

        let root = temp_dir("absolute-symlink-parent");
        let victim_dir = root.join("victim");
        fs::create_dir_all(&victim_dir).unwrap();
        let input = root.join("input.xyz");
        fs::write(&input, "input").unwrap();
        symlink(&victim_dir, root.join("outputs")).unwrap();
        let output = root.join("outputs").join("traj.xyz");

        let inputs = [GeneratorPath::new("--input", &input)];
        let outputs = [GeneratorPath::new("--output", &output)];
        let error = validate_generator_paths("generate test", &inputs, &outputs).unwrap_err();
        assert!(error.to_string().contains("refuses symlink parent"));
        assert!(!victim_dir.join("traj.xyz").exists());

        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn generator_paths_reject_relative_symlink_parents() {
        use std::os::unix::fs::symlink;

        let name = format!(
            ".sayuki-clus-path-safety-relative-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let relative_root = PathBuf::from(name);
        let root = env::current_dir().unwrap().join(&relative_root);
        let victim_dir = root.join("victim");
        fs::create_dir_all(&victim_dir).unwrap();
        let input = root.join("input.xyz");
        fs::write(&input, "input").unwrap();
        symlink(&victim_dir, root.join("outputs")).unwrap();
        let output = relative_root.join("outputs").join("traj.xyz");

        let inputs = [GeneratorPath::new("--input", &input)];
        let outputs = [GeneratorPath::new("--output", &output)];
        let error = validate_generator_paths("generate test", &inputs, &outputs).unwrap_err();
        assert!(error.to_string().contains("refuses symlink parent"));
        assert!(!victim_dir.join("traj.xyz").exists());

        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn generator_paths_check_secondary_report_and_audit_outputs() {
        use std::os::unix::fs::symlink;

        let root = temp_dir("secondary-output-symlink-parent");
        let victim_dir = root.join("victim");
        fs::create_dir_all(&victim_dir).unwrap();
        let input = root.join("input.xyz");
        fs::write(&input, "input").unwrap();
        symlink(&victim_dir, root.join("diagnostics")).unwrap();
        let output = root.join("traj.xyz");
        let audit = root.join("diagnostics").join("rejections.tsv");

        let inputs = [GeneratorPath::new("--input", &input)];
        let outputs = [
            GeneratorPath::new("--output", &output),
            GeneratorPath::new("--rejection-audit", &audit),
        ];
        let error = validate_generator_paths("generate test", &inputs, &outputs).unwrap_err();
        assert!(error.to_string().contains("--rejection-audit"));
        assert!(error.to_string().contains("refuses symlink parent"));
        assert!(!victim_dir.join("rejections.tsv").exists());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn generator_paths_allow_missing_regular_parent_suffixes() {
        let root = temp_dir("missing-parent");
        fs::create_dir_all(&root).unwrap();
        let input = root.join("input.xyz");
        fs::write(&input, "input").unwrap();
        let output = root.join("missing").join("nested").join("traj.xyz");

        let inputs = [GeneratorPath::new("--input", &input)];
        let outputs = [GeneratorPath::new("--output", &output)];
        validate_generator_paths("generate test", &inputs, &outputs).unwrap();
        assert!(!root.join("missing").exists());

        fs::remove_dir_all(root).unwrap();
    }
}
