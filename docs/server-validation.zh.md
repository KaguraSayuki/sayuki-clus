# 服务器验证手册

更新日期：2026-07-13。

目标是在没有 Rust 环境的服务器上确认 release binary、fake backend、真实 xTB、
真实 g-xTB、真实 CREST 和真实 ASE 流程可用。`sayuki` 服务器已经完成 release 安装
smoke、当前开发版的无外部依赖服务器验证 smoke，以及 dopamine 小体系
Slurm+xTB+Gaussian optfreq+ORCA single-point 生产 smoke。官方 g-xTB v2.0.1 已注册为
用户 module `gxtb/2.0.1`，当前 dev 源码的闭壳层、开壳层、recipe 和 resume smoke
均已通过。真实 CREST 采样已通过 dopamine 复测，ASE CPU-only conda smoke 也已通过。
2026-06-13 已清理服务器账号里旧 alpha 版本的本地 `sayukiclus` binary 和旧源码构建
目录，后续验证应在 `~/Work` 下用明确的 release 安装或源码归档开始。真实 MAPLE CLI
验证暂缓到有可用 MAPLE 环境的机器。

## 验收状态

- [x] `v0.4.0-alpha.8` prerelease 是下一个 release 目标。按维护人的决定没有做目标服务器确认；
  其中 CREST 阶段 `collect` 和 Gaussian 模板的修复已在一台带 Slurm 的测试服务器上确认。
- [x] `v0.4.0-alpha.7` 的修复已在一台带 Slurm 的测试服务器上走完 CREST、Gaussian、ORCA、
  热化学和最终排序的整条路线，包括部分收集之后的重算。
- [x] Linux `x86_64-unknown-linux-musl` archive 已生成并上传。
- [x] installer 和 release smoke 脚本已随包发布。
- [x] 已有无外部依赖的服务器验证入口：
  `scripts/server-validation-smoke.sh`。
- [x] 在无 Rust 服务器安装并运行 release binary。
- [x] 在服务器运行 fake backend smoke。
- [x] 在服务器运行 Slurm/PBS prepare、worker 和 collect smoke。
- [x] 在服务器运行真实 xTB smoke。
- [x] 把 g-xTB v2.0.1 注册为版本化 module，并在服务器完成真实气相闭壳层/开壳层、
  recipe、provenance、resume 和 Slurm smoke。
- [x] 在服务器运行真实 ORCA opt/freq smoke。
- [x] 在服务器运行真实 Gaussian single-point smoke。
- [x] 在服务器运行真实 Gaussian optfreq + ORCA single-point + `thermo combine`
  标准路线 smoke。
- [x] 在服务器运行真实 CREST sampling smoke。
- [x] 在服务器运行真实 CREST 3 TOML passthrough + `--crest-cinp` smoke。
- [x] 在服务器运行真实 ASE smoke。
- [ ] 在装有 MAPLE 的服务器或工作站运行真实 MAPLE CLI smoke。

## `sayuki` 验证记录

日期：2026-06-11。

服务器：

```text
host: Candle
OS: Ubuntu 24.04.4 LTS, Linux 6.17.0-22-generic, x86_64
Slurm partition: candle
Slurm CPUs at validation time: 48 allocated / 48 idle / 96 total
```

维护记录：

```text
release smoke: passed on earlier alpha installs
server-validation smoke: current dev source archive under ~/Work passed
cleanup: old ~/.local/bin/sayukiclus* binaries and old source build directories removed
```

后续服务器验证不要依赖账号里遗留的本地 binary。先安装目标 release，或把当前
源码归档放在 `~/Work` 下构建临时验证 binary，再运行对应 smoke。

### g-xTB 验证更新

日期：2026-07-13。

```text
上游版本：g-xTB v2.0.1，modified xTB 6.7.1 build 140526
归档 SHA-256：cdfb81164f8d3300fc451dbbf2414528b533e71f7a30ec824b564cd30d6d9e5c
安装前缀：~/Software/gxtb/2.0.1
module：gxtb/2.0.1（default），与 xtb module 冲突保护
验证目录：~/Work/sayuki-clus-gxtb-v2.0.1-validation
SayukiClus 源码：dev 基线 c9f48c8e 加本次 g-xTB working diff
strict doctor：--gxtb capability 通过
闭壳层 H2O tight 优化：E=-76.437641532471 Eh，无隐式 --uhf 0
三重态 O2 tight 优化：E=-150.341004874165 Eh，MULT=3，UHF=2
gxtb-refine recipe：真实 config-first workflow 通过
provenance：成功收集 E、source_frame=1 和 method=gxtb
resume：相同命令复用且不改 run.log，inspect 显示 reused=1；改变 acc 后重新执行
气相保护：结构化 solvent 请求在执行前被拒绝
Slurm array：job 2010 加载 gxtb/2.0.1，worker/collect 通过 1/1 frame
Rust 测试：服务器 354 passed，0 failed
```

真实后端：

```text
xTB: 6.7.1，frame 执行和收集通过
ORCA: 6.1.1，opt/freq 和 final single-point 阶段通过
Gaussian: 16 C.02，single-point 和 optfreq 阶段通过
CREST: 3.0.2，sampling 和 CREGEN-style 后处理通过
CREST TOML+cinp: TOML passthrough 和外部 $fix --cinp smoke 通过
Standard route: Gaussian optfreq + ORCA final single point + thermo combine 通过
Open Babel: 3.1.1 executable found, --gen3d hung during dopamine input prep
ASE: 3.28.0 in conda env sayukiclus-ase-cpu, CPU-only smoke passed
```

关键产物：

```text
outputs/cluster.free-energy.xyz
outputs/isostat.free-energy.txt
outputs/isomers.gaussian-sp.xyz
outputs/isostat.gaussian-sp.txt
outputs/isomers.gaussian-optfreq.xyz
outputs/isomers.gaussian-thermo.xyz
outputs/isomers.orca-sp-final.xyz
outputs/isomers.final-free-energy.xyz
outputs/cluster.final-free-energy.xyz
outputs/isostat.final-free-energy.txt
outputs/production-summary.txt
outputs/production-summary-crest.txt
outputs/production-summary-standard-route.txt
logs/environment.txt
```

最终失败检查：

```text
.sayukiclus/xtb          ok 6 / failed 0
.sayukiclus/orca-opt     ok 2 / failed 0
.sayukiclus/orca-freq    ok 2 / failed 0
.sayukiclus/gaussian-sp  ok 2 / failed 0
```

CREST/gentor 复测记录：

```text
Molclus gentor dopamine tutorial reproduction:
  gentor.ini: 4-6/e120 and 6-3/e120
  traj.xyz: 9 frames
  SayukiClus fake-read-fixed: 9/9 ok, CHG=0 MULT=1 UHF=0

CREST sampling:
  command: crest input.xyz --v3 -T 24 --chrg 0 --uhf 0 -quick -ewin 8.0
  outputs/sampled.crest.xyz: 11 frames
  outputs/cluster.crest.xyz: 8 frames

CREST TOML + --crest-cinp smoke:
  command includes: --crest-input crest-smoke.toml --crest-cinp fix-constraints.inp
  cinp block: $fix atoms: 20,21
  outputs/sampled.toml-cinp-fix.xyz: 8 frames
  outputs/cluster.toml-cinp-fix.xyz: 7 frames
  note: sayuki 上的 CREST 3.0.2 可通过 --cinp 接受 $fix。dry parse
        复测中，$constrain 和 $wall 经 --cinp 传入时会在 CREST 自身解析
        阶段触发内部分配错误或 segfault，早于 SayukiClus 收集步骤。

CREST-seeded production chain:
  xTB: passed
  ORCA opt: passed
  ORCA freq: passed
  thermo qRRHO: outputs/isomers.free-energy.xyz 4 frames
  final G cluster: outputs/cluster.free-energy.xyz 3 frames
  Gaussian SP: passed

Standard Gaussian+ORCA route:
  Gaussian optfreq: passed
  thermo gaussian qRRHO: outputs/isomers.gaussian-thermo.xyz 3 frames
  ORCA final SP: passed
  thermo combine: outputs/isomers.final-free-energy.xyz 3 frames
  final combined G cluster: outputs/cluster.final-free-energy.xyz 3 frames
  failure checks: gaussian-optfreq failed 0, orca-sp-final failed 0

ASE CPU-only smoke:
  conda env: ~/Software/anaconda3/envs/sayukiclus-ase-cpu
  ASE: 3.28.0, NumPy: 2.4.6, Python: 3.11.15
  doctor --ase: passed
  run --backend ase: 1/1 dopamine frame ok, outputs/isomers.ase-lj.xyz
  sample --engine ase-md: 4 sampled frames, outputs/sampled.ase-lj.xyz
  inspect .sayukiclus/ase-run: failed 0
```

详细教程见 [多巴胺服务器生产验证](dopamine-production.zh.md)。

## 1. 安装 release binary

服务器不需要 `cargo` 或 `rustc`。私有仓库需要 `gh` 登录或 `GH_TOKEN`。

```bash
gh auth login
scripts/install-release.sh v0.4.0-alpha.8 --prefix ~/.local --force
~/.local/bin/sayukiclus --version
```

如果服务器只能手动下载：

```bash
gh release download v0.4.0-alpha.8 \
  -R KaguraSayuki/sayuki-clus \
  -p sayukiclus-x86_64-unknown-linux-musl.tar.gz
tar -xzf sayukiclus-x86_64-unknown-linux-musl.tar.gz
install -m 0755 sayukiclus ~/.local/bin/sayukiclus
```

验收：

- [ ] `sayukiclus --version` 打印版本。
- [ ] `sayukiclus --help` 打印命令列表。
- [ ] 不调用服务器上的 Rust。

## 2. 无外部依赖 smoke

release archive 内有 `scripts/smoke-release.sh`。它适合先确认 binary 本身可运
行；它不是 xTB/CREST/ASE 的真实化学验证。

```bash
SAYUKICLUS_BIN=~/.local/bin/sayukiclus scripts/smoke-release.sh
```

验收：

- [ ] `--version`、`--help`、基础 `isostat` smoke 通过。
- [ ] 失败时记录服务器系统、shell、glibc/musl 相关信息。

## 3. 最小服务器验证 smoke

binary 级 smoke 通过后，运行更完整的无外部依赖服务器验证入口：

```bash
SAYUKICLUS_BIN=~/.local/bin/sayukiclus scripts/server-validation-smoke.sh
```

这个脚本不会调用 Rust、xTB、CREST、ASE，也不会调用 Slurm/PBS 的提交命令。
它验证：

- config-first 的 `workflow --config sayuki.toml --dry-run` 和正式执行；
- fake `traj.xyz -> isomers.xyz -> cluster.xyz` 收集链路；
- 通过 `inspect --failed`、`run --frames` 和 `run --append` 回炉失败 frame；
- Slurm 和 PBS 脚本生成、手动 `run-worker` 执行，以及
  `--scheduler-collect` 收集。

调试时保留工作目录：

```bash
SAYUKICLUS_BIN=~/.local/bin/sayukiclus \
SAYUKICLUS_KEEP_VALIDATION=1 \
scripts/server-validation-smoke.sh
```

验收：

- [ ] 脚本打印 `server validation smoke passed`。
- [ ] 保留工作目录时，`config-first/cluster.xyz` 和
  `config-first/workflow-report.txt` 存在。
- [ ] `recovery/failed.txt` 在回炉前记录了预期失败 frame。
- [ ] `scheduler-slurm/.sayukiclus/slurm/submit.slurm` 和
  `scheduler-pbs/.sayukiclus/pbs/submit.pbs` 已生成。
- [ ] 脚本不要求 `cargo`、`rustc`、`sbatch`、`qsub`、xTB、CREST 或 ASE。

## 4. 手动 fake backend smoke

fake backend 用来验证 `traj.xyz -> isomers.xyz -> cluster.xyz` 主循环，不消耗
真实量化资源。

```bash
mkdir -p /tmp/sayuki-server-smoke
cd /tmp/sayuki-server-smoke
cat > traj.xyz <<'XYZ'
2
E=-1.0
H 0 0 0
H 0 0 0.74
2
E=-0.9
H 0 0 0
H 0 0 0.76
XYZ

sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --command "cp input.xyz result.xyz && echo E=-1.0" \
  --result-xyz result.xyz \
  --energy-regex 'E=([-+0-9.]+)' \
  --workdir .sayukiclus/fake \
  --jobs 1

sayukiclus isostat -i isomers.xyz -o cluster.xyz --report isostat.txt
sayukiclus inspect .sayukiclus/fake
```

验收：

- [ ] `isomers.xyz` 存在。
- [ ] `cluster.xyz` 存在。
- [ ] `inspect` 显示 frame 成功。

## 5. xTB smoke

先确认环境，不要直接开大任务。

```bash
sayukiclus doctor --backend xtb --xtb-bin xtb --input traj.xyz --strict --probe-executables
sayukiclus run -i traj.xyz -o xtb-isomers.xyz --backend xtb --first 1 --jobs 1
sayukiclus isostat -i xtb-isomers.xyz -o xtb-cluster.xyz --report xtb-isostat.txt
```

验收：

- [ ] `doctor` 能找到 xTB。
- [ ] `frame_000001/run.log` 有 xTB 正常结束信息。
- [ ] `xtb-isomers.xyz` 的 comment 中有能量。

### 5.1. g-xTB 气相 smoke

使用官方 g-xTB-enabled xTB binary，不要添加 ALPB/GBSA 设置：

```bash
module load gxtb/2.0.1
GXTB_BIN="$(command -v xtb)"
sayukiclus doctor --backend xtb --xtb-method gxtb --xtb-bin "$GXTB_BIN" --input traj.xyz --strict --probe-executables
sayukiclus run -i traj.xyz -o gxtb-isomers.xyz --backend xtb --xtb-method gxtb --xtb-bin "$GXTB_BIN" --first 1 --jobs 1
sayukiclus isostat -i gxtb-isomers.xyz -o gxtb-cluster.xyz --report gxtb-isostat.txt
```

其他服务器没有该 module 时，把 `GXTB_BIN` 设为官方 g-xTB-enabled xTB binary 的
明确路径。

验收：

- [x] `doctor` 报告该程序公布 `--gxtb`。
- [x] 默认闭壳层渲染命令不含隐式 `--uhf 0`。
- [x] 三重态测试渲染 `--uhf 2`，并以 `MULT=3`、`UHF=2` 成功完成。
- [x] `gxtb-isomers.xyz` 含 `E=`、`source_frame=` 和 `method=gxtb`。
- [x] 完全相同命令复用成功且不改 `run.log`；命令变化后不会复用。
- [x] 生成的 `gxtb-refine` recipe 完成真实 config-first 运行。
- [x] Slurm array worker 加载 `gxtb/2.0.1`，真实执行一帧并以
  `ok=1`、`failed=0` 完成 collect。

## 6. CREST smoke

CREST 是采样工具，走 `sample`，不是 `run --backend crest`。

```bash
sayukiclus doctor --crest --no-plan --strict --probe-executables
sayukiclus sample \
  -i input.xyz \
  -o crest-sampled.xyz \
  --engine crest \
  --crest-bin crest \
  --crest-runtype v3 \
  --threads 4 \
  --workdir .sayukiclus/crest-smoke
sayukiclus isostat -i crest-sampled.xyz -o crest-cluster.xyz --mode cregen --report crest-isostat.txt
```

验收：

- [ ] `crest_conformers.xyz` 或可收集输出存在于 sample workdir。
- [ ] `crest-sampled.xyz` 为 multi-frame XYZ。
- [ ] `isostat` 能处理 CREST 结果。

## 7. ASE smoke

ASE 有两个角色：`run --backend ase` 做逐帧优化/单点；`sample --engine ase-md`
做用户脚本控制的采样。

如果服务器没有系统级 ASE，但有 conda，可以先创建 CPU-only 环境。这个环境不需要
GPU，也不安装任何深度学习势；下面示例只用 ASE 内置 Lennard-Jones calculator 做接
口 smoke，不能作为化学结论。仓库示例脚本在 `examples/ase_lj_bridge.py` 和
`examples/ase_lj_sampler.py`。

```bash
~/Software/anaconda3/bin/conda create -y -n sayukiclus-ase-cpu \
  -c conda-forge python=3.11 ase numpy

ASE_PY=~/Software/anaconda3/envs/sayukiclus-ase-cpu/bin/python
$ASE_PY -c "import ase, numpy; print(ase.__version__); print(numpy.__version__)"
```

```bash
sayukiclus doctor --ase --backend ase --ase-python "$ASE_PY" --ase-script my_ase_bridge.py --input traj.xyz --strict --probe-executables
sayukiclus run \
  -i traj.xyz \
  -o ase-isomers.xyz \
  --backend ase \
  --ase-python python3 \
  --ase-script my_ase_bridge.py \
  --first 1 \
  --jobs 1

sayukiclus doctor --source sample --engine ase-md \
  --input input.xyz \
  --ase-python python3 \
  --ase-script my_ase_sampler.py \
  --strict \
  --probe-executables
```

验收：

- [x] Python 环境能 import ASE 和目标 calculator。
- [x] 脚本写出 `ase.xyz` 或 `--ase-result` 指定文件。
- [x] 日志含可解析能量，默认推荐 `ASE_ENERGY=<eV>`。

`sayuki` 上的复现实例：

```bash
cd <ase-smoke-workdir>
ASE_PY=~/Software/anaconda3/envs/sayukiclus-ase-cpu/bin/python

sayukiclus doctor --source run --backend ase --ase --strict --probe-executables \
  --input inputs/dopamine.seed.xyz \
  --workdir .sayukiclus/ase-doctor \
  --ase-python "$ASE_PY" \
  --ase-script scripts/ase_lj_bridge.py

sayukiclus run \
  -i inputs/dopamine.seed.xyz \
  -o outputs/isomers.ase-lj.xyz \
  --backend ase \
  --ase-python "$ASE_PY" \
  --ase-script scripts/ase_lj_bridge.py \
  --workdir .sayukiclus/ase-run \
  --first 1 \
  --jobs 1

sayukiclus sample \
  -i inputs/dopamine.seed.xyz \
  -o outputs/sampled.ase-lj.xyz \
  --engine ase-md \
  --ase-python "$ASE_PY" \
  --ase-script scripts/ase_lj_sampler.py \
  --ase-output ase_sampled.xyz \
  --ase-args "--frames 4 --displacement 0.05 --seed 7" \
  --workdir .sayukiclus/ase-sample \
  --threads 1 \
  --charge 0 \
  --uhf 0
```

## `doctor` 使用边界

- [x] `doctor --no-plan` 适合只做静态可执行程序检查，不要求输入 XYZ 存在。
- [x] `doctor --config sayuki.toml --strict` 适合真实任务前检查配置和输入。
- [x] `doctor --crest --no-plan --strict --probe-executables` 适合先确认 CREST
  是否可调用。
- [x] `doctor --ase` 检查 ASE Python/脚本可见性和任务规划；
  `--probe-executables` 显式启用直接 Python 可执行文件的隔离
  `import ase` version 探测。
- [ ] `doctor` 不能证明真实化学任务会收敛；仍需小体系 smoke。
