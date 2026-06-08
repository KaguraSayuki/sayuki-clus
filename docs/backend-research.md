# Backend Research Notes

These notes summarize implementation-relevant behavior from the official xTB
and CREST documentation. They are not a copy of either project's implementation.

## xTB

Primary docs:

- <https://xtb-docs.readthedocs.io/en/latest/commandline.html>
- <https://xtb-docs.readthedocs.io/en/latest/optimization.html>
- <https://xtb-docs.readthedocs.io/en/latest/gbsa.html>
- <https://xtb-docs.readthedocs.io/en/latest/xcontrol.html>

Important workflow details for SayukiClus:

- `xtb` command-line runs are expected to be simple for common cases, but the
  docs explicitly point advanced control toward detailed `xcontrol` input files.
- Geometry optimization writes `xtbopt.xyz` for XYZ input and does not overwrite
  the input file.
- The optimized-geometry summary prints `TOTAL ENERGY`, which is the default
  energy extraction target in the SayukiClus xTB preset.
- Charge and spin should be handled explicitly with `--chrg` and `--uhf`.
  `--uhf` is the number of unpaired electrons, not multiplicity.
- Solvation is first-class: ALPB is invoked with `--alpb <solvent>` and GBSA
  with `--gbsa <solvent>`. Reference states such as `reference` or `bar1M` can
  be passed after the solvent.
- Production controls worth exposing structurally are method selection
  (`--gfn`), SCC accuracy (`--acc`), electronic temperature (`--etemp`),
  maximum optimization cycles (`--cycles`), detailed input (`--input`),
  namespacing (`--namespace`), restart control, strict mode, and xTB's own
  process count (`-P`).

SayukiClus implementation choice:

- Keep `--xtb-args` as a raw escape hatch.
- Prefer structured `--xtb-*` options for stable controls so future config files
  can represent them without shell parsing.
- Resolve relative `--xtb-input` paths before entering per-frame work
  directories.

## ORCA

Primary docs:

- <https://orca-manual.mpi-muelheim.mpg.de/contents/essentialelements/coordinates.html>
- <https://www.faccts.de/docs/orca/6.1/tutorials/first_steps/input_output.html>
- <https://www.faccts.de/docs/orca/6.0/manual/contents/structure.html>
- <https://orca-manual.mpi-muelheim.mpg.de/contents/essentialelements/output.html>

Important workflow details for SayukiClus:

- ORCA simple input starts with `!`; runtypes such as `Opt` are selected there.
- Cartesian coordinates can be embedded with `* xyz charge multiplicity ... *`
  or read from an external XYZ file with `* xyzfile charge multiplicity file`.
- ORCA output reports converged energies with `FINAL SINGLE POINT ENERGY`,
  which is the default SayukiClus ORCA energy extraction target.
- The `XYZFILE` output keyword asks ORCA to write an XYZ coordinate file. With
  the generated `orca.inp` name, SayukiClus expects `orca.xyz` as the default
  result file.
- Parallel execution can be represented in generated input with `%pal nprocs N
  end`, but scheduler-level resource allocation is still the user's
  responsibility.

SayukiClus implementation choice:

- The first ORCA adapter is a per-frame optimization preset under `run`, not a
  sampling workflow.
- Generate `orca.inp` next to each frame's `input.xyz` and use
  `* xyzfile {charge} {multiplicity} input.xyz` so arbitrary working
  directories are safe.
- Keep `--orca-keywords` and `--orca-blocks` as explicit escape hatches instead
  of trying to model the full ORCA input schema in v0.2.
- Automatically append `XYZFILE` to ORCA simple input if the user omits it,
  because collection needs an XYZ result.
- Leave constraints, frequency jobs, compound jobs, and scratch-file policy for
  later backend iterations.

## CREST

Primary docs:

- <https://crest-lab.github.io/crest-docs/page/documentation/>
- <https://crest-lab.github.io/crest-docs/page/documentation/keywords.html>
- <https://crest-lab.github.io/crest-docs/page/documentation/inputfiles.html>
- <https://crest-lab.github.io/crest-docs/page/examples/example_2.html>
- <https://crest-lab.github.io/crest-docs/page/examples/example_4.html>

Important workflow details for SayukiClus:

- CREST is not just an optimizer backend. Its main value is conformer/rotamer
  sampling and CREGEN ensemble sorting.
- CREST 3 supports TOML input files; command-line options have higher priority
  than TOML settings at runtime.
- CREGEN sorting uses more than an energy threshold: energy window, RMSD,
  rotational constants, Boltzmann population temperature, topology checks, and
  optional PCA clustering are all part of the exposed control surface.
- CREGEN's topology check is important because GFN methods can freely form or
  break bonds. Structures whose topology differs from a reference can be
  removed unless topology checks are disabled or scoped.
- Constraints can be routed through xTB-style input. CREST warns that
  constraints supplied via `--cinp` apply to all xTB calculations in the CREST
  workflow, including MD, MTD, optimizations, and singlepoints.
- CREST exposes `--dry`, `--T`, `--keepdir`, `--origin`, `--noreftopo`,
  `--notopo`, `--subrmsd`, `--ewin`, `--rthr`, `--ethr`, `--bthr`, and `--pthr`.
  The official keyword page currently marks `--pthr` as unused, so SayukiClus
  exposes its active Boltzmann weight filter as `--boltzmann-thresh` instead of
  using the CREST name.

SayukiClus implementation choice:

- Do not hide CREST behind the current per-frame `run` abstraction. Add a
  separate sampling stage later, likely `sayukiclus crest` or
  `sayukiclus sample`, with explicit output collection from
  `crest_conformers.xyz` / `crest_rotamers.xyz`.
- Upgrade SayukiClus sorting independently. The first implemented pieces are
  `--energy-window`, `--rmsd-thresh`, `--rot-thresh`,
  `--boltzmann-thresh`, and `--topology-check filter`; a dedicated CREST
  sampling stage is still needed before treating SayukiClus as a practical
  CREGEN-like replacement.
- Keep the current distance-matrix `isostat` mode as a simple fast path, but do
  not let it become the only ensemble sorting model.
