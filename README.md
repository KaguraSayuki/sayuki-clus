# SayukiClus

SayukiClus is an independent Rust CLI for conformer and cluster workflows. It
is inspired by the public Molclus workflow, but it does not depend on Molclus,
BaneTask, BaneLib, or private source code.

The current practical loop is:

```text
traj.xyz -> frame jobs -> isomers.xyz -> cluster.xyz
```

SayukiClus keeps every working directory under the current project, normally
`.sayukiclus/`, so the tool can be used from arbitrary folders instead of a
program installation directory.

## Quick Start

Install a release binary on a Linux server without Rust:

```bash
gh auth login
scripts/install-release.sh v0.3.0 --prefix ~/.local --force
```

Run the CREGEN-like sorter:

```bash
sayukiclus isostat -i isomers.xyz -o cluster.xyz
sayukiclus isostat --mode cregen --energy-window 6.0 --rmsd-thresh 0.25
```

Run per-frame jobs and collect optimized structures:

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --command "cp input.xyz result.xyz && echo E=-1.0" \
  --result-xyz result.xyz \
  --energy-regex 'E=([-+0-9.]+)' \
  --jobs 4
```

Run an external CREST-style sampling stage and cluster the result:

```bash
sayukiclus workflow \
  --source sample \
  -i input.xyz \
  --sample-output sampled.xyz \
  --crest-bin crest \
  --crest-runtype v3 \
  -o cluster.xyz
```

When developing from source, replace `sayukiclus` with `cargo run --`.

## Main Commands

- `isostat`: read multi-frame `isomers.xyz`, deduplicate, sort by energy, and
  write `cluster.xyz`.
- `run`: split `traj.xyz` into per-frame jobs, run a shell command or backend
  preset, and collect `isomers.xyz`.
- `sample`: run an external CREST-like sampler and collect conformers,
  rotamers, or both.
- `workflow`: run `run -> isostat` or `sample -> isostat` in one command.
- `inspect`: summarize previous `.sayukiclus/run-*` directories.
- `doctor`: check config, paths, platform, and external backend availability.

Default names follow the Molclus convention: `traj.xyz`, `isomers.xyz`, and
`cluster.xyz`. The default `isostat` thresholds are `0.1 Angstrom`,
`0.25 kcal/mol`, and `298.15 K`.

## Backends

Current runner presets:

- generic shell command
- xTB
- ORCA
- Gaussian
- MOPAC
- ASE bridge
- Open Babel

CREST is treated as a sampling command, not as a hidden per-frame optimizer
backend. ASE now has two explicit roles: `run --backend ase` for per-frame
MLFF optimization/single-point bridge scripts, and `sample --engine ase-md`
for user-provided ASE/MD conformer generation scripts. MAPLE is deferred until
its still-moving interface is stable enough for a separate preset.

## Documentation

- [docs/usage.md](docs/usage.md): everyday CLI examples and config shape.
- [docs/backends.md](docs/backends.md): backend-specific behavior and options.
- [docs/packaging.md](docs/packaging.md): private release binaries and
  no-Rust server installation.
- [docs/mlff-roadmap.md](docs/mlff-roadmap.md): ASE/MAPLE MLFF integration
  plan.
- [docs/backend-research.md](docs/backend-research.md): backend research notes.
- [Plan.md](Plan.md): checked roadmap and remaining implementation phases.
- [AGENTS.md](AGENTS.md): working notes for future coding agents.

## Scope

Implemented highlights:

- multi-frame XYZ read/write with energy parsing
- CREGEN-like `isostat` filters: energy window, RMSD, rotational constants,
  topology, Boltzmann weights, reports, atom-subset RMSD, and PCA report aids
- directory-independent frame runner with parallel jobs, resume, manifests,
  inspection, config files, dry runs, and command placeholders
- standalone `sample` command with CREST conformer/rotamer collection and an
  ASE-MD sampling bridge
- xTB, ORCA, Gaussian, MOPAC, and Open Babel first backend presets
- ASE bridge backend for user-provided MLFF optimization scripts
- Linux release packaging and installer scripts for servers without Rust

Planned or deferred:

- real server validation for xTB, CREST, and release binaries
- MAPLE MLFF CLI preset, deferred while MAPLE is still early and changing
- Shermo interop or thermochemistry/free-energy replacement design
- Molclus `gentor`/`genmer`-like generators as independent modules

The previous Python prototype is kept under `reference/python/` for comparison
only.
