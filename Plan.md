# SayukiClus CREST Logic Roadmap

## Summary

Updated: 2026-06-08. Checked items are implemented on `dev`; unchecked items
are pending, intentionally deferred, or still require real server validation.

- [x] SayukiClus covers the first practical Molclus-style loop:

```text
traj.xyz -> frame jobs -> isomers.xyz -> cluster.xyz
```

- [x] The Rust implementation contains a CREGEN-like post-processing core in
  `isostat`: energy windows, RMSD checks, rotational-constant checks,
  Boltzmann filtering, and topology filtering are available.
- [x] CREST-style sampling is represented as a standalone `sample` command,
  rather than being hidden inside `run.rs`.
- [x] Phase 1 roadmap documentation is complete.
- [x] Phase 2 core `sayukiclus sample` command exists for external CREST-style
  sampling and output collection.
- [x] Phase 3 CREST config, input, constraint, and runtype plumbing exists at
  the CLI/config level.
- [x] Phase 4 has the first `sample -> isostat` workflow path, split
  conformer/rotamer outputs, CREGEN-like reports, subrmsd-style atom subset
  controls, and distance-fingerprint PCA reports.
- [x] Phase 2 real CREST sampling server validation completed on `sayuki`.
- [ ] Phase 3 CREST TOML/constraint passthrough still needs real server
  validation.
- [ ] Phase 4 still needs fuller cluster-analysis helpers beyond the first PCA
  report.
- [x] Phase 5 prerelease packaging is complete for `v0.2.0-alpha.1`: the tag
  was published from `main`, the Linux asset was uploaded, and installer/smoke
  scripts are included.
- [ ] Phase 5 still needs no-Rust Linux server validation with fake, xTB,
  CREST, and ASE smoke jobs.
- [x] First ORCA/Gaussian RRHO/qRRHO thermochemistry/free-energy write-back exists
  through `sayukiclus thermo`, `[thermo]` config, `workflow --source thermo`,
  and the `final-free-energy` recipe.
- [ ] Full Shermo thermochemistry/free-energy parity is not complete yet;
  keep Shermo as an external comparison/companion until real cases,
  more specialized standard-state variants, and ensemble behavior are
  validated.
- [x] First Molclus `gentor`-like explicit torsion generator exists as
  `sayukiclus generate gentor`; simple non-ring rotor detection also exists,
  and first chemical rotor filtering exists, while `genmer` remains deferred
  independent generator work.
- [x] Phase 6 MLFF backend work has started. The current order is a generic
  ASE bridge first, an ASE-MD sampling bridge second, and MAPLE later after
  its early active development settles.
- [x] Bilingual user documentation has a wiki-style entry point, scenario
  guides, complete CLI option references, backend notes, configuration
  references, and troubleshooting pages.
- [x] The documented user-facing direction is now config-first: `sayuki.toml`
  is the durable task file, and long CLI forms are an override/debug/script
  layer.

Current next target:

- [ ] Molclus parity plus production validation.
- [ ] Config-first UX hardening.
- [ ] HPC scheduler dispatch.
- [x] Document SayukiClus vs Molclus gaps and keep the comparison separate
  from README.
- [x] Document no-Rust server validation steps for release binaries and real
  backends.
- [x] Document deferred `gentor`/`genmer` generator boundaries.
- [x] Document current ORCA/Gaussian RRHO/qRRHO write-back and remaining Shermo/free-energy
  interop boundaries.
- [x] Update README, docs index, user guide, config guide, and CLI reference
  so the recommended entry point is
  `sayukiclus workflow --config sayuki.toml --dry-run`.
- [x] Implement failed-frame recovery: `run --frames`, `run --append`, and
  `workflow --source run` passthrough.
- [x] Decide whether the next config-first UX step should be `sayukiclus init`,
  `sayukiclus recipe`, or wrapper script generation. Current choice:
  implement `sayukiclus init` first because it is useful without server access.
- [x] Add first Slurm/PBS scheduler layer with generated array scripts and
  internal `run-worker` execution.
- [x] Validate Slurm prepare, submit, and collect on a real server.
- [x] Validate Slurm/PBS prepare, worker, and collect smoke on a real server
  with the current dev binary; PBS was not submitted to a real PBS scheduler.
- [x] Validate the prerelease binary on a real Linux server without Rust.

## Progress Tracker

- [x] Phase 1 roadmap file committed.
- [x] Phase 2 standalone `sayukiclus sample` command implemented.
- [x] Phase 2 real CREST server validation completed.
- [x] Phase 3 `[sample]` / `[crest]` config implemented.
- [x] Phase 3 `--crest-input`, `--crest-cinp`, and `--crest-runtype`
  implemented.
- [ ] Phase 3 real CREST TOML/constraint server validation completed.
- [x] Phase 4 explicit `isostat --mode` values `fast` and `cregen`
  implemented.
- [x] Phase 4 explicit `--topology-reference` implemented.
- [x] Phase 4 conformer/rotamer split outputs implemented.
- [x] Phase 4 `sample -> isostat` workflow path implemented.
- [x] Phase 4 optional CREGEN-like text report implemented.
- [x] Phase 4 optional `subrmsd`-style atom subset controls implemented.
- [x] Phase 4 optional PCA controls implemented.
- [x] Phase 5 ORCA, Gaussian, MOPAC, and Open Babel first backend presets
  implemented.
- [x] Phase 5 `v0.2.0-alpha.1` prerelease published.
- [x] Phase 5 Linux release artifact generated and uploaded.
- [x] Phase 5 Linux release artifact validated on a server without Rust.
- [x] Phase 5 `dev` promoted to `main` for the alpha prerelease.
- [x] Phase 6 MLFF roadmap written.
- [x] Phase 6 generic ASE bridge backend implemented.
- [x] Phase 6 ASE-MD sampling bridge implemented.
- [ ] Phase 6 real ASE server validation completed.
- [ ] Deferred MAPLE CLI preset implemented.
- [x] Deferred Shermo interop/replacement plan written.
- [x] Deferred `gentor`/`genmer` generator design written.
- [x] Bilingual wiki-style docs added.
- [x] Complete CLI option reference added in English and Chinese.
- [x] User guide expanded with recommended usage scenarios.
- [x] Molclus gap comparison docs added in English and Chinese.
- [x] Server validation docs added in English and Chinese.
- [x] Config-first UX docs drafted in README, wiki index, user guide,
  configuration guide, and CLI reference.
- [x] Failed-frame recovery implemented.
- [x] First Slurm/PBS scheduler MVP implemented.
- [x] Real Slurm server validation completed for xTB, ORCA opt/freq, and
  Gaussian SP on `sayuki`.
- [x] Real CREST sampling server validation completed on `sayuki` with the
  dopamine CREST/gentor reproduction run.
- [x] Server validation executed and recorded in
  `docs/server-validation.zh.md` and `docs/dopamine-production.zh.md`.

## Missing CREST Logic

- [ ] Native sampling/search is not implemented. CREST's main workflow is
  conformer and rotamer ensemble sampling, especially iMTD-GC style searches,
  while SayukiClus currently calls external sampling tools and then
  post-processes ensembles.
- [x] External CREST-style sampling command plumbing exists through
  `sayukiclus sample`.
- [ ] Full CREST 3 input modeling is not implemented. SayukiClus can pass a
  CREST TOML file through `--crest-input`, but it does not yet parse or
  generate the full CREST TOML schema with general settings, `[calculation]`,
  `[[calculation.level]]`, `[dynamics]`, and `[cregen]` sections.
- [x] CREST constraints can be passed through `--crest-cinp`.
- [ ] Advanced constraint generation and wall-potential helpers are not
  implemented.
- [x] Core CREGEN-like filters are implemented: energy windows, RMSD,
  rotational constants, Boltzmann filtering, topology filtering, and
  subrmsd-style atom subsets.
- [x] Reference/origin topology checks are available through
  `--topology-reference`.
- [x] Conformer/rotamer split outputs are available for sample collection.
- [x] CREGEN-like text reports are available through `--report`.
- [x] Optional distance-fingerprint PCA coordinates and explained variance are
  implemented for reports.
- [ ] Full CREST-style dihedral-angle PCA plus k-Means clustering is not
  implemented.
- [x] xTB has a first backend preset.
- [x] MOPAC has a first generated-input backend preset with `.out`/`.arc`
  collection, coordinate recovery, and kcal/mol heat-of-formation conversion.
- [x] Open Babel has a first conversion/preoptimization backend preset with
  `obabel.xyz` collection, `--gen3d`, hydrogen controls, and force-field
  minimization controls.
- [ ] Richer CREST subprocess adapters still need dedicated support and server
  validation.
- [x] Gaussian has a first route-agnostic job preset with checkpoint control,
  common SCF/MP2-5/CC/TDDFT energy extraction, coordinate parsing, single-point
  fallback geometry, and Error termination detection.
- [x] MLFF optimization has a first ASE bridge backend and ASE-MD has a first
  sampling bridge. MAPLE remains a future external CLI adapter, not native Rust
  ML inference.

## Deferred External Tool TODOs

- [ ] Shermo cannot be fully discarded yet. SayukiClus now computes a first
  ORCA/Gaussian RRHO/qRRHO subset with ZPE, thermal terms, entropy, enthalpy,
  Gibbs free energy, temperature/pressure controls, frequency scaling, a
  low-frequency floor, Grimme-style qRRHO entropy interpolation, and
  gas-to-molar standard-state correction. `isostat` reports now record
  energy-key and thermo metadata provenance. Real Shermo comparison validation,
  more specialized standard-state variants, and ensemble weighting remain
  pending.
- [x] Add a Shermo interop plan before attempting replacement: define accepted
  inputs, expected outputs, unit conventions, temperature/pressure controls,
  frequency-scale handling, and how corrected free energies should be written
  back into XYZ comments or reports.
- [x] Add first `sayukiclus thermo orca` implementation and route it through
  `[thermo]`, `workflow --source thermo`, and `recipe write final-free-energy`.
- [x] Extend built-in thermo parsing to Gaussian frequency logs.
- [x] Add `sayukiclus thermo combine` for the standard high-level SP plus
  lower-level frequency-correction route, e.g. `G = E_ORCA + Gcorr_Gaussian`.
- [x] Add `--thermo-model qrrho` low-frequency entropy interpolation and qRRHO
  parameter labels.
- [x] Add gas-to-molar standard-state Gibbs correction through
  `--standard-state molar` / `--concentration`.
- [x] Add thermochemistry correction labels and frequency diagnostics
  (`Ucorr/Hcorr/Gcorr`, `imag_freqs`, frequency counts) to thermo XYZ comments.
- [x] Add `isostat` report provenance for energy keys and thermo metadata
  (`thermo_source`, engine/model, T/P, standard state, imaginary-frequency
  summary).
- [x] Add `sayukiclus thermo import` for external Shermo/GoodVibes/user-script
  CSV/TSV tables, preserving original electronic `E=` labels and adding
  imported `G=`-style keys with `thermo_source=external-import`.
- [ ] Do not treat `--energy-regex` as a Shermo replacement. It can select a
  number from a backend log, but it does not define the thermochemical model
  behind that number.
- [x] Molclus `gentor`-like explicit torsion conformer generation has a first
  standalone `generate gentor` implementation with fixed seed replay, collision
  filtering, `traj.xyz`, and report output.
- [ ] Molclus `genmer`-like multimer/cluster assembly is deferred. It should
  become a standalone generator module with its own placement, collision,
  symmetry, and randomization controls.
- [x] Add simple automatic rotatable-bond detection for `generate gentor`; keep
  the current explicit torsion list path as the reproducible base behavior.
- [x] Add optional light distance-fingerprint duplicate filtering for
  `generate gentor` via `--dedup-thresh`.
- [x] Add first chemical rotor mode for automatic torsion detection; it skips
  short central bonds, amide-like C-N bonds, and simple conjugated bridge bonds.
- [ ] Continue improving automatic rotor perception for metals, aromatic edge
  cases, and other chemically sensitive cases.
- [ ] Add example-driven specifications for remaining generator work before
  implementing it; do not fold it into `run.rs` or `sample.rs`.

## Remaining Phases

### Phase 1: Roadmap File

- [x] Status: complete.
- [x] Add this root-level `Plan.md` as the single roadmap for CREST/CREGEN
  logic.
- [x] Link to `Plan.md` from `AGENTS.md` so future agents do not scatter
  roadmap state across unrelated docs.
- [x] Commit as `docs: add crest logic roadmap`.
- [x] Acceptance gate: the roadmap is committed on `dev` and the worktree is
  clean.

### Phase 2: CREST-like Sampling Command

- [x] Status: core command implemented.
- [ ] Status: real CREST server validation pending.
- [x] Add a standalone `sayukiclus sample` command.
- [x] Keep CREST out of `run --backend crest`, because CREST is a sampling
  workflow rather than a per-frame optimizer backend.
- [x] Initial CLI shape implemented:

```bash
sayukiclus sample \
  -i input.xyz \
  -o sampled.xyz \
  --engine crest \
  --crest-bin crest \
  --threads 8 \
  --charge 0 \
  --uhf 0 \
  --crest-args "--gfn2 --gbsa h2o"
```

- [x] Default work root: `.sayukiclus/sample-<timestamp>/`.
- [x] `--dry-run` control implemented.
- [x] `--resume` control implemented.
- [x] `--keepdir` control implemented.
- [x] `--collect` values `conformers`, `rotamers`, and `both` implemented.
- [x] Initial collection prefers `crest_conformers.xyz`.
- [x] Rotamer collection from `crest_rotamers.xyz` is supported.
- [x] Collected frame comments and extracted energies are preserved when
  possible.
- [x] Acceptance gate: a fake CREST command can write `crest_conformers.xyz`,
  and `sayukiclus sample` collects it into `sampled.xyz` from any working
  directory.
- [ ] Real-server gate: run the same sample flow with an actual CREST binary.

### Phase 3: CREST Input And Constraints

- [x] Status: CLI/config implementation complete.
- [ ] Status: real CREST server validation pending.
- [x] Add `[sample]` config section to `sayuki.toml`.
- [x] Add `[crest]` config section to `sayuki.toml`.
- [x] Keep CLI options overriding config values.
- [x] Support `--crest-input input.toml`.
- [x] Support `--crest-cinp constraints.inp`.
- [x] Support `--crest-runtype` values `v3`, `v4`, `nci`, `entropy`,
  `screen`, and `mdopt`.
- [x] Support `--crest-args "..."`.
- [x] Resolve or copy relative input, TOML, and constraint paths before
  entering `.sayukiclus/sample-*` so sampling works from arbitrary
  directories.
- [x] Document that SayukiClus does not automatically generate constraints in
  this phase.
- [x] Document that user-supplied CREST constraints can bias every internal xTB
  calculation in the CREST workflow.
- [x] Acceptance gate: `sayukiclus sample --config sayuki.toml --dry-run`
  shows the resolved CREST command, input paths, constraint paths, and output
  collection plan without creating frame directories.
- [ ] Real-server gate: validate a CREST TOML input and a `--crest-cinp`
  constraint file with an actual CREST binary.

### Phase 4: CREGEN Parity Improvements

- [x] Status: explicit `--mode` values `fast` and `cregen` implemented.
- [x] Status: reference/origin topology implemented.
- [x] Status: conformer/rotamer split outputs implemented.
- [x] Status: optional reports implemented.
- [x] Status: subrmsd-style atom subset controls implemented.
- [x] Status: optional PCA report controls implemented.
- [ ] Status: fuller cluster-analysis helpers pending.
- [x] Make `isostat` expose explicit sorting modes:

```bash
sayukiclus isostat --mode fast
sayukiclus isostat --mode cregen
```

- [x] Keep the current distance-matrix path as `fast`.
- [x] Use `cregen` mode for the richer CREGEN-like filter stack.
- [x] Implement energy-window filtering.
- [x] Implement RMSD filtering.
- [x] Implement rotational-constant filtering.
- [x] Implement Boltzmann-weight filtering.
- [x] Implement topology reference checks.
- [x] Implement reference/origin topology controls.
- [x] Implement conformer/rotamer output separation.
- [x] Implement CREGEN-like text reports.
- [x] Implement `subrmsd`-style atom subset controls for constrained
  geometry/RMSD comparison.
- [x] Add optional PCA controls.
- [x] Add PCA coordinates and explained variance to reports.
- [ ] Add full dihedral-angle PCA plus k-Means style cluster-analysis helpers.
- [x] Extend `workflow` so it can run `run -> isostat`.
- [x] Extend `workflow` so it can run `sample -> isostat`.
- [x] Acceptance gate: example fixtures can produce deterministic
  `cluster.xyz`.
- [x] Acceptance gate: example fixtures can produce optional conformer/rotamer
  outputs.
- [x] Acceptance gate: example fixtures can produce a summary table in both
  `fast` and `cregen` modes.
- [x] Phase-complete gate: PCA report controls have tests and documentation.
- [ ] Phase-complete gate: decide whether full k-Means style cluster-analysis
  belongs before Phase 5.

### Phase 5: Backend, Packaging, Release

- [x] Status: first backend adapter expansion complete for the alpha.
- [x] Status: prerelease promotion complete for `v0.2.0-alpha.1`.
- [ ] Status: Linux no-Rust release validation pending.
- [ ] Status: production server validation pending.
- [x] Keep backend-specific command construction out of the generic scheduler
  in `src/run.rs`.
- [x] Add first xTB optimization preset.
- [x] Add dedicated xTB adapter under backend submodules.
- [x] Add dedicated ORCA adapter under backend submodules.
- [x] Add dedicated Gaussian adapter under backend submodules.
- [x] Add dedicated MOPAC adapter under backend submodules.
- [x] Add dedicated Open Babel adapter under backend submodules.
- [ ] Add richer CREST subprocess adapter or wrapper where it belongs outside
  the generic per-frame runner.
- [x] Add Linux release documentation.
- [x] Add private-release installer script for servers without Rust.
- [x] Add no-Rust release smoke script.
- [x] Include release smoke script in local and CI release archives.
- [x] Run release smoke automatically when the target binary can execute on the
  build host.
- [ ] Complete Linux release artifact checks for servers without Rust.
- [ ] Validate on a server with fake backends.
- [ ] Validate on a server with real xTB smoke tests.
- [ ] Validate on a server with real CREST smoke tests.
- [x] After user confirmation, merge or fast-forward `dev` into `main` for the
  alpha prerelease.
- [x] Publish a tagged prerelease from `main`.
- [ ] Acceptance gate: a release binary can be downloaded from the private
  GitHub repository and run the documented smoke tests on a Linux server
  without a Rust toolchain.

### Phase 6: MLFF Backends And Sampling

- [x] Status: Slurm MVP validated on `sayuki`; PBS remains script/worker/collect
  smoke-only until a real PBS site is available.
- [x] Write `docs/mlff-roadmap.md`.
- [x] Keep MLFF execution logic out of `src/run.rs`; add backend-specific
  planning under backend modules, with only shared option fields in
  `RunOptions`.
- [x] Add a generic ASE bridge backend first.
- [x] Add `[ase]` config support.
- [x] Allow a user-provided ASE Python script to receive frame paths and
  metadata from SayukiClus.
- [x] Add fake-ASE integration tests without requiring ASE in CI.
- [x] Add `sample --engine ase-md` for user-provided ASE/MD sampling scripts.
- [x] Add `[ase_sample]` config support.
- [x] Add fake ASE sampler integration tests without requiring ASE in CI.
- [ ] Add a MAPLE CLI backend after MAPLE's interface is stable enough to
  commit to a preset.
- [ ] Add `[maple]` config support.
- [ ] Generate MAPLE input with model, device, task, and `XYZ input.xyz`
  references.
- [ ] Support MAPLE `sp` and `opt` collection first.
- [ ] Parse MAPLE `Energy:` lines as Hartree.
- [ ] Collect MAPLE `*_opt.xyz` for optimization jobs.
- [x] Add `doctor --ase` checks for ASE bridge and ASE-MD sample workflows.
- [ ] Add `doctor --maple` checks after the MAPLE CLI preset exists.
- [ ] Document CPU-only and GPU server setup separately.
- [x] Acceptance gate: fake ASE backend runs through `sayukiclus run` and
  produces `isomers.xyz`.
- [x] Acceptance gate: fake ASE sampler runs through `sayukiclus sample` and
  `workflow --source sample`.
- [ ] Future MAPLE gate: fake MAPLE backend runs through `sayukiclus run` and
  produces `isomers.xyz`.
- [ ] Real-server gate: run at least one ASE-backed MLFF optimization on a
  server.
- [ ] Real-server gate: run at least one ASE-backed sampling workflow on a
  server.
- [ ] Future real-server gate: run at least one MAPLE optimization on a
  server.

### Phase 7: Molclus Parity And Production Validation

- [ ] Status: in progress.
- [x] Write `docs/molclus-gap.zh.md` and `docs/molclus-gap.en.md`.
- [x] Write `docs/server-validation.zh.md` and `docs/server-validation.en.md`.
- [x] Link Molclus gap and server validation docs from README and docs index.
- [x] Update this roadmap so completed release/docs work is checked off.
- [x] Add `run --frames <LIST>` with 1-based frame numbers and ranges.
- [x] Add `run --append` for recovered-frame merging into existing
  `isomers.xyz`.
- [x] Pass `--frames` and `--append` through `workflow --source run`.
- [x] Document the operational loop:
  `inspect --failed -> run --frames ... --append --resume -> isostat`.
- [x] Add tests for frame-list parsing, output append merging, partial reruns,
  and workflow passthrough.
- [x] Add or document a server smoke entry point that starts with no external
  dependencies and can optionally exercise xTB, CREST, and ASE.
- [ ] Run the release binary on a no-Rust Linux server.
- [ ] Record fake backend, xTB, CREST, and ASE server validation results.

### Phase 8: Config-First UX

- [ ] Status: in progress.
- [x] Adopt the UX direction: configuration files are the primary task state,
  and CLI flags remain a complete override/debug/script interface.
- [x] Update README Quick Start to lead with:
  `sayukiclus init --template xtb`,
  `sayukiclus workflow --config sayuki.toml --dry-run`, then
  `sayukiclus workflow --config sayuki.toml`.
- [x] Update docs index pages to point new users at the user guide and
  configuration guide before the CLI reference.
- [x] Add user-guide templates for xTB prescreen, Gaussian/ORCA refinement,
  CREST sampling, and ASE bridge workflows.
- [x] Reframe configuration docs as task-file guides before the complete key
  reference.
- [x] Document the recommended project layout:
  `sayuki.toml`, `traj.xyz`, `constraints.inp`, `outputs/`, and
  `.sayukiclus/`.
- [x] Document the recommended multi-stage style:
  `xtb.toml`, `dft-opt.toml`, `freq.toml`, `sp.toml`, `crest.toml`, and
  `ase.toml`.
- [x] Mark CLI reference pages as complete low-level references rather than
  new-user tutorials.
- [x] Add `sayukiclus init --template xtb`.
- [x] Add `sayukiclus init --template crest`.
- [x] Add `sayukiclus init --template ase`.
- [x] Add `sayukiclus recipe list`.
- [x] Add `sayukiclus recipe write xtb-preopt`.
- [x] Add `sayukiclus recipe write crest-sample`.
- [x] Add `sayukiclus recipe write orca-opt`.
- [x] Add `sayukiclus recipe write orca-sp`.
- [x] Add `sayukiclus recipe write orca-freq`.
- [x] Add `sayukiclus recipe write gaussian-optfreq`.
- [x] Add `sayukiclus recipe write orca-final-sp`.
- [x] Add `workflow --source isostat` for pure config-first post-processing.
- [x] Add `sayukiclus recipe write final-free-energy`.
- [x] Add `sayukiclus recipe write standard-free-energy`.
- [x] Add `sayukiclus thermo orca` / `sayukiclus shermo orca`.
- [x] Add `[thermo]` config and `workflow --source thermo`.
- [x] Add `sayukiclus script write --config sayuki.toml --output run-sayuki.sh`.
- [x] Keep generated wrapper scripts Linux/POSIX-only while the packaged
  production target is Linux servers; do not add Windows batch/PowerShell
  generation until there is a real Windows deployment target.
- [x] Acceptance gate: a new user can start from an example config, dry-run it,
  and launch a workflow without reading a long CLI command first.

### Phase 9: HPC Scheduler Dispatch

- [ ] Status: in progress.
- [x] Add `--scheduler local|slurm|pbs` for `run` and `workflow --source run`.
- [x] Keep local execution as the default path.
- [x] Add generated Slurm/PBS array scripts so users do not have to hand-write
  scheduler scripts.
- [x] Add hidden `sayukiclus run-worker --frame-dir ...` so array jobs call
  back into SayukiClus instead of duplicating backend logic in shell.
- [x] Add `--scheduler-submit` for explicit `sbatch`/`qsub` submission.
- [x] Add `--scheduler-collect` for collecting finished frame directories into
  `isomers.xyz`.
- [x] Add `[scheduler]` config with kind, submit, collect, array throttle,
  queue/partition, account, walltime, memory, CPUs, prelude, job name, and
  worker binary path.
- [x] Infer per-task CPU requests from backend parallelism:
  `[xtb].parallel`, `[gaussian].nprocshared`, and `[orca].pal`.
- [x] Set worker thread environment for shared-memory backends:
  xTB/Gaussian use OMP/MKL/OpenBLAS thread values, ORCA defaults those thread
  variables to `1` so `%pal` ranks do not oversubscribe.
- [x] Add fake Slurm worker/collect integration tests without requiring Slurm
  in CI.
- [x] Add real Slurm smoke on server.
- [ ] Add real PBS smoke on server or document site-specific PBS dialect
  differences.
- [ ] Add richer queue-status inspection once real scheduler behavior is
  validated.
- [x] Acceptance gate: the current dev binary can prepare/worker/collect fake
  Slurm/PBS smoke workdirs and can submit, run, and collect real Slurm
  xTB/ORCA/Gaussian jobs on `sayuki`, including the standard Gaussian optfreq
  + ORCA single-point + `thermo combine` dopamine smoke. The prerelease binary
  passed release smoke, but the fuller server-validation script requires
  post-release fixes.

### Deferred: Shermo And Generator Parity

- [ ] Status: partially implemented for ORCA/Gaussian RRHO/qRRHO, broader parity deferred.
- [x] Add first independent ORCA/Gaussian RRHO/qRRHO thermochemistry write-back.
- [ ] Keep Shermo as an external comparison/companion for full
  thermochemistry/free-energy work until SayukiClus has validated real cases,
  more specialized standard-state variants, and ensemble behavior.
- [x] Write a Shermo interop/replacement design document.
- [x] Define how corrected Gibbs/free energies should interact with
  `isostat` sorting, reports, and XYZ comment keys.
- [x] Add first high-level single-point plus frequency-correction combiner.
- [x] Add first external table import helper for Shermo/GoodVibes/user-script
  values.
- [x] Validate the first Gaussian qRRHO implementation against Shermo 2.6 on
  the dopamine server smoke logs and document remaining gaps.
- [x] Add independent `sclZPE`/heat/entropy/CV-style scale factors if strict
  Shermo reproduction becomes a supported goal.
- [x] Write a `gentor`-like generator design document.
- [x] Write a `genmer`-like generator design document.
- [x] Implement first explicit-torsion `sayukiclus generate gentor` prototype
  after the dopamine CREST/backend/server validation work started.
- [x] Implement simple automatic rotatable-bond detection for `generate gentor`
  after the explicit generator path.
- [ ] Improve metal/aromatic rotor perception and implement `genmer` only after
  the current generator path has production feedback.

### Short-Term Plan: Shermo Alignment And Standard Route

- [x] P0: Add Shermo-style independent vibrational scale controls:
  `--zpe-scale`, `--heat-scale`, `--entropy-scale`, and a reserved/implemented
  `--cv-scale`, while keeping `--freq-scale` as the shortcut that sets all of
  them together.
- [x] P1: Turn the dopamine Shermo 2.6 comparison into a small regression
  fixture with tolerances for `ZPE`, `Gcorr`, `G`, and `S`, without putting the
  full server logs into normal CI.
- [x] P2: Add `source_frame` or explicit ID alignment for `thermo import` and
  `thermo combine`, so filtered/reordered/recovered ensembles do not rely only
  on frame order.
- [x] P3: Add smoother standard-route recipes or templates for
  Gaussian optfreq -> ORCA single-point -> `thermo combine` ->
  `isostat --energy-key G`.
- [x] P4a: Add first standalone `generate gentor` prototype for explicit torsion
  lists, fixed seeds, collision filtering, `traj.xyz`, and report output.
- [x] P4b: Add opt-in simple automatic rotatable-bond detection for
  `generate gentor`.
- [x] P4c: Add optional light distance-fingerprint duplicate filtering for
  `generate gentor`.
- [x] P4d: Add first `--rotor-mode chemical` for automatic gentor torsions,
  skipping short, amide-like, and simple conjugated central bonds.
- [ ] P4e: Return to real-server ASE smoke and then continue generator work
  with metal/aromatic rotor edge cases and `genmer`.

## Test Plan

- [x] Unit tests cover sample command planning.
- [x] Unit tests cover CREST output discovery.
- [x] Unit tests cover config precedence.
- [x] Unit tests cover constraint path handling.
- [x] Unit tests cover reference topology behavior.
- [x] Unit tests cover subrmsd-style atom subset parsing and comparison.
- [x] Unit tests cover PCA report coordinates and atom exclusion parsing.
- [x] Integration tests cover fake CREST writing `crest_conformers.xyz`.
- [x] Integration tests cover `sample`.
- [x] Integration tests cover `sample -> isostat`.
- [x] Integration tests cover `workflow`.
- [x] Integration tests cover `isostat --pca --pcaex` report output.
- [x] CLI integration tests are split by command family.
- [x] CLI smoke target: `sayukiclus sample --dry-run`.
- [x] CLI smoke target: `sayukiclus isostat --mode cregen`.
- [x] CLI smoke target: `sayukiclus doctor --crest`.
- [x] CLI smoke target: `scripts/smoke-release.sh` with a local binary.
- [x] Server validation smoke target: `scripts/server-validation-smoke.sh`
  with a local binary.
- [ ] CLI smoke target: `sayukiclus doctor --crest --strict` with real CREST
  installed.
- [ ] Server acceptance: download the release binary and run without Rust
  installed.
- [ ] Server acceptance: verify fake backend smoke tests on Linux.
- [ ] Server acceptance: verify real xTB smoke tests on Linux.
- [ ] Server acceptance: verify real CREST smoke tests on Linux.
- [x] MLFF smoke target: fake ASE script through `sayukiclus run`.
- [x] MLFF smoke target: fake ASE sampler through `sayukiclus sample`.
- [ ] Future MLFF smoke target: fake MAPLE CLI through `sayukiclus run`.
- [ ] Server acceptance: real ASE MLFF smoke test.
- [ ] Server acceptance: real ASE sampling smoke test.
- [ ] Future server acceptance: real MAPLE smoke test.
- [x] Future unit tests: `--frames` parser covers single frames, ranges,
  comma/space mixed input, dedup/sort, invalid zero, descending ranges, and
  out-of-range selections.
- [x] Future integration tests: fake backend with `--frames 2,4-5` only
  creates and collects selected frames.
- [x] Future integration tests: partial run followed by
  `--append --frames ...` produces the expected final `isomers.xyz`.
- [x] Future integration tests: `workflow --source run --frames ... --append`
  matches `run` behavior.

## Sources

- [x] CREST command, runtype, and CREGEN keywords reviewed:
  <https://crest-lab.github.io/crest-docs/page/documentation/keywords.html>
- [x] CREST 3 TOML input model reviewed:
  <https://crest-lab.github.io/crest-docs/page/documentation/inputfiles.html>
- [x] Standard iMTD-GC workflow and CREGEN thresholds reviewed:
  <https://crest-lab.github.io/crest-docs/page/examples/example_1.html>
- [x] Constraint behavior and `--cinp` reviewed:
  <https://crest-lab.github.io/crest-docs/page/examples/example_4.html>
- [x] ASE optimizer and calculator docs reviewed:
  <https://ase-lib.org/ase/optimize.html>
- [x] ASE calculator interface docs reviewed:
  <https://ase.gitlab.io/ase/ase/calculators/calculators.html>
- [x] MAPLE installation, quick start, input/output, and optimization docs
  reviewed:
  <https://www.maplechem.org/tutorials/installation.html>,
  <https://www.maplechem.org/tutorials/quickstart.html>,
  <https://www.maplechem.org/tutorials/input_output.html>,
  <https://www.maplechem.org/tasks/opt/optimization.html>
- [x] Public Molclus FAQ reviewed:
  <https://www.umsyar.com/730>
- [x] Public discussion of Molclus external backend and clustering behavior
  reviewed:
  <https://www.researchgate.net/post/How_to_get_the_center_structure_of_the_primary_cluster_of_a_few_conformers>
- [x] Literature example using Molclus `gentor`, MOPAC PM7, and `isostat`
  reviewed:
  <https://pmc.ncbi.nlm.nih.gov/articles/PMC9482987/>

## Assumptions

- [x] New work lands on `dev` first.
- [x] `main` remains the stable release branch.
- [x] The first sampling implementation calls an external CREST binary.
- [x] SayukiClus does not reimplement CREST's iMTD-GC algorithm in the first
  sampling phase.
- [x] `sample` is a standalone command.
- [x] CREST should not be hidden behind `run --backend crest`.
- [x] The previous Python prototype remains reference-only under
  `reference/python/`.
- [x] MLFF support should call external Python/MAPLE tooling first; native Rust
  model inference is outside the first MLFF phase.
