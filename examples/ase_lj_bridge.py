#!/usr/bin/env python3
"""CPU-only ASE bridge smoke script using the built-in Lennard-Jones calculator."""

import os

from ase.calculators.lj import LennardJones
from ase.io import read, write
from ase.optimize import BFGS


def main() -> None:
    input_path = os.environ.get("SAYUKICLUS_INPUT", "input.xyz")
    output_path = os.environ.get("SAYUKICLUS_OUTPUT", "ase.xyz")
    fmax = float(os.environ.get("SAYUKICLUS_ASE_FMAX", "0.05"))
    steps = int(os.environ.get("SAYUKICLUS_ASE_STEPS", "20"))

    atoms = read(input_path)
    atoms.calc = LennardJones()
    optimizer = BFGS(atoms, logfile="ase-opt.log")
    optimizer.run(fmax=fmax, steps=steps)
    energy_ev = atoms.get_potential_energy()
    write(output_path, atoms, format="xyz")
    print(f"ASE_ENERGY={energy_ev:.12f}")
    print(f"ASE_STEPS={optimizer.nsteps}")


if __name__ == "__main__":
    main()
