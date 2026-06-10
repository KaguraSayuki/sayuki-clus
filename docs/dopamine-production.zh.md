# 多巴胺服务器生产验证

本教程记录 2026-06-10 在 `sayuki` 服务器上完成的一次多巴胺小体系生产
smoke。它的目标是验证 SayukiClus 在真实 Slurm、xTB、ORCA 和 Gaussian 环境下
能完成阶段化工作流，而不是给出可发表的多巴胺构象结论。

实际运行目录：

```bash
~/sayukiclus-runs/dopamine-prod-20260610-114104
~/sayukiclus-runs/dopamine-crest-prod-20260610-143915
```

体系设定：

- 分子：中性 dopamine。
- 电荷/自旋：`charge = 0`，`multiplicity = 1`，`uhf = 0`。
- 环境：气相。
- 推荐生产主线：采样/粗筛 -> xTB 预优化 -> Gaussian B3LYP/6-31G(d)
  GD3BJ `Opt Freq` -> `thermo gaussian --thermo-model qrrho` 写 `Gcorr`
  -> ORCA B3LYP-D4/def2-TZVP RIJCOSX single-point -> `thermo combine`
  写 `G = E_ORCA + Gcorr_Gaussian` -> `isostat --energy-key G`。
- ORCA B97-3c opt/freq 路线也在本教程中保留为后端验证和没有 Gaussian 时的
  fallback；纯 Gaussian 流程是更省事的简化路径，不作为高精度主线推荐。

## 当前推荐最快路径

若用当前 `dev` 版本重新复现这个 smoke，不必手写下面历史记录中的
`configs/*.toml` 和临时 shell helper。推荐从项目模板起步，让 `stage` 负责执行
顺序：

```bash
module load xtb/6.7.1
module load gaussian/16-c02
module load orca/6.1.1

sayukiclus project init lab-gaussian-orca -o dopamine-job
cd dopamine-job
cp /path/to/dopamine.seed.xyz input.xyz

# 必看：按本机模块、分区、Gaussian/ORCA 路径和资源限制修正模板。
$EDITOR 00-crest-100c.toml
$EDITOR 01-gaussian-optfreq.toml
$EDITOR 02-orca-final-sp.toml
$EDITOR templates/gaussian-pbe0-631gdp-dcm.gjf
$EDITOR templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp

sayukiclus doctor --project --strict
sayukiclus stage list
sayukiclus stage dry-run crest
sayukiclus stage run crest

sayukiclus stage dry-run gaussian-optfreq
sayukiclus stage submit gaussian-optfreq
# 等 Slurm array 完成后：
sayukiclus stage collect gaussian-optfreq
sayukiclus stage failed gaussian-optfreq

# 如果只需要 Gaussian optfreq 热化学结果：
sayukiclus stage run gaussian-thermo

# 推荐生产主线继续做 ORCA high-level SP：
sayukiclus stage dry-run orca-final-sp
sayukiclus stage submit orca-final-sp
# 等 Slurm array 完成后：
sayukiclus stage collect orca-final-sp
sayukiclus stage failed orca-final-sp

sayukiclus stage dry-run final
sayukiclus stage run final
```

`stage run final` 会顺序执行 `gaussian-thermo -> combine-free-energy ->
final-isostat`，最终读取 `outputs/cluster.final-free-energy.xyz` 和
`outputs/isostat.final-free-energy.txt`。如果某个 Slurm 阶段出现失败 frame，先用
`sayukiclus stage failed <阶段名>` 查看，再用
`sayukiclus stage retry <阶段名> --failed` 回炉；回炉完成后继续
`sayukiclus stage collect <阶段名>`。

下面的旧式 `configs/*.toml` 记录是 2026-06-10 当天真实服务器验证的原始过程。
它保留了具体 job id、故障修复和后端 smoke 细节；日常复现优先用上面的项目入口。

## 环境

服务器记录：

```text
host: Candle
OS: Ubuntu 24.04.4 LTS, Linux 6.17.0-22-generic, x86_64
Slurm partition: candle
Slurm CPUs at run time: 48 allocated / 48 idle / 96 total
SayukiClus binary: ~/.local/bin/sayukiclus
```

已验证模块：

```bash
module load xtb/6.7.1
module load orca/6.1.1
module load gaussian/16-c02
module load obabel/3.1.1
```

版本记录保存在：

```bash
logs/environment.txt
```

其中 xTB 为 6.7.1，CREST 可执行为 3.0.2，ORCA 为 6.1.1，Gaussian 为
Gaussian 16 C.02，Open Babel 为 3.1.1。

## 输入准备

本次原计划优先用 Open Babel 从 SMILES 生成 3D 种子：

```bash
obabel -:"NCCc1ccc(O)c(O)c1" -O inputs/dopamine.seed.xyz --gen3d
```

但在 `sayuki` 上 `obabel --gen3d` 卡住超过 1 分钟，因此没有作为本次输入来源。
最终使用静态中性 dopamine XYZ seed，并生成 5 个扭转扰动 frame，得到 6-frame
输入：

```bash
inputs/dopamine.seed.xyz
inputs/dopamine.traj.xyz
```

这一步只用于 production smoke 的多构象输入，不代表完整构象采样。若要做正式
构象研究，应替换为 CREST、Open Babel 可复现生成、或用户自己的采样结果。

## 目录结构

```text
dopamine-prod-20260610-114104/
  inputs/
    dopamine.seed.xyz
    dopamine.traj.xyz
  configs/
    xtb.toml
    orca-opt.toml
    orca-freq.toml
    gaussian-sp.toml
    gaussian-optfreq.toml
    orca-sp-final.toml
  outputs/
    isomers.xtb.xyz
    cluster.xtb.xyz
    isomers.orca.xyz
    cluster.orca.xyz
    isomers.orca-freq.xyz
    isomers.free-energy.xyz
    cluster.free-energy.xyz
    isomers.gaussian-sp.xyz
    cluster.gaussian-sp.xyz
    isomers.gaussian-optfreq.xyz
    isomers.gaussian-thermo.xyz
    isomers.orca-sp-final.xyz
    isomers.final-free-energy.xyz
    cluster.final-free-energy.xyz
    isostat.final-free-energy.txt
    production-summary.txt
    production-summary-standard-route.txt
  logs/
    *.dry-run.txt
    *.submit.txt
    *.collect.txt
    *.inspect.txt
    environment.txt
  .sayukiclus/
    xtb/
    orca-opt/
    orca-freq/
    gaussian-sp/
    gaussian-optfreq/
    orca-sp-final/
```

## 通用 Slurm 流程

每个真实计算阶段都按同一个顺序执行：

```bash
sayukiclus run --config configs/<stage>.toml --dry-run
sayukiclus run --config configs/<stage>.toml --scheduler-submit
# wait for the Slurm job id to leave squeue
sayukiclus run --config configs/<stage>.toml --scheduler-collect
sayukiclus inspect .sayukiclus/<stage> --failed
```

本次使用的小 helper 是：

```bash
sh /tmp/sayuki-run-stage.sh configs/xtb.toml xtb 10
sh /tmp/sayuki-run-stage.sh configs/orca-opt.toml orca-opt 20
sh /tmp/sayuki-run-stage.sh configs/orca-freq.toml orca-freq 30
sh /tmp/sayuki-run-stage.sh configs/gaussian-sp.toml gaussian-sp 30
sh /tmp/sayuki-run-stage.sh configs/gaussian-optfreq.toml gaussian-optfreq 30
sh /tmp/sayuki-run-stage.sh configs/orca-sp-final.toml orca-sp-final 30
```

`/tmp/sayuki-run-stage.sh` 只是把 submit、`squeue` 等待、`sacct` 摘要和 collect
串起来；实际可复现状态仍在 `configs/*.toml` 和 `.sayukiclus/*/` 中。

## xTB 预优化

`configs/xtb.toml`：

```toml
[run]
input = "inputs/dopamine.traj.xyz"
output = "outputs/isomers.xtb.xyz"
backend = "xtb"
workdir = ".sayukiclus/xtb"
charge = 0
multiplicity = 1
uhf = 0
resume = true

[xtb]
bin = "xtb"
gfn = "2"
opt_level = "tight"
parallel = 4

[scheduler]
kind = "slurm"
array_throttle = 6
time = "00:45:00"
mem = "4G"
cpus_per_task = 4
job_name = "dopamine-xtb"
bin = "/home/sayuki/.local/bin/sayukiclus"
prelude = ". /etc/profile.d/modules.sh\nmodule use --append \"$HOME/modulefiles\"\nmodule purge\nmodule load xtb/6.7.1"
```

结果：

```text
Slurm job: 669
frames: 6/6 completed
elapsed: 1-2 s per frame
output: outputs/isomers.xtb.xyz
```

随后筛选：

```bash
sayukiclus isostat \
  -i outputs/isomers.xtb.xyz \
  -o outputs/cluster.xtb.xyz \
  --report outputs/isostat.xtb.txt \
  --mode cregen \
  --energy-window 8.0 \
  --rmsd-thresh 0.25 \
  --top 4 \
  -q
```

xTB 后保留 2 个代表簇，进入 ORCA 优化。

## ORCA 优化

`configs/orca-opt.toml`：

```toml
[run]
input = "outputs/cluster.xtb.xyz"
output = "outputs/isomers.orca.xyz"
backend = "orca"
workdir = ".sayukiclus/orca-opt"
charge = 0
multiplicity = 1
uhf = 0
resume = true

[orca]
bin = "/home/sayuki/Software/orca_6_1_1_linux_x86-64_shared_openmpi418_avx2/orca"
keywords = "B97-3c Opt TightSCF XYZFILE"
pal = 8

[scheduler]
kind = "slurm"
array_throttle = 2
time = "02:00:00"
mem = "8G"
cpus_per_task = 8
job_name = "dopamine-orca-opt"
bin = "/home/sayuki/.local/bin/sayukiclus"
prelude = ". /etc/profile.d/modules.sh\nmodule use --append \"$HOME/modulefiles\"\nmodule purge\nmodule load orca/6.1.1"
```

第一次提交发现 ORCA module 没有带出 `mpirun`，ORCA log 写入：

```text
ORCA finished by error termination in Startup
sh: 1: mpirun: not found
```

修复：

- `orca/6.1.1` modulefile 增加 `module load openmpi/5.0.7`。
- SayukiClus 增加 ORCA log failure 检测，避免 ORCA startup error 被误当成功。
- 旧失败目录归档到 `archived-failures/orca-opt-mpirun-missing-*`。

重跑结果：

```text
Slurm job: 677
frames: 2/2 completed
elapsed: 37-42 s per frame
output: outputs/isomers.orca.xyz
```

随后筛选：

```bash
sayukiclus isostat \
  -i outputs/isomers.orca.xyz \
  -o outputs/cluster.orca.xyz \
  --report outputs/isostat.orca.txt \
  --mode cregen \
  --energy-window 5.0 \
  --rmsd-thresh 0.25 \
  --top 2 \
  -q
```

ORCA 优化后 2 个代表簇继续进入频率。

## ORCA 频率

`configs/orca-freq.toml`：

```toml
[run]
input = "outputs/cluster.orca.xyz"
output = "outputs/isomers.orca-freq.xyz"
backend = "orca"
workdir = ".sayukiclus/orca-freq"
charge = 0
multiplicity = 1
uhf = 0
resume = true

[orca]
bin = "/home/sayuki/Software/orca_6_1_1_linux_x86-64_shared_openmpi418_avx2/orca"
keywords = "B97-3c Freq TightSCF XYZFILE"
pal = 8

[scheduler]
kind = "slurm"
array_throttle = 2
time = "02:00:00"
mem = "8G"
cpus_per_task = 8
job_name = "dopamine-orca-freq"
bin = "/home/sayuki/.local/bin/sayukiclus"
prelude = ". /etc/profile.d/modules.sh\nmodule use --append \"$HOME/modulefiles\"\nmodule purge\nmodule load orca/6.1.1"
```

结果：

```text
Slurm job: 679
frames: 2/2 completed
elapsed: 67-68 s per frame
output: outputs/isomers.orca-freq.xyz
```

## qRRHO 自由能回写

热化学回写：

```bash
sayukiclus thermo orca \
  -i outputs/isomers.orca-freq.xyz \
  -o outputs/isomers.free-energy.xyz \
  --workdir .sayukiclus/orca-freq \
  --thermo-model qrrho \
  --standard-state gas \
  -q
```

最终自由能排序：

```bash
sayukiclus isostat \
  -i outputs/isomers.free-energy.xyz \
  -o outputs/cluster.free-energy.xyz \
  --report outputs/isostat.free-energy.txt \
  --energy-key G \
  --mode cregen \
  --rmsd-thresh 0.25 \
  --top 2 \
  -q
```

最终自由能 report 摘要：

```text
energy_keys: G
thermo_source: sayukiclus-thermo
thermo_engine: orca
thermo_model: qrrho
imag_freqs_max: 0
clusters: 2

cluster 1: G = -516.291559936216 Hartree, weight = 0.99688465
cluster 2: G = -516.286113599557 Hartree, dG = 3.417628 kcal/mol, weight = 0.00311535
```

完整记录在：

```bash
outputs/isostat.free-energy.txt
outputs/cluster.free-energy.xyz
```

## Gaussian single-point cross-check

`configs/gaussian-sp.toml`：

```toml
[run]
input = "outputs/cluster.free-energy.xyz"
output = "outputs/isomers.gaussian-sp.xyz"
backend = "gaussian"
workdir = ".sayukiclus/gaussian-sp"
charge = 0
multiplicity = 1
uhf = 0
resume = true

[gaussian]
bin = "g16"
route = "B3LYP/6-31G(d) EmpiricalDispersion=GD3BJ SP"
title = "SayukiClus dopamine production smoke single point"
mem = "8GB"
nprocshared = 8
chk = "gaussian.chk"

[scheduler]
kind = "slurm"
array_throttle = 2
time = "02:00:00"
mem = "8G"
cpus_per_task = 8
job_name = "dopamine-g16-sp"
bin = "/home/sayuki/.local/bin/sayukiclus"
prelude = ". /etc/profile.d/modules.sh\nmodule use --append \"$HOME/modulefiles\"\nmodule purge\nmodule load gaussian/16-c02"
```

结果：

```text
Slurm job: 681
frames: 2/2 completed
elapsed: 14 s per frame
output: outputs/isomers.gaussian-sp.xyz
```

Gaussian SCF 能量：

```text
frame 1: E = -516.689604193000 Hartree
frame 2: E = -516.682934360000 Hartree
```

本次测试还发现并修复了两个能量写回问题：

- backend log 解析到新能量后，输出 comment 现在会把新的 `E=...` 放在最前面，
  原 comment 放入 `original_comment`，避免下一阶段继续读旧能量。
- XYZ comment 中重复 key 现在保留第一次出现的值，避免
  `original_comment='old E=...'` 覆盖顶层新 `E=...`。

## 最终验收

最终 frame 数：

```text
inputs/dopamine.traj.xyz 6
outputs/isomers.xtb.xyz 6
outputs/cluster.xtb.xyz 2
outputs/isomers.orca.xyz 2
outputs/cluster.orca.xyz 2
outputs/isomers.orca-freq.xyz 2
outputs/isomers.free-energy.xyz 2
outputs/cluster.free-energy.xyz 2
outputs/isomers.gaussian-sp.xyz 2
outputs/cluster.gaussian-sp.xyz 2
```

最终失败检查：

```text
.sayukiclus/xtb          ok 6 / failed 0
.sayukiclus/orca-opt     ok 2 / failed 0
.sayukiclus/orca-freq    ok 2 / failed 0
.sayukiclus/gaussian-sp  ok 2 / failed 0
```

汇总文件：

```bash
outputs/production-summary.txt
logs/environment.txt
```

## Molclus gentor 与 CREST 动力学复测

2026-06-10 又在 `sayuki` 上做了一次更贴近 Molclus 教程脉络的复测，目录为：

```bash
~/sayukiclus-runs/dopamine-crest-prod-20260610-143915
```

这轮复测参考了两个计算化学公社教程：

- 多巴胺小分子的 `gentor` 扫描教程：
  <http://bbs.keinsci.com/thread-2388-1-1.html>
- 瑞德西韦大柔性分子的 xTB 动力学流程教程，仅作为分级筛选思路参考：
  <http://bbs.keinsci.com/thread-16255-1-1.html>

多巴胺教程的核心是用 Molclus 自带 `gentor` 对少数可旋转键做系统扫描；瑞德西
韦教程强调，大柔性分子才更适合先用动力学产生 `traj.xyz`，再逐级 xTB/DFT
筛选。本轮服务器复测发生在 SayukiClus 内置 `generate gentor` 完成之前，所以
当时分成两个互补验证：

- 用 Molclus 原生 `gentor` 复现教程里的多巴胺 9-frame 扫描种子。
- 用 CREST 3.0.2 的 iMTD-GC 快速采样作为动力学生成构象的 SayukiClus 生产链输入。

当前版本已可用内置生成器做同类前处理，例如：

```bash
sayukiclus generate gentor \
  -i inputs/dopamine.seed.xyz \
  -o inputs/dopamine.traj.xyz \
  --auto-torsions \
  --count 9 \
  --seed 1 \
  --report outputs/gentor-report.txt
```

### gentor 扫描种子复现

输入来自服务器上的 Molclus 示例：

```bash
cp ~/Software/Molclus/examples/gentor/mol.xyz molclus-gentor-repro/mol.xyz
```

`gentor.ini`：

```text
4-6
e120
6-3
e120
```

运行：

```bash
module load molclus/current
cd molclus-gentor-repro
gentor > gentor.out 2> gentor.err
```

结果：

```text
The total number of rotations: 9
9 conformations were originally generated
All conformations passed check
traj.xyz frames: 9
```

随后用 SayukiClus fake backend 读取这 9 帧，确认 Molclus `traj.xyz` 可被当前
parser 拆分处理：

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.fake-fixed.xyz \
  --workdir .sayukiclus/fake-read-fixed \
  --command 'cp input.xyz result.xyz && echo E=0.0' \
  --result-xyz result.xyz \
  --energy-regex 'E=([-+0-9.]+)' \
  -q
sayukiclus inspect .sayukiclus/fake-read-fixed
```

验收：

```text
Total: 9  ok: 9  failed: 0
all frames: CHG=0 MULT=1 UHF=0
```

这一步发现并修复了一个兼容性问题：`Conformation 2` 这类自然语言 comment
不能被误读为 `multiplicity = 2`。现在只有 comment 前两个 token 都是整数时，
才按 `charge multiplicity` 解析。

### CREST 动力学采样

CREST 采样通过 Slurm 跑在计算节点上，输入为同一份 Molclus dopamine 结构：

```bash
sayukiclus sample \
  -i inputs/dopamine.molclus.xyz \
  -o outputs/sampled.crest.xyz \
  --engine crest \
  --crest-bin crest \
  --crest-runtype v3 \
  --threads 24 \
  --charge 0 \
  --uhf 0 \
  --collect conformers \
  --workdir .sayukiclus/crest-sample \
  --crest-args "-quick -ewin 8.0" \
  -q
```

Slurm 记录：

```text
job 683: sayuki-dopa-crest, COMPLETED, 00:12:08, exit 0:0
sampled.crest.xyz: 11 frames
cluster.crest.xyz: 8 frames
```

采样完成后先做一次 CREGEN 风格筛选：

```bash
sayukiclus isostat \
  -i outputs/sampled.crest.xyz \
  -o outputs/cluster.crest.xyz \
  --mode cregen \
  --energy-window 8.0 \
  --rmsd-thresh 0.25 \
  --top 8 \
  --report outputs/isostat.crest.txt \
  -q
```

### CREST 输入后的 ORCA opt/freq fallback 验证

后续真实后端仍全部通过 Slurm 数组提交。先保留一条 ORCA opt/freq 链作为后端验证
和无 Gaussian 用户的 fallback：

```text
CREST cluster -> xTB tight opt -> ORCA B97-3c opt -> ORCA B97-3c freq
              -> thermo qRRHO G write-back -> isostat --energy-key G
              -> Gaussian B3LYP/6-31G(d) GD3BJ SP cross-check
```

阶段结果：

```text
xTB job 684:        8/8 ok, outputs/isomers.xtb.xyz -> cluster.xtb.xyz 6 frames
ORCA opt job 692:   6/6 ok, outputs/isomers.orca.xyz -> cluster.orca.xyz 4 frames
ORCA freq job 698:  4/4 ok, outputs/isomers.orca-freq.xyz
thermo qRRHO:       outputs/isomers.free-energy.xyz 4 frames
final G cluster:    outputs/cluster.free-energy.xyz 3 frames
Gaussian job 702:   3/3 ok, outputs/isomers.gaussian-sp.xyz
```

自由能 report 关键信息：

```text
energy_keys: G
thermo_source: sayukiclus-thermo
thermo_engine: orca
thermo_model: qrrho
imag_freqs_max: 0
clusters: 3

cluster 1: G = -516.287670225869 Hartree, dG = 0.000000 kcal/mol, weight = 0.38510849
cluster 2: G = -516.287491620197 Hartree, dG = 0.112077 kcal/mol, weight = 0.31873537
cluster 3: G = -516.287422246813 Hartree, dG = 0.155609 kcal/mol, weight = 0.29615614
```

Gaussian single-point cross-check：

```text
cluster 1: E = -516.685527673000 Hartree, dE = 0.000000 kcal/mol
cluster 2: E = -516.685254029000 Hartree, dE = 0.171714 kcal/mol
cluster 3: E = -516.685235252000 Hartree, dE = 0.183497 kcal/mol
```

最终失败检查：

```text
.sayukiclus/xtb          ok 8 / failed 0
.sayukiclus/orca-opt     ok 6 / failed 0
.sayukiclus/orca-freq    ok 4 / failed 0
.sayukiclus/gaussian-sp  ok 3 / failed 0
```

完整汇总文件保存在：

```bash
outputs/production-summary-crest.txt
```

### 标准 Gaussian optfreq + ORCA single-point 路线

按更常见的生产习惯，最终主线改为：Gaussian 在低/中等精度做 `Opt Freq`，
SayukiClus 从 Gaussian 频率日志抽取 qRRHO `Gcorr`，再用 ORCA 做更高一级
single-point，最后组合：

```text
CREST/xTB candidates -> Gaussian B3LYP/6-31G(d) GD3BJ Opt Freq
                     -> thermo gaussian qRRHO Gcorr
                     -> ORCA B3LYP-D4/def2-TZVP RIJCOSX SP
                     -> thermo combine G = E_ORCA + Gcorr_Gaussian
                     -> isostat --energy-key G
```

Gaussian optfreq 配置重点：

```toml
[run]
input = "outputs/cluster.xtb.xyz"
output = "outputs/isomers.gaussian-optfreq.xyz"
backend = "gaussian"
workdir = ".sayukiclus/gaussian-optfreq"
first = 3
charge = 0
multiplicity = 1
uhf = 0
resume = true

[gaussian]
bin = "g16"
route = "B3LYP/6-31G(d) EmpiricalDispersion=GD3BJ Opt Freq"
mem = "8GB"
nprocshared = 8
chk = "gaussian.chk"
```

热校正抽取：

```bash
sayukiclus thermo gaussian \
  -i outputs/isomers.gaussian-optfreq.xyz \
  -o outputs/isomers.gaussian-thermo.xyz \
  --workdir .sayukiclus/gaussian-optfreq \
  --thermo-model qrrho \
  -q
```

ORCA single-point 配置重点：

```toml
[run]
input = "outputs/isomers.gaussian-thermo.xyz"
output = "outputs/isomers.orca-sp-final.xyz"
backend = "orca"
workdir = ".sayukiclus/orca-sp-final"
charge = 0
multiplicity = 1
uhf = 0
resume = true

[orca]
bin = "/home/sayuki/Software/orca_6_1_1_linux_x86-64_shared_openmpi418_avx2/orca"
keywords = "B3LYP D4 def2-TZVP def2/J RIJCOSX TightSCF XYZFILE"
pal = 8
```

组合最终自由能：

```bash
sayukiclus thermo combine \
  -i outputs/isomers.orca-sp-final.xyz \
  --corrections outputs/isomers.gaussian-thermo.xyz \
  -o outputs/isomers.final-free-energy.xyz \
  --sp-energy-key E \
  --correction-key Gcorr \
  --output-key G \
  -q

sayukiclus isostat \
  -i outputs/isomers.final-free-energy.xyz \
  -o outputs/cluster.final-free-energy.xyz \
  --report outputs/isostat.final-free-energy.txt \
  --mode cregen \
  --energy-key G \
  --energy-window 5.0 \
  --rmsd-thresh 0.25 \
  --top 3 \
  -q
```

阶段结果：

```text
Gaussian optfreq job 705: 3/3 ok, outputs/isomers.gaussian-optfreq.xyz
thermo gaussian qRRHO:    outputs/isomers.gaussian-thermo.xyz 3 frames
ORCA final SP job 708:    3/3 ok, outputs/isomers.orca-sp-final.xyz
thermo combine:           outputs/isomers.final-free-energy.xyz 3 frames
final G cluster:          outputs/cluster.final-free-energy.xyz 3 frames
```

最终 `isostat` comment 中可以看到组合 provenance：

```text
thermo_source=sp-thermo-combine
thermo_engine=combined
thermo_model=sp-plus-correction
thermo_sp_key=E
thermo_correction_key=Gcorr
thermo_correction_engine=gaussian
thermo_correction_model=qrrho
```

本次标准路线最终排序：

```text
cluster 1: G = -516.455166306184 Hartree, dG = 0.000000 kcal/mol, weight = 0.42309461
cluster 2: G = -516.454989456497 Hartree, dG = 0.110975 kcal/mol, weight = 0.35082648
cluster 3: G = -516.454574574481 Hartree, dG = 0.371317 kcal/mol, weight = 0.22607891
```

最终失败检查：

```text
.sayukiclus/gaussian-optfreq  ok 3 / failed 0
.sayukiclus/orca-sp-final     ok 3 / failed 0
```

完整汇总文件保存在：

```bash
outputs/production-summary-standard-route.txt
```

### Shermo 热化学对照

同一批 Gaussian optfreq `run.log` 也用 Shermo 2.6 做了对照。scale=1.0、298.15 K、
1 atm、Grimme entropy interpolation 条件下，SayukiClus `thermo gaussian
--thermo-model qrrho` 与 Shermo 的差异如下：

```text
frame 1: dZPE = +2.78e-7 Ha, dGcorr = -1.23e-6 Ha, dG = -2.28e-6 Ha
frame 2: dZPE = -3.50e-7 Ha, dGcorr = -1.37e-6 Ha, dG = -1.37e-6 Ha
frame 3: dZPE = +1.96e-7 Ha, dGcorr = -1.56e-6 Ha, dG = -1.93e-6 Ha
```

对照产物：

```bash
logs/shermo-compare/
outputs/shermo-compare-scale1.csv
outputs/shermo-compare-zpe09806.csv
outputs/shermo-compare-allscale09806.csv
```

本次计算级别的 ZPE/频率缩放需要用户按研究习惯选择。为了直接验证程序实现，
对照主表使用 scale=1.0；另外按 Shermo 常见 `sclZPE=0.9806` 用法和四项 scale
同时设为 `0.9806` 各跑了一组。完整解释和未实现项见
[SayukiClus 与 Shermo 对照](shermo-comparison.zh.md)。

## 复用建议

- 正式生产前，把静态 torsion seed 换成 `generate gentor`、CREST、Open Babel
  或用户自己的采样结果。
- 推荐主线是 Gaussian optfreq 给热校正、ORCA single-point 给最终电子能，然后用
  `thermo combine` 合成最终 `G`。
- ORCA opt/freq 可以作为没有 Gaussian 时的 fallback；纯 Gaussian 流程适合快速
  简化任务，但不应误写成高精度主线。
- 本教程默认气相中性 dopamine；质子化态、溶剂模型、更高精度方法和完整
  Shermo/GoodVibes 对照应由用户按研究目标另行设置。
