# SayukiClus Wiki

This directory is the versioned user documentation for SayukiClus. It is kept
inside the repository instead of GitHub Wiki so documentation changes can be
reviewed together with code.

## Start Here

- [User Guide](user-guide.en.md): config-first everyday workflows and a small
  set of command examples.
- [Configuration](config.en.md): `sayuki.toml` task files, project layout, and
  CLI precedence.
- [CLI Reference](cli-reference.en.md): the full low-level command surface for
  overrides, debugging, and scripts.
- [Backends](backends.en.md): xTB, ORCA, Gaussian, MOPAC, Open Babel, ASE, and
  CREST behavior.
- [Molclus Gap](molclus-gap.en.md): current coverage, gaps, and next
  priorities.
- [Server Validation](server-validation.en.md): no-Rust release binary, fake
  backend, xTB, CREST, and ASE smoke acceptance steps.
- [Dopamine Production Smoke](dopamine-production.zh.md): Chinese walkthrough
  of the `sayuki` Slurm+xTB+Gaussian optfreq+ORCA single-point validation run.
- [Shermo Comparison](shermo-comparison.zh.md): Chinese numerical and feature
  comparison between the current SayukiClus thermochemistry subset and Shermo
  2.6.
- [Troubleshooting](troubleshooting.en.md): common failures and diagnostics.
- [Packaging](packaging.md): release binaries and no-Rust server installation.

## Current Alpha Scope

`v0.2.0-alpha.1` is a published prerelease for workflow review and smoke
testing. It implements the main `traj.xyz -> isomers.xyz -> cluster.xyz` loop,
failed-frame recovery, CREST-style sampling collection, first backend
adapters, and first ORCA/Gaussian RRHO/qRRHO thermochemistry write-back plus
`thermo combine` paths, plus a first explicit-torsion `generate gentor`
prototype. The next target is config-first UX hardening plus production
validation: server release validation, remaining generator work, and fuller
thermochemistry parity.

## File Conventions

- `traj.xyz`: input trajectory or candidate structures for `run`; it can be
  created by `generate gentor` from explicit, simple auto-detected, or
  first-pass chemically filtered torsions, or by `generate genmer` from
  fragment assembly seeds.
- `isomers.xyz`: optimized or processed ensemble from `run`.
- `sampled.xyz`: sampled ensemble from `sample`.
- `cluster.xyz`: final clustered ensemble from `isostat`.
- `.sayukiclus/`: local work directories and frame logs.

Treat `sayuki.toml` as the project task file. Start with
`sayukiclus init --template xtb` or
`sayukiclus recipe write xtb-preopt`, `sayukiclus recipe write crest-sample`,
`sayukiclus recipe write orca-opt`, `sayukiclus recipe write orca-sp`,
`sayukiclus recipe write orca-freq`, `sayukiclus recipe write gaussian-optfreq`,
`sayukiclus recipe write orca-final-sp`,
`sayukiclus recipe write final-free-energy`, or
`sayukiclus recipe write standard-free-energy`, then use
`sayukiclus workflow --config <task-file> --dry-run` to review the plan and
`sayukiclus workflow --config <task-file>` for the real run. Use
`sayukiclus script write` for Linux/POSIX wrapper scripts. Long CLI forms are
mainly for one-off overrides, smoke tests, debugging, and wrapper internals.

## Development Notes

- [Plan](../Plan.md) tracks checked roadmap items.
- [Agent Notes](../AGENTS.md) records implementation conventions.
- [Release Notes](releases/v0.2.0-alpha.1.md) describe the current prerelease.
- [Generator Design](generator-design.zh.md) records current and deferred
  generator boundaries.
- [Thermochemistry Interop](thermochemistry-interop.zh.md) records the current
  ORCA/Gaussian RRHO/qRRHO write-back path and the remaining Shermo/free-energy
  boundaries.
- [Shermo Comparison](shermo-comparison.zh.md) records dopamine real-log
  comparisons against Shermo 2.6 and the remaining gaps.
