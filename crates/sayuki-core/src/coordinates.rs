use crate::evidence::{gaussian_path, orca_path};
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

/// What a page may open: the coordinate formats, and the geometries a Gaussian log
/// or an ORCA output printed, so an optimization can be played back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StructureFile {
    Coordinates(CoordinateFormat),
    GaussianLog,
    OrcaOutput,
}

impl StructureFile {
    pub fn label(self) -> &'static str {
        match self {
            Self::Coordinates(format) => format.label(),
            Self::GaussianLog => "Gaussian log",
            Self::OrcaOutput => "ORCA output",
        }
    }
}

/// The frames of a file a person opened in a page, by its name and text. `.log`
/// and `.out` are told apart by their content, since both programs write both:
/// a Gaussian orientation table or ORCA's coordinate header. Each geometry of an
/// output carries the energy printed after it as `E`, in Hartree (the method's
/// total, such as MP2's, not a post-HF reference energy), and a comment
/// that says which geometry it is, so the frames write out as an ordinary XYZ
/// trajectory that `isostat` reads.
pub fn parse_structure_text(name: &str, text: &str) -> Result<(StructureFile, Vec<Frame>)> {
    const SUPPORTED: &str = "supported: .xyz, .gjf, .inp, and Gaussian or ORCA .log and .out";
    let path = Path::new(name);
    let kind = match extension(path).as_deref() {
        Some("xyz") => StructureFile::Coordinates(CoordinateFormat::Xyz),
        Some("gjf") => StructureFile::Coordinates(CoordinateFormat::GaussianInput),
        Some("inp") => StructureFile::Coordinates(CoordinateFormat::OrcaInput),
        Some("log" | "out") => {
            if text.contains("Input orientation:") || text.contains("Standard orientation:") {
                StructureFile::GaussianLog
            } else if text.contains("CARTESIAN COORDINATES (ANGSTROEM)") {
                StructureFile::OrcaOutput
            } else {
                return Err(SayukiError::new(format!(
                    "{name} holds no geometry a Gaussian log or an ORCA output prints"
                )));
            }
        }
        Some(other) => {
            return Err(SayukiError::new(format!(
                "{name}: .{other} files cannot be opened here; {SUPPORTED}"
            )))
        }
        None => {
            return Err(SayukiError::new(format!(
                "{name} has no extension; {SUPPORTED}"
            )))
        }
    };
    let path_frames = match kind {
        StructureFile::Coordinates(format) => {
            return Ok((kind, parse_coordinate_text(format, text, path)?))
        }
        StructureFile::GaussianLog => gaussian_path(text),
        StructureFile::OrcaOutput => orca_path(text),
    };
    let count = path_frames.len();
    let frames = path_frames
        .into_iter()
        .enumerate()
        .map(|(index, (atoms, energy))| {
            let mut comment = format!("{name} geometry {}/{count}", index + 1);
            if let Some(energy) = energy {
                comment.push_str(&format!(" E={energy:.10}"));
            }
            Frame {
                atoms,
                comment,
                source_index: index + 1,
                energy_hartree: energy,
                energy_key: energy.map(|_| "E".to_string()),
                charge: None,
                multiplicity: None,
                metadata: HashMap::new(),
            }
        })
        .collect::<Vec<_>>();
    if frames.is_empty() {
        return Err(SayukiError::new(format!(
            "{name} is a {} whose geometries could not be read",
            kind.label()
        )));
    }
    Ok((kind, frames))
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
        if first_coord
            .is_none_or(|line_idx| parse_gaussian_coordinate_line(lines[line_idx]).is_none())
        {
            continue;
        }
        let mut atoms = parse_coordinate_block_until_blank(path, &lines, idx + 1)?;
        if gaussian_route_in_bohr(&lines[..idx]) {
            to_angstrom(&mut atoms);
        }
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
        let mut atoms = parse_orca_coordinate_block(path, &lines, idx + 1)?;
        if orca_input_in_bohr(&lines[..idx]) {
            to_angstrom(&mut atoms);
        }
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

/// Bohr in Ångström (CODATA 2018), for inputs that give their coordinates in
/// bohr. Every frame this module returns is in Ångström (issue #20).
pub const BOHR_ANGSTROM: f64 = 0.529_177_210_903;

fn to_angstrom(atoms: &mut [Atom]) {
    for atom in atoms {
        atom.x *= BOHR_ANGSTROM;
        atom.y *= BOHR_ANGSTROM;
        atom.z *= BOHR_ANGSTROM;
    }
}

// Gaussian reads Cartesian coordinates in bohr under `Units=AU` or `Units=Bohr`,
// also written `Units(AU)` or `Units=(AU,Rad)`, in the route section: the lines
// from the first `#` to the blank line after it.
pub fn gaussian_route_in_bohr(lines: &[&str]) -> bool {
    let Some(start) = lines
        .iter()
        .position(|line| line.trim_start().starts_with('#'))
    else {
        return false;
    };
    let route = lines[start..]
        .iter()
        .take_while(|line| !line.trim().is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    let Some(at) = route.find("units") else {
        return false;
    };
    route[at + "units".len()..]
        .trim_start_matches([' ', '=', '(', ','])
        .split(|ch: char| ch == ')' || ch.is_whitespace())
        .next()
        .unwrap_or("")
        .split(',')
        .any(|option| matches!(option.trim(), "au" | "bohr"))
}

// ORCA reads coordinates in bohr under the simple keyword `Bohrs` on a `!` line
// before the coordinate block; `Angs`, the default, after it on a later line
// wins as the last word does.
pub fn orca_input_in_bohr(lines: &[&str]) -> bool {
    let mut bohr = false;
    for line in lines {
        let Some(keywords) = line.trim_start().strip_prefix('!') else {
            continue;
        };
        for word in keywords.split_whitespace() {
            if word.eq_ignore_ascii_case("bohrs") {
                bohr = true;
            } else if word.eq_ignore_ascii_case("angs") {
                bohr = false;
            }
        }
    }
    bohr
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
        let atom = parse_gaussian_coordinate_line(trimmed).ok_or_else(|| {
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

// A Gaussian Cartesian line is `element [freeze-code] x y z [layer ...]` (issue
// #19). The freeze code is an integer, 0 or -1 for an optimization or a negative
// fragment number, and what follows z is ONIOM layer letters, never a number, so
// an integer second field with a number in the fifth is the freeze code, which an
// XYZ frame cannot hold and is left out. Without it the line is read as XYZ.
fn parse_gaussian_coordinate_line(line: &str) -> Option<Atom> {
    let parts = line.split_whitespace().collect::<Vec<_>>();
    let frozen = parts.len() >= 5
        && parts[1].parse::<i32>().is_ok()
        && parts[2..5].iter().all(|part| parse_float(part).is_ok());
    if !frozen {
        return parse_coordinate_line(line);
    }
    parse_coordinate_line(&format!("{} {}", parts[0], parts[2..].join(" ")))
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

    // A page opens outputs by content, and their frames write out as a trajectory
    // isostat reads: the energy in the comment, in Hartree.
    #[test]
    fn a_page_opens_outputs_as_trajectories() {
        let out = "CARTESIAN COORDINATES (ANGSTROEM)\n---------------------------------\n  C      0.000000    0.000000    0.100000\n  O      0.000000    0.000000    1.200000\n\nFINAL SINGLE POINT ENERGY      -113.5\nCARTESIAN COORDINATES (ANGSTROEM)\n---------------------------------\n  C      0.000000    0.000000    0.200000\n  O      0.000000    0.000000    1.200000\n\n";
        let (kind, frames) = parse_structure_text("co.log", out).unwrap();
        assert_eq!(kind, StructureFile::OrcaOutput);
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].comment, "co.log geometry 1/2 E=-113.5000000000");
        assert_eq!(frames[0].energy_hartree, Some(-113.5));
        assert_eq!(frames[1].comment, "co.log geometry 2/2");
        let reread = crate::xyz::parse_xyz(
            &crate::xyz::xyz_frame_text(&frames[0], None),
            "co.xyz",
            None,
        )
        .unwrap();
        assert_eq!(reread[0].energy_hartree, Some(-113.5));

        let (kind, frames) = parse_structure_text(
            "water.xyz",
            "3\nwater\nO 0 0 0\nH 0 0 0.96\nH 0.93 0 -0.24\n",
        )
        .unwrap();
        assert_eq!(kind.label(), "XYZ");
        assert_eq!(frames.len(), 1);
        let error = parse_structure_text("notes.log", "nothing here").unwrap_err();
        assert!(error.to_string().contains("holds no geometry"), "{error}");
        let error = parse_structure_text("water.mol2", "").unwrap_err();
        assert!(
            error.to_string().contains(".mol2 files cannot be opened"),
            "{error}"
        );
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

    // Issue #19: a freeze code between the element and x is its own column, so
    // the H-H distance stays 0.74 with 0, -1, or no code.
    #[test]
    fn gaussian_freeze_codes_are_not_coordinates() {
        for (first, second) in [("0", "0"), ("-1", "0"), ("", ""), ("0", "")] {
            let text =
                format!("# HF/STO-3G Opt\n\nH2\n\n0 1\nH {first} 0 0 0\nH {second} 0 0 0.74 L\n\n");
            let frames = parse("flags.gjf", &text).unwrap();
            let atoms = &frames[0].atoms;
            assert_eq!(
                (atoms[1].x, atoms[1].y, atoms[1].z),
                (0.0, 0.0, 0.74),
                "{text}"
            );
            assert_eq!(atoms[1].extra, vec!["L".to_string()], "{text}");
        }
    }

    // Issue #20: an input in bohr gives the same geometry in Ångström as one in
    // Ångström.
    #[test]
    fn inputs_in_bohr_are_read_in_angstrom() {
        let expected = 1.4 * BOHR_ANGSTROM;
        for (name, text) in [
            (
                "bohr.gjf",
                "# HF/STO-3G Units=AU\n\nH2\n\n0 1\nH 0 0 0\nH 0 0 1.4\n\n",
            ),
            (
                "bohr.gjf",
                "#p hf/sto-3g\n# units=(bohr,rad)\n\nH2\n\n0 1\nH 0 0 0\nH 0 0 1.4\n\n",
            ),
            (
                "bohr.gjf",
                "# HF/STO-3G Units(AU)\n\nH2\n\n0 1\nH 0 0 0\nH 0 0 1.4\n\n",
            ),
            (
                "bohr.inp",
                "! HF STO-3G Bohrs\n* xyz 0 1\nH 0 0 0\nH 0 0 1.4\n*\n",
            ),
        ] {
            let frames = parse(name, text).unwrap();
            assert!((frames[0].atoms[1].z - expected).abs() < 1e-12, "{text}");
        }
        for (name, text) in [
            ("ang.gjf", "# HF/STO-3G Units=Ang\n\nH2\n\n0 1\nH 0 0 0\nH 0 0 1.4\n\n"),
            ("ang.gjf", "# HF/STO-3G\n\nunits in bohr are not asked for here\n\n0 1\nH 0 0 0\nH 0 0 1.4\n\n"),
            ("ang.inp", "! HF STO-3G Angs\n* xyz 0 1\nH 0 0 0\nH 0 0 1.4\n*\n"),
            ("ang.inp", "! HF STO-3G Bohrs\n! Angs\n* xyz 0 1\nH 0 0 0\nH 0 0 1.4\n*\n"),
        ] {
            let frames = parse(name, text).unwrap();
            assert_eq!(frames[0].atoms[1].z, 1.4, "{text}");
        }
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
