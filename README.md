# SayukiClus

SayukiClus is an independent conformer and cluster workflow tool written in
Rust. It is inspired by the public Molclus workflow, but it does not depend on
Molclus, BaneTask, or BaneLib.

The current target is a directory-independent Molclus-style loop:

```text
traj.xyz -> frame jobs -> isomers.xyz -> cluster.xyz
```

## Usage

Install a release binary on a Linux server without Rust:

```bash
gh auth login
scripts/install-release.sh v0.3.0 --prefix ~/.local --force
```

The repository is private, so release downloads require GitHub authentication.
The installer downloads `sayukiclus-x86_64-unknown-linux-musl.tar.gz`, installs
the binary, and runs a no-Rust smoke test. Manual download and token-based
installation details are in `docs/packaging.md`.

Deduplicate and sort optimized structures:

```bash
cargo run -- isostat
cargo run -- isostat -i isomers.xyz -o cluster.xyz
cargo run -- isostat --mode cregen
cargo run -- isostat --geom-thresh 0.1 --energy-thresh 0.25 -T 298.15
cargo run -- isostat --energy-window 6.0 --rmsd-thresh 0.25 --rot-thresh 0.01 --boltzmann-thresh 0.01 --topology-check filter
cargo run -- isostat --mode cregen --topology-reference input.xyz
cargo run -- isostat --subrmsd-atoms 2-30 --rmsd-thresh 0.25
cargo run -- isostat --pca --pccap 2 --pcaex 1-5 --report isostat-report.txt
cargo run -- isostat --report isostat-report.txt
```

Defaults follow the common Molclus `isostat` convention:

- input: `isomers.xyz`
- output: `cluster.xyz`
- mode: `fast`
- geometry threshold: `0.1 Angstrom`
- energy threshold: `0.25 kcal/mol`
- temperature: `298.15 K`

`isostat` mode reads multi-frame XYZ files, extracts energies from comment lines
such as `E=-40.0`, `Energy = -40.0 a.u.`, or `0 1 E=-40.0`, removes duplicate
structures using a sorted distance-matrix fingerprint, sorts cluster
representatives by energy, and writes a new multi-frame XYZ. Optional
CREGEN-like guardrails include `--energy-window` to discard high-energy frames
before clustering, `--rmsd-thresh` to require best-fit RMSD agreement during
deduplication, `--rot-thresh` to require similar mass-weighted rotational
constants, `--boltzmann-thresh` to discard clusters below a Boltzmann weight
fraction after clustering, and `--topology-check filter` to discard structures
whose bond graph differs from the minimum-energy reference.
Use `--topology-reference input.xyz` to compare against an explicit reference
or origin structure instead; providing a reference enables topology filtering
unless a later `--topology-check off` overrides it.
Use `--subrmsd-atoms 2-30,45` for constrained or surface-bound systems where
only a selected, 1-based atom subset should drive geometry and RMSD
comparisons. Energy, topology, and rotational-constant filters still use their
normal all-structure data.
Use `--report isostat-report.txt` to write a CREGEN-like text report with
filter counts, thresholds, cluster representatives, member frame indices, and
Boltzmann weights.
Use `--pca` to add a lightweight cluster-analysis section to the summary and
report. This first implementation performs PCA on SayukiClus sorted
distance-fingerprint features for the final cluster representatives. Use
`--pccap 2` or `--pca-components 2` to cap reported components, and
`--pcaex 1-5` or `--pca-exclude-atoms 1-5` to exclude atoms from the PCA setup.
It is a practical CREGEN-like report aid, not a full replacement for CREST's
dihedral-angle PCA plus k-Means clustering.

`--mode fast` is the default distance-matrix sorter. `--mode cregen` currently
uses the same stable implementation while marking the run as the CREGEN-style
path for upcoming reference-topology and report features.

Run a generic per-frame backend and collect `isomers.xyz`:

```bash
cargo run -- run \
  -i traj.xyz \
  -o isomers.xyz \
  --command "cp input.xyz result.xyz && echo E=-1.0" \
  --result-xyz result.xyz \
  --energy-regex 'E=([-+0-9.]+)' \
  --jobs 4
```

Run an ORCA optimization preset:

```bash
cargo run -- run \
  -i traj.xyz \
  -o isomers.xyz \
  --backend orca \
  --orca-bin orca \
  --orca-keywords "B97-3c Opt XYZFILE" \
  --orca-pal 8 \
  --charge 0 \
  --multiplicity 1
```

The ORCA preset writes `orca.inp` in each frame directory, runs
`orca orca.inp`, reads `orca.xyz` by default, and extracts
`FINAL SINGLE POINT ENERGY` from `run.log`. SayukiClus automatically appends
`XYZFILE` to `--orca-keywords` if it is missing so ORCA writes an XYZ geometry
for collection.

Run a Gaussian job preset:

```bash
cargo run -- run \
  -i traj.xyz \
  -o isomers.xyz \
  --backend gaussian \
  --gaussian-bin g16 \
  --gaussian-route "MP2/6-31G(d) Opt" \
  --gaussian-mem 8GB \
  --gaussian-nprocshared 8 \
  --gaussian-chk frame.chk
```

The Gaussian preset writes `gaussian.gjf` in each frame directory and runs
`g16 < gaussian.gjf` by default. It keeps a per-frame checkpoint file by
default via `%Chk=gaussian.chk`; use `--gaussian-chk <name>` to choose the
checkpoint name or `--gaussian-no-chk` to omit `%Chk`.

For optimization jobs, SayukiClus parses the last `Standard orientation` or
`Input orientation` block in `run.log` and writes `gaussian.xyz`. For single
point jobs or logs without parseable coordinates, it falls back to the input
geometry and still records the extracted energy. Gaussian logs containing
`Error termination` are treated as failed jobs and are not collected into
`isomers.xyz`.

The default Gaussian energy regex takes the last matching SCF/DFT `SCF Done`,
MP2/MP3 `EUMP2`/`EUMP3`, MP4, MP5, CCSD `E(CORR)`, CCSD(T), or TDDFT
`Total Energy, E(TD-HF/TD-DFT)` value. Use `--energy-regex` for ONIOM,
state-averaged methods, thermochemistry/Gibbs values, unusual post-HF output,
or any workflow where the desired energy is not the final electronic energy.

Run a MOPAC job preset:

```bash
cargo run -- run \
  -i traj.xyz \
  -o isomers.xyz \
  --backend mopac \
  --mopac-bin mopac \
  --mopac-keywords "PM7 PRECISE" \
  --charge 0 \
  --multiplicity 1
```

The MOPAC preset writes `mopac.mop`, runs `mopac mopac.mop`, captures
`mopac.out`/`mopac.arc` into `run.log` when present, and writes `mopac.xyz`
from the final parseable MOPAC coordinate block. The default energy target is
`FINAL HEAT OF FORMATION` in kcal/mol, which SayukiClus converts to Hartree
before writing `E=...` into collected XYZ comments. Use `--energy-unit ev`,
`--energy-unit kj/mol`, or `--energy-unit hartree` if a custom
`--energy-regex` captures a different quantity.

Run an Open Babel conversion or molecular-mechanics preoptimization preset:

```bash
cargo run -- run \
  -i traj.xyz \
  -o preopt.xyz \
  --backend openbabel \
  --obabel-bin obabel \
  --obabel-gen3d \
  --obabel-minimize \
  --obabel-ff MMFF94 \
  --obabel-steps 1500
```

The Open Babel preset runs `obabel input.xyz -O obabel.xyz ...` inside each
frame directory and collects `obabel.xyz`. It is intended for coordinate
conversion, hydrogen handling, 3D coordinate generation, and force-field
preoptimization. It does not set a default electronic-energy regex; use it as a
preprocessing stage or provide explicit energies before running `isostat`.

Command templates can use `{input}`, `{output}`, `{index}`, `{frame}`,
`{workdir}`, `{charge}`, `{multiplicity}`, `{mult}`, and `{uhf}`. Charge and
multiplicity are read from XYZ comment lines such as `0 1`; override them with
`--charge`, `--multiplicity`, or `--uhf` when needed.

Run the frame-runner loop in one command:

```bash
cargo run -- workflow \
  -i traj.xyz \
  --command "cp input.xyz result.xyz && echo E=-1.0" \
  --result-xyz result.xyz \
  --energy-regex 'E=([-+0-9.]+)' \
  -o cluster.xyz
```

Or run a sampling source and then cluster the sampled ensemble:

```bash
cargo run -- workflow \
  --source sample \
  -i input.xyz \
  --sample-output sampled.xyz \
  --crest-bin crest \
  --crest-runtype v3 \
  -o cluster.xyz
```

Use a configuration file for longer runs:

```bash
cargo run -- workflow --config examples/sayuki.toml
cargo run -- workflow --config examples/sayuki.toml --dry-run
```

CLI options override values loaded from `--config`. A minimal `sayuki.toml`
looks like this:

```toml
[run]
input = "traj.xyz"
output = "isomers.xyz"
backend = "xtb"
jobs = 8
resume = true

[xtb]
gfn = "2"
opt_level = "tight"
solvent = "water"
solvent_model = "alpb"

# Switch [run].backend to "orca" to use this section.
[orca]
bin = "orca"
keywords = "B97-3c Opt XYZFILE"
pal = 8
# blocks = "%scf\n  maxiter 500\nend"

# Switch [run].backend to "gaussian" to use this section.
[gaussian]
bin = "g16"
route = "MP2/6-31G(d) Opt"
mem = "8GB"
nprocshared = 8
chk = "gaussian.chk"
# extra_sections = "1 2 F"
# no_chk = true

# Switch [run].backend to "mopac" to use this section.
[mopac]
bin = "mopac"
keywords = "PM7 PRECISE"
input = "mopac.mop"
title = "SayukiClus frame"

# Switch [run].backend to "openbabel" to use this section.
[openbabel]
bin = "obabel"
gen3d = true
minimize = true
ff = "MMFF94"
steps = 1500

[isostat]
mode = "fast"
geom_thresh = 0.1
energy_thresh = 0.25
temperature = 298.15
# report = "isostat-report.txt"
# energy_window = 6.0
# rmsd_thresh = 0.25
# subrmsd_atoms = "2-30"
# pca = true
# pca_components = 2
# pca_exclude_atoms = "1-5"
# rot_thresh = 0.01
# boltzmann_thresh = 0.01
# topology_check = "filter"
# topology_scale = 1.25
# topology_reference = "input.xyz"

[workflow]
source = "run"
output = "cluster.xyz"
# report = "workflow-report.txt"
# isomers_output = "isomers.xyz"
# sample_output = "sampled.xyz"

[sample]
input = "input.xyz"
output = "sampled.xyz"
engine = "crest"
threads = 8
collect = "conformers"
# conformers_output = "sampled.conformers.xyz"
# rotamers_output = "sampled.rotamers.xyz"

[crest]
bin = "crest"
runtype = "v3"
# input = "crest.toml"
# cinp = "constraints.inp"
# args = "--gfn2 --gbsa h2o"
```

The runner splits `traj.xyz` into per-frame work directories under
`.sayukiclus/`, runs the command in each directory, and collects `isomers.xyz`.
Use `--workdir` to choose a stable run directory and `--resume` to reuse frames
whose `status.json` says they completed successfully.

Run a CREST-like sampling stage as a separate workflow:

```bash
cargo run -- sample \
  -i input.xyz \
  -o sampled.xyz \
  --engine crest \
  --crest-bin crest \
  --crest-runtype v3 \
  --crest-input crest.toml \
  --crest-cinp constraints.inp \
  --threads 8 \
  --charge 0 \
  --uhf 0 \
  --collect both \
  --conformers-output sampled.conformers.xyz \
  --rotamers-output sampled.rotamers.xyz \
  --crest-args "--gfn2 --gbsa h2o"
```

The `sample` command runs one external sampling engine in
`.sayukiclus/sample-*`, copies the user input to `input.xyz` inside that work
directory, and collects CREST-style outputs into `sampled.xyz`. The default
collection target is `crest_conformers.xyz`; use `--collect rotamers` for
`crest_rotamers.xyz` or `--collect both` to concatenate both files. When
collecting both, SayukiClus also writes split outputs beside the main file,
for example `sampled.conformers.xyz` and `sampled.rotamers.xyz`. Use
`--conformers-output` or `--rotamers-output` to choose explicit paths.
`--dry-run` prints the planned command and split outputs without creating the
work directory, and `--resume` reuses existing collected CREST output in a
stable `--workdir`.

`--crest-input` copies a CREST 3 TOML input file into the sample work directory
as `crest-input.toml` and passes it with `--input crest-input.toml`.
`--crest-cinp` copies an xTB-style CREST constraint file as
`crest-constraints.inp` and passes it with `--cinp crest-constraints.inp`.
SayukiClus does not generate constraints automatically; user-supplied CREST
constraints are passed through and can affect all xTB calculations inside a
CREST workflow. Supported structured runtypes are `v3`, `v4`, `nci`,
`entropy`, `screen`, and `mdopt`; raw CREST options can still be appended with
`--crest-args`.

There is also an initial xTB preset:

```bash
cargo run -- workflow \
  -i traj.xyz \
  --backend xtb \
  --xtb-gfn 2 \
  --xtb-opt-level tight \
  --xtb-solvent water \
  --xtb-solvent-model alpb \
  --xtb-acc 0.5 \
  --jobs 8 \
  --isomers-output isomers.xyz \
  -o cluster.xyz
```

`workflow --source run` keeps the Molclus-style `traj.xyz -> isomers.xyz ->
cluster.xyz` path. `workflow --source sample` runs `sample` first and feeds the
intermediate `sampled.xyz` into `isostat`, so CREST-style sampling can be used
from arbitrary working directories without treating CREST as a per-frame
optimizer backend.

The xTB preset runs `xtb input.xyz --opt ...`, reads `xtbopt.xyz`, and extracts
`TOTAL ENERGY` from `run.log`. It automatically appends `--chrg {charge}` and
`--uhf {uhf}` to the command. Structured xTB controls include `--xtb-gfn`,
`--xtb-opt-level`, `--xtb-acc`, `--xtb-etemp`, `--xtb-cycles`,
`--xtb-parallel`, `--xtb-solvent`, `--xtb-solvent-model`,
`--xtb-solvent-reference`, `--xtb-input`, `--xtb-namespace`,
`--xtb-strict`, `--xtb-copy-input`, and `--xtb-no-restart`. `--xtb-args`
remains available for raw arguments.

The ORCA preset writes `orca.inp`, runs ORCA, reads `orca.xyz`, and extracts
`FINAL SINGLE POINT ENERGY` from `run.log`. The Gaussian preset writes
`gaussian.gjf`, keeps `%Chk` by default, parses final Gaussian coordinates when
available, falls back to input coordinates for single points, and extracts the
last common SCF/MP2-5/CC/TDDFT electronic energy unless `--energy-regex`
overrides it. The MOPAC preset writes `mopac.mop`, reads `mopac.out`/`.arc`,
builds `mopac.xyz` when needed, and converts default heat-of-formation values
from kcal/mol to Hartree. The Open Babel preset writes `obabel.xyz` after
conversion, hydrogen manipulation, `--gen3d`, or force-field minimization.
CREST is treated as a separate sampling/sorting stage rather than hidden inside
the per-frame optimizer runner.

Inspect a previous run:

```bash
cargo run -- inspect .sayukiclus/run-1234567890-12345
cargo run -- inspect --workdir .sayukiclus --failed
```

`inspect` reads `manifest.json` or per-frame `status.json` files and prints a
compact status table without rerunning calculations.

Check a server before running real jobs:

```bash
sayukiclus doctor --config sayuki.toml --crest
sayukiclus doctor --config sayuki.toml --strict
```

`doctor` checks the platform, current executable, working directory, config
file, planned frame commands, configured xTB/ORCA/Gaussian/MOPAC/Open Babel
backends, and optional CREST availability. `--strict` returns a non-zero exit
code when a required check fails.

## Scope

Implemented:

- multi-frame XYZ read/write
- `isostat`-style energy + distance-matrix deduplication
- optional `isostat` energy-window, RMSD, rotational-constant, Boltzmann
  weight, and topology filters
- explicit `isostat --mode fast|cregen` entry point
- explicit topology reference/origin structure for topology filtering
- subrmsd-style atom subset control for constrained geometry/RMSD comparison
- CREGEN-like isostat text reports
- PCA coordinates and explained variance in isostat summaries/reports
- energy sorting
- Boltzmann weights
- directory-independent batch runner
- parallel frame jobs with `--jobs`
- resume/reuse for completed frame directories
- charge/multiplicity/uhf command placeholders
- run inspection from `manifest.json` and `status.json`
- xTB optimization preset with structured advanced options
- ORCA optimization preset with generated `orca.inp`, `orca.xyz` collection,
  and `FINAL SINGLE POINT ENERGY` extraction
- Gaussian job preset with generated `gaussian.gjf`, checkpoint control,
  optimization-coordinate parsing, single-point fallback geometry, Error
  termination detection, and common SCF/MP2-5/CC/TDDFT energy extraction
- MOPAC job preset with generated `mopac.mop`, `mopac.out`/`.arc` collection,
  coordinate recovery, `CHARGE`/`MS`/`UHF` keyword injection, and kcal/mol
  heat-of-formation conversion to Hartree
- Open Babel conversion/preoptimization preset with `obabel.xyz` collection,
  `--gen3d`, hydrogen controls, and force-field minimization options
- `sayuki.toml` configuration files with CLI override
- `--dry-run` command planning without running external programs
- `doctor` environment/config/backend checks for servers
- one-shot `workflow` command
- standalone `sample` command for external CREST-style sampling and collection
- conformer/rotamer split outputs for `sample --collect both`
- `[sample]` / `[crest]` config for CREST TOML input, constraints, and runtype

Planned:

- CREGEN-style sorting improvements
- Shermo interoperability or replacement design for thermochemistry/free-energy
  post-processing; Shermo remains useful until SayukiClus can compute and
  validate ZPE, thermal corrections, entropy, enthalpy, Gibbs free energy,
  quasi-harmonic corrections, and frequency scaling
- `settings.ini` compatibility importer
- `gentor`/`genmer`-like structure generators as independent modules; these
  are deferred generator features, not part of the current runner/backend
  implementation

The previous Python prototype is kept under `reference/python/` for comparison.
Backend design notes are tracked in `docs/backend-research.md`.
