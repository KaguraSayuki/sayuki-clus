from __future__ import annotations

from dataclasses import dataclass, field
from pathlib import Path
import re
from typing import Iterable

from .errors import SayukiClusError


FLOAT_RE = r"[-+]?(?:\d+(?:\.\d*)?|\.\d+)(?:[EeDd][-+]?\d+)?"
DEFAULT_ENERGY_KEYS = (
    "E",
    "Energy",
    "energy",
    "G",
    "FreeEnergy",
    "free_energy",
    "Gibbs",
)


@dataclass
class Atom:
    symbol: str
    x: float
    y: float
    z: float
    extra: tuple[str, ...] = ()


@dataclass
class Frame:
    atoms: list[Atom]
    comment: str = ""
    source_index: int = 0
    energy_hartree: float | None = None
    charge: int | None = None
    multiplicity: int | None = None
    metadata: dict[str, str] = field(default_factory=dict)

    def atom_count(self) -> int:
        return len(self.atoms)


def parse_float(raw: str) -> float:
    return float(raw.strip().replace("D", "E").replace("d", "E").rstrip(",;"))


def _parse_int_token(raw: str) -> int | None:
    try:
        if re.fullmatch(r"[-+]?\d+", raw.strip()):
            return int(raw)
    except ValueError:
        return None
    return None


def parse_comment(comment: str, energy_keys: Iterable[str] | None = None) -> tuple[float | None, int | None, int | None, dict[str, str]]:
    keys = tuple(energy_keys or DEFAULT_ENERGY_KEYS)
    metadata: dict[str, str] = {}

    for match in re.finditer(r"([A-Za-z_][A-Za-z0-9_.-]*)\s*=\s*(\"[^\"]*\"|'[^']*'|\S+)", comment):
        key = match.group(1)
        value = match.group(2).strip().strip("\"'")
        metadata[key] = value.rstrip(",;")

    tokens = comment.split()
    charge = None
    multiplicity = None
    if len(tokens) >= 2:
        charge = _parse_int_token(tokens[0])
        multiplicity = _parse_int_token(tokens[1])
        if multiplicity is not None and multiplicity < 1:
            multiplicity = None

    energy = None
    for key in keys:
        if key in metadata:
            try:
                energy = parse_float(metadata[key])
                break
            except ValueError:
                pass

    if energy is None:
        label = "|".join(re.escape(key) for key in keys)
        pattern = rf"\b(?:{label})\b\s*(?:=|:)\s*({FLOAT_RE})"
        match = re.search(pattern, comment, flags=re.IGNORECASE)
        if match:
            energy = parse_float(match.group(1))

    if energy is None:
        # Molclus-style comments often use "Energy = -123.0 a.u."; support
        # this even when the user overrides energy keys.
        match = re.search(rf"\bEnergy\b\s*(?:=|:)\s*({FLOAT_RE})", comment, flags=re.IGNORECASE)
        if match:
            energy = parse_float(match.group(1))

    if energy is None and len(tokens) == 1:
        try:
            energy = parse_float(tokens[0])
        except ValueError:
            pass

    return energy, charge, multiplicity, metadata


def read_xyz(path: str | Path, energy_keys: Iterable[str] | None = None) -> list[Frame]:
    file_path = Path(path)
    try:
        lines = file_path.read_text(encoding="utf-8").splitlines()
    except UnicodeDecodeError:
        lines = file_path.read_text(encoding="latin-1").splitlines()
    except FileNotFoundError as exc:
        raise SayukiClusError(f"XYZ file not found: {file_path}") from exc

    frames: list[Frame] = []
    line_no = 0
    frame_index = 1

    while line_no < len(lines):
        if not lines[line_no].strip():
            line_no += 1
            continue

        count_line = lines[line_no].strip()
        try:
            atom_count = int(count_line.split()[0])
        except (ValueError, IndexError) as exc:
            raise SayukiClusError(f"{file_path}:{line_no + 1}: expected atom count, got {count_line!r}") from exc

        if atom_count < 0:
            raise SayukiClusError(f"{file_path}:{line_no + 1}: atom count cannot be negative")

        comment_line_no = line_no + 1
        if comment_line_no >= len(lines):
            raise SayukiClusError(f"{file_path}:{line_no + 1}: missing XYZ comment line")
        comment = lines[comment_line_no].rstrip()

        atoms: list[Atom] = []
        first_atom_line = line_no + 2
        for offset in range(atom_count):
            atom_line_no = first_atom_line + offset
            if atom_line_no >= len(lines):
                raise SayukiClusError(f"{file_path}:{line_no + 1}: frame ended before {atom_count} atoms were read")
            parts = lines[atom_line_no].split()
            if len(parts) < 4:
                raise SayukiClusError(f"{file_path}:{atom_line_no + 1}: atom line needs symbol x y z")
            try:
                atoms.append(
                    Atom(
                        symbol=parts[0],
                        x=parse_float(parts[1]),
                        y=parse_float(parts[2]),
                        z=parse_float(parts[3]),
                        extra=tuple(parts[4:]),
                    )
                )
            except ValueError as exc:
                raise SayukiClusError(f"{file_path}:{atom_line_no + 1}: invalid atom coordinate") from exc

        energy, charge, multiplicity, metadata = parse_comment(comment, energy_keys)
        frames.append(
            Frame(
                atoms=atoms,
                comment=comment,
                source_index=frame_index,
                energy_hartree=energy,
                charge=charge,
                multiplicity=multiplicity,
                metadata=metadata,
            )
        )

        frame_index += 1
        line_no = first_atom_line + atom_count

    if not frames:
        raise SayukiClusError(f"XYZ file contains no frames: {file_path}")
    return frames


def format_atom(atom: Atom) -> str:
    base = f"{atom.symbol:<2s} {atom.x:16.10f} {atom.y:16.10f} {atom.z:16.10f}"
    if atom.extra:
        return base + " " + " ".join(atom.extra)
    return base


def xyz_frame_text(frame: Frame, comment: str | None = None) -> str:
    lines = [str(len(frame.atoms)), frame.comment if comment is None else comment]
    lines.extend(format_atom(atom) for atom in frame.atoms)
    return "\n".join(lines) + "\n"


def write_xyz(path: str | Path, frames: Iterable[tuple[Frame, str | None] | Frame]) -> None:
    file_path = Path(path)
    file_path.parent.mkdir(parents=True, exist_ok=True)
    with file_path.open("w", encoding="utf-8", newline="\n") as handle:
        for item in frames:
            if isinstance(item, tuple):
                frame, comment = item
            else:
                frame, comment = item, None
            handle.write(xyz_frame_text(frame, comment))
