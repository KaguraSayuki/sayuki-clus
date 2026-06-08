# SayukiClus 文档首页

这里是 SayukiClus 的版本化用户文档。文档放在仓库内，而不是只放 GitHub
Wiki，这样文档变更可以和代码一起审查、测试、发布。

## 从这里开始

- [用户指南](user-guide.zh.md)：日常工作流和命令示例。
- [CLI 参考](cli-reference.zh.md)：所有命令行选项、默认值和建议使用场景。
- [配置说明](config.zh.md)：`sayuki.toml` 配置段和 CLI 覆盖规则。
- [后端说明](backends.zh.md)：xTB、ORCA、Gaussian、MOPAC、Open Babel、ASE
  和 CREST 的行为边界。
- [故障排查](troubleshooting.zh.md)：常见错误和诊断方式。
- [打包与服务器安装](packaging.md)：release binary 和无 Rust 服务器安装。

## 当前 Alpha 范围

`v0.2.0-alpha.1` 是 prerelease，用于工作流审查和 smoke test。它已经实现主
流程 `traj.xyz -> isomers.xyz -> cluster.xyz`、CREST 风格采样结果收集，以及
第一批后端 adapter。真实服务器上的生产验证仍未完成。

## 文件约定

- `traj.xyz`：`run` 的输入轨迹或候选结构。
- `isomers.xyz`：`run` 得到的优化/处理后构象集合。
- `sampled.xyz`：`sample` 得到的采样集合。
- `cluster.xyz`：`isostat` 输出的最终聚类集合。
- `.sayukiclus/`：本地工作目录、frame 日志和中间文件。

## 开发说明

- [Plan](../Plan.md) 记录路线图和已完成事项。
- [AGENTS](../AGENTS.md) 记录实现约定。
- [Release Notes](releases/v0.2.0-alpha.1.md) 记录当前 prerelease。
