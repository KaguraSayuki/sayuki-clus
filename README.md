# SayukiClus

SayukiClus is an independent conformer and cluster workflow tool written in
Rust. It is inspired by the public Molclus workflow, but it does not depend on
Molclus, BaneTask, or BaneLib.

The current target is a directory-independent Molclus-style loop:

```text
traj.xyz -> frame jobs -> isomers.xyz -> cluster.xyz
```

## Usage

Deduplicate and sort optimized structures:

```bash
cargo run -- isostat
cargo run -- isostat -i isomers.xyz -o cluster.xyz
cargo run -- isostat --geom-thresh 0.1 --energy-thresh 0.25 -T 298.15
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

Run a generic per-frame backend and collect `isomers.xyz`:

```bash
cargo run -- run \
  -i traj.xyz \
  -o isomers.xyz \
  --command "cp input.xyz result.xyz && echo E=-1.0" \
  --result-xyz result.xyz \
  --energy-regex 'E=([-+0-9.]+)'
```

Run the full loop in one command:

```bash
cargo run -- workflow \
  -i traj.xyz \
  --command "cp input.xyz result.xyz && echo E=-1.0" \
  --result-xyz result.xyz \
  --energy-regex 'E=([-+0-9.]+)' \
  -o cluster.xyz
```

The runner splits `traj.xyz` into per-frame work directories under
`.sayukiclus/`, runs the command in each directory, and collects `isomers.xyz`.
It is intentionally generic for now; backend-specific Gaussian/ORCA/MOPAC/xTB
adapters will be added as separate modules.

## Scope

Implemented:

- multi-frame XYZ read/write
- `isostat`-style energy + distance-matrix deduplication
- energy sorting
- Boltzmann weights
- directory-independent batch runner
- one-shot `workflow` command

Planned:

- backend adapters for xTB, ORCA, Gaussian, MOPAC, and Open Babel
- resume/reuse logic for previously completed frame jobs
- `settings.ini` compatibility importer
- `gentor`/`genmer`-like structure generators as independent modules

The previous Python prototype is kept under `reference/python/` for comparison.
