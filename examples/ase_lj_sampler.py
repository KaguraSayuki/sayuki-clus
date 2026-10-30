#!/usr/bin/env python3
"""CPU-only ASE sampling smoke script using random displacements and LJ energies."""

import argparse
import os
import random

from ase.calculators.lj import LennardJones
from ase.io import read


def write_classic_xyz(path, frames):
    with open(path, "w", encoding="utf-8") as handle:
        for idx, atoms in enumerate(frames, start=1):
            energy_ev = atoms.get_potential_energy()
            handle.write(f"{len(atoms)}\n")
            handle.write(
                f"E={energy_ev:.12f} eV generator=ase-lj-sampler source_frame={idx}\n"
            )
            for atom in atoms:
                handle.write(
                    f"{atom.symbol} {atom.x:.10f} {atom.y:.10f} {atom.z:.10f}\n"
                )


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--frames", type=int, default=6)
    parser.add_argument("--displacement", type=float, default=0.15)
    parser.add_argument("--seed", type=int, default=1)
    args = parser.parse_args()

    input_path = os.environ.get("SAYUKICLUS_INPUT", "input.xyz")
    output_path = os.environ.get("SAYUKICLUS_OUTPUT", "ase_sampled.xyz")
    rng = random.Random(args.seed)
    base = read(input_path)
    frames = []
    for _ in range(args.frames):
        atoms = base.copy()
        for atom in atoms:
            atom.x += rng.uniform(-args.displacement, args.displacement)
            atom.y += rng.uniform(-args.displacement, args.displacement)
            atom.z += rng.uniform(-args.displacement, args.displacement)
        atoms.calc = LennardJones()
        frames.append(atoms)
    write_classic_xyz(output_path, frames)
    print(f"ASE_SAMPLE_FRAMES={len(frames)}")
    print(f"ASE_SAMPLE_OUTPUT={output_path}")


if __name__ == "__main__":
    main()
