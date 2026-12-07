# SayukiClus Agent Notes

## Project Direction

SayukiClus is an independent Rust CLI for Molclus-style conformer/cluster
workflows that can run from any directory. It must not depend on Molclus,
BaneTask, BaneLib, or the private `banexyz.cpp` source.

The maintained implementation is the Rust workspace at the repository root:

- Binary: `sayukiclus`, built by the root package `sayuki-cli` from `src/main.rs`
  and `src/cli/`. The integration tests under `tests/`, `examples/`, and
  `scripts/` stay at the root, so their paths did not change with the split.
- `crates/sayuki-core` (`sayuki_core`): pure computation. Structure formats,
  isostat, thermochemistry, and the generators. It takes text and structures and
  returns results, and it must build for `wasm32-unknown-unknown`.
- `crates/sayuki-engine` (`sayuki_engine`): everything that touches files,
  programs, or schedulers: task files, runs, sampling, scheduler scripts, and
  the file readers and writers for core's computations.
- `crates/sayuki-web` (`sayuki_web`): the offline HTML pages, built from core
  results; it also builds for wasm.

The old Python prototype has been removed. Keep the maintained implementation
in this workspace. Python files may exist only as external bridge examples,
such as ASE scripts, not as a second SayukiClus implementation.

The active roadmap is tracked in `Plan.md`. Use it as the decision source for
post-release refactoring and new work. Completed historical roadmap snapshots
live under `docs/archive/`; the v0.4 alpha roadmap was archived as
`docs/archive/roadmap-v0.4-alpha.md`.

The 1.0 overhaul in `docs/v1-overhaul.zh.md` was adopted on 2026-12-05. It
replaces the project/stage task-file model with one `job.toml` per job and a
`site.toml` that works with user permissions only; splits the crate into a
`sayuki-core` (pure computation that must build for wasm), `sayuki-engine`,
`sayuki-cli`, and `sayuki-web` workspace; adopts `serde`, `toml`, `toml_edit`,
and `clap`; and lets offline HTML pages compute only through core compiled to
wasm. Milestone M1 has landed the workspace, a pure core that CI builds for wasm,
and serde on core's structure model. M2 has landed the job model beside the 0.4
commands: `job.toml` and `site.toml` through `toml` and `toml_edit`, job state
with stable structure IDs, the convergence gate, and a local executor, reached
through the interim `sayukiclus job` and `sayukiclus site` commands. M3 has
landed batches with a wrap-up after each, locally or as a Slurm/PBS array and a
wrap-up job, `retry`/`accept`/`drop`, pilots, opt-in automatic advance, scheduler
mail, and `site init` with its compute-node probe; its exit, the standard route
on dopamine and a Cu(I) model in review mode on real Slurm, has passed. `clap`
arrives with the new command set in M4, which also retires the 0.4 project and
stage files; until then the 0.4 config and command-line parsers stay, because
replacing them earlier would change their error and help text. The rules and module layout below describe the
current code and stay in force until the milestone that replaces each part
lands. Update them as the code changes, not ahead of it.

Three rules from the overhaul apply now, to 0.4 fixes as well as new code:

- A structure counts as finished only with positive convergence evidence from
  its program, such as its own optimization-converged marker. Missing evidence
  or unfamiliar output holds the structure; it is never passed to the next
  stage, and an optimization never falls back to its input geometry.
- The default is review: nothing may start the next step without a person,
  unless a job explicitly opts into automatic advance, which still obeys the
  rule above.
- Site and cluster settings must work with user permissions only, with no root
  or system administrator.
- The repository is public. Real program logs, structures, and anything about
  users or their servers never enter it. Test fixtures built from real logs keep
  only the lines a test needs, with paths, user names, and host names replaced
  by placeholders.

The current user-facing UX direction is production-command first and
config-first underneath: present project directories and TOML files as the
durable task state, but teach users the short production commands first:
`new`, `check`, `plan`, `go`, `submit`, `collect`, `status`, `failed`, `log`,
`retry`, and `final`. `isostat` is also a first-class entry point, because
cleaning an existing ensemble needs no project. Above those sits the numbered
menu, `sayukiclus` alone at a terminal, for users who should not need to learn
any of this. It is a front end only: every action calls a production command and
every setting lands in the task files. Treat `project`, `stage`,
`workflow`, `doctor`, `init`, `recipe`, and long CLI forms as lower-level
building blocks for
development, testing, debugging, wrappers, and custom automation. TOML field
names are also part of the user interface; prefer readable user-facing aliases
in new docs and generated templates while keeping older/internal keys
compatible unless an explicit migration is planned.

## Rust Module Layout

Paths below are relative to the crate that owns them: `core/` stands for
`crates/sayuki-core/src/`, `engine/` for `crates/sayuki-engine/src/`, `web/` for
`crates/sayuki-web/src/`, and `src/` is the root `sayuki-cli` package.

- Core purity: `crates/sayuki-core/clippy.toml` and `crates/sayuki-web/clippy.toml`
  forbid file-system, process, environment, clock, and thread calls, because a
  wasm build compiles them and only fails at run time. Core functions take text
  and return results; where a computation needs files partway through, as the
  generators do, it calls a trait the engine implements (`GeneratorFiles`).
  Core unit tests may use files through `core/test_support.rs`.
- Shared module names: `engine/xyz.rs`, `coordinates.rs`, `text_file.rs`,
  `isostat.rs`, `generate.rs`, and `thermo.rs` each re-export the core module of
  the same name and add only reading and writing, so engine and CLI code import
  one module. Keep decisions in core and file handling in these wrappers.
- `engine/safe_write.rs`: atomic same-directory replacement for generated files.
- `engine/run.rs`: frame scheduling, job execution, collection into `isomers.xyz`.
- `engine/run/backend.rs`: backend preset dispatch, command template rendering,
  charge / multiplicity / UHF resolution. Keep external-program logic in
  backend submodules such as `engine/run/backend/xtb.rs`,
  `engine/run/backend/orca.rs`, `engine/run/backend/gaussian.rs`,
  `engine/run/backend/mopac.rs`, `engine/run/backend/openbabel.rs`, and
  `engine/run/backend/ase.rs`.
- `engine/run/backend/diagnose.rs`: turns a failed frame's log into its reason and
  advice, from tables of real program messages in each backend module. It only
  reads text: whether a frame failed stays with exit status and `log_failure`.
- `engine/run/manifest.rs`: `status.json` and `manifest.json` read/write.
- `engine/run/inspect.rs`: offline inspection of completed or failed run
  directories.
- `engine/run/cleanup.rs`: safe cleanup/archive selection for generated
  `frame_XXXXXX` work directories. Keep path safety checks, active-frame
  protection, and the rule that cleanup must not rewrite `manifest.json` or
  `status.json` here rather than in project/stage command code.
- `engine/run/scheduler.rs`: Slurm/PBS/local scheduler planning. Keep scheduler
  script generation here, and keep backend chemistry out of generated shell
  scripts. Array jobs should call `sayukiclus run-worker` for frame execution,
  and a stage job for a whole stage such as CREST should call `sayukiclus go`.
  ORCA requests Slurm task slots (`--ntasks`) because `%pal` runs through
  `mpirun`; thread-based backends keep `--cpus-per-task`.
- `engine/run/scheduler_state.rs`: internal `scheduler.json` read/write for
  prepared/submitted/collected scheduler stages. This is operational state for
  status display, not a user-authored config format and not a replacement for
  `manifest.json` or per-frame `status.json`.
- `engine/run/scheduler_query.rs`: best-effort Slurm/PBS queue-state lookup for
  status commands. Missing commands, purged jobs, non-zero scheduler tools, and
  parse failures must become display states rather than hard command failures.
  Keep `inspect` offline; it must not depend on this module.
- `engine/sample.rs`: standalone sampling command planning, subprocess execution,
  CREST conformer/rotamer collection, and ASE-MD sample collection. Keep
  engine-specific logic in `engine/sample/` modules.
- `src/main.rs`: thin binary entrypoint for top-level dispatch, error printing,
  and process exit.
- `src/cli/menu.rs` and `src/cli/menu/`: the guided menu. `next.rs` turns the
  rows `status` prints into one recommended step, `settings.rs` maps a few
  decisions onto the task files that hold them, `job_script.rs` reads site facts
  from a user's Slurm/PBS script (`site init --from` uses it too, until M4 moves
  it there), `profile.rs` keeps per-user answers, and
  `ui.rs` owns all input, and `generate.rs` asks a few questions and calls
  `generate`. Keep the menu free of execution logic, and keep its files the only
  state: it must read everything back from the task files.
- `core/text_file.rs` and `engine/text_file.rs`: decoding for files people edit
  (BOM, UTF-16, legacy code pages), and the read. Anything a person may have
  saved in Notepad is read through them.
- `engine/config/edit.rs`: line-level edits that preserve comments, ordering, and
  legacy-encoded bytes in hand-edited files.
- `src/cli/`: hand-written CLI parsing, help text, command execution wrappers,
  writer commands, and project-doctor plumbing. Keep parser compatibility
  comments close to the command modules; `clap` arrives with the new command
  set of milestone M4, not piecemeal before it.
- `core/generate.rs`: public generator option/spec/result types and re-exports.
  Keep Molclus `gentor`/`genmer` parity work in `core/generate/` submodules,
  not in `run.rs`, `sample.rs`, or backend adapters.
- `core/generate/files.rs`: `GeneratorFiles`, the only way the generators reach
  files, and `GeneratorPath`. The generators decide when to read, recheck paths,
  and write; implementations decide only how.
- `engine/generate.rs` and `engine/generate/path_safety.rs`: `DiskFiles`,
  `run_gentor`, `run_genmer`, and the path checks that refuse an output that is
  also an input, two outputs naming one file, or an output behind a symlink.
- `core/generate/gentor.rs`: torsion-based generation, auto-rotor perception,
  collision/dedup rejection, and gentor reports.
- `core/generate/genmer.rs`: fragment assembly, host/guest regions,
  pair-distance constraints, quotas, dedup modes, diagnostics, and genmer
  reports.
- `core/generate/geometry.rs`, `bonding.rs`, `chemistry.rs`,
  `fingerprint.rs`, `rng.rs`, and `parse.rs`: shared generator
  internals. Keep comments on 0-based internal indices vs 1-based user labels,
  deterministic RNG, bonding cutoffs, and approximation limits.
- `core/isostat/permutation.rs`: permutation-invariant RMSD and the superposition
  behind it. It knows nothing about energies, thresholds, or clustering policy.
- `core/isostat/sweep.rs`: threshold grids, per-point cluster counts, and plateau
  summaries. Every grid point must go through `leader_clusters`; never add a
  second duplicate test here.
- `core/isostat/export.rs`: JSON/TSV views of `IsostatResult`, member
  alignment, and member-frame extraction. Exports report decisions and must not
  make them. JSON goes through its small `Json` type, which fixes the layout
  until the 1.0 report replaces this export in M4.
- `engine/isostat.rs`: `analyze_isostat`, `run_isostat`, the text report, and
  `run_isostat_outputs`, which validates a request before the first file is
  written, including that no two outputs name the same file.
- `web/isostat_html.rs` and `web/isostat_report_template.html`: the offline
  single-file report. Rust computes and the page displays: the template must not
  compare structures, perceive bonds, or fit anything, must build its DOM with
  `textContent`, and must not load anything from outside the file.
- `core/thermo.rs`: Gaussian and ORCA frequency-log parsing, RRHO/qRRHO,
  single-point combination, table import, and ensembles, on text and frames.
- `core/evidence.rs`: what a CREST, xTB, Gaussian, or ORCA log says about
  convergence, and the verdict for the step that ran: converged, unconverged, or
  failed. Unknown output is unconverged, never converged. Every marker comes from
  a real log or the program's source; a new wording gets its own line and fixture,
  never a looser match.
- `core/topology.rs`: bond graphs with metal-aware cutoffs, pair overrides such as
  `Pd-N`, and the bonds and metal coordination a step changed.
- `core/gate.rs`: the suspicious checks on a converged structure (topology,
  imaginary frequencies at minima, `<S**2>`, stability) and `decide`, which turns
  a verdict and its findings into one of the four structure states.
- `core/solvent.rs`: the solvent table that maps one name onto each program's
  keyword, shared by the job model and the 0.4 menu.
- `engine/job.rs` and `engine/job/`: the 1.0 job model. `spec.rs` reads
  `job.toml` and expands presets; `site.rs` owns `site.toml`, its lookup order,
  and `site import`/`export`; `state.rs` owns `.sayuki/state.json`, structure IDs,
  and the job lock; `method.rs` resolves and fills method templates; `program.rs`
  holds the four program adapters; `keep.rs` selects through isostat; `check.rs`
  holds the preflight checks. `results.rs` rebuilds `results/` from the state
  alone and decides nothing. `executor.rs` runs a step in batches recorded in
  the state before anything starts, wraps each batch up through the gate, and
  decides the advance: review stops, a pilot stops, and auto goes on only while
  `max_held` allows. `scheduler.rs` writes and submits the Slurm/PBS array and
  wrap-up jobs, with `afterany` and a fallback to `status`/`go` when dependencies
  are refused, and looks queues up best effort. `review.rs` holds `retry`,
  `accept`, and `drop`, which change only the latest step. `report.rs` prints
  `status` and the summaries. `probe.rs` is `site init`'s compute-node probe: the
  job only writes plain files, and `site probe` judges them on the login node.
  The job model must not reuse the 0.4 `run`, `stage`, or `project` modules,
  which M4 retires.
- `engine/thermo.rs`: finds each frame's log in a run's frame directories, reads
  the files, and writes the labeled XYZ and the ensemble report.
- `engine/config.rs`: lightweight `SayukiConfig` entrypoint, config section/key
  lookup, typed accessors, and workflow/isostat path getters. It stays on its
  own parser until M4 retires the 0.4 task files; the job model reads `job.toml`
  through serde and never through this module.
- `engine/config/parser.rs`: dependency-free syntax parser for the current
  `sayuki.toml` subset.
- `engine/config/value.rs`: conversion from parser values into typed accessors and
  consistent config type errors.
- `engine/config/resources.rs`: `[resources]` precedence and compatibility
  checks against backend-native and scheduler-native resource keys.
- `engine/config/run.rs`, `sample.rs`, `generate.rs`, `isostat.rs`, and
  `thermo.rs`: section-to-options application for each feature surface. Keep
  aliases and precedence behavior stable unless a user-facing migration is
  intentional and documented.
- Keep new backend-specific logic out of `engine/run.rs` unless it is part of the
  generic scheduler.
- `docs/backend-research.md`: notes from official xTB/CREST docs and the
  current backend roadmap.
- `docs/manual.en.md` and `docs/manual.zh.md`: primary user-facing manual.
  Keep the ORCA-style teaching order here: quickstart, essential concepts,
  production workflows, configuration, backends, generators, thermochemistry,
  troubleshooting, and appendices. Do not put developer validation logs or fake
  backend smoke details in the first user path.
- `docs/index.en.md` and `docs/index.zh.md`: documentation front doors. Keep
  these short and point first to the manual.
- `docs/user-guide.en.md` and `docs/user-guide.zh.md`: scenario-driven workflow
  guide. Keep practical recommendations here, but avoid duplicating the full
  reference tables.
- `docs/cli-reference.en.md` and `docs/cli-reference.zh.md`: complete
  user-facing option reference. Keep these aligned with `sayukiclus --help`
  whenever CLI flags change.
- `docs/config.en.md` and `docs/config.zh.md`: primary TOML reference. Keep
  user-facing vocabulary first and compatibility/internal key notes later.
- `docs/backends.en.md` and `docs/backends.zh.md`: primary backend behavior
  guides for xTB, ORCA, Gaussian, MOPAC, Open Babel, CREST sampling, ASE, and
  deferred MLFF backends.
- `docs/usage.md` and `docs/backends.md`: older supplemental English examples.
  Keep them consistent enough to avoid contradiction, but prefer the manual and
  bilingual docs for new content.
- `docs/packaging.md`: release artifact and private-repository installation
  notes.
- `skills/sayukiclus/`: the agent skill. `SKILL.md` holds the questions and
  approval rules, `references/` the project routes and recovery. Keep its
  commands and version notes in step with the CLI: a change to a production
  command, a stage template, or a failure diagnosis may need a line here. The
  release workflow packages the folder as `sayukiclus-skill.zip`.
- `docs/usability-test.zh.md` and `docs/usability/`: the usability protocol, its
  public materials, and one report per round. Agent sessions and snapshots hold
  real logs and server details and stay out of the repository.
- `docs/wiki/`: generated GitHub Wiki source. The long Wiki pages are a
  synchronized navigation mirror, not a second documentation source. Update
  `docs/manual.*.md`, `docs/backends.*.md`, or `docs/troubleshooting.*.md`
  first, then run `scripts/sync-wiki-docs.sh`; do not manually edit generated
  Wiki pages except when changing the sync script itself.
- `docs/mlff-roadmap.md`: ASE/MAPLE MLFF integration plan.
- `docs/molclus-gap.en.md` and `docs/molclus-gap.zh.md`: current SayukiClus vs
  Molclus parity notes and next gaps.
- `docs/server-validation.en.md` and `docs/server-validation.zh.md`: no-Rust
  server validation checklist for release binaries and real backends.
- `docs/generator-design.zh.md`: `gentor`/`genmer`-style generator design and
  current implementation boundaries.
- `docs/thermochemistry-interop.zh.md`: current ORCA/Gaussian RRHO/qRRHO write-back
  path and remaining Shermo/free-energy boundaries.

## Commenting Expectations

Write enough maintenance comments that another collaborator can preserve the
intended behavior without reconstructing the whole design from commit history.
Comments should explain ownership, invariants, compatibility constraints,
algorithmic choices, and external-program assumptions. They should not merely
repeat what a single assignment or obvious branch already says.

Required comments for future code changes:

- Module boundaries: explain what each new module owns, what it must not own,
  and why the boundary exists. This matters especially for `src/cli/`,
  `core/generate/`, `engine/config/`, `engine/run/backend/`, scheduler modules,
  and anything that moves between core and the engine.
- CLI compatibility: document hand-written parser invariants, accepted legacy
  aliases, config-before-CLI precedence, stable stdout text, and help/output
  behavior that shell wrappers or tests may depend on. If a parser migration is
  attempted later, these comments should make the old behavior visible.
- External backend lifecycle: document how adapters create input files, choose
  fallback geometries, parse energies, handle missing result files, decide
  success/failure, and map units. Add explicit comments for unsupported backend
  tasks such as MAPLE TS/IRC/scan/NEB so they are not reintroduced by accident.
- Scheduler and resume semantics: document asynchronous Slurm/PBS behavior,
  why array jobs call `sayukiclus run-worker`, how collect/resume/append are
  expected to interact, and why backend chemistry should stay out of generated
  scheduler scripts. Document `scheduler.json` as internal operational state
  and keep queue queries best-effort. Never make `inspect` call Slurm/PBS.
- Config and resources: document conflict checks, resource precedence, and any
  non-obvious mapping from `[resources]` or backend-specific config into local,
  Slurm/PBS, xTB, ORCA, Gaussian, CREST, or ASE options.
- Generator principles: comment important `gentor`/`genmer` implementation
  logic, including 0-based internal vs 1-based CLI labels, deterministic RNG
  expectations, rotatable-bond heuristics, chemical rotor exclusions, collision
  rejection, distance fingerprints, dedup modes, symmetry/label equivalence,
  host/guest region tests, pair windows, quotas, and partial-output behavior.
- Geometry and graph algorithms: document assumptions behind bonding cutoffs,
  topology comparisons, RMSD/fingerprint construction, PCA/dihedral features,
  and any approximation that is intentionally lighter than SMARTS/RDKit or full
  graph isomorphism.
- Thermochemistry principles: document RRHO/qRRHO formulas, low-frequency
  damping, scale factors, standard-state corrections, frame alignment rules,
  energy-key provenance, and limitations relative to full Shermo parity.
- File format and provenance rules: document XYZ comment metadata conventions,
  energy-key fallback order, `source_frame` alignment, manifest/status fields,
  and any user-visible default filename that downstream stages rely on.
- Test infrastructure: document shared fixtures, fake backend scripts, temp-dir
  conventions, and any tests that must run serially or avoid shared paths.

When adding comments, prefer a short paragraph before the relevant block or
function. For dense algorithms, add comments at the decision points where a
future maintainer would otherwise need to infer chemical, numerical, scheduler,
or compatibility intent.

## Branch Workflow

- Keep `main` as the stable release branch.
- Implement new features on `dev` first and push `dev` for review/testing.
- Feature branches use plain names, without a tool prefix such as `codex/` or
  `claude/`.
- Merge or fast-forward `dev` into `main` only after the user confirms the
  feature works on the target machine/server.
- Publish releases from `main`, not directly from feature work.
- Release tags use `v*` and trigger `.github/workflows/release.yml`.
- Releases cover the platforms group members use, and no others: static
  `x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl` archives for
  clusters, `aarch64-apple-darwin` and `x86_64-apple-darwin` archives for Macs,
  and `x86_64-pc-windows-msvc` and `aarch64-pc-windows-msvc` zips for Windows
  PCs, plus `SHA256SUMS`. Macs get one archive per processor, not a universal
  binary, to keep each download small. `scripts/package-release.sh` defines the
  archive layout, `.cargo/config.toml` links the Linux builds with `rust-lld`,
  and each archive is smoke-tested on a runner that executes it, the Intel Mac
  build under Rosetta. The Windows smoke tests skip the external-program run,
  which needs a POSIX shell.
- CI runs `scripts/smoke-release.sh` on every push, because the release workflow
  and the installer both depend on it.
- Release archives include `scripts/smoke-release.sh`. The installer
  `scripts/install-release.sh` downloads private GitHub release assets via
  `gh` or `GH_TOKEN`, installs the binary, and runs the no-Rust smoke test by
  default.
- Release notes under `docs/releases/` should not hard-wrap prose or list
  items. Keep each paragraph or bullet item on one source line unless it is a
  fenced code block or a table. GitHub release pages should be updated from the
  same unwrapped notes file when release notes are corrected after publishing.

## Commit Messages

- Use Conventional Commits from now on: `feat:`, `fix:`, `docs:`, `test:`,
  `ci:`, `refactor:`, or `chore:`.
- Commit under the user's own git identity. Do not add co-author trailers for
  AI tools.
- Keep subjects concise and imperative, for example
  `feat: add cregen-style isostat filters`.

## Current Capabilities

- `sayukiclus` at a terminal, or `sayukiclus menu`: the numbered guided menu. All
  interface text is English, the same as every command's output. It creates a
  project in a subfolder from a molecule file (route, charge and spin, solvent,
  cluster settings), or from a multi-structure file, which starts at the Gaussian
  stage: the CREST stage and its files are removed from that project. It can
  generate such a file through `generate gentor` and `generate genmer`. It reads
  cluster settings from a local `#SBATCH`/`#PBS` script, saves them in
  `~/.sayukiclus/defaults.toml` (`SAYUKICLUS_HOME` overrides), then shows progress
  and takes the next step. Settings also cover the Gaussian and ORCA method and
  basis set and the sampling temperature and length; `refresh_descriptions` rebuilds
  the `thermo combine` labels and stage summaries from the templates after each
  change, so they cannot go stale. It writes a `module load` line only when the
  program is not ready and a module system exists. Piped or captured, bare
  `sayukiclus` still prints help.
- `sayukiclus new`: short production entry point for project scaffolds. By
  default it writes the full Gaussian/ORCA production project; `--quick` writes
  the CREST/xTB prescreening project. It is a thin wrapper over `project init`
  and should not grow a separate execution model.
- `sayukiclus check`: short strict preflight. In a project directory it checks
  `sayuki.project.toml`; in a single-task directory it checks `sayuki.toml`.
  Project checks stay side-effect free but look stage programs and
  `sbatch`/`qsub` up in PATH: a missing program fails unless `setup` or
  `[scheduler].prelude` may provide it at run time, which only warns because
  `module load` cannot be verified from a login shell. An `orca` that is the
  GNOME screen reader fails the same way, from a read of the file, never a run.
  Slurm stages are also compared with read-only `sinfo`: a missing partition or
  a job larger than a node fails, and no `sinfo` only warns. A queued stage with
  no memory or time limit warns, because its job script then has no such line. They also compare a
  `.gjf`/`.inp` input's charge and spin with the stage settings. `go`, `submit`,
  `collect`, and `final` name the earlier stage to run when an input is missing.
- `sayukiclus plan`: short dry-run review. In project mode it previews a stage
  via `stage dry-run`; in single-task mode it previews a TOML task via
  `workflow --config ... --dry-run`.
- `sayukiclus go`, `submit`, `collect`, `status`, `failed`, `log`, `retry`,
  and `final`: short production aliases over `stage run`, `stage submit`,
  `stage collect`, project/stage status, `stage failed`, `stage log`,
  `stage retry --failed`, and the standard final free-energy cleanup chain.
  Project `status` prints
  `STAGE COMMAND SCHED JOB QUEUE FRAMES OUTPUT NEXT`; `--no-query` skips
  Slurm/PBS queue commands and reads local SayukiClus state only. Pending frames
  whose job has left the queue show as `never-started` with NEXT `retry`, plus the
  last line of the job log. That reading needs the queue, so it is computed in
  `status`/`failed`/`retry` and never written to frame records. `failed`
  lists failed/cancelled/lost frames for retry planning, and `log <stage>
  <frame>` reads one frame's `run.log` path/tail offline without querying the
  scheduler. `failed`, `log`, `retry`, and `collect` state the reason read from
  each log by `diagnose_log`. `retry --from-last-geometry` leaves `restart.xyz` in
  the frame directory for the next preparation to start from once. `collect` warns
  about imaginary frequencies in Gaussian/ORCA logs, ahead of the thermo stage,
  and prints one `Frequencies:` line naming the frames read and each imaginary
  count, also when there is none. The count comes from the frequency table, never
  Gaussian's `Low frequencies ---` line, which agents misread as a count.
- `sayukiclus submit <sample stage>`: submits the whole stage as one job whose
  script runs `sayukiclus go <stage>`, recorded in the work directory's
  `scheduler.json` with mode `stage`. Without `[scheduler]` it refuses rather
  than run on the current machine. `status` shows such a stage as `wait` until
  the output appears, or `inspect` once the queue says the job ended without one.
  `collect` on such a stage sets `SampleOptions::collect_only`: it reads back the
  sampler output the job wrote and reruns `isostat`, never starts the sampler,
  and refuses while the job is still in the queue.
- `sayukiclus collect <stage> --allow-failed`: continues to `isostat` with the
  frames that worked. Plain `collect` still stops on the first failed frame.
- `sayukiclus init`: writes starter config-first task files. `--template`
  accepts `xtb`, `crest`, and `ase`; `-o/--output` selects the target path;
  existing files are not overwritten unless `--force` is passed; `--print`
  writes the template to stdout without creating a file.
- `sayukiclus recipe`: lists and writes named stage recipes. `recipe list`
  shows available recipes. `recipe write xtb-preopt` writes an xTB
  preoptimization task file, `recipe write gxtb-refine` writes a preliminary
  gas-phase g-xTB refinement/reranking task file, and `recipe write
  crest-sample` writes a CREST sampling task file. `recipe write orca-opt`
  writes an ORCA DFT optimization
  task file that reads `outputs/cluster.xtb.xyz`, `recipe write orca-sp`
  writes a high-level ORCA single-point task file, and `recipe write orca-freq`
  writes an ORCA frequency-check task file; both ORCA follow-up recipes read
  `outputs/cluster.orca.xyz`. `recipe write gaussian-optfreq` writes the
  standard-route Gaussian `Opt Freq` stage, `recipe write orca-final-sp` writes
  ORCA high-level single points on Gaussian opt/freq geometries, and
  `recipe write standard-free-energy` writes final `isostat` cleanup after
  `thermo gaussian` plus `thermo combine`. `recipe write final-free-energy`
  writes a `source = "thermo"` task file that reads ORCA frequency logs, writes
  `G=` labels into `outputs/isomers.free-energy.xyz`, and then runs final
  CREGEN-like cleanup. All recipes use staged output paths under `outputs/`.
  Recipe writes follow the same no-overwrite-by-default, `--force`, and
  `--print` behavior as `init`.
- `sayukiclus script write`: writes Linux/POSIX shell wrappers around
  `workflow --config`. Windows batch/PowerShell wrapper generation is not in
  scope while the packaged production target is Linux servers.
- `sayukiclus isostat`: reads multi-frame `isomers.xyz`, clusters structures
  using energy plus element-resolved sorted distance fingerprints, computes
  Boltzmann weights with mirror degeneracy, and writes `cluster.xyz`. Frames are
  filtered by topology before the energy window, and an empty result is an
  error. It also has optional energy-window, permutation-invariant RMSD
  (`core/isostat/permutation.rs`), rotational-constant, Boltzmann-weight,
  cumulative-population, and topology filters. `--mode fast` makes the
  fingerprint the gate and lets RMSD and rotational constants only tighten it.
  `--mode cregen` applies the RMSD and rotational rules and defaults of CREGEN,
  including the mirror image, and ignores `--geom-thresh`. Weights are computed
  once and never renormalized, so `--top` and population filters report the same
  values. Explicit `--energy-key G` never falls back to unlabeled energies, mixed
  energy kinds are an error, and free energies supply the Boltzmann temperature.
  `--topology-reference <path>` can compare candidate structures against an
  explicit reference/origin `.xyz`, `.gjf`, or `.inp` instead of the bond graph
  shared by the most frames. A unit written beside an energy in the comment wins;
  `--energy-unit` / `[isostat].energy_unit` covers comments that state none, and
  extended XYZ must set it because ASE writes eV without saying so.
  `--subrmsd-atoms <list>` restricts geometry fingerprints, RMSD, and rotational
  constants to selected 1-based atoms/ranges for constrained or surface-bound
  systems, and disables mirror degeneracy.
  The summary warns about kept structures with imaginary frequencies; they are
  not dropped, because a transition-state search wants them.
  `--report <path>` writes a CREGEN-like text report with filter counts,
  thresholds, cluster representatives, member frame indices, weights,
  energy-key provenance, and thermo metadata when available.
  `--pca` adds distance-fingerprint PCA coordinates and explained variance to
  the summary/report; `--pccap` and `--pcaex` mirror the first CREST-style PCA
  controls. `--dihedral-pca` accepts explicit 1-based dihedrals as sin/cos PCA
  features, and `--kmeans` adds report-only torsional family labels in the full
  sin/cos space without changing duplicate filtering.
  `--json` and `--tsv` write machine-readable results; `--sweep` counts clusters
  over energy, fingerprint, and RMSD grids through the real decision loop;
  `--extract-clusters` writes representatives and members as XYZ, using proper
  rigid motion only, so a mirror match never flips a frame's chirality; `--html`
  writes a self-contained offline report that embeds the `--json` document plus
  coordinates aligned by Rust, and turns on the sweep unless `--no-sweep` is
  given. `[isostat]` and `workflow` accept the same outputs through
  `apply_isostat_outputs` and `parse_isostat_output_arg`. Stdout and `--report`
  stay unchanged unless one of these is requested.
- `sayukiclus thermo`: currently supports `thermo orca`, `thermo gaussian`,
  `thermo combine`, `thermo import`, `thermo ensemble`, and `shermo` aliases as
  a first independent RRHO/qRRHO thermochemistry subset plus high-level
  single-point combination, external table import, and Boltzmann ensemble
  report helpers. It reads staged
  ORCA/Gaussian frequency `run.log` files, computes
  `ZPE=`, `Ucorr=`, `Hcorr=`, `Gcorr=`, `U=`, `H=`, `G=`, `Gstdcorr=`,
  `S=`, `symmetry_number=`, `symmetry_source=`, `T=`, `P=`,
  `standard_state=...`, concentration standard-state
  provenance such as `standard_concentration_m=...`,
  `standard_pressure_atm=...`, and `standard_state_correction_kcal_mol=...`,
  frequency count diagnostics, `freq_scale=`, `zpe_scale=`, `heat_scale=`,
  `entropy_scale=`, `cv_scale=`, `thermo_engine=...`, and
  `thermo_model=...` labels, plus qRRHO parameters when that model is selected.
  The rotational symmetry number comes from each frame's log unless
  `[thermo].symmetry_number` or `--symmetry` holds one value for every frame.
  `thermo combine` combines a
  high-level single-point `E` with a lower-level frequency correction such as
  `Gcorr`, writing final labels like `G = E_ORCA + Gcorr_Gaussian` with
  provenance for `isostat --energy-key G`; it can align by frame order,
  `source_frame`, or another comment metadata key. `thermo import` reads an
  external CSV/TSV table by header, preserves original electronic `E=` labels,
  writes imported `G=`-style keys with `thermo_source=external-import`, and
  writes an XYZ for `isostat --energy-key G`; it can also align by
  `source_frame` or a user-selected table/comment key. `thermo ensemble`
  computes Boltzmann weights, an ensemble-average energy, and a
  minimum-referenced conformational free-energy summary from `G` or another
  selected energy key. This is not full Shermo parity.
- `sayukiclus run`: splits `traj.xyz` into `.sayukiclus/run-*/frame_XXXXXX/`,
  runs a generic shell command per frame, extracts optional energies from
  `run.log`, and writes `isomers.xyz` with `source_frame=` provenance when an
  energy is collected. It supports `--jobs` parallel frame execution,
  `--resume` reuse of completed frame directories, and command placeholders for
  `{charge}`, `{multiplicity}`, and `{uhf}`.
- `sayukiclus workflow`: runs a source stage and then `isostat` as one
  command. `--source run` is the default `traj.xyz -> isomers.xyz ->
  cluster.xyz` loop, `--source sample` runs CREST-style sampling into
  `sampled.xyz`, `--source thermo` computes RRHO/qRRHO labels before final
  sorting, and `--source isostat` performs pure config-first post-processing
  on an existing multi-frame XYZ.
- `sayukiclus sample`: runs an external sampling command in
  `.sayukiclus/sample-*/`, copies the input to `input.xyz`, and collects
  CREST `crest_conformers.xyz`, `crest_rotamers.xyz`, or ASE-MD
  `ase_sampled.xyz` into `sampled.xyz`.
  `--collect both` also writes split outputs such as
  `sampled.conformers.xyz` and `sampled.rotamers.xyz`; explicit
  `--conformers-output` / `--rotamers-output` paths are supported.
  It supports `[sample]` and `[crest]` config, CREST TOML input copying via
  `--crest-input`, constraint copying via `--crest-cinp`, generated xTB-style
  `$fix`/`$constrain`/spherical `$wall`/`$cma` helper blocks, and structured
  `--crest-runtype` values `v3`, `v4`, `nci`, `entropy`, `screen`, and `mdopt`.
  It also supports `--engine ase-md`, `[ase_sample]`, and
  `SAYUKICLUS_INPUT` / `SAYUKICLUS_OUTPUT` style script metadata.
- `sayukiclus generate gentor`: first standalone Molclus `gentor`-like
  generator prototype. It reads one input XYZ frame, requires explicit
  1-based `--torsion A-B-C-D` entries unless `--auto-torsions` is set, supports
  fixed `--seed`, `--angle-step`, `--count`, collision filtering via
  `--collision-min-distance`, optional distance-fingerprint duplicate filtering
  via `--dedup-thresh`, writes multi-frame `traj.xyz`, preserves atom order,
  and can write a generator report. `--auto-torsions` detects simple non-ring
  rotatable bonds from the input geometry; `--rotor-mode rdkit-like` adds a
  native coordinate-graph approximation of RDKit-style heavy-endpoint filtering
  without importing RDKit or Python; `--rotor-mode rdkit-strict` adds native
  approximations of RDKit strict amide-like, trihalomethyl, and tert-butyl
  exclusions while leaving full SMARTS matching to optional external torsion
  files; `--rotor-mode chemical` skips short central bonds, acyl-hetero
  C(=O)-N/O/S bonds, simple conjugated bridge bonds, direct metal-ligand
  central bonds, central bonds involving metal-bound N/O/P/S donor atoms,
  direct biaryl bridges, and first-pass aryl-hetero / aryl-vinyl aromatic
  boundary bonds while retaining aryl-alkyl single bonds;
  the aromatic-boundary guard tolerates mildly stretched
  5/6-membered ring geometries.
  `--auto-include-bonds` / `--auto-exclude-bonds`,
  `--auto-include-patterns` / `--auto-exclude-patterns`, and
  `--auto-include-atoms` / `--auto-exclude-atoms` filter auto-detected central
  bonds without affecting explicit `--torsion` entries; pattern filters match
  central-bond element pairs such as `C-N` / `C-*`, and atom filters match
  central bonds that touch selected 1-based atoms/ranges. Gentor reports include
  an `auto_rotor_summary` section with inspected/accepted/rejected totals and
  reason counts, followed by `auto_rotor_decisions` entries so users can audit
  every accepted/rejected automatic central bond and its reason label.
  `--angle-table` /
  `[gentor].angle_table` writes a deterministic TSV of accepted frame indices,
  attempts, signatures, and one-based torsion-angle columns for audit/export;
  `--rotor-audit` / `[gentor].rotor_audit` writes a full TSV of automatic rotor
  decisions, including rejected central bonds, reason labels, and selected
  torsions when available. Both audit exports must not affect rotor perception
  or acceptance rules. Complex metal
  coordination, complete SMARTS- or RDKit-level aromatic perception, and other
  rotor edge cases are future/optional rather than current release blockers.
- `sayukiclus generate genmer`: first standalone Molclus `genmer`-like
  fragment assembler. It reads one or more single-frame fragment XYZ files,
  accepts `--copies` for each fragment, places rigid fragment copies with
  deterministic random rotations/translations inside a cubic `--box-size`,
  rejects inter-fragment contacts below `--min-distance`, optionally rejects
  sorted-distance-fingerprint duplicate assemblies via `--dedup-thresh`,
  preserves atom order by fragment order, writes multi-frame `traj.xyz`, and
  can write a generator report. `--dedup-mode fragment` groups distance
  fingerprints by fragment-type pairs for multi-component deduplication, and
  `--dedup-mode centroid` compares fragment-centroid distances grouped by
  fragment-type pairs for orientation-insensitive assembly-topology
  deduplication. `--dedup-mode symmetry` compares per-fragment-copy atom-distance
  signatures grouped by fragment type or label for first atom-order/copy-exchange
  symmetry-aware deduplication while preserving rigid-fragment orientation
  differences. `--dedup-mode shape` groups those atom-distance signatures by
  fragment/site labels and element pairs so simple atom-order or same-copy
  exchange is ignored while heteroatom placement remains visible; it is still a
  native grouped-distance approximation, not full graph isomorphism or SMARTS
  symmetry perception. `--dedup-quantize` / `[genmer].dedup_quantize` optionally
  rounds the final duplicate fingerprint distances after the chosen mode has
  already built and sorted its vector; keep it as a numerical tolerance layer,
  not as a new chemistry perception mode.
  `--fixed-fragment` keeps one 1-based fragment type fixed in its input
  coordinates, and `--fixed-fragments` keeps multiple single-copy fragment
  types fixed while placing the remaining fragments around the combined
  fixed-host atom centroid by default; `--placement-center` can explicitly
  choose the random cube or shell center; `--min-radius` / `--max-radius`
  constrain non-fixed fragment centroids to a shell around the active placement
  center.
  `--fragment-label I:LABEL` declares first fragment-type equivalence labels
  used by `dedup-mode fragment`, `dedup-mode centroid`, and
  `dedup-mode symmetry` / `dedup-mode shape`.
  `--host-guest-region-label I:LABEL` declares first binding-site equivalence
  labels for explicit host/guest regions; `dedup-mode symmetry` and
  `dedup-mode shape` use site-local signatures for same-label regions.
  `--host-guest-region-requirement KEY=N` adds first per-candidate region
  occupancy constraints for `all`, `region:<I|LABEL>`, and `site:<LABEL>` keys.
  `--acceptance-quota KEY=N` adds first accepted-frame quotas for `all`,
  `fragment:<I|LABEL>`, `region:<I|LABEL>`, and `site:<LABEL>` keys.
  `--allow-partial` writes non-empty partial `genmer` outputs when strict
  constraints exhaust max attempts before reaching `--count`.
  Genmer reports include a top-level `generation_summary` with requested,
  accepted, attempts, total rejected, acceptance rate, rejection counts, and
  dominant rejection categories. Reports and failed-attempt errors include first
  rejection diagnostics for host/guest, pair min/max/window, quota, duplicate,
  and collision filters, plus adaptive attempt hints when one rejection source
  dominates. Duplicate rejection reports include a bounded `duplicate_matches`
  audit with the rejected attempt, nearest accepted frame, fingerprint RMS
  delta, threshold, mode, and fingerprint length, plus
  `duplicate_match_summary` grouped by matched accepted frame; keep the detailed
  examples bounded so strict jobs do not produce enormous reports.
  `--dedup-audit` / `[genmer].dedup_audit` writes the full duplicate-match
  stream as TSV for large strict jobs, and
  `--assembly-table` / `[genmer].assembly_table` writes the accepted-frame,
  source-attempt, and atom-count ledger as TSV. Each accepted `genmer` XYZ
  comment also carries `genmer_attempt=<N>` with the same 1-based attempt value,
  so copied-out frames retain their generation provenance.
  `--rejection-audit` / `[genmer].rejection_audit` writes every rejected
  attempt with category, reason, and optional detail. Keep these as export
  surfaces rather than second decision paths, and do not let report truncation
  silently truncate any TSV audit.
  `--host-guest-min-distance` / `--host-guest-max-distance` constrain each
  guest copy's nearest atom-atom distance to any fixed host, and
  `--host-guest-distance-window` allows discrete host-contact shells.
  `--host-guest-hosts` and `--host-guest-guests` can restrict those
  host/guest distance windows to selected fixed-host or non-fixed-guest
  fragment types.
  `--host-guest-centroid-min-distance` /
  `--host-guest-centroid-max-distance` and `--host-guest-centroid-window`
  constrain each guest copy's fragment centroid against selected fixed-host
  centroids or explicit `--host-guest-center` points for coarse host/cavity
  regions; repeated centers define a first multi-center region where a guest
  centroid may match any selected host-derived or explicit center.
  `--host-guest-region X,Y,Z:A-B` adds first center-specific guest-centroid
  distance windows for pockets or cavities with different radial ranges.
  `--host-guest-axis` adds first signed projection / axis-radius filters around
  each selected center, and `--host-guest-plane-normal` /
  `--host-guest-plane-side` add first one-sided plane filtering. Genmer reports
  now include first host/guest region diagnostics with checked/passed counts
  and nearest-distance, centroid-distance, axis, and plane-side rejection
  counters.
  `--pair-min-distance I-J:A` / `--pair-max-distance I-J:A` add first
  fragment-type-pair nearest-distance windows; `--pair-centroid-min-distance
  I-J:A` / `--pair-centroid-max-distance I-J:A` add first fragment-type-pair
  centroid-distance windows. `--pair-distance-window I-J:A-B` and
  `--pair-centroid-window I-J:A-B` add first discrete multi-region pair
  windows. Stronger symmetry-aware deduplication and assembly controls remain
  deferred.
- `sayukiclus job` and `sayukiclus site`: the interim entry points of the 1.0
  job model until M4 moves them to the top level; their text is not a stable
  interface. `job new <file>` writes a job directory with a copy of the structure
  and a `job.toml` for the quick or standard route; charge and multiplicity are
  written only when the file does not carry them. `job check` prints the site,
  molecule, each step's method and keep rule, and a PATH check of each program.
  `job go` runs those checks for the next step, runs its calculations as
  `.sayuki/<step>/<id>/run.sh`, `[resources] parallel` at a time, records each
  structure's state, selects with the step's keep rule, and after the last step
  adds up `[final] energy`, applies the final keep, and writes
  `results/ensemble.xyz` with `id=` and `E=` or `G=` comments. After every
  wrap-up and every `retry`, `accept`, or `drop`, `results/` is rebuilt from the
  state: `summary.csv` (UTF-8 with a BOM, with `frame` and a 0-based `vmd_frame`),
  `ensemble.xyz`, `structures/NN_cXXX_dG0.00.gjf` and `.xyz` (`[results]
  structures`), `steps/N-name.xyz`, `held/` with each held calculation's log and
  optimization path, `logs/` for the five lowest, and `methods.txt`; `job results`
  rebuilds it by hand. Every multi-frame file is checked for the job's atom order.
  Each step runs as
  batches recorded in `.sayuki/state.json` before any calculation starts; an
  interrupted `go` reruns only calculations without an `exit_code`. `pilot = N`
  runs the N lowest structures first and stops. `advance = "review"`, the
  default, stops after every step; `advance = "auto"` retries unconverged
  structures once from their last geometry and goes on while at most `max_held`
  (0.1) of a step's structures are held. Under `[scheduler] kind = "slurm"` or
  `"pbs"`, `go` submits each batch as an array job, whose task N runs the N-th
  `run.sh`, and a one-core wrap-up job with `afterany` that runs `job wrapup`;
  when the scheduler refuses the dependency, `status` or `go` wraps up once the
  calculations end. A calculation the scheduler stopped (time limit, `scancel`,
  node failure) has a log but no `exit_code` and is failed, whatever its partial
  log shows, so `auto` never reruns it by itself. Files go to
  `.sayuki/jobs/<step>-<n>/`. `notify` asks for
  scheduler mail on the wrap-up job, which `scontrol update` renames with the
  step's summary. `job retry`, `job accept --reason`, and `job drop` act on held
  structures of the latest step: unconverged and failed structures can only be
  retried or dropped, and an earlier attempt stays as `<id>.attemptN`; `retry
  --prepare` writes the retry's inputs and stops until the next `go`. `job
  status` prints each step, the held structures with their reasons, decisions made
  by hand, the queue, and the final ensemble, and wraps up a batch whose wrap-up
  job is gone. `site show` prints the combined settings, `site export` writes them
  with templates inline, and `site import` copies such a file into
  `~/.sayukiclus/` (`SAYUKICLUS_HOME`). `site init --from job.sh` writes the
  scheduler, resources, load lines, and mail address of a job script into the
  user's `site.toml`, key by key into an existing one, and `site init` then
  submits a probe job that loads each program, runs one cheap single point
  (Gaussian HF/3-21G, ORCA HF-3c, xTB GFN2; CREST `--version`) on dopamine or
  `--molecule` with the site's cores and memory, names a closed directory with its
  `chmod` fix, and checks sayukiclus on the node, job dependencies, mail, and
  submission from compute nodes. `site probe` reads the findings from
  `~/.sayukiclus/probe/<n>/`; without a scheduler the probe runs here at once.
  `job check` warns when `advance = "auto"` and the last probe found that compute
  nodes cannot submit.
- `sayukiclus inspect`: summarizes a run directory from `manifest.json` or
  per-frame `status.json` files. It intentionally stays offline and does not
  query Slurm/PBS, even when `scheduler.json` exists beside the manifest.
- `sayukiclus clean <stage>` and `sayukiclus archive <stage>`: production
  recovery helpers for workflow run stages. They preview by default, require
  `--force` before changing the filesystem, default to failed/cancelled/lost
  frame directories, protect pending/running frames unless `--include-active`
  is explicit, and do not rewrite run manifests or frame status records.
- `sayukiclus doctor`: checks platform, config loading, input planning, xTB
  availability/version, selected g-xTB `--gxtb` capability, ORCA
  availability/version, Gaussian
  availability/version, MOPAC availability/version, Open Babel
  availability/version, optional CREST availability, and optional ASE
  Python/script/import checks for ASE run or ASE-MD sample workflows.
- `--config sayuki.toml`: preloads `[run]`, `[xtb]`, `[sample]`, `[crest]`,
  `[orca]`, `[gaussian]`, `[mopac]`, `[ase]`, `[openbabel]`, `[isostat]`, and
  `[thermo]`, and `[workflow]` settings before CLI options are applied.
- `[resources]` is the preferred user-facing resource layer. It maps
  `jobs`, `cores_per_job`, `max_queue_jobs`, `memory_per_job`, and `walltime`
  onto local frame concurrency, backend parallelism (`xtb.parallel`,
  `orca.pal`, `gaussian.nprocshared`), sampler threads, and Slurm/PBS task
  resources. `[resources]` is the default layer; `[resources.xtb]`,
  `[resources.orca]`, `[resources.gaussian]`, `[resources.crest]`,
  `[resources.ase]`, and related backend/sample sections override it for the
  active backend or sample engine. Backend-native resource keys remain
  advanced overrides; if a config sets both forms with conflicting values,
  SayukiClus reports a config error instead of silently choosing one.
- `--dry-run`: prints planned source commands without creating work directories
  or executing external programs.
- `--backend xtb`: initial xTB optimization preset for `run` and `workflow`.
  It runs `xtb input.xyz --opt --chrg {charge} --uhf {uhf} ...`, reads
  `xtbopt.xyz`, and extracts `TOTAL ENERGY` from `run.log`. Structured options
  include GFN method, optimization level, SCC accuracy, electronic temperature,
  cycles, xTB parallelism, ALPB/GBSA solvent, xcontrol input, namespace, strict
  mode, copy-input, and restart control.
  `[xtb].method = "gxtb"` / `--xtb-method gxtb` selects the preliminary g-xTB
  method through a g-xTB-enabled xTB binary while reusing the same result and
  energy lifecycle. The supported structured path is gas-phase only and
  conflicts with GFN and ALPB/GBSA settings. Ordinary closed shells omit
  `--uhf 0`, explicit `uhf = 0` still forces unrestricted, collected comments
  include `method=gxtb`, doctor verifies `--gxtb` capability, and resume reuse
  requires an exact rendered-command match.
- `--backend orca`: initial ORCA optimization preset for `run` and `workflow`.
  It writes `orca.inp` beside each `input.xyz`, runs `orca orca.inp` (a bare
  program name is resolved to its full path in the shell, because ORCA refuses
  parallel runs otherwise), reads
  `orca.xyz` when present, falls back to the input geometry for successful
  single-point jobs without `orca.xyz`, and extracts `FINAL SINGLE POINT
  ENERGY` from `run.log`.
  Structured options include ORCA executable, simple input keywords, extra input
  blocks, generated input filename, external `.inp` template files with
  SayukiClus placeholders, and `%pal nprocs`.
- `--backend gaussian`: initial route-agnostic Gaussian job preset for `run`
  and `workflow`. It writes `gaussian.gjf`, runs `g16 < gaussian.gjf`, keeps
  `%Chk=gaussian.chk` unless `--gaussian-no-chk` is used, parses the last
  Gaussian orientation table
  into `gaussian.xyz` when available, falls back to input geometry for
  single-point jobs, extracts the last common SCF/MP2-5/CC/TDDFT electronic
  energy, and treats `Error termination` in `run.log` as a failed frame. Use
  `--energy-regex` for ONIOM, state-averaged methods, thermochemistry/Gibbs
  values, or unusual post-HF output. `[gaussian].template` can point at an
  external `.gjf` template using SayukiClus placeholders such as `{charge}`,
  `{multiplicity}`, `{coordinates}`, `{mem}`, `{nprocshared}`, and `{chk}`.
- `--backend mopac`: initial MOPAC job preset for `run` and `workflow`. It
  writes `mopac.mop`, runs `mopac mopac.mop`, reads `mopac.out`/`mopac.arc`
  through `run.log`, recovers final coordinates into `mopac.xyz`, injects
  `CHARGE`, `MS`, and `UHF` keywords when not already provided, and converts
  the built-in `FINAL HEAT OF FORMATION` kcal/mol value to Hartree before
  writing collected XYZ comments. Use `--energy-unit` when a custom
  `--energy-regex` captures eV, kJ/mol, or Hartree.
- `--backend openbabel` / `--backend obabel`: initial Open Babel
  conversion/preoptimization preset for `run` and `workflow`. It runs
  `obabel input.xyz -O obabel.xyz ...`, collects `obabel.xyz`, and exposes
  `--obabel-gen3d`, hydrogen controls, `--obabel-minimize`, `--obabel-ff`,
  `--obabel-steps`, `--obabel-crit`, `--obabel-sd`, `--obabel-newton`,
  `--obabel-log`, and `--obabel-args`. It does not define an electronic energy
  regex for this adapter.
- `--backend ase`: first MLFF bridge backend for per-frame optimization or
  single-point scripts. It copies a user-provided bridge script into each frame
  directory, sets `SAYUKICLUS_INPUT`, `SAYUKICLUS_OUTPUT`,
  `SAYUKICLUS_CHARGE`, `SAYUKICLUS_MULTIPLICITY`, `SAYUKICLUS_UHF`, and
  `SAYUKICLUS_FRAME_INDEX`, runs `--ase-python`, collects `ase.xyz` by
  default, and treats built-in `ASE_ENERGY=...` log values as eV.
- `sample --engine ase-md`: first MLFF sampling bridge. It copies a
  user-provided sampler script into the sample work directory, sets
  `SAYUKICLUS_INPUT`, `SAYUKICLUS_OUTPUT`, `SAYUKICLUS_CHARGE`,
  `SAYUKICLUS_UHF`, optional `SAYUKICLUS_THREADS`, and optional structured
  sampling metadata variables for temperature, timestep, friction, model, seed,
  and device, then collects the sampler's multi-frame XYZ output. Collection
  supports `--sample-stride` thinning and writes `sample_*` provenance labels
  into collected frame comments for downstream `isostat` reports.
- `--backend maple`: first MAPLE CLI preset for per-frame optimization,
  single-point jobs, and frequency checks. It writes `maple.inp` with
  `#model`, optional `#device`, task headers `#sp`, `#opt(...)`, or `#freq`,
  and `XYZ input.xyz`, runs `maple maple.inp`, collects `maple_opt.xyz` for
  optimization, falls back to the input geometry for single points and
  frequencies, and parses `Energy:` as Hartree. It supports `[maple]`,
  `doctor --maple`, release smoke, and fake-MAPLE tests. TS/IRC/scan/NEB are
  not supported or planned SayukiClus MAPLE backend targets.
- Further MLFF support: keep MAPLE and ASE as external adapters. Do not embed
  Python ML packages, model inference, GPU runtime management, or model
  downloads into the Rust core.

Default Molclus-like file names:

- `traj.xyz`
- `isomers.xyz`
- `cluster.xyz`

Default isostat parameters:

- mode: `fast`
- geometry threshold: `0.1 Angstrom`, `fast` only
- energy unit: Hartree unless the comment states one
- energy threshold: `0.25 kcal/mol`; `0.05` for `cregen` on electronic energies
- temperature: `T` of free-energy frames, else `298.15 K`
- energy window: disabled
- RMSD threshold: disabled; `0.125 Angstrom` for `cregen`
- rotational threshold: disabled; `0.01` for `cregen`
- Boltzmann threshold: disabled
- cumulative population: disabled
- mirror degeneracy: on
- topology filter: disabled
- topology reference: bond graph shared by the most frames

## Development Commands

Use the explicit Cargo path if the shell PATH has not been updated:

```bash
/Users/hikarisakurai/.cargo/bin/cargo test
/Users/hikarisakurai/.cargo/bin/cargo fmt
/Users/hikarisakurai/.cargo/bin/cargo run -- isostat -i examples/isomers.xyz -o /tmp/sayuki-cluster.xyz
/Users/hikarisakurai/.cargo/bin/cargo run -- isostat -i examples/isomers.xyz -o /tmp/sayuki-cluster.xyz --report /tmp/sayuki-isostat-report.txt
/Users/hikarisakurai/.cargo/bin/cargo run -- isostat -i examples/isomers.xyz -o /tmp/sayuki-cluster-filtered.xyz --energy-window 1.0 --rmsd-thresh 0.25 --rot-thresh 0.01 --boltzmann-thresh 0.01 --topology-check filter
/Users/hikarisakurai/.cargo/bin/cargo run -- isostat -i examples/isomers.xyz -o /tmp/sayuki-subrmsd-cluster.xyz --rmsd-thresh 0.25 --subrmsd-atoms 1-2
/Users/hikarisakurai/.cargo/bin/cargo run -- isostat -i examples/isomers.xyz -o /tmp/sayuki-pca-cluster.xyz --pca --pccap 1 --report /tmp/sayuki-pca-report.txt
/Users/hikarisakurai/.cargo/bin/cargo run -- workflow -i examples/traj.xyz --command "cp input.xyz result.xyz && echo E=-1.0" --result-xyz result.xyz --energy-regex 'E=([-+0-9.]+)' -o /tmp/sayuki-workflow-cluster.xyz --isomers-output /tmp/sayuki-workflow-isomers.xyz --workdir /tmp/sayuki-workflow-work
/Users/hikarisakurai/.cargo/bin/cargo run -- run -i examples/traj.xyz --backend xtb --xtb-bin "sh -c 'cp input.xyz xtbopt.xyz && echo GEOMETRY OPTIMIZATION CONVERGED && echo TOTAL ENERGY -1.0'" --xtb-gfn 2 --xtb-opt-level tight --xtb-solvent water --xtb-solvent-model alpb --workdir /tmp/sayuki-xtb-smoke --output /tmp/sayuki-xtb-isomers.xyz
/Users/hikarisakurai/.cargo/bin/cargo run -- run -i examples/traj.xyz --backend orca --orca-bin "sh -c 'cp input.xyz orca.xyz && echo THE OPTIMIZATION HAS CONVERGED && echo FINAL SINGLE POINT ENERGY -1.0 && echo ORCA TERMINATED NORMALLY'" --orca-keywords "B97-3c Opt XYZFILE" --workdir /tmp/sayuki-orca-smoke --output /tmp/sayuki-orca-isomers.xyz
/Users/hikarisakurai/.cargo/bin/cargo run -- run -i examples/traj.xyz --backend gaussian --gaussian-bin "sh -c 'cat >/dev/null; echo E2 = -0.1D+00 EUMP2 = -1.0D+00; echo Normal termination of Gaussian'" --gaussian-route "MP2/6-31G(d)" --workdir /tmp/sayuki-gaussian-smoke --output /tmp/sayuki-gaussian-isomers.xyz
/Users/hikarisakurai/.cargo/bin/cargo run -- run -i examples/traj.xyz --backend mopac --mopac-bin "sh -c 'printf \"FINAL HEAT OF FORMATION = -10.0 KCAL = -41.84 KJ\n\" > mopac.out && cp input.xyz mopac.xyz' sh" --workdir /tmp/sayuki-mopac-smoke --output /tmp/sayuki-mopac-isomers.xyz
/Users/hikarisakurai/.cargo/bin/cargo run -- run -i examples/traj.xyz --backend ase --ase-python sh --ase-script examples/fake_ase_bridge.sh --workdir /tmp/sayuki-ase-smoke --output /tmp/sayuki-ase-isomers.xyz
/Users/hikarisakurai/.cargo/bin/cargo run -- sample -i examples/traj.xyz -o /tmp/sayuki-ase-sampled.xyz --engine ase-md --ase-python sh --ase-script examples/fake_ase_sampler.sh --workdir /tmp/sayuki-ase-sample-work
/Users/hikarisakurai/.cargo/bin/cargo run -- run -i examples/traj.xyz --backend openbabel --obabel-bin "sh -c 'cp input.xyz obabel.xyz && echo 1 molecule converted' sh" --obabel-gen3d --obabel-minimize --obabel-ff UFF --workdir /tmp/sayuki-obabel-smoke --output /tmp/sayuki-obabel-isomers.xyz
/Users/hikarisakurai/.cargo/bin/cargo run -- sample -i examples/traj.xyz -o /tmp/sayuki-sampled.xyz --workdir /tmp/sayuki-sample-work --crest-bin "sh -c 'cp input.xyz crest_conformers.xyz && echo crest fake'" --crest-runtype v3 --dry-run
/Users/hikarisakurai/.cargo/bin/cargo run -- sample -i examples/isomers.xyz -o /tmp/sayuki-sampled.xyz --workdir /tmp/sayuki-sample-both-work --crest-bin "sh -c 'cp input.xyz crest_conformers.xyz && cp input.xyz crest_rotamers.xyz'" --collect both
/Users/hikarisakurai/.cargo/bin/cargo run -- workflow --source sample -i examples/traj.xyz --sample-output /tmp/sayuki-workflow-sampled.xyz -o /tmp/sayuki-workflow-sample-cluster.xyz --workdir /tmp/sayuki-workflow-sample-work --crest-bin "sh -c 'cp input.xyz crest_conformers.xyz && echo crest fake'" --dry-run
/Users/hikarisakurai/.cargo/bin/cargo run -- inspect /tmp/sayuki-xtb-smoke
/Users/hikarisakurai/.cargo/bin/cargo run -- workflow --config examples/sayuki.toml --dry-run
/Users/hikarisakurai/.cargo/bin/cargo run -- doctor --config examples/sayuki.toml --crest
scripts/package-release.sh
SAYUKICLUS_BIN=target/release/sayukiclus scripts/smoke-release.sh
```

The first Cargo run may need network access to download crates. If sandboxed
Cargo cannot reach crates.io, rerun the same command outside the sandbox.

## Implementation Boundaries

- Keep the generic backend path healthy: shell command in, result XYZ plus
  optional energy regex out.
- Add backend-specific adapters incrementally. xTB, ORCA, Gaussian, MOPAC,
  Open Babel, and ASE have first presets; release/fake/xTB/g-xTB/CREST/Slurm/
  ORCA/Gaussian/ASE CPU smokes have passed on `sayuki`.
- Treat CREST as a sampling/CREGEN-style sorting stage, not as a hidden
  per-frame optimizer backend.
- Treat ASE/MAPLE MLFF support as external adapters. Use Python/MAPLE
  processes and work-directory files for the first implementation; do not make
  Rust own Python environments, GPU dependencies, model downloads, or native ML
  inference. MAPLE has a first CLI preset for `sp`/`opt`/`freq`; real MAPLE
  validation and GPU setup docs remain pending. TS/IRC/NEB/scan support is not
  planned.
- Treat full Shermo parity as unfinished. SayukiClus now has a first
  independent ORCA/Gaussian RRHO/qRRHO write-back path with Grimme-style
  low-frequency entropy interpolation and gas-to-molar standard-state
  correction, Shermo-style independent vibrational scale factors
  (`zpe_scale`, `heat_scale`, `entropy_scale`, `cv_scale`), plus
  `thermo combine` for the normal Gaussian opt/freq correction + ORCA
  high-level single-point route, plus first Boltzmann ensemble reports from a
  selected XYZ energy key. ORCA opt/freq is a fallback when Gaussian is
  unavailable; pure Gaussian is the simplest route, not the preferred
  high-accuracy production path. Do not plan GAMESS/CP2K or other unsupported
  program parsers for this project; pending work is broader external
  validation and richer report provenance.
- Keep remaining Molclus `gentor`/`genmer` parity as standalone generator work.
  Current release scope for `generate` is frozen at reproducible initial-seed
  generation; do not keep expanding it into a full conformer search, packing,
  SMARTS/RDKit perception, or graph-isomorphism engine for this release.
  The explicit/auto simple `generate gentor` path exists with optional chemical
  rotor filtering, first-pass metal-ligand/metal-bound donor/aromatic boundary
  guards including mildly stretched 5/6-membered aromatic rings, and
  optional light duplicate filtering, plus include/exclude filters for
  auto-detected central bonds, light central-bond element patterns, and
  central-bond atoms; a first `genmer`
  assembler exists with optional light assembly duplicate filtering, one- or
  multi-fragment fixed-host placement, explicit placement centers, and
  shell-radius placement plus first
  host/guest nearest-distance windows, host/guest centroid region centers,
  first center-specific host/guest centroid region windows, first host/guest
  axis/plane region filters, first host/guest region diagnostics in generator
  reports, and fragment-pair nearest/centroid distance windows, including first
  host/guest and pair discrete multi-region windows, plus first host/guest
  selector controls. It also has first
  fragment-type-aware, centroid-topology, symmetry copy-pair, and shape
  assembly dedup modes plus first user-declared fragment-type and binding-site
  region equivalence labels, first region occupancy constraints, first
  accepted-frame quotas, first partial output mode, and first rejection
  diagnostics with adaptive attempt hints. Complex
  metal coordination / complete SMARTS- or RDKit-level rotor edge cases, richer
  region expressions, and full graph-isomorphism deduplication are
  future/optional generator work. If revisited, keep them in generator modules
  with their own design docs, not additions to `run.rs` or `sample.rs`.
- When adding CREGEN-like behavior, consider topology checks, RMSD, rotational
  constants, energy windows, and constrained-search warnings from the official
  CREST docs.
- Keep work artifacts under `.sayukiclus/` or a user-provided `--workdir`.
- Do not write files into any program installation directory.
- Keep `Cargo.lock` committed because this is a CLI application.
- Keep `target/` ignored.

## Test Expectations

Unit tests live beside the code in each crate. Core tests that need files use
`crates/sayuki-core/src/test_support.rs`; tests that depend on the engine's path
checks, such as a generator refusing to overwrite its input, live in the engine.

Integration tests in the root `tests/` run the `sayukiclus` binary and are split
by CLI surface:

- `tests/cli_init.rs`: version and `init` behavior.
- `tests/cli_menu.rs`: the guided menu, driven through stdin with a fake scheduler.
- `tests/cli_text_files.rs`: reading files saved by Notepad.
- `tests/cli_project.rs`: `project init` templates.
- `tests/cli_stage.rs`: project stage list/dry-run/run/retry/submit/collect.
- `tests/cli_doctor.rs`: project and backend doctor checks.
- `tests/cli_recipe.rs`: recipe listing/writing and recipe dry-runs.
- `tests/cli_script.rs`: script wrapper generation.
- `tests/cli_isostat.rs`: `isostat` sorting/report behavior.
- `tests/cli_generate_gentor.rs`: `generate gentor` behavior.
- `tests/cli_generate_genmer.rs`: `generate genmer` behavior.
- `tests/cli_run.rs`: `run` and runner backend presets.
- `tests/cli_sample.rs`: CREST-style `sample` behavior.
- `tests/cli_sample_ase.rs`: ASE-MD sampling bridge behavior.
- `tests/cli_workflow.rs`: `workflow` source pipelines.
- `tests/cli_job.rs`: the job model end to end. Each test writes a `site.toml`
  under its own `SAYUKICLUS_HOME` that points at fake programs printing real-log
  markers, chosen by the structure ID in the work directory's name. `FakeSlurm`
  plays the scheduler: `sbatch` queues scripts into a directory, `squeue` reads
  their states, and `run` executes a job's script, an array once per task, so
  running jobs in ID order keeps every `afterany`. Marker files make it refuse
  dependencies or submission from inside a job. The probe tests check the closed-
  directory message only when not running as root, because root enters every
  directory.

Shared integration-test helpers live in `tests/common/`. Generator XYZ fixtures
live in `tests/common/generate.rs`; keep fixture-only `allow(dead_code)` scoped
there because each integration target compiles its own copy of `tests/common`.

Before committing Rust changes, run:

```bash
/Users/hikarisakurai/.cargo/bin/cargo fmt -- --check
/Users/hikarisakurai/.cargo/bin/cargo clippy --all-targets -- -D warnings
/Users/hikarisakurai/.cargo/bin/cargo test
/Users/hikarisakurai/.cargo/bin/cargo clippy -p sayuki-core -p sayuki-web --target wasm32-unknown-unknown -- -D warnings
```

Plain `cargo test` and `cargo clippy` cover every crate in the workspace. The
last command needs `rustup target add wasm32-unknown-unknown` once; CI runs it in
its `wasm` job.

For behavior changes touching CLI flow, also run the two `cargo run` examples
listed above.

Runs of real programs, on a test server or for usability snapshots, use the
cheapest level that still makes the program write its normal output: CREST with
GFN-FF, Gaussian HF/3-21G, ORCA HF-3c, and xTB through ORCA's `XTB2` where no
`xtb` binary is installed. What these runs check, convergence markers, frequency
tables, error lines, and file handling, does not depend on the method, and a
production functional turns a check of minutes into one of hours. Use a
production method only when the behavior under test depends on it. A failure
that a cheap level does not produce on its own, such as an SCF that does not
converge, is made by lowering the program's limit in that one input, for example
`SCF=(MaxCycle=5)` or `Opt(MaxCycles=3)` in Gaussian.
