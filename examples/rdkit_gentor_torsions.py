#!/usr/bin/env python3
"""Write SayukiClus gentor torsion files from an RDKit molecule.

This is an optional bridge example, not part of the Rust implementation.
Install RDKit in your own Python environment, run this script on a molecule
format RDKit can read, then pass the output to:

    sayukiclus seed torsion --torsion-file rdkit-torsions.txt

The script keeps RDKit atom order. Do not add/remove hydrogens here unless the
coordinate file used by SayukiClus has the same atom order. Use
--coordinate-input to compare the RDKit molecule against the .xyz/.gjf/.inp
file that SayukiClus will read.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path
from typing import Dict, List, NamedTuple, Optional, Sequence, Set, Tuple


# This is the same SMARTS string exposed by RDKit's Lipinski.RotatableBondSmarts
# in the public Python source. The helper keeps it as a literal so users can
# run --list-smarts-presets without importing RDKit, while actual matching is
# still delegated to RDKit when torsions are generated.
DEFAULT_ROTATABLE_BOND_SMARTS = "[!$(*#*)&!D1]-&!@[!$(*#*)&!D1]"
SMARTS_PRESETS: Dict[str, str] = {
    "lipinski": DEFAULT_ROTATABLE_BOND_SMARTS,
    "rdkit": DEFAULT_ROTATABLE_BOND_SMARTS,
    "heavy": "[!#1;!$(*#*)&!D1]-&!@[!#1;!$(*#*)&!D1]",
    "loose": "[!D1]-&!@[!D1]",
}
ELEMENTS = (
    "",
    *(
        "H He Li Be B C N O F Ne Na Mg Al Si P S Cl Ar K Ca Sc Ti V Cr Mn "
        "Fe Co Ni Cu Zn Ga Ge As Se Br Kr Rb Sr Y Zr Nb Mo Tc Ru Rh Pd Ag "
        "Cd In Sn Sb Te I Xe Cs Ba La Ce Pr Nd Pm Sm Eu Gd Tb Dy Ho Er Tm "
        "Yb Lu Hf Ta W Re Os Ir Pt Au Hg Tl Pb Bi Po At Rn Fr Ra Ac Th Pa "
        "U Np Pu Am Cm Bk Cf Es Fm Md No Lr Rf Db Sg Bh Hs Mt Ds Rg Cn Nh "
        "Fl Mc Lv Ts Og"
    ).split(),
)


class RejectedBond(NamedTuple):
    central_bond: Tuple[int, int]
    central_elements: Tuple[str, str]
    reason: str


def load_rdkit_chem():
    try:
        from rdkit import Chem
    except ImportError as exc:  # pragma: no cover - user environment helper.
        raise SystemExit("RDKit is not installed in this Python environment") from exc
    return Chem


def load_molecule(path: Path, chem=None):
    chem = chem or load_rdkit_chem()
    suffix = path.suffix.lower()
    if suffix in {".smi", ".smiles"}:
        line = path.read_text().splitlines()[0].strip()
        if not line:
            raise SystemExit(f"{path} does not contain a SMILES record")
        mol = chem.MolFromSmiles(line.split()[0])
    elif suffix == ".sdf":
        supplier = chem.SDMolSupplier(str(path), removeHs=False)
        mol = next((item for item in supplier if item is not None), None)
    elif suffix == ".mol2":
        mol = chem.MolFromMol2File(str(path), removeHs=False)
    elif suffix == ".xyz" and hasattr(chem, "MolFromXYZFile"):
        mol = chem.MolFromXYZFile(str(path))
    else:
        mol = chem.MolFromMolFile(str(path), removeHs=False)

    if mol is None:
        raise SystemExit(f"RDKit could not read {path}")
    return mol


def terminal_neighbor(atom, blocked_idx: int, include_hydrogen_terminals: bool) -> Optional[int]:
    candidates = [nbr.GetIdx() for nbr in atom.GetNeighbors() if nbr.GetIdx() != blocked_idx]
    if include_hydrogen_terminals:
        return candidates[0] if candidates else None
    heavy = [idx for idx in candidates if atom.GetOwningMol().GetAtomWithIdx(idx).GetAtomicNum() > 1]
    if heavy:
        return heavy[0]
    return candidates[0] if candidates else None


def torsions_from_matches(mol, smarts: str, include_hydrogen_terminals: bool, chem=None):
    chem = chem or load_rdkit_chem()
    query = chem.MolFromSmarts(smarts)
    if query is None:
        raise SystemExit(f"invalid SMARTS pattern: {smarts}")

    seen_bonds: Set[Tuple[int, int]] = set()
    torsions: List[Tuple[int, int, int, int]] = []
    rejected: List[RejectedBond] = []
    for match in mol.GetSubstructMatches(query):
        if len(match) < 2:
            continue
        b_idx, c_idx = match[0], match[1]
        bond_key = tuple(sorted((b_idx, c_idx)))
        if bond_key in seen_bonds:
            continue
        seen_bonds.add(bond_key)
        b_atom = mol.GetAtomWithIdx(b_idx)
        c_atom = mol.GetAtomWithIdx(c_idx)
        a_idx = terminal_neighbor(b_atom, c_idx, include_hydrogen_terminals)
        d_idx = terminal_neighbor(c_atom, b_idx, include_hydrogen_terminals)
        if a_idx is None or d_idx is None:
            rejected.append(
                RejectedBond(
                    central_bond=(b_idx + 1, c_idx + 1),
                    central_elements=(b_atom.GetSymbol(), c_atom.GetSymbol()),
                    reason="missing-terminal",
                )
            )
            print(
                f"# skipped central bond {b_idx + 1}-{c_idx + 1}: missing terminal atom",
                file=sys.stderr,
            )
            continue
        torsions.append((a_idx + 1, b_idx + 1, c_idx + 1, d_idx + 1))
    return torsions, rejected


def resolve_smarts(smarts: Optional[str], preset: str) -> Tuple[str, str]:
    if smarts:
        return smarts, "custom"
    key = preset.strip().lower()
    try:
        return SMARTS_PRESETS[key], key
    except KeyError as exc:
        choices = ", ".join(sorted(SMARTS_PRESETS))
        raise SystemExit(f"unknown SMARTS preset {preset!r}; choose one of: {choices}") from exc


def smarts_preset_table() -> str:
    lines = ["preset\tsmarts"]
    lines.extend(f"{name}\t{SMARTS_PRESETS[name]}" for name in sorted(SMARTS_PRESETS))
    return "\n".join(lines) + "\n"


def rejected_bond_table(rejected: Sequence[RejectedBond]) -> str:
    lines = ["central_bond\tcentral_elements\treason"]
    for item in rejected:
        lines.append(
            "{}-{}\t{}-{}\t{}".format(
                item.central_bond[0],
                item.central_bond[1],
                item.central_elements[0],
                item.central_elements[1],
                item.reason,
            )
        )
    return "\n".join(lines) + "\n"


def normalize_element_token(token: str) -> str:
    stripped = token.strip().split("(", 1)[0]
    if not stripped:
        raise SystemExit("empty atom label in coordinate input")
    if stripped.isdigit():
        atomic_number = int(stripped)
        if 0 < atomic_number < len(ELEMENTS):
            return ELEMENTS[atomic_number]
        raise SystemExit(f"unsupported atomic number in coordinate input: {stripped}")

    letters = []
    for char in stripped:
        if char.isalpha():
            letters.append(char)
        elif letters:
            break
    if not letters:
        raise SystemExit(f"could not parse atom label in coordinate input: {token}")
    symbol = letters[0].upper() + "".join(letters[1:]).lower()
    if symbol not in ELEMENTS:
        raise SystemExit(f"unsupported element symbol in coordinate input: {token}")
    return symbol


def read_xyz_symbols(lines: Sequence[str], source: Path) -> List[str]:
    first = next((idx for idx, line in enumerate(lines) if line.strip()), None)
    if first is None:
        raise SystemExit(f"{source} is empty")
    try:
        atom_count = int(lines[first].split()[0])
    except (IndexError, ValueError) as exc:
        raise SystemExit(f"{source} does not start with an XYZ atom count") from exc

    atom_lines = lines[first + 2 : first + 2 + atom_count]
    if len(atom_lines) != atom_count:
        raise SystemExit(f"{source} ends before the first XYZ frame is complete")
    symbols = []
    for offset, line in enumerate(atom_lines, start=1):
        parts = line.split()
        if len(parts) < 4:
            raise SystemExit(f"{source} atom line {offset} is not a Cartesian XYZ row")
        symbols.append(normalize_element_token(parts[0]))
    return symbols


def read_gaussian_symbols(lines: Sequence[str], source: Path) -> List[str]:
    # We only need atom order, not a full Gaussian parser. The first charge /
    # multiplicity line starts the Cartesian block in standard GaussView inputs;
    # the block ends at the next blank line.
    charge_line = None
    for idx, line in enumerate(lines):
        parts = line.split()
        if len(parts) >= 2:
            try:
                int(parts[0])
                int(parts[1])
            except ValueError:
                continue
            charge_line = idx
            break
    if charge_line is None:
        raise SystemExit(f"{source} has no Gaussian charge/multiplicity line")

    symbols = []
    for line in lines[charge_line + 1 :]:
        if not line.strip():
            break
        parts = line.split()
        if len(parts) < 4:
            raise SystemExit(f"{source} has a non-Cartesian Gaussian coordinate row: {line}")
        symbols.append(normalize_element_token(parts[0]))
    if not symbols:
        raise SystemExit(f"{source} has no Gaussian Cartesian coordinate block")
    return symbols


def read_orca_symbols(lines: Sequence[str], source: Path) -> List[str]:
    for idx, line in enumerate(lines):
        stripped = line.strip()
        lower = stripped.lower()
        tokens = lower.split()
        if lower.startswith("*") and (
            "xyzfile" in tokens or (bool(tokens) and tokens[0] == "*xyzfile")
        ):
            raise SystemExit(
                f"{source} uses ORCA xyzfile input; compare against the referenced XYZ file"
            )
        is_inline_xyz = tokens[:2] == ["*", "xyz"] or (
            bool(tokens) and tokens[0] == "*xyz"
        )
        if not is_inline_xyz:
            continue

        symbols = []
        for row in lines[idx + 1 :]:
            if row.strip() == "*":
                break
            parts = row.split()
            if len(parts) < 4:
                raise SystemExit(f"{source} has a non-Cartesian ORCA coordinate row: {row}")
            symbols.append(normalize_element_token(parts[0]))
        if not symbols:
            raise SystemExit(f"{source} has no ORCA inline Cartesian coordinate block")
        return symbols
    raise SystemExit(f"{source} has no ORCA '* xyz charge multiplicity' block")


def read_coordinate_symbols(path: Path) -> List[str]:
    suffix = path.suffix.lower()
    lines = path.read_text().splitlines()
    if suffix == ".xyz":
        return read_xyz_symbols(lines, path)
    if suffix in {".gjf", ".com"}:
        return read_gaussian_symbols(lines, path)
    if suffix == ".inp":
        return read_orca_symbols(lines, path)
    raise SystemExit(f"{path} is not a supported coordinate input (.xyz, .gjf, .com, .inp)")


def assert_matching_atom_order(mol, coordinate_input: Path) -> None:
    # SayukiClus consumes the coordinate file while RDKit consumes the helper
    # input. The torsion labels are only meaningful when both files describe the
    # same atom order, so this optional check fails early on count or element
    # mismatches before a long seed-generation workflow is launched.
    rdkit_symbols = [atom.GetSymbol() for atom in mol.GetAtoms()]
    coordinate_symbols = read_coordinate_symbols(coordinate_input)
    if len(rdkit_symbols) != len(coordinate_symbols):
        raise SystemExit(
            "atom-order check failed: RDKit molecule has "
            f"{len(rdkit_symbols)} atoms, coordinate input has {len(coordinate_symbols)}"
        )

    mismatches = [
        (idx + 1, rdkit_symbol, coord_symbol)
        for idx, (rdkit_symbol, coord_symbol) in enumerate(
            zip(rdkit_symbols, coordinate_symbols)
        )
        if rdkit_symbol != coord_symbol
    ]
    if mismatches:
        preview = ", ".join(
            f"{idx}: RDKit {rdkit_symbol} vs coordinate {coord_symbol}"
            for idx, rdkit_symbol, coord_symbol in mismatches[:5]
        )
        raise SystemExit(f"atom-order check failed: {preview}")
    print(
        f"# atom-order check ok: {len(rdkit_symbols)} atoms match {coordinate_input}",
        file=sys.stderr,
    )


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Write one-based A-B-C-D torsions for SayukiClus gentor."
    )
    parser.add_argument("input", nargs="?", type=Path, help="Molecule file readable by RDKit")
    parser.add_argument(
        "-o",
        "--output",
        type=Path,
        default=Path("rdkit-torsions.txt"),
        help="Output torsion file for sayukiclus --torsion-file",
    )
    parser.add_argument(
        "--smarts",
        default=None,
        help="SMARTS pattern whose first two atoms are the central bond",
    )
    parser.add_argument(
        "--smarts-preset",
        "--preset",
        default="lipinski",
        help="Named SMARTS preset when --smarts is not supplied: lipinski, rdkit, heavy, loose",
    )
    parser.add_argument(
        "--list-smarts-presets",
        "--list-presets",
        action="store_true",
        help="List bundled SMARTS presets and exit without importing RDKit",
    )
    parser.add_argument(
        "--rejected-output",
        type=Path,
        help="Optional TSV audit file for matched central bonds skipped before torsion output",
    )
    parser.add_argument(
        "--include-hydrogen-terminals",
        action="store_true",
        help="Allow hydrogens as terminal A/D atoms when no heavy terminal exists",
    )
    parser.add_argument(
        "--coordinate-input",
        "--sayuki-input",
        type=Path,
        help="Optional SayukiClus coordinate file (.xyz/.gjf/.inp) used to check atom order",
    )
    args = parser.parse_args()

    if args.list_smarts_presets:
        sys.stdout.write(smarts_preset_table())
        return 0
    if args.input is None:
        parser.error("input is required unless --list-smarts-presets is used")

    smarts, smarts_preset = resolve_smarts(args.smarts, args.smarts_preset)
    chem = load_rdkit_chem()
    mol = load_molecule(args.input, chem)
    if args.coordinate_input is not None:
        assert_matching_atom_order(mol, args.coordinate_input)
    torsions, rejected = torsions_from_matches(
        mol, smarts, args.include_hydrogen_terminals, chem
    )
    if args.rejected_output is not None:
        args.rejected_output.write_text(rejected_bond_table(rejected))
    if not torsions:
        raise SystemExit("RDKit found no torsions for the selected SMARTS pattern")

    lines = [
        "# Generated by examples/rdkit_gentor_torsions.py",
        f"# input = {args.input}",
        f"# smarts_preset = {smarts_preset}",
        f"# smarts = {smarts}",
    ]
    if args.coordinate_input is not None:
        lines.append(f"# coordinate_input = {args.coordinate_input}")
    if args.rejected_output is not None:
        lines.append(f"# rejected_output = {args.rejected_output}")
    lines.extend(f"{a}-{b}-{c}-{d}" for a, b, c, d in torsions)
    args.output.write_text("\n".join(lines) + "\n")
    print(f"wrote {len(torsions)} torsion(s) to {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
