# SayukiClus Wiki

This directory is the versioned user documentation for SayukiClus. It is kept
inside the repository instead of GitHub Wiki so documentation changes can be
reviewed together with code.

## Start Here

- [User Guide](user-guide.en.md): everyday workflows and command examples.
- [CLI Reference](cli-reference.en.md): every command-line option, default,
  and recommended usage scenario.
- [Configuration](config.en.md): `sayuki.toml` sections and CLI precedence.
- [Backends](backends.en.md): xTB, ORCA, Gaussian, MOPAC, Open Babel, ASE, and
  CREST behavior.
- [Troubleshooting](troubleshooting.en.md): common failures and diagnostics.
- [Packaging](packaging.md): release binaries and no-Rust server installation.

## Current Alpha Scope

`v0.2.0-alpha.1` is a prerelease for workflow review and smoke testing. It
implements the main `traj.xyz -> isomers.xyz -> cluster.xyz` loop, CREST-style
sampling collection, and first backend adapters. Real production validation on
busy servers is still pending.

## File Conventions

- `traj.xyz`: input trajectory or candidate structures for `run`.
- `isomers.xyz`: optimized or processed ensemble from `run`.
- `sampled.xyz`: sampled ensemble from `sample`.
- `cluster.xyz`: final clustered ensemble from `isostat`.
- `.sayukiclus/`: local work directories and frame logs.

## Development Notes

- [Plan](../Plan.md) tracks checked roadmap items.
- [Agent Notes](../AGENTS.md) records implementation conventions.
- [Release Notes](releases/v0.2.0-alpha.1.md) describe the current prerelease.
