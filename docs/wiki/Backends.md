# Backends

Backends are thin adapters around external programs. They prepare input files,
run commands, parse energies, collect geometries, and report status. They do
not hide the scientific model of the external program.

Related pages: [Core Concepts](Core-Concepts), [Production Workflows](Production-Workflows),
[Failure Recovery](Failure-Recovery).

## Backend Boundary

SayukiClus asks the same operational questions for each backend:

1. What input file should this frame receive?
2. What command should run?
3. What output geometry should be collected?
4. What energy line should be parsed?
5. What counts as success or failure?
6. What provenance should be written into the XYZ comment?

The external program still owns the chemistry: method, basis set, SCF behavior,
solvation model, ML model, force field, and native input syntax.

## Typical Roles

| Backend or tool | Typical role |
| --- | --- |
| xTB | Cheap optimization and prescreening. |
| CREST | Sampling through `sample`, not a per-frame `run` backend. |
| Gaussian | Optimization/frequency geometries and thermal corrections. |
| ORCA | High-level single points or ORCA-only DFT routes. |
| MOPAC | Semiempirical compatibility. |
| Open Babel | Conversion, hydrogens, 3D generation, and force-field preoptimization. |
| ASE | User-owned Python calculator or MD bridge. |
| MAPLE | CLI single-point, optimization, and frequency checks. |

## xTB

xTB is the cheap optimization and prescreening workhorse. The adapter runs
`xtb input.xyz --opt`, collects `xtbopt.xyz`, and parses `TOTAL ENERGY`.

Use xTB before expensive methods unless the scientific question specifically
accepts semiempirical ranking as the answer.

## CREST

CREST is exposed through `sample`. CREST owns conformer or rotamer generation;
SayukiClus owns input copying, optional helper constraints, output collection,
and downstream sorting.

## Gaussian And ORCA

The standard route uses Gaussian for `Opt Freq` and ORCA for high-level single
points. SayukiClus keeps the scientific input native:

- Gaussian route and link0 settings remain in `.gjf`.
- ORCA keywords and blocks remain in `.inp`.
- SayukiClus TOML controls paths, resources, scheduler behavior, and stage
  links.

## ASE And MAPLE

ASE is a bridge for user-owned Python scripts. SayukiClus sets environment
variables and collects the script output. It does not embed Python ML packages,
download models, or manage GPU runtimes.

MAPLE is a command-line adapter for single-point, optimization, and frequency
jobs. MAPLE transition-state search, IRC, scan, and NEB tasks are not supported
or planned SayukiClus backend targets.

## Backend Checks

Before large jobs:

```bash
sayukiclus check
sayukiclus plan <stage>
```

For direct config checks:

```bash
sayukiclus doctor --config sayuki.toml --crest
```

`doctor` is a preflight tool. It cannot prove that a large calculation is
scientifically correct, but it catches missing binaries, invalid paths, broken
stage links, and several common resource/template mismatches.
