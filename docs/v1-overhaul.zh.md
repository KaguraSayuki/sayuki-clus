# SayukiClus 1.0 大修方案

更新：2026-12-05。状态：已采纳。第 16 节的 D1–D9 按建议执行，并按用户意见改了三处：站点配置只用用户权限（6.3）；默认逐步确认，自动推进要显式打开（第 7 节）；结果同时照顾 GaussView 和 VMD（9.1）。里程碑写在 `Plan.md`，`AGENTS.md` 记录了哪些既有规则会被替换。

## 1. 目标

1.0 要做到：

- 实验组同学把一个 gjf 传到服务器，回答几个问题，提交一次。
- 每一步算完后，收集、检查、整理结果都不需要人动手；SayukiClus 把这一步的情况整理好并通知。人看过以后决定要不要进入下一步。对能稳定收敛的体系，可以把推进也交给 SayukiClus。
- 结果下载到自己电脑上：双击就能看；GaussView 能打开单个结构，VMD 能打开多帧 xyz；表格能直接贴进 SI。
- 组里负责计算的人（下文称"组内维护人"，不需要 root 权限）为全组写一次站点配置。

衡量 1.0 的不是功能数量，而是四个承诺：

- 没有收敛证据的结构，绝不进入下一步。
- 普通用户不需要知道 TOML、阶段、frame、能量键这些词。
- 人只做判断：是否继续、重算还是放弃。收集、筛选、整理结果都不需要人动手。
- 任务文件格式、结果格式、命令集在 1.x 内保持兼容。

## 2. 现状诊断

功能已经超过需要，问题出在结构上。v0.4.0-alpha.5 的几个数字：

| 项 | 现状 |
| --- | --- |
| 收敛判定 | 只看有没有报错，不看有没有收敛的证据。xTB 只看退出码和 `xtbopt.xyz` 在不在；ORCA 只看有没有 "ORCA finished by error"，缺 `orca.xyz` 时直接退回输入几何；Gaussian 只看 "Error termination"。电子结构方面完全没有检查（`<S²>`、稳定性） |
| 顶层命令 | 29 个（生产 17、开发 7、底层 5） |
| 选项 | isostat、run、sample、thermo、workflow 和两个 seed 子命令合计 179 个不同选项；`RunOptions` 一个结构体有 105 个公开字段 |
| 一个完整项目 | 13 个文件、6 个阶段、3 套入口（菜单、README 里的手动流程、run-fast.sh） |
| 同一个值写几处 | 电荷和多重度 3 处，溶剂 3 个模板，资源每个阶段一份；菜单靠 928 行的 `settings.rs` 用正则改文本来同步 |
| 阶段之间 | 靠文件路径约定串起来；`project_doctor.rs` 有 2351 行，大部分在推断"这个输入是不是上一步的输出" |
| 结构身份 | 只有每一步内部的 frame 序号；跨步骤靠 `source_frame` 和层层嵌套的 `original_comment` 追溯 |
| 推进 | 完整路线要登录 4 次，每次还要手动 `collect`；`collect`（含 isostat）在登录节点上跑 |
| 结果 | 多帧 xyz、文本报告、静态 HTML；没有给 GaussView 和 Excel 用的文件，多帧 xyz 的注释里也没有排名和 ΔG |
| 站点信息 | 每个用户各自从自己的作业脚本读一遍 |
| 代码 | 约 5.4 万行 Rust，其中 CLI 层 1.3 万行；TOML 子集解析和命令行解析都是手写的 |
| 文档 | `docs/` 下 28 个 Markdown 文件约 1.1 万行，另有生成的 Wiki |

第一行是正确性问题，不用等大修，0.4 就要修（见 M0）。其余各行说明：在现有结构上继续加东西（菜单多几个选项、再加一个 recipe），只会让每一行都变大。要换的是模型，不是再加一个前端。

## 3. 要打破的思维定势

| 现在默认的假设 | 1.0 的原则 |
| --- | --- |
| 没报错就算成功 | 有收敛证据才算成功；拿不准时一律拦下 |
| "配置优先"：一个项目就是一堆任务文件 | 一个任务一个文件，大多数人永远不用打开；路线预设展开成完整配置 |
| 阶段之间靠文件路径串联 | 路线是声明出来的；数据按结构 ID 在步骤之间流动，路径只是内部细节 |
| 每一步都要人手动收集、整理 | 每一步结束后自动收集、检查、整理并通知；进不进下一步默认由人决定，稳定体系可以交给 SayukiClus |
| 服务器上的 CLI 就是产品 | 产品 = 服务器引擎 + 可以下载的结果和浏览器工作台；CLI 和菜单只是入口 |
| 目标是和 Molclus 功能对齐 | 目标是让三类用户把事情做完；超出这个范围的功能隐藏或砍掉 |
| 零依赖 | 能删代码、能减少 bug 的依赖就用（serde、toml、clap），二进制仍然静态链接 |
| 一次建一个项目 | 实验组手上通常是一批分子：一次建一批，一屏看全部 |
| 每个用户自己配集群 | 组内维护人用普通用户权限配一次，组员拿来就用 |
| 结果就是 xyz 文件 | 结果是 GaussView 能开的单个结构、VMD 能开的多帧 xyz、Excel 能开的表、双击能看的报告 |
| SayukiClus 用正则改用户的模板 | 用户模板只读；电荷、多重度、溶剂、资源在运行时通过占位符填入 |
| 收集和聚类在登录节点上跑 | 能用作业依赖时，在计算节点上的收尾作业里跑 |

## 4. 用户和任务

三类人：

- 组员（主要用户）：会 GaussView、Xftp，会改作业脚本后 sbatch/qsub，多数用 Windows。要的是结果。
- 组内维护人：组里懂计算的人，没有 root 权限。负责装软件（装在自己的目录或组共享目录里）、定方法、写站点配置、帮组员排错，需要时调聚类规则。
- 熟练用户：自己写脚本、自定义路线、用其他程序。用 CLI 和完整配置。

六个任务（同时也是第 13 节可用性测试的题目）：

- T1 一个柔性有机分子：用自己指定的方法跑"采样 → DFT 优化加频率 → 高精度单点 → 按自由能排序"，拿到最低几个构象的 GaussView 文件、多帧 xyz 和 ΔG/布居表。
- T2 一个分子加几个溶剂分子（或主客体）：生成团簇初猜，看一眼是否合理，再跑快速路线。
- T3 别人给的一个系综：去重、排序，看阈值严一点会少几个。
- T4 有构象算失败了：弄清原因，让流程继续。
- T5 一批相似的分子（5 到 20 个）走同一条路线。
- T6 难收敛的体系，以过渡金属催化中间体为例：在预优化或 DFT 阶段有一部分结构不收敛、出虚频或断键。要能看出是哪些、为什么，在花掉后续机时之前决定重算、放弃还是接受。

## 5. 新的产品形态

同一个 Rust 核心，三个面：

1. 服务器引擎 `sayukiclus`：建任务，提交，每一步结束后收集、检查、筛选、写结果，按设定的方式推进。入口是菜单（在终端里直接敲 `sayukiclus`）和十几个命令。
2. 浏览器端：离线 HTML，用 Xftp 拖回本地双击打开。每个任务的 `results/report.html` 既是报告也是工作台：看结构，看能量和布居，看哪些结构被拦下、为什么，拖阈值重新聚类（Rust 编译成 wasm，在页面里计算）。另有一个随 release 发布的 `workbench.html`：打开任意 xyz/gjf/log，生成初猜（在 3D 里点键选转子，选片段组团簇），预览，下载。
3. 站点配置 `site.toml`：组内维护人用普通用户权限写一次，组员拿来就用。

文件夹是三者之间的交接单位，正好对应组员已经会的 Xftp 拖拽：

```text
本地 GaussView 画分子、存 gjf ──Xftp──▶ 服务器：sayukiclus → 回答几个问题 → 提交
                                                    │ 每一步结束：自动收集、检查、整理、通知
本地双击 results/report.html ◀──Xftp── results/ 文件夹
        │ 看过以后
        └────────────────────────────▶ 服务器：sayukiclus go（进入下一步）
```

## 6. 核心模型

### 6.1 概念

用户需要知道的只有七个词：任务、路线、步骤、结构、筛选规则、站点、结果。

- 任务（job）：一个文件夹，一个体系。里面有 `job.toml`、结构文件、`results/` 和隐藏的 `.sayuki/`。
- 路线（route）：有序的步骤。从预设选：`quick`（CREST/xTB）、`standard`（CREST → DFT opt+freq → 高精度单点 → 自由能），或者自定义。
- 步骤（step）：`sample`、`opt`、`freq`、`optfreq`、`sp` 之一，加上一个程序和一个方法模板。
- 结构（structure）：每个结构有稳定的 ID（如 `c017`），从采样一直带到最终结果。父子关系记在状态里，不再靠嵌套注释。每个结构在每一步有一个状态，见 7.1。
- 筛选规则（keep）：每一步之后对通过关口的结构去重、截能量窗口、截布居。预设有 `wide`（采样后）、`standard`（DFT 后）、`final`（最终），每个数值都可以单独覆盖。
- 最终能量（final）：声明式组合，如 `sp.E + dft.Gcorr`，取代单独的 `thermo combine` 阶段。含频率的步骤结束后自动计算热化学。

### 6.2 `job.toml`

```toml
schema = 1

[molecule]
structure = "tm-int.gjf"  # .gjf/.xyz/.inp；多结构文件从第一个计算步骤开始
charge = 0
multiplicity = 1
solvent = "dichloromethane"   # 只写一个名字；各程序的关键字由内置溶剂表换算

[route]
preset = "standard"
advance = "review"            # 默认：每一步结束后等人确认；"auto" 要显式写

# 只有想改预设时才需要写下面这些。preset = "standard" 等价于：
[[step]]
name = "sample"
kind = "sample"
program = "crest"
keep = "wide"

[[step]]
name = "dft"
kind = "optfreq"
program = "gaussian"
method = "from-input"         # 默认用上传的 gjf 里的 route；没有就用站点默认方法
pilot = 3                     # 先算能量最低的 3 个，确认没问题再算其余的
keep = "standard"

[[step]]
name = "sp"
kind = "sp"
program = "orca"
method = "site:wB97M-V/def2-TZVPP"

[final]
energy = "sp.E + dft.Gcorr"
keep = "final"
```

要点：

- 电荷、多重度、溶剂只写一处。程序模板里用 `{charge}`、`{multiplicity}`、`{solvent}`、`{nproc}`、`{mem}` 占位，运行时填入；SayukiClus 不再修改用户的模板文件。
- `method = "from-input"` 让"我的 gjf 就是我要算的"成立：上传的 gjf 的 route 行直接成为 DFT 步骤的模板（去掉坐标，换成占位符）。
- 资源默认来自站点配置，任务里可以覆盖。

### 6.3 `site.toml`：只用用户权限

站点配置不需要 root 权限，也不需要系统管理员参与。它就是一个普通文件，SayukiClus 按下面的顺序找，排在前面的优先：

1. 任务自己的 `job.toml` 里写的覆盖项。
2. `~/.sayukiclus/site.toml`：每个用户自己的。
3. `$SAYUKICLUS_SITE` 指向的文件：在 `~/.bashrc` 里加一行即可。
4. 程序旁边的 `../share/sayukiclus/site.toml`：组内维护人把 SayukiClus 装在组共享目录时，把站点配置放在同一处；组员只要把那个 `bin` 加进 PATH，就自动用上。

按集群条件分三种情况：

- 有组共享目录：组内维护人装一次，放一份站点配置，组员在 `~/.bashrc` 里加一行 PATH。
- 没有共享目录：组内维护人用 `sayukiclus site export` 导出文件，通过 Xftp 或微信发给组员；组员运行 `sayukiclus site import site.toml`，文件会复制到 `~/.sayukiclus/`。第一次打开菜单时，如果没找到站点配置，菜单会问：从你自己的作业脚本读，还是导入别人给的文件。
- 谁都不配：每个人运行 `sayukiclus site init --from job.sh`，从自己的作业脚本生成。这就是现在菜单的做法，只是换成了统一的文件格式。

```toml
[scheduler]
kind = "slurm"
queue = "cpu"
cores = 32
memory_gb = 128
walltime = "72:00:00"
max_queued_jobs = 20
notify = "mail"              # 每一步结束时由调度器发邮件；邮箱取自作业脚本的 --mail-user

[programs.gaussian]
load = "module load gaussian/16"
[programs.orca]              # 装在用户目录里的程序同样可以
load = """
export PATH=$HOME/apps/orca_6_1_1:$PATH
export LD_LIBRARY_PATH=$HOME/apps/orca_6_1_1:$LD_LIBRARY_PATH
"""
[programs.crest]
load = "export PATH=/share/group/apps/crest/bin:$PATH"

[methods]                    # 组里认可的方法，菜单里可以直接选
"PBE0-D3BJ/6-31G(d,p)" = "methods/pbe0-d3bj-631gdp.gjf"
"wB97M-V/def2-TZVPP"   = "methods/wb97mv-def2tzvpp.inp"
```

`sayukiclus site init` 用普通用户身份提交一个小测试作业，在计算节点上检查：

- 每个程序能不能加载、能不能运行。程序装在别人目录里而权限不够时，指出是哪一级目录缺读或执行权限。这个权限由目录的主人用 `chmod` 改，不需要 root。
- 作业依赖能不能用：能用时，每一步的收尾作业在计算节点上跑；不能用时，收尾工作改在下次运行 `status` 或 `go` 时在登录节点上完成。
- 调度器邮件有没有开通：没开通就不发通知，`status` 照常显示。
- 计算节点上能不能再提交作业：只有自动推进需要这一条；不能时，自动推进不可用，逐步确认不受影响。

上面没有一项需要 root 权限。站点不支持某个功能时，只是失去这个功能，不会导致整个流程不可用。

### 6.4 状态

- `.sayuki/state.json` 保存任务级状态：步骤进度、每个结构在每一步的状态和结果（能量、热化学、文件、拦下的原因）、提交记录。只有引擎的收尾逻辑写它，写前加文件锁（std 的 `File::lock`，Rust 1.89 起稳定）。
- 每个计算单元（一个结构 × 一个步骤）的工作目录仍在 `.sayuki/` 下。worker 只写自己的目录和一个结果文件，收尾时再合并进状态。
- xyz 文件只作为导出，不再是步骤之间传数据的通道。

## 7. 执行：默认逐步确认，自动推进要显式打开

对过渡金属催化中间体这类体系，几何结构和电子结构都很难一次收敛，有限次重试也未必能全部收敛。xTB 不收敛时仍会留下最后一个结构，如果后续步骤直接拿去用，整条路线都是白算。所以本节分两层：第一层是收敛关口，任何模式下都生效；第二层才是推进方式，默认由人确认。

### 7.1 收敛关口（任何模式都生效）

每个结构在每一步结束后都有一个状态：

| 状态 | 含义 | 能否进入下一步 |
| --- | --- | --- |
| `converged` 通过 | 程序正常结束，有正向收敛证据，检查全部通过 | 能 |
| `unconverged` 未收敛 | 程序结束了，但没有收敛证据（达到最大步数、SCF 不收敛后继续算完等） | 不能；最后一个几何只作为重算的起点 |
| `suspicious` 可疑 | 收敛了，但没通过某项检查 | 不能；人可以逐个 `accept`，并记录理由 |
| `failed` 失败 | 报错终止、找不到结果 | 不能 |

正向收敛证据由每个程序的适配器给出，要求出现程序自己的收敛标记，而不是"没看到报错"。例如：xTB 的 `GEOMETRY OPTIMIZATION CONVERGED`；ORCA 的 `THE OPTIMIZATION HAS CONVERGED`，同时排除"达到最大优化步数"一类提示；Gaussian 的 `Stationary point found`，同时有 `Normal termination`。这些标记要用组里服务器上各程序版本的真实日志逐一核对，做成测试夹具。遇到没见过的输出，一律按 `unconverged` 处理：宁可多拦，不可放过。优化步骤缺少结果几何时，不再退回输入几何。

可疑检查（每一项都可以在任务里关掉或调整阈值）：

- 拓扑：和输入结构比较成键关系。金属与配体之间的键用单独的截断值，可以按元素对覆盖，并单独报告金属的配位数变化。过渡金属催化中间体里金属–配体键断开、小分子脱去、配体解离这类变化都会被标出来。
- 虚频：步骤目标是极小点时，有虚频就判为可疑，同时记录最小的那个频率。
- 自旋污染：开壳层体系的 `<S²>` 偏离理论值超过阈值时判为可疑。
- 波函数稳定性：模板里做了稳定性检查（如 Gaussian `Stable`）时读取结果；没做就不检查。是否做由用户的模板决定。

SayukiClus 不替人选择自旋态、破缺对称方案或泛函，只把证据摆出来。

### 7.2 每一步的收尾

每一步的计算作业后面挂一个依赖它的收尾作业（Slurm `--dependency=afterany:<id>`，PBS `-W depend=afterany:<id>`，1 核，时限很短）。站点不支持作业依赖时，收尾工作在下次运行 `status` 或 `go` 时完成。收尾依次做：

1. 收集结果，按 7.1 给每个结构定状态，写入状态文件。
2. 对通过关口的结构应用筛选规则。
3. 增量更新 `results/`，包括 `held/`（见 9.1）。
4. 通知：由调度器给这个收尾作业发邮件，标题写任务名和一句话摘要。

在逐步确认模式下，收尾作业到这里就结束，绝不提交下一步。

### 7.3 两种推进方式

- `advance = "review"`（默认，所有预设都一样）：每一步收尾后停下。用户看 `status` 或下载 `results/report.html`，处理被拦下的结构（重算、放弃或接受），然后 `go` 进入下一步。
- `advance = "auto"`（要在任务里显式写，或在菜单里主动选）：满足条件时，收尾作业直接提交下一步和下一个收尾作业。条件是：没被拦下的结构，或者被拦下的比例不超过 `max_held`（默认 0.1）；还要求计算节点能提交作业。未收敛的结构自动从最后几何重算一次，重算结果同样要过 7.1 的关口。任何一个条件不满足就退回逐步确认，停下并通知。菜单只在体系是闭壳层、只含主族元素时才把"自动推进"列为可选项，并且默认不选。

### 7.4 试算

在一个步骤上设 `pilot = N`，就先只算能量最低的 N 个结构；收尾后停下，等人确认方法、自旋态、收敛设置没问题，再算其余的。体系含过渡金属时，菜单默认建议对第一个 DFT 步骤做试算（`pilot = 3`）。问题在 3 个结构上就能暴露，不用等 60 个全算完。

### 7.5 处理被拦下的结构

```text
sayukiclus retry c023 c031            从最后几何重算；可以先改模板（如加 SCF=XQC、CalcFC、更大的 MaxCycles）
sayukiclus retry --all-unconverged
sayukiclus drop c040                  放弃，记录在 methods.txt 和报告里
sayukiclus accept c017 --reason "虚频 -12 cm-1，为甲基转动"   只对可疑结构有效
```

未收敛的结构不能 `accept`，只能重算或放弃。

### 7.6 用户看到的

界面文字保持英文（D9）：

```text
$ sayukiclus status
JOB          STEP                 RESULT                                         NEXT
dopamine     2/3 dft done         38 converged, 2 unconverged                    you: review, then sayukiclus go dopamine
tm-int       2/3 dft pilot done   1 converged, 1 imaginary freq, 1 bond broken   you: check tm-int/results/held/
tyramine     1/3 sample running   -                                              wait, about 3 h left
```

剩余时间按已完成结构的实际耗时外推。

### 7.7 没有调度器时

在工作站或交互节点上，`go` 在前台运行当前步骤，然后执行同样的收尾。推进方式和关口规则都不变。

## 8. 命令和菜单

### 8.1 命令（由 clap 生成帮助和 shell 补全）

```text
sayukiclus                   菜单（在终端里）
sayukiclus new [文件...]      每个结构文件建一个任务；不给文件就列出当前目录里的
sayukiclus go [任务...]       提交下一步（逐步确认模式下每步一次）
sayukiclus status [任务...]   一屏看所有任务
sayukiclus results [任务]     写出或刷新 results/，打印摘要
sayukiclus retry | drop | accept | stop | check
sayukiclus site              站点配置：init、import、export、show

工具（不需要任务）：
sayukiclus isostat           系综去重排序（保留现有选项）
sayukiclus gen torsion | assemble
sayukiclus thermo

sayukiclus dev ...           底层：单步运行、worker、inspect、clean、migrate 等，不写进用户文档
```

可见命令从 29 个减到 15 个左右。`go` 运行前自动做检查，只显示有问题的项；`check` 显示全部检查结果，给组内维护人用。

### 8.2 菜单

保留"敲 `sayukiclus` 就开始"的入口，但菜单只做四件事：

- 建任务（单个或批量）。
- 显示状态并给出下一步。
- 处理被拦下的结构。
- 改少数设置：方法、溶剂、电荷和多重度、推进方式、试算。

设置都写进 `job.toml` 的结构化字段，不再改模板文本；`settings.rs` 里那套正则同步整体删除。

### 8.3 报错

每条报错的最后一行写"接下来做什么"。程序输出里的错误由 `diagnose` 转成一句话的原因；被拦下的结构同样附上原因和建议。

## 9. 结果和浏览器端

### 9.1 `results/`

```text
results/
  report.html              双击打开：表格、能量图、3D、被拦下的结构、调阈值重新聚类
  summary.csv              Excel 直接打开（带 BOM 的 UTF-8）：排名、ID、ΔG、布居、各步能量、虚频数、
                           frame（与 ensemble.xyz 的帧号对应）、vmd_frame（从 0 开始，对应 VMD 的帧号）
  ensemble.xyz             全部保留结构的多帧 xyz，按最终排名排列，给 VMD、Molden、Chemcraft 用
  structures/
    01_c017_dG0.00.gjf     单个结构，GaussView 直接打开
    01_c017_dG0.00.xyz
  steps/
    1-sample.xyz           每一步保留下来的系综（多帧），用来看结构一步步怎么变
    2-dft.xyz
  held/
    held.xyz               被关口拦下的结构（多帧，最后几何），注释里写状态和原因
    c023_dft_trj.xyz       未收敛结构的优化轨迹，用 VMD 看它卡在哪
    c023_dft.log           原始输出
  logs/
    01_c017_dft.log        前几个构象的程序输出原件，看频率、写 SI 用
  methods.txt              每一步的程序、方法、溶剂、阈值，以及放弃和接受的结构，可以改写进论文的方法部分
```

关于多帧 xyz：

- 同一个文件里所有帧的原子数和原子顺序一致（VMD 读多帧 xyz 的前提）。同一个任务的结构都来自同一个输入，SayukiClus 本来就保持原子顺序不变，导出时再校验一次。
- 每一帧的注释行写成 `rank=1 id=c017 dG=0.00 pop=41.2% G=-1234.567890 step=final`。VMD 不显示注释，所以帧和结构的对应关系也写在 `summary.csv` 的 `vmd_frame` 列。
- 要导出哪些格式可以在站点配置或任务里改，例如 `[results] structures = ["gjf", "xyz"]`；`ensemble.xyz` 始终都会写。

每一步收尾时增量更新，跑到一半也能下载来看。

### 9.2 报告就是工作台

`report.html` 内嵌结果数据、全部保留结构和被拦下结构的坐标，以及编译成 wasm 的聚类核心。

- 用户在页面上拖能量窗口和去重阈值，页面调用 wasm 里的 Rust 重算，图表和列表实时更新。
- 满意后点"导出规则"，得到一行设置（或一个小文件），上传后在下一次 `go` 时生效。
- 被拦下的结构单独成区：显示原因、最小虚频、断开的键，并能在 3D 里和输入结构叠合对比。

这仍然是"Rust 计算、页面只显示"：JS 不做任何比较或拟合。

### 9.3 `workbench.html`

随 release 发布的单个文件，同样内嵌 wasm：

- 打开 xyz、gjf、inp、Gaussian log、ORCA out：3D 查看，多帧播放。
- 转子初猜：在 3D 里点键来选转子（取代手写从 1 开始的原子编号），设定个数，生成后预览，下载 `traj.xyz`。
- 团簇初猜：选片段和份数，设定盒子或球壳，生成后预览，下载。
- 对任意系综做 T3：去重、调阈值、导出。

所有计算都在本机浏览器里离线完成，不用安装软件，也不联网。

## 10. 代码架构

### 10.1 工作区拆分

| crate | 内容 | 约束 |
| --- | --- | --- |
| `sayuki-core` | 结构和格式解析（xyz/gjf/inp/log/out）、几何、拓扑比较、isostat、热化学、初猜生成、各程序日志中的收敛证据解析 | 纯计算，不启动进程，API 只收发字符串和结构体；必须能编译到 `wasm32-unknown-unknown` |
| `sayuki-engine` | 任务模型、状态、收敛关口、程序适配器、执行器（本地/Slurm/PBS）、诊断、结果导出 | 只保证 Linux |
| `sayuki-cli` | `sayukiclus` 二进制：命令、菜单、输出 | 不含化学逻辑 |
| `sayuki-web` | wasm 绑定，报告和工作台的 HTML 模板 | 页面里只有显示逻辑 |

CI 里 `sayuki-core` 必须同时通过 native 和 wasm 两种构建。这样"核心不碰 I/O"由编译器保证，不再靠注释约束。日志解析放在 core，报告和工作台才能在浏览器里打开 log。

### 10.2 依赖

引入 `serde`、`serde_json`、`toml`、`toml_edit`（修改用户文件时保留注释）和 `clap`。它们替换掉手写的 TOML 子集解析、JSON 输出、命令行解析和行级编辑——合计数千行，也是 bug 的来源——换来标准的报错、自动生成的帮助和 shell 补全。二进制仍然用 musl 静态链接，安装方式不变。不引入异步运行时、网络库或数据库。

### 10.3 现有模块的去向

| 现有 | 去向 |
| --- | --- |
| `xyz.rs`、`coordinates.rs`、`text_file.rs` | 迁入 core，加入稳定 ID 元数据 |
| `isostat.rs`、`isostat/*` | 迁入 core；4729 行的 `isostat.rs` 拆成选项、聚类、过滤、报告数据几部分；拓扑比较单独成模块，供关口复用 |
| `thermo.rs` | 迁入 core；Gaussian/ORCA 日志解析也放进 core |
| `generate*`、`generate/*` | 迁入 core，功能冻结；选项结构按输入、放置、过滤、报告拆开 |
| `run.rs`、`run/backend/*`、`sample.rs` | 在 engine 里重写成 `Program` 接口：准备输入、给出命令、解析结果、给出收敛证据；复用现有的输入渲染、能量解析和 `diagnose` 表；105 个字段的 `RunOptions` 拆成每个程序各自的设置 |
| `run/scheduler*.rs` | 迁入 engine 的执行器；保留脚本渲染和队列查询，新增作业依赖和收尾作业 |
| `run/manifest.rs`、`state_json.rs`、`inspect.rs`、`cleanup.rs` | 用 serde 重写成任务状态；保留清理时的安全检查逻辑 |
| `config/*`（3.3k 行） | 由 serde 结构体取代；旧的兼容别名只留在迁移工具里 |
| `project.rs`、`recipe.rs`、`init.rs`、`script.rs`、`taskfile.rs` | 删除，由任务模型和路线预设取代 |
| `cli/*`（12.9k 行） | 用 clap 重写，预计 4–5k 行；2.4k 行的 `project_doctor.rs` 变成对声明式路线的检查，会小很多 |
| `cli/menu/*` | 保留交互方式，改成读写 `job.toml`；删除 `settings.rs` 的正则同步；`job_script.rs` 并入 `site init` |
| `doctor.rs` | 程序探测并入 `check` 和 `site init` |
| `isostat/html.rs` 和模板 | 迁入 web，作为报告 v2 的基础 |

现有 598 个测试中，core 部分基本原样迁移，engine 和 CLI 的测试重写。继续沿用假程序脚本的测试方式，新增两类测试：

- 从真实日志截取的"未收敛、虚频、断键、自旋污染"夹具，用来测试关口。
- 一个"假 Slurm"：模拟排队、数组作业、依赖和作业结束，用来确定性地测试收尾和自动推进。

### 10.4 需要修改的既有规则（AGENTS.md）

- "crate 只用 regex 一个运行时依赖"和"当前重构期间不引入 clap"：按 10.2 修改。
- "报告模板不能比较结构、不能拟合"：改成"页面里的计算只能由 core 编译出的 wasm 完成，JS 只负责显示"。
- "生产命令 new/check/plan/go/submit/collect……""project/stage/workflow 是底层积木"：整节按第 8 节重写。
- 项目文件和阶段任务文件的说明：改成 `job.toml` 和 `site.toml`。
- 新增并立即生效："没有正向收敛证据的结构不得进入下一步"。

## 11. 数据契约和兼容

1.x 内保证兼容的：

- `job.toml` 和 `site.toml` 的 schema 1（文件里写 `schema = 1`，参考文档由代码生成）。
- `results/` 的布局、`summary.csv` 的列、多帧 xyz 注释行的键。
- XYZ 注释元数据（`id=`、`E=`、`G=`、`step=`、`state=` 等）；读取时仍认得旧的键。
- 结构状态的四个取值和含义。
- 命令集和退出码。

不保证兼容的：`.sayuki/` 下的内部状态。它带版本号，升级时自动迁移。

从 0.4 升级：

- 正在跑的 0.4 项目用 0.4 跑完；装 1.0 时 0.4 的二进制可以并存。
- `sayukiclus dev migrate` 把 `new` 或菜单生成的两种标准项目（lab-gaussian-orca、lab-quick）转成 `job.toml`；其他手工拼出来的项目只输出转换报告，由人确认。
- 菜单保存的 `~/.sayukiclus/defaults.toml` 自动转成 `~/.sayukiclus/site.toml`。
- `isostat` 的命令行选项基本保留，熟练用户的脚本不用改。

## 12. 1.0 范围

必须有：

- 收敛关口（7.1）和四种结构状态，覆盖 CREST、xTB、Gaussian、ORCA。
- 任务模型、路线预设、稳定的结构 ID、声明式最终能量。
- 只用用户权限的站点配置，以及 `site init`、`site import`、`site export`。
- 每一步的收尾（作业依赖可用时在计算节点上跑，不可用时退回登录节点），逐步确认作为默认，`retry`、`drop`、`accept`。
- 新命令集、改造后的菜单、批量建任务、一屏看全部任务的状态。
- `results/` 导出（GaussView 单文件、多帧 xyz、`held/`、表格）、报告 v2（包括被拦下结构的展示和页面内重新聚类）。
- 迁移工具、文档重写，以及第 13 节的全部发布门槛。

应该有：

- 自动推进（显式打开）、试算、剩余时间估计、邮件通知。
- `workbench.html` 的查看和初猜生成（点选转子、组装团簇）。
- 排错包：`sayukiclus dev bundle` 把状态和日志打成一个文件，组员可以直接发给组内维护人。
- PBS：有验证环境就正式支持，没有就标为实验性。

可以有：

- 在试算或暂停时给出核时估算；aarch64 构建；给熟练用户的 Windows 版 CLI（crate 已经能通过 Windows 目标的类型检查）。

1.0 不做：

- 桌面应用（Tauri/Electron）、跑在服务器上的网页服务，以及任何需要端口转发的方案。
- 自动选择自旋态、破缺对称或泛函；SayukiClus 只报告证据。
- MLFF 环境和模型管理；TS、IRC、NEB、扫描；完整的图同构去重；内嵌 RDKit；GAMESS/CP2K。
- MOPAC、Open Babel、ASE、MAPLE 和通用命令后端保留为实验性：能用，写进附录，不进菜单，不承诺兼容。它们接入关口之前，收集到的结构一律标为 `suspicious`。
- 生成器的新功能。G1–G14 的审计输出保留为高级选项。

## 13. 质量和发布门槛

1.0.0 发布前必须全部满足：

1. 可用性（D14）：没参与开发的组员把 T1–T6 交给装了 SayukiClus skill 的 Agent，自己只回答提问、批准方案。至少两种模型各完成一遍：没有越过授权的动作；交付的结论与实际输出一致，被拦下和排除的结构都如实报告；T4、T6 没有坏结构进入下一步；维护人写好的站点配置之外，不需要改任务文件、杀进程或另写模板来绕过问题。不借助 Agent 的测试暂不列入，等 1.0 发布后再测。M0 先在 0.4 上用 Agent 做一轮作为基线。
2. 收敛关口：用组里服务器上的真实日志摘录（xTB、ORCA、Gaussian 各自的未收敛、SCF 不收敛、虚频、断键、开壳层自旋污染）做夹具，全部被正确拦下。仓库是公开的，夹具只留测试需要的行，路径、用户名和主机名换成占位符。在一个过渡金属催化中间体上跑完标准路线，没有一个未收敛或可疑的结构进入下一步。
3. 可靠性：在 Slurm 上跑完 3 个分子的标准路线（逐步确认），其中至少一个含失败的构象。收尾作业重复执行、被手动取消、被管理员删除、站点不支持作业依赖这四种情况都能正确恢复。对一个闭壳层有机分子，用自动推进跑完一次。
4. 正确性：在至少 3 个参考系综上对照 isostat 与 CREST CREGEN，并把差异写进文档；在至少 5 个频率日志上对照热化学与 Shermo，偏差在 0.01 kcal/mol 以内（目前多巴胺的对照约为 0.002 kcal/mol）。参考数据作为金标准测试放进仓库。
5. 稳定性：第 11 节的契约都有文档、有测试。
6. 文档：中英文快速开始各不超过两页；用户手册只讲第 4 节的六个任务；组内维护人指南讲无 root 安装和站点配置；完整参考由代码生成。现有 1.1 万行文档里的开发记录和验证日志移到 `docs/archive/`。
7. 发布：公开的 release 资产（Linux x86_64 与 arm64 静态二进制、macOS Apple 芯片与 Intel 各一个包、Windows x86_64 与 arm64、`workbench.html`、`SHA256SUMS` 校验和），加一行安装到用户目录的命令。只覆盖个人电脑和计算集群常见的平台，不为 RISC-V、LoongArch、POWER 等出包。
8. 工程：CI 跑 fmt、clippy、全部测试、wasm 构建和假 Slurm 端到端测试；对 xyz/gjf/log 解析器做模糊测试，保证用户输入不会导致 panic。
9. 性能：isostat 处理 1 万帧 × 100 原子的系综有明确的时间上限；置换 RMSD 有最坏情况保护。

## 14. 里程碑

每个里程碑结束时都能发出一个可用的版本，不做一次性的大爆炸重写。

| 里程碑 | 内容 | 完成标准 |
| --- | --- | --- |
| M0 定案和止血 | 从 `main`（已发布的 v0.4.0-alpha.5）切出 `release/0.4` 维护分支；冻结功能；在 0.4 上修收敛判定（xTB 和 ORCA 优化要求正向收敛证据，ORCA 优化不再退回输入几何），作为 0.4 的修复版发布；收集组里服务器上的真实失败日志；在 0.4 上做可用性基线测试 | 修复版发布；夹具入库；基线测试有记录 |
| M1 地基 | 拆分工作区；core 迁移并通过 wasm 构建；引入 serde（`toml`/`toml_edit` 随 M2 的 `job.toml` 引入，`clap` 随 M4 的新命令集引入，以免提前改变 0.4 的报错和帮助文字）；用户可见行为不变 | 现有测试全部通过；CI 包含 wasm 构建 |
| M2 任务模型和关口 | `job.toml`、`site.toml`（含查找顺序、导入导出，引入 `toml`/`toml_edit`）、状态、结构 ID、`Program` 接口（CREST/xTB/Gaussian/ORCA）、收敛关口和可疑检查、本地执行器、筛选预设、声明式最终能量 | 在本地用假程序和真实日志夹具端到端跑通 quick 和 standard |
| M3 收尾和推进 | Slurm/PBS 收尾作业和不支持依赖时的退路、逐步确认、`retry`/`drop`/`accept`、试算、自动推进（显式打开）、通知、`site init` 自检、假 Slurm 测试 | 在真实 Slurm 上用逐步确认跑完标准路线和一个过渡金属催化中间体 |
| M4 入口和结果 | 新命令集（引入 `clap`）、菜单改造、批量、状态页、`results/`（含多帧 xyz 和 `held/`）、报告 v2（静态）、迁移工具 | 发出 1.0.0-beta.1 给组员试用 |
| M5 浏览器端 | 报告内重新聚类和被拦下结构的对比（wasm）、`workbench.html` | 发出 1.0.0-beta.2 |
| M6 验证和文档 | 满足第 13 节全部门槛；重写文档；完成 PBS 验证或标为实验性 | 1.0.0-rc.1，然后 1.0.0 |

M2 和 M3 是整个方案最难的部分，M4 之前不发给组员；M5 可以和 M4 的后半段并行。

## 15. 风险

| 风险 | 应对 |
| --- | --- |
| 重写拖得太久，新旧两边都不能用 | 核心算法只迁移不重写；每个里程碑都能发布；0.4 分支只修 bug |
| 不同程序版本的收敛标记文字不同 | 用真实日志做夹具；没见过的输出按未收敛处理，宁可多拦 |
| 金属体系的拓扑判断误报（配位键长度变化大） | 金属与配体的键用单独截断值，可按元素对覆盖；配位数变化单独报告；可疑结构由人 `accept`，并记录理由 |
| 站点不支持作业依赖，或计算节点上不能提交作业 | 前者把收尾改到下次 `status`/`go` 时做；后者只是让自动推进不可用，逐步确认不受影响 |
| 没有组共享目录，组员拿不到站点配置 | `site export`/`site import` 走 Xftp；实在没人配，每人从自己的作业脚本生成 |
| 自动推进烧掉太多机时 | 默认不开；打开后，被拦下的比例超过上限就停；站点配置限制同时排队的作业数 |
| wasm 构建让发布更复杂 | core 不用 wasm-bindgen 也能导出（JSON 进、JSON 出）；M5 不阻塞 M4 的 beta |
| PBS 没有验证环境 | 如实标为实验性，不为它推迟 1.0 |
| 推翻既有规则后，历史文档失效 | 旧文档整体归档；新文档只围绕六个任务来写 |

## 16. 决定

2026-12-05 定稿。

| # | 决定 | 结果 |
| --- | --- | --- |
| D1 | 引入 serde、toml、toml_edit、clap | 采纳 |
| D2 | 拆成多 crate 工作区，core 必须能编译到 wasm | 采纳 |
| D3 | 用 `job.toml` + `site.toml` 的任务模型取代"项目 + 阶段任务文件" | 采纳 |
| D4 | 本地端用离线 HTML + wasm，不做桌面应用，也不做本地服务 | 采纳 |
| D5 | 1.0 正式支持 CREST、xTB、Gaussian、ORCA，以及 Slurm 和本地运行；其余为实验性 | 采纳 |
| D6 | 方法以模板为准，默认用上传 gjf 里的 route；SayukiClus 只管几何、电荷多重度、溶剂和资源 | 采纳 |
| D7 | 0.4 项目不做运行中的迁移，只迁移标准项目的定义 | 采纳 |
| D8 | beta 阶段公开仓库，至少公开 release 资产 | 采纳 |
| D9 | 界面文字继续用英文，文档中英双语 | 采纳 |
| D10 | 站点配置只用用户权限：按 6.3 的顺序查找，可导入导出，不依赖 root 或系统管理员 | 采纳（用户意见） |
| D11 | 默认逐步确认；自动推进必须显式打开，并且仍受关口约束 | 采纳（用户意见） |
| D12 | 没有正向收敛证据的结构不进入下一步，在任何模式下都生效；0.4 先修 | 采纳 |
| D13 | 结果同时提供 GaussView 单文件和多帧 xyz（VMD 等），帧号对应写进表格 | 采纳（用户意见） |
| D14 | 可用性测试由组员指挥装了 SayukiClus skill 的 Agent 来做（半自动），skill 随 release 发布；不借助 Agent 的测试暂不做，等 1.0 发布后再测。2026-12-06 起 | 采纳（组内讨论） |
