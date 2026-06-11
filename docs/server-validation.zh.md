# 服务器验证手册

更新日期：2026-06-11。

目标是在没有 Rust 环境的服务器上确认 release binary、fake backend、真实 xTB、
真实 CREST 和真实 ASE 流程可用。`sayuki` 服务器已经完成 release 安装 smoke、
无外部依赖 server-validation smoke，以及 dopamine 小体系 Slurm+xTB+Gaussian
optfreq+ORCA single-point 生产 smoke。真实 CREST 采样已通过 dopamine 复测，
ASE CPU-only conda smoke 也已通过。

## 验收状态

- [x] `v0.3.0-alpha.1` prerelease 已发布；`sayuki` 上的真实生产 smoke 来自
  `v0.2.0-alpha.1` release 安装和后续 `dev` 修复版本。
- [x] Linux `x86_64-unknown-linux-musl` archive 已生成并上传。
- [x] installer 和 release smoke 脚本已随包发布。
- [x] 已有无外部依赖的服务器验证入口：
  `scripts/server-validation-smoke.sh`。
- [x] 在无 Rust 服务器安装并运行 release binary。
- [x] 在服务器运行 fake backend smoke。
- [x] 在服务器运行 Slurm/PBS prepare、worker 和 collect smoke。
- [x] 在服务器运行真实 xTB smoke。
- [x] 在服务器运行真实 ORCA opt/freq smoke。
- [x] 在服务器运行真实 Gaussian single-point smoke。
- [x] 在服务器运行真实 Gaussian optfreq + ORCA single-point + `thermo combine`
  标准路线 smoke。
- [x] 在服务器运行真实 CREST sampling smoke。
- [x] 在服务器运行真实 CREST 3 TOML passthrough + `--crest-cinp` smoke。
- [x] 在服务器运行真实 ASE smoke。

## `sayuki` 验证记录

日期：2026-06-10。

服务器：

```text
host: Candle
OS: Ubuntu 24.04.4 LTS, Linux 6.17.0-22-generic, x86_64
Slurm partition: candle
Slurm CPUs at validation time: 48 allocated / 48 idle / 96 total
```

安装和基础 smoke：

```text
release installed: v0.2.0-alpha.1 -> ~/.local/bin/sayukiclus
release smoke: passed
server-validation smoke root:
  ~/sayukiclus-runs/server-validation-20260610-113526
server-validation result:
  config-first fake workflow passed
  failed-frame recovery passed
  Slurm/PBS prepare + run-worker + collect passed
```

当前 production smoke 使用从本地 `dev` 工作树同步并在服务器用户目录编译的
`~/.local/bin/sayukiclus`，因为验证期间修复了 post-release 的 ORCA failure 检
测和 backend 能量写回问题。

真实后端：

```text
xTB: 6.7.1, Slurm job 669, 6/6 frames completed
ORCA: 6.1.1, Slurm jobs 677 and 679, opt/freq 2/2 frames completed
Gaussian: 16 C.02, Slurm job 681, SP 2/2 frames completed
CREST: 3.0.2, Slurm job 683, sample 11 frames -> cluster 8 frames
CREST TOML+cinp: Slurm job 715, sample 8 frames -> cluster 7 frames
Standard route: Gaussian optfreq job 705, ORCA final SP job 708, thermo combine
Open Babel: 3.1.1 executable found, --gen3d hung during dopamine input prep
ASE: 3.28.0 in conda env sayukiclus-ase-cpu, CPU-only smoke passed
```

多巴胺生产 smoke 目录：

```bash
~/sayukiclus-runs/dopamine-prod-20260610-114104
~/sayukiclus-runs/dopamine-crest-prod-20260610-143915
~/sayukiclus-runs/ase-cpu-smoke-20260610-181426
~/Work/sayukiclus-runs/crest-toml-cinp-fix-smoke-20260611-102643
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
  Slurm job 683: COMPLETED, 00:12:08, exit 0:0
  outputs/sampled.crest.xyz: 11 frames
  outputs/cluster.crest.xyz: 8 frames

CREST TOML + --crest-cinp smoke:
  binary: dev build installed as ~/.local/bin/sayukiclus 0.3.0-alpha.1
  work root: ~/Work/sayukiclus-runs/crest-toml-cinp-fix-smoke-20260611-102643
  command includes: --crest-input crest-smoke.toml --crest-cinp fix-constraints.inp
  cinp block: $fix atoms: 20,21
  Slurm job 715: COMPLETED, 00:00:07, exit 0:0, 4 CPUs
  outputs/sampled.toml-cinp-fix.xyz: 8 frames
  outputs/cluster.toml-cinp-fix.xyz: 7 frames
  note: CREST 3.0.2 on sayuki accepts $fix via --cinp. In dry parse tests,
        $constrain and $wall blocks passed through --cinp triggered CREST
        internal allocation errors or segfaults before any SayukiClus
        collection step.

CREST-seeded production chain:
  xTB job 684: 8/8 ok
  ORCA opt job 692: 6/6 ok
  ORCA freq job 698: 4/4 ok
  thermo qRRHO: outputs/isomers.free-energy.xyz 4 frames
  final G cluster: outputs/cluster.free-energy.xyz 3 frames
  Gaussian SP job 702: 3/3 ok

Standard Gaussian+ORCA route:
  Gaussian optfreq job 705: 3/3 ok
  thermo gaussian qRRHO: outputs/isomers.gaussian-thermo.xyz 3 frames
  ORCA final SP job 708: 3/3 ok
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
scripts/install-release.sh v0.3.0-alpha.1 --prefix ~/.local --force
~/.local/bin/sayukiclus --version
```

如果服务器只能手动下载：

```bash
gh release download v0.3.0-alpha.1 \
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
sayukiclus doctor --backend xtb --xtb-bin xtb --input traj.xyz --strict
sayukiclus run -i traj.xyz -o xtb-isomers.xyz --backend xtb --first 1 --jobs 1
sayukiclus isostat -i xtb-isomers.xyz -o xtb-cluster.xyz --report xtb-isostat.txt
```

验收：

- [ ] `doctor` 能找到 xTB。
- [ ] `frame_000001/run.log` 有 xTB 正常结束信息。
- [ ] `xtb-isomers.xyz` 的 comment 中有能量。

## 6. CREST smoke

CREST 是采样工具，走 `sample`，不是 `run --backend crest`。

```bash
sayukiclus doctor --crest --no-plan --strict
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
sayukiclus doctor --ase --backend ase --ase-python python3 --ase-script my_ase_bridge.py --input traj.xyz --strict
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
  --strict
```

验收：

- [x] Python 环境能 import ASE 和目标 calculator。
- [x] 脚本写出 `ase.xyz` 或 `--ase-result` 指定文件。
- [x] 日志含可解析能量，默认推荐 `ASE_ENERGY=<eV>`。

`sayuki` 上的复现实例：

```bash
cd ~/sayukiclus-runs/ase-cpu-smoke-20260610-181426
ASE_PY=~/Software/anaconda3/envs/sayukiclus-ase-cpu/bin/python

sayukiclus doctor --source run --backend ase --ase --strict \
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

- [x] `doctor --no-plan` 适合只检查可执行程序，不要求输入 XYZ 存在。
- [x] `doctor --config sayuki.toml --strict` 适合真实任务前检查配置和输入。
- [x] `doctor --crest --no-plan --strict` 适合先确认 CREST 是否可调用。
- [x] `doctor --ase` 检查 ASE Python/脚本可见性，以及 ASE run 或 ASE-MD
  sample 规划。
- [ ] `doctor` 不能证明真实化学任务会收敛；仍需小体系 smoke。
