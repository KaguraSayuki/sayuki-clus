# SayukiClus 与 Molclus 差距对照

更新日期：2026-06-08。

本文只比较公开可见的 Molclus 工作流和当前 SayukiClus 能力。SayukiClus 不依赖
Molclus、BaneTask、BaneLib，也不复制任何私有实现。

## 总览

| 能力 | Molclus 常见做法 | SayukiClus 当前状态 | 下一步 |
| --- | --- | --- | --- |
| 任意目录运行 | 传统工作流常要求文件放在 Molclus 工作目录或按其目录约定组织。 | 已实现。工作文件默认在当前目录 `.sayukiclus/`。 | 保持。 |
| 主循环 | `traj.xyz -> isomers.xyz -> cluster.xyz`。 | 已实现：`run -> isostat` 或 `workflow --source run`。 | 上服务器验证。 |
| 构象生成 | `gentor` 生成构象，`genmer` 生成团簇/多聚体。 | 未实现。可用外部 CREST、ASE-MD 或用户工具生成输入。 | 先写设计，再独立实现生成器模块。 |
| 逐帧外部程序 | 可调用 Gaussian、ORCA、MOPAC、xTB、Open Babel 等。 | 已有 xTB、ORCA、Gaussian、MOPAC、Open Babel、ASE bridge 和 generic command。 | 真实服务器验证。 |
| 采样 | Molclus 可接受第三方采样结果；CREST 负责自己的采样逻辑。 | `sample` 可调用 CREST 或 ASE-MD 并收集 multi-frame XYZ；`recipe write crest-sample` 已覆盖命名 CREST 采样阶段。 | 真实 CREST/ASE 验证。 |
| `isostat` / CREGEN-like 后处理 | 按能量和结构差异去重、排序、输出 cluster。 | 已有能量阈值、能量窗口、RMSD、转动常数、Boltzmann、拓扑过滤、PCA 报告。 | 补更完整的分析报告和回炉文档。 |
| 多阶段精修 | 常见流程是半经验粗筛，再 DFT 优化/频率/单点，最后按自由能排序。 | 组件已有，`recipe write xtb-preopt` 覆盖 xTB 粗筛阶段，`recipe write crest-sample` 覆盖 CREST 采样阶段，`recipe write orca-opt` 覆盖 ORCA DFT 优化阶段，`recipe write orca-sp` 覆盖 ORCA 高等级单点阶段，`recipe write orca-freq` 覆盖 ORCA 频率检查阶段，`recipe write final-free-energy` 覆盖 ORCA RRHO/qRRHO `G=` 回写和最终排序。内置 thermo 配置后也可解析 Gaussian 频率日志。 | 用真实工具验证完整链条。 |
| 自由能/热化学 | 常和 Shermo 等工具配合，把热校正/自由能用于排序。 | 已有第一版 `thermo` ORCA/Gaussian RRHO/qRRHO 回写；完整 Shermo parity、更特殊的标准态变体和 ensemble 行为尚未替代。 | 用真实 ORCA/Gaussian/Shermo 案例验证。 |
| 失败恢复 | 用户可检查失败任务并手动回炉。 | 已有 `inspect --failed`、`run --frames`、`run --append` 和 workflow 透传。 | 用真实长任务验证。 |
| 任务记录 | Molclus 有自己的目录和中间文件约定。 | 每个 frame 有 `status.json`，run root 有 `manifest.json`。 | 用长任务验证记录。 |
| 发布安装 | Molclus 为独立程序包。 | 已有 Linux prerelease binary 和 installer。 | 在无 Rust 服务器验证 release。 |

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

SayukiClus 目前不生成 torsion scan 初始构象，也不生成团簇/多聚体初始结构。
这不是 `run.rs` 应该承担的职责。

计划：

- [x] 先按 [generator-design.zh.md](generator-design.zh.md) 固定输入输出和随机种子策略。
- [ ] `gentor`-like 扭转生成器作为独立模块。
- [ ] `genmer`-like 团簇装配器作为独立模块。

### 3. Shermo 与自由能

Molclus 生产流程常需要频率、热校正、熵、Gibbs 自由能和 Boltzmann 比例。
SayukiClus 现在有第一版 ORCA/Gaussian RRHO/qRRHO 回写路径，但还不能完整替代 Shermo。

计划：

- [x] 先按 [thermochemistry-interop.zh.md](thermochemistry-interop.zh.md) 定义回写格式。
- [x] 通过 `sayukiclus thermo` 加入内置 ORCA/Gaussian RRHO/qRRHO `G=` 回写。
- [ ] 增加外部 Shermo/脚本导入 helper 和经验证对比例子。
- [x] `isostat` 按指定 energy key 使用自由能排序。

### 4. 多阶段生产模板

当前命令组件已经足够拼出粗筛、精修、单点和聚类。xTB 预优化、CREST 采样、
ORCA DFT 优化、ORCA 高等级单点、ORCA 频率检查，以及第一版 ORCA/Gaussian
RRHO/qRRHO 自由能回写已经实现；完整 Shermo parity 和更广泛导入 helper 仍未完成。

计划：

- [x] 通过 `sayukiclus recipe write xtb-preopt` 写入 xTB 粗优化配方。
- [x] 通过 `sayukiclus recipe write crest-sample` 写入 CREST 采样配方。
- [x] 通过 `sayukiclus recipe write orca-opt` 写入 ORCA DFT 优化配方。
- [x] 通过 `sayukiclus recipe write orca-sp` 写入 ORCA 高等级单点配方。
- [x] 通过 `sayukiclus recipe write orca-freq` 写入 ORCA 频率模板。
- [x] 通过 `sayukiclus recipe write final-free-energy` 写入最终自由能配方。
- [x] 通过 `sayukiclus thermo` 写入第一版 ORCA/Gaussian RRHO/qRRHO 回写。
- [ ] 外部自由能导入 helper 或经验证的 Shermo/脚本对比例子。

### 5. 真实服务器验证

本地 fake backend 已能覆盖命令闭环，但真实服务器验证还没完成。

计划：

- [ ] 无 Rust 服务器安装 release binary。
- [ ] fake backend smoke。
- [ ] xTB smoke。
- [ ] CREST smoke。
- [ ] ASE smoke。

## 参考来源

- [Molclus FAQ](https://www.umsyar.com/730)
- [ResearchGate discussion](https://www.researchgate.net/post/How_to_get_the_center_structure_of_the_primary_cluster_of_a_few_conformers)
- [PMC article](https://pmc.ncbi.nlm.nih.gov/articles/PMC9482987/)
