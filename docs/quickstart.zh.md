# SayukiClus 快速开始

SayukiClus 把一个分子的构象搜索做成一个**任务**：一个目录，里面有结构文件和 `job.toml`。标准路线是 CREST 采样、Gaussian 优化加频率、ORCA 单点，最后按自由能排序。每一步结束后都会停下来等你确认。只有拿到程序自己给出的收敛证据，结构才算算完；其余结构会被拦下并写明原因，不会进入下一步。

本页带一个分子从安装走到结果。其他任务见[手册](manual.zh.md)：自己指定方法、溶剂团簇、别人给的构象集、失败的计算、成批的分子和难收敛的体系。

## 1. 安装

在 Linux 集群或 Mac 上安装到用户目录，不需要 root 权限：

```bash
curl -fsSL https://raw.githubusercontent.com/KaguraSayuki/sayuki-clus/main/scripts/install-release.sh | sh -s -- latest --prefix ~/.local --force
sayukiclus --version
```

组里已经装好时，把组里的 `bin` 目录加进 `PATH` 即可；组里的站点设置已经就位时，下一节也可以跳过，`sayukiclus site show` 会告诉你。

## 2. 站点设置（每台集群做一次）

找一个在这台集群上能正常运行的作业脚本，让 SayukiClus 读取：

```bash
sayukiclus site init --from job.sh
```

它把脚本里的调度器、队列、核数、内存、时限、`module load` 行和邮箱写进 `~/.sayukiclus/site.toml`，然后提交一个小的探测作业，在计算节点上把每个程序运行一次。探测作业结束后运行：

```bash
sayukiclus site probe
```

它会列出每项是否可用，以及不可用时怎么改。也可以用同事配好的设置：请他运行 `sayukiclus site export`，你运行 `sayukiclus site import site.toml`。

## 3. 一个分子

把 `.gjf`、`.xyz` 或 `.inp` 文件上传到服务器，然后：

```bash
sayukiclus new dopamine.gjf --solvent water
cd dopamine
sayukiclus check
sayukiclus go
```

- `new` 生成 `dopamine/` 目录，放入结构文件的副本和 `job.toml`。电荷和自旋多重度从 `.gjf` 或 `.inp` 里读；`.xyz` 文件请用 `--charge` 和 `--multiplicity` 指定。`--quick` 生成只跑 CREST 的任务。
- `check` 列出站点、分子、每一步的方法和筛选规则，以及每个程序能否找到。有 `FAIL` 时先修好。
- `go` 提交下一步后就返回，这时可以直接退出登录。没有调度器的机器上，它在本机运行这一步。

## 4. 查看进度，进入下一步

```bash
sayukiclus status
```

`status` 显示每一步、队列、被拦下的结构和原因，以及下一步该做什么。一步结束后，收尾作业会去重，按这一步的筛选规则（默认是相对最低结构的能量窗口）保留结构，并重新生成 `results/`。看过结果后再运行 `sayukiclus go`，开始下一步。正在运行的一步可以用 `sayukiclus stop` 取消。

## 5. 被拦下的结构

结构被拦下有三种情况：**失败**（程序报错，或者被调度器停掉）、**未收敛**（输出里没有收敛标志）和**可疑**（已经收敛，但有虚频、成键变化、自旋污染或波函数不稳定）。

```bash
sayukiclus retry c017                          # 从上次的几何结构重算
sayukiclus accept c023 --reason "虚频 -18 cm-1，是甲基转动"
sayukiclus drop c031 --reason "断了 Pd-N 键"
```

计算失败时，`status` 会引用程序报错的那一行；原因已知时，还会说明先改什么。只有可疑的结构可以 `accept`，原因会被记录下来。这些命令只作用于最新的一步，请在下一次 `go` 之前处理完。各种原因和改法，以及怎样把排错需要的东西一次发给组内维护人，见[手册](manual.zh.md#4-有构象算失败了)。

## 6. 结果

`results/` 在每一步结束以及每次 `retry`、`accept`、`drop` 之后都会重新生成，随时可以用 Xftp 整个下载。

| 文件 | 用途 |
| --- | --- |
| `report.html` | 双击打开：路线、排序表、ΔG 和布居图、3D 视图，以及被拦下的结构和原因。 |
| `summary.csv` | 用 Excel 打开：排名、编号、ΔG、布居、每一步的能量、虚频个数。 |
| `ensemble.xyz` | 最终构象集，能量从低到高，用 VMD 看。 |
| `structures/01_c017_dG0.00.gjf` | 每个最终结构一个文件，用 GaussView 打开。 |
| `methods.txt` | 程序、方法、筛选规则和人工决定，写方法部分时用。 |
| `steps/`、`held/`、`logs/` | 每一步保留的结构、被拦下的结构及其日志、最低五个结构的日志。 |

在 `report.html` 里，**Try another selection** 可以看换一个能量窗口或 RMSD 会留下哪些结构，并给出写进 `job.toml` 的那一行。

在终端里只输入 `sayukiclus`，会打开编号菜单，不用记命令也能完成以上操作。
