# SayukiClus 路线图

更新日期：2026-06-10。

本文件是 SayukiClus 的当前决策源。勾选项表示已经在 `dev` 或稳定分支实现并记录；
未勾选项表示待实现、刻意暂缓，或仍需要真实服务器验证。项目主线仍是：

```text
traj.xyz -> frame jobs -> isomers.xyz -> cluster.xyz
```

## 总览

- [x] Rust CLI 已覆盖第一版 Molclus 风格主循环：拆分结构、运行后端、收集
  `isomers.xyz`、再由 `isostat` 输出 `cluster.xyz`。
- [x] `isostat` 已有 CREGEN-like 后处理核心：能量窗口、RMSD、转动常数、
  Boltzmann 权重、拓扑过滤、`subrmsd` 原子子集和 PCA report。
- [x] CREST 风格采样作为独立 `sample` 命令存在，不隐藏在 `run.rs`。
- [x] `workflow` 已支持 `run -> isostat`、`sample -> isostat`、
  `thermo -> isostat` 和纯 `isostat`。
- [x] `v0.2.0-alpha.1` 预发布、Linux release 包、安装脚本和 smoke 脚本已经完成。
- [x] `sayuki` 服务器已经记录过 release/fake/xTB/CREST/Slurm/ORCA/Gaussian/ASE
  小体系验证；ASE 为 CPU-only conda smoke，PBS 仍只有脚本/worker/collect smoke，
  没有真实 PBS 站点提交记录。
- [x] ORCA/Gaussian RRHO/qRRHO 热化学回写已经存在，包含 `thermo`、
  `[thermo]` config、`workflow --source thermo`、`thermo combine`、
  `thermo import` 和标准路线 recipe。
- [ ] 完整 Shermo parity 仍未完成；Shermo 继续作为外部对照和 companion。
- [x] `generate gentor` 已有独立实现：显式 torsion、简单自动 torsion、
  第一版 `--rotor-mode chemical`、碰撞过滤、轻量距离指纹去重、固定 seed、
  `traj.xyz` 和 report。
- [x] `generate genmer` 已有最小原型：多片段 XYZ、copies、随机刚体放置、
  片段间碰撞过滤、固定 seed、`traj.xyz` 和 report。
- [x] MLFF 方向已经启动：已有通用 ASE bridge 和 ASE-MD sampling bridge，并已在
  `sayuki` 用 CPU-only conda ASE 环境完成真实接口 smoke。
- [ ] MAPLE backend 继续暂缓，等 MAPLE CLI 接口稳定后再落地。
- [x] 用户体验方向已经转为 config-first：`sayuki.toml` 是持久任务文件，
  长 CLI 主要用于覆盖、调试、smoke 和 wrapper 内部。
- [x] `sayuki.toml` 资源配置开始转为 resources-first：普通用户写
  `[resources].jobs`、`cores_per_job`、`max_queue_jobs`、`memory_per_job` 和
  `walltime`，并可用 `[resources.xtb]`、`[resources.gaussian]`、
  `[resources.orca]`、`[resources.crest]`、`[resources.ase]` 等覆盖单个程序；
  后端原生 `parallel/pal/nprocshared` 保留为高级覆盖。
- [x] 高级程序细节优先走原生模板：CREST 3 使用 TOML input，xTB 使用
  xcontrol/input，Gaussian/ORCA 使用 `.gjf`/`.inp` 模板；SayukiClus 只保留常用
  快捷键、资源编排和 raw-args 逃生口。

## 当前短期目标

1. [x] 回到真实服务器补 ASE backend 和 ASE-MD sample smoke，并更新
   `docs/server-validation.*`。
2. [ ] 继续 generator 工作：补 `generate genmer` 的复杂放置约束、主体/客体规则
   和对称感知去重，再补金属/芳香边界的 rotor perception。
3. [ ] 补 CREST 3 TOML 和 `--crest-cinp` 在真实 CREST 上的 smoke 记录；示例已先
   改为引用 CREST 原生 TOML。
4. [ ] 补 CREGEN 分析侧的二面角 PCA + k-Means helper。
5. [ ] 等 MAPLE CLI 稳定后，再设计 `RunBackend::Maple`、`[maple]`、
   `doctor --maple` 和 fake-MAPLE 测试。

## 进度总表

- [x] Phase 1：路线图文件建立。
- [x] Phase 2：独立 `sayukiclus sample` 命令实现。
- [x] Phase 2：真实 CREST 采样在 `sayuki` 上完成基本验证。
- [x] Phase 3：`[sample]` / `[crest]` config、`--crest-input`、
  `--crest-cinp`、`--crest-runtype` 已实现。
- [ ] Phase 3：真实 CREST TOML/constraint passthrough 验证仍待完成。
- [x] Phase 4：`isostat --mode fast|cregen`、拓扑 reference、split 输出、
  report、`subrmsd` 和 PCA controls 已实现。
- [ ] Phase 4：完整二面角 PCA + k-Means 分析 helper 待实现。
- [x] Phase 5：xTB、ORCA、Gaussian、MOPAC、Open Babel 第一版 backend preset
  已实现。
- [x] Phase 5：`v0.2.0-alpha.1` 预发布和 Linux release asset 已完成。
- [x] Phase 5：Linux release binary 已在无 Rust 服务器上通过 smoke。
- [x] Phase 5：`dev` 已按用户确认推进过 alpha 相关稳定内容到 `main`。
- [x] Phase 6：MLFF roadmap、ASE bridge backend、ASE-MD sampler 已实现。
- [x] Phase 6：真实 ASE 服务器验证已完成 CPU-only conda smoke。
- [ ] Deferred：MAPLE CLI preset 待实现。
- [x] Deferred：Shermo interop/replacement 设计文档已写。
- [x] Deferred：`gentor`/`genmer` generator 设计文档已写。
- [x] 文档：中英文 wiki 首页、用户指南、CLI reference、backend/config 文档、
  troubleshooting、Molclus gap、server validation 均已建立。
- [x] 运行恢复：`run --frames`、`run --append`、`workflow --source run`
  passthrough 已实现。
- [x] 调度：Slurm/PBS scheduler MVP 已实现。
- [x] `sayuki` 上真实 Slurm xTB、ORCA opt/freq、Gaussian SP 验证已记录。
- [x] `sayuki` 上真实 CREST 采样和 dopamine CREST/gentor 复测记录已写入文档。

## 未完成清单

### CREST / CREGEN

- [ ] 不原生重写 CREST iMTD-GC；SayukiClus 继续调用外部 CREST 并做收集/后处理。
- [x] `sample` 已支持外部 CREST 风格采样。
- [ ] 完整 CREST 3 TOML schema 建模未实现；当前只支持 `--crest-input`
  透传。
- [x] `--crest-cinp` constraint 文件透传已实现。
- [ ] 自动 constraint 生成和 wall-potential helper 未实现。
- [x] CREGEN-like 核心过滤已实现：energy window、RMSD、rotational constants、
  Boltzmann、topology、`subrmsd`。
- [x] `--topology-reference` 已实现。
- [x] conformer/rotamer split 输出已实现。
- [x] CREGEN-like text report 已实现。
- [x] 距离指纹 PCA 坐标和 explained variance 已写入 report。
- [ ] 完整二面角 PCA + k-Means clustering 未实现。
- [ ] 更丰富的 CREST subprocess adapter 或 wrapper 仍待设计。

### 热化学 / Shermo

- [x] ORCA/Gaussian RRHO/qRRHO 子集已实现：ZPE、热校正、熵、焓、Gibbs、
  温压控制、频率 scaling、low-frequency floor、Grimme-style qRRHO 熵插值、
  gas-to-molar standard-state correction。
- [x] `isostat` report 已记录 energy-key 和 thermo provenance。
- [x] `thermo import` 可导入 Shermo/GoodVibes/user-script CSV/TSV 表格，
  保留原始 `E=` 并写入外部 `G=` 等 key。
- [x] `thermo combine` 已支持高精度 single-point 能量加低精度频率校正：
  例如 `G = E_ORCA + Gcorr_Gaussian`。
- [x] dopamine Gaussian qRRHO 已用 Shermo 2.6 fixture 做回归对照。
- [ ] 不把 `--energy-regex` 当 Shermo 替代品；它只能抽取数字，不能说明
  热化学模型。
- [ ] 更特殊标准态、ensemble weighting、更多真实体系 Shermo 对照仍待推进。

### Molclus Generator

- [x] `generate gentor` 显式 torsion prototype 已实现。
- [x] 简单非环 rotatable-bond 自动识别已实现。
- [x] 第一版 `--rotor-mode chemical` 已实现：跳过短中心键、酰胺样 C-N 键、
  简单共轭桥键。
- [x] 可选轻量距离指纹去重 `--dedup-thresh` 已实现。
- [ ] 金属配位、芳香体系边界、SMARTS 级精细规则仍待完善。
- [x] `generate genmer` 多片段/团簇装配 MVP 已实现。
- [x] `genmer --dedup-thresh` 第一版近似重复装配去重已实现。
- [ ] `genmer` 复杂放置区域、固定主体/客体规则、对称/片段身份感知去重仍待完善。
- [ ] 后续 generator 工作仍必须放在 `src/generate.rs` 或 `src/generate/`
  模块中，不进入 `run.rs` 或 backend adapter。

### MLFF / MAPLE

- [x] 通用 ASE bridge backend 已实现。
- [x] `[ase]` config 已实现。
- [x] 用户自带 ASE Python script 可通过环境变量接收 frame 路径和 metadata。
- [x] fake-ASE integration tests 已覆盖 `run`。
- [x] `sample --engine ase-md` 已实现。
- [x] `[ase_sample]` config 已实现。
- [x] fake ASE sampler tests 已覆盖 `sample` 和 `workflow --source sample`。
- [x] 真实 ASE optimization smoke 已在 `sayuki` 通过 CPU-only conda 环境验证。
- [x] 真实 ASE sampling smoke 已在 `sayuki` 通过 CPU-only conda 环境验证。
- [ ] MAPLE backend、`[maple]` config、`doctor --maple`、fake-MAPLE tests
  暂缓。

### Release / Server / Scheduler

- [x] Linux release documentation、private-release installer、no-Rust smoke
  script 已实现。
- [x] release archive 已包含 smoke script。
- [x] 本地/CI 可执行目标会自动跑 release smoke。
- [x] 真实 Slurm prepare/submit/collect 已在 `sayuki` 验证。
- [x] Slurm/PBS fake worker/collect integration tests 已在 CI 覆盖。
- [ ] 真实 PBS 提交待有 PBS 站点后验证，或记录站点差异。
- [ ] 队列状态 inspection 需要在更多真实 scheduler 行为验证后再做。

## 分阶段路线

### Phase 1：路线图文件

- [x] 状态：完成。
- [x] 根目录 `Plan.md` 是 CREST/CREGEN/generator/server 验证相关路线图。
- [x] `AGENTS.md` 指向 `Plan.md`，避免路线图散落在多个文档中。
- [x] 验收：路线图已提交到 `dev`，工作树干净。

### Phase 2：CREST-like Sampling Command

- [x] 状态：核心命令完成。
- [x] 状态：基础真实 CREST 服务器验证已完成。
- [x] 独立 `sayukiclus sample` 命令已实现。
- [x] CREST 不作为 `run --backend crest`，因为它是采样 workflow，不是逐帧优化器。
- [x] 默认 work root：`.sayukiclus/sample-<timestamp>/`。
- [x] `--dry-run`、`--resume`、`--keepdir` 已实现。
- [x] `--collect conformers|rotamers|both` 已实现。
- [x] 优先收集 `crest_conformers.xyz`，也支持 `crest_rotamers.xyz`。
- [x] fake CREST command 可写 `crest_conformers.xyz` 并被收集为 `sampled.xyz`。

### Phase 3：CREST Input And Constraints

- [x] 状态：CLI/config 已完成。
- [ ] 状态：真实 CREST TOML/constraint 验证待完成。
- [x] `[sample]` 和 `[crest]` config 已实现。
- [x] CLI option 覆盖 config value。
- [x] `--crest-input input.toml` 已实现。
- [x] `--crest-cinp constraints.inp` 已实现。
- [x] `--crest-runtype v3|v4|nci|entropy|screen|mdopt` 已实现。
- [x] `--crest-args` 已实现。
- [x] 进入 `.sayukiclus/sample-*` 前会解析/复制相对路径。
- [x] 文档已说明 SayukiClus 目前不自动生成 constraints。
- [ ] 真实服务器门槛：用真实 CREST 验证 TOML input 和 `--crest-cinp`。

### Phase 4：CREGEN Parity Improvements

- [x] 状态：主要过滤/report 已完成。
- [ ] 状态：更完整 cluster-analysis helper 待实现。
- [x] `isostat --mode fast|cregen` 已实现。
- [x] energy window、RMSD、rotational constants、Boltzmann、topology filter
  已实现。
- [x] topology reference/origin controls 已实现。
- [x] conformer/rotamer 输出分离已实现。
- [x] CREGEN-like text report 已实现。
- [x] `subrmsd` atom subset 已实现。
- [x] PCA controls、PCA coordinates、explained variance 已实现。
- [ ] full dihedral-angle PCA + k-Means helper 待实现。

### Phase 5：Backend, Packaging, Release

- [x] 状态：alpha 所需 first backend adapter expansion 完成。
- [x] 状态：`v0.2.0-alpha.1` 预发布完成。
- [x] xTB、ORCA、Gaussian、MOPAC、Open Babel backend preset 已实现。
- [x] backend-specific command construction 保持在 backend module，不放进
  generic scheduler。
- [x] Linux release 文档、installer、smoke script 已完成。
- [x] private GitHub release asset 下载和安装流程已记录。
- [x] 真实服务器已验证 release binary、fake、xTB、CREST、ORCA、Gaussian
  主流程。
- [x] ASE 真实服务器验证已完成 CPU-only conda smoke。

### Phase 6：MLFF Backends And Sampling

- [x] 状态：ASE bridge 和 ASE-MD bridge 已实现。
- [x] 状态：真实 ASE CPU-only 服务器 smoke 已完成。
- [x] `docs/mlff-roadmap.md` 已写。
- [x] MLFF 执行逻辑不进入 `src/run.rs`；backend-specific planning 留在
  backend module。
- [x] 通用 ASE bridge backend、`[ase]` config、fake tests 已实现。
- [x] `sample --engine ase-md`、`[ase_sample]` config、fake sampler tests
  已实现。
- [ ] MAPLE CLI backend、`[maple]` config、`doctor --maple` 待 MAPLE 接口稳定。
- [x] 真实服务器门槛：至少一次 ASE-backed optimization。
- [x] 真实服务器门槛：至少一次 ASE-backed sampling workflow。

### Phase 7：Molclus Parity And Production Validation

- [x] 状态：进行中。
- [x] `docs/molclus-gap.zh.md` / `docs/molclus-gap.en.md` 已写。
- [x] `docs/server-validation.zh.md` / `docs/server-validation.en.md` 已写。
- [x] README 和 docs index 已链接 Molclus gap / server validation。
- [x] `run --frames`、`run --append`、`workflow --source run` passthrough 已实现。
- [x] 文档已写 operational recovery loop：
  `inspect --failed -> run --frames ... --append --resume -> isostat`。
- [x] frame-list parsing、partial rerun、append merging、workflow passthrough
  已有测试。
- [x] dopamine 生产验证和 gentor/CREST 复测已写入文档。
- [x] `genmer` prototype 已实现。

### Phase 8：Config-First UX

- [x] 状态：进行中，核心体验已落地。
- [x] README Quick Start 以 `sayukiclus init --template xtb`、
  `workflow --config sayuki.toml --dry-run`、`workflow --config sayuki.toml`
  为主线。
- [x] `[resources]` 统一资源层已实现，用 `jobs`、`cores_per_job` 和
  `max_queue_jobs` 代替模板中的 `parallel/pal/nprocshared/threads`，并支持
  backend/sample 级覆盖。
- [x] ORCA/Gaussian 已支持外部 `.inp` / `.gjf` 模板文件，方便复杂生产输入
  继续由用户按原生格式维护。
- [x] docs index 引导新用户先看 user guide 和 config guide。
- [x] 用户指南已覆盖 xTB prescreen、Gaussian/ORCA refinement、CREST sampling、
  ASE bridge workflows。
- [x] `sayukiclus init --template xtb|crest|ase` 已实现。
- [x] `recipe list`、`recipe write xtb-preopt|crest-sample|orca-opt|orca-sp|
  orca-freq|gaussian-optfreq|orca-final-sp|final-free-energy|standard-free-energy`
  已实现。
- [x] `script write --config sayuki.toml --output run-sayuki.sh` 已实现。
- [x] 生成 wrapper script 保持 Linux/POSIX-only。

### Phase 9：HPC Scheduler Dispatch

- [x] 状态：Slurm MVP 已在 `sayuki` 验证；PBS 仍为 script/worker/collect smoke。
- [x] `--scheduler local|slurm|pbs` 已实现。
- [x] local 是默认路径。
- [x] Slurm/PBS array script 生成已实现。
- [x] 隐藏 `run-worker --frame-dir ...` 已实现。
- [x] `--scheduler-submit` 和 `--scheduler-collect` 已实现。
- [x] `[scheduler]` config 已实现。
- [x] 根据 `[resources].cores_per_job` 推断 per-task CPU；后端原生
  `[xtb].parallel`、`[gaussian].nprocshared`、`[orca].pal` 保留为高级覆盖。
- [x] shared-memory backend 的线程环境变量设置已实现。
- [x] fake Slurm/PBS worker/collect integration tests 已实现。
- [x] 真实 Slurm xTB/ORCA/Gaussian jobs 已在 `sayuki` prepare/submit/collect。
- [ ] 真实 PBS smoke 待有站点后验证。
- [ ] queue-status inspection 待真实 scheduler 行为更稳定后设计。

## 短期计划：Shermo Alignment And Standard Route

- [x] P0：加入 Shermo-style 独立 scale controls：
  `--zpe-scale`、`--heat-scale`、`--entropy-scale`、`--cv-scale`；
  `--freq-scale` 仍作为统一快捷选项。
- [x] P1：把 dopamine Shermo 2.6 对照做成小型 regression fixture。
- [x] P2：`thermo import` 和 `thermo combine` 支持 `source_frame` / 显式 ID 对齐。
- [x] P3：加入 Gaussian optfreq -> ORCA single-point -> `thermo combine` ->
  `isostat --energy-key G` 的标准路线 recipe/template。
- [x] P4a：实现显式 torsion `generate gentor` prototype。
- [x] P4b：实现 opt-in 简单自动 rotatable-bond detection。
- [x] P4c：实现 `--dedup-thresh` 轻量距离指纹去重。
- [x] P4d：实现第一版 `--rotor-mode chemical`。
- [x] P4e：实现第一版 `generate genmer`，支持 fragment copies、随机刚体装配、
  碰撞过滤、固定 seed 和 report。
- [x] P4f：回到真实服务器做 ASE CPU-only smoke。
- [x] P4g：实现 `generate genmer --dedup-thresh` 轻量重复装配去重。
- [ ] P4h：继续 metal/aromatic rotor 边界和 `genmer` 复杂放置/主体客体规则。

## 测试计划

- [x] Unit tests 覆盖 sample command planning、CREST output discovery、config precedence、
  constraint path handling、reference topology、`subrmsd`、PCA report、frame-list parser。
- [x] Integration tests 覆盖 fake CREST、sample、sample -> isostat、workflow、
  isostat PCA report、fake ASE backend、fake ASE sampler、Slurm/PBS fake worker/collect。
- [x] CLI integration tests 按命令族拆分。
- [x] release smoke 可用本地 binary 跑 `scripts/smoke-release.sh`。
- [x] server validation smoke 可用本地 binary 跑 `scripts/server-validation-smoke.sh`。
- [x] generator tests 覆盖显式 torsion、自动 torsion、chemical rotor mode、
  fixed seed、碰撞过滤、轻量几何去重、report。
- [ ] CLI smoke：真实 `sayukiclus doctor --crest --strict`。
- [x] Server acceptance：真实 ASE CPU-only optimization smoke。
- [x] Server acceptance：真实 ASE CPU-only sampling smoke。
- [ ] Future MLFF smoke：fake/real MAPLE CLI。
- [x] Generator tests：`genmer` seed replay、frame 数限制、碰撞过滤、
  原子顺序保持、report/comment provenance。

## 资料来源

- [x] CREST command、runtype、CREGEN keywords：
  <https://crest-lab.github.io/crest-docs/page/documentation/keywords.html>
- [x] CREST 3 TOML input model：
  <https://crest-lab.github.io/crest-docs/page/documentation/inputfiles.html>
- [x] Standard iMTD-GC workflow and CREGEN thresholds：
  <https://crest-lab.github.io/crest-docs/page/examples/example_1.html>
- [x] Constraint behavior and `--cinp`：
  <https://crest-lab.github.io/crest-docs/page/examples/example_4.html>
- [x] ASE optimizer and calculator docs：
  <https://ase-lib.org/ase/optimize.html>
- [x] ASE calculator interface docs：
  <https://ase.gitlab.io/ase/ase/calculators/calculators.html>
- [x] MAPLE installation、quick start、input/output、optimization docs：
  <https://www.maplechem.org/tutorials/installation.html>,
  <https://www.maplechem.org/tutorials/quickstart.html>,
  <https://www.maplechem.org/tutorials/input_output.html>,
  <https://www.maplechem.org/tasks/opt/optimization.html>
- [x] Public Molclus FAQ：
  <https://www.umsyar.com/730>
- [x] Public discussion of Molclus backend/clustering behavior：
  <https://www.researchgate.net/post/How_to_get_the_center_structure_of_the_primary_cluster_of_a_few_conformers>
- [x] Literature example using Molclus `gentor`, MOPAC PM7, and `isostat`：
  <https://pmc.ncbi.nlm.nih.gov/articles/PMC9482987/>

## 假设

- [x] 新功能先落在 `dev`。
- [x] `main` 保持稳定 release 分支。
- [x] 第一版 sampling 调用外部 CREST binary，不重写 CREST iMTD-GC。
- [x] `sample` 保持独立命令；CREST 不隐藏成 `run --backend crest`。
- [x] `reference/python/` 只保留为参考，不新增功能。
- [x] MLFF 先调用外部 Python/MAPLE 工具；不在 Rust core 内嵌模型推理。
- [x] 生产目标仍是 Linux/POSIX 服务器；Windows wrapper 暂不做。
