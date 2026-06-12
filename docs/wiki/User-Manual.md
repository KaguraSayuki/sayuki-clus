# SayukiClus User Manual

SayukiClus is a workflow coordinator for conformer and cluster calculations.
It does not try to replace xTB, CREST, ORCA, Gaussian, MOPAC, Open Babel, ASE,
MAPLE, or Shermo. Instead, it gives those programs a reproducible operating
system: project stages, stable files, resource planning, scheduler submission,
result collection, provenance labels, and final ensemble cleanup.

This page is the English primary wiki manual. The Chinese wiki page is a
translation. The canonical versioned manual lives in the repository:

https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/manual.en.md

For the split wiki pages, start here:

| Topic | Page |
| --- | --- |
| First run | [Quick Start](Quick-Start) |
| Project model | [Core Concepts](Core-Concepts) |
| Production routes | [Production Workflows](Production-Workflows) |
| `gentor` and `genmer` | [Candidate Generation](Candidate-Generation) |
| Ensemble cleanup | [Isostat](Isostat) |
| External programs | [Backends](Backends) |
| Failed jobs | [Failure Recovery](Failure-Recovery) |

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
cp /path/to/molecule.gjf .
$EDITOR stages/00-crest.toml   # set input = "molecule.gjf"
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
cp /path/to/molecule.gjf .
$EDITOR tasks/quick.toml       # set input = "molecule.gjf"
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

Initial coordinate input can be an XYZ file, a Gaussian/GaussView input file
(`.gjf`), or an ORCA input file (`.inp`) with an inline `* xyz charge
multiplicity` coordinate block. Config-first commands such as `check`, `plan`,
`go`, `workflow --config`, and `run`/`sample`/`generate --config` can also find
top-level coordinate candidates and write the selected `input` path back into
the task TOML. The backend work directories still receive a canonical
`input.xyz`, so external programs and schedulers do not each need their own
file-format branch.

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
| `input.xyz` | Canonical work-file name inside generated jobs; user task inputs may be `.xyz`, `.gjf`, or inline ORCA `.inp`. |
| `traj.xyz` | Candidate structures for per-frame runs. |
| `sampled.xyz` | Ensemble collected from sampling. |
| `isomers.xyz` | Optimized or evaluated ensemble. |
| `cluster.xyz` | Final filtered and sorted ensemble. |
| `.sayukiclus/` | Work directories, logs, manifests, and scheduler state. |

## 4. How The Main Features Work

### Candidate Generation

Candidate generation creates plausible starting structures before expensive
chemistry. It is not an energy model and it does not optimize structures. The
design goal is controlled diversity: enough structures to explore relevant
space, but not so many obvious collisions and duplicates that the next stage
wastes time.

This separation is intentional. A generator makes reproducible hypotheses
about useful starting structures. It should be deterministic, inspectable, and
cheap to reject. The chemical question, whether a candidate is a real minimum,
belongs to later xTB, CREST, ORCA, Gaussian, MAPLE, ASE, or other backend
stages.

`seed torsion` prepares torsion-based candidates. It is the
production-friendly spelling of `generate gentor`, which remains accepted for
older scripts. Its algorithm is:

1. Read one input frame.
2. Resolve explicit 1-based torsions and/or automatic torsions.
3. Infer a lightweight bond graph from geometry.
4. Skip ring bonds. In `rdkit-like` rotor mode, also require heavy-atom
   continuation on both sides of the central bond. In `rdkit-strict` rotor
   mode, also approximate RDKit strict exclusions for amide-like bonds,
   trihalomethyl caps, and tert-butyl caps. In `chemical` rotor mode, also
   skip short, acyl-hetero, conjugated, biaryl, aromatic-boundary,
   metal-ligand, and metal-bound donor central bonds.
5. Rotate the side selected by the torsion definition and bond graph.
6. Draw deterministic angle bins from `--angle-step` and `--seed`.
7. Reject duplicate angle signatures, collisions, and optional distance
   fingerprint duplicates.
8. Write `traj.xyz` plus generator metadata and an optional report.

Config-first example:

```toml
[gentor]
input = "molecule.gjf"
output = "traj.xyz"
auto_torsions = true
rotor_mode = "chemical"
count = 24
seed = 1
dedup_thresh = 0.05
report = "outputs/gentor-report.txt"
```

```bash
sayukiclus seed torsion --config gentor.toml
```

Use explicit torsions when the chemically important rotors are known. Use
`--auto-torsions --rotor-mode rdkit-like` when endpoint filtering is enough,
`--auto-torsions --rotor-mode rdkit-strict` when RDKit strict-style cap
exclusions matter, and `--auto-torsions --rotor-mode chemical` when you want a
more conservative first pass over ordinary rotatable bonds. The native RDKit
modes are Rust coordinate-graph approximations; full SMARTS-level perception
can still be supplied through an external torsion file.

The `gentor` report should be read before launching a large backend run. Many
`rejected_duplicate` attempts mean the requested count is too high for the
available angle grid. Many `rejected_collision` attempts mean the selected
rotors or starting geometry create close contacts. Many
`rejected_geometry_duplicate` attempts mean the distance-fingerprint dedup
threshold is pruning candidates aggressively.

`seed assemble` assembles rigid fragments into clusters or host-guest starting
structures. It is the production-friendly spelling of `generate genmer`, which
remains accepted for older scripts. Its algorithm is:

1. Read single-frame fragment files in XYZ, Gaussian/GaussView, or inline ORCA input format.
2. Expand fragment types by copy counts.
3. Keep selected hosts or scaffolds fixed.
4. Place non-fixed fragments by deterministic random rigid rotations and
   translations.
5. Reject global collisions.
6. Apply host/guest nearest-distance, centroid, region, axis, and plane rules.
7. Apply fragment-pair distance windows, occupancy requirements, and quotas.
8. Deduplicate accepted assemblies.
9. Write `traj.xyz`, provenance, diagnostics, adaptive hints, and a report.

Config-first example:

```toml
[genmer]
fragments = ["host.xyz", "guest.xyz"]
copies = [1, 4]
placement_preset = "host-guest"
box_size = 12.0
count = 50
seed = 1
output = "traj.xyz"
report = "outputs/genmer-report.txt"
```

```bash
sayukiclus seed assemble --config genmer-host-guest.toml
```

Deduplication modes define what "same assembly" means:

| Mode | Meaning |
| --- | --- |
| `distance` | Global sorted atom-distance fingerprint. |
| `fragment` | Distances grouped by fragment-type pairs. |
| `centroid` | Fragment-centroid topology, ignoring rigid-fragment orientation. |
| `symmetry` | Copy-pair signatures grouped by type or user labels. |

`genmer` is best understood as rigid fragments plus geometric language. It
does not do docking and it does not rank binding energies. Instead, it lets the
user describe what should be geometrically plausible before optimization:
fixed hosts, shells, contact windows, pair windows, region centers, axis or
plane restrictions, occupancy requirements, and quotas.

The report explains why attempts failed. Collision rejection points to a box,
shell, copy-count, or minimum-distance problem. Host/guest rejection points to
pocket or region definitions. Pair-window rejection points to incompatible
fragment-pair geometry. Duplicate rejection points to the selected dedup mode
or threshold. For strict region jobs, `--allow-partial` can preserve a useful
non-empty set instead of discarding all accepted structures when max attempts
are exhausted.

The generators are intentionally lighter than SMARTS/RDKit-level chemistry or
full graph isomorphism. Their purpose is deterministic seed preparation, not
complete chemical perception or energy ranking.

### Sampling

`sample` starts from one structure and asks CREST or an ASE-MD script to create
an ensemble. This differs from `run`, which starts from an existing multi-frame
XYZ and evaluates each frame independently.

### Per-Frame Runs

`run` splits `traj.xyz` into independent frame directories. Each frame gets an
`input.xyz`, a backend command, a `run.log`, a status file, and optionally a
collected energy. Frame independence is what makes local parallelism,
Slurm/PBS array mode, Slurm/PBS pool mode, resume, retry, stop, and append safe.

### Isostat

`isostat` is the CREGEN-like cleanup step. It does not optimize structures and
does not compute energies. It reduces a labeled multi-frame XYZ into a smaller
ranked ensemble while preserving a report of why frames were kept, merged, or
removed.

Its central design is energy plus geometry. Energy alone would merge unrelated
conformers with similar energies. Geometry alone would keep redundant
high-energy structures. SayukiClus sorts by energy, chooses the lowest-energy
member encountered as each cluster representative, and merges another frame
only when the energy and structural tests both pass.

The default structural test is a sorted interatomic-distance fingerprint. It is
fast, translation/rotation invariant, and suitable as a first CREGEN-like
geometry filter. It is not full graph isomorphism. Add RMSD when mirror-image
or close-fingerprint cases matter, add topology filtering when failed
optimizations may dissociate or rearrange bonds, and use `--subrmsd-atoms`
when only part of a surface-bound or constrained system should define duplicate
geometry.

The algorithm is:

1. Read frames and resolve the energy key. The default prefers thermochemistry
   keys such as `G` when present; users can force `E` or `G`.
2. Sort frames by energy.
3. Optionally remove frames outside an energy window.
4. Optionally remove frames with a different inferred topology from a
   reference.
5. Build sorted distance fingerprints for full structures or selected atoms.
6. Merge frames only when both energy and geometry thresholds match.
7. Optionally require RMSD and/or rotational-constant similarity.
8. Compute Boltzmann weights and optionally filter small populations.
9. Optionally keep only top clusters.
10. Optionally add report-only PCA or dihedral family labels.

Common examples:

```bash
sayukiclus isostat \
  -i isomers.xtb.xyz \
  -o cluster.xtb.xyz \
  --mode cregen \
  --energy-key E \
  --energy-window 6.0 \
  --rmsd-thresh 0.25 \
  --report isostat.xtb.txt

sayukiclus isostat \
  -i outputs/isomers.final-free-energy.xyz \
  -o outputs/cluster.final-free-energy.xyz \
  --energy-key G \
  --report outputs/isostat.final-free-energy.txt
```

Use `--subrmsd-atoms` for surface-bound or constrained systems where only part
of the molecule should define duplicate geometry. Use topology filtering when
optimization may dissociate or rearrange structures. Use Boltzmann filtering
only after the energy model is reliable enough for population interpretation.

Read the `isostat` report as the audit trail. It records frame counts,
thresholds, selected and observed energy keys, topology settings, population
filtering, cluster representatives, source frames, member frames, member
energies, Boltzmann weights, and optional PCA or dihedral labels. For final
free-energy workflows, this is where you confirm that `G` labels were present
and actually used instead of lower-level electronic energies.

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
sayukiclus status
sayukiclus status <stage>
sayukiclus collect <stage>
```

The project-level `status` table joins the project stage list, recorded
Slurm/PBS job id, best-effort queue state, local frame status, output
existence, and a suggested next action. Use `sayukiclus status --no-query`
when queue commands are unavailable or slow; it still reads local
`manifest.json` and `status.json` files.

For a stuck running frame:

```bash
sayukiclus stop <stage> --frame 12
```

For failed frames:

```bash
sayukiclus retry <stage>
sayukiclus collect <stage>
```

If the same frame fails repeatedly, inspect
`.sayukiclus/.../frame_XXXXXX/run.log` and the generated native input file.
