# SayukiClus Wiki

This directory is the versioned user documentation for SayukiClus. It is kept
inside the repository instead of GitHub Wiki so documentation changes can be
reviewed together with code.

## Start Here

- [Quick Start](user-guide.en.md#quick-start): start a production project with
  `new`, check it, preview it, and run stages with short production commands.
- [User Guide](user-guide.en.md): config-first everyday workflows and a small
  set of command examples.
- [Configuration](config.en.md): `sayuki.toml` task files, project layout, and
  CLI precedence. This page will move toward user-facing field names while
  preserving old compatibility keys.
- [CLI Reference](cli-reference.en.md): production commands first, followed by
  the lower-level command surface for overrides, debugging, tests, and scripts.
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
- [Documentation Redesign Plan](documentation-redesign-plan.md): ORCA-style
  manual structure, TOML vocabulary pass, and GitHub Wiki plan.

## Current Alpha Scope

`v0.4.0-alpha.1` is the current prerelease for config-first project workflows,
server smoke tests, generator seed preparation, MLFF adapters, and small
production-route trials. It includes `project init` / `stage` entry points,
Slurm/PBS dispatch, CREST/xTB sampling, the Gaussian optfreq + ORCA
single-point + `thermo combine` standard route, first MAPLE CLI preset support,
current-scope `gentor`/`genmer` controls, ASE CPU bridge support, concentration
standard states, `thermo ensemble`, and multiline `setup` snippets for
account-specific program environments. Deferred work includes real MAPLE
validation on a suitable target, real PBS validation, and the planned internal
refactor.

## File Conventions

- `traj.xyz`: input trajectory or candidate structures for `run`; it can be
  created by `generate gentor` from explicit, simple auto-detected, or
  first-pass chemically filtered torsions, or by `generate genmer` from
  fragment assembly seeds.
- `isomers.xyz`: optimized or processed ensemble from `run`.
- `sampled.xyz`: sampled ensemble from `sample`.
- `cluster.xyz`: final clustered ensemble from `isostat`.
- `.sayukiclus/`: local work directories and frame logs.

Treat the project directory as the durable task state. Start with
`sayukiclus new dopamine-job`, put `input.xyz` in the directory, run
`sayukiclus check`, review stages with `sayukiclus plan <stage>`, run local
stages with `sayukiclus go <stage>`, and use `sayukiclus submit/collect` for
scheduler stages. Single-file task mode remains available through
`sayukiclus plan sayuki.toml` and `sayukiclus go sayuki.toml`. Long CLI forms
are mainly for one-off overrides, smoke tests, debugging, and wrapper
internals.

## Development Notes

- [Plan](../Plan.md) tracks checked roadmap items.
- [Agent Notes](../AGENTS.md) records implementation conventions.
- [Release Notes](releases/v0.4.0-alpha.1.md) describe the current prerelease.
- [Documentation Redesign Plan](documentation-redesign-plan.md) records the
  current manual rewrite plan.
- [Generator Design](generator-design.zh.md) records current and deferred
  generator boundaries.
- [Thermochemistry Interop](thermochemistry-interop.zh.md) records the current
  ORCA/Gaussian RRHO/qRRHO write-back path and the remaining Shermo/free-energy
  boundaries.
- [Shermo Comparison](shermo-comparison.zh.md) records dopamine real-log
  comparisons against Shermo 2.6 and the remaining gaps.
