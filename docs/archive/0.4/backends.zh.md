# 后端说明

> 本页写于 SayukiClus 0.4。1.0 取消了这里描述的项目文件、stage 和 `plan`、`submit`、`collect`、`final` 等命令；1.0 的用法见 [快速开始](../../quickstart.zh.md) 和 [任务参考](../../job-reference.zh.md)。本页关于 `isostat`、`gen`、`thermo` 的内容仍然有效。

SayukiClus backend adapter 是外部程序的小包装层。它负责准备文件、渲染命令、解
析能量、收集结果几何并标记 frame 成功或失败。科学方法本身仍由外部程序负责。

日常工作通过项目模板和 TOML 选择后端，然后先审核：

```bash
sayukiclus check
sayukiclus plan <stage>
```

长 `run` 或 `sample` 命令主要用于测试、调试和自定义自动化。

## 后端怎么选

| 用户需求 | 推荐路径 |
| --- | --- |
| 便宜优化和第一轮过滤 | xTB，通过 `run` 或生成项目 |
| 成熟构象采样 | CREST through `sample` |
| DFT opt/freq 或高等级单点 | Gaussian 和 ORCA |
| 半经验 legacy 兼容 | MOPAC |
| 格式清理、加氢、力场预优化 | Open Babel |
| 用户自管 Python calculator 或 MLFF 脚本 | ASE bridge 或 ASE-MD |
| MAPLE CLI 单点、优化或频率检查 | MAPLE |
| 尚无 adapter 的外部工具 | Generic `run --command` |

## xTB

典型用途：便宜预优化和半经验清理。

SayukiClus 写入 `input.xyz`，运行 `xtb input.xyz --opt ...`，收集
`xtbopt.xyz`，解析 `TOTAL ENERGY`。

只有 xTB 打印了 `GEOMETRY OPTIMIZATION CONVERGED`，帧才算完成。优化步数用完时 xTB 照样正常退出并留下 `xtbopt.xyz`；SayukiClus 会扣下这个帧，`retry --from-last-geometry` 从 xTB 最后写出的结构接着算（xTB 6.7.1 写在 `xtbopt.xyz`）。

用户常用控制：

- `method = "gxtb"`：启用当前仅支持气相的 preliminary g-xTB 路线
- `gfn`
- `opt_level`
- `solvent`
- `solvent_model`
- `[resources]` 和 `[resources.xtb]`

xTB 失败或没有写出 `xtbopt.xyz` 时，看对应 frame 目录里的 `run.log`。

### g-xTB 精修

g-xTB 在 SayukiClus 中是 xTB method，不是另一套 backend。上游当前发行版使用基于
xTB 6.7.1 的 driver，并沿用 `xtbopt.xyz` / `TOTAL ENERGY` 生命周期：

```toml
[run]
backend = "xtb"

[xtb]
bin = "/opt/gxtb/bin/xtb"
method = "gxtb"
opt_level = "tight"
```

可用 `sayukiclus recipe write gxtb-refine` 生成完整的精修与重排序任务文件。
`doctor --strict` 默认只验证路径和配置而不执行程序；加上
`--probe-executables` 后才会检查目标程序的 help 是否公布 `--gxtb`。只看普通
xTB version string 无法区分是否为 g-xTB-enabled build。

上游 g-xTB 溶剂支持仍属 preliminary，因此当前结构化集成只允许气相。
`method = "gxtb"` 不能和 `gfn`、`solvent`、`solvent_model` 或
`solvent_reference` 同时设置。仍可通过原始 `args` 显式试验上游溶剂参数，但这不
属于推荐生产路线。

普通闭壳层不会传 `--uhf`：上游 g-xTB 即使看到 `--uhf 0` 也会启用
unrestricted wavefunction。由 multiplicity 推导出的开壳层会收到 `--uhf N`；用户
显式设置全局 `uhf = 0` 时仍表示强制 unrestricted。收集后的 XYZ comment 带
`method=gxtb`。`resume` 只有在旧 frame 记录的完整命令与当前命令相同时才复用，
避免静默混合 GFN 与 g-xTB 结果。

当前上游版本仍标记为 preliminary，参数也已不同于原始预印本 benchmark。需要可
复现结果时应固定并记录 executable 版本。参见 [g-xTB 官方仓库](https://github.com/grimme-lab/g-xtb)。

## CREST 采样

典型用途：从一个输入结构生成 conformers 或 rotamers。

CREST 是 `sample` engine，不是 `run` backend。SayukiClus 在 sample 工作目录运行
CREST，收集 `crest_conformers.xyz`、`crest_rotamers.xyz` 或两者。

用户常用控制：

- `[sample].input`
- `[sample].collect`
- `[crest].runtype`
- `[crest].mtd_routes` 用于 CREST `-nmtd`，`[crest].threads_per_route` 用于推导总 `-T`
- `[crest].args` 用于没有专门键的 CREST 参数。项目模板不设 `-mdlen`，由 CREST 按分子决定长度。固定长度的单位是 ps，不随分子大小变化。
- `[crest].input` 用于 CREST TOML passthrough
- `[crest].cinp` 用于外部约束
- `[resources]` 和 `[resources.crest]`

`[resources.crest].cores_per_job` 是总 `-T`。设置 `mtd_routes` 时，SayukiClus
会额外给 CREST 传 `-nmtd <routes>`；设置 `threads_per_route` 时，SayukiClus
会校验或推导总 `-T`，并导出 `SAYUKICLUS_CREST_*` 环境变量。CREST 没有独立的
“每条 MTD 几线程”公开参数，所以每条 route 的实际绑核仍由 CREST 内部调度和
Slurm 分配共同决定。

特殊 CREST constraint block 要在目标 CREST build 上验证；不同版本解析行为可能
不同。

## Gaussian

典型用途：opt/freq 阶段、单点，以及最终自由能排序所需的频率校正 provenance。

SayukiClus 写入 `gaussian.gjf`，运行 `g16 < gaussian.gjf`，解析常见电子能，从
最后一个 orientation table 恢复 `gaussian.xyz`，并把 `Error termination` 视为
失败 frame。正常结束的单点如果没有可解析坐标，会回退到输入几何。

只有 `Normal termination of Gaussian` 出现在最后一个作业步开始之后，帧才算完成，所以 `Opt Freq` 在频率步被中断时会被扣下。优化还要求有 `Stationary point found`。

推荐生产模式：

- 方法、route、基组、溶剂模型和 `%Chk` 策略放在原生 `.gjf` 模板。
- 用 `[resources.gaussian]` 写核心、内存、队列槽位和 walltime。
- 只有内置 parser 不是你要的能量时才用自定义 `energy_regex`。

## ORCA

典型用途：生产 DFT、高等级单点，以及 ORCA-only 优化/频率 fallback。

SayukiClus 写入 `orca.inp`，运行 `orca orca.inp`，收集 `orca.xyz`，解析
`FINAL SINGLE POINT ENERGY`。单点任务可能不产生 `orca.xyz`；这种情况下
SayukiClus 会用输入几何配合解析出的能量写结果。

只有 ORCA 打印了 `ORCA TERMINATED NORMALLY` 且最后一次 SCF 没有失败，帧才算完成。优化还要求有 `THE OPTIMIZATION HAS CONVERGED` 和 `orca.xyz`，并且从不回退到输入几何。优化达到步数上限时 ORCA 仍会正常结束；SayukiClus 会扣下这个帧，`retry --from-last-geometry` 从 `orca.xyz` 接着算。

推荐生产模式：

- 方法、基组、溶剂和多行 block 放在原生 `.inp` 模板。
- 用 `[resources.orca]` 控制 `%pal`、scheduler CPU 推断、内存、队列槽位和
  walltime。ORCA 通过 `mpirun` 运行 `%pal`，所以 Slurm 脚本在单节点上申请
  `--ntasks=N --cpus-per-task=1`。ORCA 并行时还要求用完整路径启动，所以
  `orca` 这样的裸 `[orca].bin` 会在运行时从 PATH 解析，时机在 `setup` 和
  scheduler prelude 之后。
- 收敛、license 或环境问题优先看 `run.log`。

## MOPAC

典型用途：兼容已有半经验流程。

SayukiClus 写入 `mopac.mop`，运行 MOPAC，读取 `mopac.out` 或 `mopac.arc`，收集
`mopac.xyz`，并把 `FINAL HEAT OF FORMATION` 从 kcal/mol 转成 Hartree。失败或
abandoned SCF 日志会让 frame 失败。

自定义 regex 捕获 eV、kJ/mol、kcal/mol 或 Hartree 时，用 `energy_unit`。

## Open Babel

典型用途：格式转换、加氢、3D 生成和力场预优化。

SayukiClus 运行 `obabel input.xyz -O obabel.xyz ...` 并收集 `obabel.xyz`。这个
adapter 不定义电子能 parser。

Open Babel 适合作准备步骤；除非你明确想用力场模型排序，否则不要把它当成最终
电子能排名。

## ASE Bridge 和 ASE-MD

典型用途：用户自管 Python calculator、MLFF 实验或采样脚本。

`run --backend ase` 会把 bridge 脚本复制到每个 frame 目录，并设置：

- `SAYUKICLUS_INPUT`
- `SAYUKICLUS_OUTPUT`
- `SAYUKICLUS_CHARGE`
- `SAYUKICLUS_MULTIPLICITY`
- `SAYUKICLUS_UHF`
- `SAYUKICLUS_FRAME_INDEX`

`sample --engine ase-md` 会运行一个 sampler 脚本并收集 multi-frame XYZ。Python
脚本负责模型加载、device 选择和 calculator 行为。

## MAPLE CLI

典型用途：目标机器上有 `maple` CLI 时，做 MAPLE-native 单点、优化或频率任务。

SayukiClus 写入 `maple.inp`，引用 `input.xyz`，运行 `maple maple.inp`，优化任务
收集 `maple_opt.xyz`，并把 `Energy:` 解析为 Hartree。单点和频率任务回退到输入
几何。

这个 adapter 不支持，也不计划支持：

- TS search
- IRC
- scan
- NEB

真实 MAPLE 验证等待合适机器。

## Generic Command

外部工具没有专用 adapter 时，用 generic `run`：

```bash
sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --command "cp input.xyz result.xyz && echo E=-1.0" \
  --result-xyz result.xyz \
  --energy-regex 'E=([-+0-9.]+)'
```

Generic 捕获的能量默认是 Hartree，除非用 `energy_unit` 或 `--energy-unit` 指明。

## 后端调试清单

1. 运行 `sayukiclus check`。
2. 运行 `sayukiclus plan <stage>`。
3. 检查生成的原生输入模板。
4. 大规模提交前先跑一个 frame 或小测试。
5. 帧失败时用 `sayukiclus log <stage> <frame>` 读取 `run.log`。
6. 项目阶段恢复用 `status`、`retry` 和 `collect`。
