# SayukiClus Active Plan

Updated: 2026-06-12.

This file is the current decision source for active development after
`v0.4.0-alpha.3`. The completed alpha3 roadmap was archived to
`docs/archive/roadmap-v0.4-alpha3.md`.

## Current Goal

Improve production observability for config-first server workflows. A user
should be able to run one command in a project directory and understand which
stage is planned, queued, running, stuck, failed, ready to collect, ready to
retry, or done.

## Development Rules

- Keep `dev` as the integration branch; merge to `main` only for releases.
- Use feature branches without a `codex/` prefix.
- Keep `stage list` as a simple project index view; make `status` the
  production state overview.
- Keep `inspect` offline: it must read manifests and status files only, without
  querying Slurm/PBS.
- Treat scheduler queue queries as best-effort. Missing `squeue`/`qstat`,
  completed jobs that have left the queue, and parse failures must not make
  `status` fail.
- Add enough comments around scheduler state files and status-query boundaries
  that future maintainers do not need to reconstruct the design from commits.

## Phase U6: Project Status And Scheduler Job Visibility

Goal: connect scheduler submissions, frame status, and project stages into a
single user-facing status view.

- [ ] Add a scheduler submission state file under each run work root.
  - [ ] Write prepare metadata: scheduler, scheduler mode, submit script,
    submit command, frame count, and created timestamp.
  - [ ] After submit, record raw scheduler output, submitted timestamp, and
    parsed job id.
  - [ ] Parse Slurm job ids from `Submitted batch job <ID>`.
  - [ ] Parse PBS job ids from the first non-empty qsub output token.
  - [ ] After collect, record last collect timestamp and a compact frame result
    summary without changing `manifest.json` or `status.json` semantics.
- [ ] Add best-effort scheduler queue queries for status commands.
  - [ ] Slurm: query `squeue -h -j <JOBID> -o %T`.
  - [ ] PBS: prefer `qstat -f <JOBID>` and parse `job_state = X`; fall back to
    plain `qstat <JOBID>`.
  - [ ] Normalize queue states to lower-case user labels such as `running`,
    `pending`, `completed`, `not-in-queue`, `query-unavailable`, and `unknown`.
  - [ ] Add `--no-query` to `sayukiclus status`, `sayukiclus status <stage>`,
    and `sayukiclus stage status <stage>`.
- [ ] Add a project-level status overview.
  - [ ] `sayukiclus status` in a project directory prints:
    `STAGE COMMAND SCHED JOB QUEUE FRAMES OUTPUT NEXT`.
  - [ ] Workflow run stages summarize ok, failed, running, pending, cancelled,
    lost, and missing-result frames from `[run].work_dir` / `[run].workdir`.
  - [ ] Non-run stages check the main configured output where available and use
    `unknown` when no reliable state can be inferred.
  - [ ] `NEXT` suggests one of `plan`, `submit`, `collect`, `retry`, `inspect`,
    or `done`.
  - [ ] `sayukiclus stage list` keeps the existing simple stage list.
- [ ] Enhance single-stage status.
  - [ ] `status <stage>` and `stage status <stage>` print scheduler/job summary
    before the existing frame table.
  - [ ] `stage failed <stage>` keeps the failed-frame table but includes the
    scheduler/job summary.
  - [ ] `inspect` remains offline and does not read or query scheduler state.

## Test Plan

- Unit tests:
  - [ ] Slurm and PBS job id parsing.
  - [ ] `scheduler.json` read/write and missing-field compatibility.
  - [ ] Slurm/PBS queue output normalization.
  - [ ] Missing or failing queue commands degrade without hard failure.
- Integration tests:
  - [ ] Fake `sbatch` writes `scheduler.json` with job id `4242`.
  - [ ] Fake `squeue` makes project `status` show queue `running`.
  - [ ] `status --no-query` does not invoke fake `squeue`/`qstat`.
  - [ ] Mixed pending/running/cancelled/lost/failed/ok frame states summarize
    correctly in project and single-stage status.
  - [ ] `inspect` still passes with a failing fake scheduler command in `PATH`.
- Validation commands:
  - [ ] `cargo fmt -- --check`
  - [ ] `cargo clippy --all-targets -- -D warnings`
  - [ ] `cargo test`
  - [ ] `cargo test --test cli_stage --test cli_production --test cli_run`

## Deferred, Not Current Blockers

- Clean/archive commands for old, failed, cancelled, or lost work directories.
- Real MAPLE CLI/server smoke until a machine with usable MAPLE is available.
- Real PBS submit validation until a suitable PBS site is available.
- SMARTS/RDKit rotor perception, full graph-isomorphism deduplication, richer
  host/guest region expressions, active-learning selection, and GPU-specific
  MLFF setup docs.
