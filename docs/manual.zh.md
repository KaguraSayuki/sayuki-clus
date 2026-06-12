# SayukiClus 手册

SayukiClus 是构象和团簇计算的工作流协调器。它不试图变成量子化学程序、力场引
擎或机器学习势运行时；它给这些程序提供一套可复现的操作系统：文件约定、项目
阶段、资源计划、scheduler 提交、结果收集、provenance 和最终构象集清理。

这份手册采用成熟科学软件手册的写法：先给出可运行的快速开始，再解释命令背后
的概念，然后介绍主要计算元素、工作流和参考页面。目标不只是告诉用户输入什么，
也解释每一层为什么存在，以及什么时候应该使用哪一层。

## 1. 快速开始

### 1.1. SayukiClus 用来做什么

SayukiClus 适合这样的任务：一个分子、团簇、host-guest 体系或生成的初始集合，
变成许多候选结构；这些结构交给外部程序计算；最终构象集经过筛选和排序。

实际循环是：

```text
input.xyz -> candidates -> frame jobs -> isomers.xyz -> cluster.xyz
```

生产项目循环是：

```text
project -> check -> plan -> run/submit -> collect -> retry if needed -> final
```

### 1.2. 安装

Release binary 面向没有 Rust 的 Linux 服务器：

```bash
gh auth login
scripts/install-release.sh latest --prefix ~/.local --force
sayukiclus --version
```

开发者可从源码构建：

```bash
cargo test
cargo run -- --help
```

### 1.3. 第一个生产项目

创建标准 Gaussian/ORCA 项目：

```bash
sayukiclus new molecule-job
cd molecule-job
cp /path/to/input.xyz input.xyz
```

生产前编辑原生程序输入：

```bash
$EDITOR templates/gaussian-pbe0-631gdp-dcm.gjf
$EDITOR templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp
```

检查和预览：

```bash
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

### 1.4. 快速粗筛项目

只需要第一轮 CREST/xTB 粗筛时，用 quick 模板：

```bash
sayukiclus new --quick quick-job
cd quick-job
cp /path/to/input.xyz input.xyz
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

这条路线停在 population-filtered xTB/CREST 构象集。它适合方法测试，也适合在昂
贵计算前缩小构象集合。

## 2. 设计理念

### 2.1. 分离科学层和工作流层

SayukiClus 把流程编排和科学模型定义分开，这是有意设计：

- SayukiClus 负责项目布局、阶段顺序、资源、scheduler 状态、逐帧执行、收集、
  metadata 和构象集过滤。
- 外部程序负责科学模型：方法、基组、SCF 细节、力场、ML 模型、溶剂模型和程序
  自身收敛行为。
- 原生输入保持原生。Gaussian route 放在 `.gjf`，ORCA block 放在 `.inp`，CREST
  3 输入放在 CREST TOML，过于程序专属的 xTB 设置放在 xcontrol 或 xTB 参数里。

因此 SayukiClus TOML 应该像任务编排，而不是每个后端手册的替代品。

### 2.2. 配置优先，生产命令优先

长期状态是项目目录和 TOML 文件。短生产命令操作这个状态：

| 命令 | 设计角色 |
| --- | --- |
| `new` | 从已知项目形状开始，而不是记长命令。 |
| `check` | 花队列时间前尽早失败。 |
| `status` | 显示有哪些阶段或失败 frame。 |
| `plan` | 把配置转换成可读 dry-run。 |
| `go` | plan 正确后运行本地阶段。 |
| `submit` | 把 scheduler 阶段交给 Slurm/PBS。 |
| `collect` | 外部队列任务结束后收集结果。 |
| `retry` | 只恢复失败 frame。 |
| `final` | 执行标准自由能收尾链。 |

`workflow`、`run`、`sample`、`isostat`、`thermo`、`project`、`stage`、
`doctor` 等低层命令仍然公开。它们是测试、wrapper、调试和自定义自动化使用的构
件。

### 2.3. 薄 adapter，而不是隐藏化学

后端 adapter 故意保持很薄。每个 adapter 都回答同一组操作问题：

1. 这个 frame 应该写什么输入文件？
2. 应该运行什么命令？
3. 应该收集什么输出几何？
4. 应该解析什么能量？
5. 什么算成功或失败？
6. 应该把什么 metadata 写进 XYZ comment？

这个共同生命周期让 xTB、ORCA、Gaussian、MOPAC、Open Babel、ASE 和 MAPLE 能
在同一套构象集流程中可预测地运行，而不假装这些科学方法可以互换。

## 3. 基本工作流元素

### 3.1. 项目、阶段和任务文件

生产项目有三层：

| 层 | 示例 | 含义 |
| --- | --- | --- |
| 项目索引 | `sayuki.project.toml` | 给阶段命名并指向任务文件。 |
| 阶段任务文件 | `01-gaussian-optfreq.toml` | 描述一次操作：source、输入、输出、资源、scheduler 行为。 |
| 原生后端输入 | `templates/gaussian-pbe0-631gdp-dcm.gjf` | 用后端自己的语言描述化学。 |

项目索引故意很小：

```toml
[stage.gaussian-optfreq]
order = 1
command = "workflow"
config = "01-gaussian-optfreq.toml"
scheduler = "slurm"
summary = "Gaussian optfreq for selected conformers"
```

阶段文件负责操作细节；原生模板负责方法细节。

### 3.2. 文件模型

SayukiClus 使用稳定文件名，方便串联和检查阶段：

| 文件 | 角色 |
| --- | --- |
| `input.xyz` | 采样或项目模板的单结构输入。 |
| `traj.xyz` | 逐帧 `run` 的候选结构。 |
| `sampled.xyz` | `sample` 收集出的结构。 |
| `isomers.xyz` | `run` 收集出的计算或优化构象集。 |
| `cluster.xyz` | `isostat` 得到的筛选、排序后的最终构象集。 |
| `.sayukiclus/` | 工作目录、日志、manifest、scheduler 状态和 frame status。 |

XYZ comment 携带 metadata，例如能量、source frame、热化学 key、标准态校正和采
样 provenance。comment line 是轻量数据层，让后续阶段不依赖数据库也能对齐
frame。

### 3.3. 资源

`[resources]` 表达用户意图：

```toml
[resources]
jobs = 8
cores_per_job = 4
max_queue_jobs = 16
memory_per_job = "8G"
walltime = "02:00:00"
```

不同后端有不同需求时覆盖默认值：

```toml
[resources.gaussian]
jobs = 2
cores_per_job = 8
memory_per_job = "24G"
walltime = "12:00:00"
```

SayukiClus 会把这层意图映射成本地并发、后端并行和 Slurm/PBS task 资源。如果
后端原生 key 与 `[resources]` 冲突，SayukiClus 会报错，而不是静默选择一个。

### 3.4. Scheduler 模型

Scheduler 脚本不是化学脚本。它准备队列任务并调用 `sayukiclus run-worker`；后
端 adapter 仍然负责创建输入文件、运行外部程序和解析输出。

这个设计让 resume、retry 和 collect 语义保持一致：

```text
submit -> scheduler array -> run-worker per frame -> status files -> collect
```

用户层面的结果很简单：提交 scheduler 阶段后，队列任务结束时运行 `collect`。如
果只有部分 frame 失败，运行 `retry`，然后再次 `collect`。

## 4. 计算元素

### 4.1. 候选结构生成

候选结构生成的目标是在昂贵化学计算前产生合理起始结构。

`generate gentor` 面向 torsion。它围绕用户给定或自动识别的 rotatable bond 旋
转，拒绝碰撞，并可用 distance fingerprint 去重。构象差异主要来自 torsion 时适
合它。

示例：

```bash
sayukiclus generate gentor \
  -i input.xyz \
  -o traj.xyz \
  --auto-torsions \
  --rotor-mode chemical \
  --count 24 \
  --seed 1 \
  --dedup-thresh 0.05 \
  --report gentor-report.txt
```

`generate genmer` 面向片段。它把刚性片段放入盒子或区域，应用 host/guest 和
pair-distance 约束，并用去重模式避免重复装配拓扑。

示例：

```bash
sayukiclus generate genmer \
  --fragment host.xyz \
  --fragment guest.xyz \
  --copies 1,4 \
  --fixed-fragment 1 \
  --box-size 12 \
  --count 50 \
  --seed 1 \
  -o traj.xyz \
  --report genmer-report.txt
```

这些生成器有意比 SMARTS/RDKit 级别的化学识别更轻。它们负责确定性种子准备，
不是完整化学感知。

### 4.2. 采样

采样从一个结构开始，让外部 sampler 生成构象集。CREST 是标准 sampler；ASE-MD
是用户自管 Python 采样脚本的桥。

采样和 `run` 的区别：

- `sample` 有一个输入结构和一个 sample 工作目录。
- `run` 有许多输入 frame，每个 frame 有自己的工作目录。

外部程序创建构象集时用采样。已有构象集、每个 frame 要优化或计算时用 `run`。

### 4.3. 逐帧计算

`run` 把 `traj.xyz` 变成许多独立 frame job。对每个 frame，SayukiClus 写
`input.xyz`，运行后端命令，解析状态和能量，并收集结果几何。

核心不变量是 frame 独立性。正是它让本地并行、Slurm/PBS array、resume、retry
和 append 成为可能。

### 4.4. Isostat 构象集过滤

`isostat` 是 CREGEN-like 构象集清理阶段。它读取 multi-frame XYZ，并用能量和
几何准则选择代表结构。它还可以应用能量窗口、RMSD、转动常数、拓扑、Boltzmann
权重、原子子集 RMSD、PCA 报告和 report 文件。

最重要的选择是 energy key。早期阶段常用 `E`；自由能阶段应使用 `G`：

```bash
sayukiclus isostat \
  -i outputs/isomers.final-free-energy.xyz \
  -o outputs/cluster.final-free-energy.xyz \
  --energy-key G \
  --report outputs/isostat.final-free-energy.txt
```

### 4.5. 热化学

`thermo` 把热化学 metadata 写回 XYZ comment。它支持第一版 ORCA/Gaussian
RRHO/qRRHO 子集、高等级单点 + 频率校正组合、外部表格导入和 Boltzmann ensemble
summary。

标准自由能设计是：

```text
Gaussian opt/freq geometry and correction
ORCA high-level single-point energy
thermo combine -> G labels
isostat --energy-key G
```

这不是完整 Shermo parity，而是支持范围内 ORCA/Gaussian 路线的实用写回路径。

## 5. 后端概念

### 5.1. xTB

xTB 是便宜优化和粗筛工具。adapter 运行 `xtb input.xyz --opt`，收集
`xtbopt.xyz`，解析 `TOTAL ENERGY`。

除非你的方法选择本来就认为半经验排序足够，否则 xTB 更适合作昂贵方法前的准备。

### 5.2. CREST

CREST 通过 `sample` 暴露，不是 `run` backend。它负责 conformer 或 rotamer 生
成；SayukiClus 负责 setup、收集和后续排序。

关键设计点是：CREST 创建构象集，SayukiClus 把这个构象集规范成后续阶段能读的
文件。

### 5.3. Gaussian 和 ORCA

Gaussian 和 ORCA 是标准生产量子化学后端。在标准路线中，Gaussian 提供 opt/freq
几何和频率校正，ORCA 提供高等级单点能。最终排序基于组合自由能。

科学方法细节放在 `.gjf` 和 `.inp` 模板；资源、路径、收集行为和 scheduler 设置
放在 SayukiClus TOML。

### 5.4. MOPAC 和 Open Babel

MOPAC 用于半经验兼容。Open Babel 用于格式转换、加氢、3D 生成和力场预优化。
它们是有用的准备或兼容工具，但不要和 Gaussian/ORCA 自由能路线混淆。

### 5.5. ASE 和 MAPLE

ASE 是桥：用户 Python 代码负责 calculator setup、模型加载和 device 选择。
SayukiClus 提供环境变量并收集结果。

MAPLE 是 CLI adapter，支持单点、优化和频率任务。TS、IRC、scan 和 NEB 不是
SayukiClus MAPLE backend 支持或计划支持的目标。

## 6. 生产工作流

### 6.1. 快速粗筛

```bash
sayukiclus new --quick quick-job
cd quick-job
cp /path/to/input.xyz input.xyz
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

预期输出：

```text
outputs/cluster.crest-pop5.xyz
```

解释：这是经过便宜模型评估的缩减构象集。它是好的筛选结果，也适合作更昂贵阶
段的输入。

### 6.2. 标准 Gaussian/ORCA 路线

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

预期输出：

```text
outputs/cluster.crest-pop5.xyz
outputs/isomers.gaussian-optfreq.xyz
outputs/isomers.orca-sp-final.xyz
outputs/isomers.final-free-energy.xyz
outputs/cluster.final-free-energy.xyz
```

解释：最终 cluster 按组合自由能标签排序，而不只是电子能。

### 6.3. 失败恢复

恢复循环来自 frame 独立模型：

```bash
sayukiclus status gaussian-optfreq
sayukiclus retry gaussian-optfreq
sayukiclus collect gaussian-optfreq
```

如果同一个 frame 反复失败，检查该 frame 的 `run.log` 和 frame 目录中生成的原生
输入文件。

## 7. 实用建议

- 大任务前总是运行 `check` 和 `plan`。
- 方法细节放在原生模板。
- 资源意图放在 `[resources]`。
- 使用 `status`、`retry` 和 `collect`，不要手动编辑 frame 目录。
- 只有在热化学标签已经写入或导入后，才把 `G` 当成最终自由能排序 key。
- 新 Gaussian/ORCA 模板大规模提交前，先跑一个 frame 测试。
- 重要计算应把生成的项目文件纳入版本控制。

## 8. 故障排查地图

| 现象 | 第一个命令 |
| --- | --- |
| 不确定会跑什么 | `sayukiclus plan <stage>` |
| 缺 executable 或路径错误 | `sayukiclus check` |
| scheduler 任务结束但没有输出 | `sayukiclus collect <stage>` |
| 有 frame 失败 | `sayukiclus status <stage>` |
| 需要重跑失败 frame | `sayukiclus retry <stage>` |
| 需要后端细节 | 读 `.sayukiclus/.../frame_XXXXXX/run.log` |

## 9. 参考页面

- [用户指南](user-guide.zh.md)
- [配置说明](config.zh.md)
- [后端说明](backends.zh.md)
- [CLI 参考](cli-reference.zh.md)
- [故障排查](troubleshooting.zh.md)
- [服务器验证](server-validation.zh.md)
- [打包与服务器安装](packaging.md)
