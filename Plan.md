# SayukiClus Active Plan

Updated: 2026-12-12.

This file is the current decision source for active development. The 1.0 overhaul was adopted on 2026-12-05; its design and decisions D1–D14 are in `docs/v1-overhaul.zh.md`, and this file tracks its milestones. The completed alpha3 roadmap was archived to `docs/archive/roadmap-v0.4-alpha3.md`.

## Current Goal

Rebuild SayukiClus into a 1.0.0 release that group members can run without learning the commands or the task files, following `docs/v1-overhaul.zh.md`. Feature work on 0.4 is frozen: the generator (G1–G14) and the other 0.4 surfaces only get bug fixes. M0 through M6 are complete: 1.0.0-beta.1, 1.0.0-beta.2, and 1.0.0-rc.1 were released, the rc.1 validation of 2026-12-09 ran gates 1–4 on the candidate, and 1.0.0 was released on 2026-12-09 from `main` at `4042abd`. The current milestone, 1.1, covers conformer selection, stable installation and the ORCA 7 sampling and refinement routes below. 1.1.0-rc.1 is prepared with its version and release notes; the tag is the maintainer's. It was prepared without a release validation on a real cluster, because the test server was full, so 1.1.0 waits for the runs listed under 1.1 development.

## Development Rules

- Keep `dev` as the integration branch; merge to `main` only for releases.
- Use feature branches with plain names, without a tool prefix such as `codex/` or `claude/`.
- Commit under the user's own git identity, without co-author trailers for AI tools.
- A structure counts as finished only with positive convergence evidence from its program. When the evidence is missing or the output is unfamiliar, hold the structure; never pass it on. This applies to 0.4 fixes as well as 1.0 code.
- The default advance mode is review: each step is collected, checked, and summarized automatically, and the next step starts only when a person runs `go`. Automatic advance is opt-in per job and still obeys the convergence gate.
- Site settings must work with user permissions only: no root, no system administrator.
- The repository is public. Real logs, structures, and anything about users or their servers stay out of it; fixtures from real logs are trimmed excerpts with placeholders for paths, user names, and host names.
- Keep `stage list` as a simple project index view; make `status` the
  production state overview.
- Keep `inspect` offline: it must read manifests and status files only, without
  querying Slurm/PBS or mutating work directories.
- Treat scheduler queue queries as best-effort. Missing `squeue`/`qstat`,
  completed jobs that have left the queue, and parse failures must not make
  `status` fail.
- Add enough comments around scheduler state files, status-query boundaries,
  cleanup safety checks, and generator approximation limits that future
  maintainers do not need to reconstruct the design from commits.
- Treat `docs/` as the canonical documentation source. Regenerate
  `docs/wiki/*.md` with `scripts/sync-wiki-docs.sh` after a user page changes,
  and `docs/command-reference.md` with `sayukiclus dev reference` after a help
  text changes, instead of editing either by hand.

## Active Phase O7: ORCA 7.0

Goal: keep the job model right for groups that move to ORCA 7.0, and choose what 7.0 adds that the group would use. The sources are the ORCA 7.0 manual's change log and its parallel, solvation, GPU, density functional, GOAT, and SURFF pages. The change log names none of the output lines SayukiClus reads as changed, and 7.0 still runs `orca` by its full path without `mpirun`, so the adapter, its scripts, and `%pal`/`%maxcore` stay as they are. The checks below are in 1.0.x; they come from the manual and need no new binary on the server.

- [x] `check` refuses `PALn`, and 7.0's `PALn(ixj)`, on an ORCA method's `!` line: SayukiClus writes `%pal nprocs` from the step's cores, which is also what it asks the scheduler for, so a second process count either starts ranks the scheduler did not give or leaves the cores idle. An uploaded `.inp` used `from-input` loses the word, as it loses its `%pal` block. Process groups are written as a `%pal` block with `nprocs {nproc}` and `nprocs_group N` in a template.
- [x] `check` reads MOIST, 7.0's new solvation library. Its continuum models, `GSOLV`, `SOLVENT(name)`, and a `%moist` block count as a template's own solvent in the solvent comparison. MOIST beside SMD, DRACO, or a `%cpcm` block fails, because ORCA 7 stops on it; that includes a keyword method in a solvent, which SayukiClus writes as SMD in a `%cpcm` block. `{solvent}` beside a MOIST continuum model is warned, because MOIST would add both models' solvation terms.
- [x] `check` refuses `UseGPU true` with a range-separated hybrid (the ωB97 family, `wr2SCAN`, CAM-, LC-, LRC-, COACH, the range-separated double hybrids, LibXC's, and `RangeSepEXX`): 7.0.0's manual says those energies are not correct on the GPU, and the run would end normally with a wrong energy. Revisit when a release fixes it. `UseGPU` otherwise gets a warning: only RI-JK runs on the GPU in 7.0.0, it needs ORCA's CUDA build, and SayukiClus asks the scheduler for no GPU.
- [x] Docs: 7.0 no longer accepts a partial match of a simple-input keyword, so a template that worked through one stops with `UNRECOGNIZED OR DUPLICATED KEYWORD`, which `diagnose` already explains.
- [x] Real ORCA 7 logs, at the cheap level (HF-3c, and `XTB2` and `g-xTB` through ORCA), for every marker in `core/evidence.rs` and `core/diagnose.rs`, which come from ORCA 6.1.1. `scripts/orca-check.sh` ran 14 cases with ORCA 7.0.0 on a cluster node on 2026-12-09; the outputs, trimmed, are `tests/fixtures/orca7/`, which `tests/orca7_reference.rs` reads with `sayukiclus dev evidence`. Every ORCA 6.1.1 marker is printed unchanged: the termination lines, the optimization verdicts with the two-line out-of-cycles sentence, the SCF lines, the final energy, the frequency table and symmetry number, `<S**2>`, and the input-error box (which `TIGHTSC` now reaches, as the change log's fix of partial keyword matches says). The thermochemistry agrees with ORCA's own printout (G−E(el) within 0.0001 kcal/mol). Three things did not, and are fixed:
  - The stability verdict is `The lowest eigenvalue of the stability matrix of 2.234e-01 indicates that the wavefunction is stable`, not the `Stability Analysis indicates ...` that issue #33 quoted, so the reader saw no verdict. It now reads that line, and a negative eigenvalue on it as the instability the manual defines; the older wording is still read.
  - MOIST beside SMD stops with status 55 and `[file ...]: Error (ORCA/MOIST): SMD is not available with moist`, without ORCA's error-termination line, which read as "may have been stopped". `diagnose` now knows the line, and quotes any other `[file ...]: Error` line of ORCA's.
  - `! g-xTB` calls `otool_xtb --gxtb`; the site's regular xtb 6.8.0 warned `Unknown option '--gxtb' provided`, computed GFN2-xTB, and ORCA ended normally, so the job model would have passed a GFN2 energy as g-xTB. The manual says g-xTB needs its own binary, as `otool_xtb` or named by `XTBEXE`. An ORCA log in which xtb ignored an option is now failed, with that advice, and `check` warns about a g-xTB method while `[programs.orca] load` sets no `XTBEXE`, or in a solvent, which 7.0's g-xTB lacks.
- [x] The unstable stability wording, from a second run of `orca-check.sh` on 2026-12-09 with two cases of UHF stretched H2 from a restricted guess (`unstable`, with `STABRestartUHFifUnstable false`, and `unstable-restart`), whose other fourteen outputs matched the first run's. ORCA 7.0.0 prints `Lowest Eigenvalue of the stability matrix:  -0.168739640061` and `* The wavefunction in try  1/ 5 is unstable. *`, then follows the instability, also with the restart off, and analyses the broken-symmetry solution, which it found stable. The reader now takes the try line, and a negative eigenvalue on the first line, as the instability; the last verdict line still decides, so both read as stable, and both are held by `<S**2>` (0.5997 for a singlet), as they should be. The two outputs are fixtures beside the first fourteen.
- [ ] MPI failure messages from real ORCA 7 logs.
- Deferred: further runs to obtain a final unstable wavefunction. The restricted H₂ case also ended with a positive eigenvalue after an initially negative one. The current reader holds a structure if its last verdict reports instability.

## 1.1 development

- [x] Intermediate frequency steps can screen by E, G, or the union of both windows (#36). The state records the screening quantity, temperature and thermochemical basis. The offline report uses the same selection.
- [x] Protect named tetrahedral centers before selection (#32). A protected job uses proper rotations for duplicate matching and counts each mirror state once.
- [x] Let `thermo ensemble` use the degeneracy exported by `isostat` (#43). The equal-G peroxide pair gives 1:2 with recorded degeneracies and 1:1 with unit weights.
- [x] The installer's default selects GitHub's latest stable release. Explicit tags still select prereleases.

- [x] ORCA GOAT/SURFF sampling beside CREST. On a compute node, two successive `go` commands in review mode sampled four ethanol conformers with ORCA 7.0.0, then optimized all four with gas-phase g-xTB. The final GOAT table and XYZ count must agree, and each frame needs a finite Hartree energy and a positive convergence flag.
- [x] Gas-phase `! g-xTB` single points and optimizations using the dedicated g-xTB 2.0.1 executable through `XTBEXE`. Water converged at −76.437513740590 Eh (single point) and −76.437641570810 Eh (optimized). The ordinary xtb fallback fixture must still fail. Solvated g-xTB is refused during preflight.
- [x] GPU single-point validation on water with ORCA 7.0.0 CUDA 13. PBE0/def2-SVP with RI-JK, `def2/JKsmall` and TightSCF took 11 SCF cycles with either setting of `UseGPU`. The energies were −76.276278628998 Eh on CPU and −76.276278629394 Eh on GPU. ORCA initialized a GPU DFIntPlan and the SCF process appeared in device telemetry. With a GPU reserved by Slurm and a local site executor, `go` also kept the structure and wrote the GPU energy to the final results. Native GPU requests in generated scheduler submissions remain open. The 7.0.0 guard on range-separated hybrids still applies.
- ORCA's property file, which now holds `<S**2>` and the SCF iteration count: the log stays the evidence; read the file only if a log turns out ambiguous.
- [x] 1.1.0-rc.1 prepared on 2026-12-12: the version, `docs/releases/v1.1.0-rc.1.md`, the job references' 1.x contract with `quantity`, and the skill. A review of `dev` found one problem, fixed: a structure without G was left out as `no G at T K (G at T K)`. The energy check of 2026-12-11 was compared offline with the real Gaussian and ORCA 7.0.0 frequency logs among the fixtures, which give identical energies both ways.
- [ ] Before 1.1.0, on a real cluster: the standard route in review mode with a chiral molecule, `quantity = "E_or_G"` on the Gaussian step, and its stereocenter in `protected_centers`; and a job started with 1.0.0 and stopped partway, carried on with the candidate. The G screening (#36), protected stereocenters (#32), recorded degeneracy (#43), and the consistency changes of 2026-12-11 have run only against fake programs. Close #32, #36, and #43 with 1.1.0.

## Active Phase V1: 1.0 Overhaul

Goal: reach the 1.0.0 release gates in section 13 of `docs/v1-overhaul.zh.md`. Each milestone ends in a usable release; nothing ships to group members before M4.

### M0: Decisions and safety fix

- [x] Write and adopt the overhaul plan, decisions D1–D13.
- [x] Cut `release/0.4` from `main` (v0.4.0-alpha.5) for 0.4 fixes.
- [x] Collect real failure logs from the group's servers: an xTB optimization that did not converge, an ORCA optimization that hit its cycle limit, ORCA and Gaussian SCF failures, a Gaussian NStep limit, a minimum with an imaginary frequency, a broken metal–ligand bond, and an open-shell job with spin contamination. Collect sanitized excerpts of the marker lines, not whole logs, and never push them to this repository.
  - [x] Received: xTB converged, out of cycles, and SCC failure; ORCA converged, out of cycles, SCF failure, and walltime; Gaussian converged, NStep limit, SCF failure, walltime, and Opt Freq.
  - [x] Generated instead on a test server, with Gaussian 16 C.02 and ORCA 6.1.1 on public molecules: eclipsed ethane `Opt Freq` converged to its torsional saddle point in both programs, with one imaginary frequency; the allyl radical gave `<S**2>` 0.96 with UHF and 0.78 with UB3LYP or UKS B3LYP, against 0.75; a `[Pd(NH3)5]2+` optimization converged with its apical NH3 pushed from 2.20 to 3.05 Å. alpha.6 passes all three, as 0.4 intends: `thermo` and `isostat` warn about the imaginary frequency, nothing reads `<S**2>`, and only `isostat --topology-check filter` against the input, which is off by default, catches the broken bond. Sanitized excerpts stay on the test server for M2 fixtures.
  - [x] ORCA's `NOT FULLY CONVERGED` is not an SCF result. ORCA 6.1.1's programs and the 6.0 and 6.1 manuals have no nearly converged SCF; the text comes from coupled cluster and from ORCA's abort for an unconverged wavefunction, which a real DLPNO-CCSD(T) run reproduced, nearly converged or not. alpha.6 held those frames but called them SCF failures; fixed on `orca-mdci-diagnosis` for alpha.7.
- [x] Fix 0.4: xTB and ORCA optimizations need the program's own convergence marker to count as done, and an ORCA optimization without a result geometry fails instead of falling back to the input geometry. Today xTB is judged only by exit status and `xtbopt.xyz`, and ORCA only by the absence of "ORCA finished by error". Release this as a 0.4 fix.
  - [x] Implemented on `fix-convergence-gate` for xTB, ORCA, and Gaussian, with collect and resume rechecks, xTB `retry --from-last-geometry`, docs, and draft notes `docs/releases/v0.4.0-alpha.6.md`.
  - [x] Verify every marker line against the real log excerpts, adjust, and add trimmed fixtures. Checked against xTB 6.7.1, ORCA 6.1.1, and Gaussian 16 A.03/B.01/C.01. Five assumptions were wrong and are fixed: xTB 6.7.1 writes no `xtblast.xyz`; xTB prints the cause of a fatal error inside a fenced block, not on the line before `abnormal termination`; ORCA 6.1.1 wraps its out-of-cycles message over two lines, so a one-line match missed it; `ExtOpt` is not an optimization keyword; Gaussian prints `Berny optimization.` in the Freq step too.
  - [x] Release packages for Linux x86_64 and arm64 (static), macOS (Apple silicon and Intel, one archive each), and Windows x86_64 and arm64, with `SHA256SUMS` checked by the installer, on `cross-platform-release`. All six were built and smoke-tested on real runners, the Intel Mac build under Rosetta.
  - [x] Merge into `release/0.4`, confirm on the target server, and release v0.4.0-alpha.6. The target server passed a copied 9-frame project with xTB and ORCA failures and `--resume`; a test server with Slurm ran CREST → Gaussian → ORCA → thermo through `submit` and `collect`. Released on 2026-12-06 from `main`. Two fixes came out of the release itself: `install-release.sh latest` now finds prereleases, so the one-line install works, and two loops were rewritten for the clippy in Rust 1.100, which CI runs.
- [x] Write the usability test protocol: `docs/usability-test.zh.md`.
- [x] Prepare the usability-test materials. T1, T2, and T5 are public molecules in `docs/usability/materials/`, preoptimized with GFN2-xTB. T3, a CREST rotamer ensemble, and the project snapshots for T1 (every step from creation to `final`), T4, and T6 hold real logs, so they stay on the test server with notes on which failures were induced. Snapshots use cheap levels: CREST GFN-FF, Gaussian HF/3-21G, ORCA HF-3c. Rehearsals on copies reached the end of T1, T4, and T6.
  - [x] Three 0.4 bugs found while preparing, fixed on `thermo-run-frame` and `crest-rotamer-energy` and merged into `dev`. `thermo` found each frame's log by `source_frame`, which numbers the CREST ensemble, so the standard route either stopped or gave conformers each other's free energies; it now reads `run_frame` and checks coordinates. `isostat` could not read `crest_rotamers.xyz`. After a partial `collect` and a `retry`, `status` and the menu called the stage done and moved on without the retried frames.
  - [x] Release v0.4.0-alpha.7 from `main`, which `release/0.4` fast-forwarded to. The baseline runs on it: alpha.6 would spoil T1 and T4. Released on 2026-12-06; the installer and the release smoke test pass on the test server. The first release run failed one doctor test on the arm64 runner, which ran a fake python it had just written and got "Text file busy"; a rerun passed, and the test now waits for the script to be runnable (`doctor-test-busy-script`, merged into `dev`, not yet in `release/0.4`).
  - Found while preparing, for M2–M4 rather than 0.4: the menu has no gas-phase solvent; its ORCA level is one method word and a basis, with nowhere for dispersion; its option numbers change with the project's state, so with a failed frame 2 is no longer Change settings; on desktop Linux `/usr/bin/orca` is the GNOME screen reader and only the Load ORCA line gets past it; the ORCA single-point stage reads every Gaussian structure rather than the deduplicated cluster, so duplicates, saddle points, and broken structures all cost ORCA time, and the only way to drop one is `[run] frames` in the stage TOML; a project made from a multi-structure file has no topology filter, so nothing reports a broken bond.
- [x] Run the usability baseline on 0.4. Decision D14 (2026-12-06, from a group discussion) moved the test to agents: a group member directs an agent that has the SayukiClus skill and approves its choices. Testing without an agent waits until after the 1.0 release. The protocol has the agent mode in section 2A, and the 1.0 gate was rewritten to match. The baseline is one agent run on alpha.7 through T1–T6 on a Slurm test server: all six done, no bad structure carried forward, one action without approval. Report: `docs/usability/baseline-0.4.zh.md`.
  - [x] Add the agent skill `skills/sayukiclus` with references for project routes and recovery, a design note `docs/agent-skill-plan.zh.md`, and a release step that packages `sayukiclus-skill.zip`. Tightened from the run: a proposal waits for approval, and "continue" after an interruption is not approval; no `collect` on an alpha.7 sample stage; per-stage site settings and backend environments; a one-frame test first; leaving frames out; finding a conformer's files by `source_frame` and `run_frame`.
  - [x] Fix the 0.4 problems the run found, on `alpha8-fixes` and merged into `dev`: `collect` on a sample stage reran CREST on the login node, which looked like a hang and replaced the job's ensemble, and now only reads the job's output back; a Gaussian template without its last blank line failed every frame, and rendered templates now end with one; `failed` and `log` now explain `mpirun: not found`, Open MPI's `MPI_Type_match_size`, a missing `GAUSS_SCRDIR`, and `End of file in ZSymb`.
  - For M2–M4: site settings are spread over every stage file and the template values rarely fit (M2 `site.toml`); a wrong Open MPI build passes a water test and fails on the real molecule (M3 `site init` should test with a real-sized job); there is no command to leave a structure out (M3 `drop`) or to export the lowest conformers' files (M4 `results/`).
  - [x] Replay round with three models, to tell CLI, skill, and model problems apart: Qwen 4 Max, DeepSeek Flash, and GLM 5.4 each ran T1–T6 on alpha.7 with the first skill, against a queue that only records submissions and snapshots of finished calculations. Qwen passed everything first time, DeepSeek needed a hint on T6, GLM on resources and T6; none carried a bad structure forward. Report: `docs/usability/replay-0.4.zh.md`.
  - [x] Fix what more than one model hit, on `alpha8-fixes` and merged into `dev`: `collect` now prints one `Frequencies:` line with each frame's imaginary count and lowest value, also when there is none, because two models counted Gaussian's `Low frequencies ---` line and dropped two good minima; the CREST templates now set `memory_per_job` and `walltime`, and `check` warns when a queued stage has no memory or time limit, because its job script silently had neither. The skill now says to count only from the frequency table, to check the job script against the approved resources before submitting, and to report the frame selection the preview shows.
  - For M3: `retry` has no preview, so all three models wrote retry inputs by hand when asked to prepare but not run.
- [x] Release v0.4.0-alpha.8 from `main`, which `release/0.4` fast-forwarded to, with `alpha8-fixes`: the fixes above, the doctor test fix, and the skill as `sayukiclus-skill.zip`, which the skill now targets. Released on 2026-12-06 without a target-server confirmation, by the maintainer's decision (2026-12-06): 0.4 gets no further usability round, and the next agent round is the 1.0 gate itself, on a real server so the site environment is tested again. Notes: `docs/releases/v0.4.0-alpha.8.md`.

### M1: Foundation

- [x] Split into a workspace: `sayuki-core`, `sayuki-engine`, `sayuki-cli`, `sayuki-web`. The root package is `sayuki-cli`, which builds `sayukiclus`, so `tests/`, `examples/`, and `scripts/` keep their paths.
- [x] Move xyz, coordinates, isostat, thermo, generate, and log parsing into core; core builds for native and `wasm32-unknown-unknown` in CI. Log parsing here is the Gaussian and ORCA frequency logs that thermo reads; the run backends, with their convergence markers and `diagnose` tables, stay in the engine until M2 rewrites them as the `Program` interface, as section 10.3 of the design says. Core takes text and returns results; the generators reach files only through a `GeneratorFiles` trait the engine implements. The engine keeps the readers and writers under the same module names, and the offline isostat page moved to `sayuki-web`. `clippy.toml` in core and web forbids file, process, environment, clock, and thread calls, and CI runs Clippy on the wasm build.
- [x] Adopt `serde` and `serde_json`: core's structure model (`Atom`, `Frame`, `EnergyUnit`, `EnergyKind`) derives `Serialize` and `Deserialize`. `toml` and `toml_edit` move to M2 with `job.toml` and `site.toml`, and `clap` to M4 with the new command set: replacing the 0.4 TOML subset parser and the hand-written command line now would change their error and help text, which M1 must not, and both are rewritten in those milestones anyway.
- [x] No user-visible change; every existing test passes. 638 tests pass. Every isostat output, generator run and failure, and thermo command was run on the old and new binaries and gave identical files and messages.

### M2: Job model and convergence gate

- [x] `job.toml` (schema 1) and `site.toml` with the user-level lookup order, `site import`, and `site export`, read through `serde` with `toml`, and edited with `toml_edit` so comments survive. Unknown keys are errors; `advance = "auto"` and `pilot` are refused until M3 implements them. `site export` writes templates inline so one file carries a group's methods.
- [x] Job state, stable structure IDs, and the four structure states: converged, unconverged, suspicious, failed. `input` names a single starting structure, `c001`... the CREST conformers or the frames of a multi-structure file, and an ID never changes between steps.
- [x] `Program` interface for CREST, xTB, Gaussian, and ORCA, each giving positive convergence evidence. The markers live in `sayuki_core::evidence`, checked against xTB 6.7.1, ORCA 6.1.1, Gaussian 16, and the CREST 3 source; an optimization without the program's converged line is unconverged even with a result file, and never passes its input geometry on.
- [x] Suspicious checks: topology against the input with metal-aware cutoffs and coordination changes, imaginary frequencies at minima, `<S²>` for open shells, stability results when the template asks for them. The thresholds sit in `[checks]` in `job.toml`.
- [x] Keep presets, declarative final energy, and a local executor. `wide`, `standard`, `final`, and `all` run through isostat in CREGEN mode; `[final] energy` adds terms such as `sp.E + dft.Gcorr` from the same structure's records, and a structure missing a term is reported, never given a partial sum. `go` runs one step and stops; an interrupted step reruns only the calculations that did not finish.
- [x] Exit: `quick` and `standard` run end to end locally with fake programs and real-log fixtures: `tests/cli_job.rs`, through the interim `sayukiclus job` and `site` commands, also covers custom xTB, ORCA, and Gaussian steps, a broken Pd–N bond, `<S²>` 0.9594, an imaginary frequency, an optimization out of cycles, and an interrupted step.
- For M3–M4, found while building M2: held structures can only be read, not retried or accepted, until M3's `retry`, `drop`, and `accept`; `results/` holds only `ensemble.xyz` until M4; a multi-structure file with the quick preset has no steps left once sampling is dropped, and `job new` should say so instead of `job check`; `from-input` drops the uploaded file's Link 0 lines, so its `%NProcShared` gives way to the site's cores, which `job check` should mention.

### M3: Step wrap-up and advance

- [x] Wrap-up job after each step through scheduler dependencies, with a fallback to the next `status`/`go` when dependencies are unavailable. A step runs as batches recorded in the state before anything starts; under Slurm or PBS a batch is an array job, whose task N runs the N-th calculation's `run.sh`, and a one-core wrap-up job with `afterany` that runs `job wrapup`. A batch has ended when every calculation wrote `exit_code` or its array job left the queue; a calculation without `exit_code` is never converged. Where the scheduler refuses the dependency, `status` or `go` wraps up.
- [x] Review mode by default; `retry`, `drop`, `accept`; pilot runs; opt-in automatic advance; scheduler mail. Only the latest step can change. Unconverged and failed structures can only be retried or dropped; `accept` needs a reason and undoes a `drop`. `advance = "auto"` retries unconverged structures once from their last geometry and goes on while at most `max_held` (0.1) of a step's structures are held; under a scheduler the wrap-up job submits the next step, and when it cannot, the next `go` does. `notify` puts scheduler mail on the wrap-up job, which renames itself with the step's summary through `scontrol update`. `retry --prepare` writes the inputs and stops, for the M0 note that models wrote retry inputs by hand.
- [x] `site init` probes programs, directory permissions, dependencies, mail, and compute-node submission. `--from job.sh` writes the job script's scheduler, resources, load lines, and mail address into `~/.sayukiclus/site.toml`, key by key into an existing file. The probe job runs Gaussian HF/3-21G, ORCA HF-3c, and xTB GFN2 single points on dopamine (22 atoms) or `--molecule`, with the site's cores and memory, which covers the M0 note that a wrong Open MPI build passed a water test; CREST only runs `--version`. A missing program is traced to the first directory the user cannot enter. `site probe` reads the findings, and `job check` warns when `advance = "auto"` and compute nodes cannot submit.
- [x] A fake Slurm test harness for queueing, arrays, dependencies, and job ends: `FakeSlurm` in `tests/cli_job.rs`, with refused dependencies, tasks that never start, `sbatch --test-only` refused inside a job, and `scontrol show config`.
- [x] Exit: dopamine and a 20-atom Cu(I) acetylide intermediate model completed the standard route in review mode on real Slurm. The metal model was constructed from hex-1-yne by replacing the terminal proton with an ammine-bound Cu(I) center, giving a neutral singlet.
  - Each stage stopped for review. The two-structure Gaussian pilot stopped before the remaining inputs. Cancellation, refusal to accept a failed calculation, preparation and submission of a retry, and an explicit drop were verified on real array tasks.
  - The metal run held six optimizations that exhausted their cycles and three structures with imaginary frequencies. One converged structure was dropped. For both jobs, every next-stage directory matched a kept ID, and no held or dropped ID appeared in a later stage or in the final XYZ. The final ensembles contained 16 dopamine structures and three Cu structures.
  - The site probe ran Gaussian, ORCA and xTB single points and identified CREST 3. ORCA completed under MPI in the requested task slots. Scheduler accounting confirmed that the dependent job started after the probe ended.
  - Compute-node test submission and automatic submission from a wrap-up job both worked. Nested arrays received the requested CPU and memory allocations. The running wrap-up job was renamed with the step summary.
  - The scheduler requested mail, but delivery failed at the configured mail program. The probe reports delivery as unconfirmed until the recipient verifies it.
  - A deliberately inaccessible user-owned directory reproduced the traversal failure. The probe named the first blocked directory and the suggested owner permission restored access. Cross-user directory access and real PBS remain untested.
- For M4, found while building M3: the job model shows a failed calculation's last log line, but the explanations of `mpirun: not found`, Open MPI's `MPI_Type_match_size`, and a missing `GAUSS_SCRDIR` live in the 0.4 `diagnose.rs`, which the job model must not use, so they should move into the job model with the `Program` adapters; `site init --from` reads job scripts through the 0.4 menu's parser, which should move under `site init`; status words and messages of `job` and `site` are not yet a stable interface.
- For M4, from the real Slurm run: a calculation the scheduler stops (time limit, `scancel`, node failure) is failed, not unconverged, so `advance = "auto"` never reruns it by itself; a person's cancel stays a cancel, and the same time limit would stop it again. `job.toml` has no way to pass a program option to one step: the 112-atom Cu intermediate needed CREST `-mquick` to finish within an hour, and the run reached it only through a separate site file, so steps need an options field for each program. A topology change found only because a distance crossed the cutoff by a few hundredths of an Å (Cu–C 2.80 to 2.67–2.70 Å) reads like a broken or new bond; the reason should say when both distances lie near the cutoff. Scheduler mail is sent by the scheduler's own user, so a mail program set up only for the login user fails there; `site probe` cannot see this, and the docs should say so. The exit ran on a 20-atom model; the 1.0 gate in section 13 still asks for a real catalytic intermediate through the whole route.

### M4: Entry points and results

- [x] New command set on `clap`: `new`, `go`, `status`, `results`, `retry`, `accept`, `drop`, `stop`, `check`, and `site`, with `isostat`, `gen`, and `thermo` as tools on their 0.4 parsers and the 0.4 single-task commands under the hidden `dev`. The 0.4 project, stage, recipe, init, script, menu, clean, and archive code is gone; a 0.4 command name is answered with its 1.0 replacement and exits 1, and a directory with `sayuki.project.toml` is named a 0.4 project. `new` takes several files, and `go` and `status` with no argument take every job below this directory. `stop` cancels a submitted step, wrap-up job first. The hidden `job wrapup` keeps wrap-up jobs submitted by an M3 binary working.
- [x] Menu over `job.toml` and one-screen status for many jobs. Bare `sayukiclus` at a terminal opens the menu: it sets the site up on first use, makes one job or a batch, suggests a pilot of 3 for a transition metal and offers automatic advance (default no) only to closed-shell main-group jobs, runs `go`, handles held structures, and changes solvent, charge and multiplicity, advance, pilot, and method in structured fields of `job.toml` (`job::edit`, comments kept, molecule fixed once a step has run). `status` of several jobs is one table with held structures counted by the check that held them.
- [x] `results/`: GaussView single files, `ensemble.xyz` with `vmd_frame` in `summary.csv`, per-step ensembles, `held/` with optimization trajectories, logs, and `methods.txt`. It is rebuilt from the state after every wrap-up, `retry`, `accept`, and `drop`, built beside the old folder and swapped in whole, and `results` rebuilds it by hand. The formats of `structures/` are chosen with `[results] structures` in `job.toml`; the design's site-wide choice waits for a need.
- [x] Migration: `sayukiclus dev migrate` writes a `job.toml` for a lab-gaussian-orca or lab-quick project made by `new` or the 0.4 menu, one or a folder of them. It keeps the molecule, charge and multiplicity, one solvent for every program, the Gaussian and ORCA template methods as keywords, and the numbers a person changed from the template; the template's own numbers give way to the 1.0 presets and the site. A project anything else made, or whose files disagree or hold what keywords cannot (another program, input after the Gaussian coordinates, an ORCA block other than the solvent), gets a report and a proposed `job.toml`, and nothing is written. The 0.4 menu's `defaults.toml` becomes `site.toml` the first time a 1.0 command reads the site, and a 1.0 command in a 0.4 project, or a folder of them, names the way over. `examples/lab-production` and `examples/lab-quick` stay as the record of the two templates.
- [x] Static report v2: `results/report.html`, rebuilt with the rest of `results/`. One offline file under the isostat report's rules (Rust arranges, the page draws, `textContent` only, a policy that blocks every connection): the molecule and route, each step's method, selection, and outcome, the ranked ensemble with ΔE/ΔG and population charts, a 3D view, the held structures with their reasons and the bonds they formed or broke drawn on the structure, decisions made by hand, `methods.txt`, and links to every other file. Re-clustering and comparison stay in M5.
- [x] Exit: 1.0.0-beta.1 to group members. The version is bumped; `docs/quickstart.*.md` and `docs/job-reference.*.md` are the 1.0 user docs, the 0.4 pages carry a banner, the skill is rewritten for jobs, and `docs/releases/v1.0.0-beta.1.md` holds the notes. By the maintainer's decision it ran on no real server: M3's real Slurm exit covers the executor, and M4 is tested with fake programs and a fake Slurm. `check` now warns when a template's solvent differs from the job's, found while writing the quick start.
- Fixed before the beta.1 tag, from the gaps found while closing M4: a failed calculation now quotes its cause and what to change, from `core/diagnose.rs` with the 0.4 tables' markers and 1.0 advice, and a program killed with status 137 is failed with a memory hint; steps take `options` for CREST and xTB (`-mquick`), refusing what the job sets; a bond change near the cutoff says so; the tools and `dev` exit 2 on a wrong option; PBS runs end to end against a fake PBS Pro. Left for M6: PBS on a real cluster, and mail that the scheduler's user cannot send, which only the user's inbox shows.

### M5: Browser side

- [x] Re-clustering and held-structure comparison inside `report.html` through core compiled to wasm. Selection moved into core (`KeepTable`, `select`), and a structure left out says why in the rule's numbers. The page's "Try another selection" sends the typed numbers to the embedded module, which selects the final ensemble, or before that the latest complete step, from the same candidates `go` would, and gives the `keep =` line; `go` selects again where `job.toml`'s rule differs from the one the state recorded. A held structure is drawn over the geometry the gate compared it with, fitted onto it.
- [x] `workbench.html`: viewing, torsion seeds by clicking bonds, cluster assembly. It opens XYZ, `.gjf`, `.inp`, and Gaussian and ORCA logs (an optimization plays with its energies), turns clicked bonds into `gen torsion` seeds (chemical mode's bonds are suggested, less those with only hydrogens beyond one end), assembles `gen assemble` clusters from fragments with copies, fixed fragments, and a box or shell, and removes duplicates with `isostat` (T3). `dev workbench` writes it, and the release publishes it with `SHA256SUMS`. The wasm crate builds two modules: `report.html` carries a 0.3 MB one that only selects, and the workbench the 1.5 MB one with the file readers, most of it the regular expressions of XYZ comments.
- [x] Exit: 1.0.0-beta.2, released on 2026-12-08 with the fixes for issues 3 to 16. The version is bumped; the quick start, job reference, index, packaging notes, and skill describe both pages, and `docs/releases/v1.0.0-beta.2.md` holds the notes.
- Found while building M5, for M6: `keep = "all"` gave Boltzmann populations without the mirror degeneracy the deduplicating presets count through isostat, so the same structures showed different populations under `all` and under `final`. Fixed in M6: `all` selects through isostat's `weigh_frames`, every frame its own cluster, so the two agree. The workbench sends a file's whole text with every call, so a long Gaussian log is read again for each click; fine for optimizations of ordinary size, worth caching if a user meets it. Removing duplicates needs an energy in every frame, as `isostat` does, so freshly generated seeds cannot be deduplicated there; `gen`'s own `--dedup-thresh` covers them.

### M6: Validation and documentation

- [x] Every release gate in section 13 of the design. Gates 1–4 ran on the rc.1 candidate on a Slurm test server (2026-12-09); the maintainer accepted the round for 1.0.0.
  - [x] 1, usability, accepted by the maintainer with its limits stated: agents alone ran T1–T6, six models through one relay, with no group member directing them and no questionnaire, so the original bar of members finishing on their own was not tested and waits until after 1.0. The agents needed help in three places: four of the six wrote methods in paper notation (`def2-SVP`, `D3(BJ)`), which real Gaussian stops on with QPErr and ORCA refuses, and the host corrected the keywords; T6's input already had a broken Pd–N bond, which the gate cannot see because it compares with the step's start, and the host dropped it; and one model offered retry options that do not exist and reported a step's G as the final G. Fixed for 1.0.0: `check` refuses paper notation with the program's own name for it, and the skill names retry's real options, the final G's columns, settling held structures before the next step, and pair cutoffs for agostic contacts.
  - [x] 2, convergence gate: the standard route on a 112-atom Cu(I) intermediate (charge +1, singlet) stopped where the gate says it should. CREST GFN-FF `-mquick` gave 26 conformers, the coordination check held 8, and 6 went into Gaussian; all six optimized and gave 330 real frequencies, and all six were held because a Cu–H contact crossed the bond cutoff (2.29–2.44 Å before, 2.06–2.10 Å after, Cu from three-coordinate to four). None reached ORCA. Whether an agostic Cu–H belongs to the intermediate is a chemist's call: accept the structures or give the pair a cutoff under `[checks] bonds`.
  - [x] 3, reliability: on real Slurm, the standard route at the cheap level (CREST GFN-FF, Gaussian HF/3-21G, ORCA HF-3c) on dopamine, phenol, and 4-fluorophenethylamine, step by step; on dopamine two conformers were made to fail (optimization cycles, SCF cycles), and neither reached ORCA or the final ensemble; a retry from the last geometry converged and a drop held. Phenol with `advance = "auto"` went from one `go` through all three steps, each submitted by the wrap-up job before it.
  - [x] 4, correctness: `tests/rc1_reference.rs` pins CREST 3.0.2 ensembles of dopamine, 4-fluorophenethylamine, and phenol with CREGEN's counts (40, 8, 1; `isostat --mode cregen` gives 50, 8, 1 with the same lowest energies, because CREGEN groups rotamers in a pass of its own, a candidate for 1.1) and five Gaussian HF/3-21G frequency excerpts against Shermo 2.6 under Grimme's qRRHO at 298.15 K and 1 atm (largest difference 0.000335 kcal/mol, in G; the test allows 0.01).
  - [x] 5, stability: `tests/contract.rs` pins the command set and exit codes, every `job.toml` and `site.toml` field and the words it takes (read back from serde's refusal of an unknown field), the four states, the energy keys XYZ readers recognize, and `results/`'s layout, columns, and comment keys after the standard route; each list is checked against "The 1.x contract", a new section of both job references.
  - [x] 6, docs: the quick start is about 760 words in English and fits two pages in each language; the manual has one section per task, T1–T6, with the menu, the agent, and the workbench in its introduction and T2; the maintainer guide covers installing without root for a person or a group, load lines, `site init` and the probe, sharing `site.toml`, `[methods]`, `dev bundle`, and `dev migrate`; `docs/tools.*` carries the 0.4 manual's `gen`, `isostat`, and `thermo` chapters. The command reference is generated by `sayukiclus dev reference` and `tests/cli_help.rs` fails when it is stale; the job reference stays hand-written, and `tests/contract.rs` checks its field lists against serde. The 0.4 pages are in `docs/archive/0.4/`, the development records and validation logs in `docs/archive/`, and release archives leave the archive out. The wiki mirrors the six user pages with their links rewritten.
  - [x] 7, release: the beta.2 assets cover the platforms and `workbench.html`, and the quick start opens with the one-line install into the user's directory. The release workflow checks the same for rc.1 and 1.0.
  - [x] 8, fuzzing: `tests/fuzz_parsers.rs` mutates synthetic files of every kind SayukiClus reads and sends each to every reader and to the pages' calls; CI runs 300 cases a file on the release build with a new seed each run. It found a frame number that overflowed in the workbench; `copies` without a ceiling, which ran `gen assemble` and the workbench out of memory (an assembly is now refused past one XYZ frame's million atoms, and the page refuses work it could not draw before starting it); and xTB and CREST comments that compiled their regular expressions on every frame, which made isostat on ten thousand such frames take 5 s instead of 0.06 s.
  - [x] 9, performance: `tests/isostat_scale.rs` bounds ten thousand 98-atom conformers and clusters of 33 identical waters, and the permutation search stops at a work limit.
- [x] Rewrite the docs around the six tasks; move development records and validation logs to `docs/archive/` (gate 6 above).
- [x] `sayukiclus dev bundle`, the troubleshooting zip of section 12: `status` and `check` as they stand, the job's files and state, the held structures' work directories, the scheduler output, the site settings, and the last probe, for the group's maintainer. It changes nothing, survives a broken `job.toml` or state, follows no link, skips binaries, cuts large logs to head and tail, and caps its size. The manual, the maintainer guide, and the skill name it.
- [x] Validate PBS, or mark it experimental: marked experimental for 1.0. `check` says so on its scheduler line, and the job reference, maintainer guide, and skill say to pilot and look over the first step's scripts. The scripts run against the simulated PBS Pro of `tests/cli_job.rs`; validating on a real PBS cluster waits for a group that has one.
- [x] Exit: 1.0.0-rc.1, then 1.0.0. rc.1 was released on 2026-12-08 and validated on 2026-12-09 (gates 1–4 above); 1.0.0 was released on 2026-12-09, with its notes in `docs/releases/v1.0.0.md` and the same nine assets as rc.1, each checked against `SHA256SUMS`. Between rc.1 and 1.0.0: calculation conditions kept across reviews, pilots, and new temperatures (charge and multiplicity in isostat's provenance, the ORCA basis block in a calculation's details, a final population at the job's current temperature, the standard state beside free energies in `results/`), the paper-notation check, and the reference tests. For rc.1: the version is bumped, the README, job references, packaging notes, installer help, and skill name it, and `docs/releases/v1.0.0-rc.1.md` holds the notes; the tag is the maintainer's. Before the tag, a review of beta.2 filed issues 17 to 46; 27 are fixed on `dev` and listed in the rc.1 notes, each in its own commit: final energies and thermochemistry that follow changed settings, a pilot never ranked across methods, charge and multiplicity carried through files, ORCA's stability verdict, frequency tables that are short or several, spin entropy and stated isotope masses in RRHO, labelled units and temperatures in `thermo`, provenance and refusals of mixed molecules or standard states in `isostat`, bohr inputs, freeze codes, extended XYZ columns, uniform rotations in `gen assemble`, and the workbench's energy unit and MP2 paths. ORCA's stability wording waits for a real log to confirm it. Three requests wait for 1.1: keeping a step's conformers by G (#36), mirror degeneracies in `thermo ensemble` (#43), and sampling that keeps given stereocenters (#32). Found in the validation, for 1.1: the installer's "latest" counts prereleases, so once a 1.1 prerelease exists the quick start's one line installs it; the gate cannot see a bond already broken in a step's input, which a check of the seed against the majority topology or the expected coordination would catch; and CREGEN's rotamer pass (40 against 50 on dopamine).

## Completed Phase R1: Alpha5 Release

Goal: publish `v0.4.0-alpha.5` from `main`.

- [x] Fix `scripts/smoke-release.sh`, which still called the removed `menu --lang` and would have failed the release workflow and the installer.
- [x] Run the release smoke test in CI, so a stale script fails on push rather than on the tag.
- [x] Bump package and version references, and add `docs/releases/v0.4.0-alpha.5.md`.
- [x] Target-server confirmation skipped: the target server is down, and the user chose to release without it. The release notes say so.
- [x] Merge `dev` into `main` and tag `v0.4.0-alpha.5`; the prerelease was published on 2026-10-31.
- [x] Check the published archive with the installer. Not done for alpha.5; done for alpha.6, through both `gh` and plain curl, with the checksum verified.

Going public is separate work: some docs still describe a private repository. Decision D8 schedules it for the 1.0 betas.

## Completed Phase U10: Guided Menu

Goal: let a user who knows only `cd`, `sbatch`, and Xftp run a project without learning the commands or the task files.

Done:

- `sayukiclus` at a terminal opens a numbered menu that creates a project from a molecule file and then takes the next step. It is a front end over the production commands and the task files.
- Cluster settings come from a user's own `#SBATCH`/`#PBS` script and are remembered per user.
- `submit` works for sampling stages through a stage job, so CREST no longer has to run on a login node. It used to ignore the request and run in the foreground.
- `collect --allow-failed` lets one failed conformer stop holding back a project.
- Files saved by Notepad are read: BOM, UTF-16, and GBK. A coordinate file that cannot be read is named instead of skipped silently.
- Both project templates write `outputs/report.html` at the end.

Added since: changing the method, basis set, and sampling temperature and length from the menu, starting from a multi-structure ensemble, and generating structures through `gentor` and `genmer`.

Not done, in rough order: a project-level report and submitting a whole route at once. Post-processing modes stay out of the menu for now and may become separate tools. A desktop client stays deferred until real users show that the terminal itself is what stops them.

Unverified: the menu has run on one real Slurm server with small molecules, but not with real users.

## Completed Phase U9: First-Run Fixes

Goal: make the documented first run work as written, and stop isostat from
silently misreading energies from other programs.

- [x] Let `topology_reference` read `.gjf` and `.inp`, point the production
  template at the XYZ copy the crest stage writes, and reject bad references in
  `check` and before a workflow starts its frame jobs.
- [x] Make project `check` look up stage programs and `sbatch`/`qsub`. A missing
  program fails unless `setup` or `[scheduler].prelude` may provide it at run time,
  where it warns, because `module load` cannot be verified from a login shell.
- [x] Compare `.gjf`/`.inp` charge and spin with the stage settings in `check`.
- [x] Print the full stage order from `new`, and name the stage to run when
  `go`, `submit`, `collect`, or `final` find an input from a skipped stage.
- [x] Honor units written in XYZ comments, add `--energy-unit` and
  `[isostat].energy_unit`, refuse extended XYZ with no unit, and read ORCA comments.
- [x] Move `isostat` into the production command group and fix the install steps
  and generated project READMEs.

## Completed Phase B1: Preliminary Gas-Phase g-xTB Refinement

Goal: add the new g-xTB method without pretending its preliminary solvation or
upstream parameterization is already a drop-in replacement for established
GFN2/ALPB production workflows.

- [x] Model g-xTB as `[xtb].method = "gxtb"` inside the existing xTB adapter,
  reusing `xtbopt.xyz`, `TOTAL ENERGY`, scheduler resources, and xcontrol.
- [x] Keep the supported path gas-phase only and reject simultaneous GFN or
  structured xTB solvent settings.
- [x] Omit implicit `--uhf 0` for ordinary g-xTB closed shells while preserving
  explicit force-unrestricted and multiplicity-derived open-shell behavior.
- [x] Probe `--gxtb` support separately in doctor, record `method=gxtb` in XYZ
  comments, and require exact command matches before resume reuse.
- [x] Add a `gxtb-refine` recipe, focused tests, bilingual docs, and a real
  server-validation checklist.
- [x] Install official g-xTB v2.0.1 as `gxtb/2.0.1` on `sayuki`, then pass
  strict doctor, closed-shell water, triplet O2, config-first recipe, exact
  resume, gas-phase guard, a module-loaded Slurm array submit/collect, and the
  full 354-test Rust suite with the current dev source under `~/Work`.

## Completed Phase D1: Documentation/Wiki Consolidation And Alpha4 Prep

Goal: make the user docs and GitHub Wiki one maintainable documentation system
before preparing the next prerelease.

- [x] Clean obsolete server-side local SayukiClus installs and old build
  directories from the `sayuki` account, keeping current validation artifacts
  under `~/Work` rather than cluttering the home directory.
- [x] Add a Wiki sync script so `docs/wiki/` is generated from the canonical
  manual, backend guide, and troubleshooting guide.
- [x] Regenerate English-first and Chinese Wiki pages from canonical docs.
- [x] Update AGENTS, documentation index, documentation-redesign notes,
  packaging notes, and server-validation notes so contributors know the Wiki
  is generated and release validation starts from an explicit install.
- [x] Add `v0.4.0-alpha.4` release notes and bump package/version references.
- [x] Run release-prep validation, publish `v0.4.0-alpha.4`, and smoke the
  Linux release binary on `sayuki` under `~/Work`.

## Completed Phase U8: Production Command Polish

Goal: reduce the amount of lower-level `stage ...` knowledge users need during
normal project recovery, while keeping scheduler polling/stalled-frame
detection out of this pass.

- [x] Add a top-level `failed <stage>` production alias for `stage failed`.
- [x] Add a top-level and stage-level `log <stage> <frame>` reader that prints
  the selected frame log path and a bounded tail of `run.log`.
- [x] Keep `log` offline: it must read project config and frame files only,
  without querying Slurm/PBS or inferring stalled jobs.
- [x] Update help, CLI reference, manual, troubleshooting, and Wiki sync output
  for the new production command surface.

## Completed Phase G3: Lightweight Generator Ergonomics

Goal: make generated seed ensembles easier to audit without changing the
accepted/rejected chemistry rules from alpha4.

- [x] Add an optional gentor angle-table output so users can inspect or reuse
  the torsion angles selected for each generated frame.
- [x] Keep the angle table deterministic and keyed by one-based torsion labels
  and frame indices.
- [x] Document the feature as an audit/export helper, not as a new rotor
  perception mode.

## Completed Phase G8: Gentor Auto-Rotor Audit Export

Goal: let users inspect automatic rotor perception outside the prose report, especially when comparing native `simple`, `rdkit-like`, `rdkit-strict`, and `chemical` modes on larger molecules.

- [x] Add `--rotor-audit <PATH>` and `[gentor].rotor_audit = "path.tsv"`.
- [x] Write every automatic rotor decision as TSV with central bond, accepted flag, reason label, and chosen torsion when available.
- [x] Keep this as an audit/export surface that does not affect explicit torsion files or candidate acceptance rules.
- [x] Update tests, manual, CLI/config reference notes, Wiki sources, and AGENTS.

## Completed Phase G9: Gentor Auto-Rotor Summary

Goal: make `gentor` reports readable at a glance when automatic rotor perception considers many central bonds.

- [x] Add a compact `auto_rotor_summary` report section with accepted/rejected totals and reason counts.
- [x] Keep the existing per-bond `auto_rotor_decisions` detail and optional `rotor_audit` TSV unchanged.
- [x] Include the same summary in zero-frame diagnostic reports when every automatic candidate is rejected.
- [x] Update tests, manual, CLI/config reference notes, Wiki sources, and AGENTS.

## Completed Phase G10: Genmer Rejection Summary

Goal: make strict `genmer` reports readable at a glance by summarizing accepted frames, total rejected attempts, and dominant rejection categories before the detailed diagnostics.

- [x] Add a compact `generation_summary` report section with requested frames, accepted frames, attempts, total rejections, acceptance rate, and dominant rejection categories.
- [x] Keep existing detailed region, pair, quota, collision, duplicate, and duplicate-match diagnostics unchanged.
- [x] Include the same summary in failure and partial-output diagnostic reports.
- [x] Update tests, manual, CLI/config reference notes, Wiki sources, and AGENTS.

## Completed Phase G11: Genmer Accepted Assembly Table

Goal: export the accepted `genmer` frame ledger as a compact TSV so users and scripts can audit which attempts became frames without scanning the prose report.

- [x] Add `--assembly-table <PATH>` and `[genmer].assembly_table = "path.tsv"` aliases for accepted-frame table output.
- [x] Write a deterministic TSV with accepted frame index, source attempt, and atom count on success, partial-output paths, and diagnostic failures.
- [x] Keep this table as an audit/export surface only; it must not affect placement, rejection, deduplication, or output ordering.
- [x] Update tests, manual, CLI/config reference notes, Wiki sources, and AGENTS.

## Completed Phase G12: Genmer Rejection Audit Table

Goal: export a deterministic TSV row for every rejected `genmer` placement attempt, with a compact category, reason, and optional detail field that complements the bounded human report.

- [x] Add `--rejection-audit <PATH>` and `[genmer].rejection_audit = "path.tsv"` aliases.
- [x] Record collision, host/guest distance, host/guest centroid, explicit region, pair distance, pair centroid, quota, and duplicate rejections without changing the existing filter order.
- [x] Write the TSV on success, partial-output paths, and diagnostic failures; dry runs only report where the file would be written.
- [x] Keep duplicate-specific details compatible with the existing duplicate audit rather than replacing it.
- [x] Update tests, manual, CLI/config reference notes, Wiki sources, and AGENTS.

## Completed Phase G13: Genmer Dedup Fingerprint Quantization

Goal: add a controlled native way to make `genmer` duplicate filtering tolerate tiny floating-point and placement-noise differences while preserving the existing default behavior.

- [x] Add an optional `--dedup-quantize <A>` CLI control and `[genmer].dedup_quantize = A` config key.
- [x] Keep the default as exact existing fingerprints; only quantize distances when the user explicitly sets a positive finite step size.
- [x] Apply quantization after mode-specific fingerprint construction so `distance`, `fragment`, `centroid`, `symmetry`, and `shape` keep their current grouping semantics.
- [x] Write the selected quantization step into reports and generated XYZ comments for provenance.
- [x] Add focused tests for CLI/config parsing, report/comment provenance, invalid values, and the helper that rounds fingerprint distances.
- [x] Update manual, CLI/config reference notes, Wiki sources, and AGENTS.

## Completed Phase G14: Genmer Accepted Attempt Provenance

Goal: make each accepted `genmer` frame self-describing by recording the random attempt that produced it in the generated XYZ comment.

- [x] Add `genmer_attempt=<N>` to every accepted `genmer` frame comment.
- [x] Reuse the existing accepted-frame attempt counter from the assembly table; do not create a new user-facing option or change candidate filtering.
- [x] Keep the comment value 1-based and aligned with the `attempt` column in `--assembly-table` TSV output.
- [x] Add tests that compare `traj.xyz` comments against the assembly table provenance.
- [x] Update manual, CLI/config reference notes, Wiki sources, and AGENTS.

## Completed Phase G7: Genmer Duplicate Summary Readability

Goal: make strict `genmer` reports useful at a glance by showing which accepted seed absorbs duplicate attempts before users inspect full TSV audit rows.

- [x] Add a `duplicate_match_summary` report section grouped by matched accepted frame.
- [x] Include count, first/last rejected attempt, min/mean/max RMS delta, threshold, mode, and fingerprint length in each summary row.
- [x] Keep the existing bounded `duplicate_matches` examples and optional full TSV unchanged.
- [x] Update tests, manual, CLI/config reference notes, Wiki sources, and AGENTS.

## Completed Phase G6: Genmer Duplicate Audit Export

Goal: let users keep the normal `genmer` report readable while still exporting every duplicate rejection for large strict assembly jobs.

- [x] Add `--dedup-audit <PATH>` and `[genmer].dedup_audit = "path.tsv"`.
- [x] Write a full TSV duplicate-match audit with rejected attempt, matched accepted frame, RMS delta, threshold, dedup mode, and fingerprint length.
- [x] Keep the human report bounded to early duplicate examples so routine reports do not explode in size.
- [x] Write the audit on partial/failure paths when duplicate diagnostics exist and the run is not a dry run.
- [x] Update manual, CLI/config reference, Wiki sources, and AGENTS to explain when to use the TSV audit instead of only reading the bounded report.

## Completed Phase G5: Genmer Dedup Diagnostics

Goal: make `genmer` duplicate rejection auditable enough that users can tell
which accepted seed a rejected candidate matched, how close the fingerprint was,
and whether the dedup threshold or mode is the control they should adjust.

- [x] Add a bounded duplicate-match audit to `genmer` reports.
  - [x] Record rejected attempt number, nearest accepted frame, RMS fingerprint
    delta, threshold, mode, and fingerprint length for geometry duplicate
    rejections.
  - [x] Keep the audit bounded so strict jobs with many duplicate attempts do
    not create enormous reports.
  - [x] Include the same diagnostics in failure reports when duplicate
    rejection contributes to a no-output or partial-output failure.
- [x] Update manual, CLI/config reference, Wiki sources, and AGENTS to explain
  how to read duplicate diagnostics and when to loosen `dedup_thresh` or change
  `dedup_mode`.

## Completed Phase G4: SMARTS/RDKit Bridge And Stronger Genmer Dedup

Goal: improve generator seed quality and auditability while keeping SayukiClus
portable. RDKit/SMARTS support remains an optional preparation bridge; the Rust
binary stays dependency-free and does not embed RDKit.

- [x] Improve `examples/rdkit_gentor_torsions.py`.
  - [x] Add named SMARTS presets for common RDKit rotatable-bond selection
    modes so users do not have to copy long SMARTS strings.
  - [x] Add a rejected-bond audit output that records matched central bonds
    skipped because terminal atoms could not be chosen.
  - [x] Preserve one-based torsion labels and atom-order checking against
    SayukiClus `.xyz` / `.gjf` / inline `.inp` coordinate inputs.
- [x] Add a stronger native `genmer` dedup mode.
  - [x] Keep the existing `distance`, `fragment`, `centroid`, and `symmetry`
    modes stable.
  - [x] Add `shape`, an element-aware grouped-distance mode that is less
    sensitive to copy order and simple per-fragment atom ordering than
    `symmetry`, but still separates heteroatom placement better than
    centroid-only dedup.
  - [x] Document approximation limits clearly: this is still not full chemical
    graph isomorphism or SMARTS-level symmetry perception.
- [x] Update README, manual, CLI/config reference, generator design notes, Wiki
  sources, and AGENTS after the behavior lands.

## Completed Phase U6: Project Status And Scheduler Job Visibility

Goal: connect scheduler submissions, frame status, and project stages into a
single user-facing status view.

- [x] Add a scheduler submission state file under each run work root.
  - [x] Write prepare metadata: scheduler, scheduler mode, submit script,
    submit command, frame count, and created timestamp.
  - [x] After submit, record raw scheduler output, submitted timestamp, and
    parsed job id.
  - [x] Parse Slurm job ids from `Submitted batch job <ID>`.
  - [x] Parse PBS job ids from the first non-empty qsub output token.
  - [x] After collect, record last collect timestamp and a compact frame result
    summary without changing `manifest.json` or `status.json` semantics.
- [x] Add best-effort scheduler queue queries for status commands.
  - [x] Slurm: query `squeue -h -j <JOBID> -o %T`.
  - [x] PBS: prefer `qstat -f <JOBID>` and parse `job_state = X`; fall back to
    plain `qstat <JOBID>`.
  - [x] Normalize queue states to lower-case user labels such as `running`,
    `pending`, `completed`, `not-in-queue`, `query-unavailable`, and `unknown`.
  - [x] Add `--no-query` to `sayukiclus status`, `sayukiclus status <stage>`,
    and `sayukiclus stage status <stage>`.
- [x] Add a project-level status overview.
  - [x] `sayukiclus status` in a project directory prints:
    `STAGE COMMAND SCHED JOB QUEUE FRAMES OUTPUT NEXT`.
  - [x] Workflow run stages summarize ok, failed, running, pending, cancelled,
    lost, and missing-result frames from `[run].work_dir` / `[run].workdir`.
  - [x] Non-run stages check the main configured output where available and use
    `unknown` when no reliable state can be inferred.
  - [x] `NEXT` suggests one of `plan`, `submit`, `collect`, `retry`, `inspect`,
    or `done`.
  - [x] `sayukiclus stage list` keeps the existing simple stage list.
- [x] Enhance single-stage status.
  - [x] `status <stage>` and `stage status <stage>` print scheduler/job summary
    before the existing frame table.
  - [x] `stage failed <stage>` keeps the failed-frame table but includes the
    scheduler/job summary.
  - [x] `inspect` remains offline and does not read or query scheduler state.

## Completed Phase U7: Work Directory Cleanup And Archiving

Goal: let users manage failed/cancelled/lost frame sandboxes after status,
stop, retry, and collect reveal what happened.

- [x] Add safe cleanup primitives in the run layer.
  - [x] Default selection is failed, cancelled, and lost frame directories.
  - [x] Protect pending/running frames unless `--include-active` is explicit.
  - [x] Validate that selected paths are generated `frame_XXXXXX` directories
    under the run root before removing or moving anything.
  - [x] Keep cleanup/archiving from rewriting `manifest.json` or `status.json`;
    these files remain provenance records, not cleanup state.
- [x] Add user-facing commands.
  - [x] `sayukiclus clean <stage>` and `sayukiclus stage clean <stage>`.
  - [x] `sayukiclus archive <stage>` and `sayukiclus stage archive <stage>`.
  - [x] Dry-run by default; require `--force` to modify the filesystem.
  - [x] Support status selectors such as `--failed`, `--cancelled`, `--lost`,
    `--missing-result`, `--ok`, `--status`, `--all`, and `--bad`.
  - [x] Support `--older-than <DAYS>` and `--archive-dir <DIR>`.
- [x] Add tests.
  - [x] `clean` previews before deleting and only removes after `--force`.
  - [x] `archive` moves cancelled/lost frame directories and leaves pending
    frames untouched by default.

## Completed Phase G1: Generator Usability And Chemistry Enhancements

Goal: make `gentor` and `genmer` easier to trust for real seed generation
without turning SayukiClus into a full cheminformatics toolkit.

- [x] Improve generator command UX.
  - [x] Add short production aliases or clearer subcommands if user testing
    shows `generate gentor` / `generate genmer` remains too awkward.
  - [x] Make `seed torsion` / `seed assemble` work as project stage commands,
    including stage dispatch, project doctor, status output, and config-first
    input resolution.
  - [x] Align README, Manual, CLI reference, and Wiki wording around
    `seed torsion` / `seed assemble` as the recommended production spellings.
  - [x] Add config-first examples for common torsion scan and host/guest
    assembly tasks.
  - [x] Keep long expert flags available, but group them in docs by intent:
    input, selection, placement, rejection, deduplication, and reporting.
- [x] Strengthen `gentor` rotor perception within the Rust core.
  - [x] Add a clearer rotor report that explains why each candidate central
    bond was accepted or rejected.
  - [x] Emit no-torsion diagnostic errors and zero-frame reports when auto
    rotor rules reject every candidate.
  - [x] Add native `rdkit-like` rotor mode as a coordinate-graph approximation
    of common RDKit rotatable-bond selection, without importing RDKit or
    requiring Python for normal seed generation.
  - [x] Add native `rdkit-strict` rotor mode that approximates the RDKit strict
    amide-like, trihalomethyl, and tert-butyl exclusions in Rust while keeping
    full SMARTS matching as an optional external preparation path.
  - [x] Improve aromatic-boundary, amide-like, conjugated-bridge, and
    metal-donor exclusions with explicit tests and comments.
  - [x] Keep current deterministic RNG and 1-based user labels stable.
- [x] Strengthen `genmer` assembly controls.
  - [x] Add named placement presets for common host/guest, cluster, and
    surface-like starts.
  - [x] Improve rejection diagnostics so reports explain whether failures are
    dominated by collision, pair windows, region occupancy, quota, or dedup.
  - [x] Add more examples for fixed hosts, multi-region pockets, and fragment
    equivalence labels.

## Completed Phase G2: Optional RDKit Torsion Bridge

Goal: let users use RDKit/SMARTS rotor perception without making RDKit a
SayukiClus runtime dependency or changing the built-in auto-rotor heuristic.

- [x] Add `--torsion-file` / `[gentor].torsion_files` so external tools can
  provide explicit one-based `A-B-C-D` torsions.
- [x] Add `examples/rdkit_gentor_torsions.py` as an optional RDKit helper that
  writes SayukiClus-compatible torsion files.
- [x] Add optional atom-order checking to the RDKit helper so users can compare
  the RDKit molecule against the SayukiClus `.xyz` / `.gjf` / inline `.inp`
  coordinate input before writing torsion labels.
- [x] Preserve release portability: the Rust binary does not import RDKit,
  download models, or depend on Python for normal operation.
- [x] Add `doctor --rdkit` / `--rdkit-python` so users can preflight the
  optional RDKit helper environment before generating torsion files.
- [x] Document atom-order requirements and the external-bridge boundary in the
  README, Manual, CLI reference, config docs, and Wiki.

## Test Plan

- Unit tests:
  - [x] Slurm and PBS job id parsing.
  - [x] `scheduler.json` read/write and missing-field compatibility.
  - [x] Slurm/PBS queue output normalization.
  - [x] Missing or failing queue commands degrade without hard failure.
- Integration tests:
  - [x] Fake `sbatch` writes `scheduler.json` with job id `4242`.
  - [x] Fake `squeue` makes project `status` show queue `running`.
  - [x] `status --no-query` does not invoke fake `squeue`/`qstat`.
  - [x] Mixed pending/running/cancelled/lost/failed/ok frame states summarize
    correctly in project and single-stage status.
  - [x] `inspect` still passes with a failing fake scheduler command in `PATH`.
- Validation commands:
  - [x] `cargo fmt -- --check`
  - [x] `cargo clippy --all-targets -- -D warnings`
  - [x] `cargo test`
  - [x] `cargo test --test cli_stage --test cli_production --test cli_run`
- Cleanup validation:
  - [x] `cargo fmt -- --check`
  - [x] `cargo test --test cli_stage`
- Next generator validation:
  - [x] `cargo test --test cli_generate_gentor --test cli_generate_genmer`
  - [x] Add focused unit tests before changing rotor or assembly acceptance
    behavior.
- RDKit bridge validation:
  - [x] `seed torsion --torsion-file rdkit-torsions.txt` consumes bridge output
    without requiring RDKit in the test environment.
  - [x] `[gentor].torsion_files = [...]` works from config-first tasks.
  - [x] `doctor --rdkit --rdkit-python <python>` reports RDKit import success
    and fails under `--strict` when that Python cannot import RDKit.
  - [x] `examples/rdkit_gentor_torsions.py --coordinate-input <path>` can
    parse SayukiClus coordinate inputs and report atom-count or element-order
    mismatches without requiring RDKit in the parser test path.
- Alpha4 documentation/release-prep validation:
  - [x] Current dev server-validation smoke passed on `sayuki` under `~/Work`
    without requiring a Rust toolchain on the target validation path.
  - [x] Obsolete server local binaries from older alpha releases were removed
    from `~/.local/bin`.
  - [x] `scripts/sync-wiki-docs.sh` regenerates Wiki sources cleanly.
  - [x] `cargo fmt -- --check`
  - [x] `cargo clippy --all-targets -- -D warnings`
  - [x] `cargo test`
  - [x] `scripts/package-release.sh`
  - [x] `SAYUKICLUS_BIN=target/release/sayukiclus scripts/smoke-release.sh`

## Deferred, Not Current Blockers

- Real MAPLE CLI/server smoke until a machine with usable MAPLE is available.
- Real PBS submit validation until a suitable PBS site is available.
- Full graph-isomorphism deduplication, active-learning selection, and
  GPU-specific MLFF setup docs.
- Stalled-frame detection, `watch`, heartbeat-age warnings, and scheduler
  polling UX are intentionally deferred for now.
