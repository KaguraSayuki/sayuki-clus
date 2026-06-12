# 核心概念

SayukiClus 的科学范围刻意保持很小：它协调外部程序，而不是替代外部程序。本页解
释短生产命令背后的工作流模型。

相关页面：[快速开始](Quick-Start-zh)、[后端](Backends-zh)、[失败恢复](Failure-Recovery-zh)。

## 科学层和工作流层

外部程序负责科学模型：

- Gaussian 和 ORCA 负责方法、基组、SCF 行为、几何优化、频率计算和原生输入语
  法。
- CREST 负责构象或转子采样。
- xTB、MOPAC、Open Babel、ASE 和 MAPLE 负责各自的物理模型和输出约定。

SayukiClus 负责工作流层：

- 项目布局；
- 阶段顺序；
- 输入和输出路径；
- 资源和调度器状态；
- 帧执行和收集；
- 来源记录标签；
- 构象集过滤。

这个边界解释了为什么 Gaussian 的路线关键词留在 `.gjf`，ORCA 的输入块留在
`.inp`，CREST 设置留在 CREST TOML，而 SayukiClus TOML 描述阶段如何连接。

## 项目和阶段

项目是一个目录，包含输入文件、阶段任务文件、原生模板、日志和输出。

阶段是一个命名工作流步骤。常见阶段包括：

| 阶段 | 用途 |
| --- | --- |
| `crest` | CREST 采样和布居清理。 |
| `crest-xtb` | 快速模板的便宜粗筛。 |
| `gaussian-optfreq` | Gaussian 优化和频率计算。 |
| `orca-final-sp` | 在 Gaussian 几何上做 ORCA 高等级单点。 |
| `final` | 热化学组合和最终清理。 |

项目索引 `sayuki.project.toml` 给阶段命名，并指向对应任务文件。任务文件描述一
次 SayukiClus 操作，例如一个 `workflow` 阶段、采样阶段或最终 `isostat` 清理。

## 稳定文件

SayukiClus 使用少量稳定文件名，方便串联和审计阶段：

| 文件 | 角色 |
| --- | --- |
| `input.xyz` | 采样或逐帧目录中的规范单结构工作文件；用户任务输入可以是 `.xyz`、`.gjf` 或内联 ORCA `.inp`。 |
| `traj.xyz` | 逐帧计算的候选结构。 |
| `sampled.xyz` | 采样收集出的构象集。 |
| `isomers.xyz` | 优化或计算后的构象集。 |
| `cluster.xyz` | 过滤和排序后的代表构象集。 |
| `.sayukiclus/` | 工作目录、日志、清单、状态文件和调度器状态。 |

生产项目把输出放在 `outputs/` 下，方便检查和归档。

## 帧和来源记录

帧是多帧 XYZ 中的一个结构。SayukiClus 把帧独立性作为核心不变量：每个帧都可以
单独运行、重试、收集和检查。

XYZ 注释行携带来源记录。常见标签包括：

- 电子能或自由能键，例如 `E=` 和 `G=`；
- 用于跨阶段对齐的 `source_frame=...`；
- 标准态校正等热化学元数据；
- 采样或生成器元数据。

这层轻量元数据让后续阶段不依赖数据库也能对齐结构。

## 资源

用户资源意图从 `[resources]` 开始：

```toml
[resources]
jobs = 8
cores_per_job = 4
max_queue_jobs = 16
memory_per_job = "8G"
walltime = "02:00:00"
```

后端专属资源段覆盖全局默认值：

```toml
[resources.gaussian]
jobs = 2
cores_per_job = 8
memory_per_job = "24G"
walltime = "12:00:00"
```

SayukiClus 会把这层意图映射成本地并发、后端并行和 Slurm/PBS 资源。在调度器
池模式中，`jobs` 表示同一个分配内活动帧 worker 的数量，`cores_per_job` 表示
每个帧的 CPU 预算。如果后端原生键与 `[resources]` 冲突，SayukiClus 会报配置错
误，而不是静默选择一个。

## 命令层

生产命令短，是因为它们操作项目状态：

| 命令 | 角色 |
| --- | --- |
| `new` | 创建生产项目。 |
| `check` | 运行前验证项目或任务输入。 |
| `status` | 列出阶段或帧状态。 |
| `plan` | 打印预览计划。 |
| `go` | 运行本地阶段或单任务。 |
| `submit` | 提交调度器阶段。 |
| `collect` | 收集已完成的调度器任务。 |
| `stop` | 请求停止选定的运行中或等待中帧。 |
| `retry` | 重跑失败帧。 |
| `archive` | 把失败、已取消或失联的帧沙箱移动到归档目录。 |
| `clean` | 预览后删除选定的帧沙箱。 |
| `final` | 运行标准最终自由能清理链。 |

`workflow`、`run`、`sample`、`isostat`、`thermo`、`seed` / `generate`、
`project` 和 `stage` 等低层或构件命令仍然可用于调试、自定义自动化和测试。
