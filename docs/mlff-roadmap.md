# MLFF Roadmap

Status: in progress. This document records the MLFF adapter family without
mixing the ML stack into the README.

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

## Why MAPLE Has A Native CLI Preset

- [x] MAPLE is a machine-learning-potential toolkit with a `maple` CLI and a
  Python package.
- [x] MAPLE itself supports optimization, single points, frequencies, TS/path
  workflows, scans, solvation controls, constraints, GPU execution, and models
  such as ANI, AIMNet2, MACE, and UMA; SayukiClus only adopts `sp`, `opt`, and
  `freq` for the MAPLE backend and does not plan TS/path/scan collection.
- [x] MAPLE input files use header commands such as `#model`, `#device`,
  `#opt`, and inline or external XYZ coordinates.
- [x] MAPLE optimization jobs produce `*_opt.xyz`; reported energies are in
  Hartree, which fits SayukiClus collection comments without unit conversion.
- [x] A MAPLE preset should be separate from the generic ASE bridge, because
  MAPLE has its own CLI, input format, output naming, model choices, and task
  controls.
- [x] MAPLE is still in early active development, so SayukiClus keeps the first
  preset intentionally narrow: external CLI process, generated input files,
  no embedded Python package, no model download, and no GPU/runtime ownership
  inside Rust.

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

ASE sampling path:

```bash
sayukiclus sample \
  -i input.xyz \
  -o sampled.xyz \
  --engine ase-md \
  --ase-python python3 \
  --ase-script mlff_md.py
```

ASE sampling is a bridge to a user-provided script. It keeps trajectory
generation separate from per-frame optimization while still feeding the same
`sampled.xyz -> isostat` post-processing path.

## Phase MLFF-1: Generic ASE Bridge

- [x] Add `RunBackend::Ase` without expanding `crates/sayuki-engine/src/run.rs`.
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
- [x] Validate a real ASE calculator script on a server with a CPU-only conda
  environment and ASE's built-in Lennard-Jones calculator.

## Phase MLFF-2: MAPLE CLI Preset

- [x] Add `RunBackend::Maple`.
- [x] Add `[maple]` config support.
- [x] Generate `maple.inp` with `#model`, optional `#device`, task header, and
  an `XYZ input.xyz` coordinate reference.
- [x] Support `--maple-task` values `sp`, `opt`, and `freq`.
- [x] Support optimization controls: method, level, and max iterations.
- [ ] Collect MAPLE optimization trajectories when they become useful to the
  normal SayukiClus pipeline.
- [x] Collect `*_opt.xyz` for optimization and fall back to input geometry for
  single points.
- [x] Fall back to input geometry for `freq` as `*_freq.xyz` while keeping
  MAPLE frequency output in `run.log` / `*_freq.out`.
- [x] Do not support or plan MAPLE TS/IRC/NEB/scan collection in SayukiClus;
  those path/search outputs do not fit the current `run` pipeline.
- [x] Parse MAPLE `Energy:` lines from `run.log` as Hartree.
- [x] Treat missing `*_opt.xyz`, missing energy, or MAPLE traceback/error lines
  as failed frames.
- [x] Add fake-MAPLE integration tests that generate `*_opt.xyz` and an
  `Energy:` line.

## Phase MLFF-3: ASE Sampling

- [x] Use `sample --engine ase-md` as the current MLFF sampling entry point.
- [x] Add `[ase_sample]` config support.
- [x] Copy the selected ASE sampler into the sample work directory.
- [x] Pass `SAYUKICLUS_INPUT`, `SAYUKICLUS_OUTPUT`, `SAYUKICLUS_CHARGE`,
  `SAYUKICLUS_UHF`, optional `SAYUKICLUS_THREADS`, and optional ASE-MD
  metadata variables.
- [x] Add fake ASE sampler integration tests without requiring ASE in CI.
- [x] Validate a real ASE sampling script on a server with the same CPU-only
  conda environment.

## Phase MLFF-4: Sampling Refinements

- [x] Define how MD trajectories are thinned before `isostat`:
  `sample_stride` / `--sample-stride` keeps the first frame and then every Nth
  collected frame.
- [x] Preserve temperature, timestep, friction, model, seed, and device
  metadata in collected sample comments and `isostat` report provenance.
- [ ] Keep active-learning or uncertainty-driven selection out of the first
  implementation unless the chosen MLFF backend exposes robust uncertainty.

## Phase MLFF-5: Validation And Packaging

- [x] Add `doctor --ase` checks for Python command visibility, user script
  readability, and ASE run/ASE-MD sample planning.
- [x] Add optional real ASE importability probing to
  `doctor --ase --probe-executables`; direct Python executables use isolated
  mode and report `ase-import` with the ASE version, while custom command
  strings or non-Python wrappers warn and skip the import probe.
- [x] Add `doctor --maple` checks for the MAPLE executable.
- [ ] Add optional real MAPLE version/help probing after validating the CLI on
  a MAPLE installation.
- [x] Document CPU-only conda server setup in `docs/server-validation.*`.
- [ ] Document GPU-specific MLFF setup after a suitable MAPLE target is
  available.
- [x] Run fake-backend smoke tests on the no-Rust Linux release binary,
  including a fake MAPLE CLI optimization path.
- [x] Run real ASE smoke tests on `sayuki`.
- [ ] Run real MAPLE CLI smoke tests on a server or workstation with MAPLE
  installed; this is deferred until a suitable MAPLE target is available.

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
