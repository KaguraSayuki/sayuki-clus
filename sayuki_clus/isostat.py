from __future__ import annotations

from dataclasses import dataclass, field
import json
import math
from pathlib import Path
from typing import Iterable

from .errors import SayukiClusError
from .xyz import Frame, read_xyz, write_xyz


HARTREE_TO_KCAL_MOL = 627.5094740631
KB_HARTREE_PER_K = 3.166811563e-6


@dataclass
class Cluster:
    representative: Frame
    fingerprint: list[float]
    members: list[Frame] = field(default_factory=list)

    def __post_init__(self) -> None:
        if not self.members:
            self.members.append(self.representative)

    @property
    def count(self) -> int:
        return len(self.members)


@dataclass
class ClusterStats:
    delta_e_kcal: float
    struct_min_angstrom: float
    boltzmann_weight: float | None


@dataclass
class IsostatResult:
    clusters: list[Cluster]
    stats: list[ClusterStats]
    input_count: int
    geom_threshold: float
    energy_threshold_kcal: float
    temperature: float

    def to_json_text(self) -> str:
        payload = {
            "input_count": self.input_count,
            "cluster_count": len(self.clusters),
            "geom_threshold_angstrom": self.geom_threshold,
            "energy_threshold_kcal_mol": self.energy_threshold_kcal,
            "temperature_k": self.temperature,
            "clusters": [
                {
                    "index": idx + 1,
                    "source_frame": cluster.representative.source_index,
                    "member_count": cluster.count,
                    "energy_hartree": cluster.representative.energy_hartree,
                    "delta_e_kcal_mol": self.stats[idx].delta_e_kcal,
                    "struct_min_angstrom": self.stats[idx].struct_min_angstrom,
                    "boltzmann_weight": self.stats[idx].boltzmann_weight,
                }
                for idx, cluster in enumerate(self.clusters)
            ],
        }
        return json.dumps(payload, indent=2, sort_keys=True) + "\n"


def distance_fingerprint(frame: Frame) -> list[float]:
    atoms = frame.atoms
    values: list[float] = []
    for i in range(len(atoms)):
        ai = atoms[i]
        for j in range(i + 1, len(atoms)):
            aj = atoms[j]
            dx = ai.x - aj.x
            dy = ai.y - aj.y
            dz = ai.z - aj.z
            values.append(math.sqrt(dx * dx + dy * dy + dz * dz))
    values.sort()
    return values


def fingerprint_diff(left: list[float], right: list[float]) -> float:
    if len(left) != len(right):
        return math.inf
    if not left:
        return 0.0
    return max(abs(a - b) for a, b in zip(left, right))


def _require_energies(frames: Iterable[Frame]) -> None:
    missing = [frame.source_index for frame in frames if frame.energy_hartree is None]
    if missing:
        preview = ", ".join(str(idx) for idx in missing[:8])
        suffix = "" if len(missing) <= 8 else ", ..."
        raise SayukiClusError(f"isostat requires energies in all frames; missing frame(s): {preview}{suffix}")


def cluster_frames(
    frames: list[Frame],
    *,
    geom_threshold: float = 0.1,
    energy_threshold_kcal: float = 0.25,
    temperature: float = 298.15,
    top: int | None = None,
) -> IsostatResult:
    if geom_threshold <= 0.0:
        raise SayukiClusError("geometry threshold must be positive")
    if energy_threshold_kcal <= 0.0:
        raise SayukiClusError("energy threshold must be positive")
    if temperature <= 0.0:
        raise SayukiClusError("temperature must be positive")
    if top is not None and top <= 0:
        raise SayukiClusError("--top must be a positive integer")

    _require_energies(frames)
    ordered = sorted(frames, key=lambda frame: frame.energy_hartree if frame.energy_hartree is not None else math.inf)
    clusters: list[Cluster] = []

    for frame in ordered:
        fp = distance_fingerprint(frame)
        matched: Cluster | None = None

        for cluster in clusters:
            assert frame.energy_hartree is not None
            assert cluster.representative.energy_hartree is not None
            delta_e = abs(frame.energy_hartree - cluster.representative.energy_hartree) * HARTREE_TO_KCAL_MOL
            if delta_e >= energy_threshold_kcal:
                continue
            delta_g = fingerprint_diff(fp, cluster.fingerprint)
            if delta_g >= geom_threshold:
                continue
            matched = cluster
            break

        if matched is None:
            clusters.append(Cluster(representative=frame, fingerprint=fp))
        else:
            matched.members.append(frame)

    if top is not None:
        clusters = clusters[:top]

    stats = compute_stats(clusters, temperature)
    return IsostatResult(
        clusters=clusters,
        stats=stats,
        input_count=len(frames),
        geom_threshold=geom_threshold,
        energy_threshold_kcal=energy_threshold_kcal,
        temperature=temperature,
    )


def compute_stats(clusters: list[Cluster], temperature: float) -> list[ClusterStats]:
    if not clusters:
        return []

    min_energy = min(cluster.representative.energy_hartree for cluster in clusters if cluster.representative.energy_hartree is not None)
    weights: list[float] = []
    partition = 0.0
    for cluster in clusters:
        assert cluster.representative.energy_hartree is not None
        weight = math.exp(-(cluster.representative.energy_hartree - min_energy) / (KB_HARTREE_PER_K * temperature))
        weights.append(weight)
        partition += weight

    struct_mins: list[float] = []
    for i, cluster in enumerate(clusters):
        best = math.inf
        for j, other in enumerate(clusters):
            if i == j:
                continue
            best = min(best, fingerprint_diff(cluster.fingerprint, other.fingerprint))
        if math.isinf(best):
            best = 0.0
        struct_mins.append(best)

    stats: list[ClusterStats] = []
    for cluster, struct_min, raw_weight in zip(clusters, struct_mins, weights):
        assert cluster.representative.energy_hartree is not None
        stats.append(
            ClusterStats(
                delta_e_kcal=(cluster.representative.energy_hartree - min_energy) * HARTREE_TO_KCAL_MOL,
                struct_min_angstrom=struct_min,
                boltzmann_weight=raw_weight / partition if partition > 0.0 else None,
            )
        )
    return stats


def cluster_comment(index: int, cluster: Cluster, stats: ClusterStats) -> str:
    energy = cluster.representative.energy_hartree
    assert energy is not None
    pieces = [
        f"Energy = {energy:.12f} a.u.",
        f"DE = {stats.delta_e_kcal:.6f} kcal/mol",
        f"cluster = {index}",
        f"count = {cluster.count}",
        f"source_frame = {cluster.representative.source_index}",
        f"DGmin = {stats.struct_min_angstrom:.6f} Angstrom",
    ]
    if stats.boltzmann_weight is not None:
        pieces.append(f"Boltzmann_w = {stats.boltzmann_weight:.8f}")
    if cluster.representative.comment:
        pieces.append(f"original_comment = {cluster.representative.comment!r}")
    return " ".join(pieces)


def write_cluster_xyz(path: str | Path, result: IsostatResult) -> None:
    frames_with_comments = [
        (cluster.representative, cluster_comment(idx + 1, cluster, result.stats[idx]))
        for idx, cluster in enumerate(result.clusters)
    ]
    write_xyz(path, frames_with_comments)


def summary_table(result: IsostatResult) -> str:
    lines = []
    lines.append(f"Input frames: {result.input_count}")
    lines.append(f"Clusters:     {len(result.clusters)}")
    lines.append(f"Thresholds:   geometry < {result.geom_threshold:g} A, energy < {result.energy_threshold_kcal:g} kcal/mol")
    lines.append("")
    header = f"{'#':>4} {'frame':>7} {'energy(H)':>18} {'DE(kcal/mol)':>14} {'count':>7} {'DGmin(A)':>10} {'Boltzmann':>12}"
    lines.append(header)
    lines.append("-" * len(header))
    for idx, cluster in enumerate(result.clusters):
        stats = result.stats[idx]
        energy = cluster.representative.energy_hartree
        weight = "" if stats.boltzmann_weight is None else f"{stats.boltzmann_weight:.6f}"
        lines.append(
            f"{idx + 1:>4} {cluster.representative.source_index:>7} "
            f"{energy:>18.10f} {stats.delta_e_kcal:>14.6f} "
            f"{cluster.count:>7} {stats.struct_min_angstrom:>10.6f} {weight:>12}"
        )
    return "\n".join(lines) + "\n"


def run_isostat(
    input_path: str | Path,
    output_path: str | Path,
    *,
    geom_threshold: float = 0.1,
    energy_threshold_kcal: float = 0.25,
    temperature: float = 298.15,
    top: int | None = None,
    energy_keys: Iterable[str] | None = None,
) -> IsostatResult:
    frames = read_xyz(input_path, energy_keys=energy_keys)
    result = cluster_frames(
        frames,
        geom_threshold=geom_threshold,
        energy_threshold_kcal=energy_threshold_kcal,
        temperature=temperature,
        top=top,
    )
    write_cluster_xyz(output_path, result)
    return result
