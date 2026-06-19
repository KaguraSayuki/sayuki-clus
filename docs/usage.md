# CLI Usage

This page is kept as supplemental examples. The maintained user-facing entry
points are [User Guide](user-guide.en.md), [Configuration](config.en.md),
[CLI Reference](cli-reference.en.md), and their Chinese counterparts.

This page keeps older command examples out of the README. New projects should
prefer `sayukiclus workflow --config sayuki.toml --dry-run` and use long CLI
forms as temporary overrides or debugging aids.

When developing from source, use `cargo run --` before the command name:

```bash
cargo run -- isostat -i examples/isomers.xyz -o /tmp/cluster.xyz
```

For an installed release binary, use `sayukiclus` directly.

## Defaults

- Input trajectory for frame jobs: `traj.xyz`
- Optimized ensemble: `isomers.xyz`
- Clustered output: `cluster.xyz`
- Work root: `.sayukiclus/`
- Geometry threshold: `0.1 Angstrom`
- Energy threshold: `0.25 kcal/mol`
- Temperature: `298.15 K`

## generate

Generate a reproducible torsion seed ensemble before frame jobs:

```toml
[gentor]
input = "molecule.gjf"
output = "traj.xyz"
auto_torsions = true
rotor_mode = "chemical"  # simple, rdkit-like, rdkit-strict, or chemical
count = 24
seed = 1
dedup_thresh = 0.05
report = "outputs/gentor-report.txt"
angle_table = "outputs/gentor-angles.tsv"
rotor_audit = "outputs/gentor-rotors.tsv"
```

```bash
sayukiclus seed torsion --config gentor.toml
```

`seed torsion` also accepts explicit 1-based torsion lists such as
`--torsion 1-2-3-4`. It writes `traj.xyz` for `run` or
`workflow --source run`; `--dedup-thresh` can reject obvious distance-fingerprint
duplicates before expensive optimization. `--rotor-mode rdkit-like` adds native
RDKit-style heavy-endpoint filtering without Python; `--rotor-mode
rdkit-strict` adds native approximations of RDKit strict amide-like,
trihalomethyl, and tert-butyl exclusions; `--rotor-mode chemical` skips short,
acyl-hetero, conjugated, metal, and aromatic-boundary central bonds during
automatic torsion detection. Auto torsion filters can include/exclude central bonds directly, or
central bonds that match light element patterns such as `C-N` / `C-*`, or
central bonds that touch selected atoms. `--rotor-audit` exports every
automatic central-bond decision as TSV for spreadsheet inspection without
changing generation behavior. `seed assemble` can assemble first
rigid-fragment cluster seeds; `generate gentor` and `generate genmer` remain
accepted compatibility spellings:

```toml
[genmer]
fragments = ["water.xyz"]
copies = [6]
placement_preset = "cluster"
output = "traj.xyz"
count = 24
seed = 1
dedup_thresh = 0.05
report = "outputs/genmer-report.txt"
assembly_table = "outputs/genmer-assemblies.tsv"
rejection_audit = "outputs/genmer-rejections.tsv"
```

```bash
sayukiclus seed assemble --config genmer-cluster.toml
```

Complex coordination / complete SMARTS-level aromatic and rotor edge cases, and
full graph-isomorphism assembly deduplication are still separate future work.
`--dedup-mode shape` now provides a native element-aware grouped-distance
fingerprint for `genmer` when atom order and copy exchange should be ignored
but heteroatom placement should remain visible. Genmer reports now include
first host/guest region diagnostics for nearest-distance, centroid-distance,
axis, and plane-side rules. For host/guest
or pair/quota/dedup bottlenecks, failed attempts and reports include adaptive
attempt hints that point at likely controls to loosen. For host/guest or other
selected fragment pairs, `genmer` can already keep one or more single-copy fragments
fixed, use an explicit placement center, place guests in a centroid shell,
select which fixed hosts and non-fixed guests participate in host/guest rules,
add repeated `--host-guest-center X,Y,Z` points for multi-center centroid
regions, add `--host-guest-region X,Y,Z:A-B` for center-specific pocket
windows, add first axis/plane filters for coarse half-space or channel-like
regions, and constrain nearest atom-atom or centroid distances, including
repeated host/guest atom-contact, host/guest centroid, and pair windows for
discrete multi-region rules. `--host-guest-region-label I:LABEL` can mark
explicit regions as equivalent binding sites for `--dedup-mode symmetry` and
`--dedup-mode shape`.
`--host-guest-region-requirement KEY=N` can require per-candidate occupancy of
a declared region or site key.
`--acceptance-quota KEY=N` can cap accepted frames for `all`, fragment, or
region/site keys to keep one easy class from filling the whole output.
`--allow-partial` can keep a non-empty accepted subset when strict constraints
exhaust the attempt budget.
`--fragment-label I:LABEL` can make user-declared
equivalent fragment types share a dedup identity. `--dedup-mode centroid`
compares fragment-centroid topology when rigid-fragment orientation should not
create a distinct seed, `--dedup-mode symmetry` compares per-copy atom-distance
signatures when atom order and copy exchange should be ignored but orientation
should still matter, and `--dedup-mode shape` adds element-pair grouping to keep
heteroatom placement distinct without importing RDKit.
Genmer reports and failed-attempt errors include first rejection diagnostics
for host/guest, pair min/max/window, quota, collision, and duplicate filters.
When duplicate filtering dominates, inspect the `duplicate_matches` section:
start with `duplicate_match_summary` to see which accepted frame absorbs most
duplicates, then read `duplicate_matches` for rejected attempt, matched accepted
frame, RMS delta, threshold, mode, and fingerprint length examples. Add
`--dedup-audit duplicates.tsv` or `[genmer].dedup_audit` when you need the full
duplicate-match stream as TSV for a large strict job.
Add `--assembly-table assemblies.tsv` or `[genmer].assembly_table` when a script
or notebook needs the accepted frame, source attempt, and atom count as TSV.
Add `--rejection-audit rejections.tsv` or `[genmer].rejection_audit` when strict
constraints need an attempt-level TSV of every rejected candidate category and
reason.

## isostat

Deduplicate and sort optimized structures:

```bash
sayukiclus isostat
sayukiclus isostat -i isomers.xyz -o cluster.xyz
sayukiclus isostat --mode cregen
sayukiclus isostat --geom-thresh 0.1 --energy-thresh 0.25 -T 298.15
```

Useful CREGEN-like filters:

```bash
sayukiclus isostat \
  --energy-window 6.0 \
  --rmsd-thresh 0.25 \
  --rot-thresh 0.01 \
  --boltzmann-thresh 0.01 \
  --topology-check filter \
  --report isostat-report.txt
```

Reference topology and atom-subset comparison:

```bash
sayukiclus isostat --mode cregen --topology-reference input.xyz
sayukiclus isostat --subrmsd-atoms 2-30,45 --rmsd-thresh 0.25
```

Lightweight PCA report:

```bash
sayukiclus isostat --pca --pccap 2 --pcaex 1-5 --report isostat-report.txt
sayukiclus isostat --dihedral-pca 1-2-3-4 --kmeans 3 --report isostat-report.txt
```

`isostat` reads multi-frame XYZ comments such as `E=-40.0`,
`Energy = -40.0 a.u.`, or `0 1 E=-40.0`. It writes cluster representatives in
ascending energy order and includes Boltzmann weights in output comments.

## run

Run a generic per-frame command and collect `isomers.xyz`:

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --command "cp input.xyz result.xyz && echo E=-1.0" \
  --result-xyz result.xyz \
  --energy-regex 'E=([-+0-9.]+)' \
  --jobs 4
```

Command templates can use `{input}`, `{output}`, `{index}`, `{frame}`,
`{workdir}`, `{charge}`, `{multiplicity}`, `{mult}`, and `{uhf}`. Charge and
multiplicity are read from XYZ comments such as `0 1`; override them with
`--charge`, `--multiplicity`, or `--uhf` when needed.

The runner splits `traj.xyz` into `.sayukiclus/run-*/frame_XXXXXX/`, executes
the command in each frame directory, and collects the requested result XYZ.
Use `--workdir` for a stable run directory and `--resume` to reuse completed
frames.

## sample

Run an external CREST-style sampling stage:

```bash
sayukiclus sample \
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

The default collection target is `crest_conformers.xyz`. Use
`--collect rotamers` for `crest_rotamers.xyz` or `--collect both` to
concatenate both files and write optional split outputs.

`--crest-input` copies a CREST 3 TOML input file into the sample work directory
and passes it to CREST. `--crest-cinp` copies a CREST/xTB constraint file and
passes it with `--cinp`. SayukiClus can also append generated xTB-style helper
blocks:

```bash
sayukiclus sample --engine crest \
  --crest-constrain-atoms 1-12 \
  --crest-force-constant 0.5 \
  --crest-wall auto \
  --crest-cma
```

Run a user-provided ASE/MD sampler instead:

```bash
sayukiclus sample \
  -i input.xyz \
  -o sampled.xyz \
  --engine ase-md \
  --ase-python python3 \
  --ase-script ase_sampler.py \
  --ase-output ase_sampled.xyz \
  --sample-stride 10 \
  --ase-temperature 300 \
  --ase-timestep 0.5 \
  --ase-model mace-small \
  --ase-seed 7 \
  --ase-device cpu \
  --threads 8
```

The ASE sampler receives `SAYUKICLUS_INPUT`, `SAYUKICLUS_OUTPUT`,
`SAYUKICLUS_CHARGE`, `SAYUKICLUS_UHF`, optional `SAYUKICLUS_THREADS`, and
optional metadata variables such as `SAYUKICLUS_TEMPERATURE_K`,
`SAYUKICLUS_TIMESTEP_FS`, `SAYUKICLUS_MODEL`, `SAYUKICLUS_SEED`, and
`SAYUKICLUS_DEVICE`. It writes a multi-frame XYZ to `SAYUKICLUS_OUTPUT`;
SayukiClus can thin the collected frames with `--sample-stride` and writes
`sample_*` provenance labels into `sampled.xyz`.

## workflow

Run the Molclus-style runner loop and sorter in one command:

```bash
sayukiclus workflow \
  -i traj.xyz \
  --command "cp input.xyz result.xyz && echo E=-1.0" \
  --result-xyz result.xyz \
  --energy-regex 'E=([-+0-9.]+)' \
  -o cluster.xyz
```

Run sampling first, then cluster:

```bash
sayukiclus workflow \
  --source sample \
  -i input.xyz \
  --sample-output sampled.xyz \
  --crest-bin crest \
  --crest-runtype v3 \
  -o cluster.xyz
```

`workflow --source run` is the default `traj.xyz -> isomers.xyz ->
cluster.xyz` path. `workflow --source sample` runs `sample` first and feeds
`sampled.xyz` into `isostat`.

## Configuration

Use a config file for longer runs:

```bash
sayukiclus workflow --config examples/sayuki.toml
sayukiclus workflow --config examples/sayuki.toml --dry-run
```

CLI options override values loaded from `--config`. A compact config looks
like this:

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

[ase]
python = "python3"
script = "ase_runner.py"
result = "ase.xyz"
energy_unit = "ev"

[isostat]
mode = "fast"
geometry_threshold = 0.1
energy_threshold = 0.25
temperature = 298.15
report = "isostat-report.txt"

[workflow]
source = "run"
output = "cluster.xyz"

[sample]
input = "input.xyz"
output = "sampled.xyz"
engine = "crest"
threads = 8
collect = "conformers"

[crest]
bin = "crest"
runtype = "v3"
# Optional CREST MTD layout; mtd_routes is passed as -nmtd.
# mtd_routes = 1
# threads_per_route = 8
args = "--gfn2 --gbsa h2o"

[ase_sample]
python = "python3"
script = "ase_sampler.py"
output = "ase_sampled.xyz"
```

See `examples/sayuki.toml` for backend-specific optional sections.

## inspect and doctor

Inspect a previous run:

```bash
sayukiclus inspect .sayukiclus/run-1234567890-12345
sayukiclus inspect --workdir .sayukiclus --failed
```

Check a server before running real jobs:

```bash
sayukiclus doctor --config sayuki.toml --crest
sayukiclus doctor --config sayuki.toml --strict
sayukiclus doctor --source sample --engine ase-md --ase-script ase_sampler.py --strict
```

`doctor` checks the platform, current executable, working directory, config
file, planned run/sample commands, configured backends, optional CREST
availability, ASE Python/script visibility, and optional ASE import/version
probing for direct Python executables. `--strict` returns a non-zero exit code
when a required check fails.
