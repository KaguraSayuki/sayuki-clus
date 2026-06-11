use crate::xyz::Atom;

// Lightweight chemistry heuristics used by generator geometry, not a full
// periodic-table model. These defaults deliberately match the historical
// generate.rs behavior; changing radii or element classes can alter inferred
// bonds, auto torsions, collision filters, and seeded generator output.
pub(super) fn covalent_radius(symbol: &str) -> f64 {
    match symbol.trim().to_ascii_uppercase().as_str() {
        "H" => 0.31,
        "B" => 0.84,
        "C" => 0.76,
        "N" => 0.71,
        "O" => 0.66,
        "F" => 0.57,
        "P" => 1.07,
        "S" => 1.05,
        "CL" => 1.02,
        "BR" => 1.20,
        "I" => 1.39,
        _ => 0.77,
    }
}

pub(super) fn is_hydrogen(atom: &Atom) -> bool {
    atom.symbol.trim().eq_ignore_ascii_case("H")
}

pub(super) fn is_pi_capable_atom(atom: &Atom) -> bool {
    matches!(
        atom.symbol.trim().to_ascii_uppercase().as_str(),
        "B" | "C" | "N" | "O" | "P" | "S"
    )
}

pub(super) fn is_hetero_atom(atom: &Atom) -> bool {
    !is_hydrogen(atom) && !is_element(atom, "C")
}

pub(super) fn is_metal_atom(atom: &Atom) -> bool {
    matches!(
        atom.symbol.trim().to_ascii_uppercase().as_str(),
        "LI" | "BE"
            | "NA"
            | "MG"
            | "AL"
            | "K"
            | "CA"
            | "SC"
            | "TI"
            | "V"
            | "CR"
            | "MN"
            | "FE"
            | "CO"
            | "NI"
            | "CU"
            | "ZN"
            | "GA"
            | "RB"
            | "SR"
            | "Y"
            | "ZR"
            | "NB"
            | "MO"
            | "TC"
            | "RU"
            | "RH"
            | "PD"
            | "AG"
            | "CD"
            | "IN"
            | "SN"
            | "CS"
            | "BA"
            | "LA"
            | "CE"
            | "PR"
            | "ND"
            | "SM"
            | "EU"
            | "GD"
            | "TB"
            | "DY"
            | "HO"
            | "ER"
            | "TM"
            | "YB"
            | "LU"
            | "HF"
            | "TA"
            | "W"
            | "RE"
            | "OS"
            | "IR"
            | "PT"
            | "AU"
            | "HG"
            | "TL"
            | "PB"
            | "BI"
            | "FR"
            | "RA"
            | "AC"
            | "TH"
            | "PA"
            | "U"
            | "NP"
            | "PU"
    )
}

pub(super) fn is_element(atom: &Atom, symbol: &str) -> bool {
    atom.symbol.trim().eq_ignore_ascii_case(symbol)
}
