# Configuration

The recommended SayukiClus workflow is config-first. Treat `sayuki.toml` as the
task file for the current project or calculation stage: inputs, backend
settings, parallelism, thresholds, and output names live here. The CLI selects
the config, reviews plans with dry-run, resumes work, and applies small
one-off overrides.

```bash
sayukiclus init --template xtb
sayukiclus plan sayuki.toml
sayukiclus go sayuki.toml
```

Use `sayukiclus init --template crest -o crest.toml` for CREST sampling or
`sayukiclus init --template ase -o ase.toml` for an ASE bridge stage.
For named stage templates, run `sayukiclus recipe list` first and then write
the current stage, such as `xtb-preopt`, `gaussian-optfreq`,
`orca-final-sp`, or `standard-free-energy`. `examples/sayuki.toml` remains the
full major-section reference template.

For the command-line version of the same options, see
[CLI Reference](cli-reference.en.md). The CLI reference is the low-level
interface, not the recommended new-user tutorial.

As a rule, SayukiClus TOML describes workflow orchestration: paths, stage
handoff, resources, schedulers, collection, and post-processing. When a backend
already has a mature native input format, keep detailed chemistry there: CREST
3 TOML input, xTB xcontrol/input, Gaussian `.gjf` templates, and ORCA `.inp`
templates. SayukiClus keeps common shortcuts plus raw-args escape hatches.

TOML names are part of the user interface. New docs and generated templates
should prefer readable task-language names. Older internal or backend-shaped
keys remain compatibility inputs unless a documented migration explicitly
removes them.

## Recommended Project Layout

For the standard multi-stage production route, start with a generated project:

```bash
sayukiclus new my-job
cd my-job
sayukiclus status
sayukiclus plan crest
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
sayukiclus final --dry-run
sayukiclus final
```

For a quick CREST/GFN2-xTB-only prescreening job, use the lightweight template:

```bash
sayukiclus new --quick quick-job
```

That directory has three layers:

- `sayuki.project.toml`: project index with stage names, stage files, and the
  `stage` entry point.
- `00-*.toml` / `01-*.toml`: SayukiClus stage files for workflow orchestration,
  resources, scheduler settings, and collection.
- `templates/*`: native backend inputs such as CREST TOML, xTB xcontrol,
  Gaussian `.gjf`, and ORCA `.inp`.

For day-to-day use, remember the production commands first: `status` shows the
project steps, `plan <name>` reviews one stage, `submit/collect <name>` handles
scheduler arrays, and `final` executes the standard thermochemistry cleanup
chain. The stage TOML files and native templates remain visible so users can
edit methods, basis sets, solvent models, cores, and memory directly.

Single-stage or custom workflows can stay lightweight:

```text
project/
  sayuki.toml
  traj.xyz
  constraints.inp
  outputs/
  .sayukiclus/
```

- `sayuki.toml`: task file for the current stage; normally version-controlled.
- `traj.xyz`: candidate structures for `run`; sampling stages may use
  `input.xyz` instead.
- `constraints.inp`: optional CREST/xTB constraint file referenced by config.
- `outputs/`: recommended place for final or staged results such as
  `cluster.xtb.xyz` and `cluster.dft.xyz`.
- `.sayukiclus/`: automatically created work directories, frame logs, and
  intermediates.

Paths may be relative to the current working directory or absolute. Scripts,
CREST inputs, and constraint files that must be copied into frame/sample work
directories are resolved during planning.

## Multi-Stage Task Files

For complex work, prefer one config file per stage instead of one giant TOML
containing every prescreen, optimization, frequency, single-point, and sampling
setting:

```text
xtb.toml       # xTB preoptimization and first isostat cleanup
dft-opt.toml   # Gaussian/ORCA optimization for selected candidates
freq.toml      # ORCA frequency checks and staged frequency logs
sp.toml        # high-level single points or special energy parsing
free-energy.toml  # ORCA RRHO G/free-energy write-back and final cleanup
crest.toml     # CREST sampling followed by clustering
ase.toml       # ASE/MLFF bridge experiments
maple.toml     # MAPLE CLI optimization or single-point stage
```

This mirrors the calculation record: each file describes one reproducible
stage, and stages are connected by `input` and `output` files. Temporary
experiments can still be CLI overrides:

```bash
sayukiclus init xtb -o xtb.toml
sayukiclus init crest -o crest.toml
sayukiclus recipe list
sayukiclus recipe write xtb-preopt -o xtb-preopt.toml
sayukiclus recipe write crest-sample -o crest-sample.toml
sayukiclus recipe write gaussian-optfreq -o gaussian-optfreq.toml
sayukiclus recipe write orca-final-sp -o orca-final-sp.toml
sayukiclus recipe write standard-free-energy -o standard-free-energy.toml
sayukiclus script write --config xtb-preopt.toml --output run-xtb.sh
sayukiclus script write --config crest-sample.toml --output run-crest.sh
sayukiclus script write --config gaussian-optfreq.toml --output run-gaussian-optfreq.sh
sayukiclus script write --config orca-final-sp.toml --output run-orca-final-sp.sh
sayukiclus script write --config standard-free-energy.toml --output run-standard-free-energy.sh
sayukiclus workflow --config xtb-preopt.toml --dry-run
```

`script write` emits Linux/POSIX shell wrappers for server and local Unix-like
use. Windows batch/PowerShell generation is intentionally out of scope while
the packaged production target is Linux.

## Minimal Task File

```toml
[run]
input = "traj.xyz"
output = "isomers.xyz"
backend = "xtb"
resume = true

[resources]
jobs = 8
cores_per_job = 4
max_queue_jobs = 32
walltime = "02:00:00"
memory_per_job = "8G"

[xtb]
gfn = "2"
opt_level = "tight"
solvent = "water"
solvent_model = "alpb"

[isostat]
mode = "cregen"
energy_window = 6.0
rmsd_thresh = 0.25
report = "isostat-report.txt"

[workflow]
source = "run"
output = "cluster.xyz"

[scheduler]
kind = "slurm"
```

## Program Paths And Environment

If the server does not provide modules, or a program needs several environment
lines such as `PATH` and `LD_LIBRARY_PATH`, avoid hiding that complexity inside
a long `bin` value. Put it in a multiline backend `setup`, choose an obvious
variable name, and reference that variable from `bin` or native templates:

```toml
[orca]
setup = '''
export ORCA_HOME=/home/alice/Software/orca_6_1_1
export PATH="$ORCA_HOME:$PATH"
export LD_LIBRARY_PATH="$ORCA_HOME:$LD_LIBRARY_PATH"
'''
bin = "$ORCA_HOME/orca"
template = "templates/orca-final-sp.inp"

[gaussian]
setup = '''
export GAUSSIAN_HOME=/home/alice/Software/gaussian/g16
source "$GAUSSIAN_HOME/bsd/g16.profile"
'''
bin = "g16"
template = "templates/gaussian-optfreq.gjf"
```

`[run].setup` runs before every frame command. Backend snippets such as
`[xtb].setup`, `[orca].setup`, and `[gaussian].setup` apply only to that
backend. Sampling follows the same idea: `[sample].setup` is shared sampling
environment, while `[crest].setup` and `[ase_sample].setup` apply only to the
selected sampler. Slurm/PBS array tasks run run-backend snippets because they
are stored in the worker command. If your cluster already has modules,
`[scheduler].prelude = "module load orca"` is still fine; `setup` is meant for
account-specific software locations and multiline `export/source` blocks.

## Full Section Reference

Most users should set these values through configuration files. CLI flags are
for one-off overrides, debugging, and wrapper scripts.

### `[resources]`

Most users should describe CPU and queue resources here instead of memorizing
each backend's native parallelism key. SayukiClus maps these values to xTB
`parallel`, ORCA `pal`, Gaussian `nprocshared`, CREST/ASE-MD `threads`, and
Slurm/PBS `cpus_per_task`.

| Key | Aliases | Meaning |
| --- | --- | --- |
| `jobs` | `local_jobs`, `frame_jobs`, `workers` | Number of frame jobs to process concurrently; maps to `[run].jobs`. |
| `cores_per_job` | `cores`, `cpus_per_job`, `threads_per_job`, `threads`, `nprocs`, `parallel` | CPU cores used by each frame job or sampler. |
| `max_queue_jobs` | `array_throttle`, `throttle`, `max_running` | Maximum simultaneously running Slurm/PBS array tasks. |
| `memory_per_job` | `mem_per_job`, `mem`, `memory` | Memory requested for each Slurm/PBS array task. |
| `walltime` | `time`, `time_per_job`, `job_time` | Walltime requested for each Slurm/PBS array task. |

`[resources]` provides defaults. Add backend-specific override sections when
one program needs different cores, memory, queue throttles, or walltime:

```toml
[resources]
jobs = 8
cores_per_job = 4
max_queue_jobs = 24
memory_per_job = "8G"
walltime = "02:00:00"

[resources.gaussian]
jobs = 2
cores_per_job = 8
max_queue_jobs = 6
memory_per_job = "24G"
walltime = "12:00:00"

[resources.orca]
jobs = 4
cores_per_job = 16
memory_per_job = "32G"
walltime = "04:00:00"
```

Supported override sections include `[resources.run]`, `[resources.sample]`,
`[resources.xtb]`, `[resources.orca]`, `[resources.gaussian]`,
`[resources.g16]`, `[resources.mopac]`, `[resources.ase]`,
`[resources.maple]`,
`[resources.openbabel]`, `[resources.obabel]`, `[resources.crest]`,
`[resources.ase-md]`, and `[resources.ase_sample]`. `run` applies only the
override for the active `[run].backend`; `sample` applies only the override for
the active `[sample].engine`. Today `sample` uses only `cores_per_job` as
sampler threads; `max_queue_jobs`, `memory_per_job`, and `walltime` affect only
Slurm/PBS array tasks created by `run`.

If `[resources].cores_per_job = 8` and a legacy key such as `[orca].pal = 4`
are both present with different values, SayukiClus fails with a configuration
error. Either use `[resources]` only or keep advanced backend overrides equal.

### `[generate]`, `[gentor]`, And `[genmer]`

These sections configure `sayukiclus generate gentor --config ...` and
`sayukiclus generate genmer --config ...`. In project files, stages can use
`command = "generate gentor"` or `command = "generate genmer"`; `doctor
--project` recognizes generator outputs as earlier-stage products for
downstream stages.

`[generate]` is a shared default layer for both generators:

| Key | Aliases | Meaning |
| --- | --- | --- |
| `output` | `output_path` | Default generated multi-frame XYZ. |
| `report` | `report_output`, `report_path` | Default generator report. |
| `count` | `frames`, `n` | Default accepted frame count. |
| `seed` | none | Default random seed. |
| `dry_run` | `dry-run` | Plan only without writing files. |

`[gentor]` configures torsion generation:

| Key | Aliases | Meaning |
| --- | --- | --- |
| `input` | `input_path` | Single-frame starting XYZ. |
| `output` | `output_path` | Output `traj.xyz`. |
| `report` | `report_output`, `report_path` | gentor report. |
| `torsions` | `torsion` | String or array, for example `["1-2-3-4"]`. |
| `auto_torsions` | `auto_torsion`, `auto`, `detect_torsions` | Detect simple non-ring torsions. |
| `auto_include_bonds` | `include_bonds`, `only_bonds`, `auto_only_bonds` | String or array of 1-based central bonds kept from auto detection, for example `["2-3"]`. |
| `auto_exclude_bonds` | `exclude_bonds`, `skip_bonds`, `auto_skip_bonds` | String or array of 1-based central bonds removed from auto detection. |
| `auto_include_patterns` | `auto_include_pattern`, `include_patterns`, `include_pattern`, `only_patterns`, `only_pattern` | Element patterns such as `["C-N", "C-*"]`; keep matching auto-detected central bonds. |
| `auto_exclude_patterns` | `auto_exclude_pattern`, `exclude_patterns`, `exclude_pattern`, `skip_patterns`, `skip_pattern` | Element patterns such as `["C-N", "C-*"]`; drop matching auto-detected central bonds. |
| `auto_include_atoms` | `include_atoms`, `only_atoms` | 1-based atom list; keep auto-detected torsions whose central bond touches any listed atom. |
| `auto_exclude_atoms` | `exclude_atoms`, `skip_atoms`, `freeze_atoms`, `frozen_atoms` | 1-based atom list; drop auto-detected torsions whose central bond touches any listed atom. |
| `rotor_mode` | `auto_torsion_mode`, `rotor_perception` | `simple` or `chemical`. |
| `count` | `frames`, `n` | Accepted frame count. |
| `seed` | none | Random seed. |
| `angle_step` | `step`, `grid` | Torsion grid step. |
| `collision_min_distance` | `collision`, `min_distance` | Nonbonded collision threshold. |
| `dedup_thresh` | `dedup_threshold`, `fingerprint_thresh`, `fingerprint_threshold` | Light distance-fingerprint deduplication threshold. |
| `max_attempts` | `attempts` | Maximum random attempts. |

`[genmer]` configures fragment assembly:

| Key | Aliases | Meaning |
| --- | --- | --- |
| `fragments` | `fragment`, `frag` | Fragment XYZ string or array. |
| `copies` | `copy`, `fragment_copies` | Copies for each fragment; length must match `fragments`. |
| `output` | `output_path` | Output `traj.xyz`. |
| `report` | `report_output`, `report_path` | genmer report. |
| `count` | `frames`, `n` | Accepted assembly count. |
| `seed` | none | Random seed. |
| `box_size` | `box` | Random placement cube side length. |
| `fixed_fragment` | `fixed_fragment_index`, `host_fragment`, `host` | One 1-based fragment type to keep fixed in its input coordinates. |
| `fixed_fragments` | `fixed_fragment_list`, `host_fragments`, `hosts`, `fixed_hosts` | Multiple 1-based fragment types to keep fixed; string/list accepted and each fixed type must have one copy. |
| `placement_center` | `center`, `origin`, `placement_origin`, `shell_center` | Explicit `x,y,z` center for random cube or shell placement; string or three-value array accepted. Without this, fixed fragments use their combined atom centroid as the placement center. |
| `min_radius` | `placement_min_radius`, `shell_min_radius` | Minimum centroid distance from the placement center for non-fixed fragments. |
| `max_radius` | `placement_max_radius`, `shell_max_radius` | Maximum centroid distance from the placement center for non-fixed fragments. |
| `host_guest_min_distance` | `host_guest_min_dist`, `host_guest_min`, `host_min_distance`, `guest_min_distance` | Minimum nearest atom-atom distance between any fixed host and each non-fixed guest copy. Requires at least one fixed fragment. |
| `host_guest_max_distance` | `host_guest_max_dist`, `host_guest_max`, `host_max_distance`, `guest_max_distance` | Maximum nearest atom-atom distance between any fixed host and each non-fixed guest copy. Requires at least one fixed fragment. |
| `host_guest_distance_windows` | `host_guest_distance_window`, `host_guest_windows`, `host_guest_window`, `host_windows`, `host_window`, `guest_windows`, `guest_window` | Allowed nearest-distance windows between any fixed host and each non-fixed guest copy, for example `["1.8-2.2", "3.8-4.2"]`. Requires at least one fixed fragment. |
| `host_guest_centroid_min_distance` | `host_guest_centroid_min_dist`, `host_guest_centroid_min`, `host_centroid_min_distance`, `guest_centroid_min_distance` | Minimum centroid distance between each selected guest copy and any selected fixed-host centroid or explicit `host_guest_centers` point. |
| `host_guest_centroid_max_distance` | `host_guest_centroid_max_dist`, `host_guest_centroid_max`, `host_centroid_max_distance`, `guest_centroid_max_distance` | Maximum centroid distance between each selected guest copy and any selected fixed-host centroid or explicit `host_guest_centers` point. |
| `host_guest_centroid_distance_windows` | `host_guest_centroid_distance_window`, `host_guest_centroid_windows`, `host_guest_centroid_window`, `host_centroid_windows`, `host_centroid_window`, `guest_centroid_windows`, `guest_centroid_window` | Allowed host/guest centroid-distance windows, for example `["2.0-3.0", "5.0-6.0"]`. Uses fixed-host centroids, explicit `host_guest_centers`, and selectors when present. |
| `host_guest_centers` | `host_guest_center`, `host_guest_region_centers`, `host_guest_region_center`, `guest_centers`, `guest_center`, `region_centers`, `region_center` | Extra explicit centroid region centers such as `["0,0,0", "10,0,0"]` or a flat numeric array. Allows centroid windows without fixed hosts. |
| `host_guest_regions` | `host_guest_region`, `host_guest_centroid_regions`, `host_guest_centroid_region`, `guest_regions`, `guest_region`, `region_windows`, `region_window` | Center-specific guest-centroid windows such as `["0,0,0:1.8-2.2", "10,0,0:3.5-4.0"]`. Each selected guest centroid must match one region. |
| `host_guest_region_labels` | `host_guest_region_label`, `binding_site_labels`, `binding_site_label`, `site_labels`, `site_label`, `region_labels`, `region_label` | Equivalence labels for explicit host/guest regions such as `["1:pocket", "2:pocket"]`; `symmetry` dedup uses site-local signatures for same-label regions. |
| `host_guest_axis` | `host_guest_region_axis`, `guest_axis`, `region_axis` | Axis vector for signed projection and radial filters around each fixed-host centroid or explicit host/guest center. |
| `host_guest_axis_min_projection` | `host_guest_axis_projection_min`, `guest_axis_min_projection`, `axis_min_projection` | Minimum signed guest-centroid projection along `host_guest_axis`. |
| `host_guest_axis_max_projection` | `host_guest_axis_projection_max`, `guest_axis_max_projection`, `axis_max_projection` | Maximum signed guest-centroid projection along `host_guest_axis`. |
| `host_guest_axis_min_radius` | `host_guest_axis_radius_min`, `guest_axis_min_radius`, `axis_min_radius` | Minimum guest-centroid distance from the host/guest axis. |
| `host_guest_axis_max_radius` | `host_guest_axis_radius_max`, `guest_axis_max_radius`, `axis_max_radius` | Maximum guest-centroid distance from the host/guest axis. |
| `host_guest_plane_normal` | `host_guest_plane`, `guest_plane_normal`, `region_plane_normal`, `plane_normal` | Plane normal for keeping guest centroids on one side of each region center. |
| `host_guest_plane_side` | `guest_plane_side`, `region_plane_side`, `plane_side` | `positive` or `negative`; defaults to `positive` when a plane normal is set. |
| `host_guest_hosts` | `host_guest_host`, `host_guest_host_fragments`, `host_guest_host_fragment` | Restrict host/guest distance rules to selected fixed fragment types, for example `[1, 2]`. Omit to use all fixed fragments as hosts. |
| `host_guest_guests` | `host_guest_guest`, `host_guest_guest_fragments`, `host_guest_guest_fragment` | Restrict host/guest distance rules to selected non-fixed fragment types, for example `[3]`. Omit to constrain all non-fixed fragments as guests. |
| `pair_min_distances` | `pair_min_distance`, `fragment_pair_min_distances`, `fragment_pair_min_distance` | Fragment-type pair lower bounds such as `["1-2:1.5"]`; each pair instance must have nearest atom distance at least this value. |
| `pair_max_distances` | `pair_max_distance`, `fragment_pair_max_distances`, `fragment_pair_max_distance` | Fragment-type pair upper bounds such as `["1-2:4.0"]`; each pair instance must have nearest atom distance at most this value. |
| `pair_centroid_min_distances` | `pair_centroid_min_distance`, `pair_center_min_distances`, `pair_center_min_distance`, `fragment_pair_centroid_min_distances`, `fragment_pair_centroid_min_distance` | Fragment-type pair centroid-distance lower bounds such as `["1-2:2.0"]`; each pair instance must keep its fragment centroids at least this far apart. |
| `pair_centroid_max_distances` | `pair_centroid_max_distance`, `pair_center_max_distances`, `pair_center_max_distance`, `fragment_pair_centroid_max_distances`, `fragment_pair_centroid_max_distance` | Fragment-type pair centroid-distance upper bounds such as `["1-2:4.0"]`; each pair instance must keep its fragment centroids within this distance. |
| `pair_distance_windows` | `pair_distance_window`, `pair_windows`, `pair_window`, `fragment_pair_distance_windows`, `fragment_pair_distance_window` | Fragment-type pair nearest-distance allowed windows such as `["1-2:1.8-2.2", "1-2:3.8-4.2"]`; each pair instance must fall in one allowed window for that fragment pair. |
| `pair_centroid_distance_windows` | `pair_centroid_distance_window`, `pair_centroid_windows`, `pair_centroid_window`, `pair_center_distance_windows`, `pair_center_distance_window`, `pair_center_windows`, `pair_center_window`, `fragment_pair_centroid_distance_windows`, `fragment_pair_centroid_distance_window` | Fragment-type pair centroid-distance allowed windows such as `["1-2:2.0-3.0", "1-2:5.0-6.0"]`; each pair instance must fall in one allowed centroid window for that fragment pair. |
| `min_distance` | `min_dist`, `collision_min_distance`, `collision` | Minimum inter-fragment distance. |
| `dedup_thresh` | `dedup_threshold`, `duplicate_thresh`, `duplicate_threshold` | Light distance-fingerprint deduplication threshold. |
| `dedup_mode` | `dedup`, `dedup_perception` | `distance`, `fragment`, `centroid`, or `symmetry` distance-fingerprint mode. |
| `fragment_labels` | `fragment_label`, `fragment_symmetry_labels`, `fragment_symmetry_label`, `symmetry_labels`, `symmetry_label` | Fragment-type equivalence labels such as `["1:guest", "2:guest"]`; same-label types share an identity in `fragment`, `centroid`, and `symmetry` dedup modes. |
| `acceptance_quotas` | `acceptance_quota`, `accepted_quotas`, `accepted_quota`, `quotas`, `quota` | Accepted-frame quota rules such as `["all=20", "region:pocket=5", "fragment:guest=10"]`. |
| `max_attempts` | `attempts` | Maximum random attempts. |

### `[run]`

Controls `sayukiclus run` and `workflow --source run`.

| Key | Aliases | Meaning |
| --- | --- | --- |
| `input` | `input_path` | Input multi-frame XYZ. |
| `output` | `output_path` | Collected output XYZ. |
| `backend` | none | `generic`, `xtb`, `orca`, `gaussian`, `mopac`, `ase`, `maple`, or `openbabel`. |
| `command` | `command_template` | Generic shell command template. |
| `setup` | `before_run` | Shell snippet executed before each frame command, useful for environment shared by all backends. |
| `result_xyz` | `result` | Result XYZ expected in each frame directory. |
| `workdir` | `work_root` | Work root for frame directories. |
| `first` | none | Only plan/process the first N frames. |
| `frames` | `frame_indices` | Only plan/process selected 1-based frames and ranges, for example `"1,5,9-12"`. |
| `jobs` | none | Concurrent frame jobs; most users should use `[resources].jobs` instead. |
| `resume` | none | Reuse successful frame directories. |
| `append` | none | Append successful new results to an existing output XYZ. |
| `dry_run` | `dry-run` | Print planned commands without running. |
| `energy_regex` | none | Regex extracting energy from `run.log`. |
| `energy_unit` | `energy_units`, `unit` | `hartree`, `kcal/mol`, `kj/mol`, or `ev`. |
| `charge` | none | Override charge. |
| `multiplicity` | `mult` | Override multiplicity. |
| `uhf` | none | Override unpaired electron count. |

### `[isostat]`

Controls ensemble sorting and clustering.

| Key | Aliases | Meaning |
| --- | --- | --- |
| `input` | `input_path` | Input ensemble for standalone `isostat`. |
| `output` | `output_path` | Clustered output for standalone `isostat`. |
| `report` | `report_output`, `report_path` | CREGEN-like text report with filter statistics, energy-key provenance, and thermo metadata when present. |
| `mode` | none | `fast` or `cregen`. |
| `geom_thresh` | `geom_threshold` | Distance-matrix geometry threshold. |
| `energy_thresh` | `energy_threshold`, `energy_threshold_kcal` | Duplicate energy threshold in kcal/mol. |
| `energy_window` | `energy_window_kcal`, `ewin` | Window from minimum energy in kcal/mol. |
| `rmsd_thresh` | `rmsd_threshold`, `rmsd_threshold_angstrom` | Best-fit RMSD threshold. |
| `rot_thresh` | `rot_threshold`, `rotational_threshold`, `bthr` | Relative rotational-constant threshold. |
| `boltzmann_thresh` | `boltzmann_threshold`, `min_boltzmann_weight` | Minimum Boltzmann fraction to keep. |
| `temperature` | `t` | Boltzmann temperature in K. |
| `top` | none | Keep first N clusters after sorting. |
| `energy_key` | `energy_keys` | Energy comment keys. String or array accepted. Default candidates prefer thermochemistry keys, so `G`/free-energy labels win over `E` when present; explicitly set `energy_key = "E"` for CREST/xTB stages. |
| `subrmsd_atoms` | `subrmsd`, `rmsd_atoms`, `compare_atoms` | 1-based atom list for geometry/RMSD comparison. |
| `pca` | `cluster_analysis` | Enable PCA coordinates in summary/report. |
| `pca_components` | `pccap`, `pc_cap` | Number of PCA components. |
| `pca_exclude_atoms` | `pcaex`, `pca_exclude` | 1-based atom list excluded from PCA. |
| `dihedral_pca` | `dihedral_pca_dihedrals`, `dihedrals`, `torsions` | Explicit 1-based dihedrals for sin/cos PCA report features. String or array accepted. |
| `kmeans` | `k_means`, `dihedral_kmeans`, `dihedral_k_means` | Report-only k-means group count for dihedral PCA coordinates. |
| `topology` | `topology_check`, `topology_mode` | `off` or `filter`. |
| `topology_scale` | `bond_scale` | Bond cutoff scale. |
| `topology_reference` | `reference`, `reference_topology`, `origin` | Reference XYZ for topology filtering. |

### `[thermo]`

Controls `sayukiclus thermo <engine>`, `thermo combine`, `thermo ensemble`, and
`workflow --source thermo`. The current implementation is a first
ORCA/Gaussian RRHO/qRRHO thermochemistry subset: it reads frequency `run.log`
files, writes `ZPE=`, `H=`, and `G=` labels plus correction/frequency
diagnostic metadata into XYZ comments, can apply a gas-to-concentration
standard-state correction to `G`, and leaves complete Shermo parity for later
validation.

| Key | Aliases | Meaning |
| --- | --- | --- |
| `engine` | `program` | Frequency log parser: `orca` or `gaussian`. |
| `model` | `thermo_model`, `low_freq_model` | Thermochemistry model: `rrho` or `qrrho`. |
| `input` | `input_path` | Input XYZ from the frequency stage. |
| `output` | `output_path` | Output XYZ with thermochemistry labels. |
| `workdir` | `work_root` | Work root containing `frame_000001/run.log`, etc. |
| `log_pattern` | none | Explicit frequency log path pattern with `{index}`, `{index:06}`, `{frame}`, or `{source_index}` placeholders. |
| `temperature` | `t` | Thermochemistry temperature in K. |
| `pressure` | `pressure_atm`, `p` | Ideal-gas pressure in atm. |
| `standard_state` | `state`, `thermo_standard_state` | Final Gibbs standard state: `gas`, `molar`, or a concentration label such as `0.1M` / `0.1mol/L`. |
| `concentration` | `concentration_molar`, `standard_concentration` | Molar concentration for `standard_state = "molar"`; setting it also selects `molar`. |
| `freq_scale` | `frequency_scale`, `scale` | Set ZPE, heat, entropy, and CV scale factors together. |
| `zpe_scale` | `scl_zpe`, `sclZPE`, `zpve_scale` | ZPE frequency scale factor. |
| `heat_scale` | `scl_heat`, `sclheat`, `thermal_scale` | `U(T)-U(0)` / `H(T)-H(0)` vibrational heating scale factor. |
| `entropy_scale` | `scl_s`, `sclS`, `s_scale` | Vibrational entropy scale factor. |
| `cv_scale` | `scl_cv`, `sclCV` | CV scale factor; currently recorded as provenance only because SayukiClus does not compute CV/CP yet. |
| `freq_floor` | `frequency_floor`, `low_freq` | Raise positive frequencies below this cm-1 value before vibrational terms. |
| `qrrho_cutoff` | `qrrho_threshold`, `interp_cutoff` | qRRHO low-frequency entropy interpolation cutoff in cm-1. |
| `qrrho_alpha` | `qrrho_exponent` | qRRHO damping exponent. |
| `symmetry` | `symmetry_number`, `sigma` | Rotational symmetry number. |
| `ensemble_energy_key` | `energy_key`, `free_energy_key` | Energy key used by `thermo ensemble`; defaults to `G`. |
| `ensemble_report` | `ensemble_report_path`, `report`, `report_output`, `report_path` | Optional text report path for `thermo ensemble`. |
| `dry_run` | `dry-run` | Print the planned write without reading frequency logs or creating output. |

### `[workflow]`

Controls one-command pipelines.

| Key | Aliases | Meaning |
| --- | --- | --- |
| `source` | `pipeline` | `run`, `sample`, `thermo`, or `isostat`. |
| `output` | `cluster_output` | Final clustered output. |
| `report` | `report_output`, `report_path` | Final isostat report. |
| `isomers_output` | `intermediate_output` | Intermediate output for `source = "run"` or `source = "thermo"`. |
| `sample_output` | `sampled_output` | Intermediate output for `source = "sample"`. |

Other source and isostat options come from `[run]`, `[sample]`, backend
sections, `[thermo]`, and `[isostat]`.
Use `source = "thermo"` for the built-in RRHO/qRRHO write-back followed by
`isostat`. Use `source = "isostat"` when an external Shermo/script step has
already written corrected free-energy labels into the `[isostat].input` XYZ.

### `[scheduler]`

Controls the execution layer for `run` and `workflow --source run`. `local`
uses the local worker pool. `slurm` and `pbs` generate array-job scripts whose
tasks call `sayukiclus run-worker` for one frame each.

| Key | Aliases | Meaning |
| --- | --- | --- |
| `kind` | `type`, `scheduler` | `local`, `slurm`, or `pbs`. |
| `submit` | none | When true, call `sbatch`/`qsub` after preparing scripts. |
| `collect` | none | When true, collect finished frame directories into `isomers.xyz`. |
| `array_throttle` | `throttle`, `max_running` | Maximum simultaneously running Slurm/PBS array tasks. |
| `queue` | `partition` | Slurm partition or PBS queue. |
| `account` | `project` | Slurm account or PBS project/account. |
| `time` | `walltime` | Walltime for each array task; most users should use `[resources].walltime` instead. |
| `mem` | `memory` | Memory for each array task; most users should use `[resources].memory_per_job` instead. |
| `cpus_per_task` | `ncpus`, `cores_per_task` | CPUs for each array task; most users should use `[resources].cores_per_job` instead. |
| `nodes` | none | Nodes requested for each array task. |
| `prelude` | `module_load` | Shell snippet inserted before worker execution, such as `module load xtb`. |
| `job_name` | `name` | Slurm/PBS job name. |
| `bin` | `sayukiclus_bin` | SayukiClus binary called inside array tasks. |

Parallelism policy:

- Prefer `[resources].cores_per_job`; SayukiClus maps it to the active backend.
- xTB: mapped to `xtb.parallel` and exported through OMP/MKL/OpenBLAS thread
  variables.
- Gaussian: mapped to `gaussian.nprocshared` and exported through
  OMP/MKL/OpenBLAS thread variables.
- ORCA: mapped to `orca.pal`; SayukiClus sets OMP/MKL/OpenBLAS thread variables
  to `1` by default so each `%pal` rank does not spawn extra threaded work.
- Explicit `scheduler.cpus_per_task` or `[resources].cores_per_job` must not be
  smaller than backend parallelism.

### `[sample]`

Controls `sayukiclus sample` and `workflow --source sample`.

| Key | Aliases | Meaning |
| --- | --- | --- |
| `input` | `input_path` | Input XYZ for sampling. |
| `output` | `output_path` | Collected sampled XYZ. |
| `workdir` | `work_root` | Sample work root. |
| `engine` | none | `crest` or `ase-md`. |
| `setup` | `before_run` | Shared shell snippet executed before the sample command. |
| `sample_stride` | `trajectory_stride`, `stride` | Keep the first collected frame and then every Nth frame before writing sampled XYZ. |
| `threads` | `t` | Threads passed to the sampler; most users should use `[resources].cores_per_job` instead. |
| `charge` | none | Molecular charge. |
| `uhf` | none | Unpaired electron count. |
| `collect` | none | `conformers`, `rotamers`, or `both`. |
| `conformers_output` | `conformer_output`, `conf_output` | Separate conformer output path. |
| `rotamers_output` | `rotamer_output`, `rot_output` | Separate rotamer output path. |
| `dry_run` | `dry-run` | Print the planned sampler command. |
| `resume` | none | Reuse existing collected sample output. |
| `keepdir` | `keep_dir` | Pass `--keepdir` to CREST. |
| `crest_input` | `crest_input_path`, `input_toml` | CREST TOML input shortcut. |
| `crest_cinp` | `cinp`, `constraints` | CREST constraint input shortcut. |
| `crest_runtype` | `runtype`, `run_type` | CREST runtype shortcut. |
| `ase_python` | `ase_python_bin` | Python/shell command for ASE-MD. |
| `ase_script` | `ase_runner`, `ase_bridge` | ASE sampling script. |
| `ase_output` | `ase_sample_output`, `ase_sampled_output` | ASE-MD script output inside workdir. |
| `ase_args` | none | Raw args appended after ASE script. |
| `ase_temperature` | `ase_temperature_k`, `temperature`, `temperature_k` | ASE-MD temperature metadata/env value. |
| `ase_timestep` | `ase_timestep_fs`, `timestep`, `timestep_fs` | ASE-MD timestep metadata/env value. |
| `ase_friction` | `friction`, `thermostat_friction`, `langevin_friction` | ASE-MD friction metadata/env value. |
| `ase_model` | `model`, `model_label`, `calculator` | ASE-MD model/calculator label. |
| `ase_seed` | `seed`, `random_seed`, `rng_seed` | ASE-MD random seed. |
| `ase_device` | `device`, `accelerator`, `backend_device` | ASE-MD device label. |

### `[crest]`

CREST sampling options:

Prefer putting CREST 3 method, charge/uhf, solvent, dynamics, and cregen details
in the native TOML referenced by `[crest].input`. `[sample]` `charge/uhf` values
are command-line overrides and will take precedence over the CREST TOML.

| Key | Aliases | Meaning |
| --- | --- | --- |
| `bin` | `crest_bin` | CREST executable or command prefix. |
| `setup` | `before_run` | Shell snippet executed before CREST, useful for `CREST_HOME`, xTB paths, or sourced environments. |
| `args` | `crest_args` | Raw CREST args appended last. |
| `input` | `input_toml`, `toml` | CREST TOML input copied into workdir. |
| `cinp` | `constraints`, `constraint_input` | CREST constraint input copied into workdir. |
| `fix_atoms` | `fixed_atoms`, `crest_fix_atoms` | Generate a `$fix` atoms block in the copied/generated `--cinp` file. |
| `constrain_atoms` | `constraint_atoms`, `constrained_atoms`, `crest_constrain_atoms` | Generate a `$constrain` atoms block. |
| `force_constant` | `constraint_force_constant`, `constrain_force_constant` | Force constant for generated `$constrain` blocks. |
| `wall` | `wall_sphere`, `sphere`, `wall_radius` | Generate spherical `$wall`; use `auto` or a numeric radius in Bohr. |
| `wall_atoms` | `wall_atom_list`, `wall_selection` | Atom selection for generated `$wall`; default is `all`. |
| `wall_potential` | `potential` | Potential name for generated `$wall`; default is `logfermi`. |
| `cma` | `center_mass`, `center_of_mass` | Add `$cma` for origin-centered wall setups. |
| `runtype` | `run_type` | `v3`, `v4`, `nci`, `entropy`, `screen`, or `mdopt`. |

### `[xtb]`

Prefer putting constraints, fixed atoms, scans, wall/constrain settings, and
advanced optimization blocks in a native xTB xcontrol file referenced by
`input` or `xcontrol`; keys such as `gfn`, `opt_level`, and `solvent` are best
for common short configs or temporary overrides.

| Key | Aliases | Meaning |
| --- | --- | --- |
| `bin` | `xtb_bin` | xTB executable. |
| `setup` | `before_run` | Shell snippet executed before xTB, such as account-local `XTBHOME`/`PATH` setup. |
| `args` | `xtb_args` | Raw xTB args appended last. |
| `gfn` | none | xTB GFN level. |
| `opt_level` | `opt` | xTB optimization level. |
| `acc` | none | SCC accuracy. |
| `etemp` | none | Electronic temperature. |
| `cycles` | none | Optimization cycles. |
| `parallel` | none | xTB `-P` processes; advanced override, most users should use `[resources].cores_per_job` instead. |
| `solvent_model` | none | `alpb` or `gbsa`. |
| `solvent` | none | Implicit solvent name. |
| `solvent_reference` | none | Extra solvation reference token. |
| `input` | `xcontrol` | xTB input/xcontrol file. |
| `namespace` | none | xTB namespace. |
| `strict` | none | Pass xTB `--strict`. |
| `copy_input` | `copy` | Pass xTB `--copy`. |
| `no_restart` | `norestart` | Pass xTB `--norestart`. |

### `[orca]`

| Key | Aliases | Meaning |
| --- | --- | --- |
| `bin` | `orca_bin` | ORCA executable. |
| `setup` | `before_run` | Shell snippet executed before ORCA, useful for `ORCA_HOME`, `PATH`, and `LD_LIBRARY_PATH`. |
| `input` | `input_name`, `input_file` | Generated ORCA input filename. |
| `template` | `template_file`, `input_template` | External ORCA `.inp` template; supports `{charge}`, `{multiplicity}`, `{input_xyz}`, `{coordinates}`, and `{pal}`. |
| `keywords` | `simple_input` | ORCA simple input line. |
| `blocks` | `extra_blocks` | Extra ORCA blocks. |
| `pal` | `nprocs`, `parallel` | ORCA `%pal` nprocs; advanced override, most users should use `[resources].cores_per_job` instead. |

### `[gaussian]`

| Key | Aliases | Meaning |
| --- | --- | --- |
| `bin` | `gaussian_bin` | Gaussian executable. |
| `setup` | `before_run` | Shell snippet executed before Gaussian, commonly used to source `g16.profile`. |
| `input` | `input_name`, `input_file`, `gjf` | Generated Gaussian input filename. |
| `template` | `template_file`, `input_template` | External Gaussian `.gjf` template; supports `{charge}`, `{multiplicity}`, `{coordinates}`, `{mem}`, `{nproc}`, `{nprocshared}`, and `{chk}`. |
| `route` | `keywords` | Gaussian route section. |
| `title` | none | Gaussian title section. |
| `link0` | `link0_lines` | Extra Link 0 lines. |
| `extra_sections` | `extra_section`, `sections` | Extra sections after coordinates. |
| `mem` | `memory` | `%Mem`. |
| `nprocshared` | `nproc`, `parallel`, `threads` | `%NProcShared`/`%NProc`; advanced override, most users should use `[resources].cores_per_job` instead. |
| `chk` | `checkpoint` | `%Chk`; use `none` or empty string to disable. |
| `no_chk` | `no_checkpoint` | Disable `%Chk` when true. |

### `[mopac]`

| Key | Aliases | Meaning |
| --- | --- | --- |
| `bin` | `mopac_bin` | MOPAC executable. |
| `setup` | `before_run` | Shell snippet executed before MOPAC. |
| `input` | `input_name`, `input_file`, `mop` | Generated MOPAC input filename. |
| `keywords` | `keyword_line` | MOPAC keyword line. |
| `title` | `comment` | MOPAC title/comment line. |
| `extra_lines` | `extra_section`, `extra_sections` | Extra lines after coordinates. |

### `[openbabel]`

| Key | Aliases | Meaning |
| --- | --- | --- |
| `bin` | `obabel_bin`, `openbabel_bin` | Open Babel executable. |
| `setup` | `before_run` | Shell snippet executed before Open Babel. |
| `args` | `obabel_args` | Raw Open Babel args appended last. |
| `gen3d` | none | Pass `--gen3d`. |
| `add_hydrogens` | `hydrogens`, `h` | Pass `-h`. |
| `delete_hydrogens` | `delete_h`, `d` | Pass `-d`. |
| `minimize` | `minimise` | Pass `--minimize`. |
| `ff` | `forcefield`, `force_field` | Force field. |
| `steps` | none | Minimization steps. |
| `crit` | `criterion` | Minimization criterion. |
| `sd` | `steepest_descent` | Use steepest descent. |
| `newton` | `newton2num` | Use Newton2Num. |
| `log` | none | Print minimization log. |

### `[maple]`

`[maple]` configures `run --backend maple`.

| Key | Aliases | Meaning |
| --- | --- | --- |
| `bin` | `maple_bin` | MAPLE executable or wrapper command. |
| `setup` | `before_run` | Shell snippet executed before MAPLE, useful for module loads, conda/venv activation, or GPU environment variables. |
| `input` | `input_name`, `input_file`, `inp` | Generated MAPLE input filename. |
| `model` | none | `#model` header. |
| `task` | `job`, `run_type` | MAPLE task: `sp`, `opt`, or `freq`; TS/IRC/scan are not supported. |
| `device` | none | Optional `#device` header. |
| `opt_method` | `method` | MAPLE optimization `method` parameter. |
| `opt_level` | `level` | MAPLE optimization convergence `level` parameter. |
| `opt_max_iter` | `max_iter`, `cycles` | MAPLE optimization `max_iter` parameter. |
| `args` | `maple_args` | Raw MAPLE CLI args appended after the input file. |

### `[ase]`

`[ase]` is shared by `run --backend ase` and `sample --engine ase-md`.

| Key | Aliases | Meaning |
| --- | --- | --- |
| `python` | `python_bin`, `ase_python` | Python/shell command. |
| `setup` | `before_run` | Shell snippet executed before the ASE bridge or ASE-MD command, useful for conda/venv activation. |
| `script` | `runner`, `bridge` | ASE script path. |
| `result` | `result_xyz`, `output` | Run bridge result XYZ. |
| `energy_regex` | none | Run bridge energy regex. |
| `energy_unit` | `energy_units`, `unit` | Run bridge energy unit. |
| `args` | `sample_args`, `ase_args` | ASE-MD sample args. |
| `sample_output` | `sampled_output`, `ase_sample_output` | ASE-MD sample output. |
| `sample_temperature` | `sample_temperature_k`, `temperature`, `temperature_k` | ASE-MD temperature metadata/env value. |
| `sample_timestep` | `sample_timestep_fs`, `timestep`, `timestep_fs` | ASE-MD timestep metadata/env value. |
| `sample_friction` | `friction`, `thermostat_friction`, `langevin_friction` | ASE-MD friction metadata/env value. |
| `sample_model` | `model`, `model_label`, `calculator` | ASE-MD model/calculator label. |
| `sample_seed` | `seed`, `random_seed`, `rng_seed` | ASE-MD random seed. |
| `sample_device` | `device`, `accelerator`, `backend_device` | ASE-MD device label. |

### `[ase_sample]`

`[ase_sample]` overrides ASE-MD sampling only.

| Key | Aliases | Meaning |
| --- | --- | --- |
| `python` | `python_bin`, `ase_python` | Python/shell command. |
| `setup` | `before_run` | Shell snippet used only for ASE-MD sampling; appended after `[ase].setup`. |
| `script` | `runner`, `bridge` | ASE sampling script. |
| `output` | `sample_output`, `sampled_output`, `result` | ASE-MD sample output. |
| `args` | `ase_args` | ASE-MD sample args. |
| `temperature` | `temperature_k`, `sample_temperature`, `sample_temperature_k` | ASE-MD temperature metadata/env value. |
| `timestep` | `timestep_fs`, `sample_timestep`, `sample_timestep_fs` | ASE-MD timestep metadata/env value. |
| `friction` | `thermostat_friction`, `langevin_friction`, `sample_friction` | ASE-MD friction metadata/env value. |
| `model` | `model_label`, `calculator`, `sample_model` | ASE-MD model/calculator label. |
| `seed` | `random_seed`, `rng_seed`, `sample_seed` | ASE-MD random seed. |
| `device` | `accelerator`, `backend_device`, `sample_device` | ASE-MD device label. |

## CLI Precedence

Config is loaded first, then command-line options are applied. The config file
is the reproducible state; CLI overrides are best reserved for one-off
experiments, smoke tests, debugging, or server resource differences. For
example:

```bash
sayukiclus workflow --config sayuki.toml --xtb-gfn 1 --jobs 16
```

This keeps the config file reusable while allowing quick experiment-specific
overrides. Once an override becomes part of the intended workflow, write it
back into the stage's TOML file.

## Path Rules

- Main input/output paths can be relative or absolute.
- Generated input filenames for backend frame directories must be relative and
  cannot contain `..`.
- CREST input and constraint files are copied into the sample work directory.
- ASE bridge scripts are copied into frame or sample work directories.
