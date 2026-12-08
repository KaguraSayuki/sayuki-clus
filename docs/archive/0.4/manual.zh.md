# SayukiClus 手册

> 本页写于 SayukiClus 0.4。1.0 取消了这里描述的项目文件、stage 和 `plan`、`submit`、`collect`、`final` 等命令；1.0 的用法见 [快速开始](../../quickstart.zh.md) 和 [任务参考](../../job-reference.zh.md)。本页关于 `isostat`、`gen`、`thermo` 的内容仍然有效。

SayukiClus 是构象和团簇计算的工作流协调器。它不试图变成量子化学程序、力场引
擎或机器学习势运行时；它给这些程序提供一套可复现的操作系统：文件约定、项目
阶段、资源计划、调度器提交、结果收集、来源记录和最终构象集清理。

这份手册采用成熟科学软件手册的写法：先给出可运行的快速开始，再解释命令背后
的概念，然后介绍主要计算元素、工作流和参考页面。目标不只是告诉用户输入什么，
也解释每一层为什么存在，以及什么时候应该使用哪一层。

## 1. 快速开始

### 1.1. SayukiClus 用来做什么

SayukiClus 适合这样的任务：一个分子、团簇、主客体体系或生成的初始集合，
变成许多候选结构；这些结构交给外部程序计算；最终构象集经过筛选和排序。

实际循环是：

```text
input.xyz -> 候选结构 -> 帧任务 -> isomers.xyz -> cluster.xyz
```

生产项目循环是：

```text
项目 -> 检查 -> 预览 -> 运行/提交 -> 收集 -> 必要时重试 -> 最终清理
```

### 1.2. 安装

发布的二进制包不需要 Rust。在 Linux 服务器或 Mac 上：

```bash
curl -fsSL https://raw.githubusercontent.com/KaguraSayuki/sayuki-clus/main/scripts/install-release.sh | sh -s -- latest --prefix ~/.local --force
sayukiclus --version
```

安装脚本会按机器选包（Linux x86_64 或 arm64，或 macOS），用发布页的 `SHA256SUMS` 校验，装到 `~/.local/bin`，不需要管理员权限，最后跑一遍简短的自检。Windows 上从发布页下载 `sayukiclus-x86_64-pc-windows-msvc.zip` 并解压；骁龙笔记本这类 Windows on Arm 电脑下载 `sayukiclus-aarch64-pc-windows-msvc.zip`。Windows 版用于在自己电脑上处理文件，例如 `isostat` 及其 HTML 报告、`generate`，以及对从服务器拷回来的日志跑 `thermo`；调用计算程序的命令是给 Linux 集群用的。

开发者可从源码构建：

```bash
cargo test
cargo run -- --help
```

### 1.3. 用菜单开始

不想记命令和配置文件时，用菜单。先用 Xftp 把 `.gjf`、`.xyz` 或 `.inp` 文件上传到服务器上的一个文件夹，最好把平时能跑通的提交脚本也放进去，然后在终端里输入：

```bash
cd my-molecule
sayukiclus
```

菜单是数字选项，输入编号后按回车；直接按回车就选方括号里的值。新建项目时它问四件事：

| 问题 | 怎么回答 |
| --- | --- |
| 计算路线 | 完整路线，或只做 CREST/xTB 的快速筛选。 |
| 电荷和自旋多重度 | `.gjf` 和 `.inp` 里已有，确认即可；`.xyz` 需要输入。 |
| 溶剂 | 从列表里选。 |
| 集群设置 | 从文件夹里带 `#SBATCH` 或 `#PBS` 的脚本读取队列、核数、内存、时间和 `module load`，读不到的再问。 |

集群设置保存在 `~/.sayukiclus/defaults.toml`，下一个分子不用再回答。这个文件可以直接发给同组的人。项目建在以分子命名的子文件夹里，原文件不动。

之后回到项目文件夹，再输入 `sayukiclus`，菜单会显示进度和下一步，按回车就执行：提交、收集结果、重算失败的结构。作业排队或运行时可以直接退出。结构失败时，菜单直接显示原因和该改什么；某个结构一直算不成时，可以用 **Continue with the structures that worked** 继续。全部完成后，用 Xftp 下载 `outputs/report.html`，双击打开查看结果。

菜单不是另一套流程。它调用的就是下面介绍的命令，设置也写进同一批 TOML 文件，所以随时可以改用命令或手动编辑。

菜单和所有命令的输出都是英文。菜单的 **Change settings** 可以改 Gaussian 和 ORCA 的方法与基组、采样温度和长度，以及上面问过的内容。完整路线的默认基组只适合 H 到 Ar，分子含更重的元素时菜单会提醒。

多结构文件也会出现在菜单里，从 Gaussian 步骤开始，不做 CREST 采样。**Generate structures** 可以生成这种文件：旋转一个分子的键，或把几个分子组装成团簇。

### 1.4. 第一个生产项目

创建标准 Gaussian/ORCA 项目：

```bash
sayukiclus new molecule-job
cd molecule-job
cp /path/to/molecule.gjf .
$EDITOR 00-crest-100c.toml   # 设置 [sample].input = "molecule.gjf"
```

第一个坐标文件可以是 XYZ 文件、标准 Gaussian/GaussView 的 `.gjf` 笛卡尔坐
标输入，或含内联 `* xyz charge multiplicity` 坐标块的 ORCA `.inp` 文件。交
互式 `check` 和 `plan` 也可以列出顶层候选坐标文件，并把选择写入任务文件的
`input` 字段。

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

`check` 不运行计算程序。它检查阶段之间的文件衔接，在 PATH 里查找各阶段要启动的
程序，并比较 `.gjf`/`.inp` 里的电荷和自旋与 CREST 模板、`[run]` 设置是否一致。
程序由 `setup` 或 `[scheduler].prelude` 在运行时加载时，登录节点上查不到只显示
`WARN`；没有这类设置时查不到程序是 `FAIL`。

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

### 1.5. 快速粗筛项目

只需要第一轮 CREST/xTB 粗筛时，用 quick 模板：

```bash
sayukiclus new --quick quick-job
cd quick-job
cp /path/to/molecule.gjf .
$EDITOR 00-crest-xtb.toml   # 设置 [sample].input = "molecule.gjf"
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

这条路线停在经过布居过滤的 xTB/CREST 构象集。它适合方法测试，也适合在昂贵计
算前缩小构象集合。

## 2. 设计理念

### 2.1. 分离科学层和工作流层

SayukiClus 把流程编排和科学模型定义分开，这是有意设计：

- SayukiClus 负责项目布局、阶段顺序、资源、调度器状态、逐帧执行、收集、
  元数据和构象集过滤。
- 外部程序负责科学模型：方法、基组、SCF 细节、力场、ML 模型、溶剂模型和程序
  自身收敛行为。
- 原生输入保持原生。Gaussian 的路线关键词放在 `.gjf`，ORCA 的输入块放在
  `.inp`，CREST 3 输入放在 CREST TOML，过于程序专属的 xTB 设置放在 xcontrol
  或 xTB 参数里。

因此 SayukiClus TOML 应该像任务编排，而不是每个后端手册的替代品。

### 2.2. 配置优先，生产命令优先

长期状态是项目目录和 TOML 文件。短生产命令操作这个状态：

| 命令 | 设计角色 |
| --- | --- |
| `new` | 从已知项目形状开始，而不是记长命令。 |
| `check` | 花队列时间前尽早失败。 |
| `status` | 显示阶段和帧状态。 |
| `plan` | 把配置转换成可读 dry-run。 |
| `go` | plan 正确后运行本地阶段。 |
| `submit` | 把调度器阶段交给 Slurm/PBS。 |
| `collect` | 外部队列任务结束后收集结果。 |
| `stop` | 请求停止选定的运行中或等待中帧。 |
| `failed` | 显示某个阶段中失败、已取消和失联的帧。 |
| `log` | 显示某个帧的后端日志路径和尾部内容。 |
| `retry` | 只恢复失败帧。 |
| `final` | 执行标准自由能收尾链。 |
| `isostat` | 在项目内外清理已有的多帧 XYZ。 |

`workflow`、`run`、`sample`、`thermo`、`project`、`stage`、`doctor` 等低层命令
仍然公开。它们是测试、wrapper、调试和自定义自动化使用的构件。

### 2.3. 薄适配器，而不是隐藏化学

后端适配器故意保持很薄。每个适配器都回答同一组操作问题：

1. 这个帧应该写什么输入文件？
2. 应该运行什么命令？
3. 应该收集什么输出几何？
4. 应该解析什么能量？
5. 什么算成功或失败？
6. 应该把什么元数据写进 XYZ 注释？

这个共同生命周期让 xTB、ORCA、Gaussian、MOPAC、Open Babel、ASE 和 MAPLE 能
在同一套构象集流程中可预测地运行，而不假装这些科学方法可以互换。

## 3. 基本工作流元素

### 3.1. 项目、阶段和任务文件

生产项目有三层：

| 层 | 示例 | 含义 |
| --- | --- | --- |
| 项目索引 | `sayuki.project.toml` | 给阶段命名并指向任务文件。 |
| 阶段任务文件 | `01-gaussian-optfreq.toml` | 描述一次操作：来源阶段、输入、输出、资源、调度器行为。 |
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
| `input.xyz` | 采样或逐帧目录中的规范单结构工作文件；用户任务输入可以是 `.xyz`、`.gjf` 或内联 ORCA `.inp`。 |
| `traj.xyz` | 逐帧 `run` 的候选结构。 |
| `sampled.xyz` | `sample` 收集出的结构。 |
| `isomers.xyz` | `run` 收集出的计算或优化构象集。 |
| `cluster.xyz` | `isostat` 得到的筛选、排序后的最终构象集。 |
| `.sayukiclus/` | 工作目录、日志、清单、调度器状态和帧状态。 |

XYZ 注释携带元数据，例如能量、来源帧、热化学键、标准态校正和采样来源记录。
注释行是轻量数据层，让后续阶段不依赖数据库也能对齐帧。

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

SayukiClus 会把这层意图映射成本地并发、后端并行和 Slurm/PBS 任务资源。如果
后端原生键与 `[resources]` 冲突，SayukiClus 会报错，而不是静默选择一个。

### 3.4. 调度器模型

调度器脚本不是化学脚本。它准备队列执行；后端适配器仍然负责创建输入文件、运
行外部程序和解析输出。

CREST 这类采样阶段不能拆成逐帧任务。`sayukiclus submit crest` 把整个阶段作为一个作业提交：脚本设置资源，然后在计算节点上运行 `sayukiclus go crest`。阶段需要配置 `[scheduler]`，否则 `submit` 会报错，而不是在当前机器上运行。作业自己写出阶段结果，作业结束后 `status` 就显示该阶段已完成。不需要 `collect crest`；运行它也只会读回作业的构象系综并重跑 `isostat`，不会再次启动 CREST。

这个设计让续跑、重试和收集语义保持一致：

```text
数组模式：submit -> 调度器数组作业 -> 每帧 run-worker -> 状态文件 -> collect
池模式：  submit -> 一个调度器分配 -> run-pool -> 帧 worker -> 状态文件 -> collect
```

数组模式是默认值，对应传统的“一个帧一个数组任务”模型。池模式只提交一个阶段
级 Slurm/PBS 任务，由 `sayukiclus run-pool` 在这个分配内决定下一步启动哪个帧。
共享集群排队繁忙时，这能避免每个 Gaussian 或 ORCA 帧都重新付一次排队成本。

核心隔离仍然是调度器的职责。Slurm/PBS 应通过正常的控制组或 CPU 集合机制分配
CPU；SayukiClus 只限制自己在这个分配内启动多少帧 worker，并把每个帧的 CPU 预
算传给后端适配器。

用户层面的结果很简单：提交调度器阶段后，队列任务结束时运行 `collect`。用
`status` 查看运行中、等待中、已取消、失联和失败帧。如果某个帧卡住，
`stop STAGE --frame N` 会给这个帧写入取消标记，不取消整个阶段；worker 默认每
30 秒低频检查一次这些标记，避免频繁访问共享文件系统。如果只有部分帧失败或被
取消，运行 `retry`，然后再次 `collect`。

## 4. 计算元素

### 4.1. 候选结构生成

候选结构生成的目标是在昂贵化学计算前产生合理起始结构。生成器不是能量模型，
也不优化结构。它们的任务是创建可复现的种子，且这些种子足够合理，可以交给
`run`、`sample` 或 `isostat`。

设计目标是“可控多样性”。好的生成器应该给出足够多不同结构来覆盖相关空间，但
又不能把明显碰撞或重复结构大量交给下一阶段。因此 SayukiClus 通过 `--seed` 保
持确定性，在 XYZ 注释中记录生成器元数据，并可写报告解释哪些候选被接受或拒
绝。

生成和优化被刻意分开。生成结构只是一个假设：它提示后续计算哪里可能存在有用
极小值或结合排列。它可以比较粗糙，但必须可复现、可检查，而且丢弃成本低。“这
个结构化学上是否合理”应交给 xTB、CREST、ORCA、Gaussian、MAPLE、ASE 或其他
后端；生成器只回答更窄的问题：“这个候选是否覆盖了有意义的起始结构空间，并
且没有违反最基本的几何规则？”

#### 4.1.1. `seed torsion`：扭转角种子

扭转种子命令（`seed torsion`）是 `generate gentor` 的生产友好写法，适合构象
差异主要来自扭转角的分子。它从一个受支持的坐标帧出发，围绕选择的中心键旋转
生成候选构象。输入可以是 XYZ 文件、Gaussian/GaussView 输入文件（`.gjf`），或
含内联 `* xyz charge multiplicity` 坐标块的 ORCA 输入文件（`.inp`）。

核心思想是可控扭转角网格，而不是完整构象搜索。用户看到的扭转角使用一基原子
编号，因为用户读写 XYZ 时也是这样；实现内部会在入口转换成零基索引，并在生成
器内部保持这个不变量。显式扭转角是化学含义已知时的权威输入。自动扭转角是轻
量键连图上的便利层，适合普通有机分子的快速初筛，也适合在更严肃的优化阶段前
准备初始种子。

算法过程：

1. 读取且只读取一个输入帧。
2. 从显式一基原子编号扭转角（`--torsion A-B-C-D`）和/或自动扭转角中解析输入。
3. 从几何推断轻量共价图。
4. 自动扭转角会跳过环键。RDKit 风格模式（`--rotor-mode rdkit-like`）还要求
   中心键两侧都有非氢原子延伸，用原生坐标图近似 RDKit 风格可旋转键端点过
   滤，不需要 Python。RDKit 严格模式（`--rotor-mode rdkit-strict`）保留端点规
   则，并用坐标图近似 RDKit strict 中的酰胺样 C(=O)-N/O/S 键、三卤甲基端帽
   和叔丁基端帽排除。化学转子模式（`--rotor-mode chemical`）还会跳过短中心
   键、酰基-杂原子 C(=O)-N/O/S 键、简单共轭桥、直接金属-配体中心键、金属配
   位供体邻近中心键、直接联芳基桥和第一版芳香边界键。
5. 从键连图选择旋转侧。显式扭转角中，中心键是 `B-C`，包含 `D` 的一
   侧被旋转。
6. 根据角度步长（`--angle-step`）和随机种子（`--seed`）确定性抽取角度格点。
7. 拒绝重复角度签名、近距离碰撞和可选的距离指纹重复。
8. 写出 `traj.xyz`，并记录生成器名、随机种子、扭转角、角度和转子模式。

生产任务建议把生成器设置放进任务文件。这样种子集合可复现，也方便以后直接把
同一个文件挂到项目阶段里：

```toml
[gentor]
input = "molecule.gjf"
output = "traj.xyz"
auto_torsions = true
rotor_mode = "chemical"
count = 24
seed = 1
angle_step = 60
collision_min_distance = 0.75
dedup_thresh = 0.05
report = "outputs/gentor-report.txt"
angle_table = "outputs/gentor-angles.tsv"
rotor_audit = "outputs/gentor-rotors.tsv"
```

```bash
sayukiclus seed torsion --config gentor.toml
```

如果希望得到 RDKit 风格的端点过滤，但不想在工作流里引入 Python 依赖，可以使
用 RDKit 风格模式（`rotor_mode = "rdkit-like"`）。如果希望更接近 RDKit strict
的可旋转键排除，可以使用 RDKit 严格模式（`rotor_mode = "rdkit-strict"`）。
RDKit 是 BSD-3-Clause 开源项目，但这里仍是 Rust 原生坐标图实现，不会把 RDKit、
SMARTS 匹配、隐式氢、形式电荷或芳香性引擎打包进 SayukiClus。

如果需要 RDKit 或 SMARTS 级转子识别，应把它作为外部准备步骤，然后把显式扭转
文件交给 SayukiClus：

```bash
python examples/rdkit_gentor_torsions.py molecule.sdf \
  --coordinate-input molecule.gjf \
  -o rdkit-torsions.txt
sayukiclus seed torsion -i molecule.gjf --torsion-file rdkit-torsions.txt
```

在服务器上跑大批量任务前，可以先检查 RDKit（化学信息学工具包）所在的 Python
环境：

```bash
sayukiclus doctor --no-plan --rdkit --rdkit-python /path/to/python --probe-executables
```

扭转文件使用一基 `A-B-C-D` 标签，和 `--torsion` 的原子编号一致。这样 release
二进制包仍然不依赖 RDKit，同时允许已安装 RDKit 的环境负责 SMARTS 匹配。提供
`--coordinate-input` 时，辅助脚本会从 SayukiClus 使用的 `.xyz`、Gaussian
`.gjf`/`.com` 或 ORCA 内联 `.inp` 输入中读取元素顺序，并在它和 RDKit 分子不
一致时提前停止。

报告是科学记录的一部分。它说明使用了哪些扭转角、尝试次数、多少候选因为碰撞
或重复距离指纹被拒绝，以及每个帧对应的角度组合。
可选角度表（TOML 中的 `angle_table`，或命令行的 `--angle-table`）会把已接受
帧的角度选择写成制表符分隔文件（TSV）。它适合做图、比较种子集合，或把确切
角度网格交给其他工具；它不是新的转子识别模式，也不会改变接受/拒绝规则。
对于自动扭转角，报告会先打印自动转子摘要（`auto_rotor_summary`）小节，列出
检查的候选中心键数量、接受数量、拒绝数量和各原因计数。随后，自动转子决策
（`auto_rotor_decisions`）小节会记录启发式检查过的每个候选中心键、它是否被
接受，以及没有被接受时的原因。若化学转子模式（`--rotor-mode chemical`）看
起来过严，或包含/排除规则移除了意外的键，应先看这里。
可选转子审计文件（TOML 中的 `rotor_audit`，或命令行的 `--rotor-audit`）会把
同一条自动决策流写成制表符分隔文件，包含中心键、元素对、是否接受、原因标签
和选出的扭转角。报告太长、需要用表格比较简单模式（`simple`）、RDKit 风格模
式（`rdkit-like`）、RDKit 严格模式（`rdkit-strict`）和化学模式（`chemical`）
时，优先使用这个审计文件；它只负责观察和导出，不会改变转子或候选帧的接受规
则。
如果自动识别拒绝了所有候选中心键，并且开启了报告选项（`--report`），命令会
先写出一个零帧诊断报告再失败。错误信息会汇总原因标签，例如“化学酰基-杂原子
键（`chemical-acyl-hetero-bond`）=1”，便于决定是补充显式扭转角、改用简单转
子模式，还是放宽包含/排除过滤规则。
启动大型后端任务前应先读报告。重复角度很多，通常表示请求数量超过了当前角度
网格能提供的唯一组合数。碰撞很多，说明所选扭转角会产生大量近距离接触，可能
需要显式扭转角、更少同时旋转的转子、更宽松的碰撞预过滤，或不同起始几何。距
离指纹重复很多，表示去重阈值在优化前折叠了很多候选；这对剪枝有用，但对柔性
体系可能过于激进。

距离指纹是优化前的重复预过滤，不是化学等价性的证明。它刻意保持便宜：移除明
显重复的几何，同时保留原子顺序，并把最终排序留给后续阶段。如果两个扭转状态
化学上重要但几何很接近，应降低 `--dedup-thresh` 或关闭它。

限制：`gentor` 有意比 SMARTS/RDKit 级别的化学识别更轻。它不能证明每个化学转
子都完全正确，也不知道某个角度是否能量合理。化学判断比启发式自动识别更重要
时，应使用显式扭转角。

#### 4.1.2. `seed assemble`：刚体片段装配

片段装配命令（`seed assemble`）是 `generate genmer` 的生产友好写法，面向团簇、
多聚体和主客体起始结构。它把每个片段当作刚体，用确定性的随机旋转和平移放置
多个副本。目标是创建物理上合理的装配种子，不是求解分子对接或优化结合。

概念模型是“刚体片段加几何语言”。片段保留自身内部坐标；SayukiClus 只决定各
副本如何相对放置。约束系统按从宽到窄的顺序分层：先去掉全局碰撞，再检查主客
体或片段对距离窗口，再应用配额，最后对已接受装配去重。这个顺序让失败尝试可
解释，也避免下游昂贵阶段收到明显违反用户声明几何的结构。

命名放置预设是进入这套几何语言的友好入口。团簇预设（`cluster`）会围绕当前
中心做球形团簇放置；主客体预设（`host-guest`）在没有显式固定主体时，把第一
个单拷贝片段作为固定主体，并为其他片段设置主体中心壳层和宽松接触限制；表面
预设（`surface`）使用同样的默认主体规则，再加上法向量为 `0,0,1` 的单侧平面，
只保留正侧客体。这些预设只填补尚未设置的选项；显式半径、中心、主体、距离、
轴向或平面设置始终优先。

算法过程：

1. 读取一个或多个单帧片段文件，可以是 XYZ、Gaussian/GaussView，或内联 ORCA 输入格式。
2. 按副本数（`--copies`）展开每种片段。
3. 用固定片段选项（`--fixed-fragment` 或 `--fixed-fragments`）固定主体、表面
   或骨架。
4. 从原点、显式放置中心（`--placement-center`）或固定主体的合并质心选择放置中心。
5. 用确定性随机刚体旋转和平移，把非固定片段放入盒子或球壳。
6. 用 `--min-distance` 拒绝全局片段间碰撞。
7. 应用可选主客体规则：最近原子距离窗口、质心壳层、显式区域中心、轴向过滤和
   平面侧过滤。
8. 应用可选片段对最近距离或质心距离窗口。
9. 应用可选区域占据要求和接收配额。
10. 用选择的指纹模式对已接受装配去重。
11. 写出 `traj.xyz`、来源记录标签、诊断信息、自适应提示和可选报告。

生产任务建议使用一个短配置文件，而不是复制很长的命令。主客体预设
（`host-guest`）默认固定第一个单拷贝片段，并给出合理的主体中心壳层；真正需
要调整的距离、半径和报告路径仍然清楚地留在任务文件里：

```toml
[genmer]
fragments = ["host.xyz", "guest.gjf"]
copies = [1, 4]
placement_preset = "host-guest"
box_size = 12.0
count = 50
seed = 1
output = "traj.xyz"
report = "outputs/genmer-report.txt"
dedup_audit = "outputs/genmer-duplicates.tsv"
assembly_table = "outputs/genmer-assemblies.tsv"
rejection_audit = "outputs/genmer-rejections.tsv"
```

```bash
sayukiclus seed assemble --config genmer-host-guest.toml
```

如果主体有多个已知等价口袋，建议把这些口袋写成显式区域，而不是把全部几何意
图藏进一个距离阈值里。片段标签（`fragment_labels`）和区域标签
（`host_guest_region_labels`）会告诉对称去重模式（`symmetry`）和形状去重模式
（`shape`）：某些客体类型或结合口袋在清理种子时可以视为等价。

```toml
[genmer]
fragments = ["host.xyz", "guest-a.xyz", "guest-b.xyz"]
copies = [1, 2, 2]
placement_preset = "host-guest"
fixed_fragment = 1
host_guest_regions = [
  "2.0,0.0,1.0:1.5-3.0",
  "-2.0,0.0,1.0:1.5-3.0",
]
host_guest_region_labels = ["1:pocket", "2:pocket"]
host_guest_region_requirements = ["site:pocket=1"]
fragment_labels = ["2:guest", "3:guest"]
dedup_mode = "symmetry"
count = 40
allow_partial = true
output = "traj.xyz"
report = "outputs/genmer-pocket-report.txt"
```

去重模式决定“同一个装配”是什么意思：

| 模式 | 含义 |
| --- | --- |
| `distance` | 全局排序所有原子-原子距离，适合作简单几何预过滤。 |
| `fragment` | 按片段类型对分组距离，避免多组分系统完全变成匿名距离列表。 |
| `centroid` | 比较片段质心拓扑；当刚体片段取向不应构成新种子时使用。 |
| `symmetry` | 按类型或标签分组片段副本的原子距离签名；用于忽略副本交换或用户声明的等价位点。 |
| `shape` | 按片段或位点标签以及元素对分组原子距离签名；用于忽略原子顺序和副本交换，同时保留杂原子位置差异。 |

形状去重模式（`shape`）是当前 Rust 可执行文件内置的最强片段装配去重模式。它仍
然是分组距离近似，不是化学图匹配器：元素对标签会影响指纹，但芳香性、形式电
荷、键级、隐式氢和完整 SMARTS 对称性不属于原生核心。

如果候选结构实际接近重复，但微小坐标差异让当前指纹没有拦住它，可以设置去重
量化步长（`dedup_quantize = 0.01`），或在命令行使用去重量化选项
（`--dedup-quantize 0.01`）。量化发生在所选去重模式已经完成分组之后，只会把
最终指纹距离按给定埃步长取整，不会改变片段分组模式（`fragment`）、质心拓扑
模式（`centroid`）、对称模式（`symmetry`）或形状模式（`shape`）各自代表的几
何含义。需要最大数值细节时保持关闭；只有明确希望重复预过滤更粗一些时，再使
用较小的埃级步长。

主客体区域控制是粗粒度几何约束。用户知道客体应该靠近某个口袋、离开主体核心、
位于壳层内、沿某个轴或位于近似平面一侧时，它们很有用。它们不是能量对接或最
终优化的替代品。

推荐从宽松约束和报告开始。如果碰撞拒绝占主导，增大盒子或壳层、降低副本数，
或放宽 `--min-distance`。如果主客体拒绝占主导，放宽原子距离或质心窗口，并确
认固定主体和选中客体正是你想要的对象。如果片段对窗口拒绝占主导，请检查请求
的片段对几何是否与全局放置区域兼容。如果重复拒绝占主导，当前去重模式或阈值
可能比物理上可区分的装配数量更严格。

严格约束拒绝太多尝试时，报告开头会先给出生成摘要（`generation_summary`）：
请求帧数、接受帧数、尝试次数、总拒绝次数、接受率、各类别拒绝计数和主导拒绝
类别。先看这里，就能判断当前主要受碰撞、主客体距离、片段对窗口、配额还是重
复过滤限制。因此才有允许部分输出（`--allow-partial`）：对于困难区域约束，非
空部分输出往往比丢掉所有已接受种子更有用。
当重复过滤拒绝候选结构时，报告会增加重复审计摘要（`dedup_duplicate_audit`）
和按已接受帧分组的重复匹配汇总（`duplicate_match_summary`），再给出有上限的
重复匹配明细（`duplicate_matches`）。汇总可以先判断是否某一个已接受种子吸收
了大多数重复尝试；明细行会写出被拒绝的尝试编号、最近的已接受帧、指纹 RMS 差
异、当前阈值、去重模式和指纹长度。如果 RMS 差异只是略低于阈值，应放宽去重
阈值（`dedup_thresh`）；如果这些重复项在化学上明显不同但当前指纹分不出来，
应改用更具体的模式，例如片段分组模式（`fragment`）、对称模式（`symmetry`）
或形状模式（`shape`）。
如果重复项的 RMS 差异只是因为微小放置噪声而略高于阈值，可保持模式和阈值不
变，加入去重量化步长（`dedup_quantize`），让最终指纹距离在比较前先取整。报
告和生成的 XYZ 注释都会记录所选量化步长，便于追溯。
如果严格约束拒绝了所有尝试，并且开启了报告选项（`--report`），片段装配命令
仍会先写出诊断报告再失败。用户可以直接在报告中查看同样的计数和自适应提示，
不用翻临时工作目录。
对于大型严格任务，可在 TOML 中加入重复审计文件
（`dedup_audit = "outputs/genmer-duplicates.tsv"`），或在命令行使用重复审计选项
（`--dedup-audit outputs/genmer-duplicates.tsv`）。普通报告仍只保留前若干示例，
而制表符分隔文件会记录每一次重复匹配：尝试编号、匹配到的已接受帧、RMS 差异、
阈值、去重模式和指纹长度。需要绘制拒绝行为、比较多个阈值，或确认某个已接受
种子是否吸收了大量近似重复尝试时，应使用这个审计文件。
如果后续脚本需要紧凑的已接受帧台账，可加入接受装配表路径
（`assembly_table = "outputs/genmer-assemblies.tsv"`），或在命令行使用接受装配
表选项（`--assembly-table outputs/genmer-assemblies.tsv`）。该表包含帧编号、
尝试编号和原子数三列（`frame`、`attempt`、`atom_count`），帧编号与输出的
`traj.xyz` 一样从 1 开始；非空部分输出或零接受帧的诊断失败也会写出同样表头。
同一个接受尝试编号也会写入每帧 XYZ 注释（`genmer_attempt=<N>`），因此即使只
从 `traj.xyz` 里复制出单个结构，也能保留生成它的尝试来源。
如果需要完整的逐尝试拒绝轨迹，可加入拒绝审计文件
（`rejection_audit = "outputs/genmer-rejections.tsv"`），或在命令行使用拒绝审计
选项（`--rejection-audit outputs/genmer-rejections.tsv`）。该表包含尝试编号、
拒绝类别、拒绝原因和细节四列（`attempt`、`category`、`reason`、`detail`）。
拒绝类别对应报告中的计数；拒绝原因记录第一个拒绝候选结构的过滤器，例如主客
体最大距离（`host_guest_max_distance`）、片段对距离窗口
（`pair_distance_window`）、接受配额（`acceptance_quota`）或距离指纹重复
（`distance_fingerprint`）。

限制：片段装配命令（`genmer`）不做完整图同构去重、完整片段对称性感知或能量
排序。原生形状模式（`shape`）已经覆盖许多实用的原子顺序和副本交换场景；完整
SMARTS/RDKit 风格图语义和更丰富的区域语言仍属于可选未来工作。

### 4.2. 采样

采样从一个结构开始，让外部采样器生成构象集。CREST 是标准采样器；ASE-MD
是用户自管 Python 采样脚本的桥。

采样和 `run` 的区别：

- `sample` 有一个输入结构和一个采样工作目录。
- `run` 有许多输入帧，每个帧有自己的工作目录。

外部程序创建构象集时用采样。已有构象集、每个帧要优化或计算时用 `run`。

### 4.3. 逐帧计算

`run` 把 `traj.xyz` 变成许多独立帧任务。对每个帧，SayukiClus 写
`input.xyz`，运行后端命令，解析状态和能量，并收集结果几何。

核心不变量是帧独立性。正是它让本地并行、Slurm/PBS 数组作业、续跑、重试和追
加收集成为可能。

### 4.4. Isostat 构象集过滤

构象集清理命令（`isostat`）是类似 CREGEN 的构象集清理阶段。它不优化结构，也
不计算能量。它读取已经带有能量或热化学标签的多帧 XYZ，然后选择更小的代表结
构集合。

设计目标是“可追踪的压缩”。大型构象集应该变成排序、过滤后的集合，同时保留为什
么保留、合并或移除帧的解释。因此严肃任务应写报告。

关键设计选择是把能量测试和几何测试结合起来。只看能量会把能量相近但几何不同
的构象合并；只看几何又会保留许多高能或冗余结构。因此 SayukiClus 先按能量排
序，用每个簇中遇到的最低能成员作为代表，并且只有当另一个帧的能量差和结构指
纹都足够接近时才合并。可选 RMSD、转动常数、拓扑和玻尔兹曼过滤，则在工作流
需要时提供更严格的层次。

默认结构指纹是按元素对分组、组内排序的原子间距离列表。它很快，对平移、旋转
和原子编号都不敏感，并且能区分元素位置不同的结构（例如 Au2Ag2 同位异构体）。
它看不出镜像，也不是完整图同构；优化可能解离或重排时应使用拓扑过滤。

RMSD 是置换不变的：除最佳叠合外，还会在化学等价原子之间做最优匹配。等价原子由
键连图的颜色细化得到，同类原子用匈牙利算法指派，相同分子片段也可以整体互换。
因此甲基转动 120 度、链首尾对调、团簇中相同分子交换位置，都不再被算作不同结
构。这里只使用真旋转，所以 `fast` 模式下镜像构象的 RMSD 不为零。

两种模式的重复判据不同：

| 模式 | 判为重复的条件 | 默认阈值 |
| --- | --- | --- |
| `fast` | 能量差与指纹差都小于阈值，再叠加已启用的 RMSD 和转动常数测试，全部通过才合并。 | 能量 0.25 kcal/mol，几何 0.1 Angstrom，RMSD 和转动常数关闭。 |
| `cregen` | 能量差小于阈值，且 RMSD（含镜像）小于 `rthr`；或 RMSD 小于 2 倍 `rthr` 且转动常数相对差小于 0.5 倍 `bthr`。 | 电子能 0.05、自由能 0.25 kcal/mol，RMSD 0.125 Angstrom，转动常数 0.01。 |

`cregen` 的判据和默认值取自 CREST 的 CREGEN，但转动常数比较没有它的各向异性修
正，`--geom-thresh` 也不起作用。自由能的默认阈值保持 0.25，因为低频模式会给 `G`
带来额外噪声，同一结构重复优化的差异可能超过 0.05 kcal/mol。

默认聚类逻辑：

1. 读取所有帧并解析能量键。默认键按帧解析，优先使用已有热化学标签，例如 `G`。
   同一文件混有自由能和电子能时命令报错，需要用 `--energy-key` 选定一种。指定
   `G` 后，只有 `Energy =` 或纯数字注释的帧同样报错，不会被当成自由能。
2. 按能量排序帧。
3. 可选移除推断键拓扑与参考图不同的帧。未给参考结构时，参考图是帧数最多的键连
   图，帧数相同时取能量较低者。
4. 可选移除超过能量窗口（`--energy-window`）的帧。窗口从通过拓扑过滤的最低能帧
   算起，所以低能的重排结构不会把正常构象挤出窗口。所有帧都被移除时命令报错，
   不写空文件。
5. 为每个剩余帧构建距离指纹；设置 `--subrmsd-atoms` 时，指纹、RMSD 和转动常数
   都只用选中原子。
6. 按所选模式的判据，把每个帧与已有代表结构比较。
7. 计算镜像简并度，并在指定温度下计算玻尔兹曼权重。
8. 可选用 `--boltzmann-thresh` 或 `--cumulative-population` 筛选，或只保留前 N
   个簇（`--top N`）。权重只计算一次，筛选后不重新归一化，同一个簇无论用哪个选
   项保留，报告的权重都相同。`retained_population` 给出保留簇的总布居。
9. 可选计算仅用于报告的主成分分析或二面角主成分分析/聚类标签。

簇的代表结构是按能量排序后第一个进入该簇的帧，因此是该簇中遇到的最低能成员。
报告仍会列出成员。

玻尔兹曼权重包含镜像简并度 `g`，即权重正比于 `g * exp(-E/RT)`。不能与自身镜像重
合的手性构象对应两个能量相同的势阱，带镜面或对称中心的构象只对应一个。正丁烷
是典型例子：一个 anti 势阱，两个 gauche 势阱。如果镜像伙伴已经是单独的簇，两者
都取 `g = 1`，所以结果不依赖是否采到了两个镜像。手性分子的所有构象都是 `g = 2`，
这个公共因子会抵消。设置 `--subrmsd-atoms` 时不计算简并度，也可用
`--mirror-degeneracy off` 关闭。转动对称数不在这里处理，热化学阶段会从每帧的频率日志读取。

权重使用的温度必须与能量一致。自由能帧带有 `T` 标签时，未指定 `-T` 会采用该温
度；显式 `-T` 与之不同，或各帧 `T` 不一致时，命令报错。

布居筛选有两种。`--boltzmann-thresh` 是单个构象的权重下限，它依赖构象总数：柔性
分子的布居分散在许多构象上，可能全部低于阈值，此时命令报错。
`--cumulative-population` 按能量从低到高保留，直到累计布居达到目标，更适合粗筛。
用低水平能量筛选时要留足余量：GFN2 这类方法的构象能误差可达 2 kcal/mol 量级，
而 373 K 下 5% 权重对应的能量差上限只有 2.2 kcal/mol，真实最低构象很容易被删掉。

不同阈值的含义不同，不能当作一个数字来调。`--energy-thresh` 是相对于当前簇代
表结构的 kcal/mol 容差。`--geom-thresh` 是距离指纹的最大差值，单位 Angstrom。
`--rmsd-thresh` 是考虑原子置换后的坐标测试。`--rot-thresh` 比较转动常数。`fast`
模式下常见的调试顺序是：如果合并太多，降低几何阈值或加入 RMSD；如果合并太
少，先放宽几何阈值，再检查能量阈值是否把结构相同的帧分开了。

`cluster.xyz`、报告、`--json` 和 `--html` 里的每个代表结构，都带有它到能量阈值以
内最近的另一个簇的距离：`DGmin` 按指纹，有 RMSD 阈值时还有 `RMSDmin`，有转动常数
阈值时还有 `DRmin`。这些簇正是去重判断时和它比较过的，所以这些数字就是两者没有合
并的余量。能量阈值以内没有其他簇的簇不带这些数字，因为无论几何阈值怎么设都不会把
它合并。`RMSDmin` 只在小于两倍 RMSD 阈值时给出：超过这个范围，两个结构显然不同，
而要求出准确值几乎得对每一对都做一次旋转搜索。选阈值更适合用阈值扫描。

运行时间随帧数乘以一个能量阈值以内的帧数增长。98 个原子的烷烃，一万个构象分布在
6 kcal/mol 以内，两种模式在单核上都约 8 秒；`fast` 模式加上 RMSD 和转动常数阈值
约 14 秒。由许多相同碎片组成的团簇（例如 (H2O)33）最慢，因为每一类等价原子要整体
做指派：每次比较最多约 20 毫秒，到时就用已经找到的最好叠合。这个上限只可能漏掉重
复结构，不会把两个不同的结构合并。

能量默认按 Hartree 读取。注释写明单位时以注释为准，例如 `E = -734.2 kcal/mol`
或 `E=-31.8 eV`。没有写单位的文件用 `--energy-unit`（`[isostat].energy_unit`）
指定。扩展 XYZ（注释含 `Properties=`）必须指定：ASE 写的是 eV，但文件本身不说
明，当成 Hartree 读会把能量差放大约 27 倍，能量窗口会直接删掉这些结构。

可识别的注释包括 `KEY=value`、`Energy = value a.u.`、xTB 的 `energy: value`、
CREST 的纯数字、CREST rotamer 文件的 `能量 权重 !来源`，以及 ORCA 的
`Coordinates from ORCA-job NAME E value`。其他标签用 `--energy-key` 指定。

最重要的选择是能量键。早期阶段常用 `E`；自由能阶段应使用 `G`：

```bash
sayukiclus isostat \
  -i outputs/isomers.final-free-energy.xyz \
  -o outputs/cluster.final-free-energy.xyz \
  --energy-key G \
  --report outputs/isostat.final-free-energy.txt
```

常用模式：

```bash
# 便宜阶段后的类似 CREGEN 清理。
sayukiclus isostat \
  -i isomers.xtb.xyz \
  -o cluster.xtb.xyz \
  --mode cregen \
  --energy-key E \
  --energy-window 6.0 \
  --rmsd-thresh 0.25 \
  --report isostat.xtb.txt

# 热化学标签写入后的最终自由能排序。
sayukiclus isostat \
  -i outputs/isomers.final-free-energy.xyz \
  -o outputs/cluster.final-free-energy.xyz \
  --energy-key G \
  --report outputs/isostat.final-free-energy.txt

# 表面或受约束体系：只让选中原子定义重复几何。
sayukiclus isostat \
  -i isomers.xyz \
  -o cluster.xyz \
  --subrmsd-atoms 5-28 \
  --rmsd-thresh 0.25 \
  --report isostat.subset.txt
```

主成分分析和二面角聚类是诊断工具。它们帮助描述构象集多样性和扭转家族，但不
替代聚类准则或热化学判断。`--kmeans` 在完整的 sin/cos 特征空间中分组，不受
`--pca-components` 影响。

报告是审计过滤决策的最佳入口。开头记录输入/输出路径、帧数、选择的能量键、阈
值、拓扑模式和可选布居过滤。簇部分列出每个代表结构、来源帧、成员帧、成员能
量、镜像简并度、玻尔兹曼权重以及可选主成分/二面角标签。最终自由能工作流中，来源记录部分
还会显示观察到哪些热化学标签，帮助确认实际使用的是 `G`，而不是较低级别的电
子能。

#### 4.4.1. 结果文件、阈值扫描和 HTML 报告

结果通常在没有显示器的服务器上产生，所以 `isostat` 可以写出能就地使用或拷回本
地的文件。这些文件都不改变聚类，`--report` 和 stdout 表格的格式也保持不变。

```bash
sayukiclus isostat \
  -i isomers.xtb.xyz \
  -o cluster.xtb.xyz \
  --energy-key E \
  --json isostat.xtb.json \
  --tsv isostat.xtb.tsv \
  --html isostat.xtb.html \
  --extract-clusters 1-3 \
  --extract-output cluster.xtb-members.xyz
```

`--json` 写出完整结果：簇、成员帧、能量、权重、阈值和来源信息。文件带
`schema_version`，字段名包含单位。`--tsv` 每个成员帧一行，开头是若干 `#` 行。
两者的编号都与 `cluster.xyz` 一致：簇从 1 开始，按所有过滤之后的能量顺序编号；
帧是输入文件中从 1 开始的位置。簇的第一个成员就是代表结构。每个成员还给出到代
表结构的最佳叠合 RMSD；`cregen` 模式下，`mirror_match` 标记只以镜像形式匹配的
成员。

`--sweep` 回答“到底是哪个阈值在起作用”。它在能量、指纹和 RMSD 阈值网格上统计
簇数，网格总是包含本次运行自己的取值，并为每个阈值打印一行结论：

```text
Threshold sweep: 125 grid point(s), counted before --top and population filters
Current thresholds: 190 cluster(s)
  energy   0.05:190 0.1:190 [0.25:190] 0.5:190 1:190 (kcal/mol)
           plateau: 190 clusters over 0.05 to 1 kcal/mol; no effect at the current thresholds; changes the count on 10 of 25 grid lines
  geometry 0.025:1752 0.05:779 [0.1:190] 0.2:186 0.4:186 (Angstrom)
           plateau: 186 clusters over 0.2 to 0.4 Angstrom; changes the count at the current thresholds and on 25 of 25 grid lines
```

方括号标出当前取值。平台区越长，说明这个阈值在那里已经不起作用，取其中任何值
都稳健。如果当前值旁边就有突变，说明结果依赖这个数字。一条 grid line 是固定另
外两个阈值、只改变一个阈值得到的一行网格点，所以 “10 of 25” 表示这个阈值在整
个网格上有多常起作用。

每个网格点都走真实运行的同一段判定代码，用相同阈值实际运行会得到相同的簇数。
扫描使用本次运行的构象集：能量窗口和拓扑过滤保持开启，`--top` 和布居过滤不参
与，因为它们会从外部限制簇数。`cregen` 模式不使用指纹阈值，所以不扫描这个轴。
转动常数阈值固定为本次运行的值。平台区指簇数相同，其中仍可能有帧换到别的簇。

`--extract-clusters` 把选定簇的代表结构和成员写进一个 XYZ，供外部查看器比较。成
员通过真旋转和平移叠合到代表结构上；设置了 `--subrmsd-atoms` 时只用这些原子拟
合。原子顺序和附加列不变，代表结构保留自身坐标。comment 记录 `cluster`、
`role`、`source_frame`、能量标签和 `RMSD_rep`，所以文件还能再交给 `isostat`。
镜像匹配的成员在这个文件里不会被翻转，否则会改变该帧的手性；它保留最佳的真旋
转叠合，并带 `mirror_match = true`。需要原始坐标时使用 `--extract-align off`。

`--html` 写出一个报告文件，不需要服务器、网络或 CDN。其中包含能量与布居图、按
能量排序的簇表、每个代表结构与成员的 3D 叠合、扫描结果和运行详情。拖动可以旋
转，滚轮可以缩放，选中成员可以高亮。页面是只读的，安全策略会阻止一切网络访
问。页面里的每个数值都来自 `--json` 写出的同一份文档，叠合位置也由 SayukiClus
计算，浏览器只负责显示，所以页面不可能与 `cluster.xyz` 不一致。

`--html` 会自动开启扫描，因为页面有对应的部分；构象集很大时可用 `--no-sweep`
跳过。为了控制文件大小，叠合中每个簇最多放 `--html-max-members` 个成员，按
RMSD 均匀选取并包含最远的成员，页面会写明实际显示的数量。特别大的报告会先减
少成员，再去掉高能量簇的 3D 数据。图表显示前 120 个簇，簇表列出全部。成员表和
`--extract-clusters` 始终覆盖所有成员。

限制：拓扑过滤基于推断键连图和共价半径；特殊配位、拉长键和反
应性结构需要谨慎选择 `--topology-scale` 和 `--topology-reference`。等价原子来自
颜色细化，比完整图同构轻量，也不含立体化学信息，所以置换不变 RMSD 是局部搜索
的结果，是真实最小值的上界。只有能量模型可靠到可解释布居时，才应使用玻尔兹曼
过滤。

### 4.5. 热化学

热化学命令（`thermo`）把热化学元数据写回 XYZ 注释。它支持第一版
ORCA/Gaussian RRHO/qRRHO 子集、高等级单点加频率校正组合、外部表格导入和玻尔
兹曼构象集摘要。

标准自由能设计是：

```text
Gaussian opt/freq geometry and correction
ORCA high-level single-point energy
thermo combine -> G 标签
isostat --energy-key G
```

这不是完整 Shermo 对齐，而是支持范围内 ORCA/Gaussian 路线的实用写回路径。

## 5. 后端概念

### 5.1. xTB

xTB 是便宜优化和粗筛工具。适配器运行 `xtb input.xyz --opt`，收集
`xtbopt.xyz`，解析 `TOTAL ENERGY`。

除非你的方法选择本来就认为半经验排序足够，否则 xTB 更适合作昂贵方法前的准备。

当前 preliminary g-xTB 可通过同一 adapter 做气相精修与重排序：

```bash
sayukiclus recipe write gxtb-refine
$EDITOR gxtb-refine.toml
sayukiclus doctor --config gxtb-refine.toml --strict --probe-executables
sayukiclus workflow --config gxtb-refine.toml --dry-run
sayukiclus workflow --config gxtb-refine.toml
```

任务文件使用 `[xtb].method = "gxtb"`，并需要把 `[xtb].bin` 指向官方
g-xTB-enabled xTB build。上游 solvation 仍属 preliminary，因此 SayukiClus 会拒绝
该 method 的结构化溶剂设置。闭壳层不会写 `--uhf 0`；成功结果 comment 带
`method=gxtb`；resume 还要求旧 frame 的完整命令与当前命令一致，避免混合 GFN
和 g-xTB。现阶段仍建议 CREST/GFN 负责生成构象集，g-xTB 负责气相精修，然后再
进入 ORCA/Gaussian 生产阶段。

### 5.2. CREST

CREST 通过 `sample` 暴露，不是 `run` 后端。它负责构象或转子生成；SayukiClus
负责准备、收集和后续排序。

关键设计点是：CREST 创建构象集，SayukiClus 把这个构象集规范成后续阶段能读的
文件。

CREST 的总 CPU 预算通过 `[resources.crest].cores_per_job` 或 `--threads` 传成
`-T`。如果要指定 MTD 条数，在 `[crest]` 写 `mtd_routes`，SayukiClus 会给 CREST
传 `-nmtd <routes>`。如果还写了 `threads_per_route`，SayukiClus 会按
`mtd_routes * threads_per_route` 校验或推导总 `-T`。CREST 没有独立的“每条 MTD
几线程”公开参数，所以这里控制的是总线程预算，不是严格的每条 route 绑核。

### 5.3. Gaussian 和 ORCA

Gaussian 和 ORCA 是标准生产量子化学后端。在标准路线中，Gaussian 提供 opt/freq
几何和频率校正，ORCA 提供高等级单点能。最终排序基于组合自由能。

科学方法细节放在 `.gjf` 和 `.inp` 模板；资源、路径、收集行为和调度器设置
放在 SayukiClus TOML。

### 5.4. MOPAC 和 Open Babel

MOPAC 用于半经验兼容。Open Babel 用于格式转换、加氢、3D 生成和力场预优化。
它们是有用的准备或兼容工具，但不要和 Gaussian/ORCA 自由能路线混淆。

### 5.5. ASE 和 MAPLE

ASE 是桥：用户 Python 代码负责计算器准备、模型加载和设备选择。
SayukiClus 提供环境变量并收集结果。

MAPLE 是命令行适配器，支持单点、优化和频率任务。过渡态搜索、IRC、扫描和 NEB
不是 SayukiClus MAPLE 后端支持或计划支持的目标。

## 6. 生产工作流

### 6.1. 快速粗筛

```bash
sayukiclus new --quick quick-job
cd quick-job
cp /path/to/molecule.gjf .
$EDITOR tasks/quick.toml       # 设置 input = "molecule.gjf"
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

预期输出：

```text
outputs/cluster.crest-screened.xyz
```

解释：这是经过便宜模型评估的缩减构象集。它是好的筛选结果，也适合作更昂贵阶
段的输入。

### 6.2. 标准 Gaussian/ORCA 路线

```bash
sayukiclus new molecule-job
cd molecule-job
cp /path/to/molecule.gjf .
$EDITOR stages/00-crest.toml   # 设置 input = "molecule.gjf"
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
outputs/cluster.crest-screened.xyz
outputs/isomers.gaussian-optfreq.xyz
outputs/isomers.orca-sp-final.xyz
outputs/isomers.final-free-energy.xyz
outputs/cluster.final-free-energy.xyz
```

解释：最终簇按组合自由能标签排序，而不只是电子能。

### 6.3. 失败恢复

恢复循环来自帧独立模型：

```bash
sayukiclus status
sayukiclus status gaussian-optfreq
sayukiclus failed gaussian-optfreq
sayukiclus log gaussian-optfreq 12
sayukiclus retry gaussian-optfreq
sayukiclus collect gaussian-optfreq
```

项目级 `status` 视图是长时间服务器流程的操作总览。它把三个原本分散的层次连在
一起：来自 `sayuki.project.toml` 的阶段清单、来自 `scheduler.json` 的调度器
提交信息，以及来自 `manifest.json` 和 `status.json` 的逐帧进度。这个表不取代
调度器自己的工具，但能先回答用户真正关心的问题：应该提交、等待、收集、重试、
检查，还是进入下一步。

队列列是尽力查询。Slurm/PBS 命令可能很慢、缺失，或者在调度器清理历史后看不
到已完成任务。这些情况会显示查询不可用（`query-unavailable`）或不在队列中
（`not-in-queue`）等标签，而不会让命令失败。只想读取本地 SayukiClus 文件时，
使用 `sayukiclus status --no-query`。

如果同一个帧反复失败，使用 `sayukiclus log <阶段> <帧>` 读取该帧的
`run.log`，不需要进入很深的工作目录。需要更长尾部时加 `--lines 120`；需要把
路径交给编辑器或站点工具时加 `--path-only`。日志命令打印的同一个帧目录里还
保留了后端原生输入文件。

如果失败或已取消的帧目录已经不再需要，先预览清理：

```bash
sayukiclus archive gaussian-optfreq
sayukiclus clean gaussian-optfreq
```

归档命令（`archive`）会把选定的帧沙箱移动到归档目录；清理命令（`clean`）会
删除它们。两个命令默认只选择失败、已取消和失联帧，并且必须传入强制执行选项
（`--force`）才会真正移动或删除。它们不会编辑清单文件（`manifest.json`）；
它们用于释放磁盘空间或保留故障证据，不用于把失败帧标记为成功。

## 7. 实用建议

- 大任务前总是运行 `check` 和 `plan`。
- 方法细节放在原生模板。
- 资源意图放在 `[resources]`。
- 使用 `status`、`retry` 和 `collect`，不要手动编辑帧目录。
- 如果失败帧里可能还有原生输入、日志或调度器证据，先用归档命令
  （`archive`），再考虑清理命令（`clean`）。
- 只有在热化学标签已经写入或导入后，才把 `G` 当成最终自由能排序键。
- 新 Gaussian/ORCA 模板大规模提交前，先跑一个帧测试。
- 重要计算应把生成的项目文件纳入版本控制。

## 8. 故障排查地图

| 现象 | 第一个命令 |
| --- | --- |
| 不确定会跑什么 | `sayukiclus plan <stage>` |
| 缺少可执行程序或路径错误 | `sayukiclus check` |
| 调度器任务结束但没有输出 | `sayukiclus collect <stage>` |
| 有帧失败 | `sayukiclus status <stage>` |
| 某个运行中的帧卡住 | `sayukiclus stop <stage> --frame N` |
| 需要重跑失败帧 | `sayukiclus retry <stage>` |
| 需要把失败帧沙箱移到一边 | `sayukiclus archive <stage>` |
| 需要删除确认无用的坏帧沙箱 | `sayukiclus clean <stage>` |
| 需要后端细节 | `sayukiclus log <stage> <frame>` |

## 9. 参考页面

- [用户指南](user-guide.zh.md)
- [配置说明](config.zh.md)
- [后端说明](backends.zh.md)
- [CLI 参考](cli-reference.zh.md)
- [故障排查](troubleshooting.zh.md)
- [服务器验证](../server-validation.zh.md)
- [打包与服务器安装](../../packaging.md)
