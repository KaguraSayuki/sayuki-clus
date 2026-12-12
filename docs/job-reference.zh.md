# SayukiClus 1.0 任务参考

本页是 1.1.0-rc.1 的命令、`job.toml` 和 `site.toml` 参考。入门请先读[快速开始](quickstart.zh.md)；[手册](manual.zh.md)按任务演示这些字段的用法。1.x 承诺保留的内容见本页末尾的 [1.x 契约](#1x-契约)。

## 命令

| 命令 | 作用 |
| --- | --- |
| `new [文件...]` | 每个结构文件（`.xyz`、`.gjf`、`.com`、`.inp`）生成一个任务目录，目录以文件名命名；只有一个文件时可以用 `-o DIR` 另指目录。选项有 `--quick`（等同 `--preset quick`）、`--charge`、`--multiplicity`、`--solvent`、`--force`（覆盖已有的 `job.toml`）。不带文件时列出当前目录里的结构文件。 |
| `check [任务]` | 检查站点、分子、每一步的方法和筛选规则、程序能否在 PATH 中找到、调度器。有 `FAIL` 时退出码为 1。 |
| `go [任务...]` | 运行或提交下一步。没有参数时，如果当前目录是任务就处理它，否则处理每个含 `job.toml` 的子目录。 |
| `status [任务...]` | 显示每一步、被拦下的结构及原因、手动决定、队列和最终系综。有多个任务时打印一张表。收尾作业已经消失的批次，会在这里完成收尾。 |
| `results [任务]` | 根据状态重新生成 `results/`。 |
| `retry [ID...]` | 重算最新一步中被拦下的结构。`--all-unconverged` 和 `--all-failed` 按类别选择；默认从上次的几何结构开始，`--from-input` 改为从这一步的输入开始；`--prepare` 只写输入文件，等下一次 `go` 再运行。 |
| `accept ID... --reason 文字` | 放行可疑的结构，原因必须写。 |
| `drop ID... [--reason 文字]` | 把结构排除在筛选之外。 |
| `stop [任务]` | 先取消正在运行的一步的收尾作业，再取消它的数组作业。在本机运行的一步用 Ctrl-C 停止。 |
| `site init [--from 脚本] [--molecule 文件] [--no-probe] [--force]` | 写入站点设置，再提交探测作业。 |
| `site probe` | 读取最近一次探测的结果。 |
| `site show`、`site export [-o 文件]`、`site import 文件` | 显示、导出、导入站点设置。 |
| `isostat`、`gen`、`thermo` | 不需要任务的工具，见[工具](tools.zh.md)和[命令参考](command-reference.md)。 |

`retry`、`accept`、`drop` 用 `--job DIR` 指定任务，默认是当前目录。退出码：0 表示完成，1 表示命令没能完成，2 表示命令行写错了。工具 `isostat`、`gen`、`thermo` 的选项写错，或者 `--config` 文件读不出选项时，同样退出 2。

## 任务目录

```text
dopamine/
  dopamine.gjf          结构文件的副本
  job.toml              任务定义，可以手动修改
  .sayuki/state.json    每个结构的状态、能量和决定，由 SayukiClus 维护，不要手动修改
  .sayuki/<步骤>/<ID>/  每个计算的输入、run.sh、日志和 exit_code
  .sayuki/jobs/         提交到 Slurm 或 PBS 的脚本和输出
  results/              见快速开始第 6 节；每次都整体重新生成，不要在里面放自己的文件
```

结构 ID：起始结构是 `input`，采样得到的构象依次是 `c001`、`c002`……。ID 会贯穿后面所有步骤，文件名、`summary.csv`、`ensemble.xyz` 的 `id=` 都用它。

## `job.toml`

```toml
schema = 1

[molecule]
structure = "dopamine.gjf"
charge = 1              # 省略时从 .gjf 或 .inp 读取
multiplicity = 1
solvent = "water"       # 省略或写 gas 表示气相

[route]
preset = "standard"     # quick、standard 或 custom
advance = "review"      # review 或 auto
max_held = 0.1          # 只在 auto 下起作用

[[step]]                # 覆盖预设中同名的步骤；custom 路线下这里就是全部步骤
name = "dft"
method = "B3LYP/6-31G(d) EmpiricalDispersion=GD3BJ"
keep = { preset = "standard", energy_window = 5.0 }
pilot = 3
cores = 32
memory_gb = 64
walltime = "48:00:00"

[final]
energy = "sp.E + dft.Gcorr"
keep = "final"

[checks]
bonds = { "Pd-N" = 2.6 }

[thermo]
temperature = 298.15

[resources]
parallel = 4

[results]
structures = ["gjf", "xyz"]
```

文件中出现未知字段会直接报错，所以拼错的字段名不会被悄悄忽略。

### `[molecule]`

- `structure`：结构文件，路径相对于任务目录。文件里有多个结构时，直接从第一步计算开始，不再采样。
- `charge`、`multiplicity`：省略时从 `.gjf` 或 `.inp` 读取，或者从以电荷和多重度开头的 XYZ 注释行读取（`results/` 里的文件就是这样写的），或从写有 `charge=` 和 `multiplicity=` 的注释读取（`gen assemble` 可能这样写）。一个任务的所有结构用同一个电荷和多重度计算，所以各帧写的电荷或多重度不一致的文件会被拒绝。
- `solvent`：所有程序共用的一个溶剂名。可用的有 water（h2o）、dichloromethane（dcm、ch2cl2）、methanol（meoh）、acetonitrile（mecn、acn）、chloroform（chcl3）、toluene、tetrahydrofuran（thf）、dmso，不区分大小写。Gaussian 用 `SCRF=(IEFPCM,Solvent=...)`，ORCA 用 SMD，CREST 和 xTB 用 ALPB。

### `[route]`

- `preset`：
  - `quick`：只有 `sample`（CREST，筛选规则 `wide`），最终能量是 `sample.E`。结构文件里有多个结构时（例如 `gen assemble` 生成的团簇初猜），改为 `opt`：用 xTB 逐个优化，筛选规则 `wide`，最终能量是 `opt.E`。
  - `standard`：依次是 `sample`（CREST，`wide`）、`dft`（Gaussian 优化加频率，`standard`）、`sp`（ORCA 单点，`all`），最终能量是 `sp.E + dft.Gcorr`。
  - `custom`：只运行 `[[step]]` 里写的步骤，每一步都要写 `kind` 和 `program`。
- `advance`：
  - `review`（默认）：每一步结束后停下。
  - `auto`：未收敛的结构自动从上次的几何结构重算一次；只要被拦下的结构不超过这一步结构数的 `max_held`（默认 0.1），就自动进入下一步。被拦下的结构在两种模式下都不会进入下一步。在调度器上使用 `auto`，需要计算节点能提交作业，`site probe` 会检查这一项。

### `[[step]]`

- `name`：步骤名，会出现在目录名、最终能量表达式和文件名里。
- `kind`：`sample`、`opt`、`freq`、`optfreq` 或 `sp`。
- `program`：`crest`、`xtb`、`gaussian` 或 `orca`。ORCA 7 采样可在第一步 `kind = "sample"` 下写 `program = "orca"`，采样默认方法为 `GOAT SURFF`。SayukiClus 将最终构象表与 `input.finalensemble.xyz` 的帧数核对，每帧均须有有限的 Hartree 能量及 `converged=true` 标记。
- `method`：
  - 省略或写 `default`：Gaussian 依次用上传的 `.gjf` 的路由、站点的默认方法、内置的 `PBE1PBE/6-31G(d,p) EmpiricalDispersion=GD3BJ Int=UltraFine`；ORCA 的优化、频率和单点步骤依次用站点的默认方法、内置的 `wB97M-V def2-TZVPP TightSCF`；CREST 和 xTB 用 `gfn2`。
  - 关键词，例如 `"B3LYP/6-31G(d)"` 或 `"r2SCAN-3c"`：SayukiClus 会加上这一步需要的任务关键词（Opt、Freq）和溶剂。这里写程序自己的关键词，不是论文里的写法：Gaussian 写 `B3LYP/Def2SVP EmpiricalDispersion=GD3BJ`，ORCA 写 `B3LYP D3BJ def2-TZVP`。Gaussian 方法里的 `def2-SVP` 和两个程序里的 `D3(BJ)` 会让程序直接停下，`check` 和 `go` 会拒绝它们，并给出程序自己的写法。
  - `"from-input"`：用上传的 `.gjf` 的路由，或 `.inp` 的 `!` 行和块，内容按原样使用，`check` 会核对其中的任务关键词。
  - `"site:名字"`：站点 `[methods]` 中的方法。
  - 以 `.gjf`、`.com`、`.inp` 结尾的路径：模板文件，可用占位符 `{charge}`、`{multiplicity}`、`{coordinates}`、`{nproc}`、`{mem}`、`{maxcore}`、`{solvent}`、`{title}`。模板在电荷和多重度的位置写了与任务不同的数字时，`check` 和 `go` 会拒绝。
  - CREST 可选 `gfn2`、`gfn1`、`gfnff`、`gfn2//gfnff`；xTB 可选 `gfn2`、`gfn1`、`gfn0`、`gfnff`。
  - 模板自己写了溶剂、或者完全没有溶剂，而与 `[molecule] solvent` 不一致时，`check` 会给出警告。ORCA 7 的 MOIST 溶剂模型（`IEFPCM(water)`、`SSVPE`、`LPB`、`SLIC`、`NONLOCAL`、`DPCM`、`GSOLV`、`SOLVENT(名字)`、`%moist` 块）算作模板自己的溶剂。MOIST 和 SMD、DRACO 或 `%cpcm` 块同时出现时 ORCA 7 会报错停下，`check` 和 `go` 会拒绝。用关键词写的方法在有溶剂时会由 SayukiClus 以 `%cpcm` 块里的 SMD 写入溶剂，所以 MOIST 方法要写成 `.inp` 模板，把溶剂写进 MOIST 关键词。`{solvent}` 写出的是 `CPCM(名字)`，开启 MOIST 后由 MOIST 接管：配 `SVDW-DROP` 这样的 MOIST 空腔，正是手册的第一个例子；和 MOIST 溶剂模型并用时 `check` 会警告，因为 MOIST 会把两个模型的溶剂化项都加上。
  - ORCA 模板可以在 `%method` 里写 `UseGPU true`，在 NVIDIA GPU 上计算，这需要 ORCA 的 CUDA 版本。和长程校正杂化泛函（ωB97 系列、`wr2SCAN`、CAM-、LC-、LRC-、COACH、长程校正双杂化、LibXC 的这类泛函，或 `RangeSepEXX true`）一起用时，`check` 和 `go` 会拒绝：ORCA 7.0.0 的手册说这类泛函在 GPU 上的能量不对，而计算会正常结束。其他 `UseGPU` 会得到警告：7.0.0 只在 GPU 上算 RI-JK，方法里要有 `RIJK` 或 `RI-JK`；SayukiClus 不向调度系统申请 GPU，可以在外层作业显式申请一张卡（例如 Slurm 的 `--gres=gpu:1`），然后在该作业中运行 `sayukiclus go`。这次运行使用的站点文件应设置 `[scheduler] kind = "local"`，并在 `[programs.orca]` 加载 CUDA 构建。ORCA 7 也不再把关键词的一部分当作整个关键词；靠这个写法的模板会以 `UNRECOGNIZED OR DUPLICATED KEYWORD` 停下，被拦下的结构的原因会引用这一行。`! g-xTB` 只能通过 Grimme 课题组发布的 g-xTB 程序运行，要把它装成 `otool_xtb`，或用 `XTBEXE` 指向它：用普通 xtb 时，ORCA 7.0.0 会改算 GFN2-xTB 并正常结束，SayukiClus 从日志里看到 xtb 忽略了 `--gxtb`，会把这个计算判为失败。`[programs.orca] load` 没有设置 `XTBEXE` 时，`check` 会对 g-xTB 方法给出警告。独立 g-xTB 程序已在 ORCA 7.0.0 上通过气相优化和单点验证，`check` 会拦下带溶剂的 g-xTB。
- `keep`：这一步之后的筛选规则，可以写预设名，也可以写表 `{ preset = "...", 字段 = 值 }`。
  - 预设：
    - `wide`：保留 6 kcal/mol 能量窗口内的结构，并去重。
    - `standard` 和 `final`：保留 3 kcal/mol 能量窗口内的结构，并以 RMSD 0.20 Å 去重。
    - `all`：保留全部通过关口的结构。写成表 `preset = "all"` 时仍可设 `energy_window`、`population` 或 `max_structures`，它们照常生效，只是不去重。
  - 频率步骤可用 `quantity` 指定筛选依据。默认 `E` 按电子能筛选，`G` 按任务温度下的吉布斯自由能筛选，`E_or_G` 对 E 和 G 分别以各自的最低值取窗口并保留并集，随后按 G 排序、去重和计算布居。后两种都要求当前 `[thermo]` 设置下有效的 G。每个淘汰原因都记录筛选量和温度。
  - 表中可用的字段：`energy_window`（kcal/mol）、`rmsd`（Å，置换不变 RMSD）、`energy_threshold`（kcal/mol，去重时的能量阈值）、`population`（累计玻尔兹曼布居上限）、`max_structures`。
  - 去重使用 isostat 的 CREGEN 模式，表中没写的阈值取 CREGEN 的默认值。未指定保护中心且手性结构的镜像不在结构之中时，布居按两个计，和 isostat 一样；所有预设都如此，包括 `all`。
- `pilot = N`：先运行能量最低的 N 个结构，然后停下等你确认。不论 `advance` 怎么设，都会停；下一次 `go` 运行其余结构。多结构文件的第一步按文件注释行里的能量取最低；没有能量的结构排在后面，保持文件顺序。
- `cores`、`memory_gb`、`walltime`：这一步每个计算使用的资源，优先于 `[resources]` 和站点设置。SayukiClus 把它们写进输入：Gaussian 的 `%NProcShared` 和 `%Mem`，ORCA 的 `%pal` 和 `%maxcore`；模板自己写了的除外。ORCA 方法的 `!` 行用 `PALn`（或 ORCA 7 的 `PALn(ixj)`）另设进程数时，会和这一步的核数冲突，`check` 和 `go` 会拒绝；ORCA 7 的进程分组请在模板的 `%pal` 块里写 `nprocs {nproc}` 和 `nprocs_group N`。用 `from-input` 的 `.inp` 则会去掉其中的 `%pal`、`%maxcore` 和 `PALn`。
- `options`：给 CREST 或 xTB 步骤追加的命令行参数，例如大分子采样要在时限内跑完时写 `options = "-mquick"`。它们加在任务自己设的参数之后，并记进 `methods.txt`。任务自己会设的参数不能写在这里，会提示改哪个字段：电荷和多重度（`--chrg`、`--uhf`）、线程（`-T`、`-P`）、溶剂（`--alpb`、`--gbsa`）、方法级别（`--gfn2`、`--gfnff` 等），以及 xTB 的计算类型（`--opt`、`--ohess` 等）。Gaussian 和 ORCA 的关键词写在 method 里。

### `[final]`

- `energy`：用 `+` 或 `-` 连接若干 `步骤.量`。量可以是 `E`、`G`、`H`、`Gcorr`、`Hcorr`、`ZPE`；有自由能时按 `G` 排序，否则按 `E`。把 `G` 看作 `E + Gcorr`，正负号相抵之后还剩某一步的 `Gcorr` 时，这个和才是自由能：`dft.G - dft.Gcorr` 是 dft 的电子能量。
- `keep`：最终系综的筛选规则，默认是 `final`。

### `[checks]`

收敛关口之后的可疑检查。被检查出问题的结构标为可疑并被拦下。

| 字段 | 默认 | 含义 |
| --- | --- | --- |
| `protected_centers` | `[]` | 需要保持构型的四面体中心，填写从 1 开始的原子编号，例如 `[1, 5]`。各输入帧须构型一致。中心翻转、配位原子改变或构型无法判定时在去重前拦下。启用后整个任务关闭镜像匹配和镜像简并。首次计算前设置。 |
| `topology` | true | 成键是否变化（与这一步的起始几何比较） |
| `bond_scale`、`metal_bond_scale` | 1.25、1.30 | 判断成键时，乘在共价半径之和上的系数 |
| `bonds` | 无 | 按元素对指定的成键距离上限，单位 Å，例如 `{ "Pd-N" = 2.6 }` |
| `imaginary` | true | 极小点上是否有虚频 |
| `imaginary_cutoff` | 0 | 绝对值小于这个数（cm⁻¹）的虚频不计 |
| `spin`、`spin_tolerance` | true、0.1 | 开壳层 `<S**2>` 允许偏离理想值的上限 |
| `stability` | true | 波函数稳定性（程序输出了稳定性分析时） |

频率步骤的频率表里振动模式少于分子应有的数目（3N-6，双原子分子为 1）时，结构以 `missing modes` 被拦下，因为部分 Hessian 或者被截断的日志会让这些模式的零点能从 G 里漏掉。这一项没有开关：如果是有意只算部分 Hessian，就用 `accept` 写明原因放行。放行后可使用其几何和电子能，缺少完整校正的结构仍无法参与自由能求和。每个频率步骤只读日志里最后一次频率分析，所以能量和频率来自同一次计算。

成键变化前后的两个距离都在阈值上下 0.15 Å 以内时，原因里会写明（`both near the 2.70 A cutoff, so it may only have shifted`）。结构仍然会被拦下：看过之后，如果键其实没变，用 `accept` 写明原因放行。

拓扑检查把每个结构和这一步开始时的几何比较，所以报告的是这一步造成的变化。结构文件或种子里本来就断开的键，前后一样，不会被报告：配位很重要时，请自己检查输入。金属与氢的接触在优化中收紧（例如 Cu–H 抓氢作用）时，可能越过阈值，形成它的构象都会被拦下；如果这个接触属于目标中间体，用 `accept` 写明原因放行，或者为后面的步骤设置成对阈值，例如 `bonds = { "Cu-H" = 1.9 }`。

失败的计算会显示程序自己报错的那一行；已知的原因还会说明该改什么：任务里找不到程序或库、ORCA 找不到 `mpirun` 或 Open MPI 版本不匹配、`GAUSS_SCRDIR` 不存在、内存、磁盘满、程序读不懂 route 或 `!` 行、电荷和多重度与电子数不符。程序以退出码 137 被杀掉（通常是超出了作业的内存限制）时，也判为失败并写明原因。这些都算失败而不是未收敛，所以 `advance = "auto"` 不会自动重算它们。

### `[thermo]`

`temperature`（298.15 K）；`model`：`qrrho`（默认）或 `rrho`；`standard_state`：`gas` 表示 1 atm，`"1M"` 这样的写法表示浓度，溶液中默认 1 M，气相默认 1 atm；`freq_scale`（1.0）；`qrrho_cutoff`（100 cm⁻¹）。

自由能包含任务多重度 M 的电子熵 R ln M，开壳层任务的每个结构都因此移动同样的 -RT ln M。

修改 `[thermo]` 后，下一次 `go` 会先从频率日志重算热化学校正，再筛选构象。试算后的剩余批次、重试收尾和人工执行 `accept` 或 `drop` 都遵循这个顺序。程序用计算完成时保存的校验值核对每份日志。没有校验值的旧任务，需要用原设置复现记录中的电子能和热化学校正。核对失败时，该构象在新条件下没有可用的 G，需要该校正的最终能量会标为不完整。恢复原始 `run.log` 后再执行 `go`。

`results` 按已保存的筛选结果重建文件。修改 `job.toml` 后，在重新筛选之前，`methods.txt`、报告步骤表和交互筛选仍采用上次实际使用的规则和能量表达式。

### `[resources]` 和 `[results]`

- `[resources]` 的 `cores`、`memory_gb`、`walltime` 是每个计算的资源，`parallel` 是本机同时运行的计算数。优先级从高到低：步骤字段、`[resources]`、站点的 `[scheduler]`；都没写时用 1 核、4 GB。
- `[results] structures`：`results/structures/` 里每个结构写哪些格式，默认 `["gjf", "xyz"]`；写空列表则不写。`ensemble.xyz` 总会写。

### 修改已经运行的任务

- 分子（结构文件、电荷、多重度、溶剂）在第一步开始后就固定了，因为已有的结果都是用原来的设置算的；要换分子或溶剂，请用 `new` 建一个新任务。之后如果手动改了 `job.toml` 里的电荷、多重度或溶剂，`go`、`retry` 和收尾都会拒绝运行，直到改回原值；`status`、`results`、`accept`、`drop` 仍然可用。重建结果时沿用计算记录中的电荷和多重度。
- 方法、筛选规则和资源可以随时修改：已经算完的结果保持原来的方法，之后的 `retry` 和新批次使用新的设置。每个计算在写输入文件时记下自己的方法，`methods.txt` 按这份记录写出每个结构用的方法；一步里用过不止一种方法时，会分别列出各方法对应的结构。两种方法的能量不会在没人确认的情况下放在一起排序：试跑（pilot）之后改了方法，`go` 会拒绝运行其余结构，直到用 `retry` 以新方法重算试跑过的结构（方法与这一步当前方法不同的已收敛结构也可以 `retry`）；一步里参与排序的结构用了不止一种方法时，`status` 会列出来，`advance = "auto"` 也会在这里停下。
- 改过的 `keep` 在下一次 `go` 时生效：`go` 重新筛选并说明结果。适用于最新一步（只要下一步还没开始）和 `[final] keep`。改过的 `[final] energy` 或 `[thermo]` 也一样：最终系综会重新求和、重新筛选。有待生效的改动时，`status` 会提示。结构已经交给下一步的步骤，保持原来的筛选。写进文件之前，可以先在 `results/report.html` 的 **Try another selection** 里试：它用同一套代码筛选，并给出要写的那一行。
- `pilot` 只在这一步的第一个批次之前起作用。
- `advance` 可以随时修改，它只影响下一次收尾之后的做法。

菜单的“改设置”按同样的规则修改溶剂、电荷和多重度、推进方式、`pilot` 和方法，并保留文件里的注释。

## `site.toml`

站点设置只需要用户权限。SayukiClus 按下面的顺序查找，排在前面的优先，各个文件按字段合并：

1. `~/.sayukiclus/site.toml`，设置了 `SAYUKICLUS_HOME` 时是 `$SAYUKICLUS_HOME/site.toml`。
2. `$SAYUKICLUS_SITE` 指向的文件。
3. 程序旁边的 `../share/sayukiclus/site.toml`，适合组内共享安装。

```toml
schema = 1

[scheduler]
kind = "slurm"             # local、slurm 或 pbs
queue = "cpu"              # 一个词，account 和 walltime 也一样
account = "grp"            # 省略则不写
cores = 32                 # 每个计算
memory_gb = 120
walltime = "24:00:00"
max_queued_jobs = 20       # 数组作业同时排队的上限
notify = "mail"            # mail（发给调度器认识的用户）、一个邮箱地址，或 none

[programs.gaussian]
load = "module load gaussian/16"
[programs.orca]
load = """
export PATH=$HOME/apps/orca_6_1_1:$PATH
export LD_LIBRARY_PATH=$HOME/apps/orca_6_1_1:$LD_LIBRARY_PATH
"""
command = "orca"           # 程序名不是 crest、xtb、g16、orca 时才需要写

[methods]
"PBE0-D3BJ/6-31G(d,p)" = "methods/pbe0.gjf"                       # 模板文件，路径相对于这个文件
"r2SCAN-3c" = { program = "orca", keywords = "r2SCAN-3c TightSCF" }

[default_methods]
gaussian = "PBE0-D3BJ/6-31G(d,p)"
```

- `kind = "pbs"` 生成 PBS Pro 的脚本：数组用 `#PBS -J`，任务编号取自 `PBS_ARRAY_INDEX`，依赖用 `qsub -W depend=afterany:ID`。PBS 在 1.0 里是实验性的：目前只用模拟的 PBS Pro 测过，还没在真集群上跑过，第一次提交后请看一下 `.sayuki/jobs/` 里的脚本；`check` 也会提示这一点。
- `notify = "mail"` 让调度器在收尾作业结束时发邮件。邮件由调度器自己的用户发出，所以只给你的登录用户配好的邮件程序发不出去。`site probe` 查不出邮件是否送达，探测作业结束后请看一下收件箱。

`site export` 会把模板文件的内容直接写进导出的文件，所以这个文件可以单独发给别人。`site import` 把它复制到 `~/.sayukiclus/`。

## 1.x 契约

在整个 1.x 中，下列名字保持原有含义：可以新增名字，但不会改名或删除，1.0 能读的文件以后也按同样的方式读。`tests/contract.rs` 会对照代码和本页检查每一项。

- 命令：`new`、`go`、`status`、`results`、`retry`、`accept`、`drop`、`stop`、`check`、`site`（`init`、`probe`、`show`、`export`、`import`），以及工具 `isostat`、`gen`、`thermo`。选项以 `--help` 为准。
- 退出码：`0` 表示完成，`1` 表示命令没能完成，`2` 表示命令行写错了。
- `schema = 1` 的 `job.toml`：
  - 表 `[molecule]`、`[route]`、`[[step]]`、`[final]`、`[checks]`、`[thermo]`、`[resources]`、`[results]`，以及本页为每个表列出的字段；
  - 各字段可取的词：`preset` 取 `quick`、`standard`、`custom`；`advance` 取 `review`、`auto`；`kind` 取 `sample`、`opt`、`freq`、`optfreq`、`sp`；`program` 取 `crest`、`xtb`、`gaussian`、`orca`；`[thermo] model` 取 `rrho`、`qrrho`；
  - `keep` 的预设 `wide`、`standard`、`final`、`all`，以及表字段 `preset`、`quantity`（`E`、`G`、`E_or_G`）、`energy_window`、`rmsd`、`energy_threshold`、`population`、`max_structures`；
  - `[molecule]` 下的溶剂名及其别名，以及 `gas`。
- `schema = 1` 的 `site.toml`：`[scheduler]` 的 `kind`（`local`、`slurm`、`pbs`）、`queue`、`account`、`cores`、`memory_gb`、`walltime`、`max_queued_jobs`、`notify`；`[programs.程序名]` 的 `load` 和 `command`；`[methods]`，其中的表取 `program` 和 `keywords`；以及 `[default_methods]`。程序名是 `crest`、`xtb`、`gaussian`、`orca`。
- 结构的四种状态：
  - `converged`：程序给出了收敛证据，检查也没有发现问题；
  - `unconverged`：没有收敛的正面证据，例如优化步数用完，或者 SayukiClus 不认识的输出；
  - `suspicious`：已收敛，但 `[checks]` 中的某项检查发现了问题；
  - `failed`：计算报错结束、被杀掉，或者被调度器停止。

  只有 `converged` 的结构，以及人工 `accept` 过的 `suspicious` 结构，才会进入下一步。
- `results/` 的布局：

  | 条目 | 内容 |
  | --- | --- |
  | `summary.csv` | 每个最终结构一行，UTF-8 带 BOM。 |
  | `ensemble.xyz` | 最终系综，能量从低到高。 |
  | `structures/` | 每个最终结构一个文件，名为 `NN_ID_dG0.00`（或 `dE`），格式由 `[results] structures` 决定。 |
  | `steps/` | `N-步骤名.xyz`，每一步保留的结构。 |
  | `held/` | `held.xyz` 是被扣下的结构在最后几何下的坐标；每个被扣下的计算的日志为 `ID_步骤名.log`，优化路径为 `ID_步骤名_trj.xyz`。 |
  | `logs/` | 最低几个最终结构的日志，`NN_ID_步骤名.log`。 |
  | `methods.txt` | 程序、方法、筛选规则和人工决定。 |
  | `report.html` | 离线报告。页面内容可能变化，文件名不变。 |

- `summary.csv` 的列，依次为：`rank`、`id`、`dG_kcal`（最终能量不是自由能时为 `dE_kcal`）、`population_pct`、`G_hartree`（或 `E_hartree`），然后按路线顺序为每一步加 `步骤名_E_hartree`，有频率的步骤再加 `步骤名_G_hartree`，最后是 `imaginary`、`frame`（从 1 数）和 `vmd_frame`（从 0 数）。
- XYZ 注释行中 `key=value` 形式的键。`results/` 里每个注释行和 `structures/*.xyz` 的标题行都以任务的电荷和多重度开头，键在其后：
  - `ensemble.xyz`：`id=`、`G=` 或 `E=`、`dG_kcal=` 或 `dE_kcal=`、`population=`、`rank=`，有 `G=` 时还写出温度 `T=`（K）、标准态 `standard_state=` 及其参考压力 `standard_pressure_atm=` 或浓度 `standard_concentration_m=`；
  - `steps/`：`id=`、`step=`，以及该步的 `E=`、`dE_kcal=`、经核实的 `G=` 及其温度和标准态；
  - `held/held.xyz`：`id=`、`step=`、`state=`、`geometry=`（`last`，该步没有留下几何时为 `step-input`）、`reason=`；
  - `held/*_trj.xyz`：`id=`、`step=`、`geometry=N/总数`。

  读 XYZ 的地方（包括 `isostat`）也认 1.0 之前文件的能量键：`G`、`FreeEnergy`、`free_energy`、`Gibbs`、`E`、`Energy`、`energy`，xTB 的 `energy:`，ORCA `.xyz` 中的 `E`，以及 CREST 的纯数字。

不在契约内的：`.sayuki/`（只给 SayukiClus 自己读，带有自己的版本号）、隐藏的 `dev` 命令、提示信息和 `status` 的措辞，以及 `isostat`、`gen`、`thermo` 的选项：它们尽量保留，以各自的 `--help`、[命令参考](command-reference.md)和[工具](tools.zh.md)为准。
