# SayukiClus Documentation

Start with the manual. The rest of this directory is reference material,
appendices, validation notes, and developer-oriented background.

## Start Here

| Need | Page |
| --- | --- |
| First run, production workflow, core concepts | [SayukiClus Manual](manual.en.md) |
| Guided examples without the full reference tables | [User Guide](user-guide.en.md) |
| Full TOML reference and compatibility notes | [Configuration](config.en.md) |
| Complete command and option surface | [CLI Reference](cli-reference.en.md) |
| External program behavior and limits | [Backend Guide](backends.en.md) |
| Common failures and recovery commands | [Troubleshooting](troubleshooting.en.md) |

## Recommended Reading Order

1. [Manual: Quick Start](manual.en.md#1-quick-start)
2. [Manual: Essential Concepts](manual.en.md#2-essential-concepts)
3. [Manual: Production Workflows](manual.en.md#4-production-workflows)
4. [Configuration](config.en.md)
5. [Backend Guide](backends.en.md)
6. [CLI Reference](cli-reference.en.md) only when you need exact flags.

## Production Command Layer

Normal users should start with:

```bash
sayukiclus new molecule-job
cd molecule-job
sayukiclus check
sayukiclus plan crest
sayukiclus go crest
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
sayukiclus final
```

Use lower-level commands such as `project`, `stage`, `workflow`, `doctor`,
`init`, `recipe`, `script`, `run`, `sample`, `isostat`, and `thermo` for
custom automation, tests, wrappers, and debugging.

## Reference And Appendices

- [Molclus Gap](molclus-gap.en.md): current coverage and deferred parity work.
- [Server Validation](server-validation.en.md): no-Rust binary and real-server
  validation procedures.
- [Packaging](packaging.md): release archives for each platform and installation.
- [MLFF Roadmap](mlff-roadmap.md): ASE/MAPLE adapter direction.
- [Documentation Redesign Plan](documentation-redesign-plan.md): manual
  structure and TOML vocabulary plan.
- [Release Notes](releases/v0.4.0-alpha.7.md): next prerelease notes.

## GitHub Wiki

The GitHub Wiki is an English-first public front door generated from the canonical repository docs by `../scripts/sync-wiki-docs.sh`. Its Chinese pages are translations generated from the versioned Chinese docs, while this `docs/` directory remains the reviewed source of truth.

Historical or developer-heavy material stays available, but it should not be
the first path for new users.
