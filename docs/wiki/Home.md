# SayukiClus Wiki

SayukiClus is a Rust CLI for conformer and cluster workflows. The normal user
path is production-command first:

```bash
sayukiclus new dopamine-job
cd dopamine-job
sayukiclus check
sayukiclus plan crest
sayukiclus go crest
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
sayukiclus final --dry-run
sayukiclus final
```

Use `sayukiclus new --quick quick-job` for a CREST/xTB-only prescreen.

## Start Here

- README: https://github.com/KaguraSayuki/sayuki-clus
- User guide: https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/user-guide.en.md
- Chinese user guide: https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/user-guide.zh.md
- CLI reference: https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/cli-reference.en.md
- Configuration: https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/config.en.md
- Backends: https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/backends.en.md
- Troubleshooting: https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/troubleshooting.en.md
- Documentation redesign plan: https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/documentation-redesign-plan.md

## Current Documentation Direction

The wiki is a front door, not a second complete manual. Canonical docs stay in
the repository so documentation changes can be reviewed with code.

The next docs pass will follow the shape of mature scientific software
manuals: quickstart first, then essential concepts, workflows, backends,
building blocks, troubleshooting, and appendices. Development, validation,
fake-backend, and release-packaging details should not interrupt the first user
path.

## Production Vs Development Commands

Use production commands during normal work:

- `new`
- `check`
- `plan`
- `go`
- `submit`
- `collect`
- `status`
- `retry`
- `final`

Use lower-level commands for development, tests, wrappers, and custom
automation:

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
