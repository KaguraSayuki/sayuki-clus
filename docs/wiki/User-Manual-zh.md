# SayukiClus 用户手册

本页是英文 Wiki 手册的中文翻译。英文页为主版本。版本化正式手册在仓库中：

https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/manual.zh.md

拆分后的 Wiki 主题页从这里开始：

| 主题 | 页面 |
| --- | --- |
| 第一次运行 | [快速开始](Quick-Start-zh) |
| 项目模型 | [核心概念](Core-Concepts-zh) |
| 生产路线 | [生产工作流](Production-Workflows-zh) |
| `gentor` 和 `genmer` | [候选结构生成](Candidate-Generation-zh) |
| 构象集清理 | [Isostat 构象集清理](Isostat-zh) |
| 外部程序 | [后端](Backends-zh) |
| 失败任务 | [失败恢复](Failure-Recovery-zh) |

SayukiClus 是构象和团簇计算的工作流协调器。它不替代 xTB、CREST、ORCA、
Gaussian、MOPAC、Open Babel、ASE、MAPLE 或 Shermo；它给这些程序提供可复现的
操作层：项目阶段、稳定文件、资源计划、调度器提交、结果收集、来源记录标签和
最终构象集清理。

## 1. 快速开始

安装发布二进制包：

```bash
gh auth login
scripts/install-release.sh latest --prefix ~/.local --force
sayukiclus --version
```

创建标准生产项目：

```bash
sayukiclus new molecule-job
cd molecule-job
cp /path/to/molecule.gjf .
$EDITOR stages/00-crest.toml   # 设置 input = "molecule.gjf"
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
cp /path/to/molecule.gjf .
$EDITOR tasks/quick.toml       # 设置 input = "molecule.gjf"
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

初始坐标输入可以是 XYZ 文件、Gaussian/GaussView 输入文件（`.gjf`），或含内联
`* xyz charge multiplicity` 坐标块的 ORCA 输入文件（`.inp`）。配置优先命令，
例如检查（`check`）、计划（`plan`）、执行（`go`）、带配置文件的工作流
（`workflow --config`），以及带配置文件的运行、采样和生成命令（`run`、`sample`、
`generate --config`），也可以在当前任务目录顶层寻找候选坐标文件，并把选择的
输入路径写回任务 TOML。后端工作目录里仍会得到规范化的 `input.xyz`，因此外部
程序和调度器不需要分别处理不同输入格式。

## 2. 设计理念

SayukiClus 把工作流编排和科学方法定义分开。这是最重要的设计选择。

SayukiClus 负责：

- 项目布局；
- 阶段顺序；
- 资源和调度器状态；
- 帧执行；
- 收集和重试；
- 元数据和来源记录；
- 构象集过滤。

外部程序负责：

- 方法和基组；
- SCF 和优化行为；
- 力场或 ML 模型；
- 溶剂模型和程序专属物理；
- 原生输入语法。

因此 Gaussian 的路线关键词留在 `.gjf`，ORCA 的输入块留在 `.inp`，CREST 3 设置
留在 CREST TOML，而 SayukiClus TOML 描述流程如何运行。

## 3. 核心概念

| 概念 | 含义 |
| --- | --- |
| 项目（Project） | 包含输入、阶段文件、模板、日志和输出的目录。 |
| 阶段（Stage） | 一个命名步骤，例如 `crest`、`gaussian-optfreq` 或 `final`。 |
| 任务文件（Task file） | 描述一次 SayukiClus 操作的 TOML 文件。 |
| 后端适配器（Backend adapter） | 准备文件、运行程序、解析能量并收集几何的薄包装层。 |
| 帧（Frame） | 多帧 XYZ 文件中的一个结构。 |
| 来源记录（Provenance） | 写在 XYZ 注释中的对齐、排序和追踪信息。 |

稳定文件：

| 文件 | 角色 |
| --- | --- |
| `input.xyz` | 生成任务内部使用的规范化工作文件名；用户任务输入可以是 `.xyz`、`.gjf`，或内联 ORCA `.inp`。 |
| `traj.xyz` | 逐帧计算的候选结构。 |
| `sampled.xyz` | 采样收集出的构象集。 |
| `isomers.xyz` | 优化或计算后的构象集。 |
| `cluster.xyz` | 最终过滤和排序后的构象集。 |
| `.sayukiclus/` | 工作目录、日志、清单文件和调度器状态。 |

## 4. 主要功能如何工作

### 候选结构生成

候选结构生成在昂贵化学计算前创建合理起始结构。它不是能量模型，也不优化结构。
设计目标是可控多样性：结构数量足够覆盖相关空间，但不会把大量明显碰撞或重复
结构交给下一阶段浪费时间。

这种分工是有意设计的。生成器提出的是可复现的起始结构假设：它应该确定、可检
查，而且不合适时可以低成本丢弃。候选结构是否是真正的极小值，应该交给后续的
xTB、CREST、ORCA、Gaussian、MAPLE、ASE 或其他后端阶段判断。

扭转种子命令（`seed torsion`）准备基于扭转角的候选结构。它是
`generate gentor` 的生产友好写法；旧写法仍然兼容已有脚本。算法是：

1. 读取一个输入帧。
2. 解析显式的一基原子编号扭转角（`--torsion A-B-C-D`）和/或自动扭转角。
3. 从几何推断轻量键连图。
4. 跳过环键。RDKit 风格模式（`--rotor-mode rdkit-like`）还要求中心键两侧都
   有重原子延伸。RDKit 严格模式（`--rotor-mode rdkit-strict`）还会近似
   RDKit strict 中的酰胺样键、三卤甲基端帽和叔丁基端帽排除。化学转子模式
   （`--rotor-mode chemical`）还会跳过短键、酰基-杂原子键、共轭桥键、联芳基
   桥键、芳香边界键、金属-配体中心键和金属配位供体邻近中心键。
5. 根据扭转角定义和键连图旋转对应一侧。
6. 根据角度步长（`--angle-step`）和随机种子（`--seed`）确定性抽取角度格点。
7. 拒绝重复角度签名、碰撞结构和可选的距离指纹重复结构。
8. 写出 `traj.xyz`、生成器元数据和可选报告。

配置优先示例：

```toml
[gentor]
input = "molecule.gjf"
output = "traj.xyz"
auto_torsions = true
rotor_mode = "chemical"
count = 24
seed = 1
dedup_thresh = 0.05
report = "outputs/gentor-report.txt"
```

```bash
sayukiclus seed torsion --config gentor.toml
```

化学上重要的转子已知时，应使用显式扭转角。只需要端点过滤时，可以使用自动扭
转角和 RDKit 风格模式（`--auto-torsions --rotor-mode rdkit-like`）；需要
RDKit strict 风格端帽排除时，可以使用 RDKit 严格模式（`--auto-torsions
--rotor-mode rdkit-strict`）；想对常规可旋转键做更保守初筛时，可以使用化学
转子模式（`--auto-torsions --rotor-mode chemical`）。这些 RDKit 原生模式是
Rust 坐标图近似；完整 SMARTS 级识别仍可以通过外部扭转角文件提供。

启动大型后端计算前应先看扭转生成报告。重复角度很多，通常说明请求数量超过了
角度格点能提供的唯一组合。碰撞很多，说明选中的转子或起始几何会制造近距离接
触。距离指纹重复很多，则说明去重阈值正在积极剪枝，柔性体系中可能需要放宽或
关闭。

片段装配命令（`seed assemble`）把刚性片段装配成团簇或主客体起始结构。它是
`generate genmer` 的生产友好写法；旧写法仍然兼容已有脚本。算法是：

1. 读取一个或多个单帧片段文件，可以是 XYZ、Gaussian/GaussView，或内联 ORCA 输入格式。
2. 按副本数（`--copies`）展开片段类型。
3. 固定选中的主体、表面或骨架。
4. 用确定性随机刚体旋转和平移放置非固定片段。
5. 拒绝全局碰撞。
6. 应用主客体最近距离、质心、区域、轴向和平面规则。
7. 应用片段对距离窗口、区域占据要求和接收配额。
8. 对接受的装配去重。
9. 写出 `traj.xyz`、来源记录、诊断信息、自适应提示和报告。

配置优先示例：

```toml
[genmer]
fragments = ["host.xyz", "guest.xyz"]
copies = [1, 4]
placement_preset = "host-guest"
box_size = 12.0
count = 50
seed = 1
output = "traj.xyz"
report = "outputs/genmer-report.txt"
```

```bash
sayukiclus seed assemble --config genmer-host-guest.toml
```

去重模式定义“同一个装配”的含义：

| 模式 | 含义 |
| --- | --- |
| `distance` | 全局排序的原子距离指纹。 |
| `fragment` | 按片段类型对分组的距离指纹。 |
| `centroid` | 片段质心拓扑；忽略刚体片段自身取向。 |
| `symmetry` | 按类型或用户标签分组的副本对签名，用于忽略等价副本交换。 |

片段装配最好理解成“刚体片段加几何语言”。它不做分子对接，也不排序结合能，而
是让用户在优化前描述什么样的装配几何值得尝试：固定主体、壳层、接触窗口、片
段对窗口、区域中心、轴向或平面限制、占据要求和接收配额。

装配报告会解释尝试失败的原因。碰撞拒绝通常指向盒子、壳层、副本数或最小距离
问题。主客体拒绝通常指向口袋或区域定义。片段对窗口拒绝通常说明请求的片段对
几何与全局放置区域不兼容。重复拒绝通常说明当前去重模式或阈值过严。对于严格
区域任务，允许部分输出（`--allow-partial`）可以保留已经接受的非空集合，而不是
在达到最大尝试次数时丢掉全部结果。

这些生成器有意比 SMARTS/RDKit 级别的化学识别或完整图同构更轻。它们的目标是
确定性种子准备，而不是完整化学感知或能量排序。

### 采样

采样命令（`sample`）从一个结构开始，让 CREST 或 ASE-MD 脚本创建构象集。它不
同于逐帧计算命令（`run`）：`run` 从已有多帧 XYZ 开始，并独立计算每个帧。

### 逐帧计算

逐帧计算命令（`run`）把 `traj.xyz` 拆成独立帧目录。每个帧都有 `input.xyz`、后
端命令、`run.log`、状态文件和可选能量。帧独立性让本地并行、Slurm/PBS 数组模
式、Slurm/PBS 池模式、续跑、重试、停止帧和追加收集成为可能。

### Isostat

构象集清理命令（`isostat`）是类似 CREGEN 的清理步骤。它不优化结构，也不计算
能量。它把带标签的多帧 XYZ 压缩成更小的排序构象集，同时用报告保留为什么保留、
合并或移除某个帧的解释。

它的核心设计是“能量加几何”。只看能量会把能量接近但构型不同的结构合并；只看
几何会保留许多冗余的高能结构。SayukiClus 先按能量排序，把遇到的最低能成员作
为每个簇的代表，并且只有能量测试和结构测试同时通过时才合并另一个帧。

默认结构测试是排序后的原子间距离指纹。它计算快，对平移和旋转不敏感，适合作
为第一层类似 CREGEN 的几何过滤。它不是完整图同构。镜像或距离指纹很接近的特
殊情况需要加入 RMSD；优化可能解离或重排时，需要加入拓扑过滤；表面束缚或受
约束体系则可以只用一部分原子定义重复几何。

算法是：

1. 读取帧并解析能量键（energy key）。默认优先使用已存在的热化学键，例如 `G`；
   用户也可以强制指定 `E` 或 `G`。
2. 按能量排序帧。
3. 可选移除能量窗口外的帧。
4. 可选移除与参考结构推断拓扑不同的帧。
5. 为完整结构或选中原子构建排序距离指纹。
6. 只有能量和几何阈值同时满足时才合并帧。
7. 可选要求 RMSD 和/或转动常数相似。
8. 计算玻尔兹曼权重，并可选过滤低布居簇。
9. 可选只保留前 N 个簇（`--top N`）。
10. 可选添加仅用于报告的主成分分析或二面角家族标签。

常用示例：

```bash
sayukiclus isostat \
  -i isomers.xtb.xyz \
  -o cluster.xtb.xyz \
  --mode cregen \
  --energy-key E \
  --energy-window 6.0 \
  --rmsd-thresh 0.25 \
  --report isostat.xtb.txt

sayukiclus isostat \
  -i outputs/isomers.final-free-energy.xyz \
  -o outputs/cluster.final-free-energy.xyz \
  --energy-key G \
  --report outputs/isostat.final-free-energy.txt
```

在表面束缚或受约束体系中，只有部分原子应该定义重复几何时，使用子集 RMSD 原子
选择（`--subrmsd-atoms`）。优化可能导致解离或重排时使用拓扑过滤。只有能量模型
可靠到可以解释布居时，才使用玻尔兹曼过滤。

构象集清理报告是审计记录。它记录帧数量、阈值、选择和实际观察到的能量键、拓
扑设置、布居过滤、簇代表、来源帧、成员帧、成员能量、玻尔兹曼权重，以及可选
的主成分或二面角标签。最终自由能工作流中，应在这里确认 `G` 标签存在且确实被
用于排序，而不是误用了较低级别的电子能。

### 热化学

热化学命令（`thermo`）把热化学元数据写回 XYZ 注释。标准设计是 Gaussian 优化/
频率校正加 ORCA 高等级单点能，然后用组合命令（`thermo combine`）写出最终自由
能标签，再用 `isostat --energy-key G` 做最终排序。

## 5. 后端含义

| 后端 | 典型角色 |
| --- | --- |
| xTB | 便宜优化和粗筛。 |
| CREST | 通过 `sample` 进行构象/转子采样。 |
| Gaussian | 优化/频率几何和频率校正。 |
| ORCA | 高等级单点或 ORCA-only DFT 路线。 |
| MOPAC | 半经验兼容。 |
| Open Babel | 转换、加氢、3D 生成、力场预优化。 |
| ASE | 用户自管 Python 计算器或分子动力学桥接脚本。 |
| MAPLE | CLI 单点、优化或频率检查。 |

MAPLE 过渡态搜索、IRC、扫描和 NEB 不是 SayukiClus 后端支持或计划支持的目标。

## 6. 标准工作流逻辑

标准路线是：

1. CREST/GFN2-xTB 采样和布居清理。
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
sayukiclus status
sayukiclus status <stage>
sayukiclus collect <stage>
```

项目级 `status` 表会合并项目阶段、已记录调度器任务编号、队列状态、本地帧摘
要、产物是否存在和建议下一步。队列命令不可用或很慢时，使用
`sayukiclus status --no-query`，只读取本地 `manifest.json` 和 `status.json`。

运行中的帧卡住时：

```bash
sayukiclus stop <stage> --frame 12
```

失败帧：

```bash
sayukiclus retry <stage>
sayukiclus collect <stage>
```

如果同一个帧反复失败，检查 `.sayukiclus/.../frame_XXXXXX/run.log` 和生成的
原生输入文件。
