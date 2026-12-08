# SayukiClus 文档

先读快速开始，其余的需要时再看。

| 需求 | 页面 |
| --- | --- |
| 安装、站点设置、一个任务、被拦下的结构、结果 | [快速开始](quickstart.zh.md) |
| 六个任务：自己的方法、溶剂团簇、别人的构象集、失败、成批、难收敛 | [手册](manual.zh.md) |
| `gen`、`isostat` 和 `thermo` 怎样做决定 | [工具](tools.zh.md) |
| 全组安装、站点设置、方法、帮组员排查、0.4 项目 | [维护人指南](maintainer-guide.zh.md) |
| `job.toml` 和 `site.toml` 的每个字段，以及 1.x 契约 | [任务参考](job-reference.zh.md) |
| 每个命令和选项，由 `--help` 生成（英文） | [命令参考](command-reference.md) |

```bash
sayukiclus site init --from job.sh   # 每台集群一次
sayukiclus new molecule.gjf          # 每个分子一个任务
cd molecule && sayukiclus go         # 下一步；每一步结束后停下来等你确认
sayukiclus status                    # 进度、被拦下的结构，以及下一步做什么
```

每个发布还带有 `workbench.html`，一个离线页面，用来看结构、生成初始结构和去重（[手册](manual.zh.md#工作台)），以及给智能体用的 `sayukiclus-skill.zip`。

## 开发者

- [1.0 重构方案](v1-overhaul.zh.md)：设计、决定和发布门槛。
- [打包](packaging.md)（英文）：发布压缩包、发布流程和本地打包。
- [可用性测试](usability-test.zh.md)：测试方案和每轮报告。
- [发布说明](releases/)。
- [归档](archive/)：`archive/0.4/` 里是 0.4 的文档，其余是早期路线图、调研笔记和验证记录。它们描述的是 1.0 已经取消的 0.4 项目文件和阶段命令。

`wiki/` 下的 GitHub Wiki 由 `../scripts/sync-wiki-docs.sh` 从这些页面生成；以本目录为准。
