# SayukiClus 手册

本手册按用 SayukiClus 做的六件事来写，每件事一节。请先读[快速开始](quickstart.zh.md)：它讲安装、站点设置和跑通一个任务。`job.toml` 和 `site.toml` 的每个字段见[任务参考](job-reference.zh.md)，每个选项见[命令参考](command-reference.md)，`gen`、`isostat` 和 `thermo` 三个工具的原理见[工具](tools.zh.md)。组里负责维护 SayukiClus 的人请读[维护人指南](maintainer-guide.zh.md)。

| 任务 | 章节 |
| --- | --- |
| 一个柔性分子，用自己的方法，按自由能排序 | [1](#1-一个柔性分子用自己的方法) |
| 一个分子加几个溶剂分子，或主客体 | [2](#2-分子加溶剂分子) |
| 别人给的构象集：去重、排序 | [3](#3-别人给的构象集) |
| 有构象算失败了：找出原因，让流程继续 | [4](#4-有构象算失败了) |
| 5 到 20 个相似分子走同一条路线 | [5](#5-一批分子) |
| 难收敛的体系，例如过渡金属中间体 | [6](#6-难收敛的体系) |

## 任务怎样运行

任务是一个目录，里面有结构文件和 `job.toml`。路线由若干步组成，每一步用一个程序计算上一步保留下来的所有结构。标准路线有三步：`sample`（CREST）、`dft`（Gaussian 优化加频率）和 `sp`（ORCA 单点）；最终能量是 `sp.E + dft.Gcorr`，即自由能。

每一步结束后，收尾会把每个结构归入四种状态之一：

- **收敛**（converged）：程序说收敛了，各项检查也没有发现问题；
- **未收敛**（unconverged）：没有收敛的正面证据，例如优化步数用完；
- **可疑**（suspicious）：已经收敛，但有虚频、成键变化、自旋污染、波函数不稳定，或者频率表缺少振动模式；
- **失败**（failed）：程序报错退出，或者被杀掉、被调度器停掉。

只有收敛的结构，以及你接受的可疑结构，才会进入下一步；其余的结构会被拦下并写明原因。随后收尾去重、按这一步的筛选规则保留结构、重新生成 `results/`，然后停下来等你看：`sayukiclus go` 开始下一步。在 `[route]` 下写 `advance = "auto"`，被拦下的结构不多时任务会自己往下走；被拦下的结构仍然不会进入下一步。

不学命令也能做完这些：在终端里只输入 `sayukiclus`，会打开编号菜单。它能建任务、运行下一步、处理被拦下的结构、修改常用设置，每一项调用的都是命令背后的同一个函数。也可以让智能体来操作：把发布页上的 `sayukiclus-skill.zip` 解压到智能体的技能目录（DeepSeek Harness 是 `~/.dsh/skills/sayukiclus/SKILL.md`）。智能体会先问清用哪台机器、多少资源、什么方法、做到哪一步，每次提交、重算、接受或丢弃结构之前都会等你同意。

## 1. 一个柔性分子，用自己的方法

建好任务后，在第一次 `go` 之前打开 `job.toml`：

```bash
sayukiclus new ligand.gjf --solvent dichloromethane
cd ligand
```

不指定时，Gaussian 这一步用 `.gjf` 的路由行，其余情况先用站点的默认方法，再用 SayukiClus 自带的。要自己指定，就为要改的每一步加一个 `[[step]]` 表，用名字指定路线里的那一步：

```toml
[[step]]
name = "dft"
method = "B3LYP/6-31G(d) EmpiricalDispersion=GD3BJ"   # 只写方法；Opt Freq 和溶剂由 SayukiClus 加上
pilot = 3                                             # 先算能量最低的 3 个，看过再算其余的

[[step]]
name = "sp"
method = "wB97M-V def2-TZVPP TightSCF"
```

- `method` 只写方法和基组，用程序自己的关键词：Gaussian 写 `B3LYP/Def2SVP EmpiricalDispersion=GD3BJ`，ORCA 写 `B3LYP D3BJ def2-TZVP`，不要写论文里的 `B3LYP-D3(BJ)/def2-SVP`，`check` 会拒绝它。这一步的任务关键词（`dft` 是 `Opt Freq`）、溶剂和资源由 SayukiClus 加上。`method = "from-input"` 则原样使用 `.gjf` 的路由行；写一个 `.gjf` 或 `.inp` 文件的路径，则把那个文件当作模板。
- `pilot = 3` 先算这一步能量最低的三个结构，然后停下。它们的日志没问题，下一次 `go` 再算其余的。
- 分子较大、采样必须在时限内跑完时，可以给 `sample` 步加 CREST 选项，例如 `options = "-mquick"`。
- 每一步的筛选规则决定有多少结构进入下一步。采样后的 `wide` 保留 6 kcal/mol 以内，DFT 后的 `standard` 保留 3 kcal/mol 以内，`final` 给最终结果排序。想多留一些，就写成表，例如 `keep = { preset = "standard", energy_window = 5.0 }`。

然后：

```bash
sayukiclus check     # 方法、筛选规则、程序、调度器；有 FAIL 先修好
sayukiclus go        # 提交采样这一步
sayukiclus status    # 查看进度；每一步结束后再运行 go
```

最后一步结束后，`results/` 里就是你要的东西：

- `structures/01_c017_dG0.00.gjf` 等：最低的几个构象，每个一个文件，用 GaussView 打开；
- `ensemble.xyz`：全部最终构象，能量从低到高，用 VMD 看；
- `summary.csv`：排名、编号、ΔG、布居和每一步的能量，用 Excel 打开；
- `methods.txt`：程序、方法、筛选规则和人工决定，写方法部分时用；
- `report.html`：同样的表和图，加一个 3D 视图，离线可用。

想知道换一个阈值会留下多少构象，打开 `report.html`，用 **Try another selection**。它用同一份代码重新筛选，并给出要写进 `job.toml` 的 `keep =` 那一行；下一次 `go` 就按它来。方法、筛选规则和资源在步与步之间可以改；分子、电荷、自旋多重度和溶剂不能改，因为已有的结果是用它们算的（[哪些可以改](job-reference.zh.md#修改已经运行的任务)）。

## 2. 分子加溶剂分子

先用 `gen assemble` 生成初始结构，看一眼，再用快速路线逐个优化。

```bash
sayukiclus gen assemble --fragment methanol.xyz --fragment water.xyz --copies 3 \
  --placement-preset host-guest --count 20 -o seeds.xyz
```

每个 `--fragment` 是一个分子的 XYZ 文件，`--copies` 指它前面那个片段的份数。`host-guest` 让第一个片段保持不动，把其余片段放在它周围：近到能接触，远到不相撞。同一种分子组成的团簇，用 `--placement-preset cluster`，只给一个片段和份数。盒子、球壳和距离选项见[工具](tools.zh.md#12-gen-assemble刚体片段装配)。

花机时之前先看看这些初始结构：用 VMD 打开 `seeds.xyz`，或者用**工作台**逐帧看 3D 结构（见[下文](#工作台)）。然后：

```bash
sayukiclus new --quick seeds.xyz --charge 0 --multiplicity 1
cd seeds
sayukiclus go
```

文件里有多个结构时，快速路线用 xTB 逐个优化（`opt` 这一步），去重后按这个能量排序。XYZ 文件不带电荷和自旋多重度，请给出整个团簇的值。要用 DFT 精修其中最好的几个，就用 `results/ensemble.xyz` 建一个标准任务：多结构文件从 DFT 这一步开始，不再采样。

### 工作台

每个发布都有一个 `workbench.html`。下载一次，用浏览器打开即可；它离线运行，不会把文件发到任何地方。它能打开单帧或多帧的 `.xyz`、`.gjf` 和 `.inp` 文件，以及 Gaussian 和 ORCA 日志，日志里的几何结构会连同能量按轨迹播放。它的几个标签页运行的是和命令行相同的代码：

- **Torsion seeds**：在 3D 视图里点选要转的键，生成扭转种子（`gen torsion`）。
- **Cluster seeds**：把当前结构当作片段，设置份数，再加其他片段，选盒子或球壳（`gen assemble`）。
- **Remove duplicates**：对当前文件运行 `isostat`，可选 `cregen` 或 `fast` 模式。

每个结果都能下载成 XYZ，每个输入框都标明它对应的命令行选项。**Remove duplicates** 里选的能量单位（`--energy-unit`）也用于轨迹显示的能量；扩展 XYZ 文件的能量通常是不写单位的 eV，选定单位之前不显示能量。

## 3. 别人给的构象集

`isostat` 不需要任务。给它一个注释行里带能量的多帧 XYZ：

```bash
sayukiclus isostat -i ensemble.xyz -o unique.xyz --mode cregen --report unique.txt
```

`--mode cregen` 按 CREST 的 CREGEN 方式去重：能量（电子能量默认 0.05 kcal/mol）、RMSD（0.125 Å）和转动常数，并把镜像视为同一个结构。`unique.xyz` 每个簇保留一个结构，能量从低到高；`unique.txt` 列出每个簇的成员和玻尔兹曼权重。能量从注释行读取（`E=`、`G=`、CREST 的纯数字、ORCA 的 `E`、xTB 的 `energy:`）；其他标签用 `--energy-key` 指定。自由能用 `--energy-key G`，它不会退回去用电子能量。

想看阈值严一点会少几个，加一个 HTML 报告：

```bash
sayukiclus isostat -i ensemble.xyz -o unique.xyz --mode cregen --html unique.html
```

`unique.html` 在一组能量和 RMSD 阈值上数出簇的个数，每个格点都走和正式运行相同的判断，并把每个簇的成员叠在代表结构上显示。个数出现平台，说明结果不依赖阈值的精确取值。选好阈值后再运行一次 `isostat`，例如加 `--rmsd-thresh 0.25`。工作台的 **Remove duplicates** 标签页在浏览器里做同样的事。每条规则的含义见[工具](tools.zh.md#2-去重和排序isostat)。

## 4. 有构象算失败了

`status` 列出最新一步被拦下的结构及各自的原因：

```bash
sayukiclus status
```

计算失败时，它会引用程序自己报错的那一行；原因已知时，还会说明该改什么：

| 原因 | 要改的地方 |
| --- | --- |
| 找不到程序或库，ORCA 缺 `mpirun` | `site.toml` 里 `[programs.NAME]` 的加载行 |
| `GAUSS_SCRDIR` 不存在，磁盘满 | 加载行里的临时目录，或清出空间 |
| 内存不够，或退出码 137 | `job.toml` 里这一步的 `memory_gb` |
| 超过调度器的时限 | 这一步的 `walltime` |
| 程序读不懂路由行或 `!` 行 | 这一步的 `method` |
| 电荷和自旋多重度不匹配 | 用正确的值新建一个任务 |

先改设置：同样的输入在同样的环境里重算，会以同样的方式失败。然后：

```bash
sayukiclus retry c017              # 从上次的几何结构继续
sayukiclus retry --all-failed      # 最新一步所有失败的结构
sayukiclus retry c017 --from-input # 从这一步开始时的几何结构重算
sayukiclus drop c031 --reason "解离了"
```

未收敛的结构（例如优化步数用完）通常直接 `retry` 就行，它会从上次的几何结构继续。失败和未收敛的结构只能重算或丢弃，不能接受。被拦下的结构的日志和最后的几何结构在 `results/held/` 里。

开始下一步之前，先处理完被拦下的结构。`go` 只带着通过的结构开始下一步，而 `retry`、`accept`、`drop` 只作用于最新的一步，到那时仍被拦下的结构就留在外面了。

需要找组内维护人时，在任务目录里运行 `sayukiclus dev bundle`，把它写出的 `<任务名>-bundle.zip` 发给维护人。里面有 `status`、`check`、`job.toml`、状态文件、被拦下的结构的日志、调度器输出和站点设置，生成它不会改动任务。包里也有你的路径、用户名和站点设置，所以只发给维护人，不要贴到公开的地方。

## 5. 一批分子

把结构文件放进一个文件夹，每个文件建一个任务：

```bash
sayukiclus new *.gjf --solvent water
sayukiclus go        # 在这个文件夹里：每个任务的下一步
sayukiclus status    # 一张表：JOB、STEP、RESULT、NEXT
```

在没有 `job.toml` 的文件夹里，`go` 和 `status` 会处理每个带 `job.toml` 的子目录，某个任务出错也会继续处理其他任务。`NEXT` 一列说明每个任务在等什么：`you: review, then sayukiclus go NAME`、`you: check NAME/results/held/`，或者 `wait` 加剩余时间。有任务在等你时就再运行一次 `go`：对仍在运行的任务，它只报告进度，不会重复提交。

要让每个任务用同一个方法，可以在 `new` 之前把它写进自己的 `site.toml` 的 `[default_methods]`（见[任务参考](job-reference.zh.md#sitetoml)），或者逐个修改 `job.toml`。菜单也能成批建任务：在 "Make jobs from structure files" 里选多个文件。

## 6. 难收敛的体系

过渡金属中间体往往会有一些结构不收敛、出虚频，或者断掉金属-配体键。SayukiClus 会把它们一一拦下并写明原因；要做的是在下一步花掉机时之前，决定哪些重算、哪些丢弃、哪些其实没问题。

第一次 `go` 之前：

- 先试算。在 `dft` 步写 `pilot = 3`，先算能量最低的三个就停下，这样方法或基组选错只浪费三个计算，而不是五十个。菜单会给含过渡金属的任务建议这一项。
- 告诉成键检查你的金属。金属-配体键在共价半径之和的 1.30 倍以内算成键。键更长时，在 `[checks]` 下指定这对元素，例如 `bonds = { "Pd-N" = 2.6 }`，单位 Å。
- 保持 `advance = "review"`（默认值），让每一步都停下来等你。

一步结束后，`status` 列出被拦下的结构及其原因：

- **未收敛**：`retry` 从上次的几何结构继续。反复不收敛的，在这一步的方法里加大步数，例如 `Opt(MaxCycles=200)`，再重算。
- **虚频**（imaginary freq）：甲基转动或平坦势能面带来的小虚频可能没问题；大的虚频说明结构不是极小点。前者写明原因接受，后者重算或丢弃。
- **成键变化**（bond change）：说明里写了是哪根键和前后两个距离。两个距离都靠近阈值时会注明 "may only have shifted"；看一看，键没有真的变化就接受。
- **自旋污染**（spin contaminated）或**波函数不稳定**（unstable wavefunction）：得到的开壳层解不是你要的；改方法或初猜后重算，或者丢弃。
- **缺少振动模式**（missing modes）：频率表里的模式比分子应有的少，来自部分 Hessian 或被截断的日志。重算它；如果是有意只算部分 Hessian，就写明原因接受。

```bash
sayukiclus accept c023 --reason "虚频 -18 cm-1，是甲基转动"
sayukiclus drop c031 --reason "断了 Pd-N 键"
```

`results/report.html` 把每个被拦下的结构叠在这一步开始时的几何结构上显示，并标出变化的键；`results/held/` 里有每个被拦下的计算的日志和优化轨迹（`ID_STEP_trj.xyz`），可以用 GaussView 或 VMD 打开。接受的结构和原因会记进 `methods.txt`。
