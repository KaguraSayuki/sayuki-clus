# SayukiClus 用户手册

本页是英文 Wiki 手册的中文翻译。英文页为主版本。版本化 canonical 手册在仓库中：

https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/manual.zh.md

SayukiClus 是构象和团簇计算的工作流协调器。它不替代 xTB、CREST、ORCA、
Gaussian、MOPAC、Open Babel、ASE、MAPLE 或 Shermo；它给这些程序提供可复现的
操作系统：项目阶段、稳定文件、资源计划、scheduler 提交、结果收集、provenance
标签和最终构象集清理。

## 1. 快速开始

安装 release binary：

```bash
gh auth login
scripts/install-release.sh latest --prefix ~/.local --force
sayukiclus --version
```

创建标准生产项目：

```bash
sayukiclus new molecule-job
cd molecule-job
cp /path/to/input.xyz input.xyz
sayukiclus check
sayukiclus status
sayukiclus plan crest
```

运行标准路线：

```bash
sayukiclus go crest
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
sayukiclus submit orca-final-sp
sayukiclus collect orca-final-sp
sayukiclus final --dry-run
sayukiclus final
```

快速 CREST/xTB 粗筛：

```bash
sayukiclus new --quick quick-job
cd quick-job
cp /path/to/input.xyz input.xyz
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

## 2. 设计理念

SayukiClus 把工作流编排和科学方法定义分开。这是最重要的设计选择。

SayukiClus 负责：

- 项目布局；
- 阶段顺序；
- 资源和 scheduler 状态；
- frame 执行；
- 收集和 retry；
- metadata 和 provenance；
- 构象集过滤。

外部程序负责：

- 方法和基组；
- SCF 和优化行为；
- 力场或 ML 模型；
- 溶剂模型和程序专属物理；
- 原生输入语法。

因此 Gaussian route 留在 `.gjf`，ORCA block 留在 `.inp`，CREST 3 设置留在
CREST TOML，而 SayukiClus TOML 描述流程如何运行。

## 3. 核心抽象

| 概念 | 含义 |
| --- | --- |
| Project | 包含输入、阶段文件、模板、日志和输出的目录。 |
| Stage | 一个命名步骤，例如 `crest`、`gaussian-optfreq` 或 `final`。 |
| Task file | 描述一次 SayukiClus 操作的 TOML 文件。 |
| Backend adapter | 准备文件、运行程序、解析能量并收集几何的薄包装层。 |
| Frame | multi-frame XYZ 中的一个结构。 |
| Provenance | 用于后续阶段对齐和排序的 XYZ comment metadata。 |

稳定文件：

| 文件 | 角色 |
| --- | --- |
| `input.xyz` | 采样或生成项目的单结构输入。 |
| `traj.xyz` | 逐帧计算的候选结构。 |
| `sampled.xyz` | 采样收集出的构象集。 |
| `isomers.xyz` | 优化或计算后的构象集。 |
| `cluster.xyz` | 最终过滤和排序后的构象集。 |
| `.sayukiclus/` | 工作目录、日志、manifest 和 scheduler 状态。 |

## 4. 主要功能如何工作

### 候选结构生成

`generate gentor` 准备 torsion-based 候选结构。它旋转指定或自动识别的键，拒绝碰
撞，并可用 distance fingerprint 去重。它有意比 SMARTS/RDKit 级别的化学识别更
轻，目标是确定性种子准备。

`generate genmer` 把刚性片段装配成团簇或 host-guest 起始结构。它使用放置区
域、pair-distance window、quota 和去重模式减少重复装配。

### 采样

`sample` 从一个结构开始，让 CREST 或 ASE-MD 脚本创建构象集。它不同于 `run`：
`run` 从已有 multi-frame XYZ 开始，并独立计算每个 frame。

### 逐帧计算

`run` 把 `traj.xyz` 拆成独立 frame 目录。每个 frame 都有 `input.xyz`、后端命令、
`run.log`、status 文件和可选能量。frame 独立性让本地并行、Slurm/PBS array、
resume、retry 和 append 成为可能。

### Isostat

`isostat` 是 CREGEN-like 清理步骤。它对 multi-frame XYZ 构象集聚类、筛选、排
序和报告。早期阶段通常按 `E` 排序；最终自由能阶段应在热化学标签存在后按 `G`
排序。

### 热化学

`thermo` 把热化学 metadata 写回 XYZ comment。标准设计是 Gaussian opt/freq 校
正 + ORCA 高等级单点能，然后 `thermo combine`，再最终 `isostat --energy-key G`。

## 5. 后端含义

| 后端 | 典型角色 |
| --- | --- |
| xTB | 便宜优化和粗筛。 |
| CREST | 通过 `sample` 进行 conformer/rotamer 采样。 |
| Gaussian | Opt/freq 几何和频率校正。 |
| ORCA | 高等级单点或 ORCA-only DFT 路线。 |
| MOPAC | 半经验兼容。 |
| Open Babel | 转换、加氢、3D 生成、力场预优化。 |
| ASE | 用户自管 Python calculator 或 MD bridge。 |
| MAPLE | CLI 单点、优化或频率检查。 |

MAPLE TS、IRC、scan 和 NEB 不是 SayukiClus backend 支持或计划支持的目标。

## 6. 标准工作流逻辑

标准路线是：

1. CREST/GFN2-xTB 采样和 population 清理。
2. 对选中构象做 Gaussian `Opt Freq`。
3. 在 Gaussian 几何上做 ORCA 高等级单点。
4. 用 `thermo combine` 把 Gaussian 频率校正加到 ORCA 能量上。
5. 最终用 `G` 做 `isostat`。

重要输出：

```text
outputs/cluster.crest-pop5.xyz
outputs/isomers.gaussian-optfreq.xyz
outputs/isomers.orca-sp-final.xyz
outputs/isomers.final-free-energy.xyz
outputs/cluster.final-free-energy.xyz
```

最终文件按组合自由能标签排序，不只是电子能。

## 7. 失败恢复

大任务前：

```bash
sayukiclus check
sayukiclus plan <stage>
```

队列任务后：

```bash
sayukiclus collect <stage>
sayukiclus status <stage>
```

失败 frame：

```bash
sayukiclus retry <stage>
sayukiclus collect <stage>
```

如果同一个 frame 反复失败，检查 `.sayukiclus/.../frame_XXXXXX/run.log` 和生成的
原生输入文件。
