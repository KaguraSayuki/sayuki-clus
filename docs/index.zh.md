# SayukiClus 文档

先读手册。这个目录里的其他文件是参考资料、附录、验证记录和开发背景。

## 从这里开始

| 需求 | 页面 |
| --- | --- |
| 第一次运行、生产流程、核心概念 | [SayukiClus 手册](manual.zh.md) |
| 不看完整表格，只看流程例子 | [用户指南](user-guide.zh.md) |
| 完整 TOML 参考和兼容说明 | [配置说明](config.zh.md) |
| 完整命令和选项表 | [CLI 参考](cli-reference.zh.md) |
| 外部程序行为和限制 | [后端说明](backends.zh.md) |
| 常见错误和恢复命令 | [故障排查](troubleshooting.zh.md) |

## 推荐阅读顺序

1. [手册：快速开始](manual.zh.md#1-快速开始)
2. [手册：核心概念](manual.zh.md#2-核心概念)
3. [手册：生产工作流](manual.zh.md#4-生产工作流)
4. [配置说明](config.zh.md)
5. [后端说明](backends.zh.md)
6. 需要精确 flag 时再查 [CLI 参考](cli-reference.zh.md)。

## 生产命令层

普通用户优先从这里开始：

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

`project`、`stage`、`workflow`、`doctor`、`init`、`recipe`、`script`、`run`、
`sample`、`isostat`、`thermo` 等低层命令主要用于自定义自动化、测试、wrapper 和
调试。

## 参考资料和附录

- [Molclus 差距对照](molclus-gap.zh.md)：当前覆盖和延期 parity 工作。
- [服务器验证](server-validation.zh.md)：无 Rust binary 和真实服务器验证流程。
- [打包与服务器安装](packaging.md)：release archive 和私有仓库安装。
- [MLFF Roadmap](mlff-roadmap.md)：ASE/MAPLE adapter 方向。
- [文档重写计划](documentation-redesign-plan.md)：手册结构和 TOML 词汇计划。
- [Release Notes](releases/v0.4.0-alpha.5.md)：下一个 prerelease 说明。

## GitHub Wiki

GitHub Wiki 以英文为主，并由 `../scripts/sync-wiki-docs.sh` 从仓库内正式文档生成。中文 Wiki 页来自这些已经版本化审查的中文文档；这个 `docs/` 目录仍然是唯一的正式维护源。

历史资料和开发者材料继续保留，但不再作为新用户第一路径。
