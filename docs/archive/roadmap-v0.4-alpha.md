# SayukiClus 路线图

更新日期：2026-06-11。

本文件是 SayukiClus 的当前决策源。下一阶段目标不是复刻 Molclus 的全部习惯，
而是把 Molclus 值得保留的“把多程序生产流程串起来”的能力，改造成 SayukiClus
自己的 config-first、project-first、可检查、可恢复、可复现体验。

当前稳定主线仍是：

```text
traj.xyz/input.xyz -> sample/run -> isomers.xyz/sampled.xyz -> isostat -> cluster.xyz
```

v0.4 alpha 主线已经把它提升为：

```text
sayuki.project.toml -> stage list/plan/run/submit/collect -> final report
```

## v0.4 alpha 设计原则

- [x] 保留 Molclus 精髓：一条命令链串起 CREST/xTB/Gaussian/ORCA/Shermo-like
  热化学和 CREGEN-like 后处理。
- [x] 不保留 Molclus 反人类部分：不要求用户背长命令、不靠神秘工作目录猜状态、
  不把所有设置塞进一个巨大配置文件、不把程序原生输入格式重新发明一遍。
- [x] SayukiClus 管流程、路径、资源、调度、收集、失败恢复和报告。
- [x] 程序细节优先交给原生模板：CREST 3 TOML、xTB xcontrol/input、
  Gaussian `.gjf`、ORCA `.inp`。
- [x] 资源配置优先走 `[resources]` 和 `[resources.<program>]`；后端原生
  `parallel`、`pal`、`nprocshared` 只作为高级覆盖。
- [x] 程序路径和账号私有环境优先走可读的多行 `setup` 片段，例如
  `ORCA_HOME`、`GAUSSIAN_HOME`、`XTBHOME`，不要求用户把复杂
  `PATH/LD_LIBRARY_PATH/source` 写进一行 `bin`。
- [x] 标准高精度生产路线默认是 Gaussian 低/中精度 `optfreq` + ORCA 高精度
  single-point + `thermo combine`；纯 ORCA optfreq 是没有 Gaussian 时的 fallback，
  纯 Gaussian 是最省心路线，不是主推高精度路线。
- [x] 真实计算默认走 Slurm/PBS/local scheduler，不占满登录节点。

## 当前已完成能力

- [x] Rust CLI 主循环：拆分 frame、运行后端、收集 `isomers.xyz`、`isostat`
  输出 `cluster.xyz`。
- [x] `workflow` 支持 `run -> isostat`、`sample -> isostat`、
  `thermo -> isostat` 和纯 `isostat`。
- [x] xTB、ORCA、Gaussian、MOPAC、Open Babel 第一版 backend preset 已实现。
- [x] CREST 作为独立 `sample` 命令实现，不隐藏成 `run --backend crest`。
- [x] `isostat` 已实现 CREGEN-like 核心：energy window、RMSD、rotational
  constants、Boltzmann、topology、`subrmsd`、PCA report。
- [x] ORCA/Gaussian RRHO/qRRHO 子集已实现，包含 `thermo gaussian/orca`、
  `thermo import`、`thermo combine` 和 `workflow --source thermo`。
- [x] `generate gentor` 已有显式 torsion、简单自动 torsion、chemical rotor mode、
  直接 metal-ligand 中心键 guard、碰撞过滤、距离指纹去重、固定 seed 和 report。
- [x] `generate genmer` 已有多片段/copies/随机刚体放置/碰撞过滤/固定 seed/report
  MVP，并有轻量重复装配去重、单/多 fragment fixed-host 放置、显式放置中心和球壳半径放置。
- [x] ASE bridge 和 ASE-MD sample bridge 已实现，并在 `sayuki` 上完成 CPU-only
  conda smoke。
- [x] Slurm/PBS scheduler MVP 已实现；Slurm 已在 `sayuki` 真实 submit/collect，
  PBS 仍只有脚本/worker/collect smoke。
- [x] `v0.2.0-alpha.1` release、Linux 安装脚本和 no-Rust smoke 已完成。
- [x] `sayuki` 服务器已记录 release/fake/xTB/CREST/ORCA/Gaussian/ASE 小体系验证。
- [x] `[run].setup`、各 run 后端 `[xtb]/[orca]/[gaussian]/[mopac]/[openbabel]/[ase].setup`
  以及采样 `[sample]/[crest]/[ase_sample].setup` 已支持多行 shell 环境片段，
  并进入 config 文档、init/recipe 和项目模板。
- [x] 文档已建立：CLI/config/user guide/backends/server validation/Molclus gap/
  thermochemistry/Shermo comparison/generator design。

## v0.4 alpha 已完成目标

### P0：重写路线图并固定产品方向

- [x] `Plan.md` 改为中文 v0.3 项目化路线图。
- [x] 明确 SayukiClus 不做 Molclus clone，而做更好用的流程包装层。
- [x] 明确标准生产路线：CREST/xTB sampling -> Gaussian optfreq ->
  ORCA high-level SP -> `thermo combine` -> final `isostat --energy-key G`。
- [x] 明确快速路线：`lab-quick` 只做 CREST/GFN2-xTB 采样和粗筛，不进入
  Gaussian/ORCA。
- [x] 明确排序规则：CREST/xTB 阶段显式按 `E`；进入 Gaussian/ORCA 后，只要
  XYZ comment 已有 `G`/free-energy 热化学键，默认排序优先使用热化学数据。
- [x] 明确原生模板优先：CREST TOML、xTB xcontrol、Gaussian gjf、ORCA inp。

### P1：项目模板生成器

目标：用户不用从零复制多个文件，而是生成一个完整项目目录。

```bash
sayukiclus project init lab-gaussian-orca -o dopamine-job
sayukiclus project init lab-quick -o quick-job
```

应生成：

```text
sayuki.project.toml
00-crest-100c.toml
01-gaussian-optfreq.toml
02-orca-final-sp.toml
03-gaussian-thermo.toml
04-combine-free-energy.toml
05-final-isostat.toml
templates/
  crest-imtd-gc-100c.toml
  gaussian-pbe0-631gdp-dcm.gjf
  orca-wb97mv-def2-tzvpp-smd-dcm.inp
  xtb-preopt.xcontrol
run-fast.sh
README.zh.md
```

快速模板生成：

```text
sayuki.project.toml
00-crest-xtb.toml
templates/
  crest-imtd-gc-100c.toml
  xtb-preopt.xcontrol
run-quick.sh
README.zh.md
```

验收：

- [x] `project init` 支持 `--force`、`--print`、`-o/--output`。
- [x] 默认不覆盖已有文件。
- [x] 输出目录里的 `workflow --config 00-crest-100c.toml --dry-run` 能通过。
- [x] `project init lab-quick` 能生成只含 CREST/xTB 的快速粗筛项目。
- [x] 生成的 `sayuki.project.toml` 能索引每个 stage。
- [x] CLI help、docs/config、docs/user-guide 记录入口。

### P2：项目级 stage runner

目标：用户记住 `stage`，而不是记住 `workflow/thermo/isostat/run` 的组合顺序。

推荐形态：

```bash
sayukiclus stage list
sayukiclus stage plan crest
sayukiclus stage dry-run crest
sayukiclus stage run crest
sayukiclus stage submit gaussian-optfreq
sayukiclus stage collect gaussian-optfreq
sayukiclus stage run gaussian-thermo
sayukiclus stage run combine-free-energy
sayukiclus stage run final-isostat
sayukiclus stage run final
sayukiclus stage failed gaussian-optfreq
sayukiclus stage retry gaussian-optfreq --failed
```

设计要求：

- [x] 默认读取 `sayuki.project.toml`。
- [x] `stage list` 显示 stage 名、config、command、summary、scheduler。
- [x] `stage dry-run <name>` 根据 stage command 调用现有 `workflow/thermo/isostat`
  dry-run，不复制执行逻辑。
- [x] `stage run <name>` 运行本地或非 scheduler 阶段。
- [x] `stage submit <name>` 对 `workflow` scheduler 阶段追加 `--scheduler-submit`。
- [x] `stage collect <name>` 对 `workflow` scheduler 阶段追加 `--scheduler-collect`。
- [x] `stage failed <name>` 和 `stage retry <name> --failed` 作为 P2b，封装
  `inspect --failed` 与 `run --frames ... --append --resume`。
- [x] `stage run final` / `stage run standard-free-energy` 作为内置标准收尾链，
  顺序运行 `gaussian-thermo -> combine-free-energy -> final-isostat`。

### P3：project doctor 和模板 lint

目标：把容易出错的生产设置提前报出来，而不是等队列跑废。

推荐入口：

```bash
sayukiclus doctor --project
sayukiclus template check templates/gaussian-pbe0-631gdp-dcm.gjf
sayukiclus template check templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp
```

检查项：

- [x] stage config 指向的输入/模板/输出路径是否连得上；`doctor --project`
  会按 stage 顺序识别“前序 stage 产物”与真实缺失文件。
- [x] `[resources.gaussian].cores_per_job`、Gaussian `%NProc`/`%NProcShared`、
  `[gaussian].mem` 是否一致或明确说明覆盖关系；`doctor --project`
  会检查 `{nproc}`/`{nprocshared}`/`{mem}` 占位符、常见大小写/空格写法的字面
  Link0 行和 scheduler memory。
- [x] `[resources.orca].cores_per_job`、ORCA `%pal nprocs`、`%maxcore` 是否一致；
  `doctor --project` 会检查 `{pal}`、字面 `%pal nprocs` 和
  `%maxcore * pal <= scheduler memory`。
- [x] CREST TOML 中的 `chrg/uhf` 是否被 `[sample].charge/uhf` 命令行覆盖；
  `doctor --project` 会在两边不一致时给出 WARN。
- [x] Gaussian GenECP 模板中只有第四周期及以后元素进入 SDD/ECP 组；1-3 周期
  元素仍使用轻元素基组。
- [x] Gaussian/ORCA/CREST/xTB 的 charge、multiplicity、uhf 在各阶段是否一致；
  `doctor --project` 会比较显式设置，并用 `uhf + 1` / `multiplicity - 1`
  做 CREST/xTB 与 Gaussian/ORCA 的轻量交叉检查。
- [x] ORCA single-point stage 是否读取前序 optfreq 几何；`doctor --project`
  会识别 Gaussian 或 ORCA `opt/freq` stage 产物，并拒绝 ORCA SP 误读
  xTB/CREST 输出。Gaussian optfreq 后直接进入 `thermo`/`isostat` 的两段式流程
  不会被强制要求再接高精度单点。
- [x] `thermo combine` 是否明确写出 `G = E_high + Gcorr_low` 的 provenance；
  comment/report 会写 `thermo_output_key` 和 `thermo_formula`。

### P4：标准热化学路线一等公民化

目标：让 Gaussian optfreq + ORCA SP + combine 变成一条显式路线，而不是用户手拼。

- [x] `stage run final` 或 `stage run standard-free-energy` 可连续执行 thermo
  gaussian、thermo combine、final isostat。
- [x] final report 明确写：
  `G = E_ORCA(wB97M-V/def2-TZVPP/SMD) + Gcorr_Gaussian(PBE0/.../IEFPCM)`。
  `thermo combine` 支持 `sp_method_label` 和 `correction_method_label`，并在 comment/report
  写出 `thermo_formula_detail`。
- [x] `isostat` report 汇总 thermo provenance、cluster/member/weight 信息；
  `[provenance]` 会输出 `energy_keys`、`observed_energy_keys`、thermo metadata
  和 combine formula，`[clusters]` 会输出 member frames/energies 和
  Boltzmann weight。
- [x] 文档明确 ORCA optfreq fallback、纯 Gaussian lazy route 和标准 production
  route 的区别；`docs/cli-reference.*.md`、`docs/user-guide.*.md`、
  `docs/thermochemistry-interop.zh.md` 和 `examples/lab-production/README.zh.md`
  都按 Gaussian optfreq + ORCA SP 为标准生产线记录。

### P5：失败恢复人话化（已并入 P2b）

目标：不让用户手写 frame 列表，除非调试。

```bash
sayukiclus stage failed gaussian-optfreq
sayukiclus stage retry gaussian-optfreq --failed
sayukiclus stage collect gaussian-optfreq
```

实现边界：

- [x] 读取 stage config 的 workdir 和 workflow source。
- [x] 复用 `inspect_run` 获取失败 frame。
- [x] retry 时转成现有 `workflow --frames ... --append --resume`；Slurm/PBS
  阶段自动追加 `--scheduler-submit`，之后仍用 `stage collect` 收集。
- [x] 不改变底层 `run` 的恢复语义。

## v0.4 后续功能 Backlog

### CREST / CREGEN

- [x] 真实 CREST 3 TOML passthrough smoke。
- [x] 真实 `--crest-cinp` constraint smoke。
- [x] 二面角 PCA + k-Means report helper。
- [x] 自动 constraint 生成和 wall-potential helper。
  - 2026-06-11 `sayuki` / CREST 3.0.2 实测：TOML passthrough +
    外部 `$fix` `--crest-cinp` smoke 通过；`$constrain`/`$wall` 经
    CREST `--cinp` 在 `-dry` parse 阶段触发 CREST 3.0.2 内部分配错误或
    segfault，暂按站点兼容性风险记录。
- [ ] 不原生重写 CREST iMTD-GC。

### Molclus Generator

- [x] 当前 release scope：`generate gentor` / `generate genmer` 已达到“可复现初始
  种子生成器”定位；后续只做 bugfix、文档和明显入口补齐，不继续把 generator
  扩成完整构象/装配引擎。
- [x] `gentor` release scope：显式 torsion、简单 auto torsion、轻量 chemical
  guard、include/exclude 和可复现输出已完成。
  - [x] 第一版 metal-ligand guard：chemical mode 跳过中心键包含金属原子的
    自动 torsion。
  - [x] 第一版芳香边界 guard：chemical mode 跳过直接 biaryl 桥键、
    aryl-hetero 和 aryl-vinyl/carbonyl 类共轭边界，保留 aryl-alkyl 单键。
  - [x] 第一版 acyl-hetero guard：chemical mode 跳过 C(=O)-N/O/S 类
    amide/ester/thioester 边界。
  - [x] 自动 torsion 中心键 include/exclude 过滤：`--auto-include-bonds` /
    `--auto-exclude-bonds` 和 `[gentor]` 对应配置。
  - [x] 第一版自动 torsion 原子 include/exclude 过滤：`--auto-include-atoms` /
    `--auto-exclude-atoms` 和 `[gentor]` 对应配置，按中心键触碰的原子筛选。
  - [x] 宽容芳香环边界 guard：chemical mode 能识别轻微拉长/粗糙几何的
    5/6 元芳香环，减少 aryl 边界自动 torsion 漏过滤。
  - [x] 更细金属配位 rotor filter：区分直接 metal-ligand、配位邻近桥键和
    普通有机单键，减少配位结构误转动。
  - [x] 轻量 SMARTS-like/元素邻接 pattern rotor controls：不用引入重依赖，
    支持按元素、邻接和中心键模式 include/exclude 自动 torsion。
- [x] `genmer` release scope：刚体片段装配、fixed host、shell/region/distance
  约束、quota、partial output、基础 dedup/report 和可复现输出已完成。
  - [x] 第一版 `--fixed-fragment` / `host_fragment`：固定一个 1-based
    fragment type 的单个 copy，其余片段围绕该主体质心随机放置。
  - [x] 第一版 `--fixed-fragments` / `[genmer].fixed_fragments`：固定多个
    单 copy fragment type，并让非固定片段默认围绕 fixed hosts 的合并原子质心放置。
  - [x] 第一版 `--min-radius` / `--max-radius`：将非固定片段质心限制在
    origin 或 fixed host 周围的球壳范围内。
  - [x] 第一版 `--placement-center` / `[genmer].placement_center`：显式指定
    随机盒/球壳放置中心，不必依赖 origin 或 fixed host 质心。
  - [x] 第一版 host/guest 最近距离窗口：`--host-guest-min-distance` /
    `--host-guest-max-distance` 约束每个 guest copy 与任一 fixed host 的最近原子距离。
  - [x] 第一版 host/guest 离散多区域窗口：`--host-guest-distance-window`
    允许每个 guest copy 与 fixed host 的最近原子距离落在多个离散窗口之一。
  - [x] 第一版 host/guest 选择器：`--host-guest-hosts` /
    `--host-guest-guests` 可将 host/guest 距离窗口限制到指定 fragment type。
  - [x] 第一版 host/guest 质心距离窗口：`--host-guest-centroid-min-distance` /
    `--host-guest-centroid-max-distance` 和 `--host-guest-centroid-window`
    约束每个 guest copy 的质心到指定 fixed host 质心的粗粒度区域。
  - [x] 第一版 fragment-type pair 最近距离窗口：`--pair-min-distance` /
    `--pair-max-distance` 约束任意两类 fragment copy 之间的最近原子距离。
  - [x] 第一版 fragment-type pair 质心距离窗口：`--pair-centroid-min-distance` /
    `--pair-centroid-max-distance` 约束任意两类 fragment copy 之间的质心距离。
  - [x] 第一版显式 pair 多区域窗口：`--pair-distance-window` /
    `--pair-centroid-window` 允许同一 fragment-type pair 有多个离散距离区域。
  - [x] 多中心 host/guest region centers：允许 guest 片段落入多个显式中心或
    host-derived center 的任一区域。
  - [x] host/guest axis/plane regions：支持围绕 host 轴向、平面一侧或投影距离的
    第一版区域筛选。
  - [x] region report 诊断：记录每个区域规则命中/拒绝统计，方便调参。
  - [x] center-specific host/guest region windows：允许每个显式区域中心携带自己的
    guest 质心距离窗口，表达多个 cavity/pocket 的不同半径范围。
  - [x] region occupancy requirements：第一版支持按 all、region index/label 或
    site label 要求单个候选结构内至少有 N 个 selected guest 命中对应区域。
- [x] `genmer` 对称/片段身份感知去重 release scope。
  - [x] 第一版 `--dedup-mode fragment`：按 fragment type pair 分组距离指纹，
    减少不同片段类型被全局距离排序误混的情况。
  - [x] 第一版 `--dedup-mode centroid`：按 fragment type pair 分组片段质心距离，
    忽略刚体片段自身取向和同种 copy 编号交换，用于装配拓扑去重。
  - [x] fragment symmetry labels：第一版支持 fragment type 等价标签，让
    `dedup-mode fragment/centroid` 可把用户声明为同一标签的片段类型按同一身份处理。
  - [x] `--dedup-mode symmetry`：第一版按 fragment type/label 分组每对
    fragment copy 的原子距离签名，处理同种 copy 交换和简单 atom order 对称。
  - [x] binding-site equivalence dedup：第一版支持显式 host/guest region 的
    等价标签，并在 `dedup-mode symmetry` 中使用 site-local 指纹。
- [x] `genmer` 大体系输出数量控制和诊断。
  - [x] acceptance quotas：第一版支持按 all、fragment type/label 和
    host/guest region index/label 限制 accepted frame 配额。
  - [x] partial output mode：`--allow-partial` 允许 max attempts 用尽后写出
    已接受的非空部分结果，便于严格约束大体系先继续后处理。
  - [x] rejection diagnostics：细分碰撞、host/guest、pair、region、quota、dedup
    等拒绝原因。
  - [x] adaptive attempt hints：根据拒绝比例提示应放宽的参数或增加
    attempts。
- [x] generator 支持 `--config` 和项目 stage，`doctor --project` 可检查
  `generate -> run/isostat` 的产物连线。
- [ ] Future/optional：完整 SMARTS 或 RDKit 级 rotor perception、复杂金属配位
  语义、SMARTS 级芳香/共轭边界、片段内部图同构、完整 binding-site 等价和更强
  host/guest 区域表达；这些不作为当前 release blocker。

### 热化学 / Shermo

- [x] dopamine Gaussian qRRHO 已用 Shermo 2.6 fixture 做回归对照。
- [x] 更特殊标准态、浓度和 ensemble weighting 行为。
  - [x] concentration standard states：显式浓度/标准态输入、metadata 写回和文档。
  - [x] ensemble weighting：按 `G` 或指定 energy key 做第一版 Boltzmann ensemble
    汇总输出。
- [x] 不规划 GAMESS/CP2K 等额外热化学 parser；主线保持 ORCA/Gaussian + 外部表格导入。

### MLFF / MAPLE

- [x] ASE backend 和 ASE-MD sampler 已实现。
- [x] 真实 ASE CPU-only smoke 已完成。
- [x] ASE-MD sampler 已支持收集后 `sample_stride` 抽帧，并把 temperature、
  timestep、friction、model、seed、device 写入采样输出和 `isostat` report
  provenance。
- [x] 第一版 MAPLE CLI run backend：`RunBackend::Maple`、`[maple]`、
  `doctor --maple`、fake-MAPLE tests。
- [x] MAPLE `freq` 默认写出 fallback 几何；TS/IRC/NEB/scan 明确不支持、
  不规划。
- [x] `doctor --ase` 可对直接 Python 可执行文件做 `import ase` / version
  preflight；自定义命令或非 Python wrapper 会给出 warning 并跳过 import 探测。
- [ ] 真实 MAPLE CLI/server smoke 暂缓：当前目标机器没有可用 MAPLE 环境；
  等有合适目标环境后再补真实验证和 GPU setup 文档。
- [x] 不在 Rust core 内嵌 Python/模型/GPU 推理环境。

### Scheduler / Server

- [x] Slurm 真实 submit/collect 已在 `sayuki` 通过。
- [x] PBS fake script/worker/collect 已有测试。
- [ ] 真实 PBS 提交待有 PBS 站点后验证。
- [ ] queue/status inspection 在更多真实 scheduler 行为验证后设计。

## 文档计划

- [x] 更新 `docs/user-guide.zh.md`：以 `project init` 和 `stage` 为主入口。
- [x] 更新 `docs/config.zh.md`：解释 project file、stage file、native template 三层。
- [x] 更新 `docs/cli-reference.zh.md` / `.en.md`：补 `project` 和后续 `stage`。
- [x] 更新 `docs/molclus-gap.zh.md`：强调“保留流程精髓，去掉反人类交互”。
- [x] 更新 `docs/dopamine-production.zh.md`：用 project/stage 写最快路径。
- [x] 中英文 docs 同步；`config`、`user-guide`、`cli-reference` 和
  `molclus-gap` 已同步 project/stage 主入口，生产示例可先中文优先。

## 测试计划

- [x] `project init` integration test：生成完整目录、拒绝覆盖、`--force` 覆盖、
  `--print` 不写文件。
- [x] `stage list/dry-run` integration test：读取项目索引，调用对应 dry-run。
- [x] `stage submit/collect` fake scheduler test：复用 fake Slurm `sbatch`、
  `run-worker` 和 `stage collect`。
- [x] `doctor --project` unit/integration tests：资源/模板冲突、缺文件、GenECP 元素分组。
- [x] 保持现有命令族测试：`run`、`sample`、`workflow`、`thermo`、`isostat`、
  `generate` 不因 project 层变化回归。
- [x] 本轮阶段提交前运行：

```bash
cargo fmt -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## 分支与发布

- [x] 新功能先落在 `dev`。
- [x] `main` 保持稳定 release 分支。
- [x] v0.4 alpha release scope 已在 `dev` 经用户确认，准备作为
  `v0.4.0-alpha.1` 合入 `main` 并发布 prerelease。
- [ ] 发布包继续面向 Linux/POSIX 服务器；Windows wrapper 暂不做。
- [x] 删除旧 `reference/python/` 原型；Python 只保留外部桥接示例，不再作为第二套实现。
