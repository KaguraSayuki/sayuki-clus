# 后端说明

SayukiClus 通过小型 adapter 调用外部程序。调度器保持通用；后端模块只负责准
备输入、构造命令、提取能量和收集结果。

所有 backend flag、默认值、别名和校验规则见 [CLI 参考](cli-reference.zh.md)。
本页重点说明各后端适合做什么。

日常生产任务仍建议把这些设置写入 `sayuki.toml`，并用
`workflow --config sayuki.toml --dry-run` 审核计划。本页的长命令主要用于展示
adapter 机制、临时覆盖和调试。

## 后端选择

| 需求 | 推荐后端 | 说明 |
| --- | --- | --- |
| 便宜几何优化和第一轮构象清理 | xTB | 最适合先打通 `traj.xyz -> isomers.xyz`。 |
| 从单个结构做成熟构象采样 | `sample` 调 CREST | 用 `sample` 或 `workflow --source sample`，不是 `run`。 |
| 高级 DFT、后 HF、TDDFT 或生产单点 | ORCA 或 Gaussian | 如果目标能量不是 SayukiClus adapter 内置解析的 total energy，用 `--energy-regex`。 |
| 传统半经验流程 | MOPAC | SayukiClus MOPAC adapter 会先把 heat of formation 当 kcal/mol，再转换为 Hartree。 |
| 格式转换、加/删氢、力场预优化 | Open Babel | 适合作准备步骤，不适合作最终电子能量排序。 |
| MAPLE 原生命令行 MLFF 单点、优化或频率 | MAPLE | 第一版 CLI preset 支持 `sp`、`opt` 和 `freq`；真实服务器验证仍待做。 |
| 自定义 calculator、MLFF 采样或实验性优化脚本 | ASE bridge 或 ASE-MD | 用户脚本负责化学逻辑，SayukiClus 负责调度和收集。 |

## 通用命令

不支持的程序可以先走通用命令：

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --command "cp input.xyz result.xyz && echo E=-1.0" \
  --result-xyz result.xyz \
  --energy-regex 'E=([-+0-9.]+)'
```

generic `run` 路径在未设置 `--energy-unit` 时把捕获能量当 Hartree。需要时使用
`--energy-unit ev`、`--energy-unit kcal/mol` 或 `--energy-unit kj/mol`。

## xTB

xTB preset 执行 `xtb input.xyz --opt ...`，收集 `xtbopt.xyz`，并提取
`TOTAL ENERGY`。

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --backend xtb \
  --xtb-gfn 2 \
  --xtb-opt-level tight \
  --xtb-solvent water \
  --xtb-solvent-model alpb \
  --jobs 8
```

适合便宜预筛、溶剂敏感的构象排序，以及高级单点前的半经验清理。配置文件中
推荐用 `[resources].jobs` 和 `[resources].cores_per_job` 描述资源；长 CLI 中的
`--jobs 8 --xtb-parallel 4` 仍可用于临时覆盖，大约会请求 32 个核心。
如果 xTB 阶段需要和其他程序不同的资源，写 `[resources.xtb]` 覆盖默认值。
Slurm/PBS 模式下 `cores_per_job` 会用于推断每个 array task 的 CPU 数，并设置
OMP/MKL/OpenBLAS 线程环境。

## ORCA

ORCA preset 写出 `orca.inp`，执行 `orca orca.inp`，收集 `orca.xyz`，并提取
`FINAL SINGLE POINT ENERGY`。

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --backend orca \
  --orca-keywords "B97-3c Opt XYZFILE" \
  --orca-pal 8
```

如果 `--orca-keywords` 中没有 `XYZFILE`，SayukiClus 会自动补上。

适合 DFT、double-hybrid、local correlation 等生产优化或单点。方法、基组、
`Opt` 或单点设置写在 `--orca-keywords`；多行 `%scf`、溶剂等控制写在
`--orca-blocks`。配置文件中推荐用 `[resources].cores_per_job` 控制默认并行，
再用 `[resources.orca]` 覆盖 ORCA 专属资源；它会写入 `%pal nprocs N end`，
并用于 Slurm/PBS `cpus-per-task` 推断。worker 默认把 OMP/MKL/OpenBLAS 线程
设为 `1`，避免每个 ORCA rank 再额外开线程。

如果 ORCA 没有生成 `orca.xyz`，SayukiClus 会把输入几何作为 fallback 结果写出，
并继续记录解析到的 `FINAL SINGLE POINT ENERGY`。

## Gaussian

Gaussian preset 写出 `gaussian.gjf`，执行 `g16 < gaussian.gjf`，提取常见
SCF/MPn/CC/TDDFT 能量，并从最后一个 orientation block 恢复优化坐标。

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --backend gaussian \
  --gaussian-route "MP2/6-31G(d) Opt" \
  --gaussian-mem 8GB \
  --gaussian-nprocshared 8 \
  --gaussian-chk frame.chk
```

如果 Gaussian 没有可解析坐标，SayukiClus 会把输入几何作为 single-point
fallback 写出。包含 `Error termination` 的日志会使该 frame 失败。

如果目标能量是 ONIOM、热化学、某个特定激发态，或不在 SayukiClus Gaussian
adapter 内置能量模式中的其他量，请使用自定义 `--energy-regex`。

后续可能要频率、重启或轨道分析时保留 `%Chk`。只有存储策略要求时才使用
`--gaussian-no-chk`。后 HF 和 TDDFT 任务建议先用一个 frame dry-run，确认
`run.log` 中解析的是想要的能量。配置文件中推荐用
`[resources].cores_per_job` 控制默认并行，再用 `[resources.gaussian]` 覆盖
Gaussian 专属资源；生成输入时会写 `%NProcShared`，模板检查接受 `%NProc`/
`%NProcShared`，并用于 Slurm/PBS CPU 推断和 OMP/MKL/OpenBLAS 线程环境。

## MOPAC

MOPAC preset 写出 `mopac.mop`，运行 MOPAC，捕获 `mopac.out` 和 `mopac.arc`，
收集 `mopac.xyz`，并把 `FINAL HEAT OF FORMATION` 从 kcal/mol 转成 Hartree。

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --backend mopac \
  --mopac-keywords "PM7 PRECISE"
```

适合需要兼容既有半经验流程的场景。日志中出现 abandoned 或 SCF 失败时，
SayukiClus 会把该 frame 标为失败。

## Open Babel

Open Babel preset 用于格式转换、氢处理、3D 坐标生成和力场预优化。SayukiClus
不会为这个 adapter 设置电子能量 regex。

```bash
sayukiclus run \
  -i traj.xyz \
  -o preopt.xyz \
  --backend openbabel \
  --obabel-gen3d \
  --obabel-minimize \
  --obabel-ff MMFF94 \
  --obabel-steps 1500
```

适合 xTB 或量化计算前的输入清理。除非明确采用力场模型，否则不要把力场能量当
最终构象布居。

## ASE Bridge

`run --backend ase` 用于用户提供的优化或单点脚本。脚本会被复制到每个 frame
目录，并收到：

- `SAYUKICLUS_INPUT`
- `SAYUKICLUS_OUTPUT`
- `SAYUKICLUS_CHARGE`
- `SAYUKICLUS_MULTIPLICITY`
- `SAYUKICLUS_UHF`
- `SAYUKICLUS_FRAME_INDEX`

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --backend ase \
  --ase-python python3 \
  --ase-script ase_runner.py \
  --ase-result ase.xyz
```

SayukiClus ASE adapter 默认识别日志中的 `ASE_ENERGY=...` 或
`ASE_ENERGY: ...`，并按 eV 处理。

当每个输入 frame 都要独立优化或单点时使用 run bridge。早期 MLFF calculator
目前也建议先通过这个入口接入。

## MAPLE CLI Preset

`run --backend maple` 是 MAPLE 命令行的原生 adapter，用于逐帧单点或优化。
SayukiClus 会在每个 frame 目录写 `maple.inp`，用 `XYZ input.xyz` 引用复制后
的输入几何，执行 `maple maple.inp`，并把 `Energy:` 行按 Hartree 解析。

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.maple.xyz \
  --backend maple \
  --maple-model ani2x \
  --maple-task opt \
  --maple-device cpu \
  --maple-opt-method lbfgs \
  --maple-opt-level tight
```

`--maple-task opt` 会收集 `maple_opt.xyz`。`--maple-task sp` 通常只有能量、
不写优化几何，因此 SayukiClus 会把输入几何作为 `maple.xyz` fallback 写出，并
保留解析到的 Hartree 能量。`--maple-task freq` 会把输入几何作为
`maple_freq.xyz` 写出，频率细节仍保留在 `run.log` / `*_freq.out`。TS、IRC、
NEB 和 PES scan 不支持也不规划；它们不适合普通 one-frame-in、one-frame-out
的 `run` 管线。

环境模块、virtualenv、GPU 变量等放在 `[maple].setup`。SayukiClus 不接管
MAPLE 安装、模型下载、Python 包或 GPU runtime。

## CREST Sampling

CREST 是采样来源，不是逐帧优化后端。

```bash
sayukiclus sample \
  -i input.xyz \
  -o sampled.xyz \
  --engine crest \
  --crest-bin crest \
  --crest-runtype v3 \
  --collect conformers
```

收集目标：

- `crest_conformers.xyz`
- `crest_rotamers.xyz`

`--crest-input` 和 `--crest-cinp` 会把文件复制到 sample 工作目录。
`--crest-fix-atoms`、`--crest-constrain-atoms`、`--crest-wall` 和
`--crest-cma` 生成的 xTB-style block 会追加到复制后的 `--cinp` 文件；没有
手写文件时会创建 `crest-constraints.inp`。SayukiClus 接受 `1-4` 这样的 atom
range，但写入 CREST constraint 文件前会展开成逗号列表，以避开 `sayuki` 上
CREST 3.0.2 的 parser 兼容性问题。`$constrain` 和 `$wall` helper 在正式生产前
建议先用目标 CREST 版本做小体系 `--dry-run` 或服务器 smoke。

## ASE-MD Sampling

`sample --engine ase-md` 运行用户提供的采样脚本，并收集脚本输出。

```bash
sayukiclus sample \
  -i input.xyz \
  -o sampled.xyz \
  --engine ase-md \
  --ase-python python3 \
  --ase-script ase_sampler.py \
  --ase-output ase_sampled.xyz \
  --sample-stride 10 \
  --ase-temperature 300 \
  --ase-timestep 0.5 \
  --ase-model mace-small \
  --ase-seed 7 \
  --ase-device cpu
```

采样脚本会收到 `SAYUKICLUS_INPUT`、`SAYUKICLUS_OUTPUT`、
`SAYUKICLUS_CHARGE`、`SAYUKICLUS_UHF`、可选的 `SAYUKICLUS_THREADS`，
以及 `SAYUKICLUS_TEMPERATURE_K`、`SAYUKICLUS_TIMESTEP_FS`、
`SAYUKICLUS_FRICTION`、`SAYUKICLUS_MODEL`、`SAYUKICLUS_SEED`、
`SAYUKICLUS_DEVICE` 等可选结构化 metadata 变量。

当 ASE 负责生成构象，而不是只优化已有 frame 时，使用 ASE-MD。采样脚本应把
multi-frame XYZ 写到 `SAYUKICLUS_OUTPUT`。设置 `--sample-stride N` 时，
SayukiClus 会保留第一帧并每 N 帧保留一帧，并把 `sample_*` provenance 标签
写入收集后的 XYZ 注释，供后续 `isostat --report` 汇总。

## 剩余后端缺口

MAPLE 真实服务器验证、GPU setup 文档、更完整 Shermo parity 和 Molclus
`gentor`/`genmer` 对齐仍在 `Plan.md` 中单独跟踪。
