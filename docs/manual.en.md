# SayukiClus Manual

This manual is the user-facing entry point for SayukiClus. It teaches the
normal production workflow first, then explains the concepts and reference
surfaces needed to customize it.

SayukiClus does not replace xTB, CREST, ORCA, Gaussian, MOPAC, Open Babel,
ASE, MAPLE, or Shermo. It coordinates those programs: it prepares per-frame
work directories, runs or submits jobs, collects XYZ ensembles, writes
provenance labels, and performs CREGEN-like sorting or thermochemistry
post-processing.

## 1. Quick Start

Install a release binary on a Linux server:

```bash
gh auth login
scripts/install-release.sh latest --prefix ~/.local --force
sayukiclus --version
```

Create a standard Gaussian/ORCA production project:

```bash
sayukiclus new dopamine-job
cd dopamine-job
cp /path/to/input.xyz input.xyz
```

Edit the native input templates before production:

```bash
$EDITOR templates/gaussian-pbe0-631gdp-dcm.gjf
$EDITOR templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp
```

Check and preview before spending compute time:

```bash
sayukiclus check
sayukiclus status
sayukiclus plan crest
```

Run the normal production sequence:

```bash
sayukiclus go crest
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
sayukiclus submit orca-final-sp
sayukiclus collect orca-final-sp
sayukiclus final --dry-run
sayukiclus final
```

For a fast CREST/xTB prescreening project:

```bash
sayukiclus new --quick quick-job
cd quick-job
cp /path/to/input.xyz input.xyz
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

## 2. Essential Concepts

### Project Directory

A production project is an ordinary directory. It contains the input molecule,
stage task files, native program templates, work directories, logs, and final
outputs. You can move or archive the whole directory as one reproducible task.

The generated standard project has three layers:

| Layer | File or directory | Purpose |
| --- | --- | --- |
| Project index | `sayuki.project.toml` | Names each stage and points to its task file. |
| Stage task files | `00-*.toml`, `01-*.toml`, ... | SayukiClus orchestration: inputs, outputs, resources, scheduler behavior, and post-processing. |
| Native templates | `templates/*` | Program-specific chemistry input such as CREST TOML, xTB xcontrol, Gaussian `.gjf`, and ORCA `.inp`. |

### Default File Names

SayukiClus keeps Molclus-like names where they are useful:

| File | Meaning |
| --- | --- |
| `input.xyz` | Single input structure for sampling or generated projects. |
| `traj.xyz` | Candidate structures for per-frame optimization. |
| `sampled.xyz` | Structures collected from a sampling engine. |
| `isomers.xyz` | Per-frame optimized or evaluated ensemble. |
| `cluster.xyz` | Final sorted and filtered ensemble. |
| `.sayukiclus/` | Work directories, frame logs, manifests, scheduler state, and intermediate files. |

### Production Commands

Use these commands during normal work:

| Command | Meaning |
| --- | --- |
| `new` | Create a production project. |
| `check` | Strict preflight for project or task file. |
| `status` | List project stages or show failed frames for a stage. |
| `plan` | Dry-run a stage or task file. |
| `go` | Run a local stage or task file. |
| `submit` | Submit a scheduler-backed stage. |
| `collect` | Collect a submitted stage after jobs finish. |
| `retry` | Rerun failed frames for a stage. |
| `final` | Run the standard final free-energy cleanup chain. |

The lower-level commands still exist, but they are mostly for development,
testing, wrappers, and custom automation: `project`, `stage`, `workflow`,
`doctor`, `init`, `recipe`, `script`, `generate`, `run`, `sample`, `isostat`,
`thermo`, and `inspect`.

### Durable State

Do not preserve a long shell command as the main record of a production task.
Use TOML files as durable state, then use command-line flags only for temporary
overrides.

## 3. Installation

Release binaries are intended for Linux servers without Rust:

```bash
scripts/install-release.sh latest --prefix ~/.local --force
```

For private repositories, authenticate with either `gh` or `GH_TOKEN`:

```bash
gh auth login
# or
export GH_TOKEN=...
```

Developers can build from source:

```bash
cargo test
cargo run -- --help
```

Release packaging details live in [Packaging And Server Installation](packaging.md).

## 4. Production Workflows

### Quick CREST/xTB Prescreening

Use this when you need a cheap first conformer set or a quick sanity check.

```bash
sayukiclus new --quick quick-job
cd quick-job
cp /path/to/input.xyz input.xyz
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

Expected main output:

```text
outputs/cluster.crest-pop5.xyz
```

This route stops before Gaussian or ORCA. It is useful for input cleanup,
method scouting, and rough population filtering.

### Standard Gaussian/ORCA Route

Use this when you want a production-style route:

1. CREST/GFN2-xTB sampling and population cleanup.
2. Gaussian `Opt Freq` on selected conformers.
3. ORCA high-level single points on Gaussian geometries.
4. `thermo combine` to add Gaussian frequency corrections to ORCA energies.
5. Final `isostat` using `G`.

```bash
sayukiclus new molecule-job
cd molecule-job
cp /path/to/input.xyz input.xyz
sayukiclus check
sayukiclus plan crest
sayukiclus go crest
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
sayukiclus submit orca-final-sp
sayukiclus collect orca-final-sp
sayukiclus final --dry-run
sayukiclus final
```

Important outputs:

```text
outputs/cluster.crest-pop5.xyz
outputs/isomers.gaussian-optfreq.xyz
outputs/isomers.orca-sp-final.xyz
outputs/isomers.final-free-energy.xyz
outputs/cluster.final-free-energy.xyz
```

### Scheduler Submission And Recovery

Use `submit` only for stages configured with a scheduler such as Slurm or PBS.
After the scheduler reports completion, run `collect`.

```bash
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
```

If some frames fail:

```bash
sayukiclus status gaussian-optfreq
sayukiclus retry gaussian-optfreq
sayukiclus collect gaussian-optfreq
```

`retry` adds the failed frame list and resumes/appends rather than rerunning the
whole ensemble.

### Single Task File Mode

For small custom tasks, use one TOML file:

```bash
sayukiclus init --template xtb
$EDITOR sayuki.toml
sayukiclus check --config sayuki.toml
sayukiclus plan sayuki.toml
sayukiclus go sayuki.toml
```

This mode is convenient for method tests, but production chains are easier to
operate as project directories.

## 5. Configuration

TOML files describe orchestration: paths, resources, scheduler behavior,
collection, and post-processing. Keep detailed chemistry in native input files
when the backend has a mature format.

Common user-facing sections:

| Section | User question answered |
| --- | --- |
| `[workflow]` | What kind of stage is this and what final file should it write? |
| `[resources]` | How many jobs, cores, memory, and queue slots should this stage request? |
| `[scheduler]` | Should the stage run locally, submit to Slurm, or submit to PBS? |
| `[run]` | How should each frame in `traj.xyz` be optimized or evaluated? |
| `[sample]` | How should a single input structure be sampled into many structures? |
| `[isostat]` | How should the ensemble be clustered, filtered, sorted, and reported? |
| `[thermo]` | How should frequency logs or imported tables be converted into thermochemistry labels? |
| Backend sections | Program-specific shortcuts and native template paths. |

Example resource block:

```toml
[resources]
jobs = 8
cores_per_job = 4
max_queue_jobs = 16
memory_per_job = "8G"
walltime = "02:00:00"

[resources.gaussian]
jobs = 2
cores_per_job = 8
memory_per_job = "24G"
walltime = "12:00:00"
```

`[resources]` is the default intent. Backend-specific resource sections
override it for the active program. Backend-native keys are still accepted as
advanced compatibility controls, but new docs should prefer readable resource
intent first.

See [Configuration](config.en.md) for the full configuration reference.

## 6. Backends

| Need | Use |
| --- | --- |
| Cheap geometry cleanup | xTB |
| Established conformer sampling | CREST through `sample` |
| Production DFT, frequencies, or single points | Gaussian and ORCA |
| Semiempirical legacy compatibility | MOPAC |
| Format cleanup and force-field preoptimization | Open Babel |
| User-owned Python calculators | ASE bridge or ASE-MD |
| MAPLE CLI single-point, optimization, or frequency checks | MAPLE |

SayukiClus adapters own file preparation, command construction, energy parsing,
and result collection. The external program still owns the scientific method.

See [Backend Guide](backends.en.md) for backend behavior and limits.

## 7. Generators

`generate gentor` creates torsion-based starting conformers. Use explicit
torsions when you know the rotors, or `--auto-torsions --rotor-mode chemical`
for first-pass automatic rotor perception.

`generate genmer` assembles rigid fragment copies into cluster or multimer
seeds. It supports deterministic random placement, fixed host fragments,
host/guest distance windows, pair constraints, quotas, and deduplication modes.

Generators do not run chemistry programs. They write candidate `traj.xyz`
files for later `run` or `workflow` stages.

## 8. Thermochemistry And Free Energy

`thermo` provides a first independent RRHO/qRRHO subset for ORCA and Gaussian
logs. It can:

- write `G=`, `H=`, `S=`, correction, scale, and standard-state labels into XYZ
  comments;
- combine a high-level single-point energy with lower-level frequency
  corrections;
- import external CSV/TSV thermochemistry tables;
- report Boltzmann ensemble summaries.

This is not full Shermo parity. Use it for the supported ORCA/Gaussian
write-back and final sorting path, and keep full Shermo comparisons separate
when you need Shermo-specific behavior.

## 9. Troubleshooting

Before running a large job:

```bash
sayukiclus check
sayukiclus plan <stage>
```

When a scheduler stage looks incomplete:

```bash
sayukiclus status <stage>
sayukiclus collect <stage>
```

When frames fail:

```bash
sayukiclus status <stage>
sayukiclus retry <stage>
```

For backend-specific failures, inspect the frame directory under `.sayukiclus/`
and read `run.log`. See [Troubleshooting](troubleshooting.en.md) for common
errors and fixes.

## 10. Appendices

- [Configuration](config.en.md): full TOML reference and compatibility notes.
- [CLI Reference](cli-reference.en.md): complete command and option surface.
- [Backend Guide](backends.en.md): adapter behavior and backend limits.
- [Server Validation](server-validation.en.md): no-Rust release and real-server
  validation procedures.
- [Packaging](packaging.md): release archive and installer details.
- [MLFF Roadmap](mlff-roadmap.md): ASE/MAPLE adapter direction.
- [Molclus Gap](molclus-gap.en.md): current parity and deferred features.
