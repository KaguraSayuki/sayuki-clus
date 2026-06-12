# SayukiClus Wiki

SayukiClus coordinates conformer and cluster workflows around external
chemistry programs. The wiki is intentionally manual-like: it introduces the
design ideas, the meaning of the workflow layers, and the practical commands.
The English wiki is the primary version; the Chinese page is a translation.

## Start Here

- [User Manual](User-Manual)
- [中文翻译](User-Manual-zh)

## Quick Production Path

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

Fast CREST/xTB prescreen:

```bash
sayukiclus new --quick quick-job
cd quick-job
cp /path/to/input.xyz input.xyz
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

## Canonical Versioned Docs

Repository docs remain canonical because they are reviewed with code:

- [Manual](https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/manual.en.md)
- [Chinese Manual](https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/manual.zh.md)
- [User Guide](https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/user-guide.en.md)
- [Configuration](https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/config.en.md)
- [Backend Guide](https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/backends.en.md)
- [CLI Reference](https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/cli-reference.en.md)
- [Troubleshooting](https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/troubleshooting.en.md)

## Command Layers

Production commands: `new`, `check`, `status`, `plan`, `go`, `submit`,
`collect`, `retry`, and `final`.

Lower-level development, testing, and automation commands: `project`, `stage`,
`workflow`, `doctor`, `init`, `recipe`, `script`, `generate`, `run`, `sample`,
`isostat`, `thermo`, and `inspect`.
