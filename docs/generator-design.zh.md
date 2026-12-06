# gentor / genmer 风格生成器设计草案

更新日期：2026-06-12。

生成器应该是独立模块，不能塞进 `run.rs` 或 backend adapter。当前 release
scope 已冻结为“可复现初始种子生成器”：`gentor` 负责生成 torsion seed，
`genmer` 负责刚体片段装配 seed；后续 cleanup、优化和采样交给 xTB/CREST/DFT/MLFF
等外部 backend。

复杂配位、完整 SMARTS/RDKit 化学模型、完整芳香/共轭边界、片段图同构和更强
binding-site 等价性是 future/optional 方向，不作为当前 release blocker；当前
Rust 核心只提供 RDKit 风格和 RDKit strict 风格的坐标图近似。

## 总目标

- [x] `gentor`-like：从单个分子或片段生成初始构象集合，v1 支持显式 torsion
  列表。
- [x] `genmer`-like：从多个片段生成第一版团簇/多聚体初始结构。
- [x] 输出统一为 multi-frame `traj.xyz`，交给 `run`、`sample` 或 `isostat`。
- [x] 已实现的随机过程必须支持固定 seed，保证任务可复现。
- [x] generator 可通过 `--config` 读取 `[generate]`、`[gentor]`、`[genmer]`，
  并可作为项目 stage 接入后续 `workflow` / `isostat`。

## 非目标

- [x] 本阶段不重写 CREST 的 iMTD-GC。
- [x] 本阶段不把力场或 MLFF 优化逻辑放进生成器。
- [x] 本阶段不让生成器直接调用 Gaussian/ORCA/xTB；优化仍走 `run`。
- [x] 本阶段不把 Shermo/热化学逻辑和生成器混在一起。
- [x] 当前 release 不实现完整 SMARTS/RDKit 化学感知或完整图同构装配去重。

## `gentor`-like 扭转构象生成

候选输入：

- [x] `input.xyz`
- [x] 显式 torsion 列表，例如 `1-2-3-4`
- [x] 简单自动 torsion 识别：`--auto-torsions`。
- [x] 自动扭转角模式：简单模式（`--rotor-mode simple`）、RDKit 风格模式
  （`--rotor-mode rdkit-like`）、RDKit 严格模式（`--rotor-mode rdkit-strict`）和
  化学模式（`--rotor-mode chemical`）。
- [x] 每个 torsion 的角度步长
- [x] 第一版自动 torsion 元素 pattern include/exclude 列表：按中心键元素模式
  例如 `C-N`、`C-*` 筛选。
- [x] 第一版自动 torsion 原子 include/exclude 列表：按中心键触碰的原子筛选。
- [x] 最大 frame 数
- [x] 随机 seed
- [x] 碰撞阈值
- [x] 可选轻量距离指纹去重阈值：`--dedup-thresh`
- [x] 可选转子审计文件：`--rotor-audit` / `[gentor].rotor_audit`，导出每个
  自动转子决策但不改变生成规则。

候选输出：

- [x] `traj.xyz`
- [x] `generator-report.txt`
- [x] `gentor-rotors.tsv`：自动转子决策审计表。
- [x] comment 中记录 `generator=gentor`、`seed`、`gentor_torsions`、
  `gentor_angles`、`gentor_rotor_mode`

当前 CLI：

```bash
sayukiclus generate gentor \
  -i input.xyz \
  -o traj.xyz \
  --torsion 1-2-3-4 \
  --auto-torsions \
  --rotor-mode chemical \
  --count 24 \
  --seed 1 \
  --angle-step 60 \
  --collision-min-distance 0.75 \
  --dedup-thresh 0.05 \
  --report gentor-report.txt \
  --rotor-audit gentor-rotors.tsv
```

需要解决的问题：

- [x] 自动识别简单非环可旋转键。
- [x] 自动 torsion 中心键手动筛选：`--auto-include-bonds` /
  `--auto-exclude-bonds` 可保留或排除指定 `A-B` 中心键。
- [x] 自动 torsion 原子手动筛选：`--auto-include-atoms` /
  `--auto-exclude-atoms` 可按中心键触碰的 1-based 原子/范围保留或排除。
- [x] 自动 torsion 元素 pattern 筛选：`--auto-include-patterns` /
  `--auto-exclude-patterns` 可按 `C-N`、`N-C`、`C-*` 等中心键元素模式保留
  或排除，左右顺序不敏感。
- [x] 第一版 chemical 模式跳过短中心键、acyl-hetero C(=O)-N/O/S 键和
  简单共轭桥键。
- [x] 第一版芳香边界 guard：chemical 模式跳过直接 biaryl 桥键、
  aryl-hetero 和 aryl-vinyl/carbonyl 类共轭边界，保留 aryl-alkyl 单键。
- [x] 宽容芳香环边界 guard：chemical 模式可识别轻微拉长/粗糙几何的
  5/6 元芳香环，降低 aryl 边界自动 torsion 漏过滤。
- [x] 第一版直接 metal-ligand 中心键 guard：chemical mode 跳过中心键包含
  金属原子的自动 torsion。
- [x] 第一版 metal-bound donor 邻近中心键 guard：chemical mode 跳过直接连着
  金属的 N/O/P/S donor 参与的自动 torsion 中心键。
- [ ] Future：更精细处理复杂金属配位、完整 SMARTS/RDKit 级芳香/自动转子规则。
- [x] 跳过简单环键。
- [x] 第一版按非键合原子最短距离去掉明显碰撞结构。
- [x] 生成后按排序距离指纹做可选轻量去重，避免把明显重复结构交给昂贵优化。
- [x] 保持原子顺序不变。

## `genmer`-like 团簇装配

候选输入：

- [x] 一个或多个片段 XYZ。
- [x] 每个片段的数量：`--copies`。
- [x] 第一版盒子和球壳距离范围：`--box-size`、`--min-radius`、
  `--max-radius`。
- [x] 第一版显式放置中心：`--placement-center` / `[genmer].placement_center`。
- [x] 第一版主体固定规则：`--fixed-fragment` / `host_fragment` 固定一个
  1-based fragment type 的单个 copy。
- [x] 第一版多主体固定规则：`--fixed-fragments` / `[genmer].fixed_fragments`
  固定多个单 copy fragment type，并将默认放置中心设为 fixed hosts 的合并原子质心。
- [x] 第一版立方盒边长：`--box-size`。
- [x] 片段间最小距离：`--min-distance`。
- [x] 可选轻量距离指纹去重：`--dedup-thresh`。
- [x] 最大尝试次数：`--max-attempts`。
- [x] 随机 seed。

候选输出：

- [x] `traj.xyz`
- [x] `assembly-report.txt`
- [x] comment 中记录 `generator=genmer`、`seed`、fragment/copy metadata

需要解决的问题：

- [x] 片段刚体随机平移和旋转。
- [x] 碰撞检查和最小距离检查。
- [x] 可选中心片段固定，其余片段围绕 fixed fragment 质心随机放置。
- [x] 可选多中心片段固定，其余片段围绕 fixed hosts 的合并原子质心随机放置。
- [x] 可选球壳放置：非固定片段质心可限制在 origin/fixed host 周围的
  `min_radius..max_radius`。
- [x] 可选显式放置中心：随机盒和球壳可围绕用户给出的 `x,y,z` 中心，
  而不是只能围绕 origin 或 fixed host 质心。
- [x] 第一版 host/guest 最近原子距离窗口：`--host-guest-min-distance` /
  `--host-guest-max-distance` 约束每个 guest copy 与任一 fixed host 的最近接触范围。
- [x] 第一版 host/guest 离散多区域窗口：`--host-guest-distance-window`
  支持每个 guest copy 落在多个 host 接触壳层之一。
- [x] 第一版 host/guest 选择器：`--host-guest-hosts` /
  `--host-guest-guests` 可只让指定 fixed host / non-fixed guest fragment type
  参与 host/guest 距离窗口。
- [x] 第一版 host/guest 质心距离窗口：`--host-guest-centroid-min-distance` /
  `--host-guest-centroid-max-distance` 和 `--host-guest-centroid-window`
  支持按每个 guest copy 的片段质心到 selected fixed host 质心的距离控制粗粒度区域。
- [x] 第一版多中心 host/guest region centers：`--host-guest-center` /
  `[genmer].host_guest_centers` 可给质心窗口增加多个显式区域中心，并可与
  fixed-host 质心一起作为“命中任一中心”的粗粒度区域。
- [x] 第一版 center-specific host/guest region windows：`--host-guest-region`
  支持 `X,Y,Z:A-B`，让不同显式中心携带不同 guest 质心距离窗口。
- [x] 第一版 host/guest axis/plane regions：`--host-guest-axis` 支持轴向投影
  和轴半径过滤，`--host-guest-plane-normal` / `--host-guest-plane-side` 支持
  通过每个区域中心的单侧平面过滤。
- [x] 第一版 region report 诊断：`genmer` report 写出 host/guest
  最近距离、质心距离、axis/plane region 的 checked/passed 和细分拒绝计数。
- [x] 第一版 adaptive attempt hints：`genmer` report 和失败错误会根据主导拒绝
  来源提示增加 attempts、放宽距离/区域/quota，或调整去重设置。
- [x] 第一版 fragment-type pair 最近原子距离窗口：`--pair-min-distance` /
  `--pair-max-distance` 支持 `1-2:3.5` 这样的 pair-specific 接触范围。
- [x] 第一版 fragment-type pair 质心距离窗口：`--pair-centroid-min-distance` /
  `--pair-centroid-max-distance` 支持按片段质心控制粗粒度壳层/区域。
- [x] 第一版显式 pair 离散多区域窗口：`--pair-distance-window` /
  `--pair-centroid-window` 支持同一 fragment-type pair 多个允许距离区域。
- [x] 多组分数量约束的第一版：每个 `--fragment` 后用 `--copies`。
- [x] 第一版近似重复装配去重：排序原子间距离指纹 RMS。
- [x] 第一版片段身份感知去重：`--dedup-mode fragment` 按 fragment type
  pair 分组距离，避免不同片段类型完全混在全局排序中。
- [x] 第一版片段质心拓扑去重：`--dedup-mode centroid` 按 fragment type
  pair 分组片段质心距离，忽略刚体片段自身取向和同种 copy 编号交换。
- [x] 第一版 fragment symmetry labels：`--fragment-label I:LABEL` 允许用户声明
  fragment type 等价标签，供 `fragment` / `centroid` / `symmetry` 去重模式共享身份。
- [x] 第一版 `--dedup-mode symmetry`：按 fragment type/label 分组每对 fragment
  copy 的原子距离签名，忽略同种 copy 交换和简单 atom order 对称。
- [x] 第一版形状去重模式（`--dedup-mode shape`）：按 fragment/site label 和
  元素对分组原子距离签名，忽略简单原子顺序和同种 copy 交换，同时保留杂原子位
  置差异。它仍是轻量近似，不是完整图同构或 SMARTS 对称性感知。
- [x] 第一版去重量化步长（`--dedup-quantize` / `[genmer].dedup_quantize`）：
  在所选去重模式已经构建并排序最终指纹后，再把距离按指定埃步长取整；这是数值
  容差层，不是新的化学感知或图同构模式。
- [x] 第一版重复匹配审计：片段装配报告中写出有上限的
  `duplicate_matches`，记录 rejected attempt、matched accepted frame、RMS
  delta、threshold、mode 和 fingerprint length，帮助判断阈值过严还是指纹模式过粗。
- [x] 第一版重复匹配汇总：`duplicate_match_summary` 按已接受帧汇总重复拒绝，
  让大型严格任务先看到哪个种子吸收了最多候选。
- [x] 第一版完整重复审计导出：`--dedup-audit` / `[genmer].dedup_audit` 写出制表
  符分隔文件（TSV），用于大型严格任务追踪每一次重复拒绝；普通报告仍保持有上限。
- [x] 第一版接受装配表导出：`--assembly-table` / `[genmer].assembly_table` 写出已
  接受帧、来源尝试和原子数的制表符分隔文件，作为文字报告之外的脚本审计入口。
- [x] 第一版逐尝试拒绝审计导出：`--rejection-audit` /
  `[genmer].rejection_audit` 写出每一次被拒绝尝试的类别、原因和细节，帮
  助严格约束任务定位最先拦截候选结构的过滤器。
- [x] 第一版 binding-site equivalence dedup：`--host-guest-region-label I:LABEL`
  可声明显式 host/guest region 等价标签，`symmetry` 去重使用 site-local 指纹。
- [x] 第一版 region occupancy requirements：`--host-guest-region-requirement KEY=N`
  支持按 `all`、`region:<I|LABEL>` 或 `site:<LABEL>` 要求单个候选结构中至少
  N 个 selected guest 命中对应区域。
- [x] 第一版 acceptance quotas：`--acceptance-quota KEY=N` 支持按 `all`、
  `fragment:<I|LABEL>`、`region:<I|LABEL>` 或 `site:<LABEL>` 限制 accepted frame。
- [x] 第一版 partial output mode：`--allow-partial` 支持在 max attempts 用尽但
  已有 accepted frame 时写出非空部分结果和 report。
- [x] 第一版 rejection diagnostics：report/error 细分 host/guest region、
  pair nearest/centroid min/max/window、quota 和 duplicate/collision 拒绝。
- [ ] Future：更强 host/guest 区域表达。
- [ ] Future：更强的片段内部对称、图同构装配和 binding-site 等价去重。
- [x] 大体系输出数量控制。

## 模块边界

当前结构：生成器是纯计算，放在 `sayuki-core`，只通过 `GeneratorFiles` 读写文件；
磁盘读写和路径检查在 `sayuki-engine`。

```text
crates/sayuki-core/src/generate.rs
crates/sayuki-core/src/generate/files.rs
crates/sayuki-core/src/generate/gentor.rs
crates/sayuki-core/src/generate/genmer.rs
crates/sayuki-engine/src/generate.rs
crates/sayuki-engine/src/generate/path_safety.rs
```

CLI 形状待定：

```bash
sayukiclus seed torsion --config 00-gentor.toml
sayukiclus seed torsion -i input.xyz -o traj.xyz --seed 1
sayukiclus seed assemble --config 00-genmer.toml
sayukiclus seed assemble --fragment a.xyz --copies 2 --fragment b.xyz --copies 1 -o traj.xyz --seed 1
```

## 实现顺序

- [x] Phase G1：只支持用户显式 torsion 列表的 `gentor` prototype。
- [x] Phase G2：加入简单非环 rotatable bond detection。
- [x] Phase G3a：加入可选 chemical rotor mode 和轻量距离指纹去重。
- [x] Phase G3b：加入第一版 direct metal-ligand 中心键 guard。
- [ ] Future Phase G3c：复杂金属配位、SMARTS/RDKit 级芳香/转子规则和
  更细化学规则；不作为当前 release blocker。
- [x] Phase G4：实现多片段 `genmer` prototype。
- [x] Phase G5a：加入多片段数量约束、seed replay 和 assembly report。
- [x] Phase G5b：加入轻量距离指纹重复装配去重。
- [x] Phase G5c-1：加入第一版多主体 fixed host/guest。
- [ ] Future Phase G5c-2：复杂区域、强图同构/对称感知去重和大体系控制；
  不作为当前 release blocker。
- [x] Phase G6：支持 `--config` 和项目 stage 连接，让 `generate -> run/isostat`
  可以被 `doctor --project` 检查。
