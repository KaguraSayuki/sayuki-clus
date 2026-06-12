# SayukiClus Wiki

SayukiClus coordinates conformer and cluster workflows around external
chemistry programs. This wiki is the practical front door: it explains the
workflow model, links the production commands to the ideas behind them, and
points to the versioned repository manual when a full reference is needed.

The English wiki is the primary version. Chinese pages are translations written
for Chinese readers, with command names and flags preserved as code.

## First Stops

| Need | Page |
| --- | --- |
| Install, create a project, and run the first route | [Quick Start](Quick-Start) |
| Understand files, stages, resources, and provenance | [Core Concepts](Core-Concepts) |
| Choose the normal production route | [Production Workflows](Production-Workflows) |
| Generate initial structures with `gentor` or `genmer` | [Candidate Generation](Candidate-Generation) |
| Filter and rank an ensemble with `isostat` | [Isostat](Isostat) |
| Understand what each external program owns | [Backends](Backends) |
| Recover failed jobs and inspect scheduler runs | [Failure Recovery](Failure-Recovery) |

Chinese translation:

| 需求 | 页面 |
| --- | --- |
| 安装、建项目、跑第一条路线 | [快速开始](Quick-Start-zh) |
| 理解文件、阶段、资源和来源记录 | [核心概念](Core-Concepts-zh) |
| 选择生产工作流 | [生产工作流](Production-Workflows-zh) |
| 用 `gentor` 或 `genmer` 生成初始结构 | [候选结构生成](Candidate-Generation-zh) |
| 用 `isostat` 过滤和排序构象集 | [Isostat 构象集清理](Isostat-zh) |
| 理解各外部程序的职责边界 | [后端](Backends-zh) |
| 恢复失败任务和检查队列计算 | [失败恢复](Failure-Recovery-zh) |

## Common Production Loop

```bash
sayukiclus new molecule-job
cd molecule-job
cp /path/to/molecule.gjf .
$EDITOR 00-crest-100c.toml   # set [sample].input = "molecule.gjf"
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
cp /path/to/molecule.gjf .
$EDITOR 00-crest-xtb.toml
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

## Full Manuals And References

- [Single-page User Manual](User-Manual)
- [中文单页用户手册](User-Manual-zh)
- [Versioned English Manual](https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/manual.en.md)
- [Versioned Chinese Manual](https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/manual.zh.md)
- [Configuration Reference](https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/config.en.md)
- [CLI Reference](https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/cli-reference.en.md)
- [Release Notes](https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/releases/v0.4.0-alpha.3.md)

## Command Layers

Production commands: `new`, `check`, `status`, `plan`, `go`, `submit`,
`collect`, `retry`, and `final`.

Lower-level development, testing, and automation commands: `project`, `stage`,
`workflow`, `doctor`, `init`, `recipe`, `script`, `generate`, `run`, `sample`,
`isostat`, `thermo`, and `inspect`.
