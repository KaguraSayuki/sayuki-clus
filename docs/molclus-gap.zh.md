# SayukiClus 与 Molclus 差距对照

更新日期：2026-06-10。

本文只比较公开可见的 Molclus 工作流和当前 SayukiClus 能力。SayukiClus 不依赖
Molclus、BaneTask、BaneLib，也不复制任何私有实现。

## 设计取舍

SayukiClus 的目标不是把 Molclus 的交互方式逐字重做一遍，而是保留它在计算化学
生产里真正有价值的流程骨架：

- 保留 `traj.xyz -> isomers.xyz -> cluster.xyz` 的文件心智模型。
- 保留“采样/粗筛 -> DFT opt/freq -> 高等级单点 -> 自由能排序”的分阶段工作流。
- 保留失败 frame 可检查、可回炉、可合并的生产需求。
- 去掉必须记住大量长命令或在程序安装目录里组织任务的习惯。
- 把复杂化学输入交还给 CREST/xTB/Gaussian/ORCA 的原生模板，把 SayukiClus
  用作项目索引、资源/调度包装、收集、热化学拼接和报告层。

因此当前推荐入口是 `project init` 生成项目目录，`stage` 执行或检查阶段；底层
`workflow`、`run`、`thermo` 和 `isostat` 仍保留给调试、脚本和非标准流程。

## 总览

| 能力 | Molclus 常见做法 | SayukiClus 当前状态 | 下一步 |
| --- | --- | --- | --- |
| 任意目录运行 | 传统工作流常要求文件放在 Molclus 工作目录或按其目录约定组织。 | 已实现。工作文件默认在当前目录 `.sayukiclus/`。 | 保持。 |
| 主循环 | `traj.xyz -> isomers.xyz -> cluster.xyz`。 | 已实现：`run -> isostat` 或 `workflow --source run`，并已在 `sayuki` 服务器 fake/xTB/ORCA/Gaussian 任务中验证。 | 保持。 |
| 构象生成 | `gentor` 生成构象，`genmer` 生成团簇/多聚体。 | 已有 `generate gentor`，支持显式扭转角、简单自动扭转角识别、RDKit 风格端点过滤、RDKit strict 风格端帽排除近似、含直接金属-配体、联芳基和芳香边界保护的第一版化学转子过滤、轻量元素模式过滤和轻量去重。`generate genmer` 已有第一版刚体片段装配 MVP、单/多 fragment fixed-host 放置、显式中心/球壳放置、host/guest 最近距离和质心距离窗口、host/guest 离散窗口和选择器、host/guest 多显式质心区域中心、center-specific host/guest 质心区域窗口、第一版 axis/plane 区域过滤、带 adaptive attempt hints 的第一版 host/guest region occupancy requirements 和 rejection diagnostics、第一版 partial output mode、fragment-pair 最近原子/质心距离窗口、第一版 pair 离散多区域窗口、第一版 fragment type 等价标签、第一版 binding-site region 标签、第一版 acceptance quotas、第一版 symmetry copy-pair 签名，以及轻量 distance/fragment/centroid/symmetry/shape 指纹装配去重。当前 release scope 已冻结为可复现初始种子生成。 | 完整 SMARTS/RDKit 芳香性、隐式氢、电荷和键级语义，以及完整图同构去重仍作为 future/optional 方向保留。 |
| 逐帧外部程序 | 可调用 Gaussian、ORCA、MOPAC、xTB、Open Babel 等。 | 已有 xTB、ORCA、Gaussian、MOPAC、Open Babel、ASE bridge、MAPLE CLI `sp`/`opt`/`freq` 和 generic command；xTB/ORCA/Gaussian/ASE CPU smoke 已在 `sayuki` 验证，MAPLE 目前只有 fake-backend tests。 | 补真实 MAPLE/MLFF calculator 验证和 GPU setup 说明；MAPLE TS/IRC/NEB/scan 不规划。 |
| 采样 | Molclus 可接受第三方采样结果；CREST 负责自己的采样逻辑。 | `sample` 可调用 CREST 或 ASE-MD 并收集 multi-frame XYZ；已有 CREST 约束透传和生成 `$fix`/`$constrain`/wall helper；CREST 与 ASE-MD CPU smoke 均已在 dopamine 复测/服务器 smoke 中验证。 | 继续补真实 MLFF 采样脚本和更丰富报告。 |
| `isostat` / CREGEN-like 后处理 | 按能量和结构差异去重、排序、输出 cluster。 | 已有能量阈值、能量窗口、置换不变 RMSD、转动常数、含镜像简并度的 Boltzmann、累积布居筛选、拓扑过滤、距离 PCA，以及显式二面角 PCA/k-means 报告。 | 补更完整的分析报告和回炉文档。 |
| 多阶段精修 | 常见流程是半经验粗筛，再 DFT 优化/频率/单点，最后按自由能排序。 | 组件已有；标准推荐链为 xTB/CREST 粗筛 -> Gaussian optfreq -> ORCA high-level SP -> `thermo combine` -> `isostat --energy-key G`，已在 dopamine smoke 中跑通。ORCA opt/freq 作为 fallback 已验证；`project init` + `stage run final` 已把标准收尾链变成一等入口。 | 继续打磨真实长任务文档。 |
| 自由能/热化学 | 常和 Shermo 等工具配合，把热校正/自由能用于排序。 | 已有第一版 `thermo` ORCA/Gaussian RRHO/qRRHO、浓度标准态修正、Shermo-style 独立 scale、`thermo import`、`thermo combine`、`thermo ensemble` 和 `source_frame` 对齐；已用 dopamine Gaussian 频率日志和 Shermo 2.6 做数值对照与轻量回归测试。完整 Shermo parity 和更广泛外部验证尚未替代。 | 保持标准路线 recipe 顺手，并扩展验证案例。 |
| 失败恢复 | 用户可检查失败任务并手动回炉。 | 已有 `inspect --failed`、`run --frames`、`run --append` 和 workflow 透传。 | 用真实长任务验证。 |
| 任务记录 | Molclus 有自己的目录和中间文件约定。 | 每个 frame 有 `status.json`，run root 有 `manifest.json`。 | 用长任务验证记录。 |
| 发布安装 | Molclus 为独立程序包。 | 已有 Linux prerelease binary 和 installer，并已在 `sayuki` 完成无 Rust release smoke。 | 下一版 release 收纳 dev 修复。 |

## 已经接近 Molclus 的部分

- [x] 默认文件名沿用 `traj.xyz`、`isomers.xyz`、`cluster.xyz`。
- [x] 不要求用户把输入放到程序安装目录。
- [x] `isostat` 已能完成最关键的去重、排序和 Boltzmann 权重统计。
- [x] 后端调用不塞进一个大文件；外部程序 adapter 已拆到 backend 子模块。
- [x] 支持 Gaussian 后 HF、TDDFT 等场景用 route 和 `--energy-regex` 逃生。
- [x] 支持 ASE bridge，为 MLFF 优化或采样留出入口。

## 主要缺口

### 1. 失败 frame 回炉

当前能用 `inspect --failed` 找失败 frame，`run --frames` 可以只重跑这些原始
1-based frame 编号。`--append` 会保留已有 `isomers.xyz` frame，并把新成功回炉
结果追加进去。

已实现：

- [x] `sayukiclus run --frames 1,5,9-12`
- [x] `sayukiclus run --append`
- [x] `workflow --source run` 透传 `--frames` 和 `--append`
- [x] 文档给出 `inspect --failed -> run --frames ... --append --resume` 示例

### 2. `gentor` / `genmer` 生成器

SayukiClus 现在已有第一版 `generate gentor` 原型，可生成 torsion scan 初始
构象。它支持显式扭转角，也支持 opt-in 的简单非环可旋转键自动识别，并可选用
RDKit 风格端点过滤、RDKit strict 风格端帽排除近似、chemical rotor 过滤和轻量
距离指纹过滤明显重复种子。自动扭转角也能按中心键编号、中心键触碰的原子，或
`C-N` / `C-*` 这类轻量元素模式 include/exclude。第一版 chemical 模式会跳过短
中心键、直接 metal-ligand 中心键、metal-bound donor 相邻中心键、直接 biaryl
桥键、acyl-hetero C(=O)-N/O/S 键、简单共轭桥键，以及轻微拉长/粗糙几何的
5/6 元芳香环边界；但复杂配位、完整 SMARTS 芳香性、隐式氢、电荷和键级语义仍
未深入处理。
`generate genmer` 现在已有第一版刚体片段装配 MVP，可生成团簇/多聚体初始结构，
并可用 `--dedup-thresh` 做轻量距离指纹装配去重，也支持单/多 fragment fixed-host
放置、显式放置中心、球壳放置、host/guest 最近距离窗口、host/guest 离散窗口和选择器、
host/guest 多显式质心区域中心、center-specific host/guest 质心区域窗口、第一版
axis/plane 区域过滤、第一版 host/guest region 和 rejection diagnostics、fragment-pair 最近原子距离窗口、
fragment-pair 质心距离窗口、第一版 fragment type 等价标签、第一版 binding-site
region 标签、第一版 acceptance quotas、第一版 symmetry
copy-pair 签名和片段质心拓扑装配去重。
生成器逻辑仍不进入 `run.rs`。

计划：

- [x] 先按 [generator-design.zh.md](generator-design.zh.md) 固定输入输出和随机种子策略。
- [x] 显式 torsion 的 `generate gentor` 作为独立模块。
- [x] 为 `generate gentor` 增加简单自动 rotatable-bond detection。
- [x] 为生成种子增加可选轻量距离指纹去重。
- [x] 增加第一版 chemical rotor mode，处理短键、acyl-hetero 键和简单共轭中心键。
- [x] 增加第一版 RDKit 风格端点过滤和 RDKit strict 风格端帽排除近似，不把
  RDKit/Python 作为默认运行依赖。
- [x] 为 chemical rotor mode 增加第一版直接 metal-ligand 中心键 guard。
- [x] 为 chemical rotor mode 增加第一版 metal-bound donor 相邻中心键 guard。
- [x] 为 chemical rotor mode 增加第一版直接 biaryl 桥键 guard。
- [x] 为 chemical rotor mode 增加可容忍轻微拉长 5/6 元环的芳香边界 guard。
- [x] 为自动 torsion 增加中心键、中心键原子和轻量元素 pattern 的 include/exclude 过滤。
- [ ] Future/optional：引入完整 SMARTS/RDKit 级芳香边界、复杂金属配位语义和
  其他化学敏感情形的自动转子感知。
- [x] 第一版 `genmer`-like 团簇装配器作为独立模块。
- [x] 为 `genmer` 增加第一版轻量距离指纹重复装配过滤。
- [x] 为 `genmer` 增加第一版 fixed-host、显式中心、球壳半径、host/guest 和
  fragment-pair 最近原子/质心距离窗口规则。
- [x] 为 `genmer` 增加第一版多 fragment fixed-host 支持。
- [x] 为 `genmer` 增加第一版 host/guest 离散距离窗口。
- [x] 为 `genmer` 增加第一版 pair 离散多区域窗口。
- [x] 为 `genmer` 增加第一版 host/guest 选择器。
- [x] 为 `genmer` 增加第一版 host/guest 质心距离窗口。
- [x] 为 `genmer` 增加第一版 host/guest 多显式质心区域中心。
- [x] 为 `genmer` 增加第一版 center-specific host/guest 质心区域窗口。
- [x] 为 `genmer` 增加第一版 host/guest 轴向投影、轴半径和平面单侧区域过滤。
- [x] 为 `genmer` report 增加第一版 host/guest region 诊断。
- [x] 为 `genmer` report/error 增加第一版 pair/quota/dedup rejection diagnostics。
- [x] 为 `genmer` report/error 增加第一版 adaptive attempt hints。
- [x] 为 `genmer` 增加第一版片段质心拓扑去重模式。
- [x] 为 `genmer` 去重模式增加第一版 fragment type 等价标签。
- [x] 为 `genmer` 增加第一版 symmetry copy-pair 签名去重模式。
- [x] 为 `genmer` 对称模式和形状模式增加第一版 binding-site region 标签。
- [x] 为 `genmer` 增加第一版形状去重模式（`shape`），按元素对保留杂原子位置差异。
- [x] 为 `genmer` 增加第一版单候选 region occupancy requirements。
- [x] 为 `genmer` 增加第一版 accepted-frame acceptance quotas。
- [x] 为严格 `genmer` 任务增加第一版 partial output mode。
- [x] 为严格 `genmer` 任务增加可选完整重复审计制表符分隔文件（TSV）导出。
- [ ] Future/optional：为 `genmer` 增加强图同构过滤、更完整 binding-site 等价和
  更高级 host/guest 区域表达。

当前 release scope 下，`generate` 已达到可复现初始种子生成器定位：`gentor` 和
`genmer` 不再继续扩成完整构象/packing 引擎。SMARTS/RDKit 和完整图同构可在主
workflow、热化学、backend 和 release validation 稳定后再重新评估。

### 3. Shermo 与自由能

Molclus 生产流程常需要频率、热校正、熵、Gibbs 自由能和 Boltzmann 比例。
SayukiClus 现在有第一版 ORCA/Gaussian RRHO/qRRHO 回写路径，但还不能完整替代 Shermo。

计划：

- [x] 先按 [thermochemistry-interop.zh.md](thermochemistry-interop.zh.md) 定义回写格式。
- [x] 通过 `sayukiclus thermo` 加入内置 ORCA/Gaussian RRHO/qRRHO `G=` 回写。
- [x] 通过 `sayukiclus thermo import` 增加外部 Shermo/脚本 CSV/TSV 导入 helper。
- [x] 用 dopamine Gaussian 频率日志增加 Shermo 2.6 数值对照文档。
- [x] 将 dopamine Shermo 2.6 scale=1 对照精简为 `ZPE/Gcorr/G/S` 回归测试。
- [x] `isostat` 按指定 energy key 使用自由能排序。

### 4. 多阶段生产模板

当前命令组件已经足够拼出粗筛、精修、单点和聚类。xTB 预优化、CREST 采样、
ORCA DFT 优化、ORCA 高等级单点、ORCA 频率检查，以及第一版 ORCA/Gaussian
RRHO/qRRHO 自由能回写已经实现；外部 CSV/TSV 自由能导入已通过 `thermo import`
支持；Gaussian optfreq 校正和 ORCA single-point 能量组合已通过 `thermo combine`
支持。

计划：

- [x] 通过 `sayukiclus recipe write xtb-preopt` 写入 xTB 粗优化配方。
- [x] 通过 `sayukiclus recipe write crest-sample` 写入 CREST 采样配方。
- [x] 通过 `sayukiclus recipe write orca-opt` 写入 ORCA DFT 优化配方。
- [x] 通过 `sayukiclus recipe write orca-sp` 写入 ORCA 高等级单点配方。
- [x] 通过 `sayukiclus recipe write orca-freq` 写入 ORCA 频率模板。
- [x] 通过 `sayukiclus recipe write final-free-energy` 写入最终自由能配方。
- [x] 通过 `sayukiclus recipe write gaussian-optfreq` 写入标准路线 Gaussian opt/freq 模板。
- [x] 通过 `sayukiclus recipe write orca-final-sp` 写入标准路线 ORCA final SP 模板。
- [x] 通过 `sayukiclus recipe write standard-free-energy` 写入标准路线最终清理模板。
- [x] 通过 `sayukiclus thermo` 写入第一版 ORCA/Gaussian RRHO/qRRHO 回写。
- [x] 通过 `sayukiclus thermo import` 写入外部自由能导入 helper。
- [x] 通过 `sayukiclus thermo combine` 写入 SP+热校正组合 helper。
- [x] dopamine Gaussian 频率日志上的 Shermo 2.6 对比例子。

### 5. 真实服务器验证

本地 fake backend 已能覆盖命令闭环，`sayuki` 已完成 release/fake/xTB/CREST/
ORCA/Gaussian/Shermo 对照和 ASE CPU smoke；MAPLE 暂缓到有可用环境后再验。

计划：

- [x] 无 Rust 服务器安装 release binary。
- [x] fake backend smoke。
- [x] xTB smoke。
- [x] CREST smoke。
- [x] ASE smoke。

## 参考来源

- [Molclus FAQ](https://www.umsyar.com/730)
- [ResearchGate discussion](https://www.researchgate.net/post/How_to_get_the_center_structure_of_the_primary_cluster_of_a_few_conformers)
- [PMC article](https://pmc.ncbi.nlm.nih.gov/articles/PMC9482987/)
