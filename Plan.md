# SayukiClus Active Plan

Updated: 2026-06-12.

This file is the current decision source for active development after
`v0.4.0-alpha.1`. The completed v0.4 alpha roadmap was archived to
`docs/archive/roadmap-v0.4-alpha.md`.

## Current Goal

Prepare the codebase for maintainable post-alpha development while keeping the
config-first workflow approachable for new users.

The large internal refactor and first documentation rewrite are complete. The
immediate priority is now post-alpha product UX cleanup: keep the config-first
workflow approachable, remove unnecessary filename assumptions, and continue
making TOML task files read like user-facing workflow descriptions rather than
internal structs.

## Refactor Rules

- Keep `dev` as the implementation branch; merge to `main` only after user
  confirmation.
- Keep each refactor commit behavior-preserving and small enough to revert.
- Run focused tests after each extraction and full checks at phase boundaries:
  `cargo fmt -- --check`, `cargo clippy --all-targets -- -D warnings`, and
  `cargo test`.
- Do not introduce a CLI parser dependency during the first refactor pass.
  Keep the existing hand-written parser behavior, then evaluate `clap`
  separately after module boundaries are clean.
- Add comments for module boundaries, compatibility constraints, important
  implementation principles, and non-obvious algorithms. Favor enough context
  for future collaborators to maintain the code without reverse-engineering
  intent; still avoid comments that merely restate self-explanatory statements.

## Phase R1: Split CLI Entrypoint

Goal: shrink `src/main.rs` from a mixed parser/executor/project-doctor module
into a thin binary entrypoint plus `src/cli/` modules.

- [x] Move shared CLI parsing helpers and value parsers into `src/cli/parse.rs`.
- [x] Move help text into `src/cli/help.rs`, preserving current output text.
- [x] Move CLI output helpers into `src/cli/output.rs`.
- [x] Move writer command parsers into `src/cli/writers.rs`.
- [x] Move command execution wrappers into `src/cli/commands/`.
  - [x] Writer commands: `init`, `project`, `recipe`, `script`.
  - [x] Utility commands: `inspect`, `run-worker`.
  - [x] Standalone `isostat`.
  - [x] Standalone `sample`.
  - [x] `run`.
  - [x] `workflow`.
  - [x] `generate`.
  - [x] `thermo`.
  - [x] `doctor`.
- [x] Move workflow/stage/project command handling out of `main.rs`.
  - [x] Workflow parser and executor live in `src/cli/commands/workflow.rs`.
  - [x] Stage command parser and executor.
  - [x] Project-stage helper planning.
- [x] Move project doctor checks out of `main.rs` into a focused module.
- [x] Move `generate gentor` / `generate genmer` parser into the generate
  command module.
- [x] Move `thermo` parser into the thermo command module.
- [x] Move `doctor` parser into the doctor command module.
- [x] Leave `src/main.rs` responsible only for argument dispatch, error
  printing, and process exit.

Acceptance checks:

```bash
cargo test --test cli_init --test cli_project --test cli_stage --test cli_recipe --test cli_script --test cli_doctor
cargo test --test cli_workflow
cargo test --test cli_generate_gentor --test cli_generate_genmer
cargo test --test cli_thermo
cargo run -- --help
cargo run -- run --help
cargo run -- generate gentor --help
cargo run -- generate genmer --help
cargo run -- workflow --config examples/sayuki.toml --dry-run
cargo run -- doctor --config examples/sayuki.toml --crest
```

## Phase R2: Split Generator Module

Goal: split `src/generate.rs` into gentor/genmer domains and shared geometry
helpers without changing public entry points.

- [x] Keep public APIs `run_gentor`, `run_genmer`, `gentor_report_text`,
  `genmer_report_text`, and existing option/spec types available from
  `sayuki_clus::generate`.
- [x] Move compact generate spec parsers into `src/generate/parse.rs` and
  re-export the existing public parser functions.
- [x] Move deterministic generator RNG into `src/generate/rng.rs`.
- [x] Move shared point/vector/distance primitives into
  `src/generate/geometry.rs`.
- [x] Move shared element/radius heuristics into `src/generate/chemistry.rs`.
- [x] Move bond graph, torsion rotation, and collision helpers into
  `src/generate/bonding.rs`.
- [x] Move shared generator report file writing into
  `src/generate/report_io.rs`.
- [x] Move shared distance fingerprint dedup helpers into
  `src/generate/fingerprint.rs`.
- [x] Move gentor parsing, validation, rotor detection, frame generation, and
  reporting into `src/generate/gentor.rs` plus small helper modules.
- [x] Move genmer parsing, validation, placement, region checks, dedup, quotas,
  diagnostics, and reporting into `src/generate/genmer.rs` plus small helper
  modules.
- [x] Move shared geometry, bonding, fingerprint, vector, and deterministic RNG
  helpers into focused internal modules.

Acceptance checks:

```bash
cargo test --test cli_generate_gentor --test cli_generate_genmer
cargo test generate::
cargo run -- generate gentor --help
cargo run -- generate genmer --help
```

## Phase R3: Split Config And Tests

Goal: separate config parsing/application concerns and make integration tests
searchable by feature.

- [x] Split `src/config.rs` into parser, section application, resource mapping,
  and compatibility validation modules.
  - [x] Move lightweight config syntax parsing into `src/config/parser.rs`.
  - [x] Move `[resources]` resolution and compatibility checks into
    `src/config/resources.rs`.
  - [x] Move `run` and backend section application into `src/config/run.rs`.
  - [x] Move `sample`, CREST, and ASE-MD section application into
    `src/config/sample.rs`.
  - [x] Move `gentor` and `genmer` section application into
    `src/config/generate.rs`.
  - [x] Move `isostat` section application into `src/config/isostat.rs`.
  - [x] Move `thermo` section application into `src/config/thermo.rs`.
  - [x] Move config value coercion and typed error formatting into
    `src/config/value.rs`.
- [x] Keep config aliases and precedence behavior unchanged.
- [x] Split `tests/cli_misc.rs` into init/project/stage/recipe/script/doctor
  test files.
- [x] Split `tests/cli_generate.rs` into gentor and genmer test files, with
  shared fixtures in `tests/common`.

Acceptance checks:

```bash
cargo test --test cli_init --test cli_project --test cli_stage --test cli_recipe --test cli_script --test cli_doctor
cargo test --test cli_generate_gentor --test cli_generate_genmer
cargo test
```

## Phase R4: Documentation And Maintenance Notes

- [x] Update `AGENTS.md` after the new module layout stabilizes.
- [x] Update `docs/cli-reference.*.md` only if user-facing command help changes.
- [x] Add maintenance comments for module boundaries, compatibility constraints,
  important algorithms, chemistry/thermo assumptions, scheduler lifecycle, and
  test fixtures.
- [x] Keep archived roadmaps under `docs/archive/`; do not let historical
  completed checklists grow back into the active `Plan.md`.

## Phase U1: CLI Help Usability

Goal: make the command line friendlier without changing behavior.

- [x] Add a top-level quick-start path and group commands into common commands,
  building blocks, and tools.
- [x] Make `workflow --help` compact and config-first, with `workflow
  --help-all` retaining the full source/backend/scheduler option matrix.
- [x] Make `run --help` compact for the per-frame debugging path, with
  `run --help-all` retaining full backend and scheduler options.
- [x] Add CLI help regression tests so future parser or help refactors do not
  accidentally re-expand the default help output.
- [x] Document `--help-all` in the bilingual CLI reference.

## Phase U2: Production Command And Config Vocabulary UX

Goal: make the normal production path short enough for repeated server work
while keeping low-level commands available for tests, wrappers, and debugging.

- [x] Add short production aliases:
  - [x] `new` for production project creation.
  - [x] `check` for strict project/task preflight.
  - [x] `plan` for stage or single-task dry-run review.
  - [x] `go` for local stage or single-task execution.
  - [x] `submit` and `collect` for scheduler-backed stages.
  - [x] `status` and `retry` for project-stage inspection and failed-frame
    recovery.
  - [x] `final` for the standard final free-energy cleanup chain.
- [x] Keep the production aliases thin wrappers over `project`, `stage`,
  `workflow`, `doctor`, and `inspect` so behavior does not fork.
- [x] Add regression tests for project production aliases, single-task aliases,
  and top-level help grouping.
- [x] Update first-entry documentation to present production commands before
  development/testing/building-block commands.
- [ ] Audit generated TOML files and config docs for user-facing vocabulary.
  Prefer adding readable aliases and documenting those aliases first; keep old
  keys working for compatibility instead of breaking existing projects.
- [ ] Add config parser tests for any new user-facing TOML aliases, especially
  where `[resources]`, stage inputs/outputs, scheduler settings, and backend
  options overlap.

## Phase U4: Flexible Initial Coordinate Inputs

Goal: let users start from common modelling-program coordinate files without
renaming everything to `input.xyz`.

- [x] Add a coordinate input importer for `.xyz`, standard Gaussian/GaussView
  `.gjf` Cartesian blocks, and ORCA `.inp` inline `* xyz charge multiplicity`
  blocks.
- [x] Route initial structure readers through the importer for `run`, `sample`,
  `generate gentor`, and `generate genmer` fragments while keeping `isostat`
  and `thermo` XYZ-only.
- [x] Keep external-program work directories canonical: samplers and frame jobs
  still receive `input.xyz` after import.
- [x] Add config-first input discovery for project stages, production commands,
  and `--config` workflows. Non-interactive runs now explain which
  `[section].input` value to set; interactive terminals can select a candidate
  and have the task TOML updated immediately.
- [x] Keep candidate discovery conservative: only top-level `.xyz`, `.gjf`, and
  `.inp` files beside the active task/project file are considered, and files
  must parse as coordinates.
- [x] Add parser, TOML write-back, and CLI regression tests for the new input
  path behavior.

## Phase U5: Scheduler Pool Supervision And Frame Control

Goal: support shared-cluster Gaussian/ORCA stages that should be submitted once
and controlled inside the allocation instead of re-queuing every troubled frame.

- [x] Add scheduler execution modes: default `array` keeps the existing
  one-array-task-per-frame behavior, while `pool` submits one stage supervisor
  job.
- [x] Generate Slurm/PBS pool scripts that request `jobs * cores_per_job` CPUs
  once and run `sayukiclus run-pool` inside the scheduler allocation.
- [x] Keep CPU ownership honest: SayukiClus does not reserve physical cores by
  itself; Slurm/PBS cgroups/cpuset allocation owns isolation, and the pool only
  limits active frame workers inside that allocation.
- [x] Add pool worker supervision over prepared frame directories, preserving
  per-frame backend inputs, status files, logs, and manifest collection.
- [x] Add low-frequency cancellation markers and heartbeat files for running
  frames. Child process completion is checked quickly; shared-filesystem control
  checks default to `SAYUKICLUS_CANCEL_POLL_SECONDS=30`.
- [x] Add `stop` / `stage stop` to request cancellation for selected frame
  numbers without resubmitting the stage.
- [x] Make `status`/`inspect` distinguish pending, running, cancelled, lost,
  failed, and ok frames so users can identify the problematic frame without
  browsing deep work directories.
- [x] Add scheduler pool, run-pool, and stage stop regression tests.

## Phase U3: Documentation Rewrite And GitHub Wiki

Goal: rewrite user documentation so it reads like a scientific software manual
instead of developer notes. Use ORCA's manual structure as the reference style:
start with a quickstart, then explain essential calculation elements, then
walk through workflows, advanced controls, troubleshooting, and appendices.

- [x] Add an ORCA-style documentation rewrite plan to the repository.
- [x] Add a versioned GitHub Wiki `Home.md` source under `docs/wiki/`.
- [x] Publish the GitHub Wiki home page that points users to the production
  quick start and current release docs.
  - [x] Resolved after initializing the first wiki page through GitHub's web
    UI. Wiki commit authors must use GitHub noreply email because repository
    push protection rejects private author emails.
- [x] Rewrite the first user-facing docs around:
  - [x] Quick Start.
  - [x] Installation.
  - [x] Production projects.
  - [x] Essential concepts: files, stages, resources, schedulers, and
    provenance.
  - [x] Workflow chapters: quick CREST/xTB, Gaussian/ORCA standard route,
    thermochemistry/free energy, server submission/recovery.
  - [x] Building-block reference for `generate`, `workflow`, `run`, `sample`,
    `isostat`, and `thermo`.
  - [x] Backend chapters, troubleshooting, and appendices.
- [x] Expand the Manual and Wiki `generate` and `isostat` chapters with
  design goals, algorithm flow, report interpretation, tuning guidance, and
  implementation limits instead of only listing commands.
- [x] Split the GitHub Wiki source into navigable topic pages with a sidebar:
  quick start, core concepts, production workflows, candidate generation,
  isostat, backends, and failure recovery, with matching Chinese translations.
- [x] Polish Chinese Manual/Wiki terminology so Chinese prose uses Chinese
  concepts first and keeps command names, flags, file names, and unavoidable
  technical identifiers as code or parenthetical annotations.
- [x] Keep development, testing, validation paths, fake backends, and release
  packaging notes out of the main quickstart flow.

## Deferred, Not Current Blockers

- Real MAPLE CLI/server smoke: deferred until a machine with usable MAPLE is
  available.
- Real PBS submit validation: deferred until a suitable PBS site is available.
- Scheduler queue/status inspection: design after more real scheduler behavior
  is observed.
- SMARTS/RDKit rotor perception, full graph-isomorphism deduplication, richer
  host/guest region expressions, active-learning selection, and GPU-specific
  MLFF setup docs remain future work.
