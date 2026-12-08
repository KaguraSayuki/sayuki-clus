# SayukiClus Manual

> This page was written for SayukiClus 0.4. 1.0 retired the project files, stages, and commands such as `plan`, `submit`, `collect`, and `final` that it describes; for 1.0, read the [quick start](../../quickstart.en.md) and the [job reference](../../job-reference.en.md). What it says about `isostat`, `gen`, and `thermo` still holds.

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

Release binaries need no Rust. On a Linux server or a Mac:

```bash
curl -fsSL https://raw.githubusercontent.com/KaguraSayuki/sayuki-clus/main/scripts/install-release.sh | sh -s -- latest --prefix ~/.local --force
sayukiclus --version
```

The installer picks the build for the machine (Linux x86_64 or arm64, or macOS), checks it against the release's `SHA256SUMS`, installs it into `~/.local/bin` without administrator rights, and runs a short self-test. On Windows, download `sayukiclus-x86_64-pc-windows-msvc.zip` from the release page and unpack it; on Windows on Arm, such as a Snapdragon laptop, download `sayukiclus-aarch64-pc-windows-msvc.zip`. The Windows build is for working with files on your own PC, such as `isostat` and its HTML report, `generate`, and `thermo` on logs copied from the server; commands that run calculation programs are meant for the Linux cluster.

Developers can build from source:

```bash
cargo test
cargo run -- --help
```

### 1.3. Start With The Menu

If you would rather not learn the commands and configuration files, use the menu. Upload a `.gjf`, `.xyz`, or `.inp` file to a folder on the server, ideally with a job script that already works there, then type:

```bash
cd my-molecule
sayukiclus
```

The menu is numbered: type a number and press Enter, or press Enter alone to take the value in brackets. A new project needs four answers:

| Question | How it is answered |
| --- | --- |
| Route | The full route, or CREST/xTB prescreening only. |
| Charge and multiplicity | Confirmed from a `.gjf` or `.inp`; typed for an `.xyz`. |
| Solvent | Chosen from a list. |
| Cluster settings | Read from a script in the folder with `#SBATCH` or `#PBS` lines: queue, cores, memory, time, and `module load` lines. Anything it cannot find is asked. |

Cluster settings are saved in `~/.sayukiclus/defaults.toml`, so the next molecule skips them, and the file can be shared with your group. The project is created in a subfolder named after the molecule, and your original file is left alone.

Later, go back to the project folder and type `sayukiclus` again. The menu shows progress and the next step, and Enter takes it: submit, collect results, or rerun failed structures. You can exit while jobs are queued or running. If a structure keeps failing, you can continue with the ones that worked. When everything is done, download `outputs/report.html` and double-click it to see the results.

The menu is not a separate workflow. It calls the commands described below and writes the same TOML files, so you can switch to commands or hand edits at any time.

**Change settings** in the menu sets the Gaussian and ORCA methods and basis sets, the sampling temperature and length, and everything asked above. The full route's default basis sets only suit H to Ar, and the menu warns when a molecule has heavier elements.

A file of several structures appears in the menu too and starts at the Gaussian step, with no CREST sampling. **Generate structures** makes such a file by rotating the bonds of one molecule or assembling molecules into clusters.

### 1.4. First Production Project

Create a standard Gaussian/ORCA project:

```bash
sayukiclus new molecule-job
cd molecule-job
cp /path/to/molecule.gjf .
$EDITOR 00-crest-100c.toml   # set [sample].input = "molecule.gjf"
```

The first coordinate file may be an XYZ file, a standard Gaussian/GaussView
`.gjf` Cartesian input, or an ORCA `.inp` file with an inline
`* xyz charge multiplicity` block. Interactive `check` and `plan` can also
offer top-level coordinate candidates and write the selected `input` value into
the task file.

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

`check` does not run chemistry programs. It checks the file links between stages,
looks up each stage's program in PATH, and compares the charge and spin in a
`.gjf`/`.inp` input with the CREST template and `[run]` settings. A program that
`setup` or `[scheduler].prelude` loads at run time only warns when the login shell
cannot find it; with neither configured, a missing program fails the check.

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

### 1.5. Fast Prescreening Project

Use the quick template when the scientific question only needs a first
CREST/xTB prescreen:

```bash
sayukiclus new --quick quick-job
cd quick-job
cp /path/to/molecule.gjf .
$EDITOR 00-crest-xtb.toml   # set [sample].input = "molecule.gjf"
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
| `status` | Show stages and frame status. |
| `plan` | Convert configuration into a readable dry-run. |
| `go` | Run a local stage after the plan looks right. |
| `submit` | Hand a scheduler-backed stage to Slurm/PBS. |
| `collect` | Gather scheduler results when external jobs finish. |
| `stop` | Request cancellation for selected running or pending frames. |
| `failed` | Show the failed, cancelled, and lost frames for one stage. |
| `log` | Show the path and tail of one frame's backend log. |
| `retry` | Recover only failed frames. |
| `final` | Execute the standard free-energy cleanup chain. |
| `isostat` | Clean an existing multi-frame XYZ, inside a project or on its own. |

Lower-level commands such as `workflow`, `run`, `sample`, `thermo`, `project`,
`stage`, and `doctor` are still public. They are the building blocks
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
| `input.xyz` | Canonical single-structure work file inside sampling/frame directories; user task inputs may be `.xyz`, `.gjf`, or inline ORCA `.inp`. |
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

Scheduler scripts are not chemistry scripts. They prepare queue execution; the
backend adapter still creates input files, runs the external program, and
parses outputs.

A sampling stage such as CREST cannot be split into frame tasks. `sayukiclus submit crest` submits the whole stage as one job: the script sets resources and runs `sayukiclus go crest` on a compute node. The stage needs a `[scheduler]` section; without one, `submit` stops with an error instead of running on the current machine. The job writes the stage output itself, so `status` shows the stage as done once it finishes. `collect crest` is not needed; it only reads the job's ensemble back and reruns `isostat`, and never starts CREST again.

This design keeps resume, retry, and collect semantics consistent:

```text
array mode: submit -> scheduler array -> run-worker per frame -> status files -> collect
pool mode:  submit -> one scheduler allocation -> run-pool -> frame workers -> status files -> collect
```

Array mode is the default and matches the traditional one-frame-per-array-task
model. Pool mode submits one stage-level Slurm/PBS job and lets
`sayukiclus run-pool` decide which frame to start next inside that allocation.
This avoids paying scheduler queue latency for every Gaussian or ORCA frame
when a shared cluster is busy.

Core isolation is still the scheduler's job. Slurm/PBS should allocate the CPU
set through its normal cgroup or cpuset mechanism; SayukiClus limits how many
frame workers it starts inside that allocation and passes each frame's CPU
budget to the backend adapter.

The user-facing consequence is simple: after submitting a scheduler stage, run
`collect` when the queue job finishes. Use `status` to see running, pending,
cancelled, lost, and failed frames. If a frame is stuck, `stop STAGE --frame N`
writes a cancellation marker for that frame without cancelling the whole stage;
the worker checks those markers at a low shared-filesystem frequency, defaulting
to 30 seconds. If only some frames failed or were cancelled, run `retry` and
then `collect` again.

## 4. Calculation Elements

### 4.1. Candidate Generation

Candidate generation is the part of the workflow that creates plausible
starting structures before expensive chemistry. The generators are not energy
models and they do not optimize structures. Their purpose is to create
reproducible seeds that are chemically reasonable enough to hand to `run`,
`sample`, or `isostat`.

The design goal is controlled diversity. A good generator should give enough
different structures to explore the relevant space, but not flood the next
stage with obvious collisions or repeated copies. SayukiClus therefore keeps
generation deterministic through `--seed`, records generator metadata in XYZ
comments, and can write a report explaining accepted and rejected candidates.

Generation is deliberately separate from optimization. A generated structure is
a hypothesis about where useful minima or binding arrangements might be found.
It is allowed to be rough, but it should be reproducible, inspectable, and
cheap to discard. The expensive question, "is this structure chemically good?",
belongs to xTB, CREST, ORCA, Gaussian, MAPLE, ASE, or another backend. The
generator's question is narrower: "does this candidate cover a meaningful part
of the starting-structure space without violating the simplest geometric
rules?"

#### 4.1.1. `seed torsion`: torsion seeds

`seed torsion` is the production-friendly form of `generate gentor`. It is for
molecules whose conformer diversity is mostly
torsional. It starts from one supported coordinate frame and builds candidate
conformers by rotating around selected central bonds. The input can be XYZ, a
Gaussian/GaussView `.gjf`, or an ORCA `.inp` file with inline `* xyz charge
multiplicity` coordinates.

The central idea is a controlled torsion grid rather than a full conformer
search. User-facing torsions use 1-based atom labels because users read and
write XYZ files that way; internally the implementation converts them to
0-based indices once and keeps that invariant inside the generator. Explicit
torsions are the authoritative form when the chemistry is known. Automatic
torsions are a convenience layer over a lightweight bond graph, useful for
routine organic molecules and for quickly preparing seeds before a more
serious optimization stage.

The algorithm is:

1. Read exactly one input frame.
2. Resolve torsions from explicit 1-based `--torsion A-B-C-D` entries and/or
   `--auto-torsions`.
3. Infer a lightweight covalent graph from geometry.
4. For automatic torsions, skip ring bonds. In `rdkit-like` rotor mode, also
   require a non-hydrogen continuation on both sides of the central bond,
   approximating RDKit-style rotatable-bond endpoint filtering without Python.
   In `rdkit-strict` rotor mode, keep that endpoint rule and add native
   coordinate-graph approximations of RDKit strict exclusions for amide-like
   C(=O)-N/O/S bonds, trihalomethyl caps, and tert-butyl caps. In `chemical`
   rotor mode, also skip short central bonds, acyl-hetero C(=O)-N/O/S bonds,
   simple conjugated bridges, direct metal-ligand central bonds,
   metal-bound donor-adjacent central bonds, direct biaryl bridges, and
   first-pass aromatic boundary bonds.
5. Choose the rotating side from the bond graph. For explicit torsions, the
   central bond is `B-C` and the side containing `D` is rotated.
6. Draw deterministic angle bins from `--angle-step` and `--seed`.
7. Reject duplicate angle signatures, close-contact collisions, and optional
   distance-fingerprint duplicates.
8. Write `traj.xyz` plus metadata such as generator name, seed, torsions,
   angles, and rotor mode.

For production, keep the generator settings in a task file. This makes the
seed set reproducible and lets the same file become a project stage later:

```toml
[gentor]
input = "molecule.gjf"
output = "traj.xyz"
auto_torsions = true
rotor_mode = "chemical"
count = 24
seed = 1
angle_step = 60
collision_min_distance = 0.75
dedup_thresh = 0.05
report = "outputs/gentor-report.txt"
angle_table = "outputs/gentor-angles.tsv"
rotor_audit = "outputs/gentor-rotors.tsv"
```

```bash
sayukiclus seed torsion --config gentor.toml
```

When you want native RDKit-style endpoint filtering without adding a Python
dependency to the workflow, use `rotor_mode = "rdkit-like"`. Use
`rotor_mode = "rdkit-strict"` for the closer native approximation of RDKit
strict rotatable-bond exclusions. RDKit is BSD-3-Clause open source, but this
path stays a Rust coordinate-graph implementation rather than bundling RDKit,
SMARTS matching, implicit hydrogens, formal charges, or aromaticity.

If you want RDKit or SMARTS-level rotor perception, keep it as an external
preparation step and feed SayukiClus an explicit torsion file:

```bash
python examples/rdkit_gentor_torsions.py molecule.sdf \
  --coordinate-input molecule.gjf \
  -o rdkit-torsions.txt
sayukiclus seed torsion -i molecule.gjf --torsion-file rdkit-torsions.txt
```

On servers, check the RDKit Python environment before spending time on a large
batch:

```bash
sayukiclus doctor --no-plan --rdkit --rdkit-python /path/to/python --probe-executables
```

The torsion file contains one-based `A-B-C-D` labels, the same atom numbering
used by `--torsion`. This preserves the release binary's no-RDKit dependency
while letting RDKit own SMARTS matching in environments where it is installed.
When `--coordinate-input` is provided, the helper reads the SayukiClus
coordinate file's element order from `.xyz`, Gaussian `.gjf`/`.com`, or inline
ORCA `.inp` input and stops if it does not match the RDKit molecule.

The report is part of the scientific record. It tells you which torsions were
used, how many attempts were made, how many candidates were rejected by
collisions or duplicate fingerprints, and which angle set produced each frame.
The optional angle table (`angle_table` in TOML or `--angle-table` on the CLI)
writes the accepted angle choices as TSV. It is useful for plotting, comparing
seed ensembles, or carrying the exact angle grid into another tool; it is not
a new rotor perception mode and does not change acceptance/rejection rules.
For automatic torsions, the report first prints an `auto_rotor_summary` section
with inspected, accepted, rejected, and reason-count totals. It then prints the
full `auto_rotor_decisions` section, where every candidate central bond
considered by the heuristic records whether it was accepted and why it was
rejected when it was not. This is the first place to look when `--rotor-mode
chemical` seems too strict or an include/exclude rule removed an unexpected
bond.
The optional rotor audit (`rotor_audit` in TOML or `--rotor-audit` on the CLI)
writes the same automatic decision stream as TSV with central bond, element
pair, accepted flag, reason label, and selected torsion. Use it when the report
would be too large to inspect manually or when you want to compare rotor modes
in a spreadsheet; it is observational and does not change which rotors or frames
are accepted.
If automatic detection rejects every candidate and `--report` is set, the
command still writes a zero-frame diagnostic report before failing. The error
message summarizes rejection labels such as `chemical-acyl-hetero-bond=1`, so
you can decide whether to add explicit torsions, switch to simple rotor mode,
or relax the include/exclude filters.
Read it before launching a large backend run. A high `rejected_duplicate` count
usually means the requested `--count` is too large for the angle grid. A high
`rejected_collision` count means the selected torsions produce many close
contacts, so the chemistry may need explicit torsions, fewer simultaneous
rotors, a looser collision prefilter, or a different starting geometry. A high
`rejected_geometry_duplicate` count means the distance-fingerprint threshold is
collapsing many candidates before optimization, which is useful for pruning but
may be too aggressive for flexible systems.

The distance fingerprint is a pre-optimization duplicate filter, not a proof of
chemical equivalence. It is intentionally cheap: it removes obviously repeated
geometries while preserving atom order and leaving final ranking to later
stages. If two torsion states are chemically important but geometrically close,
lower `--dedup-thresh` or turn it off.

Limits: `gentor` is intentionally lighter than SMARTS/RDKit-level chemistry. It
does not prove that every chemical rotor is correct, and it does not know
whether an angle is energetically favorable. Use explicit torsions when the
chemistry matters more than heuristic automatic detection.

#### 4.1.2. `seed assemble`: rigid-fragment assembly

`seed assemble` is the production-friendly form of `generate genmer`. It is for
cluster, multimer, and host-guest starting structures.
It treats each fragment as a rigid body, then places copies with deterministic
random rotations and translations. The point is to create physically plausible
assembly seeds, not to solve docking or optimize binding.

The conceptual model is "rigid fragments plus geometric language." Fragments
keep their internal coordinates; SayukiClus only chooses how copies are placed
relative to one another. The constraint system is layered from broad to narrow:
first remove global collisions, then enforce host/guest or pair-distance
windows, then apply quotas, then deduplicate accepted assemblies. This order
makes failed attempts explainable and keeps expensive downstream stages from
receiving structures that violate user-declared geometry before any energy
model has seen them.

Named placement presets are the friendly entry point into that geometric
language. `--placement-preset cluster` places fragments in a spherical cluster
around the active center. `--placement-preset host-guest` treats the first
single-copy fragment as a fixed host when no fixed host is named, places other
fragments in a host-centered shell, and adds loose host-contact limits.
`--placement-preset surface` uses the same default host behavior, adds a
one-sided plane with normal `0,0,1`, and keeps guests on the positive side.
These presets only fill unset options; explicit radius, center, host, distance,
axis, or plane settings remain the final authority.

The algorithm is:

1. Read one or more single-frame fragment files in XYZ, Gaussian/GaussView, or
   inline ORCA input format.
2. Expand each fragment type by its requested `--copies`.
3. Keep selected fragment types fixed with `--fixed-fragment` or
   `--fixed-fragments` when they represent hosts, surfaces, or scaffolds.
4. Choose a placement center from the origin, explicit `--placement-center`, or
   the combined centroid of fixed hosts.
5. Place non-fixed fragments inside a box or shell using deterministic random
   rigid-body rotations and translations.
6. Reject global inter-fragment collisions using `--min-distance`.
7. Apply optional host/guest rules: nearest atom distance windows, centroid
   shells, explicit region centers, axis filters, and plane-side filters.
8. Apply optional fragment-pair distance or centroid windows.
9. Apply optional occupancy requirements and acceptance quotas.
10. Deduplicate accepted assemblies using one of the available fingerprint
    modes.
11. Write `traj.xyz`, provenance labels, diagnostics, adaptive hints, and an
    optional report.

For production, prefer a small config file over a very long command. The
host/guest preset keeps the first single-copy fragment fixed by default and
fills in a reasonable host-centered shell. The explicit settings remain visible
and can be tightened after reading the report:

```toml
[genmer]
fragments = ["host.xyz", "guest.gjf"]
copies = [1, 4]
placement_preset = "host-guest"
box_size = 12.0
count = 50
seed = 1
output = "traj.xyz"
report = "outputs/genmer-report.txt"
dedup_audit = "outputs/genmer-duplicates.tsv"
assembly_table = "outputs/genmer-assemblies.tsv"
rejection_audit = "outputs/genmer-rejections.tsv"
```

```bash
sayukiclus seed assemble --config genmer-host-guest.toml
```

When the host has several known equivalent pockets, describe those pockets as
regions instead of hiding them in a single distance cutoff. Fragment and region
labels tell `symmetry` and `shape` deduplication that two guest types or two
pockets should be treated as exchangeable for seed cleanup:

```toml
[genmer]
fragments = ["host.xyz", "guest-a.xyz", "guest-b.xyz"]
copies = [1, 2, 2]
placement_preset = "host-guest"
fixed_fragment = 1
host_guest_regions = [
  "2.0,0.0,1.0:1.5-3.0",
  "-2.0,0.0,1.0:1.5-3.0",
]
host_guest_region_labels = ["1:pocket", "2:pocket"]
host_guest_region_requirements = ["site:pocket=1"]
fragment_labels = ["2:guest", "3:guest"]
dedup_mode = "symmetry"
count = 40
allow_partial = true
output = "traj.xyz"
report = "outputs/genmer-pocket-report.txt"
```

The deduplication mode changes what "same assembly" means:

| Mode | Meaning |
| --- | --- |
| `distance` | Sort all atom-atom distances globally; useful as a simple geometry prefilter. |
| `fragment` | Group distances by fragment-type pairs so different components do not collapse into one anonymous distance list. |
| `centroid` | Compare fragment-centroid topology; useful when rigid-fragment orientation should not create a distinct seed. |
| `symmetry` | Use fragment-copy atom-distance signatures grouped by type or label; useful when copy exchange or declared equivalent sites should be ignored. |
| `shape` | Group atom-distance signatures by fragment or site label and element pairs; useful when atom order and copy exchange should be ignored but heteroatom placement should still matter. |

`shape` is the strongest native deduplication mode currently built into the
Rust executable. It is still a grouped-distance approximation, not a chemical
graph matcher: element-pair labels influence the fingerprint, but aromaticity,
formal charge, bond orders, implicit hydrogens, and full SMARTS symmetry are
outside the native core.

If duplicate filtering still misses near-identical assemblies because tiny
coordinate differences survive the selected fingerprint, set
`dedup_quantize = 0.01` or use `--dedup-quantize 0.01`. Quantization rounds the
final fingerprint distances after the selected mode has already done its
grouping, so it does not change what `fragment`, `centroid`, `symmetry`, or
`shape` mean. Keep it off for maximum numerical detail, and use a small
Angstrom step only when you intentionally want a coarser duplicate prefilter.

Host/guest region controls are coarse geometric constraints. They are useful
when the user knows that a guest should be near a pocket, outside a host core,
inside a shell, along an axis, or on one side of an approximate plane. They are
not a replacement for energetic docking or final optimization.

Start with loose constraints and a report. If collision rejection dominates,
increase the box or shell size, lower the copy count, or relax
`--min-distance`. If host/guest rejection dominates, widen the atom-distance or
centroid windows and confirm that fixed hosts and selected guests are what you
intended. If pair-window rejection dominates, the requested fragment-pair
geometry may be incompatible with the global placement region. If duplicate
rejection dominates, the dedup mode or threshold is probably stricter than the
number of physically distinct assemblies available.

When strict constraints reject too many attempts, the report begins with
`generation_summary`: requested frames, accepted frames, attempts, total
rejections, acceptance rate, per-category rejection counts, and the dominant
rejection category. This first read tells you whether collision, host/guest
distance, pair windows, quota, or duplicate filtering is limiting the run. This
is why `--allow-partial` exists: for difficult region constraints, a non-empty
partial output can be more useful than losing all accepted seeds.
When duplicate filtering rejects candidates, the report adds
`dedup_duplicate_audit`, a `duplicate_match_summary` grouped by matched accepted
frame, and a bounded `duplicate_matches` table. The summary shows whether one
accepted seed is absorbing most duplicate attempts; each detailed row shows the
rejected attempt, the nearest accepted frame, the fingerprint RMS delta, the
active threshold, the dedup mode, and the fingerprint length. If the RMS delta
is barely below the threshold, loosen `dedup_thresh`; if every duplicate looks
chemically distinct but shares the current fingerprint, switch to a more
specific mode such as `fragment`, `symmetry`, or `shape`.
When duplicate RMS deltas are just above the threshold because of tiny placement
noise, keep the mode and threshold but add `dedup_quantize` to round the final
fingerprint distances before comparison. The report and generated XYZ comments
record the selected quantization step for provenance.
If strict constraints reject every attempt and `--report` is set, `genmer`
still writes a diagnostic report before failing. Use that report to see the
same counters and adaptive hints you would get after a successful or partial
run, without having to dig through temporary work directories.
For large strict jobs, add `dedup_audit = "outputs/genmer-duplicates.tsv"` in
TOML or `--dedup-audit outputs/genmer-duplicates.tsv` on the CLI. The normal
report stays bounded to early examples, while the TSV records every duplicate
match with columns for attempt, accepted frame, RMS delta, threshold, mode, and
fingerprint length. Use the TSV when you need to plot rejection behavior,
compare several thresholds, or confirm that one accepted seed is absorbing many
near-identical attempts.
Add `assembly_table = "outputs/genmer-assemblies.tsv"` or
`--assembly-table outputs/genmer-assemblies.tsv` when downstream scripts need a
compact accepted-frame ledger. The table has `frame`, `attempt`, and
`atom_count` columns, uses the same 1-based frame numbering as `traj.xyz`, and
is also written for non-empty partial outputs or diagnostic failures with zero
accepted frames. The same accepted-attempt number is also written into each
generated XYZ comment as `genmer_attempt=<N>`, so a single frame copied out of
`traj.xyz` still carries the attempt provenance that produced it.
Add `rejection_audit = "outputs/genmer-rejections.tsv"` or
`--rejection-audit outputs/genmer-rejections.tsv` when you need the complete
attempt-level rejection trail. The TSV has `attempt`, `category`, `reason`, and
`detail` columns. Categories follow the report counters, while reasons name the
first filter that rejected the candidate, such as `host_guest_max_distance`,
`pair_distance_window`, `acceptance_quota`, or `distance_fingerprint`.

Limits: `genmer` does not perform full graph-isomorphism deduplication,
complete fragment symmetry perception, or energy ranking. The native `shape`
mode covers many practical atom-order/copy-exchange cases, while full
SMARTS/RDKit-style graph semantics and richer region languages remain optional
future work.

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

`isostat` is the CREGEN-like ensemble cleanup stage. It does not optimize
structures and it does not compute energies. It reads a multi-frame XYZ whose
frames already carry energy or thermochemistry labels, then chooses a smaller
set of representative structures.

The design goal is traceable reduction. A large ensemble should become a
ranked, filtered ensemble without losing the explanation of why frames were
kept, merged, or removed. That is why serious runs should write a report.

The key design choice is that `isostat` combines an energy test with a geometry
test. Energy alone would merge different conformers that happen to have similar
energies. Geometry alone would keep many high-energy or redundant structures.
SayukiClus therefore sorts by energy, uses the lowest-energy member as the
representative of each cluster, and merges another frame only when both the
energy gap and the structural fingerprint are close enough. Optional RMSD,
rotational-constant, topology, and Boltzmann filters add stricter layers when
the workflow needs them.

The default structural fingerprint lists interatomic distances grouped by
element pair and sorted within each group. It is fast, independent of
translation, rotation, and atom numbering, and it separates structures that
place elements differently, such as Au2Ag2 homotops. It cannot see mirror images
and it is not full graph isomorphism, so use topology filtering when
optimizations might dissociate or rearrange bonds.

RMSD is permutation invariant: besides best-fit superposition, it searches for
the best matching between chemically equivalent atoms. Equivalent atoms come
from colour refinement on the bonding graph, each class is assigned with the
Hungarian algorithm, and identical fragments may exchange as a whole. A methyl
rotation by 120 degrees, a chain reversed end to end, or identical molecules
swapping places in a cluster therefore no longer count as different structures.
Only proper rotations are used, so mirror images keep a non-zero RMSD in `fast`
mode.

The two modes use different duplicate rules:

| Mode | Frames are duplicates when | Default thresholds |
| --- | --- | --- |
| `fast` | The energy gap and fingerprint gap are both below their thresholds, and every enabled RMSD and rotational test also passes. | Energy 0.25 kcal/mol, geometry 0.1 Angstrom, RMSD and rotational constants off. |
| `cregen` | The energy gap is below its threshold and RMSD, including the mirror image, is below `rthr`; or RMSD is below 2 `rthr` and rotational constants differ by less than 0.5 `bthr`. | Electronic energies 0.05 and free energies 0.25 kcal/mol, RMSD 0.125 Angstrom, rotational constants 0.01. |

The `cregen` rules and defaults come from CREGEN in CREST, without its
rotational-anisotropy correction, and `--geom-thresh` has no effect there. Free
energies keep the 0.25 default because low-frequency modes add noise to `G`, so
one structure optimized twice can differ by more than 0.05 kcal/mol.

The default clustering logic is:

1. Read all frames and resolve the energy key. Default keys resolve per frame
   and prefer thermochemistry labels such as `G`. A file that mixes free and
   electronic energies is an error; pick one with `--energy-key`. After
   requesting `G`, a frame that only has `Energy =` or a bare number is also an
   error rather than being treated as a free energy.
2. Sort frames by energy.
3. Optionally remove frames whose inferred bond topology differs from a
   reference graph. Without a reference structure, the reference is the bond
   graph shared by the most frames, with ties going to the lower energy.
4. Optionally remove frames outside `--energy-window`. The window starts at the
   lowest frame that passed the topology filter, so a low-energy rearranged
   structure cannot push real conformers out of it. If every frame is removed
   the command fails instead of writing an empty file.
5. Build a distance fingerprint for each remaining frame. With `--subrmsd-atoms`,
   fingerprints, RMSD, and rotational constants all use the selected atoms only.
6. Compare each frame with existing representatives using the rules of the
   selected mode.
7. Compute mirror degeneracies and Boltzmann weights at the selected temperature.
8. Optionally filter with `--boltzmann-thresh` or `--cumulative-population`, or
   keep only `--top N`. Weights are computed once and never renormalized, so a
   cluster reports the same weight whichever option kept it.
   `retained_population` gives the total population of the kept clusters.
9. Optionally compute report-only PCA or dihedral PCA/k-means labels.

The representative of a cluster is the first accepted frame for that cluster
after energy sorting, so it is the lowest-energy member encountered for that
cluster. Members remain listed in the report.

Boltzmann weights include a mirror degeneracy `g`, so a weight is proportional
to `g * exp(-E/RT)`. A chiral conformer, which cannot be superimposed on its own
mirror image, stands for two wells of equal energy, while a conformer with a
mirror plane or inversion center is one well. Butane is the textbook case: one
anti well and two gauche wells. If the mirror partner is already a cluster of its
own, both take `g = 1`, so the result does not depend on sampling both forms.
Every conformer of a chiral molecule has `g = 2`, and that common factor cancels.
Degeneracy is skipped with `--subrmsd-atoms` and can be disabled with
`--mirror-degeneracy off`. Rotational symmetry numbers are not handled here; the
thermochemistry stage reads them from each frequency log.

Weights must use the temperature of the energies. When free-energy frames carry
a `T` label, that value is adopted if `-T` is not given. An explicit `-T` that
disagrees, or frames with different `T` values, is an error.

There are two population filters. `--boltzmann-thresh` is a lower limit on one
conformer's weight, and it depends on how many conformers exist: a flexible
molecule spreads its population so widely that all weights can fall below the
limit, which is an error. `--cumulative-population` keeps conformers in energy
order until they account for the target share, and suits prescreening better.
Leave a margin when filtering on low-level energies: conformer energies from
methods such as GFN2 can be wrong by around 2 kcal/mol, while a 5% weight at 373 K
allows at most 2.2 kcal/mol, so the true minimum is easily lost.

Thresholds have different meanings and should not be tuned as if they were one
number. `--energy-thresh` is a kcal/mol tolerance against the current cluster
representative. `--geom-thresh` is the maximum difference between distance
fingerprints, in Angstrom. `--rmsd-thresh` is a coordinate test that allows for
atom exchange. `--rot-thresh` compares rotational constants. A common debugging
pattern in `fast` mode is: if too many structures merge, lower the geometry
threshold or add RMSD; if too few merge, loosen geometry first, then inspect
whether the energy threshold is splitting frames that are structurally the
same.

Each representative in `cluster.xyz`, the report, `--json`, and `--html` carries
its distance to the nearest other cluster within the energy threshold: `DGmin`
by fingerprint, `RMSDmin` when an RMSD threshold applies, and `DRmin` when a
rotational threshold does. These are the clusters the duplicate test compared it
with, so the numbers are the margins by which the two stayed apart. A cluster
with no other cluster within the energy threshold has none of them, because no
geometry threshold could have merged it. `RMSDmin` is given only below twice the
RMSD threshold; above that, the two structures are clearly different, and
finding the exact value would need a rotation search for nearly every pair. The
threshold sweep is the better tool for choosing a threshold.

Run time grows with the number of frames times the frames within one energy
threshold. Ten thousand conformers of a 98-atom alkane, spread over 6 kcal/mol,
take about 8 seconds in either mode on one core, and about 14 seconds in `fast`
mode with RMSD and rotational thresholds. Clusters of many identical fragments,
such as (H2O)33, are the slow case, because each class of equivalent atoms is
assigned as a whole: one comparison is capped at about 20 ms, after which the
best fit found so far is used. The cap can only miss a duplicate, never merge
two different structures.

Energies are read as Hartree by default. A unit stated in the comment takes
precedence, as in `E = -734.2 kcal/mol` or `E=-31.8 eV`. Files that state none take
`--energy-unit` (`[isostat].energy_unit`). Extended XYZ, whose comment contains
`Properties=`, must set it: ASE writes eV without saying so, and reading that as
Hartree inflates energy gaps about 27 times, so an energy window deletes the
structures.

Recognised comments include `KEY=value`, `Energy = value a.u.`, xTB's
`energy: value`, CREST's bare number, CREST's rotamer line `value weight !origin`,
and ORCA's `Coordinates from ORCA-job NAME E value`. Name other labels with
`--energy-key`.

The most important choice is the energy key. Early stages often use `E`.
Free-energy stages should use `G`:

```bash
sayukiclus isostat \
  -i outputs/isomers.final-free-energy.xyz \
  -o outputs/cluster.final-free-energy.xyz \
  --energy-key G \
  --report outputs/isostat.final-free-energy.txt
```

Common patterns:

```bash
# CREGEN-like cleanup after a cheap stage.
sayukiclus isostat \
  -i isomers.xtb.xyz \
  -o cluster.xtb.xyz \
  --mode cregen \
  --energy-key E \
  --energy-window 6.0 \
  --rmsd-thresh 0.25 \
  --report isostat.xtb.txt

# Final free-energy sorting after thermo labels have been written.
sayukiclus isostat \
  -i outputs/isomers.final-free-energy.xyz \
  -o outputs/cluster.final-free-energy.xyz \
  --energy-key G \
  --report outputs/isostat.final-free-energy.txt

# Surface or constrained systems where only selected atoms should define
# duplicate geometry.
sayukiclus isostat \
  -i isomers.xyz \
  -o cluster.xyz \
  --subrmsd-atoms 5-28 \
  --rmsd-thresh 0.25 \
  --report isostat.subset.txt
```

The PCA and dihedral k-means options are diagnostic. They help describe
ensemble diversity and torsional families, but they do not replace clustering
criteria or thermochemistry. `--kmeans` groups in the full sin/cos feature space
and is not affected by `--pca-components`.

The report is the best way to audit a filtering decision. The header records
input/output paths, frame counts, selected energy keys, thresholds, topology
mode, and optional population filtering. The cluster section lists each
representative, its source frame, member frames, member energies, mirror
degeneracy, Boltzmann weight, and optional PCA/dihedral labels. When a final free-energy workflow is
used, the provenance section also shows which thermochemistry labels were
observed, helping confirm that `G` rather than a lower-level electronic energy
was actually used.

#### 4.4.1. Result files, threshold sweeps, and the HTML report

Results usually live on a server without a display, so `isostat` writes files
you can use there or copy back. None of them changes clustering, and `--report`
and the stdout table keep their formats.

```bash
sayukiclus isostat \
  -i isomers.xtb.xyz \
  -o cluster.xtb.xyz \
  --energy-key E \
  --json isostat.xtb.json \
  --tsv isostat.xtb.tsv \
  --html isostat.xtb.html \
  --extract-clusters 1-3 \
  --extract-output cluster.xtb-members.xyz
```

`--json` writes the whole result: clusters, member frames, energies, weights,
thresholds, and provenance. It carries a `schema_version`, and field names
include their units. `--tsv` writes one row per member frame after a header of
`#` lines. Both use the numbering of `cluster.xyz`: clusters count from 1 in
energy order after every filter, and frames are 1-based positions in the input.
The first member of a cluster is its representative. Each member also reports
its best-fit RMSD to the representative, and in `cregen` mode `mirror_match`
marks a member that only matched as a mirror image.

`--sweep` answers "which threshold is doing the work?" It counts clusters over a
grid of energy, fingerprint, and RMSD thresholds, always including the run's own
values, and prints one line per threshold:

```text
Threshold sweep: 125 grid point(s), counted before --top and population filters
Current thresholds: 190 cluster(s)
  energy   0.05:190 0.1:190 [0.25:190] 0.5:190 1:190 (kcal/mol)
           plateau: 190 clusters over 0.05 to 1 kcal/mol; no effect at the current thresholds; changes the count on 10 of 25 grid lines
  geometry 0.025:1752 0.05:779 [0.1:190] 0.2:186 0.4:186 (Angstrom)
           plateau: 186 clusters over 0.2 to 0.4 Angstrom; changes the count at the current thresholds and on 25 of 25 grid lines
```

Square brackets mark the current value. A long plateau means the threshold has
stopped mattering there, so a choice inside it is robust. A sharp change next to
the current value means the result depends on that number. A grid line is a row
of grid points along one threshold with the other two held fixed, so "10 of 25"
says how often that threshold matters anywhere on the grid.

Every grid point goes through the same decision code as a real run, and a run
with those thresholds gives the same count. The ensemble is the one the run used:
energy-window and topology filters stay on, while `--top` and the population
filters are left out because they would cap the count from outside. In `cregen`
mode the fingerprint threshold is unused, so that axis is not swept. The rotational threshold stays
at the value of the run. A plateau means an equal count; a frame can still change
clusters inside one.

`--extract-clusters` writes the representative and members of chosen clusters to
one XYZ for an external viewer. Members are moved onto their representative by a
proper rotation and translation, with the fit taken over `--subrmsd-atoms` when
those are set. Atom order and extra columns are unchanged, and the representative
keeps its coordinates. Comments record `cluster`, `role`, `source_frame`, the
energy label, and `RMSD_rep`, so the file can go back through `isostat`. A mirror
match is never reflected in this file, because that would change the chirality
of the frame: it keeps its best proper alignment and carries `mirror_match = true`.
Use `--extract-align off` for the original coordinates.

`--html` writes one report file, with no server, network, or CDN needed. It holds
energy and population charts, a cluster table in energy order, a 3D overlay of
each representative with its members, the sweep, and the run details. Drag to
rotate, scroll to zoom, and select a member to highlight it. The page is read-only
and its security policy blocks all network access. Every value in it comes from
the same document `--json` writes, and the overlay positions are computed by
SayukiClus. The browser only displays them, so the page cannot disagree with
`cluster.xyz`.

`--html` turns the sweep on because the page has a section for it. Use `--no-sweep`
to skip that on very large ensembles. To keep the file small, the overlay holds up
to `--html-max-members` members per cluster, picked evenly by RMSD and including
the farthest, and the page says how many it shows. Very large reports reduce
members first and then drop 3D data from the highest-energy clusters. Charts show
the first 120 clusters, while the table lists them all. The member table and
`--extract-clusters` always cover every member.

Limits: topology filtering is based on inferred bond graphs and covalent
radii; unusual coordination, stretched bonds, and reactive structures need
careful `--topology-scale` and `--topology-reference` choices. Equivalent atoms
come from colour refinement, which is lighter than full graph isomorphism and
ignores stereochemistry, and the permutation-invariant RMSD is a local search
result, so it is an upper bound on the true minimum. Boltzmann filtering should
only be used once the energy model is reliable enough for population
interpretation.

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

The preliminary g-xTB method is available through the same adapter for a
gas-phase refinement and reranking stage:

```bash
sayukiclus recipe write gxtb-refine
$EDITOR gxtb-refine.toml
sayukiclus doctor --config gxtb-refine.toml --strict --probe-executables
sayukiclus workflow --config gxtb-refine.toml --dry-run
sayukiclus workflow --config gxtb-refine.toml
```

The task file uses `[xtb].method = "gxtb"`; point `[xtb].bin` at an official
g-xTB-enabled xTB build. SayukiClus intentionally rejects structured solvent
settings for this method while upstream solvation remains preliminary. Closed
shells omit `--uhf 0`, successful comments record `method=gxtb`, and resume
requires an exact recorded-command match so GFN and g-xTB frames cannot be
mixed. Keep CREST/GFN sampling as the ensemble-generation step for now, then
use g-xTB for gas-phase refinement before ORCA/Gaussian production stages.

### 5.2. CREST

CREST is exposed through `sample`, not as a `run` backend. It owns conformer or
rotamer generation; SayukiClus owns setup, collection, and downstream sorting.

The key design point is that CREST creates the ensemble. SayukiClus then
normalizes that ensemble into files later stages can read.

CREST receives its total CPU budget from `[resources.crest].cores_per_job` or
`--threads` as `-T`. Set `[crest].mtd_routes` when you want SayukiClus to pass
CREST `-nmtd <routes>`. Set `[crest].threads_per_route` when you want
SayukiClus to derive or validate the total `-T` as `mtd_routes *
threads_per_route`. CREST does not provide a separate per-MTD thread flag, so
this is a total-thread budget rather than strict per-route CPU binding.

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
cp /path/to/molecule.gjf .
$EDITOR tasks/quick.toml       # set input = "molecule.gjf"
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

Expected output:

```text
outputs/cluster.crest-screened.xyz
```

Interpretation: this is a reduced, cheaply evaluated ensemble. It is a good
screening result and a useful input for more expensive stages.

### 6.2. Standard Gaussian/ORCA Route

```bash
sayukiclus new molecule-job
cd molecule-job
cp /path/to/molecule.gjf .
$EDITOR stages/00-crest.toml   # set input = "molecule.gjf"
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
outputs/cluster.crest-screened.xyz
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
sayukiclus status
sayukiclus status gaussian-optfreq
sayukiclus failed gaussian-optfreq
sayukiclus log gaussian-optfreq 12
sayukiclus retry gaussian-optfreq
sayukiclus collect gaussian-optfreq
```

The project-level `status` view is the operator dashboard for long server
workflows. It joins three layers that otherwise live in different places: the
stage list from `sayuki.project.toml`, scheduler submission metadata from
`scheduler.json`, and per-frame progress from `manifest.json` plus
`status.json`. The table does not replace the scheduler's own tools, but it
lets a user answer the practical question first: should I submit, wait,
collect, retry, inspect, or move on?

The queue column is intentionally best-effort. Slurm/PBS commands may be slow,
missing, or unable to see completed jobs after the scheduler purges history.
Those cases produce display labels such as `query-unavailable` or
`not-in-queue`, not command failures. Use `sayukiclus status --no-query` when
you want a purely local read of SayukiClus files.

If the same frame fails repeatedly, use `sayukiclus log <stage> <frame>` to
read the frame's `run.log` without navigating the deep work directory. Add
`--lines 120` for a larger tail, or `--path-only` when you want to open the log
with a site-specific editor. The native input file remains in the same frame
directory printed by the log command.

When failed or cancelled frame directories are no longer useful, preview the
cleanup first:

```bash
sayukiclus archive gaussian-optfreq
sayukiclus clean gaussian-optfreq
```

`archive` moves selected frame sandboxes under an archive directory, while
`clean` removes them. Both commands default to failed, cancelled, and lost
frames, and both require `--force` before moving or deleting anything. They do
not edit `manifest.json`; they are disk-space and evidence-management tools,
not a way to mark a failed frame as successful.

## 7. Practical Recommendations

- Always run `check` and `plan` before a large job.
- Keep method details in native templates.
- Keep resource intent in `[resources]`.
- Use `status`, `retry`, and `collect` rather than manually editing frame
  directories.
- Use `archive` before `clean` when a failed frame may still contain useful
  native input, logs, or scheduler evidence.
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
| One running frame is stuck | `sayukiclus stop <stage> --frame N` |
| Need to rerun failed frames | `sayukiclus retry <stage>` |
| Need to move failed frame sandboxes aside | `sayukiclus archive <stage>` |
| Need to delete known-bad frame sandboxes | `sayukiclus clean <stage>` |
| Need backend details | `sayukiclus log <stage> <frame>` |

## 9. Reference Pages

- [User Guide](user-guide.en.md)
- [Configuration](config.en.md)
- [Backend Guide](backends.en.md)
- [CLI Reference](cli-reference.en.md)
- [Troubleshooting](troubleshooting.en.md)
- [Server Validation](../server-validation.en.md)
- [Packaging](../../packaging.md)
