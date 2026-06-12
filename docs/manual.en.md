# SayukiClus Manual

SayukiClus is a workflow coordinator for conformer and cluster calculations.
It does not try to become a quantum chemistry program, a force-field engine, or
a machine-learning potential runtime. Instead, it gives those programs a
repeatable operating system: file conventions, project stages, resource
planning, scheduler submission, result collection, provenance, and final
ensemble cleanup.

This manual follows the style of mature scientific software manuals: it starts
with a runnable quickstart, then explains the ideas that make the commands
meaningful, then describes the major calculation elements, workflows, and
reference surfaces. The goal is not only to show what to type, but to explain
why each layer exists and how to decide which layer to use.

## 1. Quickstart Guide

### 1.1. What SayukiClus Is For

SayukiClus is for workflows where a single molecule, cluster, host-guest
system, or generated ensemble becomes many candidate structures, those
structures are evaluated by external programs, and the final ensemble is
filtered and ranked.

The practical loop is:

```text
input.xyz -> candidates -> frame jobs -> isomers.xyz -> cluster.xyz
```

The production project loop is:

```text
project -> check -> plan -> run/submit -> collect -> retry if needed -> final
```

### 1.2. Installation

Release binaries are intended for Linux servers that do not have Rust:

```bash
gh auth login
scripts/install-release.sh latest --prefix ~/.local --force
sayukiclus --version
```

Developers can build from source:

```bash
cargo test
cargo run -- --help
```

### 1.3. First Production Project

Create a standard Gaussian/ORCA project:

```bash
sayukiclus new molecule-job
cd molecule-job
cp /path/to/input.xyz input.xyz
```

Edit the native program inputs before production:

```bash
$EDITOR templates/gaussian-pbe0-631gdp-dcm.gjf
$EDITOR templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp
```

Check and preview:

```bash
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

### 1.4. Fast Prescreening Project

Use the quick template when the scientific question only needs a first
CREST/xTB prescreen:

```bash
sayukiclus new --quick quick-job
cd quick-job
cp /path/to/input.xyz input.xyz
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

This route stops at a population-filtered xTB/CREST ensemble. It is a useful
front end for method testing or for reducing an ensemble before more expensive
calculations.

## 2. Design Philosophy

### 2.1. Separation Of Scientific Layers

SayukiClus separates workflow orchestration from scientific model definition.
This boundary is deliberate:

- SayukiClus owns project layout, stage order, resources, scheduler state,
  frame execution, collection, metadata, and ensemble filtering.
- External programs own the scientific model: methods, basis sets, SCF details,
  force fields, ML models, solvation models, and program-specific convergence
  behavior.
- Native input templates stay native. Gaussian routes belong in `.gjf`, ORCA
  blocks belong in `.inp`, CREST 3 inputs belong in CREST TOML, and xTB details
  belong in xcontrol or xTB arguments when they are too program-specific.

This is why SayukiClus TOML should read like task orchestration rather than a
complete replacement for each backend's manual.

### 2.2. Config-First, Production-Command First

The durable state is the project directory and its TOML files. The short
production commands operate that state:

| Command | Design role |
| --- | --- |
| `new` | Start from a known project shape instead of a long command. |
| `check` | Fail early before spending queue time. |
| `status` | Show what stages or failed frames exist. |
| `plan` | Convert configuration into a readable dry-run. |
| `go` | Run a local stage after the plan looks right. |
| `submit` | Hand a scheduler-backed stage to Slurm/PBS. |
| `collect` | Gather scheduler results when external jobs finish. |
| `retry` | Recover only failed frames. |
| `final` | Execute the standard free-energy cleanup chain. |

Lower-level commands such as `workflow`, `run`, `sample`, `isostat`, `thermo`,
`project`, `stage`, and `doctor` are still public. They are the building blocks
used by tests, wrappers, debugging sessions, and custom automation.

### 2.3. Thin Adapters Instead Of Hidden Chemistry

Backend adapters are intentionally thin. Each adapter answers the same
operational questions:

1. What input file should be written for this frame?
2. What command should run?
3. What output geometry should be collected?
4. What energy, if any, should be parsed?
5. What makes the frame successful or failed?
6. What metadata should be written into the XYZ comment?

This common lifecycle makes xTB, ORCA, Gaussian, MOPAC, Open Babel, ASE, and
MAPLE behave predictably inside one ensemble workflow without pretending that
the scientific methods are interchangeable.

## 3. Essential Workflow Elements

### 3.1. Projects, Stages, And Task Files

A production project has three layers:

| Layer | Example | Meaning |
| --- | --- | --- |
| Project index | `sayuki.project.toml` | Names stages and points to task files. |
| Stage task file | `01-gaussian-optfreq.toml` | Describes one operation: source, inputs, outputs, resources, scheduler behavior. |
| Native backend input | `templates/gaussian-pbe0-631gdp-dcm.gjf` | Describes the chemistry in the backend's own language. |

The project index is intentionally small:

```toml
[stage.gaussian-optfreq]
order = 1
command = "workflow"
config = "01-gaussian-optfreq.toml"
scheduler = "slurm"
summary = "Gaussian optfreq for selected conformers"
```

The stage file owns operational detail; the native template owns method detail.

### 3.2. File Model

SayukiClus uses stable file names so stages can be chained and inspected:

| File | Role |
| --- | --- |
| `input.xyz` | A single starting structure for sampling or project templates. |
| `traj.xyz` | Candidate structures for per-frame `run`. |
| `sampled.xyz` | Structures collected from `sample`. |
| `isomers.xyz` | Evaluated or optimized ensemble collected from `run`. |
| `cluster.xyz` | Filtered, sorted final ensemble from `isostat`. |
| `.sayukiclus/` | Work directories, logs, manifests, scheduler state, and frame status. |

XYZ comments carry metadata such as energies, source frame numbers,
thermochemistry keys, standard-state corrections, and sampling provenance. The
comment line is the lightweight data layer that lets later stages align frames
without needing a database.

### 3.3. Resources

The `[resources]` section expresses user intent:

```toml
[resources]
jobs = 8
cores_per_job = 4
max_queue_jobs = 16
memory_per_job = "8G"
walltime = "02:00:00"
```

For backends with different needs, override the default:

```toml
[resources.gaussian]
jobs = 2
cores_per_job = 8
memory_per_job = "24G"
walltime = "12:00:00"
```

SayukiClus maps this intent onto local concurrency, backend parallelism, and
Slurm/PBS task resources. If a backend-native key conflicts with
`[resources]`, SayukiClus reports an error instead of silently choosing one.

### 3.4. Scheduler Model

Scheduler scripts are not chemistry scripts. They prepare the queue job and
call `sayukiclus run-worker`; the backend adapter still creates input files,
runs the external program, and parses outputs.

This design keeps resume, retry, and collect semantics consistent:

```text
submit -> scheduler array -> run-worker per frame -> status files -> collect
```

The user-facing consequence is simple: after submitting a scheduler stage, run
`collect` when the queue jobs finish. If only some frames failed, run `retry`
and then `collect` again.

## 4. Calculation Elements

### 4.1. Candidate Generation

Candidate generation is about producing plausible starting structures before
expensive chemistry.

`generate gentor` is torsion-oriented. It rotates around user-provided or
auto-detected rotatable bonds, rejects collisions, and can deduplicate using
distance fingerprints. It is useful when conformer diversity is mostly
torsional.

Example:

```bash
sayukiclus generate gentor \
  -i input.xyz \
  -o traj.xyz \
  --auto-torsions \
  --rotor-mode chemical \
  --count 24 \
  --seed 1 \
  --dedup-thresh 0.05 \
  --report gentor-report.txt
```

`generate genmer` is fragment-oriented. It places rigid fragments into boxes or
regions, applies host/guest and pair-distance constraints, and uses
deduplication modes to avoid repeated assembly topologies.

Example:

```bash
sayukiclus generate genmer \
  --fragment host.xyz \
  --fragment guest.xyz \
  --copies 1,4 \
  --fixed-fragment 1 \
  --box-size 12 \
  --count 50 \
  --seed 1 \
  -o traj.xyz \
  --report genmer-report.txt
```

The generators are intentionally lighter than SMARTS/RDKit-level chemistry.
Their job is deterministic seed preparation, not complete chemical perception.

### 4.2. Sampling

Sampling starts from one structure and asks an external sampler to create an
ensemble. CREST is the standard sampler; ASE-MD is the bridge for user-owned
Python sampling scripts.

Sampling differs from `run`:

- `sample` has one input structure and one sample work directory.
- `run` has many input frames and one work directory per frame.

Use sampling when the ensemble is created by the external program. Use `run`
when the ensemble already exists and each frame should be optimized or
evaluated.

### 4.3. Per-Frame Runs

`run` turns `traj.xyz` into many independent frame jobs. For each frame,
SayukiClus writes `input.xyz`, runs the backend command, parses status and
energy, and collects a result geometry.

The core invariant is frame independence. This makes local parallelism,
Slurm/PBS arrays, resume, retry, and append behavior possible.

### 4.4. Ensemble Filtering With Isostat

`isostat` is the CREGEN-like ensemble cleanup stage. It reads a multi-frame XYZ
and selects representatives using energy and geometry criteria. It can also
apply energy windows, RMSD filters, rotational-constant checks, topology
filters, Boltzmann thresholds, atom-subset RMSD, PCA reporting, and report
files.

The most important choice is the energy key. Early stages often use `E`.
Free-energy stages should use `G`:

```bash
sayukiclus isostat \
  -i outputs/isomers.final-free-energy.xyz \
  -o outputs/cluster.final-free-energy.xyz \
  --energy-key G \
  --report outputs/isostat.final-free-energy.txt
```

### 4.5. Thermochemistry

`thermo` writes thermochemistry metadata back into XYZ comments. It supports a
first independent ORCA/Gaussian RRHO/qRRHO subset, high-level single-point plus
frequency-correction combination, external table import, and Boltzmann ensemble
summaries.

The standard free-energy design is:

```text
Gaussian opt/freq geometry and correction
ORCA high-level single-point energy
thermo combine -> G labels
isostat --energy-key G
```

This is not full Shermo parity. It is a practical write-back path for the
supported ORCA/Gaussian route.

## 5. Backend Concepts

### 5.1. xTB

xTB is the cheap optimization and prescreening workhorse. The adapter runs
`xtb input.xyz --opt`, collects `xtbopt.xyz`, and parses `TOTAL ENERGY`.

Use it before expensive methods, not as the final answer unless your method
choice says semiempirical ranking is sufficient.

### 5.2. CREST

CREST is exposed through `sample`, not as a `run` backend. It owns conformer or
rotamer generation; SayukiClus owns setup, collection, and downstream sorting.

The key design point is that CREST creates the ensemble. SayukiClus then
normalizes that ensemble into files later stages can read.

### 5.3. Gaussian And ORCA

Gaussian and ORCA are the standard production quantum chemistry backends. In
the standard route, Gaussian supplies opt/freq geometries and frequency
corrections, while ORCA supplies high-level single-point energies. The final
ranking is based on the combined free energy.

Keep scientific method detail in `.gjf` and `.inp` templates. Keep resources,
paths, collection behavior, and scheduler settings in SayukiClus TOML.

### 5.4. MOPAC And Open Babel

MOPAC is for semiempirical compatibility. Open Babel is for conversion,
hydrogen handling, 3D generation, and force-field preoptimization. They are
useful preparation or compatibility tools, but should not be confused with the
Gaussian/ORCA free-energy route.

### 5.5. ASE And MAPLE

ASE is a bridge: user Python code owns calculator setup, model loading, and
device choice. SayukiClus supplies environment variables and collects the
result.

MAPLE is a CLI adapter for single-point, optimization, and frequency tasks.
TS, IRC, scan, and NEB are not supported or planned SayukiClus MAPLE targets.

## 6. Production Workflows

### 6.1. Fast Prescreen

```bash
sayukiclus new --quick quick-job
cd quick-job
cp /path/to/input.xyz input.xyz
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

Expected output:

```text
outputs/cluster.crest-pop5.xyz
```

Interpretation: this is a reduced, cheaply evaluated ensemble. It is a good
screening result and a useful input for more expensive stages.

### 6.2. Standard Gaussian/ORCA Route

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

Expected outputs:

```text
outputs/cluster.crest-pop5.xyz
outputs/isomers.gaussian-optfreq.xyz
outputs/isomers.orca-sp-final.xyz
outputs/isomers.final-free-energy.xyz
outputs/cluster.final-free-energy.xyz
```

Interpretation: the final cluster is sorted by combined free energy labels,
not only by electronic energy.

### 6.3. Failure Recovery

The recovery loop follows the frame independence model:

```bash
sayukiclus status gaussian-optfreq
sayukiclus retry gaussian-optfreq
sayukiclus collect gaussian-optfreq
```

If the same frame fails repeatedly, inspect that frame's `run.log` and the
native input file generated in the frame directory.

## 7. Practical Recommendations

- Always run `check` and `plan` before a large job.
- Keep method details in native templates.
- Keep resource intent in `[resources]`.
- Use `status`, `retry`, and `collect` rather than manually editing frame
  directories.
- Treat `G` as the final free-energy sorting key only after thermochemistry
  labels have been written or imported.
- Use one-frame tests for new Gaussian/ORCA templates before submitting a full
  array.
- Keep generated project files under version control when the calculation is
  important.

## 8. Troubleshooting Map

| Symptom | First command |
| --- | --- |
| Unsure what will run | `sayukiclus plan <stage>` |
| Missing executable or bad path | `sayukiclus check` |
| Scheduler jobs finished but no output | `sayukiclus collect <stage>` |
| Some frames failed | `sayukiclus status <stage>` |
| Need to rerun failed frames | `sayukiclus retry <stage>` |
| Need backend details | read `.sayukiclus/.../frame_XXXXXX/run.log` |

## 9. Reference Pages

- [User Guide](user-guide.en.md)
- [Configuration](config.en.md)
- [Backend Guide](backends.en.md)
- [CLI Reference](cli-reference.en.md)
- [Troubleshooting](troubleshooting.en.md)
- [Server Validation](server-validation.en.md)
- [Packaging](packaging.md)
