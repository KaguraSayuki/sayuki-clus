# Candidate Generation

Candidate generation creates plausible starting structures before expensive
chemistry. It is not an optimizer and it is not an energy model. Its job is to
make deterministic, inspectable seeds for later `run`, `sample`, or `isostat`
stages.

Related pages: [Production Workflows](Production-Workflows), [Isostat](Isostat),
[Backends](Backends).

## Design Goal

The design goal is controlled diversity:

- cover meaningful starting-structure space;
- avoid obvious collisions;
- avoid handing repeated copies to expensive backends;
- record enough metadata to reproduce and audit the generation.

Generated candidates are hypotheses, not final structures. The chemical
question belongs to xTB, CREST, ORCA, Gaussian, MAPLE, ASE, or another backend.

## `seed torsion`: Torsion Seeds

`seed torsion` is the production-friendly form of `generate gentor`. It is for
molecules whose conformer diversity is mostly
torsional. It starts from one supported coordinate frame and rotates selected
central bonds. The input can be XYZ, a Gaussian/GaussView `.gjf`, or an ORCA
`.inp` file with inline `* xyz charge multiplicity` coordinates.

Algorithm:

1. Read exactly one input frame.
2. Resolve explicit 1-based torsions and/or automatic torsions.
3. Infer a lightweight bond graph from geometry.
4. Skip ring bonds; in `chemical` rotor mode also skip short, acyl-hetero,
   conjugated, biaryl, aromatic-boundary, metal-ligand, and metal-bound donor
   central bonds.
5. Choose the rotating side from the bond graph.
6. Draw deterministic angle bins from `--angle-step` and `--seed`.
7. Reject duplicate angle signatures, close contacts, and optional
   distance-fingerprint duplicates.
8. Write `traj.xyz`, XYZ comment metadata, and an optional report.

Config-first production example:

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
```

```bash
sayukiclus seed torsion --config gentor.toml
```

Use `rotor_mode = "rdkit-like"` when you want native RDKit-style endpoint
filtering without adding Python to the workflow. Use
`rotor_mode = "rdkit-strict"` when you want a closer native approximation of
RDKit strict rotatable-bond exclusions for amide-like bonds, trihalomethyl
caps, and tert-butyl caps. RDKit is BSD-3-Clause open source, but this path
remains a Rust coordinate-graph implementation rather than a full SMARTS
engine.

RDKit/SMARTS perception is an optional external bridge. For example:

```bash
python examples/rdkit_gentor_torsions.py molecule.sdf \
  --coordinate-input molecule.gjf \
  -o rdkit-torsions.txt
sayukiclus seed torsion -i molecule.gjf --torsion-file rdkit-torsions.txt
```

Use `sayukiclus doctor --no-plan --rdkit` to preflight the default Python
environment, or pass `--rdkit-python /path/to/python` for a Conda/virtualenv
environment.

The bridge file uses the same one-based `A-B-C-D` labels as `--torsion`, so
atom order must match the coordinate file used by SayukiClus.
`--coordinate-input` makes the helper compare the RDKit molecule's element
order against the SayukiClus coordinate input before writing the torsion file.

Use explicit `--torsion A-B-C-D` entries when the chemistry is important and
known. Use `--auto-torsions --rotor-mode rdkit-like` when terminal endpoint
filtering matters, `--auto-torsions --rotor-mode rdkit-strict` when RDKit
strict-style caps matter, or `--auto-torsions --rotor-mode chemical` for a
more conservative first pass over ordinary rotatable bonds.

## Reading A `gentor` Report

The report is a pre-backend audit:

| Field | Meaning |
| --- | --- |
| `torsions` | Which central bonds and terminal atoms were used. |
| `auto_rotor_decisions` | Every automatic central-bond candidate, accepted/rejected state, reason label, and selected torsion when available. |
| `attempts` | How many candidate angle sets were tried. |
| `rejected_collision` | Candidates rejected by close contacts. |
| `rejected_duplicate` | Repeated angle signatures. |
| `rejected_geometry_duplicate` | Candidates pruned by distance-fingerprint deduplication. |
| `angles_deg` | The accepted torsion angles for each output frame. |

If chemical rotor mode or include/exclude rules reject every automatic
candidate and `--report` is enabled, `gentor` writes a zero-frame diagnostic
report before it fails. The error message also summarizes the rejected labels,
for example `chemical-acyl-hetero-bond=1`.

High duplicate counts usually mean `--count` is too high for the grid. High
collision counts mean the selected rotors or starting geometry need attention.
High geometry-duplicate counts mean `--dedup-thresh` may be too strict for the
system.

When strict `genmer` constraints reject every attempt and `--report` is set,
the command still writes a zero-frame diagnostic report. This is usually the
fastest way to see whether the dominant problem is collision, host/guest
distance, pair windows, region occupancy, quota, or deduplication.

## `seed assemble`: Rigid-Fragment Assembly

`seed assemble` is the production-friendly form of `generate genmer`. It is for
clusters, multimers, host-guest systems, and surface or scaffold placement. It
treats each fragment as a rigid body and places copies by deterministic random
rotations and translations.

Algorithm:

1. Read one or more single-frame fragment files in XYZ, Gaussian/GaussView, or
   inline ORCA input format.
2. Expand fragment types by copy counts.
3. Keep selected hosts or scaffolds fixed.
4. Choose a placement center from the origin, explicit center, or fixed-host
   centroid.
5. Place non-fixed fragments inside a box or shell.
6. Reject global inter-fragment collisions.
7. Apply host/guest, pair-distance, region, axis, plane, quota, and occupancy
   rules.
8. Deduplicate accepted assemblies.
9. Write `traj.xyz`, provenance, diagnostics, adaptive hints, and a report.

Placement presets are readable shortcuts over the same controls. `cluster`
uses a spherical cluster shell, `host-guest` defaults the first single-copy
fragment to a fixed host and adds loose host-contact limits, and `surface`
adds a positive-side `0,0,1` plane for surface-like starts. Explicit settings
override preset defaults.

Config-first host/guest example:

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
```

```bash
sayukiclus seed assemble --config genmer-host-guest.toml
```

## Deduplication Modes

| Mode | Meaning |
| --- | --- |
| `distance` | Global sorted atom-distance fingerprint. |
| `fragment` | Distances grouped by fragment-type pairs. |
| `centroid` | Fragment-centroid topology, ignoring rigid-fragment orientation. |
| `symmetry` | Copy-pair signatures grouped by type or user labels. |

Choose `centroid` when rigid-fragment orientation should not create a distinct
seed. Choose `symmetry` when equivalent copies or declared region labels should
be treated as exchangeable.

## Host/Guest And Region Logic

`genmer` is best understood as rigid fragments plus geometric language. It does
not dock or rank binding energies. Instead, it lets the user state what should
be geometrically plausible before optimization:

- fixed hosts or scaffolds;
- shell placement around a center;
- atom-distance or centroid-distance contact windows;
- pair-specific distance windows;
- region centers;
- axis and plane filters;
- occupancy requirements;
- accepted-frame quotas.

Start loose and inspect the report. Collision rejection points to box, shell,
copy-count, or minimum-distance problems. Host/guest rejection points to pocket
or region definitions. Pair-window rejection points to incompatible fragment
pair geometry. Duplicate rejection points to the selected dedup mode or
threshold.

For hosts with several equivalent pockets, describe those pockets explicitly.
The example below keeps the host fixed, accepts guests in either of two pocket
regions, treats the two pockets as equivalent sites, and tells symmetry
deduplication that fragment types 2 and 3 are equivalent guest identities:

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

## Current Limits

`gentor` and `genmer` are reproducible initial-seed generators. They do not
replace CREST sampling, docking, graph isomorphism, SMARTS/RDKit-level chemical
perception, or energy ranking. Those remain future or external-tool concerns.
