# SayukiClus 维护人指南

本页写给组里负责 SayukiClus 的人：安装它、写站点设置、定组里的方法，并在任务出问题时帮组员排查。这里的每件事都不需要 root 权限，也不需要系统管理员。组员只需要读[快速开始](quickstart.zh.md)和[手册](manual.zh.md)；这里提到的每个字段都在[任务参考](job-reference.zh.md)里。

## 1. 安装

SayukiClus 是一个静态链接的程序文件。每个发布都有 x86_64 和 arm64 Linux、Apple 芯片和 Intel Mac、Windows 的压缩包，以及 `SHA256SUMS`。在集群上，安装脚本会挑选合适的压缩包，用 `SHA256SUMS` 校验，把程序装进 `PREFIX/bin`，再运行包里自带的冒烟测试：

```bash
curl -fsSL https://raw.githubusercontent.com/KaguraSayuki/sayuki-clus/main/scripts/install-release.sh | sh -s -- latest --prefix ~/.local --force
```

给全组安装时，装进组里都能读的目录，例如组共享的软件目录，再给组加上读权限：

```bash
curl -fsSL https://raw.githubusercontent.com/KaguraSayuki/sayuki-clus/main/scripts/install-release.sh | sh -s -- latest --prefix /share/grp/sayukiclus --force
chmod -R g+rX /share/grp/sayukiclus
```

组员在自己的 `~/.bashrc` 里把 `/share/grp/sayukiclus/bin` 加进 `PATH`。升级时再运行一次同一行命令。任务的状态文件带有自己的版本；已经在队列里的收尾作业，开始运行时用的是那个路径上当时的程序，所以尽量在两步之间升级。要固定版本，把 `latest` 换成 `v1.0.0` 这样的版本号。

Windows 和 Mac 版用来在电脑上处理文件：`isostat`、`gen`、`thermo`，以及在浏览器里看 `report.html` 和 `workbench.html`。任务是给 Linux 集群用的。

## 2. 装在自己目录里的程序

SayukiClus 调用 CREST、xTB、Gaussian 和 ORCA，但不负责安装它们。像平时给自己的作业装程序那样，装在自己或组里的目录下，或者使用集群的 module。`site.toml` 里每个程序的 `load` 行会写进每个计算的 `run.sh`，在程序运行之前执行：

```toml
[programs.gaussian]
load = """
export g16root=/share/grp/apps
source $g16root/g16/bsd/g16.profile
export GAUSS_SCRDIR=/tmp
"""

[programs.orca]
load = """
export PATH=/share/grp/apps/orca_6_1_1:$PATH
export LD_LIBRARY_PATH=/share/grp/apps/orca_6_1_1:$LD_LIBRARY_PATH
module load openmpi/4.1
"""

[programs.crest]
load = "export PATH=/share/grp/apps/crest:$PATH"
```

程序不叫 `crest`、`xtb`、`g16` 或 `orca` 时，用 `command` 写出它的名字。ORCA 会以完整路径启动，否则它拒绝并行运行；请给它编译时用的那个 Open MPI。

组员以自己的身份运行这些程序，所以通往程序的每一级目录都要允许他们进入。下面的探测会替每个运行它的组员检查这一点，并指出第一个进不去的目录，以及目录主人可以运行的 `chmod`，例如 `chmod g+x /share/grp/apps`。

## 3. 站点设置

从一个在这台集群上能正常运行的作业脚本开始，例如你提交 Gaussian 用的那个：

```bash
sayukiclus site init --from g16.sh
```

它把调度器（Slurm 或 PBS）、队列、账户、核数、内存、时限、`module load` 行和邮箱读进 `~/.sayukiclus/site.toml`，然后提交一个探测作业。探测作业在计算节点上加载每个程序，用站点设置的核数和内存跑一个最便宜的单点（Gaussian HF/3-21G、ORCA HF-3c、xTB GFN2，CREST 只运行 `crest --version`），并检查节点上能否运行 `sayukiclus`、作业依赖和邮件是否可用，以及计算节点能否提交作业（`advance = "auto"` 需要）。探测作业结束后：

```bash
sayukiclus site probe
```

它会列出哪些可用、哪些要改。改好 `site.toml` 里的加载行，再运行一次 `sayukiclus site init`，它会就地重新探测；`site init --from job.sh --force` 会重新读一遍脚本，脚本没涉及的键保持不变。没有调度器时，探测直接在本机运行。`sayukiclus site show` 显示当前生效的设置，以及每一项来自哪个文件。

调度器的字段：

```toml
[scheduler]
kind = "slurm"          # local、slurm 或 pbs
queue = "cpu"
account = "grp"         # 不需要时不写
cores = 32              # 每个计算的核数
memory_gb = 120
walltime = "24:00:00"
max_queued_jobs = 20    # 同时排队的数组任务数
notify = "mail"         # mail 发给提交者本人，也可以写邮箱地址，或 none
```

`notify = "mail"` 会在每一步的收尾作业结束时，请调度器给提交这一步的人发邮件。邮件由调度器以它自己的用户身份发出，请确认探测作业的邮件确实收到了。

PBS 在 1.0 里是实验性的。SayukiClus 生成 PBS Pro 脚本（`#PBS -J` 数组、`PBS_ARRAY_INDEX`、`qsub -W depend=afterany:ID`），已经在模拟的 PBS 上测试过，但还没有在真实集群上验证。在 PBS 集群上，请先运行探测，检查第一个真实步骤在 `.sayuki/jobs/` 里的脚本，并把出错的地方反馈回来。

## 4. 把设置分享给全组

组员最多合并三个站点文件，逐个字段合并，先找到的优先：

1. 自己的 `~/.sayukiclus/site.toml`，或 `$SAYUKICLUS_HOME/site.toml`；
2. 环境变量 `$SAYUKICLUS_SITE` 指向的文件；
3. 程序所在 `bin/` 旁边的 `share/sayukiclus/site.toml`，用于全组安装。

全组安装时，写一次组里的文件：

```bash
sayukiclus site export -o /share/grp/sayukiclus/share/sayukiclus/site.toml
chmod g+r /share/grp/sayukiclus/share/sayukiclus/site.toml
```

这样每个组员不用做任何事就有了组里的设置；谁需要别的队列或更多内存，只在自己的 `site.toml` 里写那一个字段。没有全组安装时，把导出的文件发给组员，让每个人运行 `sayukiclus site import site.toml`。

`site export` 写出的是你合并后的设置，所以分享之前把自己的邮箱地址改成 `notify = "mail"`；组员计费账户不同时，去掉 `account`。

请每个组员不带选项运行一次 `sayukiclus site init`。组里的设置已经就位时，它什么也不写，会说明这一点，然后以这个组员的身份探测这些设置，从而发现他进不去的目录；之后同样用 `sayukiclus site probe` 读结果。

## 5. 组里的方法

任务的 `method` 可以引用站点里的方法，这样组里的选择集中在一个地方：

```toml
[methods]
"PBE0-D3BJ/6-31G(d,p)" = "methods/pbe0.gjf"                        # 模板，路径相对于这个文件
"r2SCAN-3c" = { program = "orca", keywords = "r2SCAN-3c TightSCF" }

[default_methods]
gaussian = "PBE0-D3BJ/6-31G(d,p)"
orca = "r2SCAN-3c"
```

- 模板是一个 `.gjf` 或 `.inp` 文件，可用占位符 `{charge}`、`{multiplicity}`、`{coordinates}`、`{nproc}`、`{mem}`、`{maxcore}`、`{solvent}` 和 `{title}`，SayukiClus 为每个计算填好。方法行写不下的东西用模板，例如 `%maxcore`、基组块或赝势。
- ORCA 的 `sample` 步骤默认采用 `GOAT SURFF`。站点的 DFT 默认方法用于优化、频率和单点步骤。后续气相 g-xTB 步骤需要在 ORCA 环境加载独立 g-xTB 程序。这两步已在双核分配下用 ORCA 7.0.0 连续跑通。
- ORCA 7.0 的 MOIST 溶剂化（`IEFPCM(water)`、`%moist` 块）、进程分组（`%pal` 块里写 `nprocs {nproc}` 和 `nprocs_group N`）和 `UseGPU true` 也写在模板里。`check` 会拒绝 `!` 行上的 `PALn`、与 SMD 或 `%cpcm` 块并用的 MOIST，以及在 GPU 上跑的长程校正杂化泛函；ORCA 7 也不再把关键词的一部分当作整个关键词。具体规则见任务参考。ORCA 的 `! g-xTB` 需要 Grimme 课题组发布的 g-xTB 程序：在 `[programs.orca]` 的 load 行里加上 `export XTBEXE=/path/to/that/binary`。ORCA 作为 `otool_xtb` 调用的普通 xtb 会改算 GFN2-xTB，SayukiClus 会把这样的计算判为失败。
- `[default_methods]` 是 `job.toml` 没写方法时该程序的步骤所用的方法（Gaussian 还要求上传的 `.gjf` 没有路由行）。组员写 `method = "site:r2SCAN-3c"` 来选用其他有名字的方法。
- `site export` 会把每个模板的内容写进导出的文件，所以这个文件单独拿出去也能用。

在任务里运行 `sayukiclus check` 会列出每一步将用的方法；结果里的 `methods.txt` 记录每个结构实际用的方法。

## 6. 帮组员排查

先让组员在任务目录里运行 `sayukiclus status` 和 `sayukiclus check`。还不够时，让他在任务目录里运行：

```bash
sayukiclus dev bundle
```

并把它写出的 `<任务名>-bundle.zip` 发给你。生成它不会改动任务，包里有：

| 内容 | 是什么 |
| --- | --- |
| `README.txt` | 版本、平台、路径，以及省略或截断了什么 |
| `status.txt`、`check.txt` | 这两个命令此刻的输出 |
| `job.toml` 和任务目录里的小文件 | 任务本身 |
| `sayuki/state.json` | 每个结构的状态、能量和人工决定 |
| `.sayuki/STEP/ID/` | 被拦下的结构以及正在运行的一批的工作目录：输入、`run.sh`、日志 |
| `sayuki/jobs/` | 调度器脚本及其输出 |
| `site/` | 合并后的站点设置、每项的来源，以及上一次探测 |

大日志只保留开头和结尾，二进制文件不收。包里有组员的路径、用户名和站点设置，请只在组内传。

多数失败出在环境上，不在化学上。对已知的原因，`status` 会引用程序报错的那一行并说明该改什么：找不到程序或库、ORCA 缺 `mpirun` 或 Open MPI 不匹配、`GAUSS_SCRDIR` 不存在、内存、磁盘满、程序读不懂的方法行，或者电荷和自旋多重度不匹配。退出码 137 的计算是撞上了内存上限。改好设置后运行 `sayukiclus retry --all-failed`。

## 7. 0.4 的项目

1.0 不再运行 0.4 的项目文件和阶段命令。在一个 0.4 项目里，或在放着多个项目的文件夹里，运行 `sayukiclus dev migrate`，它会为 0.4 的 `new` 或菜单建的标准项目和快速项目写出 `job.toml`。它会带过去分子、电荷和自旋多重度、溶剂、作为方法的 Gaussian 路由行和 ORCA 关键词，以及相对模板改过的筛选、核数、内存、时限和热化学设置。`--dry-run` 只打印提议，不写文件。

其他项目会得到一份报告，说明哪些没能转换，并打印一份提议的 `job.toml`，退出码为 1；请检查后手动保存。0.4 算出的结果不会带过去：任务从第一步开始。0.4 菜单的 `~/.sayukiclus/defaults.toml` 会在 1.0 命令第一次读取站点设置时变成 `site.toml`，旧文件保留给 0.4 程序使用。
