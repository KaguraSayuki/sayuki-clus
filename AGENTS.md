# SayukiClus Agent Notes

## Project Direction

SayukiClus is an independent Rust CLI for Molclus-style conformer/cluster
workflows that can run from any directory. It must not depend on Molclus,
BaneTask, BaneLib, or the private `banexyz.cpp` source.

The maintained implementation is the Rust crate at the repository root:

- Binary: `sayukiclus`
- Crate/package: `sayuki-clus`
- Library module: `sayuki_clus`

The old Python implementation is kept only as a reference under
`reference/python/`. Do not add new features there unless explicitly asked.

## Current Capabilities

- `sayukiclus isostat`: reads multi-frame `isomers.xyz`, clusters structures
  using energy plus sorted distance-matrix fingerprints, computes Boltzmann
  weights, and writes `cluster.xyz`.
- `sayukiclus run`: splits `traj.xyz` into `.sayukiclus/run-*/frame_XXXXXX/`,
  runs a generic shell command per frame, extracts optional energies from
  `run.log`, and writes `isomers.xyz`.
- `sayukiclus workflow`: runs `run` and then `isostat` as one command.

Default Molclus-like file names:

- `traj.xyz`
- `isomers.xyz`
- `cluster.xyz`

Default isostat parameters:

- geometry threshold: `0.1 Angstrom`
- energy threshold: `0.25 kcal/mol`
- temperature: `298.15 K`

## Development Commands

Use the explicit Cargo path if the shell PATH has not been updated:

```bash
/Users/hikarisakurai/.cargo/bin/cargo test
/Users/hikarisakurai/.cargo/bin/cargo fmt
/Users/hikarisakurai/.cargo/bin/cargo run -- isostat -i examples/isomers.xyz -o /tmp/sayuki-cluster.xyz
/Users/hikarisakurai/.cargo/bin/cargo run -- workflow -i examples/traj.xyz --command "cp input.xyz result.xyz && echo E=-1.0" --result-xyz result.xyz --energy-regex 'E=([-+0-9.]+)' -o /tmp/sayuki-workflow-cluster.xyz --isomers-output /tmp/sayuki-workflow-isomers.xyz --workdir /tmp/sayuki-workflow-work
```

The first Cargo run may need network access to download crates. If sandboxed
Cargo cannot reach crates.io, rerun the same command outside the sandbox.

## Implementation Boundaries

- Keep the v0.2 backend generic: shell command in, result XYZ plus optional
  energy regex out.
- Add xTB/ORCA/Gaussian/OpenBabel-specific adapters only after the generic
  workflow stays stable.
- Keep work artifacts under `.sayukiclus/` or a user-provided `--workdir`.
- Do not write files into any program installation directory.
- Keep `Cargo.lock` committed because this is a CLI application.
- Keep `target/` ignored.

## Test Expectations

Before committing Rust changes, run:

```bash
/Users/hikarisakurai/.cargo/bin/cargo fmt
/Users/hikarisakurai/.cargo/bin/cargo test
```

For behavior changes touching CLI flow, also run the two `cargo run` examples
listed above.

