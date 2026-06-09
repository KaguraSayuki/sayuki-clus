use crate::{Result, SayukiError};
use regex::Regex;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

pub(crate) const FLOAT_PATTERN: &str = r"[-+]?(?:\d+(?:\.\d*)?|\.\d+)(?:[EeDd][-+]?\d+)?";
pub const DEFAULT_ENERGY_KEYS: &[&str] = &[
    "E",
    "Energy",
    "energy",
    "G",
    "FreeEnergy",
    "free_energy",
    "Gibbs",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Atom {
    pub symbol: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub extra: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub atoms: Vec<Atom>,
    pub comment: String,
    pub source_index: usize,
    pub energy_hartree: Option<f64>,
    pub charge: Option<i32>,
    pub multiplicity: Option<i32>,
    pub metadata: HashMap<String, String>,
}

impl Frame {
    pub fn atom_count(&self) -> usize {
        self.atoms.len()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CommentData {
    pub energy_hartree: Option<f64>,
    pub charge: Option<i32>,
    pub multiplicity: Option<i32>,
    pub metadata: HashMap<String, String>,
}

pub fn parse_float(raw: &str) -> Result<f64> {
    let cleaned = raw
        .trim()
        .trim_end_matches(',')
        .trim_end_matches(';')
        .replace(['D', 'd'], "E");
    Ok(cleaned.parse::<f64>()?)
}

fn parse_int_token(raw: &str) -> Option<i32> {
    let token = raw.trim();
    if token.is_empty() {
        return None;
    }
    token.parse::<i32>().ok().filter(|_| {
        token
            .chars()
            .enumerate()
            .all(|(idx, ch)| ch.is_ascii_digit() || (idx == 0 && (ch == '-' || ch == '+')))
    })
}

pub fn parse_comment(comment: &str, energy_keys: Option<&[String]>) -> Result<CommentData> {
    let keys: Vec<String> = energy_keys.map(|items| items.to_vec()).unwrap_or_else(|| {
        DEFAULT_ENERGY_KEYS
            .iter()
            .map(|item| item.to_string())
            .collect()
    });
    let mut metadata = HashMap::new();

    let kv_re = Regex::new(r#"([A-Za-z_][A-Za-z0-9_.-]*)\s*=\s*("[^"]*"|'[^']*'|\S+)"#)?;
    for caps in kv_re.captures_iter(comment) {
        let key = caps.get(1).map(|m| m.as_str()).unwrap_or_default();
        let value = caps
            .get(2)
            .map(|m| m.as_str())
            .unwrap_or_default()
            .trim_matches('"')
            .trim_matches('\'')
            .trim_end_matches(',')
            .trim_end_matches(';');
        metadata.insert(key.to_string(), value.to_string());
    }

    let tokens: Vec<&str> = comment.split_whitespace().collect();
    let charge = tokens.first().and_then(|token| parse_int_token(token));
    let multiplicity = tokens
        .get(1)
        .and_then(|token| parse_int_token(token))
        .filter(|value| *value >= 1);

    let mut energy = None;
    for key in &keys {
        if let Some(value) = metadata.get(key) {
            if let Ok(parsed) = parse_float(value) {
                energy = Some(parsed);
                break;
            }
        }
    }

    if energy.is_none() && !keys.is_empty() {
        let labels = keys
            .iter()
            .map(|key| regex::escape(key))
            .collect::<Vec<_>>()
            .join("|");
        let pattern = format!(r"(?i)\b(?:{})\b\s*(?:=|:)\s*({})", labels, FLOAT_PATTERN);
        let label_re = Regex::new(&pattern)?;
        if let Some(caps) = label_re.captures(comment) {
            energy = Some(parse_float(caps.get(1).unwrap().as_str())?);
        }
    }

    if energy.is_none() {
        let energy_re = Regex::new(&format!(r"(?i)\bEnergy\b\s*(?:=|:)\s*({})", FLOAT_PATTERN))?;
        if let Some(caps) = energy_re.captures(comment) {
            energy = Some(parse_float(caps.get(1).unwrap().as_str())?);
        }
    }

    if energy.is_none() && tokens.len() == 1 {
        if let Ok(parsed) = parse_float(tokens[0]) {
            energy = Some(parsed);
        }
    }

    Ok(CommentData {
        energy_hartree: energy,
        charge,
        multiplicity,
        metadata,
    })
}

pub fn read_xyz(path: impl AsRef<Path>, energy_keys: Option<&[String]>) -> Result<Vec<Frame>> {
    let path = path.as_ref();
    let bytes = fs::read(path).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            SayukiError::new(format!("XYZ file not found: {}", path.display()))
        } else {
            SayukiError::new(format!("failed to read {}: {}", path.display(), err))
        }
    })?;
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    let mut frames = Vec::new();
    let mut line_no = 0usize;
    let mut frame_index = 1usize;

    while line_no < lines.len() {
        if lines[line_no].trim().is_empty() {
            line_no += 1;
            continue;
        }

        let count_line = lines[line_no].trim();
        let atom_count = count_line
            .split_whitespace()
            .next()
            .ok_or_else(|| {
                SayukiError::new(format!(
                    "{}:{}: expected atom count",
                    path.display(),
                    line_no + 1
                ))
            })?
            .parse::<isize>()
            .map_err(|_| {
                SayukiError::new(format!(
                    "{}:{}: expected atom count, got {:?}",
                    path.display(),
                    line_no + 1,
                    count_line
                ))
            })?;
        if atom_count < 0 {
            return Err(SayukiError::new(format!(
                "{}:{}: atom count cannot be negative",
                path.display(),
                line_no + 1
            )));
        }
        let atom_count = atom_count as usize;

        let comment_line_no = line_no + 1;
        if comment_line_no >= lines.len() {
            return Err(SayukiError::new(format!(
                "{}:{}: missing XYZ comment line",
                path.display(),
                line_no + 1
            )));
        }
        let comment = lines[comment_line_no].to_string();

        let first_atom_line = line_no + 2;
        let mut atoms = Vec::with_capacity(atom_count);
        for offset in 0..atom_count {
            let atom_line_no = first_atom_line + offset;
            if atom_line_no >= lines.len() {
                return Err(SayukiError::new(format!(
                    "{}:{}: frame ended before {} atoms were read",
                    path.display(),
                    line_no + 1,
                    atom_count
                )));
            }
            let parts: Vec<&str> = lines[atom_line_no].split_whitespace().collect();
            if parts.len() < 4 {
                return Err(SayukiError::new(format!(
                    "{}:{}: atom line needs symbol x y z",
                    path.display(),
                    atom_line_no + 1
                )));
            }
            atoms.push(Atom {
                symbol: parts[0].to_string(),
                x: parse_float(parts[1]).map_err(|_| {
                    SayukiError::new(format!(
                        "{}:{}: invalid atom coordinate",
                        path.display(),
                        atom_line_no + 1
                    ))
                })?,
                y: parse_float(parts[2]).map_err(|_| {
                    SayukiError::new(format!(
                        "{}:{}: invalid atom coordinate",
                        path.display(),
                        atom_line_no + 1
                    ))
                })?,
                z: parse_float(parts[3]).map_err(|_| {
                    SayukiError::new(format!(
                        "{}:{}: invalid atom coordinate",
                        path.display(),
                        atom_line_no + 1
                    ))
                })?,
                extra: parts[4..].iter().map(|item| item.to_string()).collect(),
            });
        }

        let parsed = parse_comment(&comment, energy_keys)?;
        frames.push(Frame {
            atoms,
            comment,
            source_index: frame_index,
            energy_hartree: parsed.energy_hartree,
            charge: parsed.charge,
            multiplicity: parsed.multiplicity,
            metadata: parsed.metadata,
        });

        frame_index += 1;
        line_no = first_atom_line + atom_count;
    }

    if frames.is_empty() {
        return Err(SayukiError::new(format!(
            "XYZ file contains no frames: {}",
            path.display()
        )));
    }
    Ok(frames)
}

pub fn format_atom(atom: &Atom) -> String {
    let base = format!(
        "{:<2} {:16.10} {:16.10} {:16.10}",
        atom.symbol, atom.x, atom.y, atom.z
    );
    if atom.extra.is_empty() {
        base
    } else {
        format!("{} {}", base, atom.extra.join(" "))
    }
}

pub fn xyz_frame_text(frame: &Frame, comment: Option<&str>) -> String {
    let mut out = String::new();
    out.push_str(&format!("{}\n", frame.atoms.len()));
    out.push_str(comment.unwrap_or(&frame.comment));
    out.push('\n');
    for atom in &frame.atoms {
        out.push_str(&format_atom(atom));
        out.push('\n');
    }
    out
}

pub fn write_xyz(path: impl AsRef<Path>, frames: &[(Frame, Option<String>)]) -> Result<()> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let mut out = String::new();
    for (frame, comment) in frames {
        out.push_str(&xyz_frame_text(frame, comment.as_deref()));
    }
    fs::write(path, out)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(name: &str) -> std::path::PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "sayuki-clus-{}-{}-{}",
            std::process::id(),
            stamp,
            name
        ))
    }

    #[test]
    fn parses_comment_energy_variants() {
        let parsed = parse_comment("0 1 Energy = -40.125 a.u.", None).unwrap();
        assert_eq!(parsed.charge, Some(0));
        assert_eq!(parsed.multiplicity, Some(1));
        assert_eq!(parsed.energy_hartree, Some(-40.125));

        let parsed = parse_comment("-12.5", None).unwrap();
        assert_eq!(parsed.energy_hartree, Some(-12.5));

        let parsed = parse_comment("0 1 E=-1.0", None).unwrap();
        assert_eq!(parsed.energy_hartree, Some(-1.0));
    }

    #[test]
    fn reads_multiframe_xyz_with_blank_lines() {
        let path = temp_path("multi.xyz");
        fs::write(
            &path,
            "\n2\n0 1 E=-1.0\nH 0 0 0\nH 0 0 1\n\n1\nEnergy = -0.5 a.u.\nHe 0 0 0\n",
        )
        .unwrap();
        let frames = read_xyz(&path, None).unwrap();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].atom_count(), 2);
        assert_eq!(frames[1].source_index, 2);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn rejects_bad_atom_count() {
        let path = temp_path("bad.xyz");
        fs::write(&path, "not-a-count\ncomment\n").unwrap();
        let err = read_xyz(&path, None).unwrap_err();
        assert!(err.to_string().contains("expected atom count"));
        let _ = fs::remove_file(path);
    }
}
