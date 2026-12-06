use sayuki_core::safe_write::atomic_write;
use sayuki_core::text_file::decode_user_text;
use sayuki_core::{Result, SayukiError};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

// Line-level edits for files a person also edits by hand. A TOML writer would drop
// their comments and ordering, so this changes one assignment and leaves every
// other line as it was. Lines stay as bytes because a file saved as GBK cannot be
// decoded here: its comments must come back unchanged, not as replacement
// characters. Only the edited line is re-encoded. A BOM and CRLF do not survive a
// write, which is what the parser and every external program prefer anyway.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigScalar<'a> {
    Text(&'a str),
    Integer(i64),
}

impl ConfigScalar<'_> {
    fn render(self) -> String {
        match self {
            Self::Text(value) => format!(
                "\"{}\"",
                value
                    .replace('\\', "\\\\")
                    .replace('"', "\\\"")
                    .replace('\n', "\\n")
            ),
            Self::Integer(value) => value.to_string(),
        }
    }
}

struct ConfigLines {
    lines: Vec<Vec<u8>>,
}

impl ConfigLines {
    fn read(path: &Path) -> Result<Self> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == ErrorKind::NotFound => Vec::new(),
            Err(err) => {
                return Err(SayukiError::new(format!(
                    "failed to read {}: {}",
                    path.display(),
                    err
                )))
            }
        };
        let decoded = decode_user_text(&bytes);
        let body = if decoded.lossy {
            bytes
        } else {
            decoded.text.into_bytes()
        };
        let mut lines = body
            .split(|byte| *byte == b'\n')
            .map(|line| line.strip_suffix(b"\r").unwrap_or(line).to_vec())
            .collect::<Vec<_>>();
        if lines.last().is_some_and(Vec::is_empty) {
            lines.pop();
        }
        Ok(Self { lines })
    }

    fn write(&self, path: &Path) -> Result<()> {
        let mut out = self.lines.join(&b'\n');
        out.push(b'\n');
        atomic_write(path, &out)
    }

    fn text(&self, index: usize) -> String {
        String::from_utf8_lossy(&self.lines[index]).into_owned()
    }

    fn section_range(&self, section: &str) -> Option<(usize, usize)> {
        let section = section.to_ascii_lowercase();
        let start = (0..self.lines.len()).find(|index| {
            section_header(&self.text(*index)).as_deref() == Some(section.as_str())
        })?;
        let end = (start + 1..self.lines.len())
            .find(|index| section_header(&self.text(*index)).is_some())
            .unwrap_or(self.lines.len());
        Some((start, end))
    }

    // A value written as a multi-line string owns the lines up to its closing
    // delimiter. They have to go with it, or they would be parsed as assignments.
    fn replace_assignment(&mut self, index: usize, line: String) {
        let old = self.text(index);
        self.lines[index] = line.into_bytes();
        let Some((_, value)) = old.split_once('=') else {
            return;
        };
        let value = value.trim();
        for delimiter in ["'''", "\"\"\""] {
            let Some(rest) = value.strip_prefix(delimiter) else {
                continue;
            };
            if rest.contains(delimiter) {
                return;
            }
            let close =
                (index + 1..self.lines.len()).find(|item| self.text(*item).contains(delimiter));
            if let Some(close) = close {
                self.lines.drain(index + 1..=close);
            }
            return;
        }
    }
}

pub fn set_config_value(
    path: &Path,
    section: &str,
    replace_keys: &[&str],
    insert_key: &str,
    value: ConfigScalar<'_>,
) -> Result<()> {
    let mut lines = ConfigLines::read(path)?;
    let rendered = value.render();
    match lines.section_range(section) {
        Some((start, end)) => {
            for index in start + 1..end {
                let Some((indent, key)) = line_key(&lines.text(index)) else {
                    continue;
                };
                if replace_keys.iter().any(|item| normalize_key(item) == key) {
                    lines.replace_assignment(index, format!("{}{} = {}", indent, key, rendered));
                    return lines.write(path);
                }
            }
            lines.lines.insert(
                start + 1,
                format!("{} = {}", insert_key, rendered).into_bytes(),
            );
        }
        None => {
            if !lines.lines.is_empty() {
                lines.lines.push(Vec::new());
            }
            lines.lines.push(format!("[{}]", section).into_bytes());
            lines
                .lines
                .push(format!("{} = {}", insert_key, rendered).into_bytes());
        }
    }
    lines.write(path)
}

// For keys inside `[[array.of.tables]]`, which this subset has no section name
// for. CREST's method level is the case that needs it. Returns false when the key
// is absent, so a caller can tell a template it does not recognise.
pub fn set_first_config_value(path: &Path, key: &str, value: ConfigScalar<'_>) -> Result<bool> {
    let mut lines = ConfigLines::read(path)?;
    let wanted = normalize_key(key);
    for index in 0..lines.lines.len() {
        let Some((indent, found)) = line_key(&lines.text(index)) else {
            continue;
        };
        if found == wanted {
            lines.replace_assignment(index, format!("{}{} = {}", indent, found, value.render()));
            lines.write(path)?;
            return Ok(true);
        }
    }
    Ok(false)
}

// For template files, which are Gaussian or ORCA input rather than TOML. Matching
// bytes keeps a legacy-encoded title intact, as above. Returns false when nothing
// matched, so a caller can tell the user their template has no such line.
pub fn replace_in_file(path: &Path, pattern: &str, replacement: &str) -> Result<bool> {
    let lines = ConfigLines::read(path)?;
    let mut body = lines.lines.join(&b'\n');
    body.push(b'\n');
    let pattern = regex::bytes::Regex::new(pattern)?;
    if !pattern.is_match(&body) {
        return Ok(false);
    }
    atomic_write(path, &pattern.replace_all(&body, replacement.as_bytes()))?;
    Ok(true)
}

// Replaces a value only while it still holds the scaffold's default, so a value
// the user set on purpose is left alone.
pub fn replace_config_default(
    path: &Path,
    section: &str,
    key: &str,
    expected: &str,
    value: &str,
) -> Result<bool> {
    let mut lines = ConfigLines::read(path)?;
    let Some((start, end)) = lines.section_range(section) else {
        return Ok(false);
    };
    for index in start + 1..end {
        let line = lines.text(index);
        let Some((indent, found)) = line_key(&line) else {
            continue;
        };
        if found == key && string_value_is(&line, expected) {
            let rendered = ConfigScalar::Text(value).render();
            lines.replace_assignment(index, format!("{}{} = {}", indent, found, rendered));
            lines.write(path)?;
            return Ok(true);
        }
    }
    Ok(false)
}

fn section_header(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if !trimmed.starts_with('[') || !trimmed.ends_with(']') || trimmed.starts_with("[[") {
        return None;
    }
    Some(trimmed[1..trimmed.len() - 1].trim().to_ascii_lowercase())
}

fn line_key(line: &str) -> Option<(String, String)> {
    let (left, _) = line.split_once('=')?;
    let key = normalize_key(left.trim());
    if key.is_empty() {
        return None;
    }
    let indent = left
        .chars()
        .take_while(|ch| ch.is_whitespace())
        .collect::<String>();
    Some((indent, key))
}

fn normalize_key(raw: &str) -> String {
    raw.trim().to_ascii_lowercase().replace('-', "_")
}

fn string_value_is(line: &str, expected: &str) -> bool {
    let Some((_, value)) = line.split_once('=') else {
        return false;
    };
    value.trim().trim_matches('"').trim_matches('\'').trim() == expected
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_file(name: &str, contents: &[u8]) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "sayuki-clus-config-edit-{}-{}-{}",
            std::process::id(),
            stamp,
            name
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("task.toml");
        fs::write(&path, contents).unwrap();
        path
    }

    #[test]
    fn writes_or_replaces_task_input_key() {
        let config = temp_file("write-task", b"[sample]\nengine = \"crest\"\n");
        set_config_value(
            &config,
            "sample",
            &["input", "input_path"],
            "input",
            ConfigScalar::Text("mol.gjf"),
        )
        .unwrap();
        let text = fs::read_to_string(&config).unwrap();
        assert!(text.contains("[sample]\ninput = \"mol.gjf\"\nengine = \"crest\""));

        set_config_value(
            &config,
            "sample",
            &["input", "input_path"],
            "input",
            ConfigScalar::Text("mol.inp"),
        )
        .unwrap();
        let text = fs::read_to_string(&config).unwrap();
        assert!(text.contains("input = \"mol.inp\""));
        assert!(!text.contains("mol.gjf"));
    }

    #[test]
    fn missing_sections_are_appended_after_existing_text() {
        let config = temp_file("append", b"[run]\ncharge = 0\n");
        set_config_value(
            &config,
            "scheduler",
            &["queue"],
            "queue",
            ConfigScalar::Text("cpu"),
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(&config).unwrap(),
            "[run]\ncharge = 0\n\n[scheduler]\nqueue = \"cpu\"\n"
        );
    }

    #[test]
    fn newlines_stay_on_one_escaped_line() {
        let config = temp_file("newline", b"[scheduler]\n");
        set_config_value(
            &config,
            "scheduler",
            &["prelude"],
            "prelude",
            ConfigScalar::Text("module load a\nmodule load b"),
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(&config).unwrap(),
            "[scheduler]\nprelude = \"module load a\\nmodule load b\"\n"
        );
    }

    #[test]
    fn multi_line_values_are_replaced_whole() {
        let config = temp_file(
            "multiline",
            b"[gaussian]\nsetup = '''\nexport A=1\nsource b\n'''\nbin = \"g16\"\n",
        );
        set_config_value(
            &config,
            "gaussian",
            &["setup"],
            "setup",
            ConfigScalar::Text("module load g16"),
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(&config).unwrap(),
            "[gaussian]\nsetup = \"module load g16\"\nbin = \"g16\"\n"
        );
    }

    #[test]
    fn legacy_comments_survive_and_bom_and_crlf_do_not() {
        let config = temp_file("legacy", b"\xEF\xBB\xBF[run]\r\n# c\r\ncharge = 0\r\n");
        set_config_value(
            &config,
            "run",
            &["charge"],
            "charge",
            ConfigScalar::Integer(1),
        )
        .unwrap();
        assert_eq!(
            fs::read(&config).unwrap(),
            b"[run]\n# c\ncharge = 1\n".to_vec()
        );

        // "中" in GBK, which has no UTF-8 reading.
        let config = temp_file("gbk", b"[run]\n# \xD6\xD0\ncharge = 0\n");
        set_config_value(
            &config,
            "run",
            &["charge"],
            "charge",
            ConfigScalar::Integer(2),
        )
        .unwrap();
        assert_eq!(
            fs::read(&config).unwrap(),
            b"[run]\n# \xD6\xD0\ncharge = 2\n".to_vec()
        );
    }

    #[test]
    fn first_value_reaches_array_of_tables_keys() {
        let config = temp_file(
            "array",
            b"[[calculation.level]]\nmethod = \"gfn2\"\nchrg = 0\n",
        );
        assert!(set_first_config_value(&config, "chrg", ConfigScalar::Integer(1)).unwrap());
        assert!(!set_first_config_value(&config, "uhf", ConfigScalar::Integer(1)).unwrap());
        assert!(fs::read_to_string(&config).unwrap().contains("chrg = 1"));
    }

    #[test]
    fn defaults_are_only_replaced_while_untouched() {
        let config = temp_file("default", b"[project]\ndefault_input = \"input.xyz\"\n");
        assert!(replace_config_default(
            &config,
            "project",
            "default_input",
            "input.xyz",
            "mol.gjf"
        )
        .unwrap());
        assert!(!replace_config_default(
            &config,
            "project",
            "default_input",
            "input.xyz",
            "other.gjf"
        )
        .unwrap());
        assert!(fs::read_to_string(&config).unwrap().contains("mol.gjf"));
    }
}
