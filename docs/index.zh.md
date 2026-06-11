# SayukiClus 文档首页

这里是 SayukiClus 的版本化用户文档。文档放在仓库内，而不是只放 GitHub
Wiki，这样文档变更可以和代码一起审查、测试、发布。

## 从这里开始

- [用户指南](user-guide.zh.md)：配置优先的日常工作流和少量命令示例。
- [配置说明](config.zh.md)：`sayuki.toml` 任务文件、项目布局和 CLI 覆盖规则。
- [CLI 参考](cli-reference.zh.md)：完整低层命令行选项，适合覆盖、调试和脚本。
- [后端说明](backends.zh.md)：xTB、ORCA、Gaussian、MOPAC、Open Babel、ASE
  和 CREST 的行为边界。
- [Molclus 差距对照](molclus-gap.zh.md)：当前能力、缺口和下一阶段优先级。
- [服务器验证](server-validation.zh.md)：无 Rust release binary、fake backend、
  xTB、CREST 和 ASE smoke 验收步骤。
- [多巴胺服务器生产验证](dopamine-production.zh.md)：`sayuki` 上的 Slurm+xTB+
  Gaussian optfreq+ORCA single-point 小体系生产 smoke 记录。
- [Shermo 对照](shermo-comparison.zh.md)：SayukiClus 当前热化学子集与 Shermo
  2.6 的数值和功能差距。
- [故障排查](troubleshooting.zh.md)：常见错误和诊断方式。
- [打包与服务器安装](packaging.md)：release binary 和无 Rust 服务器安装。

## 当前 Alpha 范围

`v0.4.0-alpha.1` 是当前 prerelease，用于配置优先项目工作流、服务器 smoke
test、初始结构种子生成、MLFF adapter 和小体系生产路线试跑。它已经包含
`project init` / `stage` 项目入口、Slurm/PBS 调度、CREST/xTB 采样、
Gaussian optfreq + ORCA single-point + `thermo combine` 标准路线、第一版
MAPLE CLI preset、当前 release scope 的 `gentor`/`genmer` 控制、ASE CPU
bridge、浓度标准态、`thermo ensemble`，以及面向不同账号软件路径的多行
`setup` 环境片段。后续暂缓项包括等待合适目标环境的真实 MAPLE 验证、真实 PBS
验证，以及计划中的内部大重构。

## 文件约定

- `traj.xyz`：`run` 的输入轨迹或候选结构；可由 `generate gentor` 根据显式、
  简单自动识别或第一版化学过滤 torsion 生成，也可由 `generate genmer` 根据
  片段装配种子生成。
- `isomers.xyz`：`run` 得到的优化/处理后构象集合。
- `sampled.xyz`：`sample` 得到的采样集合。
- `cluster.xyz`：`isostat` 输出的最终聚类集合。
- `.sayukiclus/`：本地工作目录、frame 日志和中间文件。

推荐把 `sayuki.toml` 当作项目任务文件：先用
`sayukiclus init --template xtb` 生成起始配置，或用
`sayukiclus recipe list` 查看可用阶段配方。常用生产路线通常只需要
`xtb-preopt`、`gaussian-optfreq`、`orca-final-sp` 和
`standard-free-energy`；没有 Gaussian 时再选 ORCA opt/freq 配方。写好配置后用
`sayukiclus workflow --config <task-file> --dry-run` 审核计划，最后用
`sayukiclus workflow --config <task-file>` 正式执行。Linux/POSIX wrapper 用
`sayukiclus script write` 生成。CLI 长参数主要用于一次性覆盖、smoke test、调
试和 wrapper 脚本内部调用。

## 开发说明

- [Plan](../Plan.md) 记录路线图和已完成事项。
- [AGENTS](../AGENTS.md) 记录实现约定。
- [Release Notes](releases/v0.4.0-alpha.1.md) 记录当前 prerelease。
- [gentor/genmer 设计草案](generator-design.zh.md) 记录当前和未来生成器边界。
- [热化学互操作设计草案](thermochemistry-interop.zh.md) 记录当前
  ORCA/Gaussian RRHO/qRRHO 回写路径和剩余 Shermo/free-energy 边界。
- [Shermo 对照](shermo-comparison.zh.md) 记录 dopamine 真实日志上的 Shermo
  2.6 数值比较和未实现项。
