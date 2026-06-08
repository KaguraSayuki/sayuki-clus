# MLFF Roadmap

Status: planned. This document records the next backend family without mixing
the ML stack into the README.

## Why ASE First

- [x] ASE is a stable Python-side abstraction for atoms, calculators,
  optimizers, trajectories, and file I/O.
- [x] ASE calculators expose energies through `get_potential_energy()` and
  forces through optimizers such as BFGS/LBFGS/FIRE.
- [x] Many ML potentials already provide native or external ASE interfaces,
  including MACE, CHGNet, DeePMD-kit, M3GNet, SevenNet, OrbModels, and xTB.
- [x] SayukiClus should not embed the Python ML ecosystem into Rust. The first
  design should call a Python bridge script or user-provided ASE script from
  the existing frame runner.

## Why MAPLE Also Belongs

- [x] MAPLE is a machine-learning-potential toolkit with a `maple` CLI and a
  Python package.
- [x] MAPLE supports optimization, single points, frequencies, TS/path
  workflows, scans, solvation controls, constraints, GPU execution, and models
  such as ANI, AIMNet2, MACE, and UMA.
- [x] MAPLE input files use header commands such as `#model`, `#device`,
  `#opt`, and inline or external XYZ coordinates.
- [x] MAPLE optimization jobs produce `*_opt.xyz`; reported energies are in
  Hartree, which fits SayukiClus collection comments without unit conversion.
- [ ] A MAPLE preset should be separate from the generic ASE bridge, because
  MAPLE has its own CLI, input format, output naming, model choices, and task
  controls.

## Proposed CLI Shape

ASE bridge, for users who already have an ASE-compatible calculator:

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --backend ase \
  --ase-python python3 \
  --ase-script ase_runner.py \
  --ase-result ase.xyz \
  --ase-energy-unit ev \
  --jobs 8
```

MAPLE preset, for MAPLE-native jobs:

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --backend maple \
  --maple-bin maple \
  --maple-model ani2x \
  --maple-task opt \
  --maple-device cpu \
  --maple-opt-method lbfgs \
  --maple-opt-level medium \
  --jobs 8
```

Later sampling path:

```bash
sayukiclus sample \
  -i input.xyz \
  -o sampled.xyz \
  --engine ase-md \
  --ase-script mlff_md.py
```

The sampling path is deliberately later. The first target should be reliable
per-frame MLFF optimization and collection, because it fits the current
`traj.xyz -> isomers.xyz -> cluster.xyz` loop.

## Phase MLFF-1: Generic ASE Bridge

- [x] Add `RunBackend::Ase` without expanding `src/run.rs`.
- [x] Add `[ase]` config support.
- [x] Accept `--ase-python`, `--ase-script`, `--ase-result`,
  `--ase-energy-regex`, and `--ase-energy-unit`.
- [x] Copy the selected bridge script into each frame work directory.
- [x] Pass frame metadata through environment variables:
  `SAYUKICLUS_INPUT`, `SAYUKICLUS_OUTPUT`, `SAYUKICLUS_CHARGE`,
  `SAYUKICLUS_MULTIPLICITY`, `SAYUKICLUS_UHF`, and `SAYUKICLUS_FRAME_INDEX`.
- [x] Let the script write a result XYZ and either print an energy line or
  write `E=...` in the XYZ comment.
- [x] Add fake-ASE integration tests using a tiny script, without requiring ASE
  in CI.
- [ ] Validate a real ASE calculator script on a server.

## Phase MLFF-2: MAPLE CLI Preset

- [ ] Add `RunBackend::Maple`.
- [ ] Add `[maple]` config support.
- [ ] Generate `maple.inp` with `#model`, optional `#device`, task header, and
  an `XYZ input.xyz` coordinate reference.
- [ ] Support `--maple-task sp|opt|freq|ts|irc|scan` initially validating only
  `sp` and `opt` for collection.
- [ ] Support optimization controls: method, level, max iterations, and
  trajectory writing.
- [ ] Collect `*_opt.xyz` for optimization and fall back to input geometry for
  single points.
- [ ] Parse MAPLE `Energy:` lines from `run.log` as Hartree.
- [ ] Treat missing `*_opt.xyz`, missing energy, or MAPLE traceback/error lines
  as failed frames.
- [ ] Add fake-MAPLE integration tests that generate `*_opt.xyz` and an
  `Energy:` line.

## Phase MLFF-3: MLFF Sampling

- [ ] Decide whether MLFF sampling belongs under `sample --engine ase-md`,
  `sample --engine maple`, or both.
- [ ] Define how MD trajectories are thinned before `isostat`.
- [ ] Preserve temperature, timestep, friction, model, seed, and device
  metadata in reports.
- [ ] Keep active-learning or uncertainty-driven selection out of the first
  implementation unless the chosen MLFF backend exposes robust uncertainty.

## Phase MLFF-4: Validation And Packaging

- [ ] Add `doctor --ase` checks for Python, ASE importability, and user script
  readability.
- [ ] Add `doctor --maple` checks for the MAPLE executable and basic version or
  help output.
- [ ] Document CPU-only and GPU server setup separately.
- [ ] Run fake-backend smoke tests on the no-Rust Linux release binary.
- [ ] Run real ASE and MAPLE smoke tests on a server when one is available.

## Sources

- ASE optimization docs: <https://ase-lib.org/ase/optimize.html>
- ASE calculator docs: <https://ase.gitlab.io/ase/ase/calculators/calculators.html>
- MAPLE home: <https://www.maplechem.org/>
- MAPLE installation docs: <https://www.maplechem.org/tutorials/installation.html>
- MAPLE quick start: <https://www.maplechem.org/tutorials/quickstart.html>
- MAPLE input/output docs:
  <https://www.maplechem.org/tutorials/input_output.html>
- MAPLE optimization docs:
  <https://www.maplechem.org/tasks/opt/optimization.html>
