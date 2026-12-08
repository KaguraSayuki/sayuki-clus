# Backend Presets

This page is kept as supplemental backend examples. The maintained user-facing
entry points are [Backend Guide](backends.en.md), [Configuration](config.en.md),
[CLI Reference](cli-reference.en.md), and their Chinese counterparts.

For new projects, prefer putting backend settings in `sayuki.toml` and using
long CLI forms only as temporary overrides, adapter examples, or debugging aids.

SayukiClus keeps backend-specific command construction out of the generic frame
scheduler. The `run` command can always use a raw shell command, while presets
generate common inputs and output parsing rules.

## Generic Shell Command

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --command "cp input.xyz result.xyz && echo E=-1.0" \
  --result-xyz result.xyz \
  --energy-regex 'E=([-+0-9.]+)'
```

Use this path for unsupported programs or workflows that already know how to
write a result XYZ. Use `--energy-unit` with `hartree`, `kcal/mol`, `kj/mol`,
or `ev` when the captured energy is not Hartree.

## xTB

```bash
sayukiclus workflow \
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

The xTB preset runs `xtb input.xyz --opt ...`, reads `xtbopt.xyz`, extracts
`TOTAL ENERGY` from `run.log`, and appends charge/UHF controls from frame
comments or CLI overrides.

Structured options include `--xtb-gfn`, `--xtb-opt-level`, `--xtb-acc`,
`--xtb-etemp`, `--xtb-cycles`, `--xtb-parallel`, `--xtb-solvent`,
`--xtb-solvent-model`, `--xtb-solvent-reference`, `--xtb-input`,
`--xtb-namespace`, `--xtb-strict`, `--xtb-copy-input`, `--xtb-no-restart`, and
raw `--xtb-args`.

The same adapter supports preliminary gas-phase g-xTB with
`--xtb-method gxtb` or `[xtb].method = "gxtb"`. It requires a g-xTB-enabled
xTB binary, conflicts with `--xtb-gfn` and structured solvent settings, omits
implicit `--uhf 0` for closed shells, and records `method=gxtb` in collected
XYZ comments. Use `recipe write gxtb-refine` for the recommended CREST-to-g-xTB
refinement stage.

## ORCA

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --backend orca \
  --orca-bin orca \
  --orca-keywords "B97-3c Opt XYZFILE" \
  --orca-pal 8 \
  --charge 0 \
  --multiplicity 1
```

The ORCA preset writes `orca.inp`, runs `orca orca.inp`, reads `orca.xyz` when
present, and extracts `FINAL SINGLE POINT ENERGY` from `run.log`. SayukiClus
appends `XYZFILE` to `--orca-keywords` if it is missing. If a successful ORCA
job does not write `orca.xyz`, SayukiClus writes the input geometry as a
single-point fallback result.

## Gaussian

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --backend gaussian \
  --gaussian-bin g16 \
  --gaussian-route "MP2/6-31G(d) Opt" \
  --gaussian-mem 8GB \
  --gaussian-nprocshared 8 \
  --gaussian-chk frame.chk
```

The Gaussian preset writes `gaussian.gjf` and runs `g16 < gaussian.gjf`.
SayukiClus writes `%Chk=gaussian.chk` unless `--gaussian-chk <name>` changes
the checkpoint name or `--gaussian-no-chk` omits `%Chk`.

For optimization jobs, SayukiClus parses the last `Standard orientation` or
`Input orientation` block in `run.log` and writes `gaussian.xyz`. For single
points or logs without parseable coordinates, it falls back to the input
geometry and still records the extracted energy. Logs containing
`Error termination` are treated as failed frames.

The SayukiClus Gaussian adapter's built-in energy patterns take the last common
SCF/DFT `SCF Done`, MP2/MP3 `EUMP2`/`EUMP3`, MP4, MP5, CCSD `E(CORR)`,
CCSD(T), or TDDFT `Total Energy, E(TD-HF/TD-DFT)` value. Use
`--energy-regex` for ONIOM, state-averaged methods, thermochemistry/Gibbs
values, unusual post-HF output, or any workflow where the desired energy is not
the final electronic energy.

## MOPAC

```bash
sayukiclus run \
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
from the final parseable MOPAC coordinate block. The SayukiClus MOPAC adapter
targets `FINAL HEAT OF FORMATION` in kcal/mol and converts it to Hartree before
writing `E=...` into collected XYZ comments.

Use `--energy-unit ev`, `--energy-unit kj/mol`, or `--energy-unit hartree` if a
custom `--energy-regex` captures a different quantity.

## ASE Bridge

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --backend ase \
  --ase-python python3 \
  --ase-script ase_runner.py \
  --ase-result ase.xyz \
  --jobs 8
```

For a dependency-free smoke test, use the checked-in fake bridge:

```bash
sayukiclus run \
  -i examples/traj.xyz \
  -o /tmp/sayuki-ase-isomers.xyz \
  --backend ase \
  --ase-python sh \
  --ase-script examples/fake_ase_bridge.sh \
  --workdir /tmp/sayuki-ase-smoke
```

The ASE backend is a generic bridge for MLFF optimization or single-point
scripts. SayukiClus copies the user-provided script into each frame directory,
sets environment variables, runs the selected Python command, and collects the
result XYZ.

Bridge scripts receive:

- `SAYUKICLUS_INPUT`: normally `input.xyz`
- `SAYUKICLUS_OUTPUT`: result XYZ path, normally `ase.xyz`
- `SAYUKICLUS_CHARGE`
- `SAYUKICLUS_MULTIPLICITY`
- `SAYUKICLUS_UHF`
- `SAYUKICLUS_FRAME_INDEX`

The SayukiClus ASE adapter extracts `ASE_ENERGY=...` or `ASE_ENERGY: ...` from
`run.log` and treats the captured value as eV, matching ASE's usual
`get_potential_energy()` convention. Use `--ase-energy-regex` and an explicit
`--ase-energy-unit` value such as `hartree`, `kcal/mol`, `kj/mol`, or `ev` for
other log formats.

The bridge is intentionally an optimization/single-point adapter. ASE sampling
is exposed separately through `sample --engine ase-md` so conformer generation
does not become hidden inside the per-frame runner.

## MAPLE

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.maple.xyz \
  --backend maple \
  --maple-bin maple \
  --maple-model ani2x \
  --maple-task opt \
  --maple-device cpu
```

The MAPLE preset writes `maple.inp` beside each frame `input.xyz`, runs the
MAPLE CLI, parses `Energy:` as Hartree, and collects `maple_opt.xyz` for
optimization jobs. For `--maple-task sp`, it falls back to the input geometry
as `maple.xyz` while preserving the single-point energy. For `--maple-task
freq`, it falls back to the input geometry as `maple_freq.xyz` while preserving
frequency output in logs. TS/IRC/NEB/PES scan collection is not supported or
planned for the MAPLE backend. Use `[maple].setup` for site-specific MAPLE
environments.

## ASE-MD Sampling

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

The script is copied into `.sayukiclus/sample-*/` and run with these
environment variables:

- `SAYUKICLUS_ENGINE`: `ase-md`
- `SAYUKICLUS_INPUT`: normally `input.xyz`
- `SAYUKICLUS_OUTPUT`: output XYZ path inside the sample work directory
- `SAYUKICLUS_CHARGE`
- `SAYUKICLUS_UHF`
- `SAYUKICLUS_THREADS`, when `--threads` is provided
- `SAYUKICLUS_TEMPERATURE_K`, `SAYUKICLUS_TIMESTEP_FS`,
  `SAYUKICLUS_FRICTION`, `SAYUKICLUS_MODEL`, `SAYUKICLUS_SEED`, and
  `SAYUKICLUS_DEVICE` when the matching `--ase-*` metadata option is provided

The first bridge collects a single conformer ensemble output, so
`--collect conformers` is the only accepted collection mode for `ase-md`.
Use `--sample-stride N` to keep the first collected frame and then every Nth
frame before writing `sampled.xyz`; SayukiClus also writes `sample_*`
provenance labels into the collected comments for `isostat --report`.

## Open Babel

```bash
sayukiclus run \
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
preoptimization. SayukiClus does not set an electronic-energy regex for this
adapter; use it as a preprocessing stage or provide explicit energies before
running `isostat`.

Useful controls include `--obabel-gen3d`, `--obabel-add-hydrogens`,
`--obabel-delete-hydrogens`, `--obabel-minimize`, `--obabel-ff`,
`--obabel-steps`, `--obabel-crit`, `--obabel-sd`, `--obabel-newton`,
`--obabel-log`, and raw `--obabel-args`.

## CREST

CREST is not implemented as `run --backend crest`. It is a sampling workflow,
so SayukiClus exposes it through `sample` and `workflow --source sample`.

```bash
sayukiclus sample \
  -i input.xyz \
  -o sampled.xyz \
  --crest-bin crest \
  --crest-runtype v3 \
  --crest-args "--gfn2 --gbsa h2o"
```

The first implementation collects existing CREST outputs rather than
reimplementing iMTD-GC sampling.

## Remaining MLFF Gaps

Real MAPLE installation smoke tests and GPU setup documentation remain on the
roadmap. See `docs/mlff-roadmap.md`.
