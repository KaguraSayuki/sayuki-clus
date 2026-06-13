# SayukiClus Documentation Redesign Plan

Updated: 2026-06-13.

This plan tracks the documentation rewrite for `v0.4.0-alpha.2` and the next
user-facing docs pass. The reference style is the official ORCA manual:
start with a quickstart, then teach essential calculation elements, then move
into workflows, advanced features, tools, troubleshooting, and appendices.
SayukiClus should follow that teaching order instead of exposing repository
history or implementation details first.

Reference: https://www.faccts.de/docs/orca/6.1/manual/

Status on 2026-06-13: the primary user-facing docs have been rewritten around this structure. `manual.*.md` is now the main teaching document; `user-guide`, `config`, `backends`, and `troubleshooting` have been shortened and reorganized around user tasks. The Manual and Wiki now give deeper `generate` and `isostat` design explanations, including why the features exist, how their algorithms make decisions, how to read reports, and where the current approximations end. The GitHub Wiki source is now generated from canonical repository docs by `scripts/sync-wiki-docs.sh`, so the Wiki behaves like a navigable public surface without becoming a second manual that can drift from `docs/`. The remaining follow-up is implementation work for any new TOML aliases, with compatibility tests.

## Documentation Principles

- Put the first runnable workflow before the reference material.
- Use production commands in user docs: `new`, `check`, `plan`, `go`,
  `submit`, `collect`, `status`, `retry`, and `final`.
- Move development, testing, smoke, fake-backend, and packaging details out of
  the first path. Keep them, but place them in appendices or developer notes.
- Explain each feature by task logic: when to use it, what files it reads, what
  files it writes, what users should check, and how recovery works.
- Explain core SayukiClus-native features by design logic as well as commands.
  For `generate`, `isostat`, and thermochemistry, include the purpose,
  algorithmic decisions, report interpretation, tuning guidance, and limits.
- Treat TOML field names as part of the user interface. Prefer readable
  user-facing aliases in examples and generated templates while keeping old
  keys compatible.
- Keep bilingual docs aligned for user-facing pages. English is the source
  manual; Chinese pages should read naturally in Chinese, using translated
  concepts first and keeping command names, flags, file names, and unavoidable
  technical identifiers as code or parenthetical annotations.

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

- Keep canonical versioned docs in this repository so doc changes can be reviewed with code.
- Generate `docs/wiki/Home.md`, `_Sidebar.md`, and topic pages from the canonical manual, backend guide, and troubleshooting guide with `scripts/sync-wiki-docs.sh`.
- Publish the generated English-first Wiki pages as the public navigation layer. Chinese pages are translations generated from the versioned Chinese docs, not a separately maintained shorthand.
- Split major wiki topics into generated pages so the wiki behaves like a navigable knowledge base: quick start, concepts, workflows, generators, isostat, backends, and failure recovery.
- Link to release notes, repository docs, installation, quickstart, and the documentation redesign plan from generated Wiki pages.

Status on 2026-06-13: the source page exists at `docs/wiki/Home.md`, the sidebar and topic pages are generated from canonical docs, and the first Wiki page has been initialized through GitHub's web UI. Future wiki pushes should use generated `docs/wiki/` content and the GitHub noreply author email because repository push protection rejects private author emails.

## Alpha2 Acceptance

- [x] Production commands are available and tested.
- [x] README and CLI reference distinguish production commands from
  development/testing/building blocks.
- [x] The active plan includes the TOML vocabulary pass.
- [x] A GitHub Wiki home page is published.
- [x] `v0.4.0-alpha.2` release notes mention that this is a UX/docs alpha, not a
  chemistry-method expansion.
