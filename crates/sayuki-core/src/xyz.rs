use crate::{Result, SayukiError};
use regex::Regex;
use serde::{Deserialize, Serialize, Serializer};
use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap};

pub const FLOAT_PATTERN: &str = r"[-+]?(?:\d+(?:\.\d*)?|\.\d+)(?:[EeDd][-+]?\d+)?";
// SayukiClus operates on molecular and cluster geometries, not unbounded
// particle streams. This generous ceiling prevents a tiny malformed header
// from requesting an enormous allocation before any atom lines are inspected,
// and the generators refuse to build a frame larger than it.
pub const MAX_XYZ_ATOMS_PER_FRAME: usize = 1_000_000;
pub const DEFAULT_ENERGY_KEYS: &[&str] = &[
    "G",
    "FreeEnergy",
    "free_energy",
    "Gibbs",
    "E",
    "Energy",
    "energy",
];

const KCAL_MOL_TO_HARTREE: f64 = 1.0 / 627.5094740631;
const KJ_MOL_TO_HARTREE: f64 = 1.0 / 2625.4996394799;
const EV_TO_HARTREE: f64 = 1.0 / 27.211386245988;

// The structure model below (`EnergyUnit`, `EnergyKind`, `Atom`, `Frame`) is
// serializable because it outlives the 0.4 file formats: 1.0 job state carries
// structures in it, and report pages pass them to core as JSON. Serialized names
// are the ones users type, such as `kcal/mol`, so a task file and a page read
// the same words as the CLI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EnergyUnit {
    #[serde(rename = "hartree")]
    Hartree,
    #[serde(rename = "kcal/mol")]
    KcalMol,
    #[serde(rename = "kj/mol")]
    KjMol,
    #[serde(rename = "ev")]
    Ev,
}

impl EnergyUnit {
    pub fn to_hartree_factor(self) -> f64 {
        match self {
            Self::Hartree => 1.0,
            Self::KcalMol => KCAL_MOL_TO_HARTREE,
            Self::KjMol => KJ_MOL_TO_HARTREE,
            Self::Ev => EV_TO_HARTREE,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hartree => "hartree",
            Self::KcalMol => "kcal/mol",
            Self::KjMol => "kj/mol",
            Self::Ev => "ev",
        }
    }

    pub fn parse_label(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "hartree" | "hartrees" | "ha" | "eh" | "a.u." | "a.u" | "au" => Ok(Self::Hartree),
            "kcal" | "kcal/mol" | "kcal-mol" | "kcalmol" => Ok(Self::KcalMol),
            "kj" | "kj/mol" | "kj-mol" | "kjmol" => Ok(Self::KjMol),
            "ev" | "e-v" => Ok(Self::Ev),
            other => Err(SayukiError::new(format!(
                "energy unit expects hartree, kcal/mol, kj/mol, or ev, got {}",
                other
            ))),
        }
    }
}

/// Physical meaning of an energy label. Frames sorted together must share one
/// kind: comparing a Gibbs free energy with an electronic energy produces a
/// number that looks like a conformer gap but has no thermodynamic meaning.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EnergyKind {
    Electronic,
    Free,
    Other,
}

impl EnergyKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Electronic => "electronic",
            Self::Free => "free",
            Self::Other => "other",
        }
    }
}

/// Classify an energy label. Matching is case-insensitive because the comment
/// regex in `parse_comment` is. Anything unknown stays `Other`, so user-defined
/// keys such as `Gcorr` are never silently treated as total energies.
pub fn energy_kind(key: &str) -> EnergyKind {
    let matches_any = |labels: &[&str]| {
        labels
            .iter()
            .any(|label| label.eq_ignore_ascii_case(key.trim()))
    };
    if matches_any(&["E", "Energy"]) {
        EnergyKind::Electronic
    } else if matches_any(&["G", "FreeEnergy", "free_energy", "Gibbs"]) {
        EnergyKind::Free
    } else {
        EnergyKind::Other
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Atom {
    pub symbol: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub extra: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub atoms: Vec<Atom>,
    pub comment: String,
    pub source_index: usize,
    pub energy_hartree: Option<f64>,
    // Label that supplied `energy_hartree`. `None` means unlabeled, which only
    // happens for frames built in memory or a CREST comment line (see
    // `crest_comment_energy`).
    pub energy_key: Option<String>,
    pub charge: Option<i32>,
    pub multiplicity: Option<i32>,
    #[serde(serialize_with = "sorted_map")]
    pub metadata: HashMap<String, String>,
}

// Comment metadata keeps its `HashMap`, whose order changes from run to run;
// serialized output sorts the keys so the same frame always writes the same text.
fn sorted_map<S: Serializer>(
    map: &HashMap<String, String>,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    serializer.collect_map(map.iter().collect::<BTreeMap<_, _>>())
}

impl Frame {
    pub fn atom_count(&self) -> usize {
        self.atoms.len()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CommentData {
    pub energy_hartree: Option<f64>,
    pub energy_key: Option<String>,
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
    let value = cleaned.parse::<f64>()?;
    if !value.is_finite() {
        return Err(SayukiError::new(format!(
            "non-finite floating-point value: {}",
            raw
        )));
    }
    Ok(value)
}

// Coordinate validation belongs at the shared file/model boundary. Algorithms
// may also receive Frames constructed directly by library callers, so they can
// reuse this guard instead of relying only on the XYZ parser.
pub fn validate_finite_coordinates(frame: &Frame) -> Result<()> {
    for (atom_index, atom) in frame.atoms.iter().enumerate() {
        if !atom.x.is_finite() || !atom.y.is_finite() || !atom.z.is_finite() {
            return Err(SayukiError::new(format!(
                "frame {} atom {} has a non-finite coordinate",
                frame.source_index,
                atom_index + 1
            )));
        }
    }
    Ok(())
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

fn is_key_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn is_key_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-')
}

pub fn is_valid_metadata_key(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    bytes.first().is_some_and(|first| is_key_start(*first))
        && bytes.iter().copied().all(is_key_char)
}

fn is_key_boundary(byte: u8) -> bool {
    byte.is_ascii_whitespace() || matches!(byte, b',' | b';')
}

fn skip_quoted(bytes: &[u8], start: usize) -> usize {
    let quote = bytes[start];
    let mut idx = start + 1;
    let mut escaped = false;
    while idx < bytes.len() {
        let byte = bytes[idx];
        if escaped {
            escaped = false;
        } else if byte == b'\\' {
            escaped = true;
        } else if byte == quote {
            return idx + 1;
        }
        idx += 1;
    }
    bytes.len()
}

fn unescape_quoted_value(raw: &str, quote: u8) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(next) = chars.peek().copied() {
                if (quote == b'\'' && next == '\'')
                    || (quote == b'"' && next == '"')
                    || next == '\\'
                {
                    out.push(next);
                    chars.next();
                    continue;
                }
            }
        }
        out.push(ch);
    }
    out
}

// Readers and writers must agree on the whole assignment, including whitespace
// around '=' and quotes with escapes. Return byte spans so a writer can leave
// unrelated fields (especially an isostat original_comment) exactly as written.
fn visit_metadata(comment: &str, mut visit: impl FnMut(&str, &str, std::ops::Range<usize>)) {
    let bytes = comment.as_bytes();
    let mut idx = 0usize;

    while idx < bytes.len() {
        if matches!(bytes[idx], b'\'' | b'"') {
            idx = skip_quoted(bytes, idx);
            continue;
        }
        if !is_key_start(bytes[idx]) || (idx > 0 && !is_key_boundary(bytes[idx - 1])) {
            idx += 1;
            continue;
        }

        let key_start = idx;
        idx += 1;
        while idx < bytes.len() && is_key_char(bytes[idx]) {
            idx += 1;
        }
        let key_end = idx;

        let mut cursor = idx;
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor >= bytes.len() || bytes[cursor] != b'=' {
            continue;
        }
        cursor += 1;
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor >= bytes.len() {
            break;
        }

        let value_start = cursor;
        if matches!(bytes[cursor], b'\'' | b'"') {
            cursor = skip_quoted(bytes, cursor);
        } else {
            while cursor < bytes.len() && !bytes[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
        }
        visit(
            &comment[key_start..key_end],
            &comment[value_start..cursor],
            key_start..cursor,
        );
        idx = cursor;
    }
}

fn parse_top_level_metadata(
    comment: &str,
    default_unit: EnergyUnit,
) -> Result<HashMap<String, String>> {
    let mut metadata = HashMap::<String, String>::new();
    let mut first_units = HashMap::new();
    let mut conflict = None;
    visit_metadata(comment, |key, raw, span| {
        let quote = raw.as_bytes()[0];
        let value = if matches!(quote, b'\'' | b'"') {
            let inner = &raw[1..];
            unescape_quoted_value(inner.strip_suffix(quote as char).unwrap_or(inner), quote)
        } else {
            raw.trim_end_matches([',', ';']).to_string()
        };
        let Some(first) = metadata.get(key) else {
            metadata.insert(key.to_string(), value);
            return;
        };
        // Older writers could leave both the old and the replacement label.
        // Guessing which one was intended can reverse an ensemble's ranking.
        // Restrict this check to physical fields, leaving repeated notes alone.
        let energy = energy_kind(key) != EnergyKind::Other
            || matches!(key, "Gcorr" | "Hcorr" | "Ucorr" | "ZPE" | "H" | "U");
        if !energy
            && !matches!(
                key,
                "T" | "P"
                    | "standard_state"
                    | "standard_pressure_atm"
                    | "standard_concentration_m"
                    | "concentration_m"
            )
        {
            return;
        }
        let same = match (parse_float(first), parse_float(&value)) {
            (Ok(a), Ok(b)) if energy => {
                // Look back only once per repeated label, even for long files
                // with the same assignment many times on one line.
                let u = first_units.entry(key.to_string()).or_insert_with(|| {
                    declared_energy_unit(
                        &mask_quoted_segments(&comment[..span.start]),
                        Some(key),
                        first,
                    )
                    .unwrap_or(default_unit)
                });
                let v = following_unit(&comment[span.end..]).map_or(default_unit, |(unit, _)| unit);
                (a * u.to_hartree_factor() - b * v.to_hartree_factor()).abs() <= 1e-12
            }
            (Ok(a), Ok(b)) => a == b,
            _ => first.eq_ignore_ascii_case(&value),
        };
        if !same {
            conflict = Some(SayukiError::new(format!(
                "conflicting {key} labels in XYZ comment; regenerate the frame from its original data"
            )));
        }
    });
    conflict.map_or(Ok(metadata), Err)
}

// The length includes the whitespace separating the unit from its value.
// "eV = ..." is itself an assignment, not a unit of the preceding number.
fn following_unit(tail: &str) -> Option<(EnergyUnit, usize)> {
    let rest = tail.trim_start();
    let token = rest.split_whitespace().next()?;
    let after = &rest[token.len()..];
    if token.contains('=') || after.trim_start().starts_with('=') {
        return None;
    }
    let unit = EnergyUnit::parse_label(token.trim_end_matches([',', ';'])).ok()?;
    Some((unit, tail.len() - after.len()))
}

/// Remove every occurrence of the selected labels before appending new values.
/// A recognized energy unit belongs to the number before it. Leaving it behind
/// could change the unit of a retained neighbour when the file is read again.
pub(crate) fn without_metadata(comment: &str, remove: impl Fn(&str) -> bool) -> String {
    let mut kept = String::new();
    let mut start = 0;
    visit_metadata(comment, |key, raw, span| {
        if !remove(key) {
            return;
        }
        kept.push_str(&comment[start..span.start]);
        start = span.end;
        if parse_float(raw.trim_matches(['\'', '"'])).is_ok() {
            if let Some((_, length)) = following_unit(&comment[start..]) {
                start += length;
            }
        }
    });
    kept.push_str(&comment[start..]);
    kept.trim().to_string()
}

fn mask_quoted_segments(comment: &str) -> String {
    let mut out = String::with_capacity(comment.len());
    let mut quote: Option<char> = None;
    let mut escaped = false;

    for ch in comment.chars() {
        match quote {
            Some(active) => {
                out.push(' ');
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == active {
                    quote = None;
                }
            }
            None if ch == '\'' || ch == '"' => {
                quote = Some(ch);
                out.push(' ');
            }
            None => out.push(ch),
        }
    }

    out
}

// Find the unit written right after a labelled energy, such as the `eV` in
// `E = -31.8 eV`. Matching the label as well as the value keeps a neighbour like
// `DE = -1.0 kcal/mol E = -1.0` from lending its unit to `E`. Tokens are scanned
// without a regex because this runs once per frame on the common parse path.
fn declared_energy_unit(comment: &str, key: Option<&str>, value: &str) -> Option<EnergyUnit> {
    let key = key?;
    let tokens: Vec<&str> = comment.split_whitespace().collect();
    for (idx, raw) in tokens.iter().enumerate() {
        let token = raw.trim_end_matches([',', ';']);
        let labelled = match token.rsplit_once(['=', ':']) {
            Some((label, text)) if !label.is_empty() => {
                text == value && label.eq_ignore_ascii_case(key)
            }
            // Both "G = -1" and "G =-1" have their label on an earlier token.
            _ => {
                token.trim_start_matches(['=', ':']) == value
                    && tokens[..idx]
                        .iter()
                        .rev()
                        .map(|item| item.trim_end_matches(['=', ':']))
                        .find(|item| !item.is_empty())
                        .is_some_and(|label| label.eq_ignore_ascii_case(key))
            }
        };
        if labelled {
            let unit = tokens.get(idx + 1)?.trim_end_matches([',', ';']);
            return EnergyUnit::parse_label(unit).ok();
        }
    }
    None
}

/// A frame's formula in Hill order: C, then H, then the other elements
/// alphabetically, or every element alphabetically without carbon. Symbols are
/// compared as `isostat::normalized_symbol` writes them, so `cl` and `Cl` agree.
/// Two frames of one molecule have one formula whatever their atom order.
pub fn formula(atoms: &[Atom]) -> String {
    let mut counts = std::collections::BTreeMap::<String, usize>::new();
    for atom in atoms {
        *counts
            .entry(crate::isostat::normalized_symbol(&atom.symbol))
            .or_default() += 1;
    }
    let first: &[&str] = if counts.contains_key("C") {
        &["C", "H"]
    } else {
        &[]
    };
    let order = first
        .iter()
        .copied()
        .filter(|symbol| counts.contains_key(*symbol))
        .chain(
            counts
                .keys()
                .map(String::as_str)
                .filter(|symbol| !first.contains(symbol)),
        )
        .collect::<Vec<_>>();
    order
        .iter()
        .map(|symbol| match counts[*symbol] {
            1 => symbol.to_string(),
            count => format!("{symbol}{count}"),
        })
        .collect()
}

/// The energy a frame's comment gives under `key`, in Hartree. A unit written
/// beside the value (`G=0.0178 eV`) wins over `default_unit`, as it does for the
/// frame's own energy, so a key other than the one the frame was read by keeps
/// its unit too (issue #21). `None` when the comment has no number under `key`.
pub fn labelled_energy_hartree(frame: &Frame, key: &str, default_unit: EnergyUnit) -> Option<f64> {
    let text = frame.metadata.get(key)?;
    let value = parse_float(text).ok()?;
    let unit = declared_energy_unit(&mask_quoted_segments(&frame.comment), Some(key), text)
        .unwrap_or(default_unit);
    Some(value * unit.to_hartree_factor())
}

pub fn parse_comment(comment: &str, energy_keys: Option<&[String]>) -> Result<CommentData> {
    parse_comment_in_unit(comment, energy_keys, EnergyUnit::Hartree)
}

/// The energy in a comment line CREST wrote, if the line has one of CREST's two
/// forms. Both are the whole line and carry no label.
///
/// - `crest_conformers.xyz`, `crest_best.xyz` and older ensemble files hold the
///   energy alone: `  -4.18800705`.
/// - `crest_rotamers.xyz` adds the Boltzmann weight and `!` followed by where the
///   structure came from. CREST 3 leaves the origin empty
///   (`  -4.1880070500000004   2.1497569895112131E-002 !`); CREST 2 names the
///   sampling step (`  -77.55937185   0.10651734 !MTD3`).
///
/// The `!` is required for the second form. Two numbers alone could be anything,
/// a charge and a multiplicity for instance, and reading the first as an energy
/// would sort structures by it. The weight is not kept: isostat computes its own.
pub fn crest_comment_energy(comment: &str) -> Option<f64> {
    let tokens: Vec<&str> = comment.split_whitespace().collect();
    match tokens.as_slice() {
        [energy] => parse_float(energy).ok(),
        [energy, weight, origin] if origin.starts_with('!') && parse_float(weight).is_ok() => {
            parse_float(energy).ok()
        }
        _ => None,
    }
}

/// Parse a comment line, converting its energy to Hartree.
///
/// A unit written beside the value always wins. `default_unit` covers values that
/// state none, which is what almost every XYZ convention does, so the caller has
/// to know what the file holds. ORCA comments are always Hartree.
pub fn parse_comment_in_unit(
    comment: &str,
    energy_keys: Option<&[String]>,
    default_unit: EnergyUnit,
) -> Result<CommentData> {
    CommentReader::new(energy_keys, default_unit).read(comment)
}

/// `parse_comment_in_unit` with its regular expressions compiled once, for every
/// comment of a file. An xTB or CREST ensemble's comments (`energy: -76.1` or a
/// bare number) need them on every frame, and compiled per comment they made
/// `isostat` on ten thousand small frames take 5 s instead of 0.06 s. Each is
/// compiled the first time a comment needs it, so a file whose comments all
/// carry `E=` compiles none.
pub struct CommentReader {
    keys: Vec<String>,
    /// Whether an electronic key was requested; see `read`.
    accepts_unlabeled: bool,
    default_unit: EnergyUnit,
    /// `KEY = value` or `KEY: value` for any of `keys`, in any case.
    label_re: OnceCell<Regex>,
    energy_re: OnceCell<Regex>,
    orca_re: OnceCell<Regex>,
}

/// The regex in `cell`, compiled from `pattern` the first time.
fn compiled(cell: &OnceCell<Regex>, pattern: impl FnOnce() -> String) -> Result<&Regex> {
    if let Some(regex) = cell.get() {
        return Ok(regex);
    }
    let regex = Regex::new(&pattern())?;
    Ok(cell.get_or_init(|| regex))
}

impl CommentReader {
    pub fn new(energy_keys: Option<&[String]>, default_unit: EnergyUnit) -> Self {
        let keys: Vec<String> = energy_keys.map(|items| items.to_vec()).unwrap_or_else(|| {
            DEFAULT_ENERGY_KEYS
                .iter()
                .map(|item| item.to_string())
                .collect()
        });
        // The two fallbacks of `read` that read values with no thermodynamic
        // label, such as `Energy = ...` or a bare number, exist for
        // electronic-energy XYZ conventions, so they only apply when an
        // electronic key was requested. A request for `G` or a custom key must
        // fail on a frame without that key rather than quietly sort an electronic
        // energy as if it were a free energy.
        let accepts_unlabeled = keys
            .iter()
            .any(|key| energy_kind(key) == EnergyKind::Electronic);
        Self {
            keys,
            accepts_unlabeled,
            default_unit,
            label_re: OnceCell::new(),
            energy_re: OnceCell::new(),
            orca_re: OnceCell::new(),
        }
    }

    pub fn read(&self, comment: &str) -> Result<CommentData> {
        let metadata = parse_top_level_metadata(comment, self.default_unit)?;
        let top_level_comment = mask_quoted_segments(comment);

        let tokens: Vec<&str> = comment.split_whitespace().collect();
        let charge_multiplicity = tokens
            .first()
            .and_then(|token| parse_int_token(token))
            .zip(tokens.get(1).and_then(|token| parse_int_token(token)));
        // The leading pair, else `charge=` and `multiplicity=`, which a file can
        // give apart, as `gen assemble` does when only the charge is known.
        let stated = |key: &str| {
            metadata
                .get(key)
                .and_then(|value| value.trim().parse::<i32>().ok())
        };
        let charge = charge_multiplicity
            .map(|(charge, _)| charge)
            .or_else(|| stated("charge"));
        let multiplicity = charge_multiplicity
            .map(|(_, multiplicity)| multiplicity)
            .or_else(|| stated("multiplicity"))
            .filter(|value| *value >= 1);

        let mut energy = None;
        let mut energy_key = None;
        // The value as written, kept to locate a unit printed beside it.
        let mut energy_text = None;
        for key in &self.keys {
            if let Some(value) = metadata.get(key) {
                if let Ok(parsed) = parse_float(value) {
                    energy = Some(parsed);
                    energy_key = Some(key.clone());
                    energy_text = Some(value.clone());
                    break;
                }
            }
        }

        if energy.is_none() && !self.keys.is_empty() {
            let label_re = compiled(&self.label_re, || {
                let labels = self
                    .keys
                    .iter()
                    .map(|key| regex::escape(key))
                    .collect::<Vec<_>>()
                    .join("|");
                format!(r"(?i)\b({})\b\s*(?:=|:)\s*({})", labels, FLOAT_PATTERN)
            })?;
            if let Some(caps) = label_re.captures(&top_level_comment) {
                energy = Some(parse_float(caps.get(2).unwrap().as_str())?);
                energy_key = Some(caps.get(1).unwrap().as_str().to_string());
                energy_text = Some(caps.get(2).unwrap().as_str().to_string());
            }
        }

        if energy.is_none() && self.accepts_unlabeled {
            let energy_re = compiled(&self.energy_re, || {
                format!(r"(?i)\bEnergy\b\s*(?:=|:)\s*({})", FLOAT_PATTERN)
            })?;
            if let Some(caps) = energy_re.captures(&top_level_comment) {
                energy = Some(parse_float(caps.get(1).unwrap().as_str())?);
                energy_key = Some("Energy".to_string());
                energy_text = Some(caps.get(1).unwrap().as_str().to_string());
            }
        }

        // ORCA writes `Coordinates from ORCA-job NAME E -123.4`, with no `=` or
        // `:`. The bare `E` is too loose a pattern for general text, so it only
        // counts behind the `ORCA-job` marker. Newer versions add a comma after
        // NAME.
        let mut from_orca = false;
        if energy.is_none() && self.accepts_unlabeled && top_level_comment.contains("ORCA-job") {
            let orca_re = compiled(&self.orca_re, || {
                format!(r"\bORCA-job\b.*\sE\s+({})", FLOAT_PATTERN)
            })?;
            if let Some(caps) = orca_re.captures(&top_level_comment) {
                energy = Some(parse_float(caps.get(1).unwrap().as_str())?);
                energy_key = Some("E".to_string());
                from_orca = true;
            }
        }

        if energy.is_none() && self.accepts_unlabeled {
            energy = crest_comment_energy(comment);
        }

        let unit = if from_orca {
            EnergyUnit::Hartree
        } else {
            energy_text
                .as_deref()
                .and_then(|text| {
                    declared_energy_unit(&top_level_comment, energy_key.as_deref(), text)
                })
                .unwrap_or(self.default_unit)
        };

        Ok(CommentData {
            energy_hartree: energy.map(|value| value * unit.to_hartree_factor()),
            energy_key,
            charge,
            multiplicity,
            metadata,
        })
    }
}

/// Parse a multi-frame XYZ text. `source` names the text in error messages,
/// normally the path it was read from, so messages keep the `path:line:` form
/// they had when this function read the file itself. The engine's `read_xyz`
/// does the reading; core never opens files (docs/v1-overhaul.zh.md, 10.1).
pub fn parse_xyz(text: &str, source: &str, energy_keys: Option<&[String]>) -> Result<Vec<Frame>> {
    parse_xyz_in_unit(text, source, energy_keys, EnergyUnit::Hartree)
}

/// Parse a multi-frame XYZ whose unlabeled energies are in `default_unit`. See
/// `parse_comment_in_unit` for how units are resolved.
pub fn parse_xyz_in_unit(
    text: &str,
    source: &str,
    energy_keys: Option<&[String]>,
    default_unit: EnergyUnit,
) -> Result<Vec<Frame>> {
    let lines: Vec<&str> = text.lines().collect();
    let comments = CommentReader::new(energy_keys, default_unit);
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
                SayukiError::new(format!("{}:{}: expected atom count", source, line_no + 1))
            })?
            .parse::<isize>()
            .map_err(|_| {
                SayukiError::new(format!(
                    "{}:{}: expected atom count, got {:?}",
                    source,
                    line_no + 1,
                    count_line
                ))
            })?;
        if atom_count < 0 {
            return Err(SayukiError::new(format!(
                "{}:{}: atom count cannot be negative",
                source,
                line_no + 1
            )));
        }
        let atom_count = atom_count as usize;

        let comment_line_no = line_no + 1;
        if comment_line_no >= lines.len() {
            return Err(SayukiError::new(format!(
                "{}:{}: missing XYZ comment line",
                source,
                line_no + 1
            )));
        }
        let mut comment = lines[comment_line_no].to_string();
        let layout = extended_layout(&comment).map_err(|message| {
            SayukiError::new(format!("{}:{}: {message}", source, comment_line_no + 1))
        })?;
        if let Some(layout) = &layout {
            comment = comment.replacen(&layout.declared, &layout.rewritten, 1);
        }

        let first_atom_line = line_no + 2;
        if atom_count > MAX_XYZ_ATOMS_PER_FRAME {
            return Err(SayukiError::new(format!(
                "{}:{}: atom count {} exceeds supported per-frame limit {}",
                source,
                line_no + 1,
                atom_count,
                MAX_XYZ_ATOMS_PER_FRAME
            )));
        }
        let remaining_lines = lines.len().saturating_sub(first_atom_line);
        if atom_count > remaining_lines {
            return Err(SayukiError::new(format!(
                "{}:{}: frame ended before {} atoms were read",
                source,
                line_no + 1,
                atom_count
            )));
        }
        let mut atoms = Vec::with_capacity(atom_count);
        for offset in 0..atom_count {
            let atom_line_no = first_atom_line + offset;
            if atom_line_no >= lines.len() {
                return Err(SayukiError::new(format!(
                    "{}:{}: frame ended before {} atoms were read",
                    source,
                    line_no + 1,
                    atom_count
                )));
            }
            let parts: Vec<&str> = lines[atom_line_no].split_whitespace().collect();
            if let Some(layout) = &layout {
                atoms.push(layout.atom(&parts).map_err(|message| {
                    SayukiError::new(format!("{}:{}: {message}", source, atom_line_no + 1))
                })?);
                continue;
            }
            if parts.len() < 4 {
                return Err(SayukiError::new(format!(
                    "{}:{}: atom line needs symbol x y z",
                    source,
                    atom_line_no + 1
                )));
            }
            atoms.push(Atom {
                symbol: parts[0].to_string(),
                x: parse_float(parts[1]).map_err(|_| {
                    SayukiError::new(format!(
                        "{}:{}: invalid atom coordinate",
                        source,
                        atom_line_no + 1
                    ))
                })?,
                y: parse_float(parts[2]).map_err(|_| {
                    SayukiError::new(format!(
                        "{}:{}: invalid atom coordinate",
                        source,
                        atom_line_no + 1
                    ))
                })?,
                z: parse_float(parts[3]).map_err(|_| {
                    SayukiError::new(format!(
                        "{}:{}: invalid atom coordinate",
                        source,
                        atom_line_no + 1
                    ))
                })?,
                extra: parts[4..].iter().map(|item| item.to_string()).collect(),
            });
        }

        let parsed = comments.read(&comment)?;
        frames.push(Frame {
            atoms,
            comment,
            source_index: frame_index,
            energy_hartree: parsed.energy_hartree,
            energy_key: parsed.energy_key,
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
            source
        )));
    }
    Ok(frames)
}

/// Where the species and positions of an extended XYZ frame are, when its
/// `Properties=` puts them anywhere but in the first four columns (issue #29),
/// as ASE does for `forces` written before `pos`. The columns are read where the
/// header says, the others keep their order in `extra`, and the comment's
/// `Properties=` is rewritten to the order a writer gives them back: species,
/// pos, then the rest. A frame in the usual order has no layout and is read as
/// plain XYZ.
struct ExtendedLayout {
    species: usize,
    // Atomic numbers (`Z:I:1`) rather than symbols.
    numbers: bool,
    pos: usize,
    width: usize,
    declared: String,
    rewritten: String,
}

impl ExtendedLayout {
    fn atom(&self, parts: &[&str]) -> std::result::Result<Atom, String> {
        if parts.len() < self.width {
            return Err(format!(
                "atom line has {} columns, but Properties= declares {}",
                parts.len(),
                self.width
            ));
        }
        let symbol = if self.numbers {
            parts[self.species]
                .parse::<usize>()
                .ok()
                .and_then(crate::coordinates::atomic_number_symbol)
                .ok_or_else(|| format!("'{}' is not an atomic number", parts[self.species]))?
                .to_string()
        } else {
            parts[self.species].to_string()
        };
        let coordinate = |offset: usize| {
            parse_float(parts[self.pos + offset]).map_err(|_| "invalid atom coordinate".to_string())
        };
        Ok(Atom {
            symbol,
            x: coordinate(0)?,
            y: coordinate(1)?,
            z: coordinate(2)?,
            extra: parts
                .iter()
                .enumerate()
                .filter(|(column, _)| {
                    *column != self.species && !(self.pos..self.pos + 3).contains(column)
                })
                .map(|(_, item)| item.to_string())
                .collect(),
        })
    }
}

// The layout of a comment's `Properties=name:type:count:...`, `None` for a comment
// without one, one that is not such triples, or one already in the usual order.
// A well-formed header without `pos:R:3`, or without `species:S:1` or `Z:I:1`,
// is an error: its positions cannot be found.
fn extended_layout(comment: &str) -> std::result::Result<Option<ExtendedLayout>, String> {
    let Some(declared) = comment
        .split_whitespace()
        .find(|token| {
            token
                .get(..11)
                .is_some_and(|key| key.eq_ignore_ascii_case("Properties="))
        })
        .map(str::to_string)
    else {
        return Ok(None);
    };
    let fields = declared[11..]
        .trim_matches('"')
        .split(':')
        .collect::<Vec<_>>();
    if fields.len() % 3 != 0 {
        return Ok(None);
    }
    let mut columns = Vec::new();
    let mut offset = 0usize;
    for triple in fields.chunks(3) {
        let Ok(count) = triple[2].parse::<usize>() else {
            return Ok(None);
        };
        if !matches!(triple[1], "S" | "R" | "I" | "L") || count == 0 {
            return Ok(None);
        }
        columns.push((triple, offset));
        offset += count;
    }
    let find = |name: &str, kind: &str, count: &str| {
        columns.iter().position(|(triple, _)| {
            triple[0].eq_ignore_ascii_case(name) && triple[1] == kind && triple[2] == count
        })
    };
    let pos = find("pos", "R", "3").ok_or("Properties= has no pos:R:3 column")?;
    let (species, numbers) = match (find("species", "S", "1"), find("Z", "I", "1")) {
        (Some(index), _) => (index, false),
        (None, Some(index)) => (index, true),
        (None, None) => return Err("Properties= has no species:S:1 or Z:I:1 column".to_string()),
    };
    if columns[species].1 == 0 && columns[pos].1 == 1 && !numbers {
        return Ok(None);
    }
    let mut order = vec!["species:S:1".to_string(), "pos:R:3".to_string()];
    order.extend(
        columns
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != species && *index != pos)
            .map(|(_, (triple, _))| triple.join(":")),
    );
    Ok(Some(ExtendedLayout {
        species: columns[species].1,
        numbers,
        pos: columns[pos].1,
        width: offset,
        rewritten: format!("{}{}", &declared[..11], order.join(":")),
        declared,
    }))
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

/// The text of a multi-frame XYZ file. `None` keeps a frame's own comment. Every
/// coordinate must be finite: a NaN written here would only fail in the next
/// program that reads the file.
pub fn xyz_text(frames: &[(Frame, Option<String>)]) -> Result<String> {
    let mut out = String::new();
    for (frame, comment) in frames {
        validate_finite_coordinates(frame)?;
        out.push_str(&xyz_frame_text(frame, comment.as_deref()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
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
        assert_eq!(parsed.charge, Some(0));
        assert_eq!(parsed.multiplicity, Some(1));

        let parsed = parse_comment("E=-3.0 G=-2.0 thermo_source=sayukiclus-thermo", None).unwrap();
        assert_eq!(parsed.energy_hartree, Some(-2.0));
        assert_eq!(parsed.metadata.get("E").map(String::as_str), Some("-3.0"));
        assert_eq!(parsed.metadata.get("G").map(String::as_str), Some("-2.0"));

        let parsed = parse_comment("E=-3.0 original_comment='old E=-2.0 G=-1.0'", None).unwrap();
        assert_eq!(parsed.energy_hartree, Some(-3.0));
        assert_eq!(
            parsed.metadata.get("original_comment").map(String::as_str),
            Some("old E=-2.0 G=-1.0")
        );
        assert!(!parsed.metadata.contains_key("G"));
        assert_eq!(parsed.metadata.get("E").map(String::as_str), Some("-3.0"));
    }

    #[test]
    fn converts_energy_units_stated_in_the_comment() {
        let hartree = |comment: &str| {
            parse_comment(comment, None)
                .unwrap()
                .energy_hartree
                .unwrap()
        };
        let close = |left: f64, right: f64| (left - right).abs() < 1e-9;
        assert!(close(hartree("E = -627.5094740631 kcal/mol"), -1.0));
        assert!(close(hartree("E=-27.211386245988 eV source_frame=3"), -1.0));
        assert!(close(hartree("G =-27.211386245988 eV"), -1.0));
        assert!(close(hartree("G= -27.211386245988 eV"), -1.0));
        assert!(close(hartree("Energy: -2625.4996394799 kJ/mol"), -1.0));
        assert_eq!(hartree("Energy = -1.5 a.u. DE = 0.0 kcal/mol"), -1.5);
        // A neighbour's unit must not attach to the energy.
        assert_eq!(hartree("DE = -1.5 kcal/mol E = -1.5"), -1.5);
        // xTB follows its energy with other labels, not a unit.
        assert_eq!(hartree(" energy: -1.5 gnorm: 0.0003 xtb: 6.7.1"), -1.5);
    }

    #[test]
    fn removes_complete_fields_without_touching_quoted_or_adjacent_keys() {
        let text = r#"note="a  G=1 \"b\"" G = '-1' a.u. G=-2 eV = 3 other=kept"#;
        let kept = without_metadata(text, |key| matches!(key, "G" | "eV"));
        assert!(kept.starts_with(r#"note="a  G=1 \"b\"""#));
        assert!(kept.ends_with("other=kept"));
        assert!(!kept.contains("a.u.") && !kept.contains("eV"));
        assert_eq!(parse_comment(&kept, None).unwrap().metadata.len(), 2);
    }

    #[test]
    fn conflicting_legacy_thermochemistry_is_not_silently_ranked() {
        for text in [
            "G = -1.0 a.u. G=-1.1",
            "G=-1 eV G=-1 a.u.",
            "G=-2 T=298.15 T = 450",
            "standard_state=gas standard_state=molar",
        ] {
            assert!(
                parse_comment(text, None)
                    .unwrap_err()
                    .to_string()
                    .contains("conflicting"),
                "{text}"
            );
        }
        assert!(parse_comment(
            "T=450 T=450.00 G=-1 G=-27.211386245988 eV original_comment='G=-2'",
            None
        )
        .is_ok());
    }

    #[test]
    fn default_unit_only_covers_energies_that_state_none() {
        let hartree = |comment: &str, unit: EnergyUnit| {
            parse_comment_in_unit(comment, None, unit)
                .unwrap()
                .energy_hartree
                .unwrap()
        };
        let ev = 1.0 / 27.211386245988;
        assert!((hartree("E=-1.0", EnergyUnit::Ev) + ev).abs() < 1e-12);
        assert!((hartree("-1.0", EnergyUnit::Ev) + ev).abs() < 1e-12);
        assert_eq!(hartree("Energy = -1.0 a.u.", EnergyUnit::Ev), -1.0);
    }

    #[test]
    fn reads_orca_comments_as_hartree_electronic_energies() {
        for comment in [
            "Coordinates from ORCA-job orca E -1.170000000000",
            "Coordinates from ORCA-job orca_opt, E -1.170000000000",
        ] {
            let parsed = parse_comment_in_unit(comment, None, EnergyUnit::Ev).unwrap();
            assert_eq!(parsed.energy_hartree, Some(-1.17));
            assert_eq!(parsed.energy_key.as_deref(), Some("E"));
        }
        // The ORCA energy is electronic, so it must not answer a request for G.
        let keys = vec!["G".to_string()];
        let parsed = parse_comment("Coordinates from ORCA-job orca E -1.17", Some(&keys)).unwrap();
        assert_eq!(parsed.energy_hartree, None);
        // A lone `E value` outside an ORCA comment stays unrecognised.
        assert_eq!(
            parse_comment("structure E -1.17", None)
                .unwrap()
                .energy_hartree,
            None
        );
    }

    #[test]
    fn ignores_energy_labels_inside_quoted_metadata() {
        let g_key = vec!["G".to_string()];
        let parsed =
            parse_comment("E=-3.0 original_comment='old E=-2.0 G=-1.0'", Some(&g_key)).unwrap();
        assert_eq!(parsed.energy_hartree, None);
        assert!(!parsed.metadata.contains_key("G"));

        let parsed = parse_comment("G=-4.0 original_comment='old G=-1.0'", Some(&g_key)).unwrap();
        assert_eq!(parsed.energy_hartree, Some(-4.0));
        assert_eq!(parsed.metadata.get("G").map(String::as_str), Some("-4.0"));
    }

    #[test]
    fn explicit_free_energy_key_rejects_unlabeled_energies() {
        let g_key = vec!["G".to_string()];
        for comment in ["Energy = -40.125 a.u.", "-12.5"] {
            let parsed = parse_comment(comment, Some(&g_key)).unwrap();
            assert_eq!(parsed.energy_hartree, None, "{comment}");
        }

        let custom_key = vec!["Gcorr".to_string()];
        assert_eq!(
            parse_comment("Energy = -40.125", Some(&custom_key))
                .unwrap()
                .energy_hartree,
            None
        );
    }

    #[test]
    fn electronic_key_keeps_accepting_energy_label_and_bare_number() {
        let e_key = vec!["E".to_string()];
        assert_eq!(
            parse_comment("Energy = -40.125 a.u.", Some(&e_key))
                .unwrap()
                .energy_hartree,
            Some(-40.125)
        );
        assert_eq!(
            parse_comment("-12.5", Some(&e_key)).unwrap().energy_hartree,
            Some(-12.5)
        );
    }

    #[test]
    fn reads_crest_rotamer_comments_as_unlabeled_energies() {
        let e_key = vec!["E".to_string()];
        // CREST 3 leaves the origin after `!` empty; CREST 2 names the sampling step.
        for (comment, expected) in [
            (
                "  -4.1880070500000004        2.1497569895112131E-002 !",
                -4.188_007_05,
            ),
            ("  -77.55937185   0.10651734 !MTD3", -77.55937185),
        ] {
            let parsed = parse_comment(comment, Some(&e_key)).unwrap();
            assert_eq!(parsed.energy_hartree, Some(expected), "{comment}");
            assert_eq!(parsed.energy_key, None, "{comment}");
        }
        // Without the `!` marker two numbers are not taken for an energy.
        for comment in ["-77.55937185 0.10651734", "0 1", "-1.0 0.5 MTD3"] {
            assert_eq!(
                parse_comment(comment, Some(&e_key)).unwrap().energy_hartree,
                None,
                "{comment}"
            );
        }
        // An explicit free-energy request never falls back to them.
        let g_key = vec!["G".to_string()];
        assert_eq!(
            parse_comment("  -77.55937185   0.10651734 !MTD3", Some(&g_key))
                .unwrap()
                .energy_hartree,
            None
        );
    }

    #[test]
    fn records_which_label_supplied_the_energy() {
        let cases = [
            ("E=-3.0 G=-2.0", Some("G")),
            ("E=-3.0", Some("E")),
            ("Energy = -3.0 a.u.", Some("Energy")),
            ("-3.0", None),
        ];
        for (comment, expected) in cases {
            let parsed = parse_comment(comment, None).unwrap();
            assert_eq!(parsed.energy_key.as_deref(), expected, "{comment}");
        }
    }

    #[test]
    fn energy_kind_separates_free_electronic_and_custom_labels() {
        assert_eq!(energy_kind("E"), EnergyKind::Electronic);
        assert_eq!(energy_kind("energy"), EnergyKind::Electronic);
        assert_eq!(energy_kind("G"), EnergyKind::Free);
        assert_eq!(energy_kind("free_energy"), EnergyKind::Free);
        assert_eq!(energy_kind("Gcorr"), EnergyKind::Other);
    }

    #[test]
    fn ignores_conformation_index_as_multiplicity() {
        let parsed = parse_comment("Conformation       2", None).unwrap();
        assert_eq!(parsed.charge, None);
        assert_eq!(parsed.multiplicity, None);
        assert_eq!(parsed.energy_hartree, None);
    }

    #[test]
    fn metadata_key_validation_matches_comment_parser_grammar() {
        for valid in ["G", "_energy", "thermo.output-key", "G2"] {
            assert!(is_valid_metadata_key(valid), "{valid} should be valid");
        }
        for invalid in ["", "2G", "G value", "G=value", "G,value", "能量"] {
            assert!(
                !is_valid_metadata_key(invalid),
                "{invalid} should be invalid"
            );
        }
    }

    #[test]
    fn reads_multiframe_xyz_with_blank_lines() {
        let frames = parse_xyz(
            "\n2\n0 1 E=-1.0\nH 0 0 0\nH 0 0 1\n\n1\nEnergy = -0.5 a.u.\nHe 0 0 0\n",
            "multi.xyz",
            None,
        )
        .unwrap();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].atom_count(), 2);
        assert_eq!(frames[1].source_index, 2);
    }

    #[test]
    fn rejects_bad_atom_count() {
        let err = parse_xyz("not-a-count\ncomment\n", "bad.xyz", None).unwrap_err();
        assert!(err.to_string().contains("bad.xyz:1: expected atom count"));
    }

    #[test]
    fn rejects_atom_counts_that_cannot_be_safely_allocated() {
        let text = format!("{}\nframe\n", MAX_XYZ_ATOMS_PER_FRAME + 1);
        let err = parse_xyz(&text, "oversized.xyz", None).unwrap_err();
        assert!(err
            .to_string()
            .contains("exceeds supported per-frame limit"));

        let err = parse_xyz("100\nframe\nH 0 0 0\n", "oversized.xyz", None).unwrap_err();
        assert!(err
            .to_string()
            .contains("frame ended before 100 atoms were read"));
    }

    #[test]
    fn rejects_non_finite_numbers_and_coordinates() {
        for raw in ["NaN", "inf", "-inf", "1e999"] {
            assert!(parse_float(raw).is_err(), "{raw} should be rejected");
        }

        let err = parse_xyz("1\nframe\nH NaN 0 0\n", "non-finite.xyz", None).unwrap_err();
        assert!(err.to_string().contains("invalid atom coordinate"));
    }

    #[test]
    fn frames_round_trip_through_json_with_sorted_metadata() {
        let text = "2\n0 1 E=-1.5 kcal/mol source_frame=3 run_frame=7\nH 0 0 0\nH 0 0 0.74 extra\n";
        let frame = parse_xyz(text, "h2.xyz", None).unwrap().remove(0);
        let json = serde_json::to_string(&frame).unwrap();
        assert!(json.contains(r#""metadata":{"E":"-1.5","run_frame":"7","source_frame":"3"}"#));
        assert!(json.contains(r#""extra":["extra"]"#));
        let back: Frame = serde_json::from_str(&json).unwrap();
        assert_eq!(back, frame);

        let unit: EnergyUnit = serde_json::from_str(r#""kcal/mol""#).unwrap();
        assert_eq!(unit, EnergyUnit::KcalMol);
        assert_eq!(
            serde_json::to_string(&EnergyKind::Free).unwrap(),
            r#""free""#
        );
    }

    // Issue #29: extended XYZ columns are where Properties= says they are.
    #[test]
    fn extended_xyz_positions_come_from_the_declared_columns() {
        let text = "2\nProperties=species:S:1:forces:R:3:pos:R:3 energy=-0.5\nH 0.1 0.2 0.3 0 0 0\nH 0 0 0 0 0 0.74\n";
        let frames = parse_xyz(text, "pair.xyz", None).unwrap();
        let atom = &frames[0].atoms[1];
        assert_eq!(
            (atom.symbol.as_str(), atom.x, atom.y, atom.z),
            ("H", 0.0, 0.0, 0.74)
        );
        assert_eq!(frames[0].atoms[0].extra, vec!["0.1", "0.2", "0.3"]);
        assert!(frames[0]
            .comment
            .contains("Properties=species:S:1:pos:R:3:forces:R:3"));
        // Written back and read again, the frame is the same.
        let again = parse_xyz(&xyz_frame_text(&frames[0], None), "again.xyz", None).unwrap();
        assert_eq!(again[0].atoms[1].z, 0.74);
        assert_eq!(again[0].atoms[0].extra, vec!["0.1", "0.2", "0.3"]);

        let numbers = "1\nProperties=Z:I:1:pos:R:3\n8 0 0 1\n";
        let frames = parse_xyz(numbers, "o.xyz", None).unwrap();
        assert_eq!(frames[0].atoms[0].symbol, "O");

        let error = parse_xyz(
            "1\nProperties=species:S:1:forces:R:3\nH 0 0 0\n",
            "x.xyz",
            None,
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("no pos:R:3"), "{error}");
        let error = parse_xyz(
            "1\nProperties=species:S:1:forces:R:3:pos:R:3\nH 0 0 0\n",
            "x.xyz",
            None,
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("declares 7"), "{error}");
        // The usual order reads as before.
        let usual = parse_xyz(
            "1\nProperties=species:S:1:pos:R:3:forces:R:3\nH 0 0 1 9 9 9\n",
            "u.xyz",
            None,
        )
        .unwrap();
        assert_eq!(usual[0].atoms[0].z, 1.0);
        assert_eq!(
            usual[0].comment,
            "Properties=species:S:1:pos:R:3:forces:R:3"
        );
    }
}
