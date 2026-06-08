# Backend Presets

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
write a result XYZ. Use `--energy-unit hartree|kcal/mol|kj/mol|ev` when the
captured energy is not Hartree.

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

The ORCA preset writes `orca.inp`, runs `orca orca.inp`, reads `orca.xyz`, and
extracts `FINAL SINGLE POINT ENERGY` from `run.log`. SayukiClus appends
`XYZFILE` to `--orca-keywords` if it is missing so ORCA writes an XYZ geometry
for collection.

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

The Gaussian preset writes `gaussian.gjf` and runs `g16 < gaussian.gjf`. It
keeps `%Chk=gaussian.chk` by default; use `--gaussian-chk <name>` to choose the
checkpoint name or `--gaussian-no-chk` to omit `%Chk`.

For optimization jobs, SayukiClus parses the last `Standard orientation` or
`Input orientation` block in `run.log` and writes `gaussian.xyz`. For single
points or logs without parseable coordinates, it falls back to the input
geometry and still records the extracted energy. Logs containing
`Error termination` are treated as failed frames.

The default Gaussian energy regex takes the last common SCF/DFT `SCF Done`,
MP2/MP3 `EUMP2`/`EUMP3`, MP4, MP5, CCSD `E(CORR)`, CCSD(T), or TDDFT
`Total Energy, E(TD-HF/TD-DFT)` value. Use `--energy-regex` for ONIOM,
state-averaged methods, thermochemistry/Gibbs values, unusual post-HF output,
or any workflow where the desired energy is not the final electronic energy.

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
from the final parseable MOPAC coordinate block. The default energy target is
`FINAL HEAT OF FORMATION` in kcal/mol, which SayukiClus converts to Hartree
before writing `E=...` into collected XYZ comments.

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

By default SayukiClus extracts `ASE_ENERGY=...` or `ASE_ENERGY: ...` from
`run.log` and treats the captured value as eV, matching ASE's usual
`get_potential_energy()` convention. Use `--ase-energy-regex` and
`--ase-energy-unit hartree|kcal/mol|kj/mol|ev` for other log formats.

The bridge is intentionally an optimization/single-point adapter first. ASE can
also support MD and sampling workflows, but those belong under a later
`sample --engine ase-md` style command so conformer generation remains separate
from per-frame optimization.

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
preoptimization. It does not set a default electronic-energy regex; use it as a
preprocessing stage or provide explicit energies before running `isostat`.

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

## Planned MLFF Backends

MAPLE support is planned as the next MLFF CLI preset. See
`docs/mlff-roadmap.md`.
