# Backend Guide

> This page was written for SayukiClus 0.4. 1.0 retired the project files, stages, and commands such as `plan`, `submit`, `collect`, and `final` that it describes; for 1.0, read the [quick start](../../quickstart.en.md) and the [job reference](../../job-reference.en.md). What it says about `isostat`, `gen`, and `thermo` still holds.

SayukiClus backend adapters are small wrappers around external programs. They
prepare files, render commands, parse energies, collect result geometries, and
mark frames as successful or failed. The external program still owns the
scientific method.

For normal work, choose backends through project templates and TOML files, then
review with:

```bash
sayukiclus check
sayukiclus plan <stage>
```

Use long `run` or `sample` commands only for tests, debugging, or custom
automation.

## Choosing A Backend

| User need | Recommended path |
| --- | --- |
| Cheap optimization and first filtering | xTB through `run` or generated projects |
| Established conformer sampling | CREST through `sample` |
| DFT opt/freq or high-level single points | Gaussian and ORCA |
| Semiempirical legacy compatibility | MOPAC |
| Format cleanup, hydrogens, force-field preoptimization | Open Babel |
| User-owned Python calculator or MLFF script | ASE bridge or ASE-MD |
| MAPLE CLI single point, optimization, or frequency check | MAPLE |
| Unsupported external tool | Generic `run --command` |

## xTB

Typical role: cheap preoptimization and semiempirical cleanup.

SayukiClus writes `input.xyz`, runs `xtb input.xyz --opt ...`, collects
`xtbopt.xyz`, and parses `TOTAL ENERGY`.

A frame counts as finished only when xTB printed `GEOMETRY OPTIMIZATION CONVERGED`. An optimization that ran out of cycles still exits normally and leaves `xtbopt.xyz`; SayukiClus holds that frame, and `retry --from-last-geometry` continues it from the last geometry xTB wrote (`xtbopt.xyz` in xTB 6.7.1).

User-facing controls:

- `method = "gxtb"` for the preliminary gas-phase g-xTB path
- `gfn`
- `opt_level`
- `solvent`
- `solvent_model`
- `[resources]` and `[resources.xtb]`

Check `run.log` in the frame directory when xTB fails or does not produce
`xtbopt.xyz`.

### g-xTB refinement

g-xTB is selected as an xTB method rather than a separate backend because the
upstream release uses an xTB 6.7.1-derived driver and the same `xtbopt.xyz` /
`TOTAL ENERGY` lifecycle:

```toml
[run]
backend = "xtb"

[xtb]
bin = "/opt/gxtb/bin/xtb"
method = "gxtb"
opt_level = "tight"
```

Use `sayukiclus recipe write gxtb-refine` for a complete refinement and
reranking task file. `doctor --strict` validates its path and configuration
without executing it; add `--probe-executables` to check that the configured
executable's help advertises `--gxtb`. The normal xTB version string alone
cannot distinguish the g-xTB-enabled build.

This integration is intentionally gas-phase only while upstream g-xTB solvent
support remains preliminary. `method = "gxtb"` conflicts with `gfn` and with
structured `solvent`, `solvent_model`, or `solvent_reference` settings. A raw
`args` solvent invocation remains possible for explicit experiments, but it is
not presented as a supported production route.

For ordinary closed shells SayukiClus omits `--uhf`: upstream g-xTB treats even
`--uhf 0` as a request for an unrestricted wavefunction. Multiplicity-derived
open shells receive `--uhf N`; an explicitly configured global `uhf = 0` still
forces unrestricted. Collected comments include `method=gxtb`, and `resume`
reuses a successful frame only when its recorded command exactly matches the
current command so GFN and g-xTB results cannot be mixed silently.

The current upstream release is preliminary and its parameters differ from the
original preprint benchmarks. Pin and record the executable version for
reproducible work. See the [official g-xTB repository](https://github.com/grimme-lab/g-xtb).

## CREST Sampling

Typical role: generate conformers or rotamers from one input structure.

CREST is a `sample` engine, not a `run` backend. SayukiClus runs CREST in a
sample work directory and collects `crest_conformers.xyz`,
`crest_rotamers.xyz`, or both.

User-facing controls:

- `[sample].input`
- `[sample].collect`
- `[crest].runtype`
- `[crest].mtd_routes` for CREST `-nmtd`, plus `[crest].threads_per_route` for total `-T` derivation
- `[crest].args` for CREST flags with no key of their own. The project templates set no `-mdlen`, so CREST picks the length from the molecule. A fixed length is in ps and is not scaled.
- `[crest].input` for CREST TOML passthrough
- `[crest].cinp` for external constraints
- `[resources]` and `[resources.crest]`

`[resources.crest].cores_per_job` is the total `-T` value. When `mtd_routes`
is set, SayukiClus also passes `-nmtd <routes>` to CREST. When
`threads_per_route` is set, SayukiClus validates or derives the total `-T` and
exports `SAYUKICLUS_CREST_*` environment variables. CREST does not expose a
separate per-MTD thread flag, so per-route CPU binding remains an internal CREST
and scheduler behavior.

Validate unusual CREST constraint blocks on the target CREST build. CREST
parsing behavior can differ by version.

## Gaussian

Typical role: opt/freq stages, single points, and frequency-correction
provenance for final free-energy sorting.

SayukiClus writes `gaussian.gjf`, runs `g16 < gaussian.gjf`, parses common
electronic energies, recovers the last orientation table into `gaussian.xyz`,
and treats `Error termination` as a failed frame. If no coordinates are parsed
for a finished single-point job, it falls back to the input geometry.

A frame counts as finished only when `Normal termination of Gaussian` comes after the start of the last job step, so an `Opt Freq` job cut short during its frequency step is held. An optimization also needs `Stationary point found`.

Recommended production pattern:

- Keep method, route, basis, solvent model, and `%Chk` policy in the native
  `.gjf` template.
- Use `[resources.gaussian]` for cores, memory, queue slots, and walltime.
- Use custom `energy_regex` only when the built-in parser is not the energy you
  want.

## ORCA

Typical role: production DFT, high-level single points, and ORCA-only
optimization/frequency fallback routes.

SayukiClus writes `orca.inp`, runs `orca orca.inp`, collects `orca.xyz`, and
parses `FINAL SINGLE POINT ENERGY`. Single-point jobs may legitimately produce
no `orca.xyz`; SayukiClus then records the input geometry with the parsed
energy.

A frame counts as finished only when ORCA printed `ORCA TERMINATED NORMALLY` and its last SCF did not fail. An optimization also needs `THE OPTIMIZATION HAS CONVERGED` and `orca.xyz`, and never falls back to the input geometry. ORCA terminates normally after an optimization reaches its cycle limit; SayukiClus holds that frame, and `retry --from-last-geometry` continues it from `orca.xyz`.

Recommended production pattern:

- Keep method, basis, solvent, and multi-line blocks in the native `.inp`
  template.
- Use `[resources.orca]` for `%pal`, scheduler CPU inference, memory, queue
  slots, and walltime. ORCA runs `%pal` through `mpirun`, so Slurm scripts request
  `--ntasks=N --cpus-per-task=1` on one node. ORCA also refuses parallel runs
  unless started by full pathname, so a bare `[orca].bin` such as `orca` is
  resolved from PATH at run time, after `setup` and the scheduler prelude.
- Inspect `run.log` for convergence or license/environment issues.

## MOPAC

Typical role: compatibility with existing semiempirical workflows.

SayukiClus writes `mopac.mop`, runs MOPAC, reads `mopac.out` or `mopac.arc`,
collects `mopac.xyz`, and converts `FINAL HEAT OF FORMATION` from kcal/mol to
Hartree. Failed or abandoned SCF logs fail the frame.

Use `energy_unit` when a custom regex captures a value in eV, kJ/mol, kcal/mol,
or Hartree.

## Open Babel

Typical role: conversion, hydrogen handling, 3D generation, and force-field
preoptimization.

SayukiClus runs `obabel input.xyz -O obabel.xyz ...` and collects
`obabel.xyz`. It does not define an electronic-energy parser for this adapter.

Use Open Babel as preparation, not as a final electronic ranking model unless
that is explicitly your intended force-field workflow.

## ASE Bridge And ASE-MD

Typical role: user-owned Python calculators, MLFF experiments, or sampling
scripts.

For `run --backend ase`, SayukiClus copies a bridge script into each frame
directory and sets:

- `SAYUKICLUS_INPUT`
- `SAYUKICLUS_OUTPUT`
- `SAYUKICLUS_CHARGE`
- `SAYUKICLUS_MULTIPLICITY`
- `SAYUKICLUS_UHF`
- `SAYUKICLUS_FRAME_INDEX`

For `sample --engine ase-md`, SayukiClus runs one sampler script and collects a
multi-frame XYZ. The Python script owns the model loading, device selection,
and calculator behavior.

## MAPLE CLI

Typical role: MAPLE-native single-point, optimization, or frequency tasks when
the `maple` CLI exists on the target machine.

SayukiClus writes `maple.inp`, references `input.xyz`, runs
`maple maple.inp`, collects `maple_opt.xyz` for optimizations, and parses
`Energy:` as Hartree. Single-point and frequency tasks fall back to input
geometry.

Unsupported and not planned for this adapter:

- TS search
- IRC
- scan
- NEB

Real MAPLE validation is deferred until a suitable machine is available.

## Generic Command

Use generic `run` when the external tool has no dedicated adapter:

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --command "cp input.xyz result.xyz && echo E=-1.0" \
  --result-xyz result.xyz \
  --energy-regex 'E=([-+0-9.]+)'
```

Generic captured energies are Hartree unless `energy_unit` or `--energy-unit`
states otherwise.

## Backend Debug Checklist

1. Run `sayukiclus check`.
2. Run `sayukiclus plan <stage>`.
3. Inspect the generated native input template.
4. Run one frame or a tiny test before a large scheduler submission.
5. If a frame fails, use `sayukiclus log <stage> <frame>` to read `run.log`.
6. Use `status`, `retry`, and `collect` for project-stage recovery.
