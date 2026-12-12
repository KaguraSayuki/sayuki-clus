# SayukiClus

SayukiClus runs conformer searches and cluster workflows on CREST, xTB, Gaussian, and ORCA, from any directory. It is an independent Rust program, inspired by the public Molclus workflow, and does not depend on Molclus, BaneTask, BaneLib, or private source code.

Each molecule is a **job**: a directory with its structure file and `job.toml`. The standard route is CREST sampling, then a Gaussian optimization with frequencies, then an ORCA single point, ranked by free energy. Each step stops for review by default. A structure counts as finished only with its program's own convergence evidence. Any other structure is held with a reason, and nothing passes a held structure on to the next step.

## Status

Latest release: `v1.0.0`. Latest prerelease: `v1.1.0-rc.1`, the release candidate for 1.1, which adds free-energy screening in frequency steps, protected stereocenters, ORCA 7 support, and GOAT sampling; install it by its tag, as `latest` stays on the stable release. 1.0 replaces the 0.4 project and stage files with one `job.toml` per job and a `site.toml` that needs only user permissions. A job runs the same way locally and on Slurm or PBS, and its results land in `results/`, which includes a single-file report page that can try other selection rules in the browser. Each release also carries `workbench.html`, an offline page for viewing structures, making torsion and cluster seeds, and removing duplicates. `sayukiclus dev migrate` converts the standard 0.4 projects into jobs. See the release notes of [1.1.0-rc.1](docs/releases/v1.1.0-rc.1.md) and [1.0.0](docs/releases/v1.0.0.md), and of [rc.1](docs/releases/v1.0.0-rc.1.md), [beta.2](docs/releases/v1.0.0-beta.2.md), and [beta.1](docs/releases/v1.0.0-beta.1.md) for the changes on the way.

## Install

On a Linux server or a Mac, without Rust or administrator rights:

```bash
curl -fsSL https://raw.githubusercontent.com/KaguraSayuki/sayuki-clus/main/scripts/install-release.sh | sh -s -- latest --prefix ~/.local --force
sayukiclus --version
```

The installer does the following:

- picks the build for the machine: Linux x86_64 or arm64, or macOS;
- checks it against the release's `SHA256SUMS`;
- installs it into `~/.local/bin`;
- runs a short self-test.

On Windows, unpack `sayukiclus-x86_64-pc-windows-msvc.zip`, or `sayukiclus-aarch64-pc-windows-msvc.zip` on Arm, from the release page. The Windows build is for files on your own PC, such as `isostat` and `thermo` on logs copied from the cluster. Jobs run on the Linux cluster.

## Quick Start

Once per cluster, read a job script that works there and probe each program on a compute node:

```bash
sayukiclus site init --from job.sh
sayukiclus site probe            # after the probe job has ended
```

For each molecule:

```bash
sayukiclus new dopamine.gjf --solvent water
cd dopamine
sayukiclus check
sayukiclus go                    # runs or submits the next step, then stops for review
sayukiclus status                # progress, held structures with reasons, what to do next
```

Held structures are handled with `retry`, `accept --reason`, and `drop`.

`results/` is rebuilt after every step and every decision. It holds:

| File | Contents |
| --- | --- |
| `report.html` | One offline page with the ranking, charts, a 3D view, and the held structures. It can try other selection rules. |
| `summary.csv` | The ranking, for Excel. |
| `ensemble.xyz` | The final ensemble, for VMD. |
| `structures/*.gjf` | One file per final structure, for GaussView. |
| `methods.txt` | The programs, methods, and selection rules. |

Typing `sayukiclus` alone at a terminal opens a numbered menu that does the same.

Tools that need no job:

```bash
sayukiclus isostat -i isomers.xyz -o cluster.xyz --report isostat.txt   # deduplicate and rank an ensemble
sayukiclus gen torsion -i molecule.xyz --auto-torsions --count 50       # starting structures
sayukiclus thermo gaussian ...                                          # RRHO/qRRHO from frequency logs
```

`workbench.html`, on each release page, does the first two in a browser, offline: it opens XYZ, `.gjf`, `.inp`, and Gaussian and ORCA logs, turns bonds you click into torsion seeds, assembles clusters from fragments, and removes duplicates.

## Documentation

| English | 中文 |
| --- | --- |
| [Quick Start](docs/quickstart.en.md) | [快速开始](docs/quickstart.zh.md) |
| [Manual](docs/manual.en.md): the six tasks | [手册](docs/manual.zh.md)：六个任务 |
| [Tools](docs/tools.en.md): `gen`, `isostat`, `thermo` | [工具](docs/tools.zh.md) |
| [Maintainer Guide](docs/maintainer-guide.en.md) | [维护人指南](docs/maintainer-guide.zh.md) |
| [Job Reference](docs/job-reference.en.md) | [任务参考](docs/job-reference.zh.md) |
| [Command Reference](docs/command-reference.md) | |

The 0.4 documentation is in `docs/archive/0.4/`. The GitHub Wiki under `docs/wiki/` is generated from these pages by `scripts/sync-wiki-docs.sh`.

Design and development: [1.0 overhaul](docs/v1-overhaul.zh.md), [Plan](Plan.md), [Agent Notes](AGENTS.md), [Packaging](docs/packaging.md), and the [archive](docs/archive/) of earlier design notes and validation records.

## Agent Skill

Each release has a `sayukiclus-skill.zip` asset: the `skills/sayukiclus` folder, for agents that run SayukiClus on a person's behalf. It asks the person to choose the machine, resources, methods, and how far to go, and it holds every submission, retry, acceptance, or dropped structure for their approval.

## Scope

- Programs: CREST, xTB, Gaussian, and ORCA in jobs. 0.4's other backends (MOPAC, Open Babel, ASE, MAPLE, a generic shell command) stay under the hidden `sayukiclus dev`, with no compatibility promise.
- Schedulers: Slurm and PBS, or this machine. The whole setup needs user permissions only.
- The convergence gate, and checks for suspicious structures: bond changes with metal-aware cutoffs, imaginary frequencies at minima, spin contamination, and wavefunction stability.
- isostat: CREGEN-like deduplication with energy windows, permutation-invariant RMSD, rotational constants, topology, and Boltzmann weights. It writes text, JSON, TSV, and offline HTML reports.
- Thermochemistry: RRHO and qRRHO from Gaussian and ORCA frequency logs, with standard-state corrections. Full Shermo parity is not claimed.
- Planned for 1.0 (see [Plan](Plan.md)): validation against CREGEN and Shermo.
