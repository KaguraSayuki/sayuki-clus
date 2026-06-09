# 服务器验证手册

更新日期：2026-06-08。

目标是在没有 Rust 环境的服务器上确认 release binary、fake backend、真实 xTB、
真实 CREST 和真实 ASE 流程可用。当前状态：文档和 release 已准备，真实服务器验
证待执行。

## 验收状态

- [x] `v0.2.0-alpha.1` prerelease 已发布。
- [x] Linux `x86_64-unknown-linux-musl` archive 已生成并上传。
- [x] installer 和 release smoke 脚本已随包发布。
- [x] 已有无外部依赖的服务器验证入口：
  `scripts/server-validation-smoke.sh`。
- [ ] 在无 Rust 服务器安装并运行 binary。
- [ ] 在服务器运行 fake backend smoke。
- [ ] 在服务器运行 Slurm/PBS prepare、worker 和 collect smoke。
- [ ] 在服务器运行真实 xTB smoke。
- [ ] 在服务器运行真实 CREST smoke。
- [ ] 在服务器运行真实 ASE smoke。

## 1. 安装 release binary

服务器不需要 `cargo` 或 `rustc`。私有仓库需要 `gh` 登录或 `GH_TOKEN`。

```bash
gh auth login
scripts/install-release.sh v0.2.0-alpha.1 --prefix ~/.local --force
~/.local/bin/sayukiclus --version
```

如果服务器只能手动下载：

```bash
gh release download v0.2.0-alpha.1 \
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

- [ ] Python 环境能 import ASE 和目标 calculator。
- [ ] 脚本写出 `ase.xyz` 或 `--ase-result` 指定文件。
- [ ] 日志含可解析能量，默认推荐 `ASE_ENERGY=<eV>`。

## `doctor` 使用边界

- [x] `doctor --no-plan` 适合只检查可执行程序，不要求输入 XYZ 存在。
- [x] `doctor --config sayuki.toml --strict` 适合真实任务前检查配置和输入。
- [x] `doctor --crest --no-plan --strict` 适合先确认 CREST 是否可调用。
- [x] `doctor --ase` 检查 ASE Python/脚本可见性，以及 ASE run 或 ASE-MD
  sample 规划。
- [ ] `doctor` 不能证明真实化学任务会收敛；仍需小体系 smoke。
