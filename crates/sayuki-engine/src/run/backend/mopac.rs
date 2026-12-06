use super::{generated_input_path, shell_word, FrameSpinState};
use crate::run::RunOptions;
use sayuki_core::xyz::{parse_float, Atom, Frame};
use sayuki_core::{Result, SayukiError};
use std::path::{Path, PathBuf};

pub(super) const ENERGY_REGEX: &str = r"(?i)FINAL HEAT OF FORMATION\s*=\s*([-+0-9.EeDd]+)\s*KCAL";

fn keyword_present(keywords: &str, wanted: &str) -> bool {
    keywords.split_whitespace().any(|item| {
        let name = item
            .split_once('=')
            .map(|(name, _)| name)
            .unwrap_or(item)
            .trim_matches(|ch: char| !ch.is_ascii_alphanumeric());
        name.eq_ignore_ascii_case(wanted)
    })
}

fn spin_keyword(multiplicity: i32) -> String {
    let spin_twice = multiplicity - 1;
    if spin_twice % 2 == 0 {
        format!("MS={}", spin_twice / 2)
    } else {
        format!("MS={}.5", spin_twice / 2)
    }
}

fn build_keywords(options: &RunOptions, spin: FrameSpinState) -> Result<String> {
    let trimmed = options.mopac_keywords.trim();
    if trimmed.is_empty() {
        return Err(SayukiError::new("--mopac-keywords cannot be empty"));
    }
    if spin.multiplicity < 1 {
        return Err(SayukiError::new("--multiplicity must be positive"));
    }

    let mut keywords = trimmed.to_string();
    if spin.charge != 0 && !keyword_present(&keywords, "CHARGE") {
        keywords.push_str(&format!(" CHARGE={}", spin.charge));
    }
    if spin.multiplicity > 1 && !keyword_present(&keywords, "MS") {
        keywords.push(' ');
        keywords.push_str(&spin_keyword(spin.multiplicity));
    }
    if (spin.uhf > 0 || spin.multiplicity > 1) && !keyword_present(&keywords, "UHF") {
        keywords.push_str(" UHF");
    }
    Ok(keywords)
}

pub(super) fn validate_options(options: &RunOptions) -> Result<()> {
    generated_input_path(&options.mopac_input, "--mopac-input-name")?;
    build_keywords(
        options,
        FrameSpinState {
            charge: options.charge.unwrap_or(0),
            multiplicity: options.multiplicity.unwrap_or(1),
            uhf: options.uhf.unwrap_or(0),
        },
    )?;
    Ok(())
}

fn build_input(options: &RunOptions, frame: &Frame, spin: FrameSpinState) -> Result<String> {
    generated_input_path(&options.mopac_input, "--mopac-input-name")?;

    let mut text = String::new();
    text.push_str(&build_keywords(options, spin)?);
    text.push('\n');
    let title = options.mopac_title.trim();
    text.push_str(if title.is_empty() {
        "SayukiClus frame"
    } else {
        title
    });
    text.push('\n');
    text.push_str(&format!("source_index={}\n", frame.source_index));
    for atom in &frame.atoms {
        text.push_str(&format!(
            "{:<3} {:>16.8} 1 {:>16.8} 1 {:>16.8} 1\n",
            atom.symbol, atom.x, atom.y, atom.z
        ));
    }

    let extra = options.mopac_extra_lines.trim();
    if !extra.is_empty() {
        text.push_str(extra);
        if !extra.ends_with('\n') {
            text.push('\n');
        }
    }
    Ok(text)
}

pub(super) fn output_stem(input: &Path) -> PathBuf {
    let mut output = input.to_path_buf();
    if matches!(
        input.extension().and_then(|ext| ext.to_str()),
        Some(ext) if ext.eq_ignore_ascii_case("mop")
            || ext.eq_ignore_ascii_case("dat")
            || ext.eq_ignore_ascii_case("arc")
    ) {
        output.set_extension("");
    }
    output
}

pub(super) fn build_command(options: &RunOptions) -> Result<String> {
    let input = generated_input_path(&options.mopac_input, "--mopac-input-name")?;
    let mut command = options.mopac_bin.trim().to_string();
    if command.is_empty() {
        return Err(SayukiError::new("--mopac-bin cannot be empty"));
    }
    command.push(' ');
    command.push_str(&shell_word(&input.to_string_lossy()));
    let stem = output_stem(&input);
    let out = stem.with_extension("out").to_string_lossy().to_string();
    let arc = stem.with_extension("arc").to_string_lossy().to_string();
    command.push_str(" && if test -f ");
    command.push_str(&shell_word(&out));
    command.push_str("; then cat ");
    command.push_str(&shell_word(&out));
    command.push_str("; fi && if test -f ");
    command.push_str(&shell_word(&arc));
    command.push_str("; then cat ");
    command.push_str(&shell_word(&arc));
    command.push_str("; fi");
    Ok(command)
}

pub(super) fn input_files(
    options: &RunOptions,
    frame: &Frame,
    spin: FrameSpinState,
) -> Result<Vec<(PathBuf, String)>> {
    Ok(vec![(
        generated_input_path(&options.mopac_input, "--mopac-input-name")?,
        build_input(options, frame, spin)?,
    )])
}

pub(super) fn log_failure(log_text: &str) -> Option<String> {
    if log_text.contains("CALCULATION ABANDONED")
        || log_text.contains("UNABLE TO ACHIEVE SCF")
        || log_text.contains("NOT ENOUGH TIME FOR ANOTHER CYCLE")
    {
        Some("MOPAC reported an unsuccessful calculation".to_string())
    } else {
        None
    }
}

pub(super) fn frame_from_text(text: &str, input_frame: &Frame) -> Option<Frame> {
    let atoms = last_coordinate_block(text, input_frame)?;
    let mut frame = input_frame.clone();
    frame.atoms = atoms;
    Some(frame)
}

fn last_coordinate_block(text: &str, input_frame: &Frame) -> Option<Vec<Atom>> {
    let mut last = None;
    let mut current = Vec::new();
    let expected = input_frame.atoms.len();
    for line in text.lines() {
        if let Some(atom) = parse_atom_line(line) {
            current.push(atom);
            if current.len() == expected {
                last = Some(symbols_from_input(current.clone(), input_frame));
                current.clear();
            }
        } else if !current.is_empty() {
            current.clear();
        }
    }
    last
}

fn symbols_from_input(mut atoms: Vec<Atom>, input_frame: &Frame) -> Vec<Atom> {
    if atoms.len() == input_frame.atoms.len() {
        for (atom, input) in atoms.iter_mut().zip(&input_frame.atoms) {
            if atom.symbol == "X" {
                atom.symbol = input.symbol.clone();
            }
        }
    }
    atoms
}

fn parse_atom_line(line: &str) -> Option<Atom> {
    let parts = line.split_whitespace().collect::<Vec<_>>();
    if parts.len() < 4 {
        return None;
    }

    if let Some(symbol) = parse_atom_symbol(parts[0]) {
        if let Some((x, y, z)) = parse_coordinate_triplet(&parts, 1, 3, 5) {
            return Some(atom(symbol, x, y, z));
        }
        if let Some((x, y, z)) = parse_coordinate_triplet(&parts, 1, 2, 3) {
            return Some(atom(symbol, x, y, z));
        }
    }

    if parts[0].parse::<usize>().is_ok() && parts.len() >= 5 {
        if let Some(symbol) = parse_atom_symbol(parts[1]) {
            if let Some((x, y, z)) = parse_coordinate_triplet(&parts, 2, 4, 6) {
                return Some(atom(symbol, x, y, z));
            }
            if let Some((x, y, z)) = parse_coordinate_triplet(&parts, 2, 3, 4) {
                return Some(atom(symbol, x, y, z));
            }
        }
    }

    None
}

fn parse_atom_symbol(raw: &str) -> Option<String> {
    if let Ok(number) = raw.parse::<usize>() {
        return atomic_number_symbol(number).map(|symbol| symbol.to_string());
    }
    let symbol = raw
        .trim_matches(|ch: char| !ch.is_ascii_alphabetic())
        .split_once('(')
        .map(|(symbol, _)| symbol)
        .unwrap_or(raw);
    if symbol.is_empty() || symbol.len() > 3 || !symbol.chars().all(|ch| ch.is_ascii_alphabetic()) {
        return None;
    }
    Some(symbol.to_string())
}

fn parse_coordinate_triplet(
    parts: &[&str],
    x_index: usize,
    y_index: usize,
    z_index: usize,
) -> Option<(f64, f64, f64)> {
    let x = parse_float(parts.get(x_index)?).ok()?;
    let y = parse_float(parts.get(y_index)?).ok()?;
    let z = parse_float(parts.get(z_index)?).ok()?;
    Some((x, y, z))
}

fn atom(symbol: String, x: f64, y: f64, z: f64) -> Atom {
    Atom {
        symbol,
        x,
        y,
        z,
        extra: Vec::new(),
    }
}

fn atomic_number_symbol(number: usize) -> Option<&'static str> {
    const SYMBOLS: [&str; 119] = [
        "", "H", "He", "Li", "Be", "B", "C", "N", "O", "F", "Ne", "Na", "Mg", "Al", "Si", "P", "S",
        "Cl", "Ar", "K", "Ca", "Sc", "Ti", "V", "Cr", "Mn", "Fe", "Co", "Ni", "Cu", "Zn", "Ga",
        "Ge", "As", "Se", "Br", "Kr", "Rb", "Sr", "Y", "Zr", "Nb", "Mo", "Tc", "Ru", "Rh", "Pd",
        "Ag", "Cd", "In", "Sn", "Sb", "Te", "I", "Xe", "Cs", "Ba", "La", "Ce", "Pr", "Nd", "Pm",
        "Sm", "Eu", "Gd", "Tb", "Dy", "Ho", "Er", "Tm", "Yb", "Lu", "Hf", "Ta", "W", "Re", "Os",
        "Ir", "Pt", "Au", "Hg", "Tl", "Pb", "Bi", "Po", "At", "Rn", "Fr", "Ra", "Ac", "Th", "Pa",
        "U", "Np", "Pu", "Am", "Cm", "Bk", "Cf", "Es", "Fm", "Md", "No", "Lr", "Rf", "Db", "Sg",
        "Bh", "Hs", "Mt", "Ds", "Rg", "Cn", "Nh", "Fl", "Mc", "Lv", "Ts", "Og",
    ];
    SYMBOLS
        .get(number)
        .copied()
        .filter(|symbol| !symbol.is_empty())
}
