# Configuration

> This page was written for SayukiClus 0.4. 1.0 retired the project files, stages, and commands such as `plan`, `submit`, `collect`, and `final` that it describes; for 1.0, read the [quick start](../../quickstart.en.md) and the [job reference](../../job-reference.en.md). What it says about `isostat`, `gen`, and `thermo` still holds.

SayukiClus TOML files are the durable task state. They answer user questions:
what input is used, what stage is being run, what resources it needs, how jobs
are submitted or collected, and how the ensemble is filtered.

Use production commands to operate the files:

```bash
sayukiclus check
sayukiclus plan crest
sayukiclus go crest
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
```

For a single task file:

```bash
sayukiclus check --config sayuki.toml
sayukiclus plan sayuki.toml
sayukiclus go sayuki.toml
```

## Project Files Vs Task Files

| File | Role |
| --- | --- |
| `sayuki.project.toml` | Project index. Names stages and points to stage TOML files. |
| `00-*.toml`, `01-*.toml` | Stage task files. Describe one SayukiClus operation. |
| Native templates | Backend chemistry inputs, such as `.gjf`, `.inp`, CREST TOML, or xcontrol. |

Example project index:

```toml
[stage.crest]
order = 0
command = "workflow"
config = "00-crest-100c.toml"
summary = "CREST/GFN2-xTB sampling and population cleanup"

[stage.gaussian-optfreq]
order = 1
command = "workflow"
config = "01-gaussian-optfreq.toml"
scheduler = "slurm"
summary = "Gaussian optfreq for selected conformers"
```

Daily users normally do not edit `command`; they edit stage files and native
templates.

## Task File Sections

| Section | User meaning |
| --- | --- |
| `[workflow]` | Selects the source operation and final output. |
| `[resources]` | Expresses jobs, cores, memory, walltime, and queue limits in user terms. |
| `[scheduler]` | Chooses local, Slurm, or PBS behavior and the scheduler execution mode. |
| `[run]` | Runs one backend job per frame in `traj.xyz`. |
| `[sample]` | Runs CREST or ASE-MD sampling from one input structure. |
| `[isostat]` | Clusters, filters, sorts, and reports an ensemble. |
| `[thermo]` | Reads frequency logs, imports tables, combines energies, or writes ensemble summaries. |
| Backend sections | Program-specific shortcuts and native template references. |

## Initial Coordinate Inputs

The first structure in a project does not have to be renamed to `input.xyz`.
For initial structure stages, set the relevant task field:

```toml
[sample]
input = "molecule.gjf"

[run]
input = "traj.xyz"

[gentor]
input = "seed.inp"
```

Supported initial coordinate formats are XYZ, standard Gaussian/GaussView
`.gjf` Cartesian coordinate blocks, and ORCA `.inp` files with inline
`* xyz charge multiplicity` blocks. ORCA `xyzfile` inputs point at another file;
use the referenced XYZ directly or replace the block with inline coordinates.

This import layer is only for starting structures and generator fragments.
`isostat`, `thermo`, and staged intermediate files still consume SayukiClus XYZ
outputs because they rely on frame comments, energy labels, and provenance
metadata.

When a config-first command sees a missing template default such as
`input.xyz`, an interactive terminal can choose from top-level
`.xyz`/`.gjf`/`.inp` files beside the task file and write the chosen `input`
value into TOML. Non-interactive runs print the suggested TOML line instead of
guessing.

## Generator Task Examples

Torsion generation normally lives in `[gentor]`. The generated `traj.xyz` can
then feed a later `run` or `workflow --source run` stage:

```toml
[gentor]
input = "molecule.gjf"
output = "traj.xyz"
auto_torsions = true
rotor_mode = "chemical"       # simple, rdkit-like, rdkit-strict, or chemical
torsion_files = ["rdkit-torsions.txt"]  # optional external RDKit/SMARTS bridge
count = 24
seed = 1
dedup_thresh = 0.05
report = "outputs/gentor-report.txt"
angle_table = "outputs/gentor-angles.tsv"
rotor_audit = "outputs/gentor-rotors.tsv"
```

`angle_table` is optional. It writes a TSV audit/export file for the accepted
torsion angles and is equivalent to `--angle-table`; it does not affect which
rotors are detected or which frames are accepted.
`rotor_audit` is also optional. It writes every automatic rotor decision as TSV
and is equivalent to `--rotor-audit`; it does not affect explicit torsion files,
rotor perception, or candidate acceptance.
When `report` is enabled for automatic torsions, the report includes a compact
`auto_rotor_summary` before the detailed per-bond decision list.

Fragment assembly normally lives in `[genmer]`. Use arrays for fragments and
copy counts so the task file stays readable:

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

Advanced host/guest tasks can name regions and equivalent labels in the same
section:

```toml
[genmer]
fragments = ["host.xyz", "guest-a.xyz", "guest-b.xyz"]
copies = [1, 2, 2]
placement_preset = "host-guest"
fixed_fragment = 1
host_guest_regions = ["2.0,0.0,1.0:1.5-3.0", "-2.0,0.0,1.0:1.5-3.0"]
host_guest_region_labels = ["1:pocket", "2:pocket"]
host_guest_region_requirements = ["site:pocket=1"]
fragment_labels = ["2:guest", "3:guest"]
dedup_mode = "symmetry"
dedup_quantize = 0.01
allow_partial = true
```

Use `dedup_mode = "shape"` when element placement inside otherwise equivalent
fragments should affect duplicate filtering. `shape` is still a native
grouped-distance approximation, not full graph-isomorphism or SMARTS matching.
Use `dedup_quantize` only when you want to coarsen duplicate comparison after
the chosen mode has already built its fingerprint; it rounds final fingerprint
distances to the selected Angstrom step and is off by default.
When `report` is set, `genmer` starts with `generation_summary` so strict jobs
show requested frames, accepted frames, attempts, total rejections, acceptance
rate, and dominant rejection categories before the detailed counters. Duplicate
rejections also include a bounded `duplicate_match_summary` grouped by matched
accepted frame plus `duplicate_matches` examples with the matched accepted frame
and fingerprint RMS delta. Use them to decide whether to loosen `dedup_thresh`
or switch modes.
Set `dedup_audit` when the bounded report is not enough. The value is a TSV
path; SayukiClus writes every duplicate match there on successful, partial, or
diagnostic-failure runs, while dry runs do not create files.
Set `assembly_table` when scripts need the accepted-frame ledger. It writes a
TSV with `frame`, `attempt`, and `atom_count` columns on successful, partial,
and diagnostic-failure runs.
Set `rejection_audit` when strict placement tasks need every rejected attempt.
It writes a TSV with `attempt`, `category`, `reason`, and `detail` columns on
successful, partial, and diagnostic-failure runs.

## Minimal Single-Task Example

```toml
[workflow]
source = "run"
output = "cluster.xtb.xyz"
ensemble_output = "isomers.xtb.xyz"
report = "isostat.xtb.txt"

[resources]
jobs = 8
cores_per_job = 4
memory_per_job = "8G"
walltime = "02:00:00"

[run]
input = "traj.xyz"
output = "isomers.xtb.xyz"
backend = "xtb"
work_dir = ".sayukiclus/xtb"
resume = true

[xtb]
bin = "xtb"
gfn = "2"
opt_level = "tight"

[isostat]
mode = "cregen"
energy_window = 6.0
rmsd_threshold = 0.25
report = "isostat.xtb.txt"
```

`isostat` reads energies with no stated unit as Hartree. Set `energy_unit = "ev"`
or another `[run].energy_unit` value for other files. Extended XYZ must set it.

For gas-phase g-xTB refinement, keep the backend as `xtb` and select the
method in the same section:

```toml
[run]
backend = "xtb"

[xtb]
bin = "/opt/gxtb/bin/xtb"
method = "gxtb"
opt_level = "tight"
```

`[xtb].method` currently accepts `gxtb` (with `g-xtb` as an alias). It
conflicts with `[xtb].gfn` and with the structured `solvent`, `solvent_model`,
and `solvent_reference` keys because the supported g-xTB path is gas-phase
only. The same `[resources.xtb]` precedence and xcontrol keys continue to
apply. An explicit `[run].uhf = 0` forces unrestricted g-xTB; otherwise ordinary
closed shells omit the UHF flag.

## Isostat Result Files

`[isostat]` can request the same result files as the CLI, and `workflow`,
`stage`, and `go` write them as well. Command-line flags override these keys.

```toml
[isostat]
input = "outputs/isomers.xtb.xyz"
output = "outputs/cluster.xtb.xyz"
report = "outputs/isostat.xtb.txt"
json = "outputs/isostat.xtb.json"
tsv = "outputs/isostat.xtb.tsv"
html = "outputs/isostat.xtb.html"
html_max_members = 24
sweep_energy = [0.05, 0.1, 0.25, 0.5, 1.0]
sweep_geometry = [0.025, 0.05, 0.1, 0.2, 0.4]
sweep_rmsd = ["off", 0.125, 0.25]
sweep_output = "outputs/isostat.xtb-sweep.tsv"
extract_clusters = "1-3"
extract_output = "outputs/cluster.xtb-members.xyz"
extract_align = true
```

| Key | Meaning |
| --- | --- |
| `json`, `tsv` | Machine-readable results. `json_output` and `tsv_output` are accepted as aliases. |
| `html`, `html_max_members` | Self-contained report page and its member limit per cluster. |
| `sweep` | `true` or `false`. Left unset, the sweep runs when `html`, `sweep_output`, or a grid key is present. `false` keeps the grid in the file but skips the sweep. |
| `sweep_energy`, `sweep_geometry`, `sweep_rmsd` | Threshold grids, as arrays or comma-separated strings. `"off"` is only valid for `sweep_rmsd`. `sweep_geometry` and `"off"` are errors in `cregen` mode. |
| `sweep_output` | TSV with every grid point. |
| `extract_clusters`, `extract_output`, `extract_align` | Clusters to write as XYZ, the output file, and whether members are moved onto their representative. `extract_output` needs `extract_clusters`. |

## Resources

Prefer `[resources]` for user intent:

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

Meaning:

| Key | Meaning |
| --- | --- |
| `jobs` | Local frame concurrency, or pool-mode frame workers inside one scheduler allocation. |
| `cores_per_job` | CPU cores per frame job. In pool mode, the scheduler request is `jobs * cores_per_job`. |
| `max_queue_jobs` | Limit for active scheduler array tasks. Pool mode ignores this and uses `jobs`. |
| `memory_per_job` | Memory request per frame job or scheduler task. |
| `walltime` | Scheduler walltime request. |

Backend-specific resource sections override the default for the active backend.
Backend-native keys such as Gaussian `%NProcShared` or ORCA `%pal` remain
advanced compatibility controls. If both resource layers conflict, SayukiClus
reports a config error instead of silently guessing.

For CREST, `[resources.crest].cores_per_job` is the total thread budget passed
as CREST `-T`. To control the iMTD-GC MTD count and derive the total thread
budget from "routes x threads per route", put the layout under `[crest]`:

```toml
[resources.crest]
cores_per_job = 96

[crest]
mtd_routes = 12
threads_per_route = 8
```

SayukiClus validates `mtd_routes * threads_per_route == cores_per_job`, or
derives the missing value when two of the three are present. `mtd_routes` is
passed to CREST as `-nmtd`; `threads_per_route` has no independent native CREST
flag, so SayukiClus only uses it to derive total `-T` and exposes the layout
through `SAYUKICLUS_CREST_*` environment variables. Scheduler allocation still
comes from `[resources]`/Slurm, and CREST still decides how to distribute the
total thread budget internally.

## Scheduler

Use local mode for laptop checks and small jobs:

```toml
[scheduler]
kind = "local"
```

A `source = "sample"` stage can have `[scheduler]` too. `sayukiclus submit <stage>` then submits the whole stage as one job, with cores, memory, and time from `[resources.crest]`.

Use Slurm or PBS for queue-backed stages:

```toml
[scheduler]
kind = "slurm"
mode = "array"
queue = "cpu"
account = "project"
job_name = "sayuki-gaussian"
prelude = "module load gaussian"
```

`mode = "array"` is the default: one scheduler array task handles one frame and
calls `sayukiclus run-worker`. `mode = "pool"` submits one stage-level job and
calls `sayukiclus run-pool`; the pool supervisor then runs the frame queue
inside that allocation. Pool mode is useful when new cluster submissions spend
long periods waiting in the queue and you want `sayukiclus stop STAGE --frame N`
to cancel a bad frame without creating a new scheduler job.

SayukiClus does not reserve physical cores by itself. Core isolation belongs to
the Slurm/PBS allocation, usually through cgroups or cpusets. SayukiClus only
keeps active frame workers within the requested allocation and passes each frame
its backend CPU budget through `cores_per_job`, Gaussian `%NProcShared`, or
ORCA `%pal`.

Backend chemistry stays in the SayukiClus backend adapter and native input
templates, not in generated scheduler scripts.

## Backend Setup

Use `setup` blocks for account-specific environment commands:

```toml
[gaussian]
setup = '''
export GAUSSIAN_HOME=/opt/gaussian/g16
source "$GAUSSIAN_HOME/bsd/g16.profile"
'''
bin = "g16"
template = "templates/gaussian-pbe0-631gdp-dcm.gjf"
```

Keep method, basis, route, and multi-line backend controls in the native input
template when possible.

## TOML Vocabulary Policy

TOML keys are part of the user interface. New documentation and templates
should prefer readable task-language fields such as `input`, `output`,
`ensemble_output`, `work_dir`, `jobs`, `cores_per_job`, `memory_per_job`,
`walltime`, `template`, `report`, `energy_key`, and threshold names like
`geometry_threshold` or `rmsd_threshold`.

Existing internal or backend-shaped keys remain accepted for compatibility.
When friendlier aliases are added, both forms must be tested and the docs
should recommend the user-facing form first. Do not break old task files
without a documented migration.

## CLI Precedence

Configuration is loaded first; CLI flags override it for the current run only.
Use overrides for small experiments:

```bash
sayukiclus plan sayuki.toml --jobs 1
sayukiclus go sayuki.toml --resume
```

If the override becomes part of the intended workflow, write it back into the
TOML file.

## More Reference

- [Manual](manual.en.md): user-facing explanation.
- [CLI Reference](cli-reference.en.md): exact flags and accepted values.
- [Backend Guide](backends.en.md): backend-specific behavior.
