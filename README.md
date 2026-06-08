# SayukiClus

SayukiClus is an independent conformer and cluster workflow tool. It is inspired
by the public Molclus workflow, but it does not depend on Molclus, BaneTask, or
BaneLib.

The first implemented target is an `isostat` replacement:

```bash
python3 -m sayuki_clus isostat
python3 -m sayuki_clus isostat -i isomers.xyz -o cluster.xyz
python3 -m sayuki_clus isostat --geom-thresh 0.1 --energy-thresh 0.25 --temperature 298.15
```

Defaults follow the common Molclus `isostat` convention:

- input: `isomers.xyz`
- output: `cluster.xyz`
- geometry threshold: `0.1 Angstrom`
- energy threshold: `0.25 kcal/mol`
- temperature: `298.15 K`

`isostat` mode reads multi-frame XYZ files, extracts energies from comment lines
such as `E=-40.0`, `Energy = -40.0 a.u.`, or `0 1 E=-40.0`, removes duplicate
structures using a sorted distance-matrix fingerprint, sorts cluster
representatives by energy, and writes a new multi-frame XYZ.

There is also an early generic batch runner:

```bash
python3 -m sayuki_clus run --command "cp input.xyz result.xyz" --result-xyz result.xyz
```

The runner splits `traj.xyz` into per-frame work directories under `.sayukiclus/`,
runs the command in each directory, and collects `isomers.xyz`. It is intentionally
generic for now; backend-specific Gaussian/ORCA/MOPAC/xTB adapters will be added
as separate modules.

## Scope

Implemented in v0:

- multi-frame XYZ read/write
- `isostat`-style energy + distance-matrix deduplication
- energy sorting
- Boltzmann weights
- simple directory-independent batch runner

Planned:

- backend adapters for xTB, ORCA, Gaussian, MOPAC, and Open Babel
- resume/reuse logic for previously completed frame jobs
- `settings.ini` compatibility importer
- `gentor`/`genmer`-like structure generators as independent modules
