# 用户指南

## SayukiClus 做什么

SayukiClus 用来协调构象搜索、优化、聚类工作流，而且不要求输入文件放在程序
目录里。核心任务是：

1. 把结构拆到当前目录下的工作目录。
2. 调用外部优化器、采样器或桥接脚本。
3. 收集 multi-frame XYZ。
4. 用 CREGEN-like 规则去重、排序、筛选结构。

它不替代 xTB、CREST、ORCA、Gaussian、MOPAC、Open Babel、ASE 或 Shermo，而
是给这些程序提供一个可复现的调度和后处理入口。

推荐把稳定参数写入 [配置文件](config.zh.md)，再用少量 CLI 参数做临时覆盖。完整
选项、默认值和别名见 [CLI 参考](cli-reference.zh.md)。

## 安装

私有仓库 prerelease binary：

```bash
gh auth login
scripts/install-release.sh v0.3.0-alpha.1 --prefix ~/.local --force
```

源码运行：

```bash
cargo test
cargo run -- --help
cargo run -- isostat -i examples/isomers.xyz -o /tmp/cluster.xyz
```

如果 shell 找不到 `cargo`，可以使用绝对路径：

```bash
/Users/hikarisakurai/.cargo/bin/cargo test
```

## 推荐使用方式

如果要走组内常见的 Gaussian/ORCA 标准生产链，最快入口是先生成项目目录：

```bash
sayukiclus project init lab-gaussian-orca -o dopamine-job
cd dopamine-job
cp /path/to/input.xyz input.xyz
$EDITOR templates/gaussian-pbe0-631gdp-dcm.gjf
$EDITOR templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp
sayukiclus stage list
sayukiclus stage dry-run crest
```

这个目录会包含 `sayuki.project.toml`、多个阶段 TOML、CREST/xTB/Gaussian/ORCA
原生模板和 `run-fast.sh`。`sayukiclus stage ...` 会读取项目索引并调用底层
`workflow`、`thermo` 或 `isostat`；阶段文件和 wrapper 仍保留，方便检查和手动调试。
逐帧阶段失败后，优先用 `sayukiclus stage failed <阶段名>` 看失败帧，再用
`sayukiclus stage retry <阶段名> --failed` 回炉；Slurm/PBS 阶段回炉完成后继续
`sayukiclus stage collect <阶段名>`。Gaussian optfreq 和 ORCA single-point 都收集
完成后，用 `sayukiclus stage dry-run final` 审核收尾链，再用
`sayukiclus stage run final` 顺序执行 Gaussian 热化学回写、ORCA+Gaussian 自由能拼接
和最终 `isostat`。

只想快速做 CREST/GFN2-xTB 粗筛时，用 quick 模板：

```bash
sayukiclus project init lab-quick -o quick-job
cd quick-job
cp /path/to/input.xyz input.xyz
sayukiclus stage dry-run crest-xtb
sayukiclus stage run crest-xtb
```

quick 模板只生成 `00-crest-xtb.toml`、CREST/xTB 原生输入和 `run-quick.sh`，结果
停在 `outputs/cluster.crest-pop5.xyz`。

普通单阶段用户建议把 `sayuki.toml` 当作任务文件，而不是把一长串 CLI 参数当作主
状态保存。日常入口保持很短：

```bash
sayukiclus init --template xtb
# edit sayuki.toml
sayukiclus workflow --config sayuki.toml --dry-run
sayukiclus workflow --config sayuki.toml
```

CREST 采样阶段可用 `sayukiclus init crest -o crest.toml`，ASE bridge 阶段可用
`sayukiclus init ase -o ase.toml`。`examples/sayuki.toml` 仍保留为包含主要
section 的完整参考模板。

如果需要带阶段化输出名的任务配方：

```bash
sayukiclus recipe list
sayukiclus recipe write xtb-preopt
sayukiclus recipe write crest-sample
sayukiclus recipe write gaussian-optfreq -o gaussian-optfreq.toml
sayukiclus recipe write orca-final-sp -o orca-final-sp.toml
sayukiclus recipe write standard-free-energy -o standard-free-energy.toml
sayukiclus workflow --config xtb-preopt.toml --dry-run
sayukiclus workflow --config crest-sample.toml --dry-run
sayukiclus workflow --config gaussian-optfreq.toml --dry-run
sayukiclus workflow --config orca-final-sp.toml --dry-run
sayukiclus workflow --config standard-free-energy.toml --dry-run
```

上 Linux 服务器时，可以生成一个小 wrapper，把阶段固定成一个项目命令：

```bash
sayukiclus script write --config xtb-preopt.toml --output run-xtb.sh
./run-xtb.sh --dry-run
```

生成的是 Linux/POSIX shell 脚本；当前生产目标固定为 Linux，不生成 Windows 脚
本。

上服务器时同样使用配置文件：

```bash
sayukiclus doctor --config sayuki.toml --strict
sayukiclus workflow --config sayuki.toml --resume
```

CLI 参数适合作为一次性覆盖层，例如 `--jobs 32`、`--first 1 --dry-run`、
`--workdir .sayukiclus/xtb-prod` 或 `--resume`。配置文件先加载，CLI 后应用；因
此 `sayuki.toml` 记录可复现的主状态，CLI 记录本次实验的临时变化。

### 常用配置模板

xTB 粗筛：

```toml
[run]
input = "traj.xyz"
output = "isomers.xtb.xyz"
backend = "xtb"
jobs = 8
resume = true

[xtb]
gfn = "2"
opt_level = "tight"
solvent = "water"
solvent_model = "alpb"

[isostat]
mode = "cregen"
energy_window = 6.0
rmsd_thresh = 0.25
report = "xtb-isostat.txt"

[workflow]
source = "run"
output = "cluster.xtb.xyz"
```

Gaussian opt+freq 后接 ORCA 高精度单点：

```toml
[run]
input = "cluster.xtb.xyz"
output = "isomers.gaussian-optfreq.xyz"
backend = "gaussian"
resume = true

[resources]
jobs = 2
cores_per_job = 8

[gaussian]
route = "B3LYP/6-31G(d) EmpiricalDispersion=GD3BJ Opt Freq"
mem = "8GB"
chk = "gaussian.chk"

[workflow]
source = "run"
output = "cluster.gaussian-optfreq.xyz"
```

然后从 Gaussian 频率日志写出热校正，再用 ORCA 做高精度 single-point：

```toml
[thermo]
engine = "gaussian"
input = "outputs/isomers.gaussian-optfreq.xyz"
output = "outputs/isomers.gaussian-thermo.xyz"
workdir = ".sayukiclus/gaussian-optfreq"
model = "qrrho"

[run]
input = "outputs/isomers.gaussian-thermo.xyz"
output = "outputs/isomers.orca-sp.xyz"
backend = "orca"
resume = true

[resources]
jobs = 2
cores_per_job = 8

[orca]
keywords = "r2SCAN-3c TightSCF XYZFILE"

[workflow]
source = "run"
output = "cluster.orca-sp.xyz"
```

组合最终自由能：

```bash
sayukiclus thermo gaussian \
  -i outputs/isomers.gaussian-optfreq.xyz \
  -o outputs/isomers.gaussian-thermo.xyz \
  --workdir .sayukiclus/gaussian-optfreq \
  --thermo-model qrrho

sayukiclus thermo combine \
  -i outputs/isomers.orca-sp.xyz \
  --corrections outputs/isomers.gaussian-thermo.xyz \
  -o outputs/isomers.final-free-energy.xyz \
  --source-frame

sayukiclus isostat \
  -i outputs/isomers.final-free-energy.xyz \
  -o outputs/cluster.final-free-energy.xyz \
  --energy-key G \
  --report outputs/isostat.final-free-energy.txt
```

这条路线把最终排序能量写成 `G = E_ORCA + Gcorr_Gaussian`。后 HF、TDDFT、ONIOM
或特定态电子能需要确认后端日志中的目标能量，必要时用 `energy_regex` 覆盖解析
规则。

ORCA 频率热化学是没有 Gaussian 或 Gaussian 阶段不适合时的替代路线：

```toml
[thermo]
engine = "orca"
input = "outputs/isomers.orca-freq.xyz"
output = "outputs/isomers.free-energy.xyz"
workdir = ".sayukiclus/orca-freq"
temperature = 298.15
pressure = 1.0
# standard_state = "molar"
# concentration = 1.0
freq_scale = 1.0
# zpe_scale = 0.9806
# heat_scale = 1.0
# entropy_scale = 1.0
# cv_scale = 1.0
# model = "qrrho"
# qrrho_cutoff = 100.0
# qrrho_alpha = 4.0
# freq_floor = 100.0
# symmetry = 1

[isostat]
mode = "cregen"
energy_key = "G"
energy_window = 3.0
rmsd_thresh = 0.20
report = "outputs/isostat.free-energy.txt"

[workflow]
source = "thermo"
output = "outputs/cluster.free-energy.xyz"
isomers_output = "outputs/isomers.free-energy.xyz"
```

阶段命令是：

```bash
sayukiclus recipe write orca-freq -o freq.toml
sayukiclus workflow --config freq.toml
sayukiclus recipe write final-free-energy -o free-energy.toml
sayukiclus workflow --config free-energy.toml --dry-run
sayukiclus workflow --config free-energy.toml
```

这会执行一个独立的 Shermo-like ORCA RRHO/qRRHO 子集，并写出 `G=`、校正和频率
诊断标签，供最终排序与检查。纯 Gaussian 流程也可以用同一个 thermo 阶段完成；
把 `engine` 设为 `gaussian`，并让 `input`/`workdir` 指向 Gaussian 频率阶段：

```toml
[thermo]
engine = "gaussian"
input = "outputs/isomers.gaussian-freq.xyz"
output = "outputs/isomers.gaussian-free-energy.xyz"
workdir = ".sayukiclus/gaussian-freq"
```

它不是完整 Shermo parity；解析范围在本项目中固定为 ORCA/Gaussian。当前
qRRHO 模型实现 Grimme-style 低频熵插值，`standard_state = "molar"` 会把最终
`G` 修正到指定摩尔浓度，也可用 `standard_state = "0.1M"` 这类紧凑浓度
写法。第一版 Boltzmann ensemble report 已通过 `thermo ensemble` 提供；
完整 Shermo parity 和更广泛外部验证仍是后续工作。

CREST sampling：

```toml
[sample]
input = "input.xyz"
output = "sampled.xyz"
engine = "crest"
collect = "both"

[resources]
cores_per_job = 8

[crest]
bin = "crest"
runtype = "v3"
cinp = "constraints.inp"

[isostat]
mode = "cregen"
energy_window = 6.0
rmsd_thresh = 0.25

[workflow]
source = "sample"
output = "cluster.crest.xyz"
```

ASE bridge：

```toml
[run]
input = "traj.xyz"
output = "isomers.ase.xyz"
backend = "ase"
jobs = 4
resume = true

[ase]
python = "python3"
script = "ase_runner.py"
result = "ase.xyz"
energy_unit = "ev"

[workflow]
source = "run"
output = "cluster.ase.xyz"
```

ASE 也可以作为采样桥接点：把 `[sample].engine` 设成 `ase-md`，并在
`[ase_sample]` 中指定采样脚本。MAPLE 原生命令行优化/单点可用
`run --backend maple` 和 `[maple]`；自定义采样策略或 calculator chain 仍走
ASE-MD。

## 怎么选择工作流

| 现在的情况 | 从哪个命令开始 | 原因 |
| --- | --- | --- |
| 已经有优化后的构象集合。 | `isostat` | 只需要聚类、筛选和报告。 |
| 有一个 3D 起始结构，想探索 torsion。 | `generate gentor` | 在任何后端计算前，用显式、简单自动识别或第一版化学过滤的 torsion 写出可复现的 `traj.xyz`。 |
| 有多个片段，想生成小团簇或多聚体初始种子。 | `generate genmer` | 在 xTB/DFT cleanup 前写出可复现的刚体片段装配种子。 |
| 有很多 frame，每个都要优化或单点。 | `run` | 它会为每个结构创建工作目录并收集结果。 |
| 有一个起始结构，想做构象采样。 | `sample` | 它调用一次 CREST 或 ASE-MD sampler 并收集采样结构。 |
| 想用一条命令复现整个流程。 | `workflow` | 它串起 `run -> isostat` 或 `sample -> isostat`。 |
| 想检查服务器环境。 | `doctor` 加 `--dry-run` | 先发现缺程序、路径错误或命令计划错误。 |
| 之前的 run 部分失败。 | 项目内用 `stage failed` 和 `stage retry --failed`；调试时用 `inspect --failed`、`--frames`、`--append`、`--resume`。 | 找出失败 frame，只重跑这些 frame，并合并回炉结果。 |

`generate` 也可以成为项目第一阶段。例如在 `sayuki.project.toml` 写
`command = "generate gentor"`，对应阶段文件写 `[gentor].output = "traj.xyz"`；
下一阶段的 `[run].input` 或 `[isostat].input` 指向同一个 `traj.xyz`。运行
`doctor --project --strict` 时，SayukiClus 会把这个 generator 输出当作前序
stage 产物检查。

## 场景 1：已有 isomers 后直接聚类

已有 `isomers.xyz` 时使用 `isostat`：

```bash
sayukiclus isostat -i isomers.xyz -o cluster.xyz
```

如果想把同样的后处理步骤写进可复用任务文件或生成 wrapper，可用
`workflow --source isostat`：

```bash
sayukiclus workflow --source isostat -i isomers.xyz -o cluster.xyz --dry-run
```

常用筛选项：

```bash
sayukiclus isostat \
  --mode cregen \
  --energy-window 6.0 \
  --rmsd-thresh 0.25 \
  --rot-thresh 0.01 \
  --topology-check filter \
  --report isostat-report.txt

sayukiclus isostat \
  --dihedral-pca 1-2-3-4 \
  --kmeans 3 \
  --report isostat-torsions.txt
```

默认阈值：

- 几何：`0.1 Angstrom`
- 能量：`0.25 kcal/mol`
- 温度：`298.15 K`

推荐选择：

- CREGEN-like 第一轮清理：`--mode cregen --energy-window 6.0 --rmsd-thresh 0.25`。
- 担心断键、解离或重排：加 `--topology-check filter --topology-reference input.xyz`。
- 约束/表面/主客体体系：用 `--subrmsd-atoms` 只比较真正关心的原子。
- 结果需要复查、对比或给别人看：加 `--report isostat-report.txt`。
- 需要扭转构象族群标签：用 `--dihedral-pca ... --kmeans N`；这只写报告，不改变去重。

## 场景 2：逐帧运行外部程序

`run` 对应 `traj.xyz -> isomers.xyz`：

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --command "cp input.xyz result.xyz && echo E=-1.0" \
  --result-xyz result.xyz \
  --energy-regex 'E=([-+0-9.]+)' \
  --jobs 4
```

SayukiClus 会创建 `.sayukiclus/run-*/frame_000001/`，写入 `input.xyz`，在
该目录中执行命令，并收集指定的结果 XYZ。

通用命令可用占位符：

- `{input}`：通常是 `input.xyz`
- `{output}`：配置的结果 XYZ
- `{index}` / `{frame}`：从 1 开始的 frame 编号
- `{workdir}`：frame 工作目录
- `{charge}`, `{multiplicity}`, `{mult}`, `{uhf}`：电荷和自旋信息

使用习惯：

- 新命令先用 `--first 1 --dry-run` 看计划。
- 配置文件里优先用 `[resources].jobs` 控制同时跑几个 frame，用
  `[resources].cores_per_job` 控制每个 frame 用几核；总核数不要超过队列分配。
- 昂贵任务用固定 `--workdir` 加 `--resume`。
- 不支持的程序或非标准能量用 `--energy-regex` 和 `--energy-unit`。

## 场景 3：xTB 优化后聚类

xTB 是许多构象集合第一轮优化最方便的后端：

```bash
sayukiclus workflow \
  --source run \
  -i traj.xyz \
  --backend xtb \
  --xtb-gfn 2 \
  --xtb-opt-level tight \
  --jobs 8 \
  --energy-window 6.0 \
  --rmsd-thresh 0.25 \
  --report xtb-isostat.txt \
  -o cluster.xyz
```

建议：

- 预筛可用 `loose` 或 `normal`。
- 最终 xTB-level 聚类前建议 `tight` 或 `vtight`。
- 构象能量明显受介质影响时设置 solvent。

## 场景 4：高级量化优化或单点

ORCA、Gaussian、MOPAC preset 会准备输入文件并解析常见能量。它们适合在便宜方
法预筛后，对少量结构做高级别优化或单点。

Gaussian MP2 优化示例：

```bash
sayukiclus run \
  -i selected.xyz \
  -o mp2-isomers.xyz \
  --backend gaussian \
  --gaussian-route "MP2/6-31G(d) Opt" \
  --gaussian-mem 8GB \
  --gaussian-nprocshared 8 \
  --jobs 2 \
  --resume
```

ORCA 单点示例：

```bash
sayukiclus run \
  -i cluster.xyz \
  -o orca-sp.xyz \
  --backend orca \
  --orca-keywords "PBE0 def2-TZVP TightSCF XYZFILE" \
  --orca-pal 8
```

建议：

- 昂贵方法前可在 `isostat` 中用 `--top N` 导出少量候选。
- Gaussian 后续可能要重启、频率或轨道分析时保留 `--gaussian-chk`。
- 只有 scratch 策略或存储压力要求时才用 `--gaussian-no-chk`。
- TDDFT、ONIOM、热化学或特定态能量需要自定义 `--energy-regex`，确保收集的
  是你真正想排序的能量。

## 场景 5：先采样再聚类

调用 CREST 风格采样：

```bash
sayukiclus workflow \
  --source sample \
  -i input.xyz \
  --sample-output sampled.xyz \
  --crest-bin crest \
  --crest-runtype v3 \
  -o cluster.xyz
```

调用 ASE/MD 采样脚本：

```bash
sayukiclus workflow \
  --source sample \
  -i input.xyz \
  --sample-output sampled.xyz \
  --engine ase-md \
  --ase-python python3 \
  --ase-script ase_sampler.py \
  --sample-stride 10 \
  --ase-temperature 300 \
  --ase-timestep 0.5 \
  --ase-model mace-small \
  --ase-seed 7 \
  --ase-device cpu \
  -o cluster.xyz
```

建议：

- 想用成熟 CREST 采样流程时选 CREST，并收集 `crest_conformers.xyz` /
  `crest_rotamers.xyz`。
- rotamer 对后续分析有价值时用 `--collect both`。
- CREST TOML input 用 `--crest-input`，手写约束文件用 `--crest-cinp`；简单
  xTB-style helper 可用 `--crest-constrain-atoms`、`--crest-wall auto` 和
  `--crest-cma` 生成。
- 想用自定义采样策略、本地 MLFF 或实验性 calculator chain 时用 ASE-MD；
  `--sample-stride` 可抽稀密集 MD 轨迹，ASE-MD metadata 会保存在收集后的
  comment 和 `isostat --report` provenance 中。
- MAPLE CLI 单点或优化用 `run --backend maple`；自定义 MLFF 采样或
  calculator glue 继续用 ASE 脚本。

## 场景 6：Open Babel 预优化

Open Babel 适合在量化优化前做加氢、生成 3D 坐标或便宜力场预优化：

```bash
sayukiclus run \
  -i rough.xyz \
  -o preopt.xyz \
  --backend openbabel \
  --obabel-gen3d \
  --obabel-add-hydrogens \
  --obabel-minimize \
  --obabel-ff MMFF94 \
  --obabel-steps 1500
```

Open Babel 结果通常不应作为最终电子能量排序，只建议作为 xTB 或更高级方法前的
准备步骤。

## 工作目录和续跑

默认所有中间文件都在当前目录下；也可以显式指定 `--workdir`：

```bash
sayukiclus run --workdir .sayukiclus/xtb-test --resume ...
```

`--resume` 会复用已有的成功 frame 目录。

昂贵任务推荐模式：

```bash
sayukiclus run --config sayuki.toml --workdir .sayukiclus/xtb-prod --dry-run
sayukiclus run --config sayuki.toml --workdir .sayukiclus/xtb-prod --resume
sayukiclus inspect .sayukiclus/xtb-prod --failed
```

失败 frame 回炉模式：

```bash
sayukiclus inspect .sayukiclus/xtb-prod --failed
sayukiclus run --config sayuki.toml --workdir .sayukiclus/xtb-prod --frames 5,9-12 --append --resume
sayukiclus isostat -i isomers.xyz -o cluster.xyz
```

`--frames` 使用 `traj.xyz` 中原始的 1-based frame 编号；被选中的工作目录也保
持这些编号，例如 `frame_000009`。`--append` 会保留已有输出 frame，并把这次
成功回炉的新 frame 追加进去。

## 服务器调度：Slurm/PBS

`--jobs` 只适合本机或单节点 local worker pool。上服务器时推荐用
`[scheduler]` 生成 Slurm/PBS array job，让每个 array task 调用
`sayukiclus run-worker` 执行一个 frame。

```toml
[run]
input = "traj.xyz"
output = "isomers.xyz"
backend = "xtb"
workdir = ".sayukiclus/xtb-prod"

[resources]
jobs = 8
cores_per_job = 8
max_queue_jobs = 32
walltime = "02:00:00"
memory_per_job = "8G"

[scheduler]
kind = "slurm"
prelude = "module load xtb"
```

推荐流程：

```bash
sayukiclus run --config xtb.toml --scheduler slurm --dry-run
sayukiclus run --config xtb.toml --scheduler slurm --scheduler-submit
sayukiclus run --config xtb.toml --scheduler slurm --scheduler-collect
```

如果暂时不想让 SayukiClus 提交任务，去掉 `--scheduler-submit`；它会只准备
frame 目录和 `submit.slurm` / `submit.pbs`，你可以手动检查或提交。

完整生产 smoke 示例见
[多巴胺服务器生产验证](dopamine-production.zh.md)。该教程记录了在 `sayuki`
上用 Slurm 跑通 CREST/xTB 粗筛、Gaussian optfreq、ORCA single-point、
`thermo combine` 最终自由能，以及 Shermo 2.6 对照的实际目录、配置、job id
和失败恢复。

并行建议：

- `[resources].jobs` 控制本地同时跑多少个 frame。
- `[resources].cores_per_job` 会自动映射到 xTB `-P`、Gaussian 生成输入里的
  `%NProcShared` 和模板检查里的 `%NProc`/`%NProcShared`、ORCA `%pal nprocs`、
  CREST/ASE-MD threads 和 Slurm/PBS `cpus_per_task`。
- `[resources].max_queue_jobs` 控制同时在队列里跑多少个 frame，通常按许可证、
  节点空闲情况和存储压力设置。
- 针对单个程序使用 `[resources.xtb]`、`[resources.gaussian]`、
  `[resources.orca]`、`[resources.crest]` 或 `[resources.ase]` 覆盖默认值；
  例如 Gaussian optfreq 可以 8 核 24G，ORCA final SP 可以 16 核 32G。
- 后端原生的 `[xtb].parallel`、`[gaussian].nprocshared`、`[orca].pal` 仍可作
  高级覆盖；若和 `[resources].cores_per_job` 数值不同，配置会报错。

## Inspect 和 Doctor

查看已经完成或失败的 frame：

```bash
sayukiclus inspect .sayukiclus/run-1234567890-12345
sayukiclus inspect --workdir .sayukiclus --failed
sayukiclus stage failed gaussian-optfreq
sayukiclus stage retry gaussian-optfreq --failed
```

在服务器正式跑任务前检查环境和配置：

```bash
sayukiclus doctor --config sayuki.toml
sayukiclus doctor --project --strict
sayukiclus doctor --config sayuki.toml --crest --strict
sayukiclus doctor --config ase.toml --ase --strict
sayukiclus doctor --source sample --engine ase-md \
  --input input.xyz \
  --ase-python python3 \
  --ase-script ase_sampler.py \
  --strict
```

项目级生产链优先用 `doctor --project --strict` 检查 stage 配置、模板、输入、前序
stage 产物连线、CREST TOML 的 `chrg/uhf` 是否被 `[sample]` 覆盖、跨阶段
`charge/multiplicity/uhf` 是否一致，以及 Gaussian/ORCA 模板里的核心和内存设置。
Gaussian optfreq 可以直接进入热化学回写并按 `G` 排序；如果项目里存在 ORCA
single-point stage，项目检查会确认 ORCA SP 是否读取前序 Gaussian 或 ORCA
optfreq 几何，而不是误接到 xTB/CREST 输出。若 Gaussian 使用 `GenECP`，还会检查
SDD/ECP 组只包含
第四周期及以后元素。只想检查服务器上二进制是否可见、暂时没有输入文件时，用
`doctor --no-plan`。

## Alpha 限制

- xTB、CREST、ORCA、Gaussian 和 ASE CPU 路线已有真实服务器 smoke；MAPLE
  和真实 PBS 站点验证仍待做。
- CREST 由外部程序调用；SayukiClus 不重写 iMTD-GC。
- 第一版 ORCA/Gaussian RRHO/qRRHO 热化学回写已通过 `thermo` 提供；完整
  Shermo parity 和更广泛外部验证仍暂缓；浓度标准态和第一版 Boltzmann
  ensemble report 已可使用。
- `generate gentor` 已支持显式 torsion 列表、简单非环 rotatable-bond 自动识
  别、含直接 metal-ligand、metal-bound donor、biaryl 和可容忍轻微拉长芳香环
  的芳香边界 guard 的第一版 chemical rotor 过滤、固定 seed、碰撞过滤和可选的
  轻量距离指纹去重，并可 include/exclude 指定的自动识别中心键、`C-N` / `C-*`
  这类中心键元素 pattern，或中心键触碰指定原子的自动 torsion。
  `generate genmer` 已有第一版刚体片段装配 MVP、可选轻量装配去重、单 fragment
  或多 fragment fixed-host 模式、显式放置中心、球壳半径放置、第一版 host/guest
  最近距离和质心距离窗口、host/guest 离散窗口和选择器、host/guest 多显式质心
  区域中心、center-specific host/guest 质心区域窗口、第一版 host/guest axis/plane
  区域过滤、第一版 host/guest region report 诊断、第一版 rejection diagnostics、
  fragment-pair 最近原子/质心距离窗口，以及第一版 pair 离散多区域窗口。
  `fragment` 去重模式会保留 fragment type pair 距离分组，`centroid` 去重模式会
  比较片段质心拓扑并忽略刚体片段自身取向，`symmetry` 去重模式会用每对 copy 的
  原子距离签名忽略简单 atom order 和 copy 交换但保留刚体取向差异。
  `--host-guest-region-label` 可把显式 region center 标成等价 binding site 并用于
  site-local `symmetry` 去重，`--host-guest-region-requirement` 可要求单个候选结构
  内某个 region/site key 至少有 N 个 guest 命中，`--acceptance-quota` 可按
  all/fragment/region key 限制大批量 seed 的 accepted frame 配额，`--allow-partial`
  可在严格约束耗尽尝试次数时保留非空 accepted 子集，`--fragment-label` 可让用户
  声明的等价 fragment type 在这些模式中共享去重身份。Genmer report 会给出
  host/guest、pair、quota、collision 和 dedup filter 的第一版拒绝诊断，并在某类
  拒绝主导时写出 adaptive attempt hints。当前 release scope 把 `generate` 视为
  可复现初始种子层；复杂配位、完整 SMARTS/RDKit 级芳香和转子边界，以及更强图同构
  装配去重均为 future/optional，不再作为 release blocker。
- MAPLE 已有第一版 CLI backend 支持 `sp`、`opt` 和 `freq`；真实 MAPLE 验证和
  GPU setup 文档仍待补。TS/IRC/NEB/scan 不支持也不规划。
