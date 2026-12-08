# 故障排查

> 本页写于 SayukiClus 0.4。1.0 取消了这里描述的项目文件、stage 和 `plan`、`submit`、`collect`、`final` 等命令；1.0 的用法见 [快速开始](../../quickstart.zh.md) 和 [任务参考](../../job-reference.zh.md)。本页关于 `isostat`、`gen`、`thermo` 的内容仍然有效。

先用生产恢复命令定位问题：

```bash
sayukiclus check
sayukiclus plan <stage>
sayukiclus status
sayukiclus status <stage>
sayukiclus retry <stage>
sayukiclus collect <stage>
sayukiclus archive <stage>
```

这些命令说明问题位置后，再使用低层命令深入检查。

在项目目录中，`sayukiclus status` 会显示包含阶段（`STAGE`）、命令
（`COMMAND`）、调度器（`SCHED`）、任务编号（`JOB`）、队列状态（`QUEUE`）、
帧摘要（`FRAMES`）、产物状态（`OUTPUT`）和下一步（`NEXT`）的表格。队列状态
来自已记录任务编号的尽力查询；帧摘要来自运行工作目录中的本地 SayukiClus 状
态。登录节点队列命令不可用或很慢时，使用 `sayukiclus status --no-query` 或
`sayukiclus status <stage> --no-query`。

## 记事本保存的文件

配置、`.xyz`、`.gjf`、`.inp`、模板都可以用记事本编辑。BOM、Windows 换行符、“Unicode”和 ANSI（GBK）编码都能读取，注释和标题里的中文不影响计算。

路径这类取值例外：如果 ANSI 编码的配置文件里有中文取值，SayukiClus 会报出行号，并提示 `save the file as UTF-8`。把文件另存为 UTF-8，或者这一行改用英文。

## 大任务前

在 Slurm 上，`sayukiclus check` 会用 `sinfo` 比较每个阶段：分区不存在、CPU 或内存超过单个节点都会判为失败。模板里的值描述的是另一个集群，所以要先设置 `[scheduler].queue` 和 `[resources]`。排队的阶段没有 `memory_per_job` 或 `walltime` 时，无论 Slurm 还是 PBS，`check` 都会警告：作业脚本里没有内存或时限那一行，用的是队列的默认值。

先跑：

```bash
sayukiclus check
sayukiclus plan <stage>
```

确认：

- 输入路径存在；
- 后端可执行程序能找到；
- 原生模板路径正确；
- 资源请求符合队列；
- 计划命令是你想跑的方法。

## Scheduler 阶段没有产物

检查阶段：

```bash
sayukiclus status <stage>
sayukiclus collect <stage>
```

如果队列状态是运行中（`running`）或等待中（`pending`），说明调度器仍能看到任
务，可以等待或用站点工具继续检查。如果是不在队列中（`not-in-queue`），任务可
能已经结束或离开调度器历史，运行 `collect` 读取本地帧状态。`FRAMES` 里出现
`never-started` 表示这些帧开始之前作业就结束了，通常是 `[scheduler].prelude` 的
命令失败；`status` 会显示作业日志的最后一行，修好后运行 `retry <stage>`。如果是查询不可用
（`query-unavailable`），说明队列命令缺失或失败，但本地帧状态仍然可用。

再看 `.sayukiclus/` 下的调度器工作目录。Slurm/PBS 数组模式应该调用
`sayukiclus run-worker`，池模式应该调用 `sayukiclus run-pool`；后端化学命令
应该出现在帧日志里，而不是塞进调度器脚本。`scheduler.json` 记录提交命令、原始
提交输出、解析出的任务编号和最近一次收集摘要，用于状态显示。

## 运行中的帧卡住

先看状态，然后只停止坏帧：

```bash
sayukiclus status <stage>
sayukiclus stop <stage> --frame 12
```

停止命令（`stop`）写入帧本地取消标记。运行中的 worker 会低频检查它，默认间
隔为 30 秒，避免频繁访问共享文件系统。池模式中，阶段分配里的其他帧可以继续
运行。

## 有失败帧

使用：

```bash
sayukiclus status <stage>
sayukiclus failed <stage>
sayukiclus log <stage> <frame>
sayukiclus retry <stage>
sayukiclus collect <stage>
```

`failed`、`log` 和 `retry` 会打印每帧日志里的失败原因和该改什么，菜单也会直接显示同样的内容。程序常常先写出原因再崩溃，所以原因可能离日志结尾很远。`collect` 的错误信息里也带着这条原因。

`retry` 重跑的是同一个输入，所以设置有错的帧在改好之前还会失败，`retry` 也会这样提示。优化步数用完时，从它到达的结构继续：

```bash
sayukiclus retry <stage> --from-last-geometry
```

xTB、Gaussian 和 ORCA 都支持。帧以这种方式停止时，菜单会提供 **Continue the failed structures from their last geometry**。

如果某个结构一直算不成，不想再等，可以用成功的帧继续：

```bash
sayukiclus collect <stage> --allow-failed
```

失败的结构不会进入后续阶段。菜单里对应 **Continue with the structures that worked**。

如果重试仍失败，检查具体帧：

```bash
sayukiclus log <stage> <frame> --lines 120
sayukiclus log <stage> <frame> --path-only
```

常见原因：

- scheduler 环境里看不到后端可执行程序；
- 原生输入模板路径错误；
- Gaussian 或 ORCA license/environment setup 缺失；
- SCF 或几何优化失败；
- 没有写出 result XYZ。

修好设置以后，或者确认失败帧沙箱只需要作为证据保留以后，使用归档命令或清理
命令，而不是手动移动目录：

```bash
sayukiclus archive <stage>
sayukiclus archive <stage> --force
sayukiclus clean <stage>
sayukiclus clean <stage> --force
```

两个命令默认只预览。默认选择失败、已取消和失联帧。若成功状态记录对应的结果
文件已经消失，可以加缺少结果选项（`--missing-result`）；如果收集已经完成并且
只是想释放旧成功帧沙箱的磁盘空间，可以使用成功状态选项和时间过滤，例如
`--ok --older-than 14`。等待中（`pending`）和运行中（`running`）帧默认受保护，
除非显式传入活动帧选项（`--include-active`）。

## 程序正常结束了，帧却失败

xTB、ORCA 和 Gaussian 的帧需要程序自己说明作业已经结束，优化还要说明已经收敛。退出码为 0、结果文件存在都不够：优化步数用完时程序照样正常退出并留下最后的结构，在这个结构上算的后续步骤全部白算。这时的原因类似 `xTB printed no GEOMETRY OPTIMIZATION CONVERGED line, so the structure is not known to be converged`。

| 程序 | 帧完成需要的行 |
| --- | --- |
| xTB | `GEOMETRY OPTIMIZATION CONVERGED` |
| ORCA | `ORCA TERMINATED NORMALLY`，且最后一次 SCF 没有失败，耦合簇作业的最后一次耦合簇迭代也没有失败；优化还需要 `THE OPTIMIZATION HAS CONVERGED` 和 `orca.xyz` |
| Gaussian | 最后一个作业步开始之后的 `Normal termination of Gaussian`；优化还需要 `Stationary point found` |

这些行已经用 xTB 6.7.1、ORCA 6.1.1 和 Gaussian 16 A.03、B.01、C.01 的日志核对过。

- ORCA 的耦合簇迭代没有收敛，例如 DLPNO-CCSD(T)：ORCA 以 `This wavefunction IS NOT FULLY CONVERGED!` 停下，即使它说结果接近收敛也一样。在 ORCA 模板里加一个 `%mdci` 块调大 `MaxIter`，再 `retry`。
- 日志中途断了：通常是 walltime 或节点结束了作业。用 `sayukiclus log <stage> <frame>` 查看，调大 `[resources]` 的 `walltime`，再 `retry`。
- 优化步数用完：用 `sayukiclus retry <stage> --from-last-geometry` 接着算。
- 作业确实收敛了，但你的程序版本对这些行的措辞不同：把 `run.log` 里对应的行发给维护者。不要为了通过检查去改日志。

`collect` 和 `--resume` 也做同样的检查，所以早先版本的 SayukiClus 接受过的帧会被重新检查。

## 作业停在 `module load`

阶段的 `[scheduler].prelude` 调用了 `module`，而这台机器没有 module 系统时，`check` 会报 `no module system`，因为作业会停在那一行。删掉这一行，或者换成这里能跑通的提交脚本里的写法。菜单会自己处理：`module` 跑不起来的地方不写这些行，程序已经在 `PATH` 上时也不写。`check` 只能判断 `module` 是否存在，不能判断某个模块名是否存在。

## 虚频

有虚频的帧是鞍点，不是极小点，它的 `G` 不可靠。它仍然会得到 `G` 并参与排序，所以 SayukiClus 只警告、不删除：收集做频率的阶段时、运行 `thermo` 时、`isostat` 汇总里和菜单完成页都会提示。除非要找过渡态，否则请重新优化这些帧。

收集做了频率的 Gaussian 或 ORCA 阶段时，`collect` 还会打印一行 `Frequencies:`：读了几帧，以及每个有虚频的帧有几个虚频、最低是多少；都没有虚频时也会明说。这个数取自频率表，即 Gaussian 的 `Frequencies --` 行或 ORCA 的 `VIBRATIONAL FREQUENCIES` 段，不设阈值。Gaussian 的 `Low frequencies ---` 一行不是虚频个数：它还列出六个平动和转动，真正的极小点也常有略小于零的值。

## CREST 跑得太久

CREST 会按分子大小和柔性决定 metadynamics 长度。写在 `[crest].args` 里的固定 `-mdlen` 单位是 ps，不随分子变化，写长了小分子也可能跑几天。这个默认值改动之前建的项目里有 `args = "-mdlen 10000"`；删掉这一行，或者在菜单里设置 **Sampling length**。

## Result XYZ Not Found

帧命令结束了，但没有写出配置的结果文件。

检查：

- 失败帧目录里的 `run.log`；
- 后端默认结果名，例如 `xtbopt.xyz`、`orca.xyz`、`gaussian.xyz`、`mopac.xyz`、
  `ase.xyz`、`obabel.xyz`；
- 自定义 `result` 或 `result_xyz` 设置。

ORCA、Gaussian、MAPLE 和 ASE 的单点阶段如果成功解析能量但本来就不产生优化几
何，adapter 可能回退到输入几何。

## 能量缺失或不对

先确认 adapter 解析的是否是你想要的量。不是的话，用自定义 energy regex：

```toml
[run]
energy_regex = "FINAL ENERGY = ([-+0-9.EeDd]+)"
energy_unit = "hartree"
```

支持单位包括 `hartree`、`kcal/mol`、`kj/mol`、`ev`。

最终自由能排序时，确认最终 XYZ comment 里有 `G=`，并用 `energy_key = "G"` 或
`--energy-key G` 跑 `isostat`。

`isostat` 报能量缺失时，错误信息会列出查找的键和第一个缺失帧的注释。文件来自其他
程序时用 `--energy-key` 指定标签。能量不是 Hartree 时在注释里写明单位，或传
`--energy-unit`。扩展 XYZ 不写单位会被拒绝，避免把 eV 当成 Hartree。

## Gaussian frame 失败

包含 `Error termination` 的 Gaussian 日志会让 frame 失败，最后没有 `Normal termination` 的日志也一样（见上文）。检查：

- route section；
- `%Mem` 和 `%NProcShared`；
- `%Chk` 路径和存储策略；
- scheduler 环境 setup；
- `run.log` 最后一段；
- `End of file in ZSymb`：Gaussian 读到输入末尾时还在分子段里，检查模板在电荷和多重度一行之后是否有 `{coordinates}`。渲染后的模板末尾缺少 Gaussian 需要的空行时，SayukiClus 会自动补上。
- 在 Gaussian 任何终止行之前出现 `FIO-F-/OPEN/`，表示 Gaussian 打不开下一行给出的文件，通常是作业里的 `GAUSS_SCRDIR` 目录不存在；在 `[gaussian].setup` 里创建它，例如 `mkdir -p "$GAUSS_SCRDIR"`。

大规模 Gaussian 阶段前先跑一个 frame 测试。

## ORCA frame 失败

检查：

- `orca` 可执行程序和 license/environment；
- `orca` 是否真的是 ORCA：Ubuntu 桌面的 `/usr/bin/orca` 是 GNOME 屏幕阅读器，`sayukiclus check` 会报告，此时把 `[orca].bin` 设为完整路径；
- `%pal` 是否匹配分配核心；`prte-rmaps-base:alloc-error` 或 `not enough slots` 表示 `mpirun` 拿到的 task 槽位少于 `%pal`，如果 Slurm 脚本里还是 `--cpus-per-task=N` 而不是 `--ntasks=N`，请用 `submit` 重新生成；
- `mpirun: not found` 表示作业环境里没有 Open MPI：在 `[scheduler].prelude` 里把它的 `bin` 和 `lib` 加进 `PATH` 和 `LD_LIBRARY_PATH`；
- Open MPI 报 `MPI_Type_match_size`（常见于 `LEANSCF`），说明 Open MPI 的构建与 ORCA 不匹配；换成带 Fortran 支持的构建曾解决过这个问题。小分子测试可能在不匹配的构建下也能跑通，所以要用真实结构测试；
- `.inp` 模板中的内存 block；
- `run.log` 里的收敛信息；
- 当前计算是否应该产生 `orca.xyz`。

## CREST 采样缺输出

检查：

- `.sayukiclus/sample-*` 里的 `sample.log`；
- CREST 是否写出 `crest_conformers.xyz` 或 `crest_rotamers.xyz`；
- `[sample].collect`；
- `[crest].input` 和 `[crest].cinp` 路径；
- CREST 版本相关的 constraint 解析问题。

## 私有 release 下载失败

先认证：

```bash
gh auth login
gh auth status
```

或使用 token：

```bash
export GH_TOKEN=...
scripts/install-release.sh latest --prefix ~/.local --force
```

## 服务器没有 Rust

用 release binary：

```bash
scripts/install-release.sh latest --prefix ~/.local --force
sayukiclus --version
```

除非明确要源码构建，否则不要在生产服务器上跑 `cargo`。

## Topology filter 删太多

Topology filter 比较推断出的 bond graph。柔性体系、配位变化或特殊共价半径可
以放宽或关闭：

```toml
[isostat]
topology_check = "off"
# or
topology_check = "filter"
topology_scale = 1.35
topology_reference = "input.xyz"   # 也可以是 .gjf 或 .inp
```

## 仍然卡住

进一步排查前先收集：

- `sayukiclus --version`
- `sayukiclus check` 输出
- `sayukiclus plan <stage>` 输出
- 相关阶段 TOML
- 原生后端输入模板
- `run.log` 或 `sample.log`
- scheduler stdout/stderr

Release 和服务器验收流程见 [服务器验证](../server-validation.zh.md)。
