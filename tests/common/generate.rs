#![allow(dead_code)]

// Integration test crates each compile their own copy of tests/common. These
// fixtures are shared by gentor and genmer tests, so a fixture that is live in
// one target can look unused in another target. Keep the allow scoped to this
// data-only fixture module instead of relaxing warnings for real test code.
pub fn chain_xyz() -> &'static str {
    "4\n0 1\nC 0.0 0.0 0.0\nC 1.5 0.0 0.0\nC 3.0 0.0 0.0\nC 4.2 1.0 0.0\n"
}

pub fn five_atom_chain_xyz() -> &'static str {
    "5\n0 1\nC 0.0 0.0 0.0\nC 1.5 0.0 0.0\nC 3.0 0.0 0.0\nC 4.2 1.0 0.0\nC 5.5 1.2 0.5\n"
}

pub fn terminal_methyl_chain_xyz() -> &'static str {
    "4\n0 1\nC 0.0 0.0 0.0\nC 1.5 0.0 0.0\nC 3.0 0.0 0.0\nH -0.9 0.0 0.0\n"
}

pub fn collinear_xyz() -> &'static str {
    "4\n0 1\nC 0.0 0.0 0.0\nC 1.5 0.0 0.0\nC 3.0 0.0 0.0\nC 4.5 0.0 0.0\n"
}

pub fn amide_xyz() -> &'static str {
    "4\n0 1\nO 0.0 0.0 0.0\nC 1.23 0.0 0.0\nN 2.56 0.0 0.0\nC 3.98 0.3 0.0\n"
}

pub fn tert_butyl_cap_xyz() -> &'static str {
    "6\n0 1\nC 0.000 0.000 0.000\nC 1.540 0.000 0.000\nC -0.513 1.451 0.000\nC -0.513 -0.725 1.256\nC -0.513 -0.725 -1.256\nC 3.080 0.000 0.000\n"
}

pub fn metal_ligand_xyz() -> &'static str {
    "4\n0 1\nC 0.0 0.0 0.0\nFe 1.6 0.0 0.0\nN 3.2 0.0 0.0\nC 4.4 0.4 0.0\n"
}

pub fn anisole_xyz() -> &'static str {
    "8\n0 1\nC 1.400 0.000 0.000\nC 0.700 1.212 0.000\nC -0.700 1.212 0.000\nC -1.400 0.000 0.000\nC -0.700 -1.212 0.000\nC 0.700 -1.212 0.000\nO 2.760 0.000 0.000\nC 4.180 0.000 0.000\n"
}

pub fn conjugated_diene_xyz() -> &'static str {
    "4\n0 1\nC 0.0 0.0 0.0\nC 1.34 0.0 0.0\nC 2.80 0.0 0.0\nC 4.14 0.2 0.0\n"
}

pub fn ethylbenzene_xyz() -> &'static str {
    "8\n0 1\nC 1.400 0.000 0.000\nC 0.700 1.212 0.000\nC -0.700 1.212 0.000\nC -1.400 0.000 0.000\nC -0.700 -1.212 0.000\nC 0.700 -1.212 0.000\nC 2.900 0.000 0.000\nC 4.440 0.100 0.000\n"
}

pub fn hydrogen_xyz() -> &'static str {
    "1\n0 1\nH 0.0 0.0 0.0\n"
}

pub fn chlorine_xyz() -> &'static str {
    "1\n0 1\nCl 0.0 0.0 0.0\n"
}

pub fn fixed_host_xyz() -> &'static str {
    "1\n0 1\nCl 10.0 -1.0 0.5\n"
}
