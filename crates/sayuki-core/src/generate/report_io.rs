use crate::safe_write::atomic_write;
use crate::Result;
use std::path::Path;

// Report writers intentionally create parent directories for generated text
// reports. Keep this tiny side-effecting helper separate from report rendering
// so gentor/genmer modules can stay focused on deterministic content.
pub(super) fn write_report(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    atomic_write(path, text.as_bytes())?;
    Ok(())
}
