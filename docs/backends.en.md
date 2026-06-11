# Backend Guide

SayukiClus uses external programs through small adapters. The scheduler remains
generic; backend modules only prepare inputs, commands, energy extraction, and
result collection.

For every backend flag, default, alias, and validation rule, see
[CLI Reference](cli-reference.en.md). This page focuses on what each backend is
good for.

For production work, still put these settings in `sayuki.toml` and review the
plan with `workflow --config sayuki.toml --dry-run`. Long commands on this page
are mainly adapter mechanics, temporary overrides, and debugging examples.

## Backend Selection

| Need | Recommended backend | Notes |
| --- | --- | --- |
| Cheap geometry optimization and first conformer cleanup | xTB | Best first target for `traj.xyz -> isomers.xyz`. |
| Established conformer sampling from one structure | CREST via `sample` | Use `sample` or `workflow --source sample`, not `run`. |
| High-level DFT, post-HF, TDDFT, or production single points | ORCA or Gaussian | Use `--energy-regex` when the desired energy is not the SayukiClus adapter's parsed total energy. |
| Semiempirical legacy workflows | MOPAC | The SayukiClus MOPAC adapter treats heat of formation as kcal/mol before conversion to Hartree. |
| Format conversion, hydrogen handling, and force-field preoptimization | Open Babel | Good preparation step, not final electronic ranking. |
| MAPLE-native MLFF single points, optimizations, or frequencies | MAPLE | First CLI preset for `sp`, `opt`, and `freq`; real-server validation remains pending. |
| Custom calculators, MLFF sampling, or experimental optimization scripts | ASE bridge or ASE-MD | User script owns the chemistry; SayukiClus owns scheduling and collection. |

## Generic Command

Use the generic path for unsupported tools:

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --command "cp input.xyz result.xyz && echo E=-1.0" \
  --result-xyz result.xyz \
  --energy-regex 'E=([-+0-9.]+)'
```

The generic `run` path treats captured energies as Hartree unless
`--energy-unit` is set. Use `--energy-unit ev`,
`--energy-unit kcal/mol`, or `--energy-unit kj/mol` when needed.

## xTB

The xTB preset runs `xtb input.xyz --opt ...`, collects `xtbopt.xyz`, and
extracts `TOTAL ENERGY`.

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --backend xtb \
  --xtb-gfn 2 \
  --xtb-opt-level tight \
  --xtb-solvent water \
  --xtb-solvent-model alpb \
  --jobs 8
```

Use xTB for cheap prefilters, solvent-sensitive conformer ranking, and
production-like semiempirical cleanup before more expensive single points. In
config files, prefer `[resources].jobs` and `[resources].cores_per_job`; long
CLI overrides such as `--jobs 8 --xtb-parallel 4` remain useful for temporary
tests and request roughly 32 cores. Use `[resources.xtb]` when the xTB stage
needs different resources from other programs. In Slurm/PBS mode,
`cores_per_job` is used to infer CPUs per array task and to set
OMP/MKL/OpenBLAS thread variables.

## ORCA

The ORCA preset writes `orca.inp`, runs `orca orca.inp`, collects `orca.xyz`,
and extracts `FINAL SINGLE POINT ENERGY`.

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --backend orca \
  --orca-keywords "B97-3c Opt XYZFILE" \
  --orca-pal 8
```

SayukiClus appends `XYZFILE` when missing.

Use ORCA for DFT, double-hybrid, local correlation, and other production
single-point or optimization jobs. Put method/basis and `Opt` or single-point
settings in `--orca-keywords`; put multi-line controls such as `%scf` or
solvation blocks in `--orca-blocks`. In config files, prefer
`[resources].cores_per_job` for default parallelism and `[resources.orca]` for
ORCA-specific resources; it writes `%pal nprocs N end` and is used to infer
Slurm/PBS `cpus-per-task`. Worker execution sets OMP/MKL/OpenBLAS thread
variables to `1` by default so each ORCA rank does not spawn extra threaded
work.

If ORCA produces no `orca.xyz` file, SayukiClus writes the input geometry as a
fallback result and still records the parsed `FINAL SINGLE POINT ENERGY`.

## Gaussian

The Gaussian preset writes `gaussian.gjf`, runs `g16 < gaussian.gjf`, extracts
common SCF/MPn/CC/TDDFT energies, and recovers optimized coordinates from the
last orientation block.

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --backend gaussian \
  --gaussian-route "MP2/6-31G(d) Opt" \
  --gaussian-mem 8GB \
  --gaussian-nprocshared 8 \
  --gaussian-chk frame.chk
```

If Gaussian produces no parseable coordinates, SayukiClus writes the input
geometry as a single-point fallback. Logs containing `Error termination` fail
the frame.

Use a custom `--energy-regex` when the desired energy is ONIOM,
thermochemistry, a state-specific excited-state value, or another quantity not
covered by the SayukiClus Gaussian adapter's built-in energy patterns.

Keep `%Chk` when follow-up frequency, restart, or orbital analysis is likely.
Use `--gaussian-no-chk` only when storage policy demands it. For post-HF and
TDDFT workflows, check the parsed energy in `run.log` during a one-frame
dry-run before launching the full ensemble. In config files, prefer
`[resources].cores_per_job` for default parallelism and
`[resources.gaussian]` for Gaussian-specific resources; it writes
`%NProcShared` for generated inputs, accepts `%NProc`/`%NProcShared` in
templates, and is used for Slurm/PBS CPU inference and OMP/MKL/OpenBLAS thread
variables.

## MOPAC

The MOPAC preset writes `mopac.mop`, runs MOPAC, captures `mopac.out` and
`mopac.arc`, collects `mopac.xyz`, and converts `FINAL HEAT OF FORMATION` from
kcal/mol to Hartree.

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --backend mopac \
  --mopac-keywords "PM7 PRECISE"
```

Use MOPAC when compatibility with existing semiempirical workflows matters.
SayukiClus marks logs containing abandoned or failed SCF calculations as failed
frames.

## Open Babel

The Open Babel preset is for conversion, hydrogen handling, 3D generation, and
force-field preoptimization. SayukiClus does not set an electronic-energy regex
for this adapter.

```bash
sayukiclus run \
  -i traj.xyz \
  -o preopt.xyz \
  --backend openbabel \
  --obabel-gen3d \
  --obabel-minimize \
  --obabel-ff MMFF94 \
  --obabel-steps 1500
```

Use Open Babel before xTB or quantum chemistry when inputs need cleanup. Avoid
treating force-field energies as final conformer populations unless that is
explicitly the intended model.

## ASE Bridge

`run --backend ase` is a bridge for user-provided optimization or single-point
scripts. The script is copied into each frame directory and receives:

- `SAYUKICLUS_INPUT`
- `SAYUKICLUS_OUTPUT`
- `SAYUKICLUS_CHARGE`
- `SAYUKICLUS_MULTIPLICITY`
- `SAYUKICLUS_UHF`
- `SAYUKICLUS_FRAME_INDEX`

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --backend ase \
  --ase-python python3 \
  --ase-script ase_runner.py \
  --ase-result ase.xyz
```

The SayukiClus ASE adapter recognizes `ASE_ENERGY=...` or `ASE_ENERGY: ...` in
logs and treats those values as eV.

Use the run bridge when each input frame should be optimized or evaluated
independently. This is the current recommended integration point for early
MLFF calculators.

## MAPLE CLI Preset

`run --backend maple` is a native MAPLE CLI adapter for single-point and
optimization jobs. SayukiClus writes `maple.inp` in each frame directory,
references the copied `input.xyz` with `XYZ input.xyz`, runs `maple maple.inp`,
and parses `Energy:` lines as Hartree.

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.maple.xyz \
  --backend maple \
  --maple-model ani2x \
  --maple-task opt \
  --maple-device cpu \
  --maple-opt-method lbfgs \
  --maple-opt-level tight
```

For `--maple-task opt`, SayukiClus collects `maple_opt.xyz`. For
`--maple-task sp`, MAPLE normally reports an energy without writing optimized
coordinates, so SayukiClus writes the input geometry as `maple.xyz` and keeps
the parsed Hartree energy. For `--maple-task freq`, SayukiClus writes the input
geometry as `maple_freq.xyz` while MAPLE's frequency details stay in the copied
`run.log` / `*_freq.out` output. TS, IRC, NEB, and PES scan collection are not
supported or planned for the MAPLE backend because they do not fit the normal
one-frame-in, one-frame-out run pipeline.

Use `[maple].setup` for module loads, virtual environments, or GPU environment
variables. SayukiClus does not own MAPLE installation, model downloads, Python
packages, or GPU runtime setup.

## CREST Sampling

CREST is a sampling source, not a per-frame optimizer backend.

```bash
sayukiclus sample \
  -i input.xyz \
  -o sampled.xyz \
  --engine crest \
  --crest-bin crest \
  --crest-runtype v3 \
  --collect conformers
```

Collection targets:

- `crest_conformers.xyz`
- `crest_rotamers.xyz`

`--crest-input` and `--crest-cinp` copy files into the sample work directory.
Generated `--crest-fix-atoms`, `--crest-constrain-atoms`, `--crest-wall`, and
`--crest-cma` helpers append xTB-style blocks to the copied `--cinp` file, or
create `crest-constraints.inp` when no hand-written file is provided. Atom
ranges such as `1-4` are accepted at the SayukiClus layer and expanded to comma
lists before writing the CREST constraint file, which avoids a CREST 3.0.2
parser issue seen on `sayuki`. Validate `$constrain` and `$wall` helper blocks
with a small `--dry-run` or server smoke on the target CREST build before
production use.

## ASE-MD Sampling

`sample --engine ase-md` runs a user-provided sampler script and collects the
script output.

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
  --ase-device cpu
```

The sampler receives `SAYUKICLUS_INPUT`, `SAYUKICLUS_OUTPUT`,
`SAYUKICLUS_CHARGE`, `SAYUKICLUS_UHF`, optional `SAYUKICLUS_THREADS`, and
optional structured metadata variables such as `SAYUKICLUS_TEMPERATURE_K`,
`SAYUKICLUS_TIMESTEP_FS`, `SAYUKICLUS_FRICTION`, `SAYUKICLUS_MODEL`,
`SAYUKICLUS_SEED`, and `SAYUKICLUS_DEVICE`.

Use ASE-MD when ASE is generating conformers rather than merely optimizing
existing frames. The sampler script should write a multi-frame XYZ to
`SAYUKICLUS_OUTPUT`. SayukiClus keeps the first collected frame and then every
Nth frame when `--sample-stride N` is set, and it writes `sample_*` provenance
labels into the collected XYZ comments for later `isostat --report` summaries.

## Remaining Backend Gaps

MAPLE real-server validation, GPU setup documentation, richer Shermo parity,
and Molclus `gentor`/`genmer` parity are tracked separately in `Plan.md`.
