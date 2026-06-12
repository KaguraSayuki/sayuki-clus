# Core Concepts

SayukiClus is intentionally small in scientific scope: it coordinates external
programs instead of replacing them. This page explains the model behind the
short production commands.

Related pages: [Quick Start](Quick-Start), [Backends](Backends), [Failure Recovery](Failure-Recovery).

## Scientific Layer Versus Workflow Layer

External programs own the scientific model:

- Gaussian and ORCA own methods, basis sets, SCF behavior, geometry
  optimization, frequency calculations, and native input syntax.
- CREST owns conformer or rotamer sampling.
- xTB, MOPAC, Open Babel, ASE, and MAPLE own their program-specific physics and
  output conventions.

SayukiClus owns the workflow layer:

- project layout;
- stage order;
- input and output paths;
- resources and scheduler state;
- frame execution and collection;
- provenance labels;
- ensemble filtering.

This boundary is why Gaussian route sections stay in `.gjf`, ORCA blocks stay
in `.inp`, CREST settings stay in CREST TOML, and SayukiClus TOML describes
how stages are connected.

## Projects And Stages

A project is a directory containing input files, stage task files, native
templates, logs, and outputs.

A stage is one named workflow step. Common stages include:

| Stage | Purpose |
| --- | --- |
| `crest` | CREST sampling and population cleanup. |
| `crest-xtb` | Fast quick-template prescreen. |
| `gaussian-optfreq` | Gaussian optimization and frequency calculation. |
| `orca-final-sp` | ORCA high-level single points on Gaussian geometries. |
| `final` | Thermochemistry combination and final cleanup. |

The project index, `sayuki.project.toml`, names stages and points to their task
files. A task file describes one SayukiClus operation, such as a `workflow`
stage, a sampling stage, or final `isostat` cleanup.

## Stable Files

SayukiClus keeps a small set of stable filenames so stages can be chained and
audited:

| File | Role |
| --- | --- |
| `input.xyz` | Canonical single-structure work file inside sampling/frame directories; user task inputs may be `.xyz`, `.gjf`, or inline ORCA `.inp`. |
| `traj.xyz` | Candidate structures for per-frame calculations. |
| `sampled.xyz` | Ensemble collected from sampling. |
| `isomers.xyz` | Optimized or evaluated ensemble. |
| `cluster.xyz` | Filtered and sorted representative ensemble. |
| `.sayukiclus/` | Work directories, logs, manifests, status files, and scheduler state. |

Output paths under `outputs/` make production projects easier to inspect and
archive.

## Frames And Provenance

A frame is one structure in a multi-frame XYZ. SayukiClus keeps frame
independence as a core invariant: each frame can be run, retried, collected,
and inspected separately.

XYZ comment lines carry provenance. Typical labels include:

- electronic or free-energy keys such as `E=` and `G=`;
- `source_frame=...` for alignment across stages;
- thermochemistry metadata such as standard-state corrections;
- sampling or generator metadata.

This lightweight metadata layer lets later stages align structures without a
database.

## Resources

User-facing resources start from `[resources]`:

```toml
[resources]
jobs = 8
cores_per_job = 4
max_queue_jobs = 16
memory_per_job = "8G"
walltime = "02:00:00"
```

Backend-specific resource sections override the global defaults:

```toml
[resources.gaussian]
jobs = 2
cores_per_job = 8
memory_per_job = "24G"
walltime = "12:00:00"
```

SayukiClus maps this intent onto local concurrency, backend parallelism, and
Slurm/PBS resources. In scheduler pool mode, `jobs` is the number of active
frame workers inside one allocation, and `cores_per_job` is the CPU budget per
frame. If a backend-native key conflicts with `[resources]`, SayukiClus reports
a config error instead of silently choosing one.

## Command Layers

Production commands are short because they operate project state:

| Command | Role |
| --- | --- |
| `new` | Create a production project. |
| `check` | Validate project or task inputs before running. |
| `status` | List stages or frame status. |
| `plan` | Print a dry-run plan. |
| `go` | Run a local stage or single task. |
| `submit` | Submit a scheduler-backed stage. |
| `collect` | Collect completed scheduler work. |
| `stop` | Request cancellation for selected running or pending frames. |
| `retry` | Re-run failed frames. |
| `archive` | Move failed/cancelled/lost frame sandboxes aside. |
| `clean` | Remove selected frame sandboxes after preview. |
| `final` | Run the standard final free-energy cleanup chain. |

Lower-level and building-block commands such as `workflow`, `run`, `sample`,
`isostat`, `thermo`, `seed` / `generate`, `project`, and `stage` remain
available for debugging, custom automation, and tests.
