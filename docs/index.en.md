# SayukiClus Documentation

This directory is for SayukiClus 1.0.0-beta.2. Start with the quick start.

## Start Here

| Need | Page |
| --- | --- |
| Install, site settings, jobs, held structures, results | [Quick Start](quickstart.en.md) |
| Every command and every field of `job.toml` and `site.toml` | [Job Reference](job-reference.en.md) |
| The tools that need no job: `isostat`, `gen`, `thermo` | Their chapters in the [manual](manual.en.md), and each command's `--help` |
| Viewing structures, making seeds, and removing duplicates in a browser | `workbench.html` from the release page, [quick start section 12](quickstart.en.md#12-the-workbench) |

```bash
sayukiclus site init --from job.sh   # once per cluster
sayukiclus new molecule.gjf          # one job per molecule
cd molecule && sayukiclus go         # the next step; it stops for review after each
sayukiclus status                    # progress, held structures, and what to do next
```

## The 0.4 Documents

The [manual](manual.en.md), [user guide](user-guide.en.md), [configuration](config.en.md), [CLI reference](cli-reference.en.md), [backend guide](backends.en.md), and [troubleshooting](troubleshooting.en.md) were written for 0.4. They describe the following, which 1.0 retired:

- project files and stages;
- the `plan`, `submit`, `collect`, and `final` commands.

0.4's single-task commands now sit under the hidden `sayukiclus dev`, with no compatibility promise. What these pages say about `isostat`, `gen`, and `thermo` still holds. In M6 the documentation will be rewritten around the six tasks, and these pages will move to `archive/`.

## Reference And Appendices

- [1.0 overhaul](v1-overhaul.zh.md) (Chinese): the design, its decisions, and the release gates of 1.0.
- [Molclus Gap](molclus-gap.en.md): current coverage and deferred parity work.
- [Server Validation](server-validation.en.md): no-Rust binary and real-server validation procedures.
- [Packaging](packaging.md): release archives for each platform and installation.
- [MLFF Roadmap](mlff-roadmap.md): ASE/MAPLE adapter direction.
- [Release Notes](releases/v1.0.0-beta.2.md): 1.0.0-beta.2; [1.0.0-beta.1](releases/v1.0.0-beta.1.md).

## GitHub Wiki

The GitHub Wiki is an English-first public front door generated from the canonical repository docs by `../scripts/sync-wiki-docs.sh`. This `docs/` directory remains the reviewed source of truth.
