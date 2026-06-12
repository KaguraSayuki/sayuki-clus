# SayukiClus Wiki

SayukiClus coordinates conformer and cluster workflows around external
chemistry programs. The normal user path is production-command first; low-level
commands remain available for tests, wrappers, and custom automation.

## Quick Start

```bash
sayukiclus new molecule-job
cd molecule-job
cp /path/to/input.xyz input.xyz
sayukiclus check
sayukiclus plan crest
sayukiclus go crest
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
sayukiclus submit orca-final-sp
sayukiclus collect orca-final-sp
sayukiclus final --dry-run
sayukiclus final
```

For a quick CREST/xTB prescreen:

```bash
sayukiclus new --quick quick-job
cd quick-job
cp /path/to/input.xyz input.xyz
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

## Wiki Pages

- [User Manual](User-Manual)

## Versioned Repository Docs

The repository docs are canonical because they are reviewed with code:

- [Manual](https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/manual.en.md)
- [Chinese Manual](https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/manual.zh.md)
- [User Guide](https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/user-guide.en.md)
- [Configuration](https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/config.en.md)
- [CLI Reference](https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/cli-reference.en.md)
- [Backend Guide](https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/backends.en.md)
- [Troubleshooting](https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/troubleshooting.en.md)

## Command Layers

Production commands:

- `new`
- `check`
- `status`
- `plan`
- `go`
- `submit`
- `collect`
- `retry`
- `final`

Lower-level development, testing, and automation commands:

- `project`
- `stage`
- `workflow`
- `doctor`
- `init`
- `recipe`
- `script`
- `generate`
- `run`
- `sample`
- `isostat`
- `thermo`
- `inspect`
