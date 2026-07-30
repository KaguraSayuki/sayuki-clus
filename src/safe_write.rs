// Generated XYZ and report files need replacement semantics, but a direct
// truncate-open follows a pre-positioned symlink. Keep the temporary-file and
// same-directory replacement invariant in this private module so format
// writers do not each grow a subtly different path-safety implementation.
// This helper owns file replacement only; callers still own path containment,
// input/output conflict checks, and user-facing overwrite policy.
use crate::{Result, SayukiError};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

pub(crate) fn atomic_write(path: &Path, contents: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    if let Some(parent) = parent {
        fs::create_dir_all(parent)?;
    }
    let parent = parent.unwrap_or_else(|| Path::new("."));
    let file_name = path.file_name().ok_or_else(|| {
        SayukiError::new(format!("output path must name a file: {}", path.display()))
    })?;

    let mut last_collision = None;
    for attempt in 0..64u64 {
        let temp_path = temporary_path(parent, file_name, attempt);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            // Match ordinary file-creation semantics after the caller's
            // umask. Security comes from create_new plus atomic replacement;
            // generated scientific outputs may intentionally be group-readable.
            options.mode(0o666);
        }
        let mut file = match options.open(&temp_path) {
            Ok(file) => file,
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                last_collision = Some(err);
                continue;
            }
            Err(err) => return Err(err.into()),
        };

        // Atomicity comes from replacing the directory entry only after the
        // complete buffer is written. Do not force a disk sync for every frame:
        // existing writers did not promise crash-durable persistence, and
        // thousands of molecular frames would otherwise pay an excessive cost.
        let write_result = file.write_all(contents);
        drop(file);
        if let Err(err) = write_result {
            let _ = fs::remove_file(&temp_path);
            return Err(err.into());
        }

        if let Err(err) = replace_file(&temp_path, path) {
            let _ = fs::remove_file(&temp_path);
            return Err(SayukiError::new(format!(
                "failed to replace {} safely: {}",
                path.display(),
                err
            )));
        }
        return Ok(());
    }

    Err(SayukiError::new(format!(
        "failed to create an exclusive temporary file for {}: {}",
        path.display(),
        last_collision
            .map(|err| err.to_string())
            .unwrap_or_else(|| "temporary-name attempts exhausted".to_string())
    )))
}

fn temporary_path(parent: &Path, file_name: &std::ffi::OsStr, attempt: u64) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let counter = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
    parent.join(format!(
        ".{}.sayukiclus-write-{}-{}-{}-{}.tmp",
        file_name.to_string_lossy(),
        std::process::id(),
        stamp,
        counter,
        attempt
    ))
}

#[cfg(unix)]
fn replace_file(temp_path: &Path, path: &Path) -> std::io::Result<()> {
    // POSIX rename replaces the directory entry itself. If `path` changed into
    // a symlink after preflight, this removes that link rather than following
    // it to truncate the target.
    fs::rename(temp_path, path)
}

#[cfg(not(unix))]
fn replace_file(temp_path: &Path, path: &Path) -> std::io::Result<()> {
    match fs::rename(temp_path, path) {
        Ok(()) => Ok(()),
        Err(first_error) => {
            match fs::symlink_metadata(path) {
                Ok(metadata) if metadata.file_type().is_symlink() => {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        format!("refusing to replace symlink {}", path.display()),
                    ));
                }
                Ok(metadata) if metadata.is_file() => fs::remove_file(path)?,
                Ok(_) => return Err(first_error),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(err),
            }
            // A concurrent destination creation makes rename fail rather than
            // opening and following the new entry, which is the safe outcome.
            fs::rename(temp_path, path)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "sayuki-clus-safe-write-{}-{}-{}",
            std::process::id(),
            stamp,
            name
        ))
    }

    #[test]
    fn replaces_regular_files() {
        let root = temp_dir("regular");
        fs::create_dir_all(&root).unwrap();
        let output = root.join("output.txt");
        fs::write(&output, "old").unwrap();

        atomic_write(&output, b"new").unwrap();

        assert_eq!(fs::read_to_string(&output).unwrap(), "new");
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn replaces_output_symlink_without_following_target() {
        use std::os::unix::fs::symlink;

        let root = temp_dir("symlink");
        fs::create_dir_all(&root).unwrap();
        let victim = root.join("victim.txt");
        let output = root.join("output.txt");
        fs::write(&victim, "keep").unwrap();
        symlink(&victim, &output).unwrap();

        atomic_write(&output, b"generated").unwrap();

        assert_eq!(fs::read_to_string(&victim).unwrap(), "keep");
        assert_eq!(fs::read_to_string(&output).unwrap(), "generated");
        assert!(!fs::symlink_metadata(&output)
            .unwrap()
            .file_type()
            .is_symlink());
        fs::remove_dir_all(root).unwrap();
    }
}
