# 候选结构生成

候选结构生成在昂贵化学计算前创建合理起始结构。它不是优化器，也不是能量模型。
它的任务是为后续 `run`、`sample` 或 `isostat` 阶段提供确定、可检查的种子。

相关页面：[生产工作流](Production-Workflows-zh)、[Isostat 构象集清理](Isostat-zh)、
[后端](Backends-zh)。

## 设计目标

设计目标是可控多样性：

- 覆盖有意义的起始结构空间；
- 避免明显碰撞；
- 避免把重复结构交给昂贵后端；
- 记录足够元数据，便于复现和审计生成过程。

生成的候选结构只是计算假设，不是最终结构。化学判断属于 xTB、CREST、ORCA、
Gaussian、MAPLE、ASE 或其他后端。

## `seed torsion`：扭转角种子

扭转种子命令（`seed torsion`）是 `generate gentor` 的生产友好写法，适合构象
差异主要来自扭转角的分子。它从一个受支持的坐标帧开始，围绕选定中心键旋转。
输入可以是 XYZ 文件、Gaussian/GaussView 输入文件（`.gjf`），或含内联
`* xyz charge multiplicity` 坐标块的 ORCA 输入文件（`.inp`）。

算法：

1. 读取且只读取一个输入帧。
2. 解析显式一基原子编号扭转角和/或自动扭转角。
3. 从几何推断轻量键连图。
4. 跳过环键；化学转子模式还会跳过短键、酰基-杂原子键、共轭键、联芳基键、芳
   香边界键、金属-配体中心键和金属配位供体邻近中心键。
5. 从键连图选择旋转侧。
6. 根据角度步长（`--angle-step`）和随机种子（`--seed`）确定性抽取角度格点。
7. 拒绝重复角度签名、近距离接触和可选距离指纹重复。
8. 写出 `traj.xyz`、XYZ 注释元数据和可选报告。

配置优先的生产示例：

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
```

```bash
sayukiclus seed torsion --config gentor.toml
```

希望使用 RDKit 风格端点过滤但不想把 Python 放进工作流时，可以用 RDKit 风格模
式（`rotor_mode = "rdkit-like"`）。希望更接近 RDKit strict 对酰胺样键、三
卤甲基端帽和叔丁基端帽的排除时，可以用 RDKit 严格模式
（`rotor_mode = "rdkit-strict"`）。RDKit 是 BSD-3-Clause 开源项目，但这条路
径仍是 Rust 原生坐标图实现，不是完整 SMARTS 引擎。

RDKit/SMARTS 识别是可选外部桥。例如：

```bash
python examples/rdkit_gentor_torsions.py molecule.sdf \
  --coordinate-input molecule.gjf \
  -o rdkit-torsions.txt
sayukiclus seed torsion -i molecule.gjf --torsion-file rdkit-torsions.txt
```

可以用 `sayukiclus doctor --no-plan --rdkit` 预检查默认 Python 环境；如果使用
康达（Conda）或虚拟环境，则加上 `--rdkit-python /path/to/python`。

桥接文件使用和 `--torsion` 相同的一基 `A-B-C-D` 标签，因此 RDKit 读取的分子
必须和 SayukiClus 使用的坐标文件保持相同原子顺序。
`--coordinate-input` 会让辅助脚本先比较 RDKit 分子和 SayukiClus 坐标输入的
元素顺序，然后再写出扭转文件。

化学含义明确时，使用显式扭转角（`--torsion A-B-C-D`）。端点过滤重要时，使用
自动扭转角和 RDKit 风格模式（`--auto-torsions --rotor-mode rdkit-like`）；
需要 RDKit strict 风格端帽排除时，使用 RDKit 严格模式（`--auto-torsions
--rotor-mode rdkit-strict`）；
需要更保守地初筛普通可旋转键时，使用化学转子模式（`--auto-torsions
--rotor-mode chemical`）。

## 读取 `gentor` 报告

报告是后端计算前的审计：

| 字段 | 含义 |
| --- | --- |
| `torsions` | 使用了哪些中心键和端点原子。 |
| `auto_rotor_decisions` | 每个自动中心键候选、接受或拒绝状态、原因标签，以及存在时选出的扭转角。 |
| `attempts` | 尝试了多少候选角度组合。 |
| `rejected_collision` | 因近距离接触被拒绝的候选数。 |
| `rejected_duplicate` | 重复角度签名。 |
| `rejected_geometry_duplicate` | 被距离指纹去重剪掉的候选。 |
| `angles_deg` | 每个输出帧接受的扭转角。 |

如果化学转子模式或包含/排除规则拒绝了所有自动候选，并且开启了报告选项，扭转
生成命令会先写出一个零帧诊断报告再失败。错误信息也会汇总被拒绝的原因标签，
例如“化学酰基-杂原子键（`chemical-acyl-hetero-bond`）=1”。

重复很多通常说明请求数量超过角度网格可提供的唯一组合。碰撞很多说明转子选择
或起始几何需要检查。距离指纹重复很多说明 `--dedup-thresh` 对当前体系可能过严。

当严格的片段装配约束拒绝了所有尝试，并且开启了报告选项时，命令仍会写出零帧
诊断报告。它通常是最快判断主导问题的入口：碰撞、主客体距离、片段对窗口、区
域占据、配额或去重。

## `seed assemble`：刚体片段装配

片段装配命令（`seed assemble`）是 `generate genmer` 的生产友好写法，适合团簇、
多聚体、主客体体系，以及表面或骨架附近的放置。它把每个片段当作刚体，用确定
性随机旋转和平移放置副本。

算法：

1. 读取一个或多个单帧片段文件，可以是 XYZ、Gaussian/GaussView，或内联 ORCA 输入格式。
2. 按副本数展开片段类型。
3. 保持选定主体或骨架固定。
4. 从原点、显式中心或固定主体质心选择放置中心。
5. 把非固定片段放入盒子或壳层。
6. 拒绝全局片段间碰撞。
7. 应用主客体、片段对距离、区域、轴向、平面、配额和占据规则。
8. 对已接受装配去重。
9. 写出 `traj.xyz`、来源记录、诊断、自适应提示和报告。

放置预设是同一组控制项的可读快捷方式。团簇预设（`cluster`）使用球形团簇壳层；
主客体预设（`host-guest`）默认把第一个单拷贝片段作为固定主体，并增加宽松主体
接触限制；表面预设（`surface`）为表面类起点增加正侧 `0,0,1` 平面。显式设置
会覆盖预设默认值。

配置优先的主客体示例：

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
```

```bash
sayukiclus seed assemble --config genmer-host-guest.toml
```

## 去重模式

| 模式 | 含义 |
| --- | --- |
| `distance` | 全局排序的原子距离指纹。 |
| `fragment` | 按片段类型对分组的距离指纹。 |
| `centroid` | 片段质心拓扑；忽略刚体片段自身取向。 |
| `symmetry` | 按类型或用户标签分组的副本对签名。 |

刚体片段取向不应构成新种子时，使用 `centroid`。等价副本或声明的等价区域应该可
交换时，使用 `symmetry`。

## 主客体和区域逻辑

`genmer` 最好理解成“刚体片段加几何语言”。它不做分子对接，也不排序结合能。它
让用户在优化前描述哪些装配几何值得尝试：

- 固定主体或骨架；
- 围绕中心做壳层放置；
- 原子距离或质心距离接触窗口；
- 片段对专属距离窗口；
- 区域中心；
- 轴向和平面过滤；
- 占据要求；
- 接收帧配额。

建议从宽松约束开始，并阅读报告。碰撞拒绝通常指向盒子、壳层、副本数或最小距
离问题。主客体拒绝通常指向口袋或区域定义。片段对窗口拒绝通常说明片段对几何
与全局放置区域不兼容。重复拒绝通常指向所选去重模式或阈值。

如果主体有多个等价口袋，建议把口袋显式写成区域。下面的任务文件固定主体，允
许客体进入两个口袋中的任意一个，把两个口袋标为等价结合位点，并告诉对称去重
模式（`dedup_mode = "symmetry"`）：第二类和第三类片段都是同一种客体身份。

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

## 当前边界

`gentor` 和 `genmer` 是可复现初始种子生成器。它们不替代 CREST 采样、分子对接、
图同构、SMARTS/RDKit 级化学感知或能量排序。这些属于未来功能或外部工具职责。
