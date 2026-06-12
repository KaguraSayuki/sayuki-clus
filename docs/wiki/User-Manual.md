# SayukiClus User Manual

SayukiClus is a workflow coordinator for conformer and cluster calculations.
It does not try to replace xTB, CREST, ORCA, Gaussian, MOPAC, Open Babel, ASE,
MAPLE, or Shermo. Instead, it gives those programs a reproducible operating
system: project stages, stable files, resource planning, scheduler submission,
result collection, provenance labels, and final ensemble cleanup.

This page is the English primary wiki manual. The Chinese wiki page is a
translation. The canonical versioned manual lives in the repository:

https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/manual.en.md

## 1. Quickstart

Install a release binary:

```bash
gh auth login
scripts/install-release.sh latest --prefix ~/.local --force
sayukiclus --version
```

Create a standard production project:

```bash
sayukiclus new molecule-job
cd molecule-job
cp /path/to/input.xyz input.xyz
sayukiclus check
sayukiclus status
sayukiclus plan crest
```

Run the standard route:

```bash
sayukiclus go crest
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
sayukiclus submit orca-final-sp
sayukiclus collect orca-final-sp
sayukiclus final --dry-run
sayukiclus final
```

For a quick CREST/xTB prescreen:

```bash
sayukiclus new --quick quick-job
cd quick-job
cp /path/to/input.xyz input.xyz
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

## 2. Design Philosophy

SayukiClus separates workflow orchestration from scientific method definition.
This is the most important design choice.

SayukiClus owns:

- project layout;
- stage order;
- resources and scheduler state;
- frame execution;
- collection and retry;
- metadata and provenance;
- ensemble filtering.

External programs own:

- methods and basis sets;
- SCF and optimization behavior;
- force fields or ML models;
- solvation and program-specific physics;
- native input syntax.

This is why Gaussian routes stay in `.gjf`, ORCA blocks stay in `.inp`, CREST
3 settings stay in CREST TOML, and SayukiClus TOML describes how the workflow
is operated.

## 3. Core Abstractions

| Concept | Meaning |
| --- | --- |
| Project | A directory containing input, stage files, templates, logs, and outputs. |
| Stage | One named workflow step such as `crest`, `gaussian-optfreq`, or `final`. |
| Task file | A TOML file describing one SayukiClus operation. |
| Backend adapter | A thin wrapper that prepares files, runs a program, parses energy, and collects geometry. |
| Frame | One structure in a multi-frame XYZ. |
| Provenance | XYZ comment metadata used to align and rank later stages. |

Stable files:

| File | Role |
| --- | --- |
| `input.xyz` | Single input structure for sampling or generated projects. |
| `traj.xyz` | Candidate structures for per-frame runs. |
| `sampled.xyz` | Ensemble collected from sampling. |
| `isomers.xyz` | Optimized or evaluated ensemble. |
| `cluster.xyz` | Final filtered and sorted ensemble. |
| `.sayukiclus/` | Work directories, logs, manifests, and scheduler state. |

## 4. How The Main Features Work

### Candidate Generation

`generate gentor` prepares torsion-based candidates. It rotates selected or
auto-detected bonds, rejects collisions, and can deduplicate distance
fingerprints. It is intentionally lighter than SMARTS/RDKit-level chemistry:
its purpose is deterministic seed preparation.

`generate genmer` assembles rigid fragments into clusters or host-guest
starting structures. It applies placement regions, pair-distance windows,
quotas, and deduplication modes to reduce repeated assemblies.

### Sampling

`sample` starts from one structure and asks CREST or an ASE-MD script to create
an ensemble. This differs from `run`, which starts from an existing multi-frame
XYZ and evaluates each frame independently.

### Per-Frame Runs

`run` splits `traj.xyz` into independent frame directories. Each frame gets an
`input.xyz`, a backend command, a `run.log`, a status file, and optionally a
collected energy. Frame independence is what makes local parallelism,
Slurm/PBS arrays, resume, retry, and append safe.

### Isostat

`isostat` is the CREGEN-like cleanup step. It clusters, filters, sorts, and
reports multi-frame XYZ ensembles. Early stages often rank by `E`; final
free-energy stages should rank by `G` after thermochemistry labels exist.

### Thermochemistry

`thermo` writes thermochemistry metadata back into XYZ comments. The standard
design is Gaussian opt/freq corrections plus ORCA high-level single-point
energies, then `thermo combine`, then final `isostat --energy-key G`.

## 5. Backend Meaning

| Backend | Typical role |
| --- | --- |
| xTB | Cheap optimization and prescreening. |
| CREST | Conformer/rotamer sampling through `sample`. |
| Gaussian | Opt/freq geometries and frequency corrections. |
| ORCA | High-level single points or ORCA-only DFT routes. |
| MOPAC | Semiempirical compatibility. |
| Open Babel | Conversion, hydrogens, 3D generation, force-field preoptimization. |
| ASE | User-owned Python calculator or MD bridge. |
| MAPLE | CLI single-point, optimization, or frequency checks. |

MAPLE TS, IRC, scan, and NEB tasks are not supported or planned SayukiClus
backend targets.

## 6. Standard Workflow Logic

The standard route is:

1. CREST/GFN2-xTB sampling and population cleanup.
2. Gaussian `Opt Freq` on selected conformers.
3. ORCA high-level single points on Gaussian geometries.
4. `thermo combine` to add Gaussian frequency corrections to ORCA energies.
5. Final `isostat` using `G`.

Important outputs:

```text
outputs/cluster.crest-pop5.xyz
outputs/isomers.gaussian-optfreq.xyz
outputs/isomers.orca-sp-final.xyz
outputs/isomers.final-free-energy.xyz
outputs/cluster.final-free-energy.xyz
```

The final file is sorted by combined free-energy labels, not just electronic
energy.

## 7. Failure Recovery

Before large jobs:

```bash
sayukiclus check
sayukiclus plan <stage>
```

After scheduler jobs:

```bash
sayukiclus collect <stage>
sayukiclus status <stage>
```

For failed frames:

```bash
sayukiclus retry <stage>
sayukiclus collect <stage>
```

If the same frame fails repeatedly, inspect
`.sayukiclus/.../frame_XXXXXX/run.log` and the generated native input file.
