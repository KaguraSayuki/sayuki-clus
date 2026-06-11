use crate::Result;
use std::fs;
use std::path::Path;

// Report writers intentionally create parent directories for generated text
// reports. Keep this tiny side-effecting helper separate from report rendering
// so gentor/genmer modules can stay focused on deterministic content.
pub(super) fn write_report(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, text)?;
    Ok(())
}
