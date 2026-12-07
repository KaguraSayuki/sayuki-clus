use crate::xyz::{parse_float, parse_xyz, Atom, Frame};
use crate::{Result, SayukiError};
use std::collections::HashMap;
use std::path::Path;

// This module is the single import boundary for user-provided coordinate
// files. Internal stages still exchange canonical XYZ `Frame` values, but the
// first input a user drops into a project may come from a modelling program
// such as GaussView or an ORCA input file. Keeping that conversion here avoids
// teaching every backend, generator, and scheduler path about foreign file
// syntax. Reading the file is the engine's `coordinates::read_coordinate_frames`:
// core receives the text and the path, which names the frames and the errors.

/// A coordinate file format, chosen by extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoordinateFormat {
    Xyz,
    GaussianInput,
    OrcaInput,
}

impl CoordinateFormat {
    /// The format of `path`, or the error that names the supported ones. This
    /// comes before any read, so a wrong extension is reported even for a file
    /// that does not exist.
    pub fn from_path(path: &Path) -> Result<Self> {
        match extension(path).as_deref() {
            Some("xyz") => Ok(Self::Xyz),
            Some("gjf") => Ok(Self::GaussianInput),
            Some("inp") => Ok(Self::OrcaInput),
            Some(ext) => Err(SayukiError::new(format!(
                "unsupported coordinate input format .{} for {}; supported formats: .xyz, .gjf, .inp",
                ext,
                path.display()
            ))),
            None => Err(SayukiError::new(format!(
                "coordinate input {} has no extension; supported formats: .xyz, .gjf, .inp",
                path.display()
            ))),
        }
    }

    /// The name read errors use, as in "Gaussian input file not found: ...".
    pub fn label(self) -> &'static str {
        match self {
            Self::Xyz => "XYZ",
            Self::GaussianInput => "Gaussian input",
            Self::OrcaInput => "ORCA input",
        }
    }
}

/// Parse the text of a coordinate file read from `path`.
pub fn parse_coordinate_text(
    format: CoordinateFormat,
    text: &str,
    path: &Path,
) -> Result<Vec<Frame>> {
    match format {
        CoordinateFormat::Xyz => parse_xyz(text, &path.display().to_string(), None),
        CoordinateFormat::GaussianInput => parse_gaussian_input(text, path),
        CoordinateFormat::OrcaInput => parse_orca_input(text, path),
    }
}

fn extension(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|item| item.to_str())
        .map(|item| item.to_ascii_lowercase())
}

fn parse_charge_multiplicity(line: &str) -> Option<(i32, i32)> {
    let mut tokens = line.split_whitespace();
    let charge = tokens.next()?.parse::<i32>().ok()?;
    let multiplicity = tokens.next()?.parse::<i32>().ok()?;
    (multiplicity >= 1).then_some((charge, multiplicity))
}

fn parse_gaussian_input(text: &str, path: &Path) -> Result<Vec<Frame>> {
    let lines = text.lines().collect::<Vec<_>>();
    for (idx, line) in lines.iter().enumerate() {
        let Some((charge, multiplicity)) = parse_charge_multiplicity(line.trim()) else {
            continue;
        };
        let first_coord = next_non_empty_line(&lines, idx + 1);
        if first_coord.is_none_or(|line_idx| parse_coordinate_line(lines[line_idx]).is_none()) {
            continue;
        }
        let atoms = parse_coordinate_block_until_blank(path, &lines, idx + 1)?;
        return Ok(vec![coordinate_frame(
            atoms,
            charge,
            multiplicity,
            "gjf",
            path,
        )]);
    }

    Err(SayukiError::new(format!(
        "{} does not contain a supported Gaussian Cartesian coordinate block",
        path.display()
    )))
}

fn parse_orca_input(text: &str, path: &Path) -> Result<Vec<Frame>> {
    let lines = text.lines().collect::<Vec<_>>();
    let mut saw_xyzfile = false;

    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if !trimmed.starts_with('*') {
            continue;
        }
        let tokens = trimmed[1..].split_whitespace().collect::<Vec<_>>();
        let Some(kind) = tokens.first() else {
            continue;
        };
        if kind.eq_ignore_ascii_case("xyzfile") {
            saw_xyzfile = true;
            continue;
        }
        if !kind.eq_ignore_ascii_case("xyz") {
            continue;
        }
        if tokens.len() < 3 {
            return Err(SayukiError::new(format!(
                "{}:{}: ORCA '* xyz' block needs charge and multiplicity",
                path.display(),
                idx + 1
            )));
        }
        let charge = tokens[1].parse::<i32>().map_err(|_| {
            SayukiError::new(format!(
                "{}:{}: invalid ORCA charge '{}'",
                path.display(),
                idx + 1,
                tokens[1]
            ))
        })?;
        let multiplicity = tokens[2].parse::<i32>().map_err(|_| {
            SayukiError::new(format!(
                "{}:{}: invalid ORCA multiplicity '{}'",
                path.display(),
                idx + 1,
                tokens[2]
            ))
        })?;
        if multiplicity < 1 {
            return Err(SayukiError::new(format!(
                "{}:{}: ORCA multiplicity must be positive",
                path.display(),
                idx + 1
            )));
        }
        let atoms = parse_orca_coordinate_block(path, &lines, idx + 1)?;
        return Ok(vec![coordinate_frame(
            atoms,
            charge,
            multiplicity,
            "inp",
            path,
        )]);
    }

    if saw_xyzfile {
        return Err(SayukiError::new(format!(
            "{} uses ORCA xyzfile input; import the referenced XYZ directly or replace it with an inline '* xyz charge multiplicity' block",
            path.display()
        )));
    }
    Err(SayukiError::new(format!(
        "{} does not contain a supported ORCA inline '* xyz' coordinate block",
        path.display()
    )))
}

fn next_non_empty_line(lines: &[&str], start: usize) -> Option<usize> {
    (start..lines.len()).find(|idx| !lines[*idx].trim().is_empty())
}

fn parse_coordinate_block_until_blank(
    path: &Path,
    lines: &[&str],
    start: usize,
) -> Result<Vec<Atom>> {
    let mut atoms = Vec::new();
    for (idx, line) in lines.iter().enumerate().skip(start) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        let atom = parse_coordinate_line(trimmed).ok_or_else(|| {
            SayukiError::new(format!(
                "{}:{}: Gaussian coordinate line needs symbol x y z",
                path.display(),
                idx + 1
            ))
        })?;
        atoms.push(atom);
    }
    ensure_non_empty_atoms(path, atoms)
}

fn parse_orca_coordinate_block(path: &Path, lines: &[&str], start: usize) -> Result<Vec<Atom>> {
    let mut atoms = Vec::new();
    for (idx, line) in lines.iter().enumerate().skip(start) {
        let trimmed = line.trim();
        if trimmed.starts_with('*') {
            break;
        }
        if trimmed.is_empty() {
            continue;
        }
        let atom = parse_coordinate_line(trimmed).ok_or_else(|| {
            SayukiError::new(format!(
                "{}:{}: ORCA coordinate line needs symbol x y z",
                path.display(),
                idx + 1
            ))
        })?;
        atoms.push(atom);
    }
    ensure_non_empty_atoms(path, atoms)
}

fn ensure_non_empty_atoms(path: &Path, atoms: Vec<Atom>) -> Result<Vec<Atom>> {
    if atoms.is_empty() {
        Err(SayukiError::new(format!(
            "{} coordinate block contains no atoms",
            path.display()
        )))
    } else {
        Ok(atoms)
    }
}

fn parse_coordinate_line(line: &str) -> Option<Atom> {
    let parts = line.split_whitespace().collect::<Vec<_>>();
    if parts.len() < 4 {
        return None;
    }
    let symbol = normalize_atom_symbol(parts[0])?;
    let x = parse_float(parts[1]).ok()?;
    let y = parse_float(parts[2]).ok()?;
    let z = parse_float(parts[3]).ok()?;
    Some(Atom {
        symbol,
        x,
        y,
        z,
        extra: parts[4..].iter().map(|item| item.to_string()).collect(),
    })
}

fn normalize_atom_symbol(raw: &str) -> Option<String> {
    if let Ok(number) = raw.parse::<usize>() {
        return atomic_number_symbol(number).map(str::to_string);
    }
    let letters = raw
        .chars()
        .take_while(|ch| ch.is_ascii_alphabetic())
        .take(2)
        .collect::<String>();
    if letters.is_empty() {
        return None;
    }
    let mut chars = letters.chars();
    let first = chars.next()?.to_ascii_uppercase();
    let second = chars.next().map(|ch| ch.to_ascii_lowercase());
    let mut symbol = first.to_string();
    if let Some(ch) = second {
        symbol.push(ch);
    }
    Some(symbol)
}

pub fn atomic_number(symbol: &str) -> Option<usize> {
    SYMBOLS
        .iter()
        .position(|item| *item == symbol)
        .filter(|number| *number > 0)
}

pub fn atomic_number_symbol(number: usize) -> Option<&'static str> {
    SYMBOLS.get(number).copied().filter(|item| !item.is_empty())
}

const SYMBOLS: &[&str] = &[
    "", "H", "He", "Li", "Be", "B", "C", "N", "O", "F", "Ne", "Na", "Mg", "Al", "Si", "P", "S",
    "Cl", "Ar", "K", "Ca", "Sc", "Ti", "V", "Cr", "Mn", "Fe", "Co", "Ni", "Cu", "Zn", "Ga", "Ge",
    "As", "Se", "Br", "Kr", "Rb", "Sr", "Y", "Zr", "Nb", "Mo", "Tc", "Ru", "Rh", "Pd", "Ag", "Cd",
    "In", "Sn", "Sb", "Te", "I", "Xe", "Cs", "Ba", "La", "Ce", "Pr", "Nd", "Pm", "Sm", "Eu", "Gd",
    "Tb", "Dy", "Ho", "Er", "Tm", "Yb", "Lu", "Hf", "Ta", "W", "Re", "Os", "Ir", "Pt", "Au", "Hg",
    "Tl", "Pb", "Bi", "Po", "At", "Rn", "Fr", "Ra", "Ac", "Th", "Pa", "U", "Np", "Pu", "Am", "Cm",
    "Bk", "Cf", "Es", "Fm", "Md", "No", "Lr", "Rf", "Db", "Sg", "Bh", "Hs", "Mt", "Ds", "Rg", "Cn",
    "Nh", "Fl", "Mc", "Lv", "Ts", "Og",
];

fn coordinate_frame(
    atoms: Vec<Atom>,
    charge: i32,
    multiplicity: i32,
    format: &'static str,
    path: &Path,
) -> Frame {
    let mut metadata = HashMap::new();
    metadata.insert("source_format".to_string(), format.to_string());
    metadata.insert(
        "source_file".to_string(),
        path.to_string_lossy().to_string(),
    );
    Frame {
        atoms,
        comment: format!(
            "{} {} source_format={} source_file={}",
            charge,
            multiplicity,
            format,
            quote_comment_value(&path.to_string_lossy())
        ),
        source_index: 1,
        energy_hartree: None,
        energy_key: None,
        charge: Some(charge),
        multiplicity: Some(multiplicity),
        metadata,
    }
}

fn quote_comment_value(value: &str) -> String {
    if value
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | '/' | ':' | '+'))
    {
        value.to_string()
    } else {
        format!("'{}'", value.replace('\\', "\\\\").replace('\'', "\\'"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(name: &str, text: &str) -> Result<Vec<Frame>> {
        let path = Path::new(name);
        parse_coordinate_text(CoordinateFormat::from_path(path)?, text, path)
    }

    #[test]
    fn reads_gaussian_input_cartesian_block() {
        let frames = parse(
            "molecule.gjf",
            "%chk=molecule.chk\n#p b3lyp/6-31g(d) opt\n\nWater\n\n-1 2\nO 0.0 0.0 0.0\nH 0.0 0.0 0.9\nH 0.8 0.0 -0.3\n\n",
        )
        .unwrap();
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].charge, Some(-1));
        assert_eq!(frames[0].multiplicity, Some(2));
        assert_eq!(frames[0].atoms[0].symbol, "O");
    }

    #[test]
    fn reads_orca_inline_xyz_block() {
        let frames = parse(
            "molecule.inp",
            "! B97-3c Opt\n* xyz 0 1\n8 0.0 0.0 0.0\nH 0.0 0.0 0.9\nH 0.8 0.0 -0.3\n*\n",
        )
        .unwrap();
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].multiplicity, Some(1));
        assert_eq!(frames[0].atoms[0].symbol, "O");
    }

    #[test]
    fn rejects_orca_xyzfile_input() {
        let err = parse("molecule.inp", "! sp\n* xyzfile 0 1 molecule.xyz\n").unwrap_err();
        assert!(err.to_string().contains("xyzfile"));
    }

    #[test]
    fn rejects_unknown_extensions_before_reading() {
        let err = CoordinateFormat::from_path(Path::new("molecule.mol")).unwrap_err();
        assert!(err
            .to_string()
            .contains("unsupported coordinate input format .mol"));
    }
}
