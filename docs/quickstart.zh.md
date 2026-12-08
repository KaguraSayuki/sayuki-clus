# SayukiClus 1.0 快速开始

本页适用于 1.0.0-beta.1 及以后版本。SayukiClus 把一个分子的构象搜索做成一个**任务**：一个目录，里面有结构文件和 `job.toml`。标准路线是 CREST 采样、Gaussian 优化加频率、ORCA 单点，最后按自由能排序。每一步结束后都会停下来等你确认。只有拿到程序自己给出的收敛证据，结构才算算完；其余结构会被拦下并写明原因，不会进入下一步。

各项设置见 [任务参考](job-reference.zh.md)。不建任务的工具 `isostat`、`gen`、`thermo` 仍按 [手册](manual.zh.md) 的对应章节使用。

## 1. 安装

在 Linux 服务器或 Mac 上安装到用户目录，不需要 root 权限：

```bash
curl -fsSL https://raw.githubusercontent.com/KaguraSayuki/sayuki-clus/main/scripts/install-release.sh | sh -s -- latest --prefix ~/.local --force
sayukiclus --version
```

## 2. 站点设置（每台集群做一次）

找一个你在这台集群上用过、能正常运行的作业脚本，让 SayukiClus 读取：

```bash
sayukiclus site init --from job.sh
```

它把脚本里的调度器、队列、核数、内存、时限、`module load` 行和邮箱写进 `~/.sayukiclus/site.toml`，然后提交一个小的探测作业。探测作业在计算节点上用最便宜的方法依次运行各个程序，并检查作业依赖和邮件。作业结束后运行：

```bash
sayukiclus site probe
```

它会列出每项是否可用，以及不可用时怎么改。目录权限的问题会指出是哪一级目录，并给出那一级目录主人要运行的 `chmod` 命令。全部操作只需要用户权限。

组里已经有人配好时，请他运行 `sayukiclus site export`，把导出的文件发给你，你运行 `sayukiclus site import site.toml`。`sayukiclus site show` 显示当前生效的设置及每项的来源。

## 3. 一个分子

把 `.gjf`、`.xyz` 或 `.inp` 文件上传到服务器的一个目录，然后：

```bash
sayukiclus new dopamine.gjf --solvent water
cd dopamine
sayukiclus check
sayukiclus go
```

- `new` 生成 `dopamine/` 目录，放入结构文件的副本和 `job.toml`。结构文件里写了电荷和自旋多重度（`.gjf` 和 `.inp` 都会写）时，直接使用文件里的值。文件里没写时（`.xyz` 通常没写），用 `--charge` 和 `--multiplicity` 指定；不指定则写成 0 和 1，并在 `job.toml` 里加一行注释提醒你核对。只想先用 CREST 粗筛时，加 `--quick`。
- `check` 检查站点设置、分子、每一步的方法和筛选规则、程序能否找到，以及调度器。有 `FAIL` 时先按提示修好。
- `go` 运行或提交下一步。在 Slurm 或 PBS 上，它提交一个数组作业，再提交一个收尾作业，然后就返回，这时可以直接退出登录。

## 4. 查看进度，进入下一步

```bash
sayukiclus status
```

`status` 显示每一步的进度、被拦下的结构和原因、队列状态，以及下一步该做什么。一步结束后，收尾作业会去重筛选，并重新生成 `results/`。确认结果后再运行一次 `sayukiclus go`，开始下一步。站点不支持作业依赖时，下次运行 `status` 或 `go` 会在登录节点上完成收尾。正在运行的一步可以用 `sayukiclus stop` 取消。

## 5. 被拦下的结构

结构只会因为下面几种原因被拦下：

- 失败（failed）：程序报错，或者调度器把计算停掉了（超时、`scancel`、节点故障）。
- 未收敛（unconverged）：输出里没有收敛标志。
- 可疑（suspicious）：已经收敛，但有虚频、成键变化、自旋污染或波函数不稳定。

```bash
sayukiclus retry c017                          # 从上次的几何结构重算；加 --from-input 则从这一步的输入重算
sayukiclus retry --all-unconverged             # 这一步所有未收敛的结构
sayukiclus accept c023 --reason "虚频 -18 cm-1，是甲基转动"
sayukiclus drop c031 --reason "断了 Pd-N 键"
```

对失败的结构，`status` 会引用程序报错的那一行；原因是已知的时候，还会说明该改什么，例如 `site.toml` 里的加载行或 `memory_gb`。先改好再重算，否则同样的输入在同样的环境里会以同样的方式失败。

失败和未收敛的结构只能 `retry` 或 `drop`。只有可疑的结构可以 `accept`，并且必须写原因，原因会记进 `methods.txt`。这些命令都只作用于最新的一步。

需要找组内维护人时，在任务目录里运行 `sayukiclus dev bundle`，把它写出的 `<任务名>-bundle.zip` 发给维护人。里面有 `status`、`check`、`job.toml`、状态文件、被拦下的结构的日志、调度器输出和站点设置，生成它不会改动任务。包里也有你的路径、用户名和站点设置，所以只发给维护人，不要贴到公开的地方。

## 6. 结果

`results/` 在每次收尾以及每次 `retry`、`accept`、`drop` 之后都会重新生成，可以用 Xftp 整个下载：

| 文件 | 用途 |
| --- | --- |
| `report.html` | 双击打开：路线、排名表、ΔG 和布居图、3D 结构、被拦下结构的原因和断键位置 |
| `summary.csv` | 用 Excel 打开：排名、ID、ΔG、布居、每一步的能量、虚频个数 |
| `ensemble.xyz` | 最终系综，能量最低的在前，可用 VMD 打开（`summary.csv` 的 `vmd_frame` 从 0 开始计数） |
| `structures/01_c017_dG0.00.gjf` | 每个最终结构一个文件，可用 GaussView 打开 |
| `steps/`、`held/`、`logs/` | 每一步保留的结构；被拦下的结构及其日志和优化轨迹；能量最低的五个结构的日志 |
| `methods.txt` | 程序、方法、筛选规则和手动决定，可以直接用来写方法部分 |

`sayukiclus results` 手动重新生成 `results/`。

从 1.0.0-beta.2 起，`report.html` 里的 **Try another selection** 可以试别的筛选规则：改能量窗口、RMSD、布居或数量，页面用编译进页面的 SayukiClus 代码重新筛选最终系综（最后一步之前则是最新一步），显示会保留哪些结构。要采用这条规则，按页面的提示把它给出的 `keep =` 行写进 `job.toml`，再运行 `sayukiclus go`。每个被拦下的结构都叠在它被比较的那个几何上显示。

## 7. 一批分子

```bash
sayukiclus new *.gjf --solvent water   # 每个文件生成一个任务目录
sayukiclus go                          # 在上一级目录运行：每个任务运行下一步
sayukiclus status                      # 一张表，每个任务占一行
```

## 8. 菜单

在终端里只输入 `sayukiclus` 会打开数字菜单，可以建任务、运行下一步、处理被拦下的结构、改设置。菜单中的每个选项都对应上面的一条命令，改动的设置都写进 `job.toml` 或 `site.toml`。

## 9. 常改的设置

在 `job.toml` 里修改，`sayukiclus check` 会检查改得对不对。完整字段见 [任务参考](job-reference.zh.md)。

```toml
[molecule]
solvent = "dichloromethane"

[[step]]
name = "sample"
options = "-mquick"                                   # 给 CREST 加的参数，这里是为了让大分子在时限内跑完

[[step]]
name = "dft"
method = "B3LYP/6-31G(d) EmpiricalDispersion=GD3BJ"   # 只写方法，Opt Freq 和溶剂关键词由 SayukiClus 加上
pilot = 3                                             # 先算能量最低的 3 个，确认后再算其余的

[route]
advance = "auto"   # 自动进入下一步；被拦下的结构仍然不会进入下一步
```

## 10. 0.4 的项目

1.0 不再运行 0.4 的项目文件和 stage 命令。在 0.4 项目里，或者在存放这些项目的目录里运行 `sayukiclus dev migrate`，它会为 `new` 或 0.4 菜单生成的标准项目和 quick 项目写出 `job.toml`，`--dry-run` 只显示结果、不写文件。0.4 的计算结果不会转换过来，转换后的任务从第一步开始。其他项目它会说明哪里不能转换，并给出一份 `job.toml` 草稿，供你检查后手动保存。0.4 菜单的 `~/.sayukiclus/defaults.toml` 会在第一次运行 1.0 命令时自动转换成 `site.toml`。

## 11. 用 Agent

每个 release 都带有 `sayukiclus-skill.zip`，解压到 Agent 客户端的技能目录即可，例如 DeepSeek Harness 是 `~/.dsh/skills/`，解压后应有 `~/.dsh/skills/sayukiclus/SKILL.md`。装好后，Agent 会先问清楚在哪台机器上算、用多少资源、用什么方法、算到哪一步。每次提交、重算、放行或排除结构之前，它都会先征得你的同意。

## 12. 工作台

从 1.0.0-beta.2 起，每个 release 还带有 `workbench.html`。下载一次，用浏览器打开即可，离线可用，不会把文件发到任何地方。它能打开单帧或多帧的 `.xyz`、`.gjf`、`.inp`，以及 Gaussian 和 ORCA 的输出文件，输出里的各个几何会带着能量按轨迹播放。它有三个标签页：

- **Torsion seeds**：列出能转的键，并预先勾选值得转的键；在 3D 视图里点一根键可以勾选或取消，然后生成初猜。对应 `sayukiclus gen torsion`。
- **Cluster seeds**：把当前显示的结构加为片段，设置份数和是否固定，选盒子或球壳，然后生成初猜。对应 `sayukiclus gen assemble`。
- **Remove duplicates**：用 `cregen` 或 `fast` 模式对当前文件运行 `isostat` 去重。

所有结果都列在 Files 里，可以下载为 XYZ。每个输入框都标着它对应的命令行选项，留空就用命令的默认值。
