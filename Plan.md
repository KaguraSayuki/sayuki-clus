# SayukiClus CREST Logic Roadmap

## Summary

SayukiClus already covers the first practical Molclus-style loop:

```text
traj.xyz -> frame jobs -> isomers.xyz -> cluster.xyz
```

The current Rust implementation also contains a CREGEN-like post-processing
core in `isostat`: energy windows, RMSD checks, rotational-constant checks,
Boltzmann filtering, and topology filtering are already available.

Compared with the public CREST workflow, the remaining work is not another
optimizer hidden inside `run.rs`. The missing pieces are an independent
sampling stage, CREST-style input and constraint handling, fuller CREGEN parity,
backend interoperability, and release validation on servers without Rust.

The roadmap was originally split into 5 phases. Phase 1 is complete, and the
core Phase 2 `sayukiclus sample` command now exists for external CREST-style
sampling and output collection. Phase 3 is now implemented at the CLI/config
level; real CREST server validation remains pending. Phase 4 now has the
first `sample -> isostat` workflow path and conformer/rotamer split outputs;
basic CREGEN-like reporting and subrmsd-style atom subset controls are
implemented, while PCA remains open.

## Progress Tracker

Updated: 2026-06-08. Checked items are implemented on `dev`; unchecked items
are still pending or require real server validation.

- [x] Phase 1 roadmap file committed.
- [x] Phase 2 standalone `sayukiclus sample` command implemented.
- [ ] Phase 2 real CREST server validation completed.
- [x] Phase 3 `[sample]` / `[crest]` config implemented.
- [x] Phase 3 `--crest-input`, `--crest-cinp`, and `--crest-runtype`
  implemented.
- [ ] Phase 3 real CREST TOML/constraint server validation completed.
- [x] Phase 4 explicit `isostat --mode fast|cregen` implemented.
- [x] Phase 4 explicit `--topology-reference` implemented.
- [x] Phase 4 conformer/rotamer split outputs implemented.
- [x] Phase 4 `sample -> isostat` workflow path implemented.
- [x] Phase 4 optional CREGEN-like text report implemented.
- [x] Phase 4 optional `subrmsd`-style atom subset controls implemented.
- [ ] Phase 4 optional PCA controls implemented.
- [ ] Phase 5 ORCA, Gaussian, MOPAC, and Open Babel adapters implemented.
- [ ] Phase 5 Linux release artifact validated on a server without Rust.
- [ ] Phase 5 `dev` promoted to `main` and release published.

Current next target: finish the remaining Phase 4 optional PCA controls before
moving to backend adapters and release validation.

## Missing CREST Logic

- Sampling/search is not implemented. CREST's main workflow is conformer and
  rotamer ensemble sampling, especially iMTD-GC style searches, while
  SayukiClus currently has a per-frame runner plus ensemble post-processing.
- Full CREST 3 input modeling is not implemented. SayukiClus can pass a CREST
  TOML file through `--crest-input`, but it does not yet parse or generate the
  CREST TOML schema with general settings, `[calculation]`,
  `[[calculation.level]]`, `[dynamics]`, and `[cregen]` sections.
- CREST constraints can be passed through `--crest-cinp`, but advanced
  constraint generation and wall-potential helpers are not implemented.
  Constraints passed through CREST's `--cinp` path affect all internal xTB
  calculations in the CREST workflow, including MD, MTD, optimizations, and
  singlepoints.
- CREGEN parity is incomplete. The core filters, reference/origin topology,
  subrmsd-style atom subsets, conformer/rotamer split outputs, and text reports
  exist, but SayukiClus still needs optional PCA or cluster-analysis helpers.
- Production backend coverage is incomplete. xTB has a first preset, but
  ORCA, Gaussian, MOPAC, Open Babel, and CREST subprocess wrappers still need
  dedicated support and server validation.

## Remaining Phases

### Phase 1: Roadmap File

Status: complete.

- Add this root-level `Plan.md` as the single roadmap for CREST/CREGEN logic.
- Link to `Plan.md` from `AGENTS.md` so future agents do not scatter roadmap
  state across unrelated docs.
- Commit as `docs: add crest logic roadmap`.

Acceptance gate: the roadmap is committed on `dev` and the worktree is clean.

### Phase 2: CREST-like Sampling Command

Status: core command implemented; real CREST server validation is still
pending.

- Add a standalone `sayukiclus sample` command. Do not model CREST as
  `run --backend crest`, because CREST is a sampling workflow rather than a
  per-frame optimizer backend.
- Initial CLI:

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

- Default work root: `.sayukiclus/sample-<timestamp>/`.
- Required controls: `--dry-run`, `--resume`, `--keepdir`, and
  `--collect conformers|rotamers|both`.
- Initial collection behavior: prefer `crest_conformers.xyz`; allow rotamer
  collection from `crest_rotamers.xyz`; preserve collected frame comments and
  extracted energies when possible.

Acceptance gate: a fake CREST command can write `crest_conformers.xyz`, and
`sayukiclus sample` collects it into `sampled.xyz` from any working directory.

### Phase 3: CREST Input And Constraints

Status: CLI/config implementation complete; real CREST server validation is
pending.

- Add `[sample]` and `[crest]` config sections to `sayuki.toml`; CLI options
  keep overriding config values.
- Support:
  - `--crest-input input.toml`
  - `--crest-cinp constraints.inp`
  - `--crest-runtype v3|v4|nci|entropy|screen|mdopt`
  - `--crest-args "..."`
- Resolve or copy relative input, TOML, and constraint paths before entering
  `.sayukiclus/sample-*` so sampling works from arbitrary directories.
- Document that SayukiClus does not automatically generate constraints in this
  phase, and that user-supplied CREST constraints can bias every internal xTB
  calculation in the CREST workflow.

Acceptance gate: `sayukiclus sample --config sayuki.toml --dry-run` shows the
resolved CREST command, input paths, constraint paths, and output collection
plan without creating frame directories.

### Phase 4: CREGEN Parity Improvements

Status: explicit `--mode fast|cregen` and `--topology-reference` entry points
implemented; conformer/rotamer split outputs and optional reports are still
pending.

- Make `isostat` expose explicit sorting modes:

```bash
sayukiclus isostat --mode fast
sayukiclus isostat --mode cregen
```

- Keep the current distance-matrix path as `fast`.
- Use `cregen` mode for the richer CREGEN-like filter stack: energy window,
  RMSD, rotational constants, Boltzmann weight, topology reference checks, and
  future report outputs.
- Add reference/origin topology controls and conformer/rotamer output
  separation.
- Add optional PCA or cluster reports only after the base `cregen` mode is
  stable and tested.
- Extend `workflow` so it can run either `run -> isostat` or
  `sample -> isostat`.

Acceptance gate: example fixtures can produce deterministic `cluster.xyz`,
optional conformer/rotamer outputs, and a summary table in both `fast` and
`cregen` modes.

### Phase 5: Backend, Packaging, Release

- Add dedicated adapters for ORCA, Gaussian, MOPAC, and Open Babel under backend
  submodules. Keep backend-specific command construction out of the generic
  scheduler in `src/run.rs`.
- Complete Linux release documentation and artifact checks for servers without
  Rust.
- Validate on a server with fake backends first, then with real xTB and CREST
  smoke tests.
- After user confirmation, merge or fast-forward `dev` into `main` and publish
  a tagged release from `main`.

Acceptance gate: a release binary can be downloaded from the private GitHub
repository and run the documented smoke tests on a Linux server without a Rust
toolchain.

## Test Plan

- Unit tests: sample command planning, CREST output discovery, config
  precedence, constraint path handling, and reference topology behavior.
- Integration tests: fake CREST backend writes `crest_conformers.xyz`; verify
  `sample`, `sample -> isostat`, and `workflow` behavior.
- CLI smoke tests:

```bash
sayukiclus sample --dry-run
sayukiclus isostat --mode cregen
sayukiclus doctor --crest --strict
```

- Server acceptance: download the release binary, run without Rust installed,
  and verify fake plus real xTB/CREST smoke tests.

## Sources

- CREST command, runtype, and CREGEN keywords:
  <https://crest-lab.github.io/crest-docs/page/documentation/keywords.html>
- CREST 3 TOML input model:
  <https://crest-lab.github.io/crest-docs/page/documentation/inputfiles.html>
- Standard iMTD-GC workflow and CREGEN thresholds:
  <https://crest-lab.github.io/crest-docs/page/examples/example_1.html>
- Constraint behavior and `--cinp`:
  <https://crest-lab.github.io/crest-docs/page/examples/example_4.html>

## Assumptions

- New work lands on `dev` first. `main` remains the stable release branch.
- The first sampling implementation calls an external CREST binary; it does not
  reimplement CREST's iMTD-GC algorithm.
- `sample` is a standalone command. CREST should not be hidden behind
  `run --backend crest`.
- The previous Python prototype remains reference-only under `reference/python/`.
