# SayukiClus Documentation

Start with the quick start; the rest is for when you need it.

| Need | Page |
| --- | --- |
| Install, site settings, one job, held structures, results | [Quick Start](quickstart.en.md) |
| The six tasks: your own methods, solvent clusters, someone's ensemble, failures, batches, hard cases | [Manual](manual.en.md) |
| `gen`, `isostat`, and `thermo`: how they decide | [Tools](tools.en.md) |
| Installing for a group, site settings, methods, helping members, 0.4 projects | [Maintainer Guide](maintainer-guide.en.md) |
| Every field of `job.toml` and `site.toml`, and the 1.x contract | [Job Reference](job-reference.en.md) |
| Every command and option, generated from `--help` | [Command Reference](command-reference.md) |

```bash
sayukiclus site init --from job.sh   # once per cluster
sayukiclus new molecule.gjf          # one job per molecule
cd molecule && sayukiclus go         # the next step; it stops for review after each
sayukiclus status                    # progress, held structures, and what to do next
```

Each release also carries `workbench.html`, an offline page for viewing structures, making seeds, and removing duplicates ([manual](manual.en.md#the-workbench)), and `sayukiclus-skill.zip`, the instructions for an agent.

## For developers

- [1.0 overhaul](v1-overhaul.zh.md) (Chinese): the design, its decisions, and the release gates.
- [Packaging](packaging.md): release archives, the release workflow, and local packaging.
- [Usability tests](usability-test.zh.md) (Chinese): the protocol and its reports.
- [Release notes](releases/).
- [Archive](archive/): the 0.4 documentation in `archive/0.4/`, and earlier roadmaps, research notes, and validation records. They describe 0.4's project files and stage commands, which 1.0 retired.

The GitHub Wiki under `wiki/` is generated from these pages by `../scripts/sync-wiki-docs.sh`; this directory is the source.
