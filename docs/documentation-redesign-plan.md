# SayukiClus Documentation Redesign Plan

Updated: 2026-06-12.

This plan tracks the documentation rewrite for `v0.4.0-alpha.2` and the next
user-facing docs pass. The reference style is the official ORCA manual:
start with a quickstart, then teach essential calculation elements, then move
into workflows, advanced features, tools, troubleshooting, and appendices.
SayukiClus should follow that teaching order instead of exposing repository
history or implementation details first.

Reference: https://www.faccts.de/docs/orca/6.1/manual/

## Documentation Principles

- Put the first runnable workflow before the reference material.
- Use production commands in user docs: `new`, `check`, `plan`, `go`,
  `submit`, `collect`, `status`, `retry`, and `final`.
- Move development, testing, smoke, fake-backend, and packaging details out of
  the first path. Keep them, but place them in appendices or developer notes.
- Explain each feature by task logic: when to use it, what files it reads, what
  files it writes, what users should check, and how recovery works.
- Treat TOML field names as part of the user interface. Prefer readable
  user-facing aliases in examples and generated templates while keeping old
  keys compatible.
- Keep bilingual docs aligned for user-facing pages. Developer-only notes may
  stay English or Chinese when they are clearly not the primary manual.

## Proposed Manual Structure

1. Quickstart Guide
   - Install a release binary.
   - Create a production project with `sayukiclus new`.
   - Add `input.xyz`.
   - Run `check`, `plan`, `go`, `submit`, `collect`, and `final`.
   - Show the expected final files and the quickest way to inspect failure.
2. Installation
   - Release binary install.
   - Source build for developers.
   - External chemistry programs and PATH/setup snippets.
   - Server account notes.
3. Essential SayukiClus Elements
   - Project directory.
   - `sayuki.project.toml` and stage TOML files.
   - Default files: `traj.xyz`, `isomers.xyz`, `sampled.xyz`, `cluster.xyz`.
   - Resource model: local jobs, backend cores, scheduler queue limits.
   - Provenance labels and frame alignment.
4. Production Workflows
   - Quick CREST/xTB prescreening.
   - Standard Gaussian optfreq plus ORCA single-point route.
   - ORCA-only fallback route.
   - Final free-energy sorting.
   - Scheduler submit/collect/retry flow.
5. Building Blocks
   - `generate`.
   - `workflow`.
   - `run`.
   - `sample`.
   - `isostat`.
   - `thermo`.
6. Backends
   - xTB.
   - CREST sampling.
   - ORCA.
   - Gaussian.
   - MOPAC.
   - Open Babel.
   - ASE and MAPLE adapters.
7. Generator Guide
   - `gentor` task logic.
   - `genmer` task logic.
   - Current approximations and deferred SMARTS/RDKit-style perception.
8. Thermochemistry And Free Energy
   - RRHO/qRRHO write-back.
   - High-level SP plus frequency correction.
   - External table import.
   - Ensemble summaries.
   - Limits relative to full Shermo parity.
9. Troubleshooting
   - Missing programs.
   - Bad input paths.
   - Scheduler submission and collection failures.
   - Failed frames and retry.
   - Backend-specific output problems.
10. Appendices
    - Full CLI reference.
    - Full config reference.
    - Release packaging.
    - Server validation.
    - Developer testing commands.

## TOML Vocabulary Pass

The current config files expose many implementation-shaped keys. Do not break
them in place. Instead:

- Audit generated templates and docs for words users see first.
- Add readable aliases where they reduce cognitive load.
- Keep legacy/internal keys accepted, documented as compatibility or advanced
  forms, and covered by parser tests.
- Prefer user task language in examples, such as project/stage inputs,
  outputs, queue limits, cores, memory, walltime, model, solvent, and final
  sorting energy.
- Avoid aliasing backend-native terms when the external program's original
  name is the clearest scientific term.

## GitHub Wiki Plan

- Publish a concise `Home.md` page in the repository wiki.
- Make the wiki a front door, not a second complete manual.
- Link to release notes, repository docs, installation, quickstart, and the
  documentation redesign plan.
- Keep canonical versioned docs in this repository so doc changes can be
  reviewed with code.

Status on 2026-06-12: the source page exists at `docs/wiki/Home.md`. GitHub
reports the repository wiki is enabled and the current account has admin
permission, but both SSH and HTTPS pushes to
`KaguraSayuki/sayuki-clus.wiki.git` return `Repository not found`. The likely
next step is to create the first wiki page through GitHub's web UI so GitHub
initializes the wiki git repository, then push this `Home.md`.

## Alpha2 Acceptance

- Production commands are available and tested.
- README and CLI reference distinguish production commands from
  development/testing/building blocks.
- The active plan includes the TOML vocabulary pass.
- A GitHub Wiki home page is published or a clear blocker is recorded.
- `v0.4.0-alpha.2` release notes mention that this is a UX/docs alpha, not a
  chemistry-method expansion.
