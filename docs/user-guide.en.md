# User Guide

## What SayukiClus Does

SayukiClus coordinates conformer and cluster workflows without requiring input
files to live inside the program directory. The core jobs are:

1. Split structures into local work directories.
2. Run an external optimizer, sampler, or bridge script.
3. Collect multi-frame XYZ files.
4. Deduplicate and sort structures with CREGEN-like filters.

The tool does not replace xTB, CREST, ORCA, Gaussian, MOPAC, Open Babel, ASE,
or Shermo. It provides a reproducible wrapper around them.

Put stable settings in a [configuration file](config.en.md), then use CLI flags
for small one-off overrides. For every flag and default value, see
[CLI Reference](cli-reference.en.md).

## Installation

For prerelease binaries on a private GitHub repository:

```bash
gh auth login
scripts/install-release.sh v0.3.0-alpha.1 --prefix ~/.local --force
```

For source builds:

```bash
cargo test
cargo run -- --help
cargo run -- isostat -i examples/isomers.xyz -o /tmp/cluster.xyz
```

If the shell cannot find `cargo`, use the full path:

```bash
/Users/hikarisakurai/.cargo/bin/cargo test
```

## Quick Start

For the lab-style Gaussian/ORCA production route, start with a production
project:

```bash
sayukiclus new dopamine-job
cd dopamine-job
cp /path/to/input.xyz input.xyz
$EDITOR templates/gaussian-pbe0-631gdp-dcm.gjf
$EDITOR templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp
sayukiclus check
sayukiclus plan crest
```

The directory contains `sayuki.project.toml`, staged TOML files, native
CREST/xTB/Gaussian/ORCA templates, and `run-fast.sh`. The production commands
keep the daily workflow short while still using the lower-level project index
and stage files underneath. After Gaussian optfreq and ORCA single-point stages
have been collected, use `sayukiclus final --dry-run` to review the cleanup
chain and `sayukiclus final` to run Gaussian thermochemistry write-back,
ORCA+Gaussian free-energy combination, and final `isostat` sorting in order.

Typical production loop:

```bash
sayukiclus go crest
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
sayukiclus submit orca-final-sp
sayukiclus collect orca-final-sp
sayukiclus final --dry-run
sayukiclus final
```

If a frame job fails, use `sayukiclus status <stage>` to inspect failed frames,
then `sayukiclus retry <stage>` to rerun only those failed frames. For
Slurm/PBS stages, collect again after the retry jobs finish.

For quick CREST/GFN2-xTB prescreening only:

```bash
sayukiclus new --quick quick-job
cd quick-job
cp /path/to/input.xyz input.xyz
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

The quick template stops at `outputs/cluster.crest-pop5.xyz` and does not create
Gaussian or ORCA stages.

For a single task file, treat `sayuki.toml` as the durable task state rather
than preserving a long CLI command:

```bash
sayukiclus init --template xtb
# edit sayuki.toml
sayukiclus plan sayuki.toml
sayukiclus go sayuki.toml
```

Use `sayukiclus init crest -o crest.toml` for a CREST sampling stage, or
`sayukiclus init ase -o ase.toml` for an ASE bridge stage. The
`examples/sayuki.toml` file remains a full reference template with all major
sections.

For named stages with staged output names, use recipes:

```bash
sayukiclus recipe list
sayukiclus recipe write xtb-preopt
sayukiclus recipe write crest-sample
sayukiclus recipe write gaussian-optfreq -o gaussian-optfreq.toml
sayukiclus recipe write orca-final-sp -o orca-final-sp.toml
sayukiclus recipe write standard-free-energy -o standard-free-energy.toml
sayukiclus plan xtb-preopt.toml
sayukiclus plan crest-sample.toml
sayukiclus plan gaussian-optfreq.toml
sayukiclus plan orca-final-sp.toml
sayukiclus plan standard-free-energy.toml
```

For Linux server work, write a small wrapper so the stage has one stable
project command:

```bash
sayukiclus script write --config xtb-preopt.toml --output run-xtb.sh
./run-xtb.sh --dry-run
```

The generated wrapper is a Linux/POSIX shell script. Windows script generation
is not part of the current production target.

Use the same project or task file on servers:

```bash
sayukiclus check
sayukiclus plan gaussian-optfreq
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
```

CLI flags are best used as an override layer, for example `--jobs 32`,
`--first 1 --dry-run`, `--workdir .sayukiclus/xtb-prod`, or `--resume`.
Configuration is loaded first and CLI values are applied afterward, so
`sayuki.toml` records the reproducible state and the command line records only
the temporary variation for one run.

### Common Config Templates

xTB prescreen:

```toml
[run]
input = "traj.xyz"
output = "isomers.xtb.xyz"
backend = "xtb"
jobs = 8
resume = true

[xtb]
gfn = "2"
opt_level = "tight"
solvent = "water"
solvent_model = "alpb"

[isostat]
mode = "cregen"
energy_window = 6.0
rmsd_thresh = 0.25
report = "xtb-isostat.txt"

[workflow]
source = "run"
output = "cluster.xtb.xyz"
```

Gaussian opt+freq followed by ORCA high-level single-points:

```toml
[run]
input = "cluster.xtb.xyz"
output = "isomers.gaussian-optfreq.xyz"
backend = "gaussian"
resume = true

[resources]
jobs = 2
cores_per_job = 8

[gaussian]
route = "B3LYP/6-31G(d) EmpiricalDispersion=GD3BJ Opt Freq"
mem = "8GB"
chk = "gaussian.chk"

[workflow]
source = "run"
output = "cluster.gaussian-optfreq.xyz"
```

Then write the Gaussian frequency correction and run ORCA single-points:

```toml
[thermo]
engine = "gaussian"
input = "outputs/isomers.gaussian-optfreq.xyz"
output = "outputs/isomers.gaussian-thermo.xyz"
workdir = ".sayukiclus/gaussian-optfreq"
model = "qrrho"

[run]
input = "outputs/isomers.gaussian-thermo.xyz"
output = "outputs/isomers.orca-sp.xyz"
backend = "orca"
resume = true

[resources]
jobs = 2
cores_per_job = 8

[orca]
keywords = "r2SCAN-3c TightSCF XYZFILE"

[workflow]
source = "run"
output = "cluster.orca-sp.xyz"
```

Combine the final free-energy labels:

```bash
sayukiclus thermo gaussian \
  -i outputs/isomers.gaussian-optfreq.xyz \
  -o outputs/isomers.gaussian-thermo.xyz \
  --workdir .sayukiclus/gaussian-optfreq \
  --thermo-model qrrho

sayukiclus thermo combine \
  -i outputs/isomers.orca-sp.xyz \
  --corrections outputs/isomers.gaussian-thermo.xyz \
  -o outputs/isomers.final-free-energy.xyz \
  --source-frame

sayukiclus isostat \
  -i outputs/isomers.final-free-energy.xyz \
  -o outputs/cluster.final-free-energy.xyz \
  --energy-key G \
  --report outputs/isostat.final-free-energy.txt
```

This writes the ranking value as `G = E_ORCA + Gcorr_Gaussian`. For post-HF,
TDDFT, ONIOM, or state-specific electronic energies, confirm the target value
in the backend log and override `energy_regex` when needed.

ORCA frequency thermochemistry is the fallback route when Gaussian is
unavailable or unsuitable for the frequency stage:

```toml
[thermo]
engine = "orca"
input = "outputs/isomers.orca-freq.xyz"
output = "outputs/isomers.free-energy.xyz"
workdir = ".sayukiclus/orca-freq"
temperature = 298.15
pressure = 1.0
# standard_state = "molar"
# concentration = 1.0
freq_scale = 1.0
# zpe_scale = 0.9806
# heat_scale = 1.0
# entropy_scale = 1.0
# cv_scale = 1.0
# model = "qrrho"
# qrrho_cutoff = 100.0
# qrrho_alpha = 4.0
# freq_floor = 100.0
# symmetry = 1

[isostat]
mode = "cregen"
energy_key = "G"
energy_window = 3.0
rmsd_thresh = 0.20
report = "outputs/isostat.free-energy.txt"

[workflow]
source = "thermo"
output = "outputs/cluster.free-energy.xyz"
isomers_output = "outputs/isomers.free-energy.xyz"
```

The staged command flow is:

```bash
sayukiclus recipe write orca-freq -o freq.toml
sayukiclus workflow --config freq.toml
sayukiclus recipe write final-free-energy -o free-energy.toml
sayukiclus workflow --config free-energy.toml --dry-run
sayukiclus workflow --config free-energy.toml
```

This computes an independent Shermo-like ORCA RRHO/qRRHO subset and writes
`G=`, correction, and frequency diagnostic labels for final sorting and review.
Pure Gaussian workflows can use the same thermo stage; set
`engine = "gaussian"` and point `input`/`workdir` at the Gaussian frequency
stage:

```toml
[thermo]
engine = "gaussian"
input = "outputs/isomers.gaussian-freq.xyz"
output = "outputs/isomers.gaussian-free-energy.xyz"
workdir = ".sayukiclus/gaussian-freq"
```

This is not full Shermo parity. Parser scope is intentionally limited to
ORCA/Gaussian for this project. The current qRRHO model implements
Grimme-style low-frequency entropy interpolation, and `standard_state =
"molar"` or a compact label such as `"0.1M"` applies a concentration correction
to final `G`. First Boltzmann ensemble reports are available through
`thermo ensemble`; full Shermo parity and broader external validation remain
future work.

CREST sampling:

```toml
[sample]
input = "input.xyz"
output = "sampled.xyz"
engine = "crest"
collect = "both"

[resources]
cores_per_job = 8

[crest]
bin = "crest"
runtype = "v3"
cinp = "constraints.inp"

[isostat]
mode = "cregen"
energy_window = 6.0
rmsd_thresh = 0.25

[workflow]
source = "sample"
output = "cluster.crest.xyz"
```

ASE bridge:

```toml
[run]
input = "traj.xyz"
output = "isomers.ase.xyz"
backend = "ase"
jobs = 4
resume = true

[ase]
python = "python3"
script = "ase_runner.py"
result = "ase.xyz"
energy_unit = "ev"

[workflow]
source = "run"
output = "cluster.ase.xyz"
```

ASE can also be the sampling bridge: set `[sample].engine` to `ase-md` and set
the sampling script in `[ase_sample]`. For MAPLE-native optimization or
single-point jobs, use `run --backend maple` and set `[maple]`; keep ASE-MD for
custom sampling strategies or calculator chains.

## Choosing A Workflow

| Situation | Start with | Why |
| --- | --- | --- |
| You already have an optimized ensemble. | `isostat` | It only clusters, filters, and reports. |
| You have one 3D structure and torsions to explore. | `generate gentor` | It writes a reproducible `traj.xyz` from explicit, simple auto-detected, or first-pass chemically filtered torsions before any backend run. |
| You have fragments for a small cluster or multimer seed. | `generate genmer` | It writes reproducible rigid-fragment assembly seeds before xTB/DFT cleanup. |
| You have many input frames that each need optimization or single points. | `run` | It creates one frame directory per structure and collects results. |
| You have one starting structure and want conformer sampling. | `sample` | It calls CREST or an ASE-MD sampler once and collects sampled structures. |
| You want a repeatable one-command pipeline. | `workflow` | It chains `run -> isostat` or `sample -> isostat`. |
| You are testing server readiness. | `doctor` plus `--dry-run` | It catches missing binaries and bad command plans early. |
| A previous run partly failed. | In a project, use `stage failed` and `stage retry --failed`; for debugging, use `inspect --failed`, `--frames`, `--append`, `--resume`. | It identifies failed frames, reruns only those frames, and merges recovered results. |

`generate` can also be the first project stage. In `sayuki.project.toml`, set
`command = "generate gentor"` and write `[gentor].output = "traj.xyz"` in that
stage file; the next `[run].input` or `[isostat].input` can point at the same
`traj.xyz`. `doctor --project --strict` treats the generator output as an
earlier-stage product.

## Scenario 1: Sort Existing Isomers

Use `isostat` when you already have `isomers.xyz`:

```bash
sayukiclus isostat -i isomers.xyz -o cluster.xyz
```

Use `workflow --source isostat` when you want the same post-processing step in
a reusable task file or generated wrapper:

```bash
sayukiclus workflow --source isostat -i isomers.xyz -o cluster.xyz --dry-run
```

Useful options:

```bash
sayukiclus isostat \
  --mode cregen \
  --energy-window 6.0 \
  --rmsd-thresh 0.25 \
  --rot-thresh 0.01 \
  --topology-check filter \
  --report isostat-report.txt

sayukiclus isostat \
  --dihedral-pca 1-2-3-4 \
  --kmeans 3 \
  --report isostat-torsions.txt
```

Default thresholds:

- geometry: `0.1 Angstrom`
- energy: `0.25 kcal/mol`
- temperature: `298.15 K`

Recommended choices:

- Use `--mode cregen --energy-window 6.0 --rmsd-thresh 0.25` for a CREGEN-like
  first cleanup.
- Add `--topology-check filter --topology-reference input.xyz` when
  optimizations may dissociate, rearrange, or switch bonding pattern.
- Use `--subrmsd-atoms` for constrained, surface-bound, or host-guest systems
  where only part of the structure should define conformer identity.
- Write `--report isostat-report.txt` whenever the result will be compared,
  shared, or revisited.
- Use `--dihedral-pca ... --kmeans N` for report-only torsional family labels;
  it does not change duplicate filtering.

## Scenario 2: Run Per-Frame Jobs

Use `run` for `traj.xyz -> isomers.xyz`:

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --command "cp input.xyz result.xyz && echo E=-1.0" \
  --result-xyz result.xyz \
  --energy-regex 'E=([-+0-9.]+)' \
  --jobs 4
```

SayukiClus creates `.sayukiclus/run-*/frame_000001/`, writes `input.xyz`, runs
the command there, and collects the requested result XYZ.

Placeholders for generic commands:

- `{input}`: normally `input.xyz`
- `{output}`: configured result XYZ
- `{index}` / `{frame}`: 1-based frame index
- `{workdir}`: frame directory
- `{charge}`, `{multiplicity}`, `{mult}`, `{uhf}`: spin metadata

Useful habits:

- Start with `--first 1 --dry-run` to inspect the planned command.
- In config files, prefer `[resources].jobs` for frame-level concurrency and
  `[resources].cores_per_job` for per-frame cores. Avoid multiplying them
  beyond your allocation.
- Use a stable `--workdir` together with `--resume` for expensive runs.
- Use `--energy-regex` and `--energy-unit` for unsupported programs or
  nonstandard energies.

## Scenario 3: xTB Optimization Before Clustering

xTB is the most convenient first backend for many conformer sets:

```bash
sayukiclus workflow \
  --source run \
  -i traj.xyz \
  --backend xtb \
  --xtb-gfn 2 \
  --xtb-opt-level tight \
  --jobs 8 \
  --energy-window 6.0 \
  --rmsd-thresh 0.25 \
  --report xtb-isostat.txt \
  -o cluster.xyz
```

Suggested use:

- `loose` or `normal` optimization for cheap prefilters.
- `tight` or `vtight` before final xTB-level clustering.
- Solvent options when relative conformer ordering depends on medium.

## Scenario 4: High-Level Quantum Chemistry

For ORCA, Gaussian, and MOPAC, SayukiClus prepares input files and parses common
energies. This is useful for optimizing selected frames or doing high-level
single points after a cheaper prefilter.

Gaussian MP2 optimization example:

```bash
sayukiclus run \
  -i selected.xyz \
  -o mp2-isomers.xyz \
  --backend gaussian \
  --gaussian-route "MP2/6-31G(d) Opt" \
  --gaussian-mem 8GB \
  --gaussian-nprocshared 8 \
  --jobs 2 \
  --resume
```

ORCA single-point example:

```bash
sayukiclus run \
  -i cluster.xyz \
  -o orca-sp.xyz \
  --backend orca \
  --orca-keywords "PBE0 def2-TZVP TightSCF XYZFILE" \
  --orca-pal 8
```

Suggested use:

- Use `--top N` in `isostat` to export a smaller set before expensive methods.
- Keep Gaussian chk files with `--gaussian-chk` when restarts, frequencies, or
  orbital analysis may be needed.
- Use `--gaussian-no-chk` only when scratch policy or storage pressure requires
  it.
- For TDDFT, ONIOM, thermochemistry, or state-specific quantities, set a custom
  `--energy-regex` so the collected energy is the one you mean.

## Scenario 5: Sample Then Cluster

Use CREST-style sampling:

```bash
sayukiclus workflow \
  --source sample \
  -i input.xyz \
  --sample-output sampled.xyz \
  --crest-bin crest \
  --crest-runtype v3 \
  -o cluster.xyz
```

Use an ASE/MD sampler script:

```bash
sayukiclus workflow \
  --source sample \
  -i input.xyz \
  --sample-output sampled.xyz \
  --engine ase-md \
  --ase-python python3 \
  --ase-script ase_sampler.py \
  --sample-stride 10 \
  --ase-temperature 300 \
  --ase-timestep 0.5 \
  --ase-model mace-small \
  --ase-seed 7 \
  --ase-device cpu \
  -o cluster.xyz
```

Suggested use:

- Use CREST when you want the established CREST sampling program and its
  `crest_conformers.xyz` / `crest_rotamers.xyz` outputs.
- Use `--collect both` when rotamers should be preserved separately.
- Use `--crest-input` for CREST TOML input and `--crest-cinp` for hand-written
  constraints; use `--crest-constrain-atoms`, `--crest-wall auto`, and
  `--crest-cma` for generated xTB-style constraint helpers.
- Use ASE-MD when you want a custom sampling strategy, a local MLFF, or an
  experimental calculator stack. `--sample-stride` thins dense MD trajectories,
  and ASE-MD metadata options are preserved in collected comments and
  `isostat --report` provenance.
- Use `run --backend maple` for MAPLE CLI single-point or optimization jobs;
  use ASE scripts when you need custom MLFF sampling or calculator glue.

## Scenario 6: Open Babel Preoptimization

Open Babel is useful before quantum optimization when inputs need hydrogens,
3D coordinates, or a cheap force-field cleanup:

```bash
sayukiclus run \
  -i rough.xyz \
  -o preopt.xyz \
  --backend openbabel \
  --obabel-gen3d \
  --obabel-add-hydrogens \
  --obabel-minimize \
  --obabel-ff MMFF94 \
  --obabel-steps 1500
```

Open Babel output normally should not be treated as final electronic ranking.
Use it as preparation for xTB or higher-level methods.

## Work Directories And Resume

All temporary files are written below the current directory unless `--workdir`
is given. Use stable work directories for repeatable runs:

```bash
sayukiclus run --workdir .sayukiclus/xtb-test --resume ...
```

`--resume` reuses completed frame directories when their result files are
present.

Recommended pattern for expensive tasks:

```bash
sayukiclus run --config sayuki.toml --workdir .sayukiclus/xtb-prod --dry-run
sayukiclus run --config sayuki.toml --workdir .sayukiclus/xtb-prod --resume
sayukiclus inspect .sayukiclus/xtb-prod --failed
```

Failed-frame recovery pattern:

```bash
sayukiclus inspect .sayukiclus/xtb-prod --failed
sayukiclus run --config sayuki.toml --workdir .sayukiclus/xtb-prod --frames 5,9-12 --append --resume
sayukiclus isostat -i isomers.xyz -o cluster.xyz
```

`--frames` uses the original 1-based frame numbers from `traj.xyz`; the
selected frame directories keep those numbers, for example `frame_000009`.
`--append` preserves existing output frames and appends newly recovered
successful frames.

## Server Scheduling: Slurm/PBS

`--jobs` is for the local worker pool on a workstation or one allocated node.
On servers, prefer `[scheduler]` to generate Slurm/PBS array jobs. Each array
task calls `sayukiclus run-worker` for one prepared frame directory.

```toml
[run]
input = "traj.xyz"
output = "isomers.xyz"
backend = "xtb"
workdir = ".sayukiclus/xtb-prod"

[resources]
jobs = 8
cores_per_job = 8
max_queue_jobs = 32
walltime = "02:00:00"
memory_per_job = "8G"

[scheduler]
kind = "slurm"
prelude = "module load xtb"
```

Recommended flow:

```bash
sayukiclus run --config xtb.toml --scheduler slurm --dry-run
sayukiclus run --config xtb.toml --scheduler slurm --scheduler-submit
sayukiclus run --config xtb.toml --scheduler slurm --scheduler-collect
```

Omit `--scheduler-submit` when you only want SayukiClus to prepare frame
directories and `submit.slurm` / `submit.pbs` for review or manual submission.

Parallelism guidance:

- `[resources].jobs` controls local frame concurrency.
- `[resources].cores_per_job` maps to xTB `-P`, Gaussian `%NProcShared` in
  generated inputs and `%NProc`/`%NProcShared` template checks, ORCA
  `%pal nprocs`, CREST/ASE-MD threads, and Slurm/PBS `cpus_per_task`.
- `[resources].max_queue_jobs` controls how many frames run at once in the
  queue; set it from licenses, available nodes, and filesystem pressure.
- Use `[resources.xtb]`, `[resources.gaussian]`, `[resources.orca]`,
  `[resources.crest]`, or `[resources.ase]` to override defaults for one
  program; for example Gaussian optfreq can use 8 cores and 24G while ORCA
  final SP uses 16 cores and 32G.
- Backend-native `[xtb].parallel`, `[gaussian].nprocshared`, and `[orca].pal`
  remain advanced overrides. If they conflict with
  `[resources].cores_per_job`, the config fails clearly.

## Inspect And Doctor

Inspect past frame jobs:

```bash
sayukiclus inspect .sayukiclus/run-1234567890-12345
sayukiclus inspect --workdir .sayukiclus --failed
sayukiclus stage failed gaussian-optfreq
sayukiclus stage retry gaussian-optfreq --failed
```

Check the environment and config before spending server time:

```bash
sayukiclus doctor --config sayuki.toml
sayukiclus doctor --project --strict
sayukiclus doctor --config sayuki.toml --crest --strict
sayukiclus doctor --config ase.toml --ase --strict
sayukiclus doctor --source sample --engine ase-md \
  --input input.xyz \
  --ase-python python3 \
  --ase-script ase_sampler.py \
  --strict
```

Use `doctor --project --strict` first for project-level production chains; it
checks stage configs, templates, inputs, links to earlier stage outputs, CREST
TOML `chrg/uhf` settings overridden by `[sample]`, cross-stage
`charge/multiplicity/uhf` consistency, and Gaussian/ORCA core-memory controls
inside templates. A Gaussian optfreq stage can feed thermochemistry directly
and sort by `G`; when an ORCA single-point stage is present, project checks
verify that ORCA SP reads geometry from an earlier Gaussian or ORCA optfreq
stage instead of accidentally reading xTB/CREST output. When Gaussian uses
`GenECP`, it checks that SDD/ECP groups contain only period-4-or-later elements. Use
`doctor --no-plan` when you only want to check whether binaries are visible on
the server and do not have input files ready yet.

## Alpha Limitations

- Real server validation has covered xTB, CREST, ORCA, Gaussian, and ASE CPU
  smoke paths; MAPLE and real PBS site validation remain pending.
- CREST sampling is invoked externally; SayukiClus does not reimplement
  iMTD-GC.
- The first ORCA/Gaussian RRHO/qRRHO thermochemistry write-back exists through
  `thermo`; full Shermo parity and broader external validation are still
  deferred, while concentration standard states and first Boltzmann ensemble
  reports are available.
- `generate gentor` now covers explicit torsion-list generation, simple
  non-ring rotatable-bond detection, first-pass chemical rotor filtering with
  direct metal-ligand/metal-bound donor/biaryl/aromatic-boundary guards that
  tolerate mildly stretched aromatic rings, fixed seeds, collision
  filtering, and optional light distance-fingerprint duplicate filtering. It
  can also include or exclude specific auto-detected central bonds, central
  bonds matching light element patterns such as `C-N` or `C-*`, or central
  bonds touching selected atoms. `generate genmer` now has a first rigid-fragment assembly MVP with
  optional light assembly deduplication, one- or multi-fragment fixed-host
  modes, explicit placement centers, and shell-radius placement plus first
  host/guest nearest-distance and centroid-distance windows, explicit
  host/guest centroid region centers, center-specific host/guest centroid
  region windows, first host/guest axis/plane region filters, plus
  fragment-pair nearest/centroid distance windows, including first host/guest and pair
  discrete multi-region windows and first host/guest selector controls. Its `fragment` dedup
  mode keeps fragment-type pair distances separated for multi-component
  assemblies, and its `centroid` dedup mode compares fragment-centroid topology
  when rigid-fragment orientation should be ignored. Its `symmetry` dedup mode
  compares per-copy atom-distance signatures to ignore simple atom-order and
  copy-exchange symmetry while still keeping rigid-fragment orientation
  distinct. `--host-guest-region-label` can mark explicit region centers as
  equivalent binding sites for site-local `symmetry` dedup.
  `--host-guest-region-requirement` can require per-candidate occupancy for a
  region or site key before a seed is accepted. `--acceptance-quota` can cap
  accepted frames by all/fragment/region keys for large seed batches.
  `--allow-partial` can keep a non-empty accepted subset when strict constraints
  exhaust the attempt budget.
  `--fragment-label` can make user-declared equivalent fragment types share a
  dedup identity in these modes.
  Current release scope treats `generate` as a reproducible initial-seed layer.
  Complex coordination / complete SMARTS- or RDKit-level aromatic and rotor
  edge cases, and stronger graph-isomorphism assembly deduplication are
  future/optional rather than release blockers.
  Genmer reports include first rejection diagnostics for tuning host/guest,
  pair, quota, collision, and dedup filters, plus adaptive attempt hints when a
  dominant rejection source is limiting output.
- MAPLE now has a first CLI backend for `sp`, `opt`, and `freq`; real MAPLE
  validation and GPU setup documentation remain pending. TS/IRC/NEB/scan is
  not supported or planned.
