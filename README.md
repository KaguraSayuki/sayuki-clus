# SayukiClus

SayukiClus is an independent Rust CLI for conformer and cluster workflows. It
is inspired by the public Molclus workflow, but it does not depend on Molclus,
BaneTask, BaneLib, or private source code.

The practical loop is:

```text
traj.xyz -> frame jobs -> isomers.xyz -> cluster.xyz
```

SayukiClus keeps work files under the current project, normally
`.sayukiclus/`, so it can be used from arbitrary folders instead of a program
installation directory.

## Status

Current target: `v0.2.0-alpha.1` prerelease.

This alpha is suitable for command-shape review, fake-backend smoke tests, and
small local examples. Real xTB/CREST/ASE/ORCA/Gaussian/MOPAC/Open Babel server
validation is still pending.

## Quick Start

Install a prerelease binary on a Linux server without Rust:

```bash
gh auth login
scripts/install-release.sh v0.2.0-alpha.1 --prefix ~/.local --force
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

Run sampling first, then cluster:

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

## Documentation

Wiki-style user docs live in `docs/` and are versioned with the code.

| English | 中文 |
| --- | --- |
| [Wiki Home](docs/index.en.md) | [文档首页](docs/index.zh.md) |
| [User Guide](docs/user-guide.en.md) | [用户指南](docs/user-guide.zh.md) |
| [CLI Reference](docs/cli-reference.en.md) | [CLI 参考](docs/cli-reference.zh.md) |
| [Configuration](docs/config.en.md) | [配置说明](docs/config.zh.md) |
| [Backends](docs/backends.en.md) | [后端说明](docs/backends.zh.md) |
| [Troubleshooting](docs/troubleshooting.en.md) | [故障排查](docs/troubleshooting.zh.md) |

Additional developer and roadmap notes:

- [Packaging](docs/packaging.md)
- [MLFF Roadmap](docs/mlff-roadmap.md)
- [Backend Research Notes](docs/backend-research.md)
- [Plan](Plan.md)
- [Agent Notes](AGENTS.md)

## Main Commands

- `isostat`: deduplicate, sort, filter, and report a multi-frame XYZ ensemble.
- `run`: split `traj.xyz`, run a generic command or backend preset per frame,
  and collect `isomers.xyz`.
- `sample`: run CREST-style sampling or an ASE-MD bridge and collect
  `sampled.xyz`.
- `workflow`: run `run -> isostat` or `sample -> isostat` in one command.
- `inspect`: summarize previous `.sayukiclus/run-*` directories.
- `doctor`: check config, paths, platform, and external backend availability.

## Backends

Current runner presets:

- generic shell command
- xTB
- ORCA
- Gaussian
- MOPAC
- ASE bridge
- Open Babel

CREST is exposed as sampling through `sample`, not as `run --backend crest`.
ASE has two roles: `run --backend ase` for per-frame optimization/single-point
bridge scripts, and `sample --engine ase-md` for user-provided ASE/MD
conformer generation scripts.

## Scope

Implemented highlights:

- multi-frame XYZ read/write with energy, charge, and spin parsing
- CREGEN-like filters: energy window, RMSD, rotational constants, topology,
  Boltzmann weights, atom-subset RMSD, PCA report aids, and text reports
- directory-independent frame runner with parallel jobs, resume, manifests,
  inspection, config files, dry runs, and command placeholders
- standalone `sample` command with CREST conformer/rotamer collection and an
  ASE-MD sampling bridge
- Linux release packaging and installer scripts for servers without Rust

Planned or deferred:

- real server validation for xTB, CREST, ASE, and release binaries
- MAPLE MLFF CLI preset, deferred while MAPLE is still early and changing
- Shermo interop or thermochemistry/free-energy replacement design
- Molclus `gentor`/`genmer`-like generators as independent modules

The previous Python prototype is kept under `reference/python/` for comparison
only.
