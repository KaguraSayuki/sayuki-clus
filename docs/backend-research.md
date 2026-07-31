# Backend Research Notes

These notes summarize implementation-relevant behavior from the official xTB
and CREST documentation. They are not a copy of either project's implementation.

## xTB

Primary docs:

- <https://xtb-docs.readthedocs.io/en/latest/commandline.html>
- <https://xtb-docs.readthedocs.io/en/latest/optimization.html>
- <https://xtb-docs.readthedocs.io/en/latest/gbsa.html>
- <https://xtb-docs.readthedocs.io/en/latest/xcontrol.html>
- <https://github.com/grimme-lab/g-xtb>
- <https://github.com/grimme-lab/g-xtb/releases/tag/v2.0.1>

Important workflow details for SayukiClus:

- `xtb` command-line runs are expected to be simple for common cases, but the
  docs explicitly point advanced control toward detailed `xcontrol` input files.
- Geometry optimization writes `xtbopt.xyz` for XYZ input and does not overwrite
  the input file.
- The optimized-geometry summary prints `TOTAL ENERGY`, which is the default
  energy extraction target in the SayukiClus xTB preset.
- Charge and spin should be handled explicitly with `--chrg` and `--uhf`.
  `--uhf` is the number of unpaired electrons, not multiplicity.
- The g-xTB-enabled xTB build selects the new method with `--gxtb`. For this
  method the presence of `--uhf` requests an unrestricted wavefunction even
  when its value is zero, so a normal closed shell must omit the option.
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
- Model g-xTB as an xTB method, not a second backend lifecycle. Keep the first
  supported path gas-phase only, reject simultaneous GFN and structured
  solvent settings, probe `--gxtb` capability separately from the shared xTB
  version string, and record the method in collected XYZ provenance.
- Resume reuse must compare the rendered command stored in `status.json`; a
  successful GFN result is not reusable after switching the same workdir to
  g-xTB.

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
  result file, but successful single-point jobs can fall back to the input
  geometry when no `orca.xyz` is produced.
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

## Gaussian

Primary docs and parser references:

- <https://wanglab.hosted.uark.edu/g03guide/G03Guide/www.gaussian.com/g_ur/m_input.htm>
- <https://wanglab.hosted.uark.edu/g03guide/G03Guide/www.gaussian.com/g_ur/m_link0.htm>
- <https://wanglab.hosted.uark.edu/g03guide/G03Guide/www.gaussian.com/g_ur/k_hf.htm>
- <https://www.hpc.co.jp/chem/software/gaussian/help/keywords/ccd_ccsd/>
- <https://cclib.github.io/data_notes.html>
- <https://cclib.github.io/data.html>
- <https://sources.debian.org/src/cclib/1.6.2-2/cclib/parser/gaussianparser.py>

Important workflow details for SayukiClus:

- Gaussian input is section based: optional Link 0 lines, route section, title,
  charge/multiplicity, coordinates, then optional method-specific sections.
- `%Chk`, `%Mem`, `%NProc`, and `%NProcShared` are Link 0 controls.
  SayukiClus writes `%NProcShared` for generated inputs and accepts common
  `%nproc`/`%mem` template spelling during project checks. It writes
  `%Chk=gaussian.chk` unless users override it with `--gaussian-chk` or disable
  it with `--gaussian-no-chk`; this keeps restart and analysis files available.
- The route section must stay raw and user-controlled. Gaussian workflows may
  be DFT, HF, MP2, CCSD(T), TDDFT, ONIOM, constrained optimizations, single
  points, frequency jobs, or multi-section inputs. SayukiClus should not pretend
  to model the full Gaussian grammar.
- For `Opt` jobs, Gaussian output commonly contains orientation tables.
  SayukiClus parses the last `Standard orientation` or `Input orientation`
  block and writes `gaussian.xyz` for collection. For single-point jobs without
  parseable coordinates, SayukiClus writes the input geometry as the result and
  still applies energy extraction.
- Gaussian output uses different energy lines for different methods. The
  SayukiClus Gaussian adapter's built-in patterns cover the final match among
  common SCF/DFT `SCF Done`, MP2/MP3 `EUMP2`/`EUMP3`, MP4, MP5, CCSD
  `E(CORR)`, CCSD(T), and TDDFT `Total Energy, E(TD-HF/TD-DFT)` lines.
- cclib deliberately separates `scfenergies`, `mpenergies`, and `ccenergies`,
  and notes that SCF energies do not necessarily include single-shot
  perturbative or empirical corrections. SayukiClus therefore keeps
  `--energy-regex` as the authoritative escape hatch for ONIOM, state-averaged
  methods, thermal/Gibbs values, and unusual post-HF output.
- Logs containing `Error termination` are treated as failed even if a wrapper
  command exits with status 0. Failed Gaussian frames are not collected into
  `isomers.xyz`.

SayukiClus implementation choice:

- The first Gaussian adapter is a route-agnostic job preset under `run`, not a
  chemistry-policy layer.
- Generate `gaussian.gjf` beside each frame's `input.xyz` and run
  `g16 < gaussian.gjf` so stdout/stderr are captured in `run.log`.
- Keep raw escape hatches: `--gaussian-route`, `--gaussian-link0`, and
  `--gaussian-extra-section`.
- Do not delete checkpoint files. Disk policy belongs to the user's scheduler
  setup or explicit `--gaussian-no-chk`.
- Do not integrate cclib as a dependency in v0.2; use its public parser model
  as a guide. A future optional cclib bridge may be useful for full Gaussian log
  parsing if SayukiClus grows a Python plugin or sidecar mode.

## MOPAC

Primary docs and parser references:

- <https://openmopac.net/guides/basics/>
- <https://openmopac.net/Manual/Running_MOPAC.html>
- <https://openmopac.net/Manual/cart_coord.html>
- <https://openmopac.net/Manual/ms.html>
- <https://cclib.github.io/>

Important workflow details for SayukiClus:

- MOPAC is a command-line program that takes an input file path. For an input
  named `molecule.mop`, the usual output base is `molecule`, producing
  `molecule.out` and often `molecule.arc` in the same directory.
- MOPAC input begins with a keyword line followed by two comment/title lines and
  then coordinates. Cartesian coordinates can include optimization flags after
  each coordinate, e.g. `C x 1 y 1 z 1`.
- The default standalone MOPAC behavior is a PM7 geometry relaxation unless
  keywords such as `1SCF` alter the job type.
- Charge and spin are keyword-line concepts. `CHARGE=n` handles total charge;
  `MS=n` specifies spin, and `UHF` is needed for many open-shell chemical
  calculations. SayukiClus injects `CHARGE`, `MS`, and `UHF` only when the user
  has not already supplied those keywords.
- MOPAC reports `FINAL HEAT OF FORMATION` in kcal/mol and kJ/mol. cclib treats
  this as a parsed energy with unit conversion rather than as a Hartree
  electronic energy. SayukiClus follows the same caution by converting the
  built-in kcal/mol capture to Hartree before `isostat` sees it.

SayukiClus implementation choice:

- Generate `mopac.mop` beside each frame's `input.xyz` and run
  `mopac mopac.mop`.
- After the command returns, append `mopac.out` and `mopac.arc` to `run.log`
  when they exist. This keeps the SayukiClus MOPAC adapter's built-in energy
  extraction compatible with the existing runner log path even though MOPAC
  writes result files itself.
- Use `mopac.xyz` as the collected geometry. If no XYZ was produced, parse the
  last complete MOPAC-like Cartesian coordinate block from `run.log`,
  `mopac.out`, or `mopac.arc` and write `mopac.xyz`.
- Default to `FINAL HEAT OF FORMATION` with `--energy-unit kcal/mol`. If the
  user captures total energy in eV or another value, they should also set
  `--energy-unit` explicitly.
- Keep advanced MOPAC keyword policy raw through `--mopac-keywords` and
  `--mopac-extra-lines`; do not model the full MOPAC input language in v0.2.

## Open Babel

Primary docs:

- <https://openbabel.org/docs/Command-line_tools/babel.html>
- <https://openbabel.org/docs/Forcefields/Overview.html>

Important workflow details for SayukiClus:

- `obabel` is primarily a command-line tool for interconverting molecular file
  formats, filtering molecules, and doing simple manipulations.
- The normal conversion form is `obabel infile -O outfile [OPTIONS]`; Open
  Babel can infer file formats from extensions when only input and output files
  are supplied.
- Open Babel does not generate coordinates unless requested. `--gen3d` is the
  explicit command-line operation for 3D coordinate generation.
- Hydrogen manipulation is exposed with `-h` to add explicit hydrogens and `-d`
  to remove hydrogens.
- Force-field minimization is exposed through `--minimize`; options include
  `--ff <forcefield-id>`, `--steps <number>`, `--crit <converge>`, `--sd`,
  `--newton`, and `--log`.
- Supported force fields include GAFF, Ghemical, MMFF94, MMFF94s, and UFF.
  Open Babel documentation positions these as molecular-mechanics force fields,
  not electronic-structure methods.

SayukiClus implementation choice:

- Treat Open Babel as a conversion/preoptimization backend, not as a quantum
  optimizer and not as a CREST-like sampler.
- Generate no input deck. Each frame already has `input.xyz`, so the adapter
  runs `obabel input.xyz -O obabel.xyz ...` and collects `obabel.xyz`.
- Keep output fixed to XYZ in this runner path. Arbitrary file conversion would
  not feed back into SayukiClus' multi-frame XYZ collection model.
- Do not define a default energy regex. Open Babel force-field values can be
  useful diagnostically, but they are not electronic energies and should not be
  silently mixed with xTB/ORCA/Gaussian/MOPAC energies.
- Keep `--obabel-args` as the escape hatch for less common Open Babel
  operations while exposing stable structure-generation and minimization
  controls directly.

## Thermochemistry And Shermo

Current boundary:

- SayukiClus can extract electronic energies from backend logs and use them for
  clustering, ranking, Boltzmann weights, and reports.
- SayukiClus now has a first independent ORCA/Gaussian RRHO/qRRHO write-back
  path through `thermo`: it reads frequency logs and writes `ZPE=`, correction,
  free-energy, and frequency diagnostic labels for downstream
  `isostat --energy-key G`.
- This is still not full Shermo-style thermochemistry. SayukiClus intentionally
  keeps parser scope to ORCA/Gaussian for this project; broader replacement
  still needs method-dependent conventions, broader validation cases, and
  richer report provenance.
- Until that broader validation exists, keep Shermo as an external comparison
  or companion tool rather than treating `--energy-regex` or generic log
  parsing as a free-energy workflow.
- Future interop should define how corrected energies are imported back into
  SayukiClus, likely through explicit XYZ comment keys and report columns rather
  than by overwriting raw electronic energies.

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
