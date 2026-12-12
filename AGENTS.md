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
- `crates/sayuki-wasm` (`sayuki_wasm`): the two wasm modules the pages embed, a
  `cdylib` over `sayuki_web::api`: report.html's over `report_call` (`select`
  only, about 0.3 MB) and, with its `workbench` feature, workbench.html's over
  `call` (the file readers and generators too, about 1.5 MB, most of it the
  regular expressions of XYZ comments). It is not a default member: only
  `scripts/build-wasm.sh` builds it, both ways, for `wasm32-unknown-unknown` with
  the `wasm` profile, and `sayuki-web`'s `build.rs` embeds both in the binary, or
  an empty module for each one that is not there (`dev build-info` says which).
  CI and the release build them first, and their smoke tests refuse a binary
  without them.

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
on dopamine and a Cu(I) model in review mode on real Slurm, has passed. M4 has
landed `results/`, rebuilt from the state after every wrap-up and review, with
its offline `report.html`; the 1.0 command set on `clap`, which retired the 0.4
project and stage files and their commands; the menu over `job.toml`; and
`dev migrate` for the two 0.4 project templates. Its exit, 1.0.0-beta.1, has the
version, the quick start and job reference, the rewritten skill, and release
notes, and was released. M5 has landed the browser side: `report.html` tries
other keep rules through core compiled to wasm and draws a held structure over
the geometry it was compared with, and `workbench.html`, a release asset, views
structures, makes torsion and cluster seeds, and removes duplicates. Its exit,
1.0.0-beta.2, has the version, the docs, and release notes, and was released.
M6 has landed the offline release gates: contract tests for
section 11, a parser fuzzer, isostat's time bounds, `dev bundle`, and the
documentation of gate 6 (a two-page quick start, a manual of the six tasks, the
tools page, a maintainer guide, a generated command reference, and the 0.4 pages
under `docs/archive/`), marked PBS experimental, and released 1.0.0-rc.1. The rc.1
validation ran gates 1–4 on a Slurm test server, and its reference data are
golden tests (`tests/rc1_reference.rs`); 1.0.0 was released on 2026-12-09. 1.1.0-rc.1 is prepared with its version and release notes, without a validation run on a real cluster; the tag is the maintainer's, and `Plan.md` lists what 1.1.0 still needs. The 0.4 single-task commands (`run`, `sample`, `workflow`,
`inspect`, `doctor`) and the scheduler entry points stay under the hidden
`sayukiclus dev`, on their hand-written parsers and `sayuki.toml`; `isostat`,
`gen`, and `thermo` keep their 0.4 options too. The rules and module layout below
describe the current code and stay in force until the milestone that replaces
each part lands. Update them as the code changes, not ahead of it.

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

The user-facing UX is command first and file first underneath: a job directory
with its `job.toml` and `.sayuki/state.json` is the durable state, and users learn
the 1.0 commands of section 8.1: `new`, `go`, `status`, `results`, `retry`,
`accept`, `drop`, `stop`, `check`, and `site`. `isostat`, `gen`, and `thermo` are
tools that need no job. Their names, the exit codes (0 done, 1 could not, 2 the
command line is wrong), and `job.toml` and `site.toml` keys are the 1.x contract
(section 11). `dev` is hidden from the help and the user documentation and makes
no compatibility promise. A 0.4 command name is answered before clap with the
1.0 word for it (`app::retired`) and exits 1. Above the commands sits the numbered
menu, `sayukiclus` alone at a terminal, for users who should not need to learn
any of them. It is a front end only: every action calls the function a command
calls, and every setting lands in a structured field of `job.toml` or in
`site.toml`.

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
  The line reading (`message_at`, `readable`) is core's, shared with the job
  model; the tables keep their 0.4 advice.
- `engine/run/manifest.rs`: `status.json` and `manifest.json` read/write.
- `engine/run/inspect.rs`: offline inspection of completed or failed run
  directories.
- `engine/run/scheduler.rs`: Slurm/PBS/local scheduler planning. Keep scheduler
  script generation here, and keep backend chemistry out of generated shell
  scripts. Array jobs call `sayukiclus dev run-worker` for frame execution, and
  pool jobs `sayukiclus dev run-pool`.
  ORCA requests Slurm task slots (`--ntasks`) because `%pal` runs through
  `mpirun`; thread-based backends keep `--cpus-per-task`.
- `engine/run/scheduler_state.rs`: internal `scheduler.json` read/write for
  prepared/submitted/collected `dev run` scheduler runs. This is operational
  state, not a user-authored config format and not a replacement for
  `manifest.json` or per-frame `status.json`. `inspect` stays offline and never
  queries Slurm/PBS.
- `engine/sample.rs`: standalone sampling command planning, subprocess execution,
  CREST conformer/rotamer collection, and ASE-MD sample collection. Keep
  engine-specific logic in `engine/sample/` modules.
- `src/main.rs`: thin binary entrypoint for top-level dispatch, error printing,
  and process exit.
- `src/cli/app.rs`: the 1.0 command set on `clap`, its help, and `retired`, the
  one-sentence answers for 0.4 command names. It does no work. Tools and `dev`
  commands take every word after their name as `PassThrough` and hand it to their
  0.4 parsers, `--help` included, so their options and help text are unchanged.
  The hidden `job` command keeps `job wrapup` for wrap-up jobs submitted by an
  M2 or M3 binary.
- `src/cli/commands/job.rs`, `site.rs`, and `dev.rs`: the job commands, `site`,
  and `dev`; `dev workbench` writes workbench.html, and refuses in a build
  without its module; `dev bundle` writes a job's troubleshooting zip;
  `dev evidence` prints what the job model reads from one program log;
  `dev reference` writes `docs/command-reference.md` through `src/cli/reference.rs`,
  from clap's help of the visible commands and the tools' help in `help.rs`. `job.rs` finds the job directories: a many-job command (`go`,
  `status`) takes this directory when it is a job, else every subdirectory with a
  `job.toml`, heads each report with its directory, and carries on past a job
  that fails; `status` of several jobs is one table (`StatusTable`). A directory
  with `sayuki.project.toml`, or a folder of them, is named a 0.4 project with
  `dev migrate` as the way over.
- `src/cli/commands/migrate.rs`: `dev migrate`, which takes this directory when
  it is a 0.4 project, else each subdirectory that is one, and carries on past a
  project that needs a person; and `adopt_menu_defaults`, which `main.rs` runs
  before every command that reads the site, except `site import`.
- `src/cli/menu.rs` and `src/cli/menu/ui.rs`: the numbered menu. It makes jobs
  (one or a batch), shows the status table and runs `go`, handles held
  structures, changes a few settings through `job::edit`, and sets up the site on
  first use. Option numbers are fixed; Enter takes the suggested one. It keeps no
  state of its own and holds no execution logic; `ui.rs` owns all input, and
  closed input ends the menu from any depth.
- `src/cli/job_script.rs`: reads the scheduler, resources, load lines, and mail
  address from a user's Slurm/PBS script, for `site init --from`.
- `core/coordinates.rs`: the `.gjf` and `.inp` readers and `parse_structure_text`.
  Every frame they return is in Angstrom: Gaussian `Units=AU|Bohr` and ORCA
  `! Bohrs` (the last of `Bohrs`/`Angs` wins) are converted, and a Gaussian
  freeze code, an integer between the element and three numbers, is its own
  column. The XYZ reader (`core/xyz.rs`) takes `charge=` and `multiplicity=`
  comment keys besides the leading pair.
- `core/text_file.rs` and `engine/text_file.rs`: decoding for files people edit
  (BOM, UTF-16, legacy code pages), and the read. Anything a person may have
  saved in Notepad is read through them.
- `engine/config/edit.rs`: line-level edits that preserve comments, ordering, and
  legacy-encoded bytes in hand-edited files.
- `src/cli/parse.rs`, `help.rs`, and the other `commands/` modules: the
  hand-written parsers and help of `isostat`, `gen`, `thermo`, and the `dev`
  commands. Keep parser compatibility comments close to the command modules.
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
  collision/dedup rejection, and gentor reports; `rotor_decisions`, every bond
  the automatic search inspects with its decision, and `torsion_for_bond`, the
  torsion a clicked bond turns, for the workbench.
- `core/generate/genmer.rs`: fragment assembly, host/guest regions,
  pair-distance constraints, quotas, dedup modes, diagnostics, and genmer
  reports.
- `core/generate/geometry.rs`, `bonding.rs`, `chemistry.rs`,
  `fingerprint.rs`, `rng.rs`, and `parse.rs`: shared generator
  internals. Keep comments on 0-based internal indices vs 1-based user labels,
  deterministic RNG, bonding cutoffs, and approximation limits.
- `core/isostat/permutation.rs`: permutation-invariant RMSD and the superposition
  behind it. It knows nothing about energies, thresholds, or clustering policy.
  One search stops at `SEARCH_WORK_LIMIT`, the worst-case guard for clusters of
  identical fragments; stopping early can only miss a duplicate.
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
- `web/job_report.rs` and `web/job_report_template.html`: a job's
  `results/report.html`, under the same rules. The engine's `results.rs` gathers
  the state's numbers into `JobReport`; this module adds only what a picture
  needs, in Rust: centred coordinates, bonds from the job's bond rules, the
  bonds a held structure formed or broke against the geometry its step started
  from (a sampled conformer's parent), and that geometry fitted onto it, drawn
  underneath. Pictures stop at `MAX_EMBEDDED_ATOMS`. The page's "Try another
  selection" sends the numbers a person types, as `job.toml`'s `keep` table, to
  the embedded module's `select` and shows its answer and the `keep =` line; it
  offers the final ensemble, or before that the latest complete step, among the
  candidates `go` would select from again (`results::report_selection`), and
  selects nothing itself.
- `web/workbench.rs` and `web/workbench_template.html`: `workbench.html`, the
  offline page each release publishes beside the archives, under the same rules.
  It opens XYZ, `.gjf`, `.inp`, and Gaussian and ORCA logs (an optimization plays
  as a trajectory, `coordinates::parse_structure_text`), turns clicked bonds into
  `gen torsion` seeds, assembles `gen assemble` clusters from fragments, and runs
  `isostat` on an ensemble, through `MemoryFiles`, a `GeneratorFiles` over the
  text the page holds. The page keeps each file's text and sends it with every
  call, so a call reads the file as the command would; it maps a click to one of
  the bonds Rust offered and decides nothing. Bonds are suggested by chemical
  mode, less those with only hydrogens beyond one end; any turnable bond may be
  picked. One generation stops at `MAX_GENERATED`, because the page computes on
  its only thread. The energy unit chosen under Remove duplicates goes with
  every call (`FileRequest::energy_unit`), so the frame label and the duplicate
  table read a file's energies alike; an extended XYZ file read without one
  answers `unit_needed` and shows no relative energy.
- `web/api.rs`: the calls a page makes into Rust, one JSON string in and one out,
  as plain Rust so native tests run what the page runs: `report_call` answers
  `version` and `select`, and `call` also the workbench's `read`, `frames`,
  `rotors`, `torsions`, `assemble`, and `dedup`. A bad request is an error
  answer, never a panic, which would trap the module.
- `web/page_wasm.rs`, `web/wasm_loader.js`, and `crates/sayuki-web/build.rs`: the
  two embedded modules (`PageWasm`) as base64 and the pages' loader, which
  instantiates a module asynchronously, checks its version against the page's,
  and instantiates it again after a trap. Pages need `'wasm-unsafe-eval'` in
  their CSP. `scripts/check-wasm.mjs` runs both built modules through this loader
  in Node.
- `core/thermo.rs`: Gaussian and ORCA frequency-log parsing, RRHO/qRRHO,
  single-point combination, table import, and ensembles, on text and frames. A
  log is read for its last frequency analysis only, a table short of 3N-6 modes
  is refused, the entropy includes R ln M of the spin multiplicity, and a
  Gaussian log's own atom masses drive translation and rotation. Labelled
  energies are read in the unit beside them (`xyz::labelled_energy_hartree`), a
  free energy is never the electronic reference, `thermo ensemble` takes its
  temperature and standard-state check from isostat (`boltzmann_temperature`,
  `same_standard_state`), and `thermo combine` pairs only frames of one
  formula (`xyz::formula`), charge, and multiplicity.
- `core/evidence.rs`: what a CREST, xTB, Gaussian, or ORCA log says about
  convergence, and the verdict for the step that ran: converged, unconverged, or
  failed, and the geometries of an optimization with their energies
  (`gaussian_path`, `orca_path`; a Gaussian geometry carries the method's total,
  the last line of its part that `gaussian_electronic_energy` reads, so MP2's
  `EUMP2` and not the reference `SCF Done`). ORCA's stability verdict is its last
  verdict line: ORCA 7.0.0's `The lowest eigenvalue of the stability matrix of X
  indicates that the wavefunction is stable`, read by its number (negative is
  unstable) when it does not say stable; its `Lowest Eigenvalue of the stability
  matrix:` line, by its sign, and `The wavefunction in try  1/ 5 is unstable.`,
  printed before ORCA follows an instability and analyses the new solution; or
  the older `Stability Analysis indicates` a report quoted. What ORCA prints when
  its last try is still unstable no log has shown yet. An ORCA log in
  which the xtb under ORCA ignored an option (`Unknown option '--gxtb'`: a regular
  xtb runs GFN2-xTB for g-xTB) is failed even after a normal termination
  (`diagnose::orca_ignored_xtb_option`). Unknown output is unconverged, never converged. Every marker comes from
  a real log or the program's source; a new wording gets its own line and fixture,
  never a looser match.
- `core/diagnose.rs`: why a job-model calculation without a normal termination
  failed, in the program's own line, and what to change in 1.0 settings
  (`[programs]` load lines, a step's method or `memory_gb`). Its markers are the
  0.4 tables' lines from real logs, and ORCA 7.0.0's MOIST stop; an ORCA
  `[file ...]: Error` line no table knows is quoted without advice, because ORCA
  7.0.0 can stop on one without its error-termination line. `Evidence::read`
  records a known cause as `failure`, which makes the verdict failed, not
  unconverged. A match never passes a structure, and a log with a normal
  termination is not read, except for the ignored xtb option above.
- `core/topology.rs`: bond graphs with metal-aware cutoffs, pair overrides such as
  `Pd-N`, and the bonds and metal coordination a step changed. A change whose two
  distances both lie within `NEAR_CUTOFF_ANGSTROM` of the cutoff says so in its
  sentence and still holds the structure.
- `core/gate.rs`: the suspicious checks on a converged structure (topology,
  protected tetrahedral configurations, imaginary frequencies at minima, `<S**2>`, stability) and `decide`, which turns
  a verdict and its findings into one of the four structure states.
- `core/keep.rs`: `KeepTable` (a preset and the numbers that differ, as
  `job.toml` and the pages write it), `KeepRules`, and `select`, the selection
  after a step through isostat in CREGEN mode (`all` through `weigh_frames`,
  isostat with every frame its own cluster, so populations count mirror
  degeneracy under every rule unless stereocenters are protected), shared by the job model and,
  through wasm, the pages, so a rule tried in `report.html` keeps what the next
  `go` would. A structure left out says why in that rule's numbers: a duplicate,
  above the energy window, or beyond the population or count limit. The state
  records the rules each selection used (`kept_with`, `FinalRecord::keep`), and
  `go` selects again where `job.toml`'s differ: the latest step while no later
  step has started, and the final ensemble.
- `core/solvent.rs`: the solvent table that maps one name onto each program's
  keyword, shared by the job model and the 0.4 menu.
- `engine/job.rs` and `engine/job/`: the 1.0 job model. `spec.rs` reads
  `job.toml` and expands presets; `edit.rs` changes its solvent, charge and
  multiplicity, advance mode, a step's pilot, and a step's method through
  `toml_edit`, checks the new text as a whole job before writing it, and refuses
  molecule changes once a step has run; `site.rs` owns `site.toml`, its lookup order,
  and `site import`/`export`, and refuses queue, account, and walltime values that
  are not one word; `state.rs` owns `.sayuki/state.json`, structure IDs, the
  molecule the calculations were written for, and the job lock, and reads a state
  only when every step name, ID, and work directory in it is one SayukiClus
  makes; `method.rs` resolves and fills method templates, and `method/orca.rs`
  holds what `check` refuses or warns about in an ORCA method, from the ORCA 7.0
  manual and real 7.0.0 logs; `program.rs`
  reads GOAT's final ensemble and CREST's conformer file. GOAT's final table count must agree with the XYZ frame count before per-frame checks. It also
  holds the four program adapters; `keep.rs` re-exports core's selection; `check.rs`
  holds the preflight checks. `results.rs` rebuilds `results/` from the state
  alone and decides nothing. `executor.rs` runs a step in batches recorded in
  the state before anything starts, writes each calculation's `run.sh` and its
  `method.txt`, refuses to write or judge anything once `job.toml`'s molecule
  differs from the recorded one, wraps each batch up through the gate, and
  decides the advance: review stops, a pilot stops, and auto goes on only while
  `max_held` allows. `scheduler.rs` writes and submits the Slurm/PBS array and
  wrap-up jobs, with `afterany` and a fallback to `status`/`go` when dependencies
  are refused, and looks queues up best effort. The array is saved in the state
  before the wrap-up job is asked for, and what a task reads or runs is the
  submitting user's and writable by no one else, at submission (`hand_over`) and
  again in the task. `review.rs` holds `retry`,
  `accept`, and `drop`, which change only the latest step. `report.rs` prints
  `status`, its row in the table of several jobs (`status_row`), and the
  summaries; `status_as_is` is `status` without wrapping anything up.
  `bundle.rs` is `dev bundle`: one zip for the group's maintainer with `status`,
  `check`, the job's small files, the state, the work directories of held
  structures and of a running batch, the scheduler output, the site settings, and
  the last probe. It changes nothing, reads what it can and notes the rest, follows
  no link, takes no binary file, cuts large logs to their head and tail, and stops
  at `MAX_TOTAL`; `bundle/zip.rs` writes stored entries by hand, so no compression
  crate is needed. `evidence_report.rs` is `dev evidence`: the job model's own
  readers on one log (evidence, verdict, the gate with default checks, and a
  frequency log's thermochemistry under default `[thermo]`), for checking a new
  program version such as ORCA 7 before a group moves to it; it decides nothing
  and writes nothing. `probe.rs` is `site init`'s compute-node probe: the
  job only writes plain files, and `site probe` judges them on the login node.
  `migrate.rs` is `dev migrate`: it reads a 0.4 project's files as plain TOML
  tables under the 0.4 key aliases, proposes a `job.toml`, and writes it only
  when nothing needs a person and the proposal loads as a job. A number equal to
  the 0.4 template's (`TEMPLATE_*`) gives way to the preset or the site; those
  numbers come from `examples/lab-production` and `examples/lab-quick`, which
  stay unchanged as the record of the two templates. It also turns the 0.4
  menu's `defaults.toml` into `site.toml`, once.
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
- The user documentation is four pages in English and Chinese, two references,
  and the index. Write it around the six tasks of section 4 of the overhaul, in
  the 1.0 commands only; no page may teach a `dev` command except `dev bundle`
  and, for maintainers, `dev migrate`.
- `docs/quickstart.en.md` and `docs/quickstart.zh.md`: installation, site
  settings, one job, held structures, and results, within two printed pages
  (gate 6). Anything else belongs in the manual, the maintainer guide, or the job
  reference.
- `docs/manual.en.md` and `docs/manual.zh.md`: one section per task, T1 to T6,
  after a short "how a job runs" with the menu and the agent skill. Its commands
  and file names must be ones the binary takes and writes; prefer linking to the
  job reference over repeating a field's details.
- `docs/tools.en.md` and `docs/tools.zh.md`: how `gen torsion`, `gen assemble`,
  `isostat`, and `thermo` decide, carried over from the 0.4 manual's tool
  chapters. Fix the tools' behavior notes here; their options live in the
  command reference.
- `docs/maintainer-guide.en.md` and `docs/maintainer-guide.zh.md`: installing
  without root for a person or a group, program load lines, `site init` and the
  probe, sharing the site file, `[methods]` and templates, `dev bundle`, and
  `dev migrate`. PBS is marked experimental here, in the job reference, and on
  `check`'s scheduler line (`job/check.rs`) until
  a real cluster has run it.
- `docs/command-reference.md`: every visible command's help, written by `sayukiclus
  dev reference -o docs/command-reference.md` (`src/cli/reference.rs`). Never edit
  it by hand: `tests/cli_help.rs` fails when it differs from the binary's help.
- `docs/job-reference.en.md` and `docs/job-reference.zh.md`: the 1.0 commands,
  the job directory, every `job.toml` and `site.toml` field with its default,
  what may change after a step has run, and "The 1.x contract", which
  `tests/contract.rs` checks. Keep these in step with `spec.rs`, `site.rs`,
  `edit.rs`, `results.rs`, and the presets whenever a key, default, column, or
  comment key changes.
- `docs/index.en.md` and `docs/index.zh.md`: documentation front doors. Keep
  these short and point first to the quick start.
- `docs/packaging.md`: release archives, the release workflow, installer
  options, and local packaging, for developers.
- `docs/archive/`: the 0.4 documentation under `archive/0.4/` (manual, user
  guide, configuration, CLI reference, backends, troubleshooting) and retired
  development records: roadmaps, backend research, the MLFF roadmap, the Molclus
  gap, server validation logs, generator and thermochemistry design notes, and
  the Shermo comparison. They are history: do not update them, and do not link
  the user pages to them except as the 0.4 record. Release archives leave the
  folder out.
- `skills/sayukiclus/`: the agent skill. `SKILL.md` holds the questions and
  approval rules, `references/jobs.md` the job, settings, and migration notes,
  and `references/recovery.md` status, held structures, and results. Keep its
  commands and version notes in step with the CLI: a change to a job command, a
  preset, a `job.toml` key, or a held reason may need a line here. The
  release workflow packages the folder as `sayukiclus-skill.zip`.
- `docs/usability-test.zh.md` and `docs/usability/`: the usability protocol, its
  public materials, and one report per round. Agent sessions and snapshots hold
  real logs and server details and stay out of the repository.
- `docs/wiki/`: generated GitHub Wiki source, one wiki page per user page with
  links rewritten to wiki names (`scripts/sync-wiki-docs.sh`). Update the page in
  `docs/` first, then run the script; do not edit generated Wiki pages except
  when changing the sync script itself.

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
  and the installer both depend on it, and `scripts/test-install-release.sh`,
  which runs the installer against local fixture releases. The workflows use the
  rustup each runner image ships and never run an unverified installer.
- Release archives include `scripts/smoke-release.sh`. The installer
  `scripts/install-release.sh` downloads private GitHub release assets via
  `gh` or `GH_TOKEN`, checks the archive against the release's `SHA256SUMS`
  (required from v0.4.0-alpha.6 on), installs the binary, and runs the no-Rust
  smoke test by default.
- `scripts/orca-check.sh`, also in the archives, checks a new ORCA version on a
  cluster: cheap HF-3c and tight-binding calculations whose outputs carry each
  line the job model reads from ORCA, each read with `sayukiclus dev evidence`
  against the verdict it should give. Each run creates a fresh directory and
  publishes the archive only after packing succeeds. Its outputs
  hold paths, user names, and hosts, and stay out of the repository; fixtures
  from them are trimmed as for rc.1. The 7.0.0 run is `tests/fixtures/orca7/`.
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

- `sayukiclus` alone at a terminal, or the hidden `sayukiclus menu`: the numbered
  menu. On first use with no site settings it asks to read them from a job script
  or import a file. It lists the status table of the jobs here and the structure
  files without a job, and offers fixed options: make jobs (pick files, route,
  solvent, and charge and multiplicity for files that do not say; then a pilot of
  3 is suggested for a job with a transition metal, and automatic advance is
  offered, default no, only to closed-shell main-group jobs), run the next step of
  one or every job, show a job, retry, drop, or accept held structures, change
  settings, and site settings. Piped or captured, bare `sayukiclus` prints the
  help. Every command's output is English.
- `sayukiclus new <file>...`: one job directory per structure file, named after
  it (`-o` for one file), with a copy of the structure and a `job.toml` for the
  standard route (CREST, Gaussian opt+freq, ORCA single point) or, with
  `--quick`, CREST alone. Charge and multiplicity are written only when the file
  does not carry them. With no file it lists the structure files here, and names a
  file it could not read.
- `sayukiclus check`: prints the site, molecule, each step's method and keep
  rule, a PATH check of each program (an `orca` that is the GNOME screen reader
  fails, from a read of the file), and the scheduler. It warns when
  `advance = "auto"` and the last probe found that compute nodes cannot submit,
  and when a template's solvent does not match `[molecule] solvent` (a route with
  `SCRF`, or an ORCA CPCM/SMD/COSMO line, in a job without one, or neither in a
  job with one, unless the template has `{solvent}`). It fails on a method in
  paper notation that the program refuses, Gaussian's `def2-SVP` or `D3(BJ)` in
  either program (`method::paper_notation`), with the program's own name for it,
  and on an ORCA `!` line with `PALn`, a process count beside the `%pal` the
  step's cores give (`method/orca.rs`, which holds the checks from the ORCA 7.0
  manual); an `.inp` used `from-input` loses its `PALn` with its `%pal`. It fails
  on ORCA 7's MOIST solvation beside SMD, DRACO, or a `%cpcm` block, read on the
  rendered input, so a keyword method in a solvent cannot name a MOIST model;
  MOIST's solvent models count as a template's own solvent, and `{solvent}`
  beside one is warned. It fails on `UseGPU true` with a range-separated hybrid,
  whose energies ORCA 7.0.0's manual says are wrong on the GPU, and warns on any
  other `UseGPU`: only RI-JK runs there, and SayukiClus requests no GPU. It warns
  on `g-xTB` while `[programs.orca] load` sets no `XTBEXE`, because ORCA's regular
  xtb runs GFN2-xTB for it. ORCA 7.0 g-xTB requires a gas-phase job and input.
- `sayukiclus go [jobs...]` runs those checks for the next step, runs its
  calculations as `.sayuki/<step>/<id>/run.sh`, `[resources] parallel` at a time,
  records each structure's state, selects with the step's keep rule, and after
  the last step adds up `[final] energy` and applies the final keep. Each step
  runs as batches recorded in `.sayuki/state.json` before any calculation starts;
  an interrupted `go` reruns only calculations without an `exit_code`. `pilot = N`
  runs the N lowest structures first and stops. `advance = "review"`, the
  default, stops after every step; `advance = "auto"` retries unconverged
  structures once from their last geometry and goes on while at most `max_held`
  (0.1) of a step's structures are held. Under `[scheduler] kind = "slurm"` or
  `"pbs"`, `go` submits each batch as an array job, whose task N runs the N-th
  `run.sh`, and a one-core wrap-up job with `afterany` that runs `dev wrapup`;
  when the scheduler refuses the dependency, `status` or `go` wraps up once the
  calculations end. A calculation the scheduler stopped (time limit, `scancel`,
  node failure) has a log but no `exit_code` and is failed, whatever its partial
  log shows, so `auto` never reruns it by itself. Files go to
  `.sayuki/jobs/<step>-<n>/`. `notify` asks for scheduler mail on the wrap-up job,
  which `scontrol update` renames with the step's summary.
- `results/`: rebuilt from the state after every wrap-up and every `retry`,
  `accept`, or `drop`: `summary.csv` (UTF-8 with a BOM, with `frame` and a 0-based
  `vmd_frame`), `ensemble.xyz` with `id=` and `E=` or `G=` comments,
  `structures/NN_cXXX_dG0.00.gjf` and `.xyz` (`[results] structures`),
  `steps/N-name.xyz`, `held/` with each held calculation's log and optimization
  path, `logs/` for the five lowest, `methods.txt`, and `report.html`, one offline
  page with the route, the ranked table and its ΔE/ΔG and population charts, a 3D
  view, and the held structures with their reasons, changed bonds, and files,
  each over the geometry the gate compared it with. Its "Try another selection"
  selects the final ensemble, or before that the latest complete step, again in
  the browser with other keep numbers, through the embedded module, and gives the
  `keep =` line that makes `go` do the same.
  `sayukiclus results` rebuilds it by hand. Every multi-frame file is checked for the job's atom order.
- `sayukiclus status [jobs...]` prints each step, the held structures with their
  reasons, decisions made by hand, the queue, and the final ensemble, and wraps up
  a batch whose wrap-up job is gone. `go` and `status` with no argument take this
  directory when it is a job, else every subdirectory with a `job.toml`. With
  several jobs `status` prints one table, `JOB STEP RESULT NEXT`: the latest step
  as `2/3 dft done`, its structures with held ones counted by the check that held
  them (`imaginary freq`, `bond change`, `spin contaminated`, `unstable
  wavefunction`, from `checks` in the state), or a running batch's progress, and
  the next action, `you: ...` or `wait ...` with the time left.
- A failed calculation's reason quotes the program's line and, for a cause
  `core/diagnose.rs` knows, what to change; one whose `run.sh` ended with status
  137 (SIGKILL, usually the memory limit) is failed with that reason. Neither is
  retried by `advance = "auto"`. `options` on a CREST or xTB step adds
  command-line words after the job's own (`spec::program_options` refuses those
  the job sets and anything the shell would read); `check` and `methods.txt`
  show them.
- `sayukiclus retry`, `accept --reason`, and `drop` act on held structures of the
  latest step: unconverged and failed structures can only be retried or dropped,
  and an earlier attempt stays as `<id>.attemptN`; `retry --prepare` writes the
  retry's inputs and stops until the next `go`.
- `sayukiclus stop` cancels a running step's wrap-up job, then its array
  (`scancel`/`qdel`; a job already gone counts as cancelled). `status` wraps the
  step up once both have left the queue, and stopped calculations are failed.
  A step running on this machine stops with Ctrl-C.
- `sayukiclus site`: `site show` prints the combined settings, `site export`
  writes them with templates inline, and `site import` copies such a file into
  `~/.sayukiclus/` (`SAYUKICLUS_HOME`). `site init --from job.sh` writes the
  scheduler, resources, load lines, and mail address of a job script into the
  user's `site.toml`, key by key into an existing one, and `site init` then
  submits a probe job that loads each program, runs one cheap single point
  (Gaussian HF/3-21G, ORCA HF-3c, xTB GFN2; CREST `--version`) on dopamine or
  `--molecule` with the site's cores and memory, names a closed directory with its
  `chmod` fix, and checks sayukiclus on the node, job dependencies, mail, and
  submission from compute nodes. `site probe` reads the findings from
  `~/.sayukiclus/probe/<n>/`; without a scheduler the probe runs here at once.
- `sayukiclus dev migrate [dir] [--dry-run] [--force]`: writes `job.toml` into a
  lab-gaussian-orca or lab-quick project that `new` or the 0.4 menu made, or into
  each such project in a folder. It carries over the molecule file, charge and
  multiplicity (which must agree between the stage files, the CREST input, and a
  `.gjf`/`.inp` molecule), one solvent for every program, the Gaussian route and
  ORCA `!` line as method keywords without the job keywords and solvent, and
  selection, cores, memory, time limits, and thermochemistry settings a person
  changed from the template. Notes say what is left to the site or to CREST's
  defaults, and that runs are not carried over. A project of another template,
  another program, files that disagree, Link 0 lines other than cores, memory,
  and checkpoint, input after the Gaussian coordinates, or an ORCA block other
  than `%pal`, `%maxcore`, and SMD gets a report and a proposed `job.toml`
  instead, and exits 1. The 0.4 menu's `~/.sayukiclus/defaults.toml` becomes
  `site.toml` the first time a 1.0 command reads the site while there is none,
  with a note on stderr; the old file stays for a 0.4 binary.
- `sayukiclus dev bundle [job] [-o FILE]`: writes `<job>-bundle.zip` for the
  group's maintainer, with `status` and `check` as they stand, `job.toml` and the
  job directory's small text files, `.sayuki/state.json` (as `sayuki/`), the work
  directories of held structures and their attempts, the scheduler scripts and
  output, `results/methods.txt` and `summary.csv`, the combined site settings, and
  the last probe. A broken `job.toml`, state, or site becomes a line in its
  README.txt; it says the archive holds paths, user names, and site settings.
  The manual, the maintainer guide, and the skill name it, though `dev` is
  otherwise undocumented.
- `workbench.html`, a release asset that `sayukiclus dev workbench` writes: one
  offline page that opens `.xyz`, `.gjf`, `.inp`, and Gaussian and ORCA `.log` and
  `.out` files, plays an optimization's geometries with their energies, makes
  torsion seeds from bonds clicked in the 3D view, assembles cluster seeds from
  fragments with copies, a box or shell, and fixed fragments, removes duplicates
  from an ensemble as `isostat` does, and downloads each result as XYZ. Every
  computation is the command line's own code in the embedded module.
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
  extended XYZ must set it because ASE writes eV without saying so; its atoms are
  read from the columns `Properties=` declares (`xyz::extended_layout`).
  Frames of different formulas are refused, and so are free energies of
  different standard states (`same_standard_state`). Output comments keep an
  input's `source_frame` and `run_frame`, add the position as `input_frame`
  (`provenance_pieces`), and keep a free energy's `T` and standard state as
  top-level fields (`basis_pieces`).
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
  `standard_pressure_atm=...`, `standard_state_correction_kcal_mol=...`, and
  `spin_multiplicity=...`,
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
- `sayukiclus dev run`: splits `traj.xyz` into `.sayukiclus/run-*/frame_XXXXXX/`,
  runs a generic shell command per frame, extracts optional energies from
  `run.log`, and writes `isomers.xyz` with `source_frame=` provenance when an
  energy is collected. It supports `--jobs` parallel frame execution,
  `--resume` reuse of completed frame directories, and command placeholders for
  `{charge}`, `{multiplicity}`, and `{uhf}`.
- `sayukiclus dev workflow`: runs a source stage and then `isostat` as one
  command. `--source run` is the default `traj.xyz -> isomers.xyz ->
  cluster.xyz` loop, `--source sample` runs CREST-style sampling into
  `sampled.xyz`, `--source thermo` computes RRHO/qRRHO labels before final
  sorting, and `--source isostat` performs pure config-first post-processing
  on an existing multi-frame XYZ.
- `sayukiclus dev sample`: runs an external sampling command in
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
- `sayukiclus gen torsion` (`generate gentor`): first standalone Molclus `gentor`-like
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
- `sayukiclus gen assemble` (`generate genmer`): first standalone Molclus `genmer`-like
  fragment assembler. It reads one or more single-frame fragment XYZ files,
  accepts `--copies` for each fragment, places rigid fragment copies with
  deterministic random rotations (a uniform unit quaternion, `uniform_rotation`,
  three draws) and translations inside a cubic `--box-size`, writes the charge
  and, when the spins couple one way, the multiplicity the fragments fix
  (`genmer_multiplicity`; `charge=` alone otherwise),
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
- `sayukiclus dev inspect`: summarizes a run directory from `manifest.json` or
  per-frame `status.json` files. It intentionally stays offline and does not
  query Slurm/PBS, even when `scheduler.json` exists beside the manifest.
- `sayukiclus dev doctor`: checks platform, config loading, input planning, xTB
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
/Users/hikarisakurai/.cargo/bin/cargo run -- dev workflow -i examples/traj.xyz --command "cp input.xyz result.xyz && echo E=-1.0" --result-xyz result.xyz --energy-regex 'E=([-+0-9.]+)' -o /tmp/sayuki-workflow-cluster.xyz --isomers-output /tmp/sayuki-workflow-isomers.xyz --workdir /tmp/sayuki-workflow-work
/Users/hikarisakurai/.cargo/bin/cargo run -- dev run -i examples/traj.xyz --backend xtb --xtb-bin "sh -c 'cp input.xyz xtbopt.xyz && echo GEOMETRY OPTIMIZATION CONVERGED && echo TOTAL ENERGY -1.0'" --xtb-gfn 2 --xtb-opt-level tight --xtb-solvent water --xtb-solvent-model alpb --workdir /tmp/sayuki-xtb-smoke --output /tmp/sayuki-xtb-isomers.xyz
/Users/hikarisakurai/.cargo/bin/cargo run -- dev run -i examples/traj.xyz --backend orca --orca-bin "sh -c 'cp input.xyz orca.xyz && echo THE OPTIMIZATION HAS CONVERGED && echo FINAL SINGLE POINT ENERGY -1.0 && echo ORCA TERMINATED NORMALLY'" --orca-keywords "B97-3c Opt XYZFILE" --workdir /tmp/sayuki-orca-smoke --output /tmp/sayuki-orca-isomers.xyz
/Users/hikarisakurai/.cargo/bin/cargo run -- dev run -i examples/traj.xyz --backend gaussian --gaussian-bin "sh -c 'cat >/dev/null; echo E2 = -0.1D+00 EUMP2 = -1.0D+00; echo Normal termination of Gaussian'" --gaussian-route "MP2/6-31G(d)" --workdir /tmp/sayuki-gaussian-smoke --output /tmp/sayuki-gaussian-isomers.xyz
/Users/hikarisakurai/.cargo/bin/cargo run -- dev run -i examples/traj.xyz --backend mopac --mopac-bin "sh -c 'printf \"FINAL HEAT OF FORMATION = -10.0 KCAL = -41.84 KJ\n\" > mopac.out && cp input.xyz mopac.xyz' sh" --workdir /tmp/sayuki-mopac-smoke --output /tmp/sayuki-mopac-isomers.xyz
/Users/hikarisakurai/.cargo/bin/cargo run -- dev run -i examples/traj.xyz --backend ase --ase-python sh --ase-script examples/fake_ase_bridge.sh --workdir /tmp/sayuki-ase-smoke --output /tmp/sayuki-ase-isomers.xyz
/Users/hikarisakurai/.cargo/bin/cargo run -- dev sample -i examples/traj.xyz -o /tmp/sayuki-ase-sampled.xyz --engine ase-md --ase-python sh --ase-script examples/fake_ase_sampler.sh --workdir /tmp/sayuki-ase-sample-work
/Users/hikarisakurai/.cargo/bin/cargo run -- dev run -i examples/traj.xyz --backend openbabel --obabel-bin "sh -c 'cp input.xyz obabel.xyz && echo 1 molecule converted' sh" --obabel-gen3d --obabel-minimize --obabel-ff UFF --workdir /tmp/sayuki-obabel-smoke --output /tmp/sayuki-obabel-isomers.xyz
/Users/hikarisakurai/.cargo/bin/cargo run -- dev sample -i examples/traj.xyz -o /tmp/sayuki-sampled.xyz --workdir /tmp/sayuki-sample-work --crest-bin "sh -c 'cp input.xyz crest_conformers.xyz && echo crest fake'" --crest-runtype v3 --dry-run
/Users/hikarisakurai/.cargo/bin/cargo run -- dev sample -i examples/isomers.xyz -o /tmp/sayuki-sampled.xyz --workdir /tmp/sayuki-sample-both-work --crest-bin "sh -c 'cp input.xyz crest_conformers.xyz && cp input.xyz crest_rotamers.xyz'" --collect both
/Users/hikarisakurai/.cargo/bin/cargo run -- dev workflow --source sample -i examples/traj.xyz --sample-output /tmp/sayuki-workflow-sampled.xyz -o /tmp/sayuki-workflow-sample-cluster.xyz --workdir /tmp/sayuki-workflow-sample-work --crest-bin "sh -c 'cp input.xyz crest_conformers.xyz && echo crest fake'" --dry-run
/Users/hikarisakurai/.cargo/bin/cargo run -- dev inspect /tmp/sayuki-xtb-smoke
/Users/hikarisakurai/.cargo/bin/cargo run -- dev workflow --config examples/sayuki.toml --dry-run
/Users/hikarisakurai/.cargo/bin/cargo run -- dev doctor --config examples/sayuki.toml --crest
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

- `tests/cli_help.rs`: the version, the top-level help, the answers for retired
  0.4 commands and their exit codes, the compact and full help of the tools
  and `dev` commands, `dev build-info` and `dev workbench`, in a build with
  or without the wasm modules, and that `docs/command-reference.md` is what
  `dev reference` writes.
- `tests/cli_menu.rs`: the menu, driven through stdin with `sayukiclus menu`.
- `tests/cli_text_files.rs`: reading files saved by Notepad, through `new`.
- `tests/cli_doctor.rs`: `dev doctor` backend checks.
- `tests/cli_isostat.rs`: `isostat` sorting/report behavior.
- `tests/isostat_scale.rs`: `isostat`'s time bounds on ten thousand conformers
  and on clusters of identical fragments. Ignored in the debug run; CI runs it
  on the release build with `--ignored`.
- `tests/fuzz_parsers.rs`: a deterministic mutation fuzzer over every reader of
  structure files, program logs, thermochemistry, `job.toml`, `site.toml`, the
  0.4 task file, decoded bytes, and the pages' calls, which must never panic.
  Its corpus is synthetic, built from the markers the readers look for. A few
  cases run in the debug run; CI runs 300 per file on the release build with a
  seed from the run. A new reader, or a new marker it looks for, belongs in its
  readers or its `TOKENS`.
- `tests/contract.rs`: the 1.x contract of section 11, pinned: the command set
  and exit codes, each `job.toml` and `site.toml` table's field names and the
  words its fields take (read back from serde's refusal of an unknown field), the
  four structure states, the energy keys an XYZ reader recognizes, and
  `results/`'s layout, `summary.csv` columns, and XYZ comment keys after the
  standard route. Each list is checked against both job references. A failure
  is a break of the contract: fix the code; a list changes only for 2.0.
- `tests/rc1_reference.rs`: release gate 4, the reference data measured on the
  rc.1 candidate: CREST 3.0.2 ensembles with CREGEN's own counts, which pin what
  `isostat --mode cregen` gives (dopamine 50 against CREGEN's 40), and Gaussian
  frequency excerpts against Shermo 2.6 within 0.01 kcal/mol. Its fixtures in
  `tests/fixtures/rc1-reference/` are trimmed and say how they were made. A rule
  change that moves a count updates `reference.csv` in the same commit, with the
  reason.
- `tests/v11_selection.rs` runs the 1.1 frequency windows, stereocenter gate, GOAT reader and recorded degeneracies through the CLI. The native executor and offline report share the E/G window logic in `core/keep.rs`.
- `tests/orca7_reference.rs`: real ORCA 7.0.0 logs from `scripts/orca-check.sh`,
  trimmed in `tests/fixtures/orca7/` (whose README says how and what they
  showed), read with `dev evidence` against `expected.csv`: verdict, state,
  stability, energy, and reason, and the thermochemistry against ORCA's own. A
  reader change that moves a row updates the table in the same commit.
- `tests/cli_generate_gentor.rs`: `gen torsion` behavior.
- `tests/cli_generate_genmer.rs`: `gen assemble` behavior.
- `tests/cli_run.rs`: `dev run` and runner backend presets.
- `tests/cli_sample.rs`: CREST-style `dev sample` behavior.
- `tests/cli_sample_ase.rs`: ASE-MD sampling bridge behavior.
- `tests/cli_thermo.rs`: `thermo` parsing, combination, import, and ensembles.
- `tests/cli_workflow.rs`: `dev workflow` source pipelines.
- `tests/cli_migrate.rs`: `dev migrate` on 0.4 projects built from the
  `examples/lab-*` templates and the project files the 0.4 `new` wrote, and the
  move of the menu's `defaults.toml`.
- `tests/cli_job.rs`: the job model end to end, with the fake programs and
  structures of `tests/common/job.rs`, which `cli_menu.rs` shares. Each test
  writes a `site.toml`
  under its own `SAYUKICLUS_HOME` that points at fake programs printing real-log
  markers, chosen by the structure ID in the work directory's name. `FakeSlurm`
  plays the scheduler: `sbatch` queues scripts into a directory, `squeue` reads
  their states, `scancel` marks a job done, and `run` executes a job's script, an
  array once per task, so running jobs in ID order keeps every `afterany`. Marker
  files make it refuse
  dependencies or submission from inside a job. `fake_pbs` builds the same queue
  answering as PBS Pro: `qsub` IDs with the server name (and `[]` for arrays),
  `qstat`'s table or "Job has finished", `qdel`, and `#PBS -J` tasks with
  `PBS_ARRAY_INDEX`. The probe tests check the closed-
  directory message only when not running as root, because root enters every
  directory.

Shared integration-test helpers live in `tests/common/`. Generator XYZ fixtures
live in `tests/common/generate.rs` and the job tests' fake programs in
`tests/common/job.rs`; keep fixture-only `allow(dead_code)` scoped to those
modules because each integration target compiles its own copy of `tests/common`.

Before committing Rust changes, run:

```bash
/Users/hikarisakurai/.cargo/bin/cargo fmt -- --check
/Users/hikarisakurai/.cargo/bin/cargo clippy --all-targets -- -D warnings
/Users/hikarisakurai/.cargo/bin/cargo test
/Users/hikarisakurai/.cargo/bin/cargo clippy -p sayuki-core -p sayuki-web --target wasm32-unknown-unknown -- -D warnings
```

Plain `cargo test` and `cargo clippy` cover every crate in the workspace. The
last command needs `rustup target add wasm32-unknown-unknown` once; CI runs it in
its `wasm` job, with `-p sayuki-wasm --all-features`. For changes to a page,
`api.rs`, or the wasm crate, also build and check both modules, rebuild the
binary, which embeds them, and open the page in Chromium:

```bash
scripts/build-wasm.sh
node scripts/check-wasm.mjs
```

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
