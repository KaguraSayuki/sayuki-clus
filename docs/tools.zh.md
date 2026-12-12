# SayukiClus 工具

`gen`、`isostat` 和 `thermo` 直接处理文件，不需要任务。用它们为任务准备初始结构、清理别处来的构象集，或者从任务之外算出的日志求热化学。任务自己会去重、排序、算热化学；这一页讲的是你自己带来的文件。

每个选项都列在[命令参考](command-reference.md)里；这一页讲工具怎样做决定。[工作台](manual.zh.md#工作台)在浏览器里运行同一份代码。每个工具也能通过 `--config` 从 TOML 文件读设置，表名是 `[gentor]`、`[genmer]`、`[isostat]` 和 `[thermo]`，写法见下文的例子；命令行上的选项优先于文件。

## 1. 初始结构：`gen`

候选结构生成的目标是在昂贵化学计算前产生合理起始结构。生成器不是能量模型，
也不优化结构。它们的任务是创建可复现的种子，且这些种子足够合理，可以作为任务
的起点（`sayukiclus new seeds.xyz`），或交给 `isostat`。

设计目标是“可控多样性”。好的生成器应该给出足够多不同结构来覆盖相关空间，但
又不能把明显碰撞或重复结构大量交给下一阶段。因此 SayukiClus 通过 `--seed` 保
持确定性，在 XYZ 注释中记录生成器元数据，并可写报告解释哪些候选被接受或拒
绝。

生成和优化被刻意分开。生成结构只是一个假设：它提示后续计算哪里可能存在有用
极小值或结合排列。它可以比较粗糙，但必须可复现、可检查，而且丢弃成本低。“这
个结构化学上是否合理”应交给 xTB、CREST、ORCA、Gaussian、MAPLE、ASE 或其他
后端；生成器只回答更窄的问题：“这个候选是否覆盖了有意义的起始结构空间，并
且没有违反最基本的几何规则？”

### 1.1. `gen torsion`：扭转角种子

扭转种子命令 `gen torsion`（也可写作 `generate gentor`）适合构象
差异主要来自扭转角的分子。它从一个受支持的坐标帧出发，围绕选择的中心键旋转
生成候选构象。输入可以是 XYZ 文件、Gaussian/GaussView 输入文件（`.gjf`），或
含内联 `* xyz charge multiplicity` 坐标块的 ORCA 输入文件（`.inp`）。以 bohr 为单位的坐标（Gaussian 路由行里的 `Units=AU` 或 `Units=Bohr`，ORCA 的 `! Bohrs`）会换算成 Å；Gaussian 的冻结码（`H 0 x y z` 或 `H -1 x y z`）作为单独一列读取。所有打开这些文件的命令和页面都用同一套读取规则。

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

以后还要用的种子集合，建议把设置写进文件，用 `--config` 读入；同一个文件和
同一个随机种子给出同样的种子：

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
sayukiclus gen torsion --config gentor.toml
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
sayukiclus gen torsion -i molecule.gjf --torsion-file rdkit-torsions.txt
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

### 1.2. `gen assemble`：刚体片段装配

片段装配命令 `gen assemble`（也可写作 `generate genmer`）面向团簇、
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
5. 用确定性随机刚体旋转和平移，把非固定片段放入盒子或球壳。旋转在所有取向上均匀分布（随机单位四元数），不会因为片段画在哪个轴上而偏向某些取向。
6. 用 `--min-distance` 拒绝全局片段间碰撞。
7. 应用可选主客体规则：最近原子距离窗口、质心壳层、显式区域中心、轴向过滤和
   平面侧过滤。
8. 应用可选片段对最近距离或质心距离窗口。
9. 应用可选区域占据要求和接收配额。
10. 用选择的指纹模式对已接受装配去重。
11. 写出 `traj.xyz`、来源记录标签、诊断信息、自适应提示和可选报告。

生产任务建议使用一个短配置文件，而不是复制很长的命令。主客体预设
（`host-guest`）默认固定第一个单拷贝片段，并给出合理的主体中心壳层；真正需
要调整的距离、半径和报告路径仍然清楚地留在配置文件里：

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
sayukiclus gen assemble --config genmer-host-guest.toml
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

每个片段都写明电荷时，每帧会写出组装体的电荷（各片段之和）；自旋只有一种耦合方式时，还会写出多重度：单重态加上至多一个开壳层副本时，取该副本的多重度。两者都已知时，注释以 `电荷 多重度` 开头；有两个开壳层副本时总自旋需要人来选，注释只写 `charge=`。`new` 两种写法都能读。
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

## 2. 去重和排序：`isostat`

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

`cluster.xyz` 和提取出的成员的 comment 会保留每一帧来自哪个计算：输入里的 `source_frame` 和 `run_frame` 原样传下去，所以 `thermo` 仍能找到这一帧自己的频率日志；`input_frame` 是它在 `isostat` 读入的文件里的位置。没有 `source_frame` 的帧以这个位置作为 `source_frame`。自由能会保留它的 `T` 和标准态，所以文件再交给 `isostat` 时，仍按计算这些能量时的温度加权。

标准态不同的自由能（按 `thermo` 的写法，`standard_state=gas` 加某个 `standard_pressure_atm`，或 `molar` 加某个 `standard_concentration_m`）会被 `isostat` 和 `thermo ensemble` 拒绝：298.15 K 下 1 atm 和 1 M 相差 1.89 kcal/mol，这不是构象之间的差别。

同一个 `isostat` 输入里的帧必须是同一个分子式（原子顺序可以不同）：布居只能在同一个分子的构象之间比较，不能说明另一种分子有多少。每种分子请放在单独的文件里。

运行时间随帧数乘以一个能量阈值以内的帧数增长。98 个原子的烷烃，一万个构象分布在
6 kcal/mol 以内，两种模式在单核上都约 8 秒；`fast` 模式加上 RMSD 和转动常数阈值
约 14 秒。由许多相同碎片组成的团簇（例如 (H2O)33）最慢，因为每一类等价原子要整体
做指派：每次比较最多约 20 毫秒，到时就用已经找到的最好叠合。这个上限只可能漏掉重
复结构，不会把两个不同的结构合并。

能量默认按 Hartree 读取。注释写明单位时以注释为准，例如 `E = -734.2 kcal/mol`
或 `E=-31.8 eV`。没有写单位的文件用 `--energy-unit`（`[isostat].energy_unit`）
指定。扩展 XYZ（注释含 `Properties=`）必须指定：ASE 写的是 eV，但文件本身不说
明，当成 Hartree 读会把能量差放大约 27 倍，能量窗口会直接删掉这些结构。扩展 XYZ 的原子按 `Properties=` 声明的列读取，所以写在 `pos` 前面的 `forces` 仍是力；写回的文件把元素和 `pos` 放在最前，并在 `Properties=` 里如实写明。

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

### 2.1. 结果文件、阈值扫描和 HTML 报告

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

## 3. 热化学：`thermo`

任务会从自己的频率步骤算自由能（`job.toml` 的 `[thermo]`）。`thermo` 命令用于
任务之外算出的频率日志：它把热化学元数据写回 XYZ 注释。它支持第一版
ORCA/Gaussian RRHO/qRRHO 子集、高等级单点加频率校正组合、外部表格导入和玻尔
兹曼构象集摘要。

标准自由能设计是：

```text
Gaussian opt/freq geometry and correction
ORCA high-level single-point energy
thermo combine -> G 标签
isostat --energy-key G
```

处理自己的日志时，给出结构的 XYZ（每个结构一帧），再用一个模式指明每一帧对应的频率日志，从 1 开始编号：

```bash
sayukiclus thermo gaussian -i conformers.xyz --log-pattern "freq/conf{index}.log" \
  -o conformers.G.xyz --thermo-model qrrho --standard-state molar
```

每个日志只读最后一次频率分析：能量、频率和对称数都取自 Gaussian 最后一个带频率表的作业步，或者 ORCA 最后一个 `VIBRATIONAL FREQUENCIES` 块和它之前的能量，所以含有多次分析的日志不会被混在一起。频率表里的振动模式少于分子应有的数目（3N-6，双原子分子为 1）时会被拒绝：部分 Hessian 或者被截断的日志会让缺少的模式的零点能从 `G` 里漏掉。

熵里包含自旋多重度 M 的电子熵 R ln M，所以其他条件相同时，三重态的 `G` 比单重态低 RT ln 3；`U` 和 `H` 不变。M 取 XYZ 注释写的多重度（`0 3`），没有时取 Gaussian 日志里的，再没有时为 1，并写成 `spin_multiplicity=`。注释和日志不一致时会被拒绝。

Gaussian 日志会写出频率计算所用的每个原子的质量（`Atom 1 has atomic number 1 and mass 2.01410`），默认是丰度最高的同位素，除非任务另选了同位素；平动和转动项使用同样的质量。ORCA 日志和没有这些行的日志使用标准原子量。

`thermo combine` 和 `thermo ensemble` 按注释里写在能量旁边的单位读取每个能量，例如 `E=-27.2 eV` 或 `G=0.41 kcal/mol`，没写单位时按 Hartree。只有电子能（`E` 或 `Energy`）会回退到帧里没有标签的数字；自由能绝不会被当成电子能。

频率工具写回的 `E` 是计算 `G = E + Gcorr` 时采用的电子能。`thermo combine` 的温度和标准态只取自校正文件。替换能量时，工具会保留引号内的 `original_comment` 原文，并移除旧排名和权重。旧版 XYZ 中同一能量或温度有多个互相矛盾的值时，请从原始输入重新生成文件后再排序。

`thermo ensemble --degeneracy recorded` 用 `isostat` 写入各代表构象的正整数 `degeneracy` 乘以其玻尔兹曼因子，再计算布居和配分函数。缺少该字段时取 1。默认 `--degeneracy unit` 将每个代表构象计一次。报告写明所用规则，两种规则都不使用簇成员数。

`thermo ensemble` 对自由能使用它们计算时的温度，即注释里的 `T=`，与 `isostat` 相同。不同温度下的自由能会被拒绝，与它们不同的 `-T` 也会被拒绝，因为 Boltzmann 因子无法把一个温度下的 G 换算到另一个温度。

`thermo combine` 只把校正加到同一个分子上：按顺序或 `--align-by` 配对的每一对帧必须分子式相同；两边都写了电荷和多重度时，它们也必须相同。原子顺序和坐标可以不同。

这不是完整 Shermo 对齐，而是支持范围内 ORCA/Gaussian 路线的实用写回路径。
