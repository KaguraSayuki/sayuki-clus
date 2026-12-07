# SayukiClus 文档

本目录对应 SayukiClus 1.0.0-beta.2。先读快速开始。

## 从这里开始

| 需求 | 页面 |
| --- | --- |
| 安装、站点设置、建任务、处理被拦下的结构、拿结果 | [快速开始](quickstart.zh.md) |
| 命令、`job.toml` 和 `site.toml` 的全部字段 | [任务参考](job-reference.zh.md) |
| 不建任务的工具：`isostat`、`gen`、`thermo` | [手册](manual.zh.md) 中的相应章节，以及各命令的 `--help` |
| 在浏览器里看结构、生成初猜、去重 | release 页面上的 `workbench.html`，见[快速开始第 12 节](quickstart.zh.md#12-工作台) |

```bash
sayukiclus site init --from job.sh   # 每台集群做一次
sayukiclus new molecule.gjf          # 每个分子建一个任务
cd molecule && sayukiclus go         # 运行下一步；每一步结束后都会停下等你确认
sayukiclus status                    # 进度、被拦下的结构和下一步
```

## 0.4 的文档

[手册](manual.zh.md)、[用户指南](user-guide.zh.md)、[配置说明](config.zh.md)、[CLI 参考](cli-reference.zh.md)、[后端说明](backends.zh.md) 和 [故障排查](troubleshooting.zh.md) 写于 0.4。它们描述的项目文件、stage 和 `plan`、`submit`、`collect`、`final` 这些命令在 1.0 中已经取消，0.4 的单步命令现在放在隐藏的 `sayukiclus dev` 下，不保证兼容。这些页面中关于 `isostat`、`gen`、`thermo` 的内容仍然有效。M6 会按六个任务重写文档，并把这些页面移到 `archive/`。

## 参考资料和附录

- [1.0 大修方案](v1-overhaul.zh.md)：1.0 的设计、取舍和发布门槛。
- [Molclus 差距对照](molclus-gap.zh.md)：当前覆盖和延期 parity 工作。
- [服务器验证](server-validation.zh.md)：无 Rust binary 和真实服务器验证流程。
- [打包与服务器安装](packaging.md)：各平台的发布包和安装方法。
- [MLFF Roadmap](mlff-roadmap.md)：ASE/MAPLE adapter 方向。
- [Release Notes](releases/v1.0.0-beta.2.md)：1.0.0-beta.2 说明；[1.0.0-beta.1](releases/v1.0.0-beta.1.md)。

## GitHub Wiki

GitHub Wiki 以英文为主，并由 `../scripts/sync-wiki-docs.sh` 从仓库内正式文档生成。这个 `docs/` 目录仍然是唯一的正式维护源。
