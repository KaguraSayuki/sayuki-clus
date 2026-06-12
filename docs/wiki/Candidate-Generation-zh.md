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

## `gentor`：扭转角种子

扭转生成命令（`generate gentor`）适合构象差异主要来自扭转角的分子。它从一个
受支持的坐标帧开始，围绕选定中心键旋转。输入可以是 XYZ 文件、Gaussian/GaussView
输入文件（`.gjf`），或含内联 `* xyz charge multiplicity` 坐标块的 ORCA 输入文
件（`.inp`）。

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

示例：

```bash
sayukiclus generate gentor \
  -i molecule.gjf \
  -o traj.xyz \
  --auto-torsions \
  --rotor-mode chemical \
  --count 24 \
  --seed 1 \
  --dedup-thresh 0.05 \
  --report gentor-report.txt
```

化学含义明确时，使用显式扭转角（`--torsion A-B-C-D`）。需要对普通可旋转键做
快速初筛时，使用自动扭转角和化学转子模式（`--auto-torsions --rotor-mode
chemical`）。

## 读取 `gentor` 报告

报告是后端计算前的审计：

| 字段 | 含义 |
| --- | --- |
| `torsions` | 使用了哪些中心键和端点原子。 |
| `auto_rotor_decisions` | 每个自动中心键候选、接受/拒绝状态、原因标签，以及存在时选出的扭转角（torsion）。 |
| `attempts` | 尝试了多少候选角度组合。 |
| `rejected_collision` | 因近距离接触被拒绝的候选数。 |
| `rejected_duplicate` | 重复角度签名。 |
| `rejected_geometry_duplicate` | 被距离指纹去重剪掉的候选。 |
| `angles_deg` | 每个输出帧接受的扭转角。 |

重复很多通常说明请求数量超过角度网格可提供的唯一组合。碰撞很多说明转子选择
或起始几何需要检查。距离指纹重复很多说明 `--dedup-thresh` 对当前体系可能过严。

## `genmer`：刚体片段装配

片段装配命令（`generate genmer`）适合团簇、多聚体、主客体体系，以及表面或骨
架附近的放置。它把每个片段当作刚体，用确定性随机旋转和平移放置副本。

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

示例：

```bash
sayukiclus generate genmer \
  --fragment host.xyz \
  --fragment guest.gjf \
  --copies 1,4 \
  --fixed-fragment 1 \
  --box-size 12 \
  --count 50 \
  --seed 1 \
  -o traj.xyz \
  --report genmer-report.txt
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

## 当前边界

`gentor` 和 `genmer` 是可复现初始种子生成器。它们不替代 CREST 采样、分子对接、
图同构、SMARTS/RDKit 级化学感知或能量排序。这些属于未来功能或外部工具职责。
