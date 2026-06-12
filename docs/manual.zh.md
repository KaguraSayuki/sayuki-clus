# SayukiClus 手册

这份手册是 SayukiClus 的用户入口。它先给出能直接运行的生产流程，再解释需要定
制时必须理解的概念和参考资料。

SayukiClus 不替代 xTB、CREST、ORCA、Gaussian、MOPAC、Open Babel、ASE、MAPLE
或 Shermo。它负责协调这些程序：准备逐帧工作目录、运行或提交任务、收集 XYZ 构
象集、写入 provenance 标签，并做 CREGEN-like 排序或热化学后处理。

## 1. 快速开始

在 Linux 服务器安装 release binary：

```bash
gh auth login
scripts/install-release.sh latest --prefix ~/.local --force
sayukiclus --version
```

创建标准 Gaussian/ORCA 生产项目：

```bash
sayukiclus new dopamine-job
cd dopamine-job
cp /path/to/input.xyz input.xyz
```

生产前先编辑原生程序输入模板：

```bash
$EDITOR templates/gaussian-pbe0-631gdp-dcm.gjf
$EDITOR templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp
```

花计算资源前先检查和预览：

```bash
sayukiclus check
sayukiclus status
sayukiclus plan crest
```

运行标准生产序列：

```bash
sayukiclus go crest
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
sayukiclus submit orca-final-sp
sayukiclus collect orca-final-sp
sayukiclus final --dry-run
sayukiclus final
```

只做快速 CREST/xTB 粗筛：

```bash
sayukiclus new --quick quick-job
cd quick-job
cp /path/to/input.xyz input.xyz
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

## 2. 核心概念

### 项目目录

生产项目就是一个普通目录。它包含输入分子、阶段任务文件、原生程序模板、工作
目录、日志和最终输出。整个目录可以作为一个可复现任务移动或归档。

标准项目有三层：

| 层级 | 文件或目录 | 作用 |
| --- | --- | --- |
| 项目索引 | `sayuki.project.toml` | 给每个阶段命名，并指向阶段任务文件。 |
| 阶段任务文件 | `00-*.toml`, `01-*.toml`, ... | SayukiClus 编排信息：输入、输出、资源、调度和后处理。 |
| 原生模板 | `templates/*` | 程序自己的化学输入，例如 CREST TOML、xTB xcontrol、Gaussian `.gjf`、ORCA `.inp`。 |

### 默认文件名

SayukiClus 保留了有用的 Molclus-like 名字：

| 文件 | 含义 |
| --- | --- |
| `input.xyz` | 采样或生成项目的单结构输入。 |
| `traj.xyz` | 逐帧优化的候选结构。 |
| `sampled.xyz` | 采样引擎收集出的结构。 |
| `isomers.xyz` | 逐帧优化或计算后的构象集。 |
| `cluster.xyz` | 最终排序和筛选后的构象集。 |
| `.sayukiclus/` | 工作目录、frame 日志、manifest、调度状态和中间文件。 |

### 生产命令

日常使用优先记这些命令：

| 命令 | 含义 |
| --- | --- |
| `new` | 创建生产项目。 |
| `check` | 对项目或任务文件做严格预检查。 |
| `status` | 列项目阶段，或查看某阶段失败 frame。 |
| `plan` | dry-run 预览阶段或任务文件。 |
| `go` | 运行本地阶段或任务文件。 |
| `submit` | 提交 scheduler 阶段。 |
| `collect` | scheduler 任务结束后收集阶段结果。 |
| `retry` | 只重跑某阶段失败 frame。 |
| `final` | 运行标准最终自由能清理链。 |

低层命令仍然保留，但主要用于开发、测试、wrapper 和自定义自动化：
`project`、`stage`、`workflow`、`doctor`、`init`、`recipe`、`script`、
`generate`、`run`、`sample`、`isostat`、`thermo`、`inspect`。

### 长期状态

不要把一长串 shell 命令当成生产任务的主记录。TOML 文件是长期状态，命令行参数
只适合临时覆盖。

## 3. 安装

Release binary 面向没有 Rust 的 Linux 服务器：

```bash
scripts/install-release.sh latest --prefix ~/.local --force
```

私有仓库需要先用 `gh` 或 `GH_TOKEN` 认证：

```bash
gh auth login
# 或
export GH_TOKEN=...
```

开发者可以从源码运行：

```bash
cargo test
cargo run -- --help
```

打包和安装细节见 [打包与服务器安装](packaging.md)。

## 4. 生产工作流

### 快速 CREST/xTB 粗筛

需要便宜的第一批构象，或想快速检查输入时用它。

```bash
sayukiclus new --quick quick-job
cd quick-job
cp /path/to/input.xyz input.xyz
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

主要输出：

```text
outputs/cluster.crest-pop5.xyz
```

这条路线不进入 Gaussian 或 ORCA。适合输入清理、方法试探和粗略 population 过滤。

### 标准 Gaussian/ORCA 路线

生产风格路线通常是：

1. CREST/GFN2-xTB 采样和 population 清理。
2. 对筛出的构象做 Gaussian `Opt Freq`。
3. 在 Gaussian 几何上做 ORCA 高等级单点。
4. 用 `thermo combine` 把 Gaussian 频率校正加到 ORCA 能量上。
5. 用 `G` 做最终 `isostat`。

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

重要输出：

```text
outputs/cluster.crest-pop5.xyz
outputs/isomers.gaussian-optfreq.xyz
outputs/isomers.orca-sp-final.xyz
outputs/isomers.final-free-energy.xyz
outputs/cluster.final-free-energy.xyz
```

### Scheduler 提交和失败恢复

只有配置为 Slurm 或 PBS 的阶段才用 `submit`。队列任务结束后运行 `collect`。

```bash
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
```

如果有失败 frame：

```bash
sayukiclus status gaussian-optfreq
sayukiclus retry gaussian-optfreq
sayukiclus collect gaussian-optfreq
```

`retry` 会根据失败列表追加 frame，并用 resume/append 补跑，不会重跑整个集合。

### 单任务文件模式

小型自定义任务可以只用一个 TOML：

```bash
sayukiclus init --template xtb
$EDITOR sayuki.toml
sayukiclus check --config sayuki.toml
sayukiclus plan sayuki.toml
sayukiclus go sayuki.toml
```

这个模式适合方法测试；多阶段生产链更适合用项目目录操作。

## 5. 配置

TOML 文件描述流程编排：路径、资源、调度、收集和后处理。后端已有成熟原生输入
格式时，详细化学设置应放回原生文件。

常见用户 section：

| Section | 回答的问题 |
| --- | --- |
| `[workflow]` | 这是什么阶段，最终写到哪里？ |
| `[resources]` | 要多少任务、核心、内存和队列槽位？ |
| `[scheduler]` | 本地跑，还是提交 Slurm/PBS？ |
| `[run]` | `traj.xyz` 中每个 frame 如何优化或计算？ |
| `[sample]` | 单个输入结构如何采样成多个结构？ |
| `[isostat]` | 构象集如何聚类、筛选、排序和报告？ |
| `[thermo]` | 如何把频率日志或外部表格转成热化学标签？ |
| 后端 section | 程序快捷设置和原生模板路径。 |

资源示例：

```toml
[resources]
jobs = 8
cores_per_job = 4
max_queue_jobs = 16
memory_per_job = "8G"
walltime = "02:00:00"

[resources.gaussian]
jobs = 2
cores_per_job = 8
memory_per_job = "24G"
walltime = "12:00:00"
```

`[resources]` 是默认资源意图。后端专属资源 section 会覆盖当前程序。后端原生资
源键仍然作为高级兼容控制存在，但新文档优先推荐可读的资源意图。

完整配置参考见 [配置说明](config.zh.md)。

## 6. 后端

| 需求 | 使用 |
| --- | --- |
| 便宜几何清理 | xTB |
| 成熟构象采样 | CREST through `sample` |
| 生产 DFT、频率或单点 | Gaussian 和 ORCA |
| 半经验 legacy 兼容 | MOPAC |
| 格式清理和力场预优化 | Open Babel |
| 用户自管 Python calculator | ASE bridge 或 ASE-MD |
| MAPLE CLI 单点、优化或频率检查 | MAPLE |

SayukiClus adapter 负责准备文件、构造命令、解析能量和收集结果。外部程序仍然负
责科学方法本身。

后端行为和边界见 [后端说明](backends.zh.md)。

## 7. 生成器

`generate gentor` 生成基于 torsion 的初始构象。已知转子时用显式 torsion；需要
第一版自动识别时用 `--auto-torsions --rotor-mode chemical`。

`generate genmer` 把刚性片段装配成团簇或 multimer 种子。它支持确定性随机放置、
固定 host 片段、host/guest 距离窗口、pair 约束、quota 和去重模式。

生成器不调用化学程序，只写候选 `traj.xyz`，供后续 `run` 或 `workflow` 阶段使用。

## 8. 热化学和自由能

`thermo` 提供第一版独立 RRHO/qRRHO 子集，面向 ORCA 和 Gaussian 日志。它可以：

- 把 `G=`、`H=`、`S=`、校正量、scale 和标准态标签写入 XYZ comment；
- 把高等级单点能与低等级频率校正组合；
- 导入外部 CSV/TSV 热化学表格；
- 输出 Boltzmann ensemble summary。

这不是完整 Shermo parity。当前适合支持范围内的 ORCA/Gaussian 回写和最终排序；
需要 Shermo 特有行为时应保留单独对照。

## 9. 故障排查

大任务前：

```bash
sayukiclus check
sayukiclus plan <stage>
```

队列阶段看起来不完整时：

```bash
sayukiclus status <stage>
sayukiclus collect <stage>
```

有失败 frame 时：

```bash
sayukiclus status <stage>
sayukiclus retry <stage>
```

后端报错时，到 `.sayukiclus/` 下对应 frame 目录看 `run.log`。常见错误和处理方式
见 [故障排查](troubleshooting.zh.md)。

## 10. 附录

- [配置说明](config.zh.md)：完整 TOML 参考和兼容说明。
- [CLI 参考](cli-reference.zh.md)：完整命令和选项表面。
- [后端说明](backends.zh.md)：adapter 行为和后端限制。
- [服务器验证](server-validation.zh.md)：无 Rust release 和真实服务器验证流程。
- [打包与服务器安装](packaging.md)：release archive 和 installer 细节。
- [MLFF Roadmap](mlff-roadmap.md)：ASE/MAPLE adapter 方向。
- [Molclus 差距对照](molclus-gap.zh.md)：当前 parity 和延期功能。
