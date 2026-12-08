# CLI 参考

> 本页写于 SayukiClus 0.4。1.0 取消了这里描述的项目文件、stage 和 `plan`、`submit`、`collect`、`final` 等命令；1.0 的用法见 [快速开始](../../quickstart.zh.md) 和 [任务参考](../../job-reference.zh.md)。本页关于 `isostat`、`gen`、`thermo` 的内容仍然有效。

本页记录当前 SayukiClus 的命令行接口。`sayukiclus <command> --help` 适合快速
查选项；这里补充默认值、可选值、实际含义和建议使用场景。

这是一份完整命令参考。生产命令层放在前面，因为日常使用时用户应该优先输入
这些短命令。低层命令仍然完整记录，主要用于自定义任务文件、测试、调试、
wrapper 和实现检查。

## 通用规则

- `--config <PATH>` 会先读取 `sayuki.toml`，然后再应用 CLI 参数；CLI 总是覆盖
  配置。
- `run`、`sample`、`seed torsion` 和 `seed assemble` 片段的初始结构输入
  可以是 XYZ 文件、标准 Gaussian/GaussView 笛卡尔坐标输入文件（`.gjf`），或含
  内联 `* xyz charge multiplicity` 坐标块的 ORCA 输入文件（`.inp`）。
  `isostat` 和 `thermo` 仍然是基于 XYZ 产物的后处理命令。
- 配置优先入口可以帮助补齐缺失的初始输入。如果 `[run].input`、
  `[sample].input` 或 `[gentor].input` 缺失，或仍指向不存在的模板默认文件，
  交互式终端会列出顶层 `.xyz`、`.gjf`、`.inp` 候选文件，并把选择写回任务
  TOML。非交互运行会打印准确的 `[section].input = "..."` 建议。
- 主输入/输出路径可以是相对路径或绝对路径。`--gaussian-input-name` 这类 frame
  内生成文件名必须是相对路径，且不能包含 `..`。
- 工作目录默认在当前目录下的 `.sayukiclus/run-*` 或 `.sayukiclus/sample-*`，
  不需要把输入文件放到程序安装目录。
- `run` 写入 XYZ comment 的能量会规范化为 Hartree；`isostat` 报告能量差时使
  用 kcal/mol。
- 表格里的“SayukiClus 默认”表示 CLI 自己设置该值；“xTB/CREST/Open Babel 内
  部默认”表示 SayukiClus 不传对应 flag，由外部程序自己决定；“由 source 派生”
  表示值取决于当前 `--source` 是 `run` 还是 `sample`。
- 原子列表是 1-based，可用逗号、空格和范围，例如 `1-6,9,12`。
- 在 `isostat` 和 `workflow` 中，`-T` 表示温度；在 `sample` 中，`-T` 是
  `--threads` 的别名。

## 命令地图

顶层和通用帮助选项：

| 选项 | 含义 |
| --- | --- |
| `-h`, `--help` | 显示命令帮助；子命令也接受。 |
| `--help-all` | 对默认短帮助的命令显示完整高级选项列表；当前用于 `run` 和 `workflow`。 |
| `--version` | 打印 SayukiClus 版本。 |

生产命令：

| 命令 | 主要作用 | 常见输入 | 常见输出 | 适合场景 |
| --- | --- | --- | --- | --- |
| `menu` | 数字菜单 | 文件夹里的分子文件或项目 | 项目和下一步操作 | 不想记命令和配置。直接输入 `sayukiclus` 也会打开它。 |
| `new` | 创建生产项目目录 | 项目名或模板 | 项目目录 | 想用正常用户入口开始，不想记 `project init ...`。 |
| `check` | 严格预检查 | 项目或任务文件 | 终端诊断 | 上服务器花时间前检查输入、配置和程序路径。 |
| `plan` | 预览项目阶段或任务文件 | stage 名或 TOML | 计划命令 | 想审核阶段，但不写 workdir、不提交任务。 |
| `go` | 运行本地阶段或任务文件 | stage 名或 TOML | 阶段输出 | 已确认 plan，准备真正运行本地步骤。 |
| `submit` | 提交 scheduler 阶段 | stage 名 | scheduler job | 需要 Slurm/PBS 跑配置好的阶段。CREST 这类采样阶段作为一个作业提交。 |
| `collect` | 收集 scheduler 阶段 | stage 名 | 阶段输出 | 已提交的任务结束，需要 SayukiClus 汇总结果。有失败帧时默认报错；`--allow-failed` 用成功的帧继续。 |
| `status` | 显示项目或帧状态 | 项目/阶段 | 终端表格 | 想看阶段是否计划、排队、运行、已取消、失败或完成。 |
| `stop` | 请求停止指定帧 | stage 名和帧列表 | 取消标记 | 某个排队或运行中的帧卡住，但不想重提交整个阶段。 |
| `failed` | 列出失败帧 | stage 名 | 失败帧表格 | 只想拿到需要回炉的失败、已取消和失联帧。 |
| `log` | 读取单帧日志 | stage 名和帧编号 | 日志路径和尾部内容 | 需要后端细节，但不想进入很深的工作目录。 |
| `retry` | 重跑失败帧 | stage 名 | 追加后的阶段输出 | 有失败帧，需要按失败列表补跑。 |
| `final` | 运行标准最终清理链 | 项目 | 最终 `cluster.xyz` | Gaussian 热化学和 ORCA 单点已完成，准备最终自由能排序。 |

开发、测试和 building-block 命令：

| 命令 | 主要作用 | 常见输入 | 常见输出 | 适合场景 |
| --- | --- | --- | --- | --- |
| `project` | 写入项目级流程目录 | project template 名 | `sayuki.project.toml` + 阶段文件 | 想最快生成 Gaussian/ORCA 标准生产链，而不是手动复制多份 TOML。 |
| `stage` | 读取项目索引并执行阶段 | `sayuki.project.toml` | 阶段输出 | 想记住 `stage` 这一层，而不是手动拼 `workflow/thermo/isostat`。 |
| `init` | 写入起始任务文件 | template 名 | `sayuki.toml` | 想从配置模板开始，而不是手写长 CLI 命令。 |
| `recipe` | 列出或写入命名配方 | recipe 名 | 阶段 TOML | 想使用带阶段命名的起始流程，例如 xTB 预优化或 CREST 采样。 |
| `script` | 写入 Linux/POSIX wrapper 脚本 | 任务文件 | shell 脚本 | 想把 `workflow --config` 固定成一个项目命令。 |
| `seed` | 生成初始结构 | `.xyz`、`.gjf` 或内联 `.inp` | `traj.xyz` | 想在 `run` 前得到可复现的扭转或片段初始结构；它是 `generate` 的短别名。 |
| `isostat` | 对构象集合聚类、排序、筛选 | `isomers.xyz` | `cluster.xyz` | 已经有优化或采样后的 multi-frame XYZ。 |
| `thermo` | 写回热化学标签 | ORCA/Gaussian 频率 XYZ/log | `isomers.free-energy.xyz` | 需要内置的第一版 Shermo-like RRHO/qRRHO 自由能回写。 |
| `run` | 对每个 XYZ frame 跑一次外部程序 | `traj.xyz` | `isomers.xyz` | 逐帧调用 xTB、ORCA、Gaussian、MOPAC、Open Babel、ASE 或自定义命令。 |
| `sample` | 调用一个采样引擎 | `.xyz`、`.gjf` 或内联 `.inp` | `sampled.xyz` | 调用 CREST 采样，或用 ASE-MD 脚本生成构象。 |
| `workflow` | source stage 加 `isostat` | `traj.xyz`、`.gjf`、`.inp` 或下游 XYZ | `cluster.xyz` | 一条命令完成 `run -> isostat` 或 `sample -> isostat`。 |
| `inspect` | 查看之前的 frame jobs | `.sayukiclus` | 终端表格 | 想知道哪些 frame 成功、失败或被复用。 |
| `doctor` | 检查环境和计划命令 | config/input | 终端表格 | 测试、调试，或需要 `check` 背后的低层检查器。 |

## `menu`

```bash
sayukiclus
sayukiclus menu
```

在终端里不带命令运行 `sayukiclus` 就会打开菜单；输出被管道或文件接走时仍然打印帮助，脚本不受影响。菜单和所有命令的输出都是英文。

项目外，菜单列出子文件夹里的项目、分子文件和多结构文件。多结构文件从 Gaussian 步骤开始建项目，不做 CREST 采样。**Generate structures** 可以旋转一个分子的键，或把几个分子组装成团簇，结果写成当前文件夹里的新多结构文件。

项目内，它显示进度和下一步，并调用对应的生产命令。提交前会先做 `check` 的检查，当前阶段有 `FAIL` 时不提交。结构失败时，它直接显示原因和该改什么。**Change settings** 可以改电荷、自旋多重度、溶剂、Gaussian 和 ORCA 的方法与基组、采样温度和长度，以及集群设置。改方法或溶剂时，最终 XYZ 注释里记录的标签会一起更新。

| 文件或变量 | 含义 |
| --- | --- |
| `~/.sayukiclus/defaults.toml` | 保存集群设置。可以复制给同组的人。 |
| `SAYUKICLUS_HOME` | 用这个文件夹代替 `~/.sayukiclus`。 |

## 生产命令

生产命令是低层命令的薄别名，不引入第二套执行逻辑。这样用户入口更短，同时
stage/task 行为仍然和 `project`、`stage`、`workflow`、`doctor` 保持一致。

```bash
sayukiclus new dopamine-job
cd dopamine-job
sayukiclus check
sayukiclus plan crest
sayukiclus go crest
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
sayukiclus stop gaussian-optfreq --frame 12
sayukiclus failed gaussian-optfreq
sayukiclus log gaussian-optfreq 12
sayukiclus final --dry-run
sayukiclus final
```

`check` 检查阶段文件衔接，在 PATH 里查找阶段程序和 `sbatch`/`qsub`，并比较
`.gjf`/`.inp` 的电荷自旋与各阶段设置。由 `setup` 或 `[scheduler].prelude` 提供的
程序查不到时只是 `WARN`。`--probe-executables` 还会运行版本探测。

| 生产命令 | 对应低层命令 |
| --- | --- |
| `new dopamine-job` | `project init lab-gaussian-orca -o dopamine-job` |
| `new --quick quick-job` | `project init lab-quick -o quick-job` |
| `check` | 项目中等价于 `doctor --project --strict`，单任务目录中等价于 `doctor --config sayuki.toml --strict` |
| `plan crest` | `stage dry-run crest` |
| `plan sayuki.toml` | `workflow --config sayuki.toml --dry-run` |
| `go crest` | `stage run crest` |
| `go sayuki.toml` | `workflow --config sayuki.toml` |
| `submit gaussian-optfreq` | `stage submit gaussian-optfreq` |
| `collect gaussian-optfreq` | `stage collect gaussian-optfreq` |
| `status` | 项目中为项目状态总览，项目外为 `inspect` |
| `status gaussian-optfreq` | `stage status gaussian-optfreq` |
| `status --no-query` | 不调用队列命令（`squeue` 或 `qstat`）的项目状态总览 |
| `stop gaussian-optfreq --frame 12` | `stage stop gaussian-optfreq --frame 12` |
| `failed gaussian-optfreq` | `stage failed gaussian-optfreq` |
| `log gaussian-optfreq 12` | `stage log gaussian-optfreq 12` |
| `retry gaussian-optfreq` | `stage retry gaussian-optfreq --failed` |
| `final --dry-run` | `stage dry-run final` |
| `final` | `stage run final` |

## `project`

`project init` 写入一个完整项目目录，包括 `sayuki.project.toml`、阶段 TOML、
程序原生模板和 wrapper。完整模板包含 Gaussian/ORCA/CREST/xTB；快速模板只包含
CREST/xTB。它不会运行外部化学程序，也不会覆盖已有文件，除非传入 `--force`。

```bash
sayukiclus new dopamine-job
sayukiclus new --quick quick-job
sayukiclus project init lab-gaussian-orca -o dopamine-job
sayukiclus project init --print
```

当前项目模板：

| Template | 默认输出目录 | 用途 |
| --- | --- | --- |
| `lab-gaussian-orca` | `sayuki-lab-gaussian-orca` | CREST/GFN2-xTB 采样、Gaussian optfreq、ORCA 高等级单点、`thermo combine` 和最终 `isostat`。 |
| `lab-quick` | `sayuki-lab-quick` | 只做 CREST/GFN2-xTB 采样，按能量窗口和累积布居粗筛，不进入 Gaussian/ORCA。 |

写入选项：

| 选项 | 默认值 | 含义 | 建议使用场景 |
| --- | --- | --- | --- |
| `--template <NAME>` | `lab-gaussian-orca` | 项目模板。也可直接把 template 名作为位置参数。 | 选择标准生产链或 quick 粗筛。 |
| `-o`, `--output <DIR>` | 模板默认目录 | 输出项目目录。 | 每个分子/项目一个目录，例如 `dopamine-job`。 |
| `--force` | false | 覆盖已生成文件。 | 只在确认本地修改不需要保留后使用。 |
| `--print`, `--stdout` | false | 只打印 `sayuki.project.toml`，不写文件。 | 预览项目索引。 |

生成后先进入目录、放入初始坐标文件，再审核第一阶段。如果文件不叫
`input.xyz`，请在第一阶段 TOML 中设置 `[sample].input`，或让交互式
`check`/`plan` 帮你写入：

```bash
cd dopamine-job
sayukiclus plan crest
```

quick 项目的第一阶段是 `00-crest-xtb.toml`。

`stage` 命令会读取 `sayuki.project.toml` 直接执行各阶段；生成的阶段 TOML 和
`run-fast.sh` / `run-quick.sh` 仍可作为透明的底层文件和 wrapper。

## `stage`

`stage` 是项目级遥控器。它读取 `sayuki.project.toml` 的 `[stage.*]`，再调用现
有的 `generate`、`workflow`、`thermo` 或 `isostat`，不复制底层执行逻辑。

```bash
sayukiclus status
sayukiclus plan crest
sayukiclus go crest
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
sayukiclus retry gaussian-optfreq
sayukiclus final

sayukiclus stage list
sayukiclus stage dry-run crest
sayukiclus stage run crest
sayukiclus stage submit gaussian-optfreq
sayukiclus stage collect gaussian-optfreq
sayukiclus stage status gaussian-optfreq
sayukiclus stage status gaussian-optfreq --no-query
sayukiclus stage failed gaussian-optfreq
sayukiclus stage log gaussian-optfreq 12
sayukiclus stage log gaussian-optfreq 12 --lines 120
sayukiclus stage stop gaussian-optfreq --frame 12
sayukiclus stage retry gaussian-optfreq --failed
sayukiclus stage archive gaussian-optfreq --force
sayukiclus stage clean gaussian-optfreq --force
sayukiclus stage run gaussian-thermo
sayukiclus stage run combine-free-energy
sayukiclus stage run final-isostat
sayukiclus stage run final
```

| 子命令 | 含义 |
| --- | --- |
| `list` | 列出 stage 名、配置文件、底层命令、scheduler 和摘要。 |
| `plan`, `dry-run` | 给对应阶段追加 dry-run 参数并审核计划。 |
| `run` | 运行本地阶段，或运行不需要 submit/collect 的阶段。 |
| `submit` | 给 `workflow` scheduler 阶段追加 `--scheduler-submit`。`source = "sample"` 的阶段写一个运行 `sayukiclus go <stage>` 的作业脚本并提交，需要 `[scheduler]`，作业记录在工作目录的 `scheduler.json`。 |
| `collect` | 给 `workflow` scheduler 阶段追加 `--scheduler-collect`。`--allow-failed` 在有失败帧时继续运行 `isostat`，只要至少有一帧成功。对 `source = "sample"` 的阶段，它读回作业写好的采样结果，只重跑 `isostat`，不会再启动 CREST；作业还在队列里时拒绝执行，结果文件不存在时报错。 |
| `status` | 对 `workflow` 且 `source = "run"` 的阶段读取 `[run].workdir`，先显示调度器、任务编号和队列状态，再显示全部帧状态，包括失败、已取消、失联、运行中和等待中。 |
| `failed` | 先显示同样的调度器/任务摘要，再只显示失败、已取消和失联的帧任务，供重试规划使用。 |
| `log` | 显示选定帧的工作目录、`run.log` 路径、帧状态和日志尾部内容。它是离线读取命令，不查询 Slurm/PBS。 |
| `stop`, `cancel` | 在调度器支撑的 `run` 工作目录中为选定帧写入取消标记。 |
| `retry --failed` | 读取失败帧并追加 `--frames ... --append --resume`；Slurm/PBS 阶段会重新提交这些失败帧，完成后再 `stage collect`。 |
| `clean` | 预览或删除选定的帧工作目录。默认只选择失败、已取消和失联帧；真正删除前必须传入强制执行选项（`--force`）。 |
| `archive` | 预览或移动选定的帧工作目录到归档目录。默认只选择失败、已取消和失联帧；真正移动前必须传入强制执行选项（`--force`）。 |

内置链：

| 名称 | 含义 |
| --- | --- |
| `final`, `standard-free-energy`, `free-energy` | 顺序运行 `gaussian-thermo -> combine-free-energy -> final-isostat`；支持 `dry-run` 和 `run`。 |

通用选项：

| 选项 | 默认值 | 含义 |
| --- | --- | --- |
| `-p`, `--project <PATH>` | `sayuki.project.toml` | 项目索引文件；阶段配置相对项目文件所在目录执行。 |
| `--no-query` | false | `status` 和 `failed` 使用；跳过 Slurm/PBS 队列命令，只读取本地状态文件。 |
| `--lines <N>` | `80` | `log` 使用；最多显示 `run.log` 最后的 N 行。 |
| `--path-only` | false | `log` 使用；只输出解析后的 `run.log` 路径，便于交给编辑器或站点工具。 |
| `--failed` | false | `retry` 必须显式传入；表示从 stage workdir 的失败记录生成 frame 列表。 |
| `--from-last-geometry` | 关闭 | 仅用于 `retry`。让失败的帧从作业到达的结构开始，而不是原始结构。支持 xTB、Gaussian 和 ORCA。 |
| `--frame <N>` | 无 | `stop` 使用；请求停止一个从 1 开始编号的帧。 |
| `--frames <LIST>` | 无 | `stop` 使用；请求停止多个从 1 开始编号的帧或范围，例如 `1,5,9-12`。 |
| `--force` | false | `clean` 和 `archive` 使用；真正执行文件系统修改。不传入时只预览。 |
| `--status <LIST>` | `failed,cancelled,lost` | `clean` 和 `archive` 使用；选择状态：失败（`failed`）、已取消（`cancelled`）、失联（`lost`）、缺少结果（`missing-result`）、成功（`ok`）、异常集合（`bad`）或全部（`all`）。 |
| `--archive-dir <DIR>` | `.sayukiclus/archive/<stage>-<timestamp>` | `stage archive` 使用的归档根目录。 |
| `--older-than <DAYS>` | 无 | `clean` 和 `archive` 使用；只选择最后修改时间至少达到指定天数的帧目录。 |
| `--include-active` | false | 允许显式选择等待中（`pending`）或运行中（`running`）帧；默认保护活动帧。 |

清理和归档命令不会重写清单文件（`manifest.json`）或单帧状态文件
（`status.json`）；它们只删除或移动生成的帧沙箱。适合在 `status` 已经显示失
败、已取消或失联帧之后使用，也适合在收集完成后用明确选择器释放磁盘空间，例
如 `--ok --older-than 14`。

### 项目状态表

在项目目录中，`sayukiclus status` 显示生产状态总览，而不是简单的阶段清单：

```text
STAGE COMMAND SCHED JOB QUEUE FRAMES OUTPUT NEXT
```

帧列（`FRAMES`）来自运行工作目录中的本地状态，例如
`ok=12/16,failed=1,running=2,pending=1`。输出列（`OUTPUT`）表示主要阶段
产物是否存在。下一步列（`NEXT`）给出建议动作：计划（`plan`）、提交
（`submit`）、收集（`collect`）、重试（`retry`）、检查（`inspect`）或完成
（`done`）。上次 `collect` 之后又提交过任务（例如 `retry`）时，即使产物已经存在，
下一步也保持 `collect`，直到这些帧收集进来，不会显示 `done`。

调度器阶段记录了任务编号时，`status` 会尝试查询队列。Slurm 使用
`squeue -h -j <JOBID> -o %T`；PBS 优先使用 `qstat -f <JOBID>`，失败后回退到
普通的 `qstat <JOBID>`。队列标签包括运行中（`running`）、等待中
（`pending`）、已完成（`completed`）、已取消（`cancelled`）、失败
（`failed`）、不在队列中（`not-in-queue`）、查询不可用（`query-unavailable`）
和未知（`unknown`）。这些标签只用于提示：队列命令缺失、任务已离开调度器历史
或站点输出格式不同，都不会让 `status` 失败。登录节点队列命令很慢或不可用时，
使用 `sayukiclus status --no-query` 或
`sayukiclus status <stage> --no-query`。

## `init`

`init` 写入一个起始任务文件。它不会调用外部化学程序，也不会覆盖已有文件，除
非传入 `--force`。

```bash
sayukiclus init --template xtb
sayukiclus init crest -o crest.toml
sayukiclus init ase --print
```

| 选项 | 默认值 | 含义 | 建议使用场景 |
| --- | --- | --- | --- |
| `--template <NAME>` | `xtb` | 起始配置：`xtb`、`crest` 或 `ase`。也可直接把 template 名作为位置参数。 | 选择当前要跑的第一阶段。 |
| `-o`, `--output <PATH>` | `sayuki.toml` | 输出任务文件路径。 | 多阶段项目可用 `xtb.toml`、`crest.toml` 或 `ase.toml`。 |
| `--force` | false | 覆盖已有输出文件。 | 只在确认本地修改不需要保留后使用。 |
| `--print`, `--stdout` | false | 只打印模板，不写文件。 | 预览模板或交给其他工具处理。 |

写出模板后，先编辑路径和后端设置，再运行：

```bash
sayukiclus plan sayuki.toml
sayukiclus go sayuki.toml
```

## `recipe`

`recipe` 管理命名任务文件配方。它比 `init` 模板更具体：会带上阶段名称、输出命
名、workdir 命名和推荐审核流程。

```bash
sayukiclus recipe list
sayukiclus recipe write xtb-preopt
sayukiclus recipe write gxtb-refine
sayukiclus recipe write crest-sample
sayukiclus recipe write orca-opt
sayukiclus recipe write orca-sp
sayukiclus recipe write orca-freq
sayukiclus recipe write gaussian-optfreq
sayukiclus recipe write orca-final-sp
sayukiclus recipe write final-free-energy
sayukiclus recipe write standard-free-energy
sayukiclus recipe write xtb-preopt -o xtb.toml
sayukiclus recipe write xtb-preopt --print
```

当前配方：

| Recipe | 默认输出 | 用途 |
| --- | --- | --- |
| `xtb-preopt` | `xtb-preopt.toml` | xTB 预优化后接 CREGEN-like `isostat` 清理。 |
| `gxtb-refine` | `gxtb-refine.toml` | 对 CREST 选出的构象集做气相 g-xTB 精修与重排序。 |
| `crest-sample` | `crest-sample.toml` | CREST 构象采样后接 CREGEN-like `isostat` 清理。 |
| `orca-opt` | `orca-opt.toml` | ORCA DFT 优化后接 CREGEN-like `isostat` 清理。 |
| `orca-sp` | `orca-sp.toml` | ORCA 高等级单点后接 CREGEN-like `isostat` 清理。 |
| `orca-freq` | `orca-freq.toml` | ORCA 谐振频率检查，收集电子能阶段结果。 |
| `gaussian-optfreq` | `gaussian-optfreq.toml` | 标准自由能路线里的 Gaussian `Opt Freq` 阶段。 |
| `orca-final-sp` | `orca-final-sp.toml` | 在 Gaussian opt/freq 几何上做 ORCA 高等级 single-point。 |
| `final-free-energy` | `final-free-energy.toml` | ORCA RRHO 写回 `G=` 后做最终 CREGEN-like 清理。 |
| `standard-free-energy` | `standard-free-energy.toml` | Gaussian 热校正 + ORCA 单点经 `thermo combine` 后的最终 `isostat`。 |

写入选项：

| 选项 | 默认值 | 含义 | 建议使用场景 |
| --- | --- | --- | --- |
| `-o`, `--output <PATH>` | recipe 默认值 | 输出任务文件。 | 项目中可用 `xtb.toml` 这类阶段名。 |
| `--force` | false | 覆盖已有输出文件。 | 只在确认本地修改不需要保留后使用。 |
| `--print`, `--stdout` | false | 只打印配方，不写文件。 | 预览或交给其他命令处理。 |

## `script`

`script write` 会生成一个小的 Linux/POSIX shell wrapper，内部调用
`sayukiclus workflow --config`。当前生产目标固定为 Linux 服务器，不实现
Windows batch/PowerShell 生成。默认生成的脚本会在 workflow 前先跑
`doctor --strict`。如果明确要跳过预检查，可设置 `SAYUKICLUS_SKIP_DOCTOR=1`。

```bash
sayukiclus script write --config sayuki.toml --output run-sayuki.sh
./run-sayuki.sh --dry-run
./run-sayuki.sh --resume
SAYUKICLUS_SKIP_DOCTOR=1 ./run-sayuki.sh --dry-run
```

写入选项：

| 选项 | 默认值 | 含义 | 建议使用场景 |
| --- | --- | --- | --- |
| `--config <PATH>` | `sayuki.toml` | 传给 `workflow --config` 和 `doctor --config` 的任务文件。 | 与阶段文件对应，例如 `xtb-preopt.toml`。 |
| `-o`, `--output <PATH>` | `run-sayuki.sh` | 输出 shell 脚本路径。 | 阶段 wrapper 可用 `run-xtb.sh` 这类名字。 |
| `--force` | false | 覆盖已有脚本。 | 只在确认本地修改不需要保留后使用。 |
| `--print`, `--stdout` | false | 只打印脚本，不写文件。 | 预览或交给其他工具处理。 |
| `--no-doctor` | false | 生成脚本时不包含严格 doctor 预检查。 | 小型本地 smoke 或特殊环境下使用。 |

## `generate`

`generate` 用来在昂贵的后端计算前生成初始多帧 XYZ。`gentor` 是一个
小型 Molclus 风格扭转构象生成器，支持用户显式给出的扭转列表，也支持需要时
开启的自动扭转识别。`genmer` 是第一版 Molclus 风格片段/团簇种子装配器。
这些生成器不会调用 xTB、ORCA、Gaussian、CREST 或 ASE；生成的 `traj.xyz`
后续交给 `run` 或 `workflow --source run`。两个子命令都支持 `--config`，也可以
作为项目阶段使用。推荐写法是 `command = "seed torsion"` 或
`command = "seed assemble"`；下游 `workflow` 或 `isostat` 阶段可直接读取它写出的
`traj.xyz`。旧形式 `generate gentor` / `generate genmer` 会继续保持脚本兼容。

```toml
[gentor]
input = "molecule.gjf"
output = "traj.xyz"
auto_torsions = true
rotor_mode = "chemical"
count = 24
seed = 1
dedup_thresh = 0.05
report = "outputs/gentor-report.txt"
angle_table = "outputs/gentor-angles.tsv"
rotor_audit = "outputs/gentor-rotors.tsv"
```

```bash
sayukiclus seed torsion --config gentor.toml
```

扭转生成命令（`gentor`）目前要求输入是一个受支持的坐标帧。原子编号按 1 起
始。显式扭转角（`--torsion`）的第二、第三个原子是中心键，SayukiClus 会旋转
包含第四个原子的那一侧。使用
`--auto-torsions` 时，SayukiClus 会从输入几何推断简单共价图，跳过环键，为每
条非环重原子桥键选择一个扭转角，并优先用重原子作为端点。
RDKit 风格模式（`--rotor-mode rdkit-like`）是原生坐标图近似：它仍会跳过环键，
并要求中心键两侧都有非氢原子延伸，因此不会自动选择只靠氢原子定义端点的甲基
端帽。RDKit 严格模式（`--rotor-mode rdkit-strict`）进一步用原生坐标图近似
RDKit strict 中的酰胺样 C(=O)-N/O/S 键、三卤甲基端帽和叔丁基端帽排除。
RDKit 是 BSD-3-Clause 开源项目，但 SayukiClus 这条路径不会导入 RDKit，也不
会求值完整 SMARTS。化学模式（`--rotor-mode chemical`）会进一步跳过短中心键、
酰基-杂原子 C(=O)-N/O/S 键、简单共轭桥键、中心键包含金属原子的直接金属-配
体边界、金属结合 N/O/P/S 给体原子参与的相邻中心键、直接联芳基桥键，以及第一
版芳基-杂原子 / 芳基-乙烯基芳香共轭边界，同时保留芳基-烷基单键；芳香边界保
护也会容忍轻微拉长或粗糙几何的 5/6 元芳香环，只要环上仍有足够的短 π 型键。
复杂配位几何、完整 SMARTS
级芳香感知和更复杂的 `genmer`
放置/片段内部对称同构控制仍是后续工作；
自动启发式过宽或过窄时请继续用显式 `--torsion`。`--auto-include-bonds`、
`--auto-exclude-bonds`、`--auto-include-patterns`、`--auto-exclude-patterns`、
`--auto-include-atoms` 和 `--auto-exclude-atoms` 可只筛选自动识别得到的中心键，
是显式 torsion 和全自动之间的轻量中间层。Pattern 过滤匹配中心键两端元素，
例如 `C-N`、`N-C`、`C-*` 或 `*-O`，并且不区分左右顺序。原子过滤会匹配中心键
触碰任一所列 1-based 原子的自动 torsion，因此可用于保留或冻结某个区域，同时
不影响显式 `--torsion`。
开启报告选项（`--report`）时，自动识别会先写入紧凑的自动转子摘要
（`auto_rotor_summary`）小节，列出检查数、接受数、拒绝数和原因计数；随后写
入自动转子决策（`auto_rotor_decisions`）小节，逐行记录中心键、元素对、接受/
拒绝状态、原因标签，以及存在时选出的扭转角。环键（`ring-bond`）、RDKit 风格
端点过滤（`rdkit-like-terminal-heavy-degree`）、RDKit 严格酰胺样排除
（`rdkit-strict-amide-like`）、RDKit 严格叔丁基端帽排除
（`rdkit-strict-tert-butyl-cap`）、化学酰基-杂原子键
（`chemical-acyl-hetero-bond`）、未被包含规则选中（`not-included-bond`）和
被原子规则排除（`excluded-atom`）这类原因标签，方便正式后端大任务前审计自
动启发式结果。
需要把每个已接受帧的角度选择导出为表格时，使用角度表（`--angle-table`）。
它会写出普通制表符分隔文件（TSV），包含帧编号、尝试编号、角度签名，以及每
个一基扭转角标签对应的一列。角度表只是审计和外部作图/复用辅助，不改变转子
识别、碰撞过滤或重复过滤规则。
需要把完整自动转子决策流导出为表格时，使用转子审计文件（`--rotor-audit`）。
它会写出制表符分隔文件，记录中心键、元素对、是否接受、原因标签和存在时选出
的扭转角，也包含被拒绝的候选中心键。比较简单模式（`simple`）、RDKit 风格模
式（`rdkit-like`）、RDKit 严格模式（`rdkit-strict`）和化学模式（`chemical`）
时，这比只看长报告更方便；它不改变生成行为。
当所有自动候选都被拒绝，并且开启报告选项时，扭转生成命令（`gentor`）仍会先
写出一个零帧诊断报告再返回错误。标准错误输出（stderr）还会按原因标签给出紧
凑计数，通常足以判断应补充显式扭转角、改用简单转子模式（`--rotor-mode
simple`）、RDKit 风格模式（`--rotor-mode rdkit-like`）、RDKit 严格模式
（`--rotor-mode rdkit-strict`），还是放宽包含/排除过滤规则。
`--dedup-thresh` 是可选的轻量预过滤：它按排序的原子间距离指纹比较候选结构，
适合提前丢掉明显重复的种子，但不能替代最终 `isostat` 的能量/RMSD 聚类。

按意图理解参数会更容易：输入/输出参数决定文件；扭转选择参数决定哪些中心键可
以动；采样参数决定数量、随机种子和角度网格；拒绝参数处理碰撞和重复预过滤；
报告参数负责保留可审计记录。

| 选项 | 默认值 | 含义 | 建议使用场景 |
| --- | --- | --- | --- |
| `--config <PATH>` | 无 | 先加载 `[generate]` 和 `[gentor]` 配置，再用 CLI 覆盖。 | 把 generator 作为项目 stage 或可复现任务文件。 |
| `-i`, `--input <PATH>` | `input.xyz` | 单帧起始结构；接受 `.xyz`、`.gjf` 和内联 ORCA `.inp`。 | 使用原子顺序已经整理好的大致合理 3D 结构。 |
| `-o`, `--output <PATH>` | `traj.xyz` | 生成的 multi-frame XYZ。 | 交给 `run`、xTB 预筛或其他 workflow 阶段。 |
| `--torsion <A-B-C-D>`, `--torsions` | 未设置 `--auto-torsions` 时必填 | 显式 1-based torsion；可重复，也可传逗号分隔列表。 | 从 Molclus/gentor 教程或自己的化学判断列出关键转子。 |
| `--torsion-file <PATH>`, `--rdkit-torsions` | 关闭 | 从文本文件读取显式一基扭转角；每行可写 `A-B-C-D`，`#` 后为注释。 | 配合 `examples/rdkit_gentor_torsions.py --coordinate-input molecule.gjf` 或其他 RDKit/SMARTS 脚本使用，不让 RDKit 变成 SayukiClus 运行依赖。 |
| `--auto-torsions`, `--auto`, `--detect-torsions` | false | 从输入几何自动识别简单非环 rotatable bond，并追加到显式 torsion 列表后。 | 快速生成种子时使用；正式生产前检查 report。 |
| `--auto-include-bonds <A-B>`, `--include-bonds` | 关闭 | 只保留匹配的 1-based 自动 torsion 中心键。 | 先让自动识别找候选，再把生产任务限制在关键转子上。 |
| `--auto-exclude-bonds <A-B>`, `--exclude-bonds` | 关闭 | 从自动 torsion 候选中丢弃匹配的 1-based 中心键。 | 去掉不感兴趣或容易出问题的自动识别转子。 |
| `--auto-include-patterns <E-F>`, `--include-patterns` | 关闭 | 只保留中心键元素模式匹配的自动 torsion，例如 `C-N` 或 `C-*`。 | 不逐个列原子编号，也能按化学键类型限制自动 torsion。 |
| `--auto-exclude-patterns <E-F>`, `--exclude-patterns` | 关闭 | 丢弃中心键元素模式匹配的自动 torsion，例如 `C-N` 或 `C-*`。 | 跳过某类自动识别键，同时保留显式 torsion。 |
| `--auto-include-atoms <LIST>`, `--include-atoms` | 关闭 | 只保留中心键触碰任一所列 1-based 原子/范围的自动 torsion。 | 不逐个列中心键，也能把自动 torsion 限制在柔性区域内。 |
| `--auto-exclude-atoms <LIST>`, `--exclude-atoms`, `--freeze-atoms` | 关闭 | 丢弃中心键触碰任一所列 1-based 原子/范围的自动 torsion。 | 自动选转子时冻结 scaffold、表面或其他不希望动的区域。 |
| `--rotor-mode <MODE>`, `--auto-torsion-mode` | `simple` | 自动扭转角模式：简单模式（`simple`）保留第一版非环重原子桥键启发式；RDKit 风格模式（`rdkit-like`）增加受 RDKit 可旋转键 SMARTS 启发的原生重原子端点过滤；RDKit 严格模式（`rdkit-strict`）增加酰胺样键、三卤甲基端帽和叔丁基端帽排除；化学模式（`chemical`）再增加短键、酰基-杂原子、共轭、金属和芳香边界保护。 | 想要 RDKit 风格端点过滤但不想依赖 Python 时用 RDKit 风格模式（`rdkit-like`）；想在 Rust 核心里更接近 RDKit strict 时用 RDKit 严格模式（`rdkit-strict`）；无人值守生成种子时可用化学模式（`chemical`）；复现早期行为用简单模式（`simple`）。 |
| `--count <N>`, `-n`, `--frames` | `24` | 要写出的 accepted frame 数。 | 服务器 smoke 用小值；正式预筛前再增加。 |
| `--seed <N>` | `1` | 确定性随机种子。 | 报告中记录，方便 replay。 |
| `--angle-step <DEG>` | `60` | 扭转角网格步长，必须能整除 360。 | 粗到细可用 `120`、`90` 或 `60`。 |
| `--collision-min-distance <A>`, `--collision`, `--min-distance` | `0.75` | 非键合原子对距离低于该值时丢弃；键合对忽略。 | 想要更干净初始结构时调大，张力体系可调小。 |
| `--dedup-thresh <A>`, `--dedup-threshold` | 关闭 | 若候选结构和已接受 frame 的排序距离指纹 RMS 差异不高于该阈值，则丢弃。 | 快速清理 generator 输出；若有意采样端基转动，可关闭或调松。 |
| `--max-attempts <N>` | `count * 100` | 放弃前最多随机尝试次数。 | 碰撞过滤丢弃太多时增加。 |
| `--allow-partial` | 关闭 | 达不到 `--count` 时写出已接受的 frame，而不是报错。 | 不知道分子有多少个不同状态时使用。 |
| `--report <PATH>` | 无 | 写入 seed、torsion、自动转子摘要、详细自动转子决策、尝试次数和接受角度。 | 正式可复现输入建议开启。 |
| `--angle-table <PATH>`, `--angle-table-output` | 无 | 写入已接受帧的角度表（TSV），按帧编号、尝试编号、角度签名和一基扭转角标签记录。 | 需要审计、作图或在 SayukiClus 外复用确切角度选择时使用。 |
| `--rotor-audit <PATH>`, `--rotor-audit-output` | 无 | 写入自动转子决策表（TSV），包含被拒绝的中心键、原因标签，以及存在时选出的扭转角。 | 自动识别检查很多候选键，或需要在报告外比较不同转子模式时使用。 |
| `--dry-run` | false | 验证和计划，不写输出。 | 检查 torsion 列表和碰撞阈值。 |
| `-q`, `--quiet` | false | 不打印摘要。 | 批处理脚本。 |

`genmer` 要求每个 `--fragment` 都是单帧坐标文件。它会把片段当作刚体，在立方
盒中随机旋转和平移，拒绝低于 `--min-distance` 的片段间接触，可用
`--dedup-thresh` 做轻量距离指纹去重，按 fragment 顺序保持原子顺序，并写入
`generator=genmer` 来源记录。放置预设（`--placement-preset`）为常见起点提供命名
默认值：自由预设（`free`）不增加约束，团簇预设（`cluster`）做球形团簇放置，
主客体预设（`host-guest`）默认把第一个单拷贝片段作为固定主体并增加宽松主体
接触限制，表面预设（`surface`）在同样主体默认值上增加正侧 `0,0,1` 平面。预
设只填补未设置选项，因此显式半径、中心、固定主体、距离、轴向或平面设置会覆
盖预设。
`--dedup-mode fragment` 会按片段类型对分组距离，让不同片段类型不再完全混入全
局距离排序。`--dedup-mode centroid` 会按片段类型对比较片段质心距离，忽略刚体
片段自身取向和同种副本编号交换，适合只关心装配拓扑的去重。
`--dedup-mode symmetry` 会按片段类型或标签分组每对片段副本的原子距离签名，
忽略同种副本交换和简单原子顺序对称，但仍保留刚体片段取向差异。
形状去重模式（`--dedup-mode shape`）使用类似的分组距离思路，但进一步按元素对
分组。当用户希望忽略简单原子顺序和同种副本交换、但仍保留等价片段内杂原子位
置差异时，它比对称模式更合适。它不是完整图同构或 SMARTS 匹配。
`--fragment-label I:LABEL` 可声明片段类型等价标签；相同标签在 `fragment`、
`centroid`、`symmetry` 和 `shape` 去重模式中共享同一身份，但不改变生成和原子顺序。
`--fixed-fragment` 可固定一个片段类型的输入坐标，`--fixed-fragments` 可固定多
个单拷贝主体片段类型；默认放置中心为固定主体原子质心，多主体时使用所有固定
主体原子的合并质心。`--placement-center` 可显式指定
随机盒或球壳中心。`--min-radius` 和 `--max-radius` 会把非固定片段质心从整盒随机
改为围绕当前放置中心的球壳范围。若启用固定主体，`--host-guest-min-distance`
和 `--host-guest-max-distance` 还可以按每个客体副本到任一固定主体的最近原子距离筛选。
`--host-guest-distance-window` 可重复传入多个允许主体接触壳层。
`--host-guest-centroid-min-distance`、`--host-guest-centroid-max-distance` 和
`--host-guest-centroid-window` 则按客体片段质心到指定固定主体质心或显式
`--host-guest-center` 点的距离筛选，适合粗粒度主体壳层、空腔或结合位点区域。
`--host-guest-center` 可重复；每个客体质心只需命中任一主体来源中心或显式中心。
`--host-guest-region` 增加带独立距离窗口的中心，例如 `0,0,0:1.8-2.2`，方便不同
口袋使用不同半径范围。`--host-guest-axis` 增加第一版围绕每个选中中心的有符号投影和径向过滤；
`--host-guest-plane-normal` / `--host-guest-plane-side` 增加第一版单侧半空间过滤。
`--host-guest-region-label I:LABEL` 可把显式 `--host-guest-region` 标成等价结合位点；
对称模式（`symmetry`）和形状模式（`shape`）会对同标签区域中的客体使用位点局
部原子距离签名。
`--host-guest-region-requirement KEY=N` 要求每个候选结构中至少有 `N` 个
选中客体命中某个区域/位点键。`KEY` 支持 `all`、`region:1`、
`region:pocket` 或 `site:pocket`。
`--acceptance-quota KEY=N` 可限制某类候选最多接受多少帧，例如 `all`、
`fragment:1`、`fragment:guest`、`region:1` 或 `region:pocket`。
`--allow-partial` 会在严格约束耗尽 `--max-attempts` 但还没达到 `--count` 时，
写出非空的已接受子集。
`--host-guest-hosts` 和
`--host-guest-guests` 可把这些主客体规则收窄到指定固定主体或非固定客体片段类型。
`--pair-min-distance` 和 `--pair-max-distance` 可把同样的最近距离窗口推广到任意片段类型对，
例如 `1-2:3.5`。`--pair-centroid-min-distance` 和 `--pair-centroid-max-distance`
则约束指定片段类型对的质心-质心距离，适合粗粒度壳层或结合位点区域。
`--pair-distance-window` 和 `--pair-centroid-window` 可重复传入离散多区域规则，
例如同时允许 `1-2:1.8-2.2` 和 `1-2:3.8-4.2`；每个片段对实例必须落在该片段对的任一允许窗口内。
它只是种子生成器，不做力场优化；后续仍应交给 xTB/DFT 清理。

设置报告选项（`--report`）时，片段装配命令会先写出生成摘要
（`generation_summary`）：请求帧数、接受帧数、尝试次数、总拒绝次数、接受率、
各类别拒绝计数和主导拒绝类别。随后，它还会写出第一版主客体区域诊断：包括检
查/通过计数，以及最近距离、质心距离、轴向投影/半径、平面侧、片段对最近距离
/质心距离最小值、最大值和窗口的细分拒绝计数。报告和失败错误也会写出自适应
尝试提示：当某类拒绝占主导时，提示增加尝试次数、放宽距离窗口、放宽配额，或
调整去重设置。
对于重复过滤，报告还会包含重复审计摘要（`dedup_duplicate_audit`）、按已接受帧
分组的重复匹配汇总（`duplicate_match_summary`）和有上限的重复匹配明细
（`duplicate_matches`）。明细行包含尝试编号（`attempt`）、已接受帧
（`accepted_frame`）、RMS 差异（`rms_delta`）、阈值（`threshold`）、模式
（`mode`）和指纹长度（`fingerprint_len`），用来判断候选结构是刚好低于阈值，
还是当前指纹模式过粗导致不同装配被合并。
如果没有任何请求帧能被接受，并且开启报告选项（`--report`），片段装配命令仍会
先写出诊断报告再返回错误。这个报告的接受帧数为零，但会保留拒绝计数、预设/默认值
展开结果、片段列表和自适应提示。

```toml
[genmer]
fragments = ["host.xyz", "guest.gjf"]
copies = [1, 4]
placement_preset = "host-guest"
box_size = 12.0
count = 50
seed = 1
output = "traj.xyz"
report = "outputs/genmer-report.txt"
```

```bash
sayukiclus seed assemble --config genmer-host-guest.toml
```

按意图理解参数会更容易：输入参数定义片段类型和副本数；放置参数选择固定主体、
中心、壳层、预设、轴向和平面；拒绝参数定义碰撞、主客体窗口、片段对窗口、区
域占据和配额；去重参数决定什么算同一个装配；报告参数保留后续检查用的诊断。

| 选项 | 默认值 | 含义 | 建议使用场景 |
| --- | --- | --- | --- |
| `--config <PATH>` | 无 | 先加载 `[generate]` 和 `[genmer]` 配置，再用 CLI 覆盖。 | 把片段装配作为项目 stage 或可复现任务文件。 |
| `--fragment <PATH>`, `--frag` | 必填 | 单帧片段坐标文件；可重复传入多个片段类型。 | 用已经整理好原子顺序的片段。 |
| `--copies <N>`, `--fragment-count` | 最近一个片段默认为 `1` | 前一个 `--fragment` 的复制数量。 | 多组分体系中紧跟在对应片段后使用，避免歧义。 |
| `--placement-preset <MODE>`, `--preset` | 关闭 | 命名放置默认值：`free`、`cluster`、`host-guest` 或 `surface`。 | 先用可读的生产起点，再只覆盖真正重要的距离或区域。 |
| `--fixed-fragment <N>`, `--host-fragment` | 关闭 | 固定一个按 1 起始编号的片段类型输入坐标；该片段必须只有一个副本。 | 简单主客体种子中希望主体位置和取向保持清楚时使用。 |
| `--fixed-fragments <I,J>`, `--host-fragments` | 关闭 | 固定多个按 1 起始编号的片段类型；每个固定片段类型必须只有一个副本。 | 多主体、表面或由多个固定组分定义结合位点的体系。 |
| `--placement-center <X,Y,Z>`, `--center` | origin；设置 fixed fragments 时默认 fixed-host 原子质心 | 显式指定随机盒或球壳放置中心。 | 不固定 host，但希望围绕某个 binding-site 或 cavity 坐标生成片段时使用。 |
| `-o`, `--output <PATH>` | `traj.xyz` | 生成的 multi-frame assembly XYZ。 | 交给 xTB 预筛或其他 cleanup 阶段。 |
| `--count <N>`, `-n`, `--frames` | `24` | 要写出的 accepted assembly 数。 | smoke 先用小值。 |
| `--seed <N>` | `1` | 确定性随机种子。 | 报告中记录，方便 replay。 |
| `--box-size <A>`, `--box` | `8.0` | 随机放置立方盒边长，单位 Angstrom。 | 碰撞拒绝太多时调大。 |
| `--min-radius <A>`, `--placement-min-radius` | 关闭 | 非固定片段质心到放置中心的最小距离。 | 避免 guest 进入 host 核心或 cavity 中心。 |
| `--max-radius <A>`, `--placement-max-radius` | 启用任一半径控制时为 `box_size / 2` | 非固定片段质心到放置中心的最大距离。 | 想围绕指定中心生成壳层而不是填满整个盒子时使用。 |
| `--host-guest-min-distance <A>`, `--host-min-distance` | 关闭 | 任一固定主体到每个非固定客体副本的最近原子距离下限；需要至少一个固定片段。 | 允许全局 `--min-distance` 较松，但避免客体插入主体表面以内。 |
| `--host-guest-max-distance <A>`, `--host-max-distance` | 关闭 | 任一固定主体到每个非固定客体副本的最近原子距离上限；需要至少一个固定片段。 | 希望客体保持接触范围，而不是只落在质心球壳内。 |
| `--host-guest-distance-window <A-B>`, `--host-guest-window` | 关闭 | 任一固定主体到每个非固定客体副本的最近原子距离允许窗口；可重复传入多个允许壳层。 | 不逐个指定片段对，也能让客体落在多个主体接触范围之一。 |
| `--host-guest-centroid-min-distance <A>`, `--host-centroid-min-distance` | 关闭 | 客体片段质心到任一指定固定主体质心或显式主客体中心的距离下限。 | 避免客体中心进入主体核心或排除区域。 |
| `--host-guest-centroid-max-distance <A>`, `--host-centroid-max-distance` | 关闭 | 客体片段质心到任一指定固定主体质心或显式主客体中心的距离上限。 | 让客体中心保持在粗粒度壳层、空腔或结合区域内。 |
| `--host-guest-centroid-window <A-B>`, `--host-guest-centroid-distance-window` | 关闭 | 主客体质心距离允许窗口；可重复传入多个粗粒度允许区域。 | 后端清理前先把客体种子限制在多个主体区域之一。 |
| `--host-guest-center <X,Y,Z>`, `--host-guest-region-center` | 关闭 | 增加显式质心区域中心；可重复或传多个三元组。质心规则会同时使用这些中心和固定主体质心，且显式中心可在没有固定主体时使用。 | 围绕多个已知空腔、口袋或网格点生成客体。 |
| `--host-guest-region <X,Y,Z:A-B>` | 关闭 | 增加带独立 guest 质心距离窗口的显式中心；可重复传入多个 pocket 或壳层。 | 让不同 cavity、pocket 或网格中心使用不同允许半径。 |
| `--host-guest-region-label <I:LABEL>`, `--binding-site-label` | 关闭 | 在对称模式（`symmetry`）和形状模式（`shape`）中，把相同标签的显式主客体区域视为等价结合位点。 | 声明多个等价口袋后对其进行去重。 |
| `--host-guest-region-requirement <KEY=N>` | 关闭 | 要求每个候选结构中至少 `N` 个 selected guest 命中 `all`、`region:<I\|LABEL>` 或 `site:<LABEL>`。 | 确保每个种子结构都占据指定 pocket 或等价 site。 |
| `--host-guest-axis <X,Y,Z>` | 关闭 | 围绕每个 selected region center 做投影和轴半径过滤的轴向向量。 | 让 guest 沿通道、孔道轴或 binding approach 方向分布。 |
| `--host-guest-axis-min-projection <A>` / `--host-guest-axis-max-projection <A>` | 关闭 | guest 质心沿 `--host-guest-axis` 的有符号投影范围。 | 限定 guest 在轴向前方、后方或某个轴向区段内。 |
| `--host-guest-axis-min-radius <A>` / `--host-guest-axis-max-radius <A>` | 关闭 | guest 质心到 `--host-guest-axis` 的径向距离范围。 | 限定圆柱区域，或排除轴线附近。 |
| `--host-guest-plane-normal <X,Y,Z>` | 关闭 | 通过每个 selected region center 的平面法向量；默认保留 `positive` 侧。 | 让 guest 保持在表面或 binding plane 的一侧。 |
| `--host-guest-plane-side <SIDE>` | 设置 plane normal 时默认为 `positive` | 保留 `positive` 或 `negative` 侧。 | 不改 normal 向量即可翻转允许半空间。 |
| `--host-guest-hosts <I,J>` | 全部固定片段 | 只让指定固定片段类型参与主客体距离规则。 | 固定了多个主体组分，但只有其中一部分应定义接触窗口时使用。 |
| `--host-guest-guests <I,J>` | 全部非固定片段 | 只约束指定非固定片段类型。 | 让溶剂或旁观片段不参与某个主客体接触规则。 |
| `--pair-min-distance <I-J:A>`, `--fragment-pair-min-distance` | 关闭 | 片段类型 `I` 和 `J` 的最近原子距离下限；可重复，也可传逗号分隔列表。 | 只收紧某一类片段对，而不把全局 `--min-distance` 设得过严。 |
| `--pair-max-distance <I-J:A>`, `--fragment-pair-max-distance` | 关闭 | 片段类型 `I` 和 `J` 的最近原子距离上限；可重复，也可传逗号分隔列表。 | 要求指定片段对形成接触，而其他片段对不受影响。 |
| `--pair-centroid-min-distance <I-J:A>`, `--fragment-pair-centroid-min-distance` | 关闭 | 片段类型 `I` 和 `J` 的质心距离下限；可重复，也可传逗号分隔列表。 | 让指定片段中心避开粗粒度排除区域。 |
| `--pair-centroid-max-distance <I-J:A>`, `--fragment-pair-centroid-max-distance` | 关闭 | 片段类型 `I` 和 `J` 的质心距离上限；可重复，也可传逗号分隔列表。 | 让指定片段中心落在粗粒度壳层或结合区域内。 |
| `--pair-distance-window <I-J:A-B>`, `--pair-window` | 关闭 | 片段类型 `I` 和 `J` 的最近原子距离允许窗口；可重复传入多个允许区域。 | 允许某个主客体片段对落在多个接触壳层或结合口袋中。 |
| `--pair-centroid-window <I-J:A-B>`, `--pair-centroid-distance-window`, `--pair-center-window` | 关闭 | 片段类型 `I` 和 `J` 的质心距离允许窗口；可重复传入多个允许质心区域。 | 在后端清理前粗略限定多个空间区域。 |
| `--min-distance <A>`, `--collision` | `1.2` | 片段间原子对距离低于该值时丢弃；片段内部距离忽略。 | 想要更干净初始结构时调大，紧凑团簇可调小。 |
| `--dedup-thresh <A>`, `--dedup-threshold` | 关闭 | 若候选装配与已接受 frame 的排序距离指纹 RMS 差异不高于该阈值，则丢弃。 | 快速去掉整体旋转/平移等价或近似重复装配；想保留更多随机种子时关闭。 |
| `--dedup-mode <MODE>` | `distance` | 距离指纹模式：全局距离模式（`distance`）、片段分组模式（`fragment`）、质心拓扑模式（`centroid`）、对称模式（`symmetry`）或形状模式（`shape`）。 | 多组分团簇中使用片段分组模式；希望忽略刚体片段取向时使用质心拓扑模式；希望忽略原子顺序/副本交换时使用对称模式；希望同时保留杂原子位置差异时使用形状模式。 |
| `--dedup-quantize <A>` | 关闭 | 在重复比较前，把最终去重指纹距离按该埃步长取整；别名包括 `--dedup-quantum` 和 `--fingerprint-quantize`。 | 微小坐标噪声让近重复装配略高于去重阈值时，可先尝试 `0.01` 这类小步长；需要最大数值细节时保持关闭。 |
| `--dedup-audit <PATH>` | 无 | 写出完整的制表符分隔重复匹配审计文件，同时让普通报告保持有上限。 | 大型严格任务需要查看每一次重复拒绝，而不只是报告里的前若干示例时使用。 |
| `--assembly-table <PATH>` | 无 | 写出已接受装配的制表符分隔表，包含帧编号、尝试编号和原子数三列。同一个接受尝试编号也会写入每帧 XYZ 注释（`genmer_attempt=<N>`）。 | 脚本或笔记本需要已接受帧台账、但不想解析文字报告时使用。 |
| `--rejection-audit <PATH>` | 无 | 写出每一次被拒绝装配尝试的制表符分隔表，包含拒绝类别、拒绝原因和细节列。 | 严格放置任务需要查看摘要计数背后的完整拒绝轨迹时使用。 |
| `--fragment-label <I:LABEL>` | 关闭 | 让相同标签的片段类型在片段分组模式（`fragment`）、质心拓扑模式（`centroid`）、对称模式（`symmetry`）和形状模式（`shape`）中按同一身份处理。 | 完整同构支持前，用于声明等价客体、位点或片段类型。 |
| `--acceptance-quota <KEY=N>` | 关闭 | 限制匹配 `all`、`fragment:<I|LABEL>`、`region:<I|LABEL>` 或 `site:<LABEL>` 的 accepted frame 数；可重复。 | 平衡多个 fragment/site 类别，避免最容易生成的一类占满所有 frame。 |
| `--allow-partial` | 关闭 | max attempts 用尽但未达到 `--count` 时，写出非空的已接受子集。 | 大体系严格约束下先保留可用种子，而不是全部丢弃。 |
| `--max-attempts <N>` | `count * 100` | 放弃前最多随机尝试次数。 | 高密度或多复制数装配时增加。 |
| `--report <PATH>` | 无 | 写入 fragment、copies、尝试次数和 accepted frame。 | 正式可复现输入建议开启。 |
| `--dry-run` | false | 验证和计划，不写输出。 | 检查 fragment 文件和数量。 |
| `-q`, `--quiet` | false | 不打印摘要。 | 批处理脚本。 |

## `isostat`

`isostat` 读取 multi-frame XYZ，合并相似结构，按能量排序，计算 Boltzmann 权
重，并可写出 CREGEN-like 文本报告。

```bash
sayukiclus isostat -i isomers.xyz -o cluster.xyz
```

多数用户应通过 `[isostat]` 配置这些值；CLI 形式主要用于快速比较阈值或脚本覆
盖。

| 选项 | 默认值 | 含义 | 建议使用场景 |
| --- | --- | --- | --- |
| `--config <PATH>` | 无 | 先加载配置，再用 CLI 覆盖。 | 把稳定阈值放到 `sayuki.toml`。 |
| `-i`, `--input <PATH>` | `isomers.xyz` | 输入 multi-frame XYZ。 | 脚本中建议显式指定。 |
| `-o`, `--output <PATH>` | `cluster.xyz` | 输出聚类后的 XYZ。 | 比较不同阈值时使用不同文件名。 |
| `--report <PATH>`, `--report-output <PATH>` | 无 | 写出筛选统计、代表结构、成员 frame、权重、能量 key provenance；存在 thermo metadata 时也会记录来源。 | 正式任务建议总是开启。 |
| `--dry-run` | false | 只打印输入、输出、报告和筛选阈值计划，不读取或写入 XYZ。 | 检查最终阶段脚本时使用。 |
| `--mode <MODE>` | `fast` | 选择重复判据；可选值：`fast`（距离指纹把关，RMSD 和转动常数只能进一步收紧）、`cregen`（CREST CREGEN 的 RMSD 与转动常数判据，含镜像比较）。 | 大型系综去重用 `fast`；想用 CREGEN 判据和默认阈值时用 `cregen`。 |
| `--geom-thresh <VALUE>` | `0.1` | 距离指纹阈值，单位 Angstrom，只用于 `fast` 模式。 | 刚性分子可收紧；优化噪声大时可略放宽。 |
| `--energy-thresh <VALUE>` | `0.25`；`cregen` 处理电子能时为 `0.05` | 合并重复结构时允许的能量差，单位 kcal/mol。 | 半经验噪声大可略增；高精度单点后保持较小。 |
| `--energy-window <VALUE>`, `--ewin` | 关闭 | 只保留相对最低能在该 kcal/mol 窗口内的结构。 | CREGEN-like 常用 `6.0` 左右先清低贡献结构。 |
| `--rmsd-thresh <VALUE>`, `--rmsd-threshold`, `--rmsd` | 关闭；`cregen` 为 `0.125` | 置换不变 RMSD 阈值，单位 Angstrom：除最佳叠合外还匹配化学等价原子，所以甲基转动不算不同结构。 | 需要区分镜像，或距离指纹不够时启用。 |
| `--subrmsd-atoms <LIST>`, `--subrmsd` | 关闭 | 只用选定原子做指纹、RMSD 和转动常数比较，并关闭镜像简并度。 | 表面体系、约束扫描、想忽略溶剂/质子时使用。 |
| `--pca`, `--cluster-analysis` | false | 在 summary/report 中加入距离指纹 PCA 坐标。 | 用于诊断构象多样性，不建议作为最终热化学依据。 |
| `--pca-components <N>`, `--pccap`, `--pc-cap` | `2` | 输出 PCA 主成分数量。 | 快速画图用 `2`；族群分离不清可用 `3`。 |
| `--pca-exclude-atoms <LIST>`, `--pcaex`, `--pca-exclude` | 关闭 | PCA 构建时排除指定原子。 | 忽略 counterion、表面原子或固定骨架。 |
| `--dihedral-pca <LIST>`, `--dihedral-pca-dihedrals`, `--dihedrals` | 关闭 | 用显式 1-based 二面角（如 `1-2-3-4,2-3-4-5`）构建 sin/cos PCA 报告特征。 | 诊断扭转构象族群，不改变去重筛选。 |
| `--kmeans <N>`, `--k-means`, `--dihedral-kmeans` | 关闭 | 在完整 sin/cos 特征空间中分成 `N` 个仅用于报告的 k-means 组，不受 `--pca-components` 影响。 | 配合 `--dihedral-pca` 给扭转 ensemble 粗略贴标签。 |
| `--rot-thresh <VALUE>`, `--rot-threshold`, `--bthr` | 关闭；`cregen` 为 `0.01` | 相对转动常数阈值。 | 距离指纹相近但形状不同的小分子可加这一项。 |
| `--boltzmann-thresh <F>`, `--boltzmann-threshold`, `--min-weight` | 关闭 | 删除 Boltzmann 权重小于 `F` 的 cluster。权重分散时可能全部低于阈值，此时报错。 | 只有能量可靠后再用，例如 `0.001`；粗筛优先用 `--cumulative-population`。 |
| `--cumulative-population <F>`, `--cum-pop` | 关闭 | 按能量从低到高保留 cluster，直到累计布居达到 `F`（0 到 1）。 | 粗筛用 `0.99` 并配合 `--energy-window`。 |
| `--mirror-degeneracy <on\|off>` | `on` | 权重是否计入未单独成簇的镜像构象。 | 一般保持开启；只有需要裸 Boltzmann 权重时才关闭。 |
| `--topology-check <MODE>`, `--topology` | `off` | 按推断键连通关系过滤拓扑变化结构；可选值：`off`、`filter`。 | 量化优化可能断键、重排、解离时使用。 |
| `--topology-scale <VALUE>`, `--bond-scale` | `1.25` | 推断成键时的半径放大因子。 | 正常键被漏判时略增；过小会误删结构。 |
| `--topology-reference <PATH>`, `--reference`, `--origin` | 帧数最多的键连图 | 用外部 `.xyz`、`.gjf` 或 `.inp` 作为拓扑参考；若 topology 关闭则自动启用。 | 知道目标结构时优先显式给出，例如初始反应物。 |
| `-T <VALUE>`, `--temperature <VALUE>` | 自由能帧的 `T`，否则 `298.15` | Boltzmann 权重温度，单位 K。与自由能的 `T` 不一致时报错。 | 与实验或模拟温度一致。 |
| `--top <N>` | 关闭 | 能量排序后只保留前 `N` 个 cluster；权重不重新归一化。 | 给昂贵单点快速导出少量候选。 |
| `--energy-key <KEYS>` | 内置 key | XYZ comment 中用于识别能量的 key，逗号或空格分隔；默认热化学 key 优先，`G`/free-energy 存在时会先于 `E`。同一文件混有自由能和电子能时报错；显式 `G` 不会回退到 `Energy =` 或纯数字注释。 | CREST/xTB 阶段显式用 `E`；Gaussian/ORCA 有热化学数据时用默认或 `G`。 |
| `--energy-unit <UNIT>` | `hartree` | 注释未写单位的能量所用单位：`hartree`、`kcal/mol`、`kj/mol`、`ev`。注释写明的单位优先。扩展 XYZ（含 `Properties=`）必须设置。 | ASE 和 MLFF 结果通常用 `ev`。 |
| `-q`, `--quiet` | false | 不打印表格。 | 批处理脚本只关心文件和退出码时使用。 |

推荐组合：

- xTB/CREST 后第一轮：`--mode cregen --energy-window 6.0 --cumulative-population 0.99 --rmsd-thresh 0.25 --report isostat.txt`。
- 担心断键或异构化：加 `--topology-reference input.xyz`。
- 表面/约束体系：用 `--subrmsd-atoms`，必要时再用 `--pca-exclude-atoms`。
- 扭转族群诊断：加 `--dihedral-pca 1-2-3-4 --kmeans 3 --report isostat.txt`；这只是报告辅助，不替代 CREST 的完整自动聚类。
- 高级别单点排序：阈值保持较紧；不要过早用 Boltzmann 权重删结构。

### 结果文件与阈值扫描

这些选项在 `cluster.xyz` 之外再写文件。它们只读取已完成的结果，不改变聚类，`--report` 和 stdout 表格的格式也保持不变。错误请求（例如指定了本次运行没有保留的簇）会在写任何文件之前失败。输出路径不能与输入或其他输出相同。

| 选项 | 默认值 | 含义 | 建议使用场景 |
| --- | --- | --- | --- |
| `--json <PATH>`, `--json-output <PATH>` | 无 | 写出簇、成员帧、能量、权重、阈值和来源信息；有扫描时也包含扫描结果。文件带 `schema_version`。 | 给脚本和 notebook 使用。 |
| `--tsv <PATH>`, `--tsv-output <PATH>` | 无 | 每个成员帧一行，开头用 `#` 行记录整次运行的信息。 | 给表格软件、`awk`，以及带 `comment="#"` 的 pandas 使用。 |
| `--html <PATH>`, `--html-output <PATH>` | 无 | 写出单文件报告，包含能量与布居图、簇表、3D 叠合和扫描结果，并自动开启扫描。 | 从服务器拷回后用任意浏览器打开。 |
| `--html-max-members <N>` | `24` | 3D 叠合中每个簇的成员结构数。按 RMSD 均匀选取，并包含最远的成员。 | 想细看松散的簇时调大；想减小文件时调小。 |
| `--sweep` | 关闭，`--html` 时开启 | 在阈值网格上统计簇数，并为每个阈值打印一行结论。 | 不确定哪个阈值真正起作用时使用。 |
| `--no-sweep` | 关闭 | 跳过扫描，包括 `--html` 自动开启的扫描。写在 `--sweep` 之后时优先。 | 超大构象集想快速出页面时使用。 |
| `--sweep-energy <LIST>` | `0.05,0.1,0.25,0.5,1` | 能量网格，单位 kcal/mol。本次运行的阈值总会加入网格。 | 想细看某个候选值附近时缩小范围。 |
| `--sweep-geom <LIST>`, `--sweep-geometry <LIST>` | `0.025,0.05,0.1,0.2,0.4` | 指纹网格，单位 Angstrom。`cregen` 模式不用这个阈值，指定时会报错。 | 用于 `fast` 模式。 |
| `--sweep-rmsd <LIST>` | `off,0.0625,0.125,0.25,0.5`；`cregen` 不含 `off` | RMSD 网格，单位 Angstrom。`off` 表示该点不做 RMSD 判断。 | 检查 RMSD 判断是否真的改变结果。 |
| `--sweep-output <PATH>` | 无 | 把每个网格点写成 TSV，`current` 列标出本次运行的阈值。 | 自己作图时使用。网格上限为 4096 点。 |
| `--extract-clusters <LIST>` | 关闭 | 把指定簇（1-based，例如 `1,3-5`）的代表结构和成员写成 XYZ。编号与 `cluster.xyz` 的 `cluster` 字段一致。 | 在外部查看器里比较结构。 |
| `--extract-output <PATH>` | `cluster-members.xyz` | `--extract-clusters` 的输出文件。 | 每次比较用一个文件。 |
| `--extract-align <on\|off>` | `on` | 把成员叠合到代表结构上。只用真旋转加平移，原子顺序和手性都不变。 | 需要原始坐标时关闭。 |

扫描计数与真实运行使用同一段判定代码，保留能量窗口和拓扑过滤，不计 `--top` 和布居过滤。平台区的含义是“这个阈值在这里已经不起作用了”。它指簇数相同，并不证明成员完全相同。

## `thermo`

`thermo` 执行第一版 Shermo-like 热化学计算。当前 engine 支持 `orca` 和
`gaussian`：读取频率任务的 `run.log`，按理想气体 RRHO 或 qRRHO 项计算，并把
`ZPE=`、`Ucorr=`、`Hcorr=`、`Gcorr=`、`U=`、`H=`、`G=`、`Gstdcorr=`、
`S=`、`T=`、`P=`、`standard_state=...`、频率计数诊断、`freq_scale=`、
`zpe_scale=`、`heat_scale=`、`entropy_scale=`、`cv_scale=`、`thermo_engine=...`
和 `thermo_model=...` 等标签写入 XYZ comment。选择 `--thermo-model qrrho`
时还会写入 qRRHO 参数。后续 `isostat --energy-key G` 就可以按自由能排序。

这是为了打通工作流的独立子集，不是完整 Shermo parity。解析范围在本项目中固
定为 ORCA/Gaussian；qRRHO 当前实现 Grimme-style 低频熵插值。
`--standard-state molar` 或 `--standard-state 0.1M` 这样的浓度标签可以把
1 atm 理想气体标准态修正到指定摩尔浓度的 `G`。完整 Shermo parity 和更广泛
外部验证仍留作后续工作。
`thermo combine` 是推荐生产路线里的组合 helper：Gaussian opt+freq 产生热校正
`Gcorr`，ORCA 高等级 single-point 产生电子能 `E`，然后组合写出最终
`G = E_ORCA + Gcorr_Gaussian`。`thermo import` 是单独的外部表格导入 helper，
适合 Shermo、GoodVibes 或用户脚本已经算好自由能/热校正数值的情况。它按表头
读取 CSV/TSV 列，默认按 XYZ frame 顺序对齐；也可以用 `--source-frame` 或
`--align-by <KEY>` 按 comment metadata 对齐。导入会保留原始电子能 `E=...`，
新增 `G=...` 等目标 key，并写入 `thermo_source=external-import`。
`thermo ensemble` 会从 multi-frame XYZ 读取 `G` 或指定 energy key，输出
Boltzmann population、加权平均能量，以及相对最低 frame 的构象自由能摘要。

```bash
sayukiclus thermo orca -i outputs/isomers.orca-freq.xyz -o outputs/isomers.free-energy.xyz
sayukiclus thermo orca --thermo-model qrrho --qrrho-cutoff 100 -i outputs/isomers.orca-freq.xyz -o outputs/isomers.qrrho.xyz
sayukiclus thermo orca --standard-state molar --concentration 1.0 -i outputs/isomers.orca-freq.xyz -o outputs/isomers.1m.xyz
sayukiclus thermo gaussian -i outputs/isomers.gaussian-freq.xyz --workdir .sayukiclus/gaussian-freq -o outputs/isomers.gaussian-free-energy.xyz
sayukiclus thermo combine -i outputs/isomers.orca-sp.xyz --corrections outputs/isomers.gaussian-free-energy.xyz -o outputs/isomers.final-free-energy.xyz --source-frame
sayukiclus thermo import -i isomers.xyz -o isomers.gibbs.xyz --table shermo.csv --energy-key G --source-frame
sayukiclus thermo ensemble -i outputs/isomers.final-free-energy.xyz --energy-key G --report outputs/ensemble.txt
sayukiclus shermo orca --config final-free-energy.toml --dry-run
```

| 选项 | 默认值 | 含义 | 建议使用场景 |
| --- | --- | --- | --- |
| 位置参数 engine | 生成配方默认为 `orca` | 频率日志 parser：`orca` 或 `gaussian`。 | Gaussian 频率日志使用 `gaussian`。 |
| `--config <PATH>` | 无 | 先加载 `[thermo]` 配置，再用 CLI 覆盖。 | 使用 `final-free-energy.toml` 配方。 |
| `-i`, `--input <PATH>` | `outputs/isomers.orca-freq.xyz` | 频率阶段得到的 XYZ。 | 通常来自 `recipe write orca-freq`；Gaussian 需要显式指定。 |
| `-o`, `--output <PATH>` | `outputs/isomers.free-energy.xyz` | 带热化学标签的 XYZ。 | 后续交给 `isostat --energy-key G`。 |
| `--workdir <PATH>` | `.sayukiclus/orca-freq` | 包含 `frame_000001/run.log` 等日志的工作根目录。 | 与频率阶段 workdir 一致。 |
| `--log-pattern <TEXT>` | 由 `--workdir` 派生 | 日志路径模板，支持 `{index}`、`{index:06}`、`{frame}` 或 `{source_index}`。 | 日志不在 SayukiClus frame 目录中时使用。 |
| `-T`, `--temperature <K>` | `298.15` | 热化学温度。 | 与目标标准态校正一致。 |
| `--pressure <ATM>` | `1.0` | 理想气体压力。 | 所有 frame 保持同一压力。 |
| `--standard-state <NAME>` | `gas` | 最终 `G` 的标准态：`gas`、`molar`，或 `0.1M` / `0.1mol/L` 这样的浓度标签。 | 从 1 atm 修正到指定浓度时使用 `molar` 或紧凑浓度写法。 |
| `--concentration <M>` | `1.0` | `--standard-state molar` 使用的摩尔浓度；设置该选项会自动选择 `molar`。 | 1 M 使用 `1.0`。 |
| `--thermo-model <NAME>` | `rrho` | 热化学模型：`rrho` 或 `qrrho`。 | 低频熵插值使用 `qrrho`。 |
| `--freq-scale <VALUE>` | `1.0` | 同时设置 ZPE、heat、entropy 和 CV scale。 | 方法/基组只需一个统一缩放因子时使用。 |
| `--zpe-scale <VALUE>` | `freq-scale` | ZPE 频率缩放因子；别名 `--sclZPE`、`--scl-zpe`。 | 复现 Shermo `sclZPE`。 |
| `--heat-scale <VALUE>` | `freq-scale` | `U(T)-U(0)` / `H(T)-H(0)` 振动热贡献缩放因子；别名 `--sclheat`、`--scl-heat`。 | 复现 Shermo `sclheat`。 |
| `--entropy-scale <VALUE>` | `freq-scale` | 振动熵缩放因子；别名 `--sclS`、`--scl-s`。 | 复现 Shermo `sclS`。 |
| `--cv-scale <VALUE>` | `freq-scale` | CV 缩放因子，仅记录 provenance，当前不计算 CV/CP；别名 `--sclCV`、`--scl-cv`。 | 记录 Shermo `sclCV` 设置。 |
| `--freq-floor <CM-1>` | `0` | 对低于阈值的正频率抬高后再计算振动项。 | Truhlar-style floor；使用 qRRHO 插值时通常保持 `0`。 |
| `--qrrho-cutoff <CM-1>` | `100` | qRRHO 低频熵插值阻尼阈值。 | 仅 `--thermo-model qrrho` 使用。 |
| `--qrrho-alpha <VALUE>` | `4` | qRRHO 阻尼指数。 | 除非复现实验协议，否则保持默认。 |
| `--symmetry <N>` | 读取每帧日志，读不到时为 `1` | 转动对称数。 | 设置后所有帧使用同一个值；`1` 表示忽略日志。取值和来源写入 `symmetry_number=` 与 `symmetry_source=`（`log`、`config` 或 `default`）。日志反映的是实际计算的几何，所以带微小数值不对称的 CREST 结构会保持 `1`，需要时请手动设置。 |
| `--dry-run` | false | 只打印计划写入，不读取输入 XYZ/频率日志或生成输出。 | 检查阶段路径和输出标签。 |
| `-q`, `--quiet` | false | 不打印每个 frame。 | 批处理脚本。 |

组合专用选项：

| 选项 | 默认值 | 含义 | 建议使用场景 |
| --- | --- | --- | --- |
| `thermo combine` | 不适用 | 组合 high-level single-point `E` 和 frequency `Gcorr`，写出最终 `G`。 | Gaussian opt+freq + ORCA SP 的推荐生产路线。 |
| `-i`, `--input <PATH>` | `outputs/isomers.orca-sp.xyz` | 高等级单点 XYZ，通常包含 `E=`。 | ORCA 高精度单点后使用。 |
| `--corrections <PATH>` | `outputs/isomers.gaussian-thermo.xyz` | 热化学校正 XYZ，通常包含 `Gcorr=`。 | Gaussian opt+freq 后运行 `thermo gaussian` 的输出。 |
| `-o`, `--output <PATH>` | `outputs/isomers.final-free-energy.xyz` | 写入组合 `G=` 的 XYZ。 | 后续交给 `isostat --energy-key G`。 |
| `--sp-energy-key <KEY>` | `E` | single-point 电子能 key。 | 大多数后端保持默认。 |
| `--correction-key <KEY>` | `Gcorr` | 热校正 key。 | 需要用 `Hcorr` 或外部校正时覆盖。 |
| `--output-key <KEY>` | `G` | 最终组合能量 key。 | 通常保持默认。 |
| `--sp-method-label <TEXT>` | 无 | single-point 项的方法标签，会写入 `thermo_sp_label`。 | 在生产模板里写 `E_ORCA(...)`。 |
| `--correction-method-label <TEXT>` | 无 | 频率热校正项的方法标签，会写入 `thermo_correction_label`。 | 在生产模板里写 `Gcorr_Gaussian(...)`。 |
| `--align-by <KEY>` | 按顺序 | 按两边 XYZ comment metadata 中的 key 对齐，而不是按 frame 顺序。 | SP 和频率校正文件被筛选或重排时使用。 |
| `--source-frame` | false | `--align-by source_frame` 的快捷方式。 | SayukiClus `run` 输出和回收/筛选后的常用对齐方式。 |

Ensemble 专用选项：

| 选项 | 默认值 | 含义 | 建议使用场景 |
| --- | --- | --- | --- |
| `thermo ensemble` | 不适用 | 从已有 XYZ 计算 Boltzmann 权重和 ensemble 摘要。 | `thermo combine`、`thermo import` 或任何写出 `G=` 的路线后使用。 |
| `-i`, `--input <PATH>` | `isomers.xyz` | 带目标 energy key 的 multi-frame XYZ。 | 生产路线通常是 `outputs/isomers.final-free-energy.xyz`。 |
| `--energy-key <KEY>` | `G` | 用于 Boltzmann 权重的 comment key。 | Gibbs/free-energy ensemble 用 `G`，只看电子能时可用 `E`。 |
| `-T`, `--temperature <K>` | `298.15` | Boltzmann 温度。 | 与热化学或 `isostat` 温度保持一致。 |
| `--report <PATH>` | stdout | 文本报告路径。 | 生产项目中建议写 `outputs/ensemble.txt`。 |

导入专用选项：

| 选项 | 默认值 | 含义 | 建议使用场景 |
| --- | --- | --- | --- |
| `thermo import` | 不适用 | 导入外部 CSV/TSV 表，而不是解析频率日志。 | Shermo、GoodVibes 或脚本已经输出自由能表格时使用。 |
| `--table <PATH>` | 必填 | 带表头的 CSV/TSV，表头需包含 `--energy-key`。 | 默认按数据行顺序对齐 XYZ frame。 |
| `--energy-key <KEY>` | `G` | 要读取的表格列名，也是写入 XYZ comment 的 key。 | 使用 `G`、`H` 或其他新 key；拒绝 `E`/`Energy` 以免覆盖电子能。 |
| `--align-by <KEY>` | 按顺序 | 按表格列和 XYZ comment metadata 中的同名 key 对齐；`source_frame` 会接受表格列 `source_frame`、`source_index`、`frame` 或 `index`。 | 表格是全集而当前 XYZ 是筛选子集时使用。 |
| `--source-frame` | false | `--align-by source_frame` 的快捷方式。 | Shermo/脚本表格保留原始 frame 编号时使用。 |

## `run`

`run` 把 multi-frame XYZ 拆成 frame 目录，在每个目录执行命令或 backend preset，
最后收集结果到 `isomers.xyz`。

```bash
sayukiclus run -i traj.xyz -o isomers.xyz --backend xtb --jobs 8
```

### 核心选项

多数用户应通过 `[run]` 和后端配置段设置这些值；CLI 形式主要用于一次性覆盖或
先跑 `--first 1 --dry-run`。

| 选项 | 默认值 | 含义 | 建议使用场景 |
| --- | --- | --- | --- |
| `--config <PATH>` | 无 | 先加载配置，再用 CLI 覆盖。 | 把 backend 默认参数写入 `sayuki.toml`。 |
| `-i`, `--input <PATH>` | `traj.xyz` | 输入 multi-frame XYZ。 | 优化候选构象集合时使用。 |
| `-o`, `--output <PATH>` | `isomers.xyz` | 收集后的 multi-frame XYZ。 | 预优化、正式优化、单点可用不同文件名。 |
| `--dry-run` | false | 只打印计划命令，不执行。 | 新后端或上服务器前强烈建议先跑。 |
| `--command <COMMAND>` | `--backend generic` 时必填 | 在每个 frame 目录执行的 shell 命令。 | 暂不支持的外部程序或手写 wrapper。 |
| `--backend <NAME>` | `generic` | `generic`, `xtb`, `orca`, `gaussian`, `mopac`, `ase`, `openbabel`；别名包括 `g16`, `g09`, `obabel`。 | 有 preset 时优先用 preset，因为会自动设置 result 和能量 regex。 |
| `--charge <N>` | frame comment 或 `0` | 覆盖所有 frame 的电荷。 | XYZ comment 没有电荷时使用。 |
| `--multiplicity <N>`, `--mult` | frame comment 或 `1` | 覆盖自旋多重度。 | 自由基、离子、过渡金属体系常需要。 |
| `--uhf <N>` | `multiplicity - 1` | 覆盖未成对电子数。 | xTB/CREST 的 UHF 计数和 multiplicity 约定不同，必要时单独给。 |
| `--result-xyz <PATH>` | generic 为 `input.xyz`；preset 可覆盖 | 每个 frame 目录中产生的结果 XYZ。 | generic 命令通常需要显式指定。 |
| `--workdir <PATH>` | `.sayukiclus/run-*` | frame 工作根目录。 | 配合 `--resume` 使用固定目录。 |
| `--first <N>` | 全部 | 只处理前 `N` 个帧。 | 后端 smoke test。 |
| `--frames <LIST>` | 全部 | 只处理指定的一基帧编号和范围，例如 `1,5,9-12`。 | 回炉 `inspect --failed` 报告的失败帧。 |
| `--append` | false | 把本次成功的新帧追加到已有输出 XYZ。 | 将回炉结果合并进已有 `isomers.xyz`。 |
| `--jobs <N>` | `1` | 本地并行帧数，或池模式里同一个调度器分配内的帧 worker 数，必须为正。 | 本机/单节点测试；调度器池模式中表示同时运行多少帧。 |
| `--scheduler <NAME>` | `local` | 帧执行层：`local`, `slurm`, `pbs`。 | 上服务器时用 `slurm` 或 `pbs` 生成调度器任务。 |
| `--scheduler-mode <MODE>`, `--scheduler-strategy` | `array` | 调度器执行模式：数组模式（`array`）或池模式（`pool`）。 | 整个阶段只想提交一个 Slurm/PBS 任务时用池模式。 |
| `--scheduler-submit` | false | 准备脚本后立即调用 `sbatch`/`qsub`。 | 确认 dry-run 和脚本后再用。 |
| `--scheduler-collect` | false | 从已完成 Slurm/PBS 帧目录收集输出。 | 调度器任务结束后生成 `isomers.xyz`。 |
| `--scheduler-array-throttle <N>`, `--array-throttle` | 关闭 | 限制 Slurm/PBS 数组任务的同时运行数量；池模式会忽略它。 | 数组模式中防止一次性占满队列或许可证。 |
| `--scheduler-queue <NAME>`, `--scheduler-partition` | 无 | Slurm partition 或 PBS queue。 | 按服务器队列设置。 |
| `--scheduler-account <NAME>` | 无 | Slurm account 或 PBS project/account。 | 需要项目账号的集群。 |
| `--scheduler-time <TIME>` | 无 | 单个调度器任务或池分配的运行时间。 | 例如 `02:00:00`。 |
| `--scheduler-mem <SIZE>` | 无 | 单个调度器任务或池分配的内存。 | 例如 `8G`。 |
| `--scheduler-cpus-per-task <N>`, `--cpus-per-task` | 后端并行数 | 每个帧任务使用的 CPU 数；池模式生成的总申请为 `jobs * cpus_per_task`。 | 不能小于 `--xtb-parallel`、`--gaussian-nprocshared` 或 `--orca-pal`。 |
| `--scheduler-nodes <N>` | 无 | 单个调度器任务或池分配的节点数。 | 多节点任务或站点要求。 |
| `--scheduler-prelude <TEXT>` | 空 | worker 前执行的 shell 片段。 | `module load xtb`、激活环境等。 |
| `--scheduler-job-name <NAME>` | `sayukiclus` | Slurm/PBS job name。 | 区分不同阶段。 |
| `--scheduler-bin <COMMAND>` | 当前可执行文件 | 调度器 worker 内调用的 SayukiClus 可执行文件。 | release binary 路径和登录/计算节点路径不一致时设置。 |
| `--resume` | false | 复用 `--workdir` 中已成功的 frame。 | 中断后继续，不重复成功 frame。 |
| `--energy-regex <REGEX>` | 由 backend preset 决定 | 从 `run.log` 抽取能量，第一个捕获组为能量值。 | 非标准日志、激发态、热化学、ONIOM 等需要自定义。 |
| `--energy-unit <UNIT>` | generic 为 `hartree`；preset 可覆盖 | 捕获能量单位：`hartree`, `kcal/mol`, `kj/mol`, `ev`。 | 自定义 regex 捕获的不是 Hartree 时必须设。 |
| `-q`, `--quiet` | false | 不打印状态输出。 | 批处理脚本。 |

通用命令和 preset 可用占位符：

| 占位符 | 展开为 |
| --- | --- |
| `{input}` | `input.xyz` |
| `{output}` | 配置的结果文件名 |
| `{index}`, `{frame}` | 从 1 开始的 frame 编号 |
| `{workdir}` | frame 目录路径 |
| `{charge}` | 解析后的电荷 |
| `{multiplicity}`, `{mult}` | 解析后的多重度 |
| `{uhf}` | 解析后的 UHF 数 |

Slurm/PBS 默认数组模式：

```bash
sayukiclus run --config sayuki.toml --scheduler slurm --dry-run
sayukiclus run --config sayuki.toml --scheduler slurm --scheduler-submit
sayukiclus run --config sayuki.toml --scheduler slurm --scheduler-collect --workdir .sayukiclus/xtb-prod
```

数组模式（`array`）会为每个帧生成一个调度器数组任务；每个数组任务调用隐藏命
令 `sayukiclus run-worker --frame-dir ...`。不要手写包含化学后端逻辑的
Slurm/PBS 脚本，除非是在调试 SayukiClus 本身。

池模式（`pool`）让整个阶段只提交一个调度器任务：

```bash
sayukiclus run --config sayuki.toml --scheduler slurm --scheduler-mode pool --dry-run
sayukiclus run --config sayuki.toml --scheduler slurm --scheduler-mode pool --scheduler-submit
sayukiclus status gaussian-optfreq
sayukiclus stop gaussian-optfreq --frame 12
sayukiclus collect gaussian-optfreq
```

池模式生成的 Slurm/PBS 脚本会一次申请 `jobs * scheduler_cpus_per_task` 个 CPU，
然后运行 `sayukiclus run-pool`。池监督器最多同时启动 `jobs` 个帧 worker。共享
集群上的真实核心隔离由 Slurm/PBS 的控制组或 CPU 集合负责；SayukiClus 不在用
户态抢占或锁定物理核心。它负责控制自己在分配内启动多少后端进程，避免超过已
申请的 CPU。

停止帧使用标记文件。`stop` 会在选定帧目录写入 `cancel` 文件；正在运行的后端
按低频共享文件系统检查来响应，环境变量 `SAYUKICLUS_CANCEL_POLL_SECONDS` 可调
整间隔，默认 30 秒。这样能停止卡住的帧，又不会频繁读写网络存储。尚未开始的
帧会在 worker 打开它时立即取消。

并行/锁核规则：

- xTB：`--xtb-parallel` 同时用于 scheduler CPU 推断和 OMP/MKL/OpenBLAS 线程环境。
- Gaussian：`--gaussian-nprocshared` 同时用于 scheduler CPU 推断和 OMP/MKL/OpenBLAS 线程环境。
- ORCA：`--orca-pal` 用于 scheduler CPU 推断；OMP/MKL/OpenBLAS 默认设为 `1`，
  避免每个 `%pal` rank 额外开线程。
- 显式 `--scheduler-cpus-per-task` 小于后端并行数时会报错。
- 池模式中总 CPU 申请数是 `jobs * scheduler_cpus_per_task`；`jobs` 表示同时
  运行的帧数，不是该阶段的总帧数。

### xTB 选项

xTB preset 构造 `xtb input.xyz --opt ...`，收集 `xtbopt.xyz`，提取 Hartree 单
位的 `TOTAL ENERGY`。

多数用户应通过 `[xtb]` 设置这些值；CLI 形式适合临时测试 GFN、并行数或收敛参
数。

| 选项 | 默认值 | 含义 | 建议使用场景 |
| --- | --- | --- | --- |
| `--xtb-bin <COMMAND>` | `xtb` | xTB 可执行程序。 | 服务器上可设为 module wrapper 或绝对路径。 |
| `--xtb-method <NAME>` | 无 | 选择 xTB method override；当前为 `gxtb`。 | 要求 g-xTB-enabled xTB binary；仅气相，并与 `--xtb-gfn` 和结构化溶剂设置冲突。 |
| `--xtb-gfn <N>` | 无 | 传给 `--gfn N`。 | 常规有机构象常用 `2`；重元素可按经验选择。 |
| `--xtb-opt-level <LEVEL>`, `--xtb-opt` | xTB 内部默认 | 传给 `--opt <LEVEL>`；不设置时 SayukiClus 不传该 flag。 | 预筛可 `loose`，正式聚类前建议 `tight`/`vtight`。 |
| `--xtb-acc <REAL>` | xTB 内部默认 | 传给 `-a`；不设置时 SayukiClus 不传该 flag，数值越小越严格。 | SCF 噪声影响排序时收紧。 |
| `--xtb-etemp <REAL>` | xTB 内部默认 | 传给 `--etemp`；不设置时 SayukiClus 不传该 flag。 | 电子收敛困难时尝试。 |
| `--xtb-cycles <N>` | xTB 内部默认 | 传给 `--cycles`；不设置时 SayukiClus 不传该 flag。 | 难优化体系增加步数。 |
| `--xtb-parallel <N>` | xTB 内部默认 | 传给 `-P`；不设置时 SayukiClus 不传该 flag。 | 注意总核数约为 `jobs * xtb_parallel`。 |
| `--xtb-solvent <NAME>` | 无 | 隐式溶剂名称。 | 构象能量明显受溶剂影响时使用。 |
| `--xtb-solvent-model <MODEL>` | 设置 solvent 时为 `alpb` | 溶剂模型，可选值：`alpb`、`gbsa`；要求同时设置 `--xtb-solvent`。 | 一般保留 `alpb`，需要兼容时用 `gbsa`。 |
| `--xtb-solvent-reference <REF>` | 无 | 额外 solvation reference token，要求 solvent。 | 例如 `bar1M`。 |
| `--xtb-input <PATH>` | 无 | 传给 xTB `--input`，会转成绝对路径。 | xcontrol、约束和高级 xTB block。 |
| `--xtb-namespace <NAME>` | 无 | 传给 `--namespace`。 | 特殊 xTB 流程避免文件冲突。 |
| `--xtb-strict` | false | 传给 `--strict`。 | 把 xTB warning 变成失败。 |
| `--xtb-copy-input` | false | 传给 `--copy`。 | 把 xcontrol 复制进每个 run。 |
| `--xtb-no-restart` | false | 传给 `--norestart`。 | 避免旧 restart 影响。 |
| `--xtb-args <ARGS>` | 空 | 最后追加原始 xTB 参数。 | 当前未建模选项的逃生口。 |

使用 `--xtb-method gxtb` 时，普通闭壳层不会传 `--uhf`，因为上游 g-xTB 把
`--uhf 0` 也解释为 unrestricted。显式写 `--uhf 0` 则保留强制 unrestricted 的
含义。成功收集的 XYZ comment 会记录 `method=gxtb`，resume 也要求完整命令完全
一致。

### ORCA 选项

ORCA preset 写 `orca.inp`，执行 `orca orca.inp`，收集 `orca.xyz`，提取
`FINAL SINGLE POINT ENERGY`。

多数用户应通过 `[orca]` 设置这些值；CLI 形式适合临时试 route、pal 或 wrapper
路径。

| 选项 | 默认值 | 含义 | 建议使用场景 |
| --- | --- | --- | --- |
| `--orca-bin <COMMAND>` | `orca` | ORCA 可执行程序。 | 服务器上常设为完整 ORCA 路径或 wrapper。 |
| `--orca-keywords <TEXT>`, `--orca-simple-input` | `B97-3c Opt XYZFILE` | `!` 后的 simple input；缺少 `XYZFILE` 时自动补。 | 写方法、基组、Opt/SP、XYZFILE 相关选项。 |
| `--orca-blocks <TEXT>` | 空 | 坐标前额外 ORCA blocks。 | 添加 `%scf`、`%mdci`、`%cpcm`、约束、内存等。 |
| `--orca-pal <N>` | 无 | 写 `%pal nprocs N end`，必须为正。 | 和 `--jobs` 协调，避免超核。 |
| `--orca-input-name <PATH>`, `--orca-input-file` | `orca.inp` | frame 内生成输入文件名。 | 一般保持默认。 |

如果 ORCA 任务成功退出但没有写出 `orca.xyz`，SayukiClus 会把输入几何作为
ORCA fallback 结果写出，并继续记录解析到的 `FINAL SINGLE POINT ENERGY`。

### Gaussian 选项

Gaussian preset 写 `gaussian.gjf`，执行 `g16 < gaussian.gjf`，提取常见 SCF、
MPn、CCSD(T)、TD-HF/TD-DFT 能量，并从最后一个 orientation block 恢复坐标。
日志含 `Error termination` 时 frame 失败。若日志成功但没有可解析优化坐标，则
把输入几何作为 single-point fallback 写出。

多数用户应通过 `[gaussian]` 设置这些值；CLI 形式适合临时改 route、资源或 chk
策略。

| 选项 | 默认值 | 含义 | 建议使用场景 |
| --- | --- | --- | --- |
| `--gaussian-bin <COMMAND>` | `g16` | Gaussian 可执行程序；`g16`/`g09` 也可作为 backend 别名。 | 设为集群 wrapper 或版本命令。 |
| `--gaussian-route <TEXT>`, `--gaussian-keywords` | `#P B3LYP/6-31G(d) Opt` | route section，开头 `#` 可省略。 | MP2、后 HF、TDDFT、频率、单点都写在这里。 |
| `--gaussian-input-name <PATH>`, `--gaussian-input-file` | `gaussian.gjf` | frame 内生成输入文件名。 | wrapper 要求固定名时改。 |
| `--gaussian-title <TEXT>` | `SayukiClus frame` | title section。 | 方便追踪 batch job。 |
| `--gaussian-link0 <TEXT>` | 空 | 额外 Link 0 行。 | `%OldChk`、`%RWF`、`%NoSave`、站点特殊设置。 |
| `--gaussian-extra-section <TEXT>`, `--gaussian-extra-sections` | 空 | 坐标后的额外 section。 | ModRedundant 约束、基组/ECP、扫描定义。 |
| `--gaussian-mem <SIZE>` | 无 | 写 `%Mem=SIZE`。 | 按队列分配设置，例如 `8GB`。 |
| `--gaussian-nprocshared <N>`, `--gaussian-nproc`, `--gaussian-parallel` | 无 | 生成输入时写 `%NProcShared=N`；模板里可写 `%NProc` 或 `%NProcShared`，必须为正。 | 与 `--jobs` 和调度核数协调。 |
| `--gaussian-chk <PATH>` | `gaussian.chk` | 写 `%Chk=PATH`。 | 需要重启、频率、轨道分析时保留 chk。 |
| `--gaussian-no-chk` | false | 不写 `%Chk`。 | scratch 策略不允许保留 chk 时使用。 |

Gaussian 建议：

- MP2 优化：`--gaussian-route "MP2/6-31G(d) Opt"`，通常保留 `--gaussian-chk`。
- TDDFT 单点：route 写 TDDFT；如果需要特定激发态能量，用 `--energy-regex` 指定。
- 优化失败：用 `sayukiclus failed <stage>` 找到帧编号，再用
  `sayukiclus log <stage> <frame>` 查看后端日志；也可以继续使用低层
  `inspect --failed`。

### MOPAC 选项

MOPAC preset 写 `mopac.mop`，执行 MOPAC，把 `.out` 和 `.arc` 合入 `run.log`，
收集 `mopac.xyz`。SayukiClus MOPAC adapter 会把 `FINAL HEAT OF FORMATION`
按 kcal/mol 解析。

多数用户应通过 `[mopac]` 设置这些值；CLI 形式适合临时改关键字或可执行程序。

| 选项 | 默认值 | 含义 | 建议使用场景 |
| --- | --- | --- | --- |
| `--mopac-bin <COMMAND>` | `mopac` | MOPAC 可执行程序。 | 服务器 wrapper 或绝对路径。 |
| `--mopac-keywords <TEXT>` | `PM7` | MOPAC keyword line。 | 加 `PRECISE`、溶剂、电荷/自旋、方法等。 |
| `--mopac-input-name <PATH>`, `--mopac-input-file` | `mopac.mop` | frame 内生成输入文件名。 | 一般保持默认。 |
| `--mopac-title <TEXT>` | `SayukiClus frame` | 第一行 comment。 | 方便追踪日志。 |
| `--mopac-extra-lines <TEXT>`, `--mopac-extra-section` | 空 | 坐标后的额外 MOPAC 行。 | 写额外 section。 |

### ASE Bridge 选项

`run --backend ase` 用用户脚本逐帧优化或单点。脚本会复制进每个 frame 目录。

多数用户应通过 `[ase]` 设置这些值；CLI 形式适合临时换 Python 环境、脚本或能
量解析规则。

| 选项 | 默认值 | 含义 | 建议使用场景 |
| --- | --- | --- | --- |
| `--ase-python <COMMAND>`, `--ase-python-bin` | `python3` | 运行脚本的 Python/shell 命令。 | 服务器上用 virtualenv/Conda Python。 |
| `--ase-script <PATH>`, `--ase-runner`, `--ase-bridge` | 必填 | 用户 ASE bridge 脚本。 | MLFF、自定义 calculator、约束或 calculator chain。 |
| `--ase-result <PATH>`, `--ase-result-xyz` | `ase.xyz` | 脚本写出的结果 XYZ。 | 必须和脚本实际输出一致。 |
| `--ase-energy-regex <REGEX>` | `ASE_ENERGY=...` 或 `ASE_ENERGY: ...` | 从 `run.log` 抽取能量。 | 脚本日志使用其他标签时覆盖。 |
| `--ase-energy-unit <UNIT>` | `ev` | ASE 能量单位，除非全局 `--energy-unit` 覆盖。 | ASE calculator 通常是 eV。 |

传给 ASE run 脚本的环境变量：

| 变量 | 含义 |
| --- | --- |
| `SAYUKICLUS_INPUT` | 输入 XYZ，通常是 `input.xyz`。 |
| `SAYUKICLUS_OUTPUT` | 预期输出 XYZ。 |
| `SAYUKICLUS_CHARGE` | 解析后的电荷。 |
| `SAYUKICLUS_MULTIPLICITY` | 解析后的多重度。 |
| `SAYUKICLUS_UHF` | 解析后的 UHF 数。 |
| `SAYUKICLUS_FRAME_INDEX` | 从 1 开始的 frame 编号。 |

### MAPLE 选项

MAPLE preset 会写 `maple.inp`、执行 MAPLE CLI、把 `Energy:` 按 Hartree 解
析，优化任务收集 `maple_opt.xyz`，单点任务则把输入几何作为 fallback 写出。
频率任务也会把输入几何作为 fallback 写出。TS、IRC、NEB 和 PES scan 不支持
也不规划。多数用户应通过 `[maple]` 设置这些值；CLI 形式适合临时
改 wrapper、model/device 或做小 smoke。

| 选项 | 默认值 | 含义 | 建议使用场景 |
| --- | --- | --- | --- |
| `--maple-bin <COMMAND>` | `maple` | MAPLE 可执行程序或 wrapper 命令。 | 服务器上设为 module wrapper 或完整路径。 |
| `--maple-input-name <PATH>`, `--maple-input-file` | `maple.inp` | frame 内生成的 MAPLE 输入文件名。 | 一般保持默认，除非 wrapper 要求固定名称。 |
| `--maple-model <NAME>` | `ani2x` | 写入 MAPLE 输入的 `#model` header。 | 按元素范围选择 MAPLE 支持的模型。 |
| `--maple-task <TASK>` | `opt` | MAPLE task header；接受 `sp`、`opt`、`freq`；其他 MAPLE 任务不支持。 | 优化清理用 `opt`，单点 MLFF 能量用 `sp`，频率检查几何交接用 `freq`。 |
| `--maple-device <DEVICE>` | 无 | 可选 `#device` header，例如 `cpu` 或 `gpu0`。 | 共享服务器上建议显式写清。 |
| `--maple-opt-method <M>`, `--maple-method` | MAPLE 默认 | 优化 `method` 参数。 | 想固定路线时写 `lbfgs` 等 MAPLE 方法。 |
| `--maple-opt-level <L>`, `--maple-level` | MAPLE 默认 | 优化收敛 `level` 参数。 | 按需求设置 `tight`、`medium` 等 MAPLE level。 |
| `--maple-opt-max-iter <N>`, `--maple-max-iter`, `--maple-cycles` | MAPLE 默认 | 优化 `max_iter` 参数，必须为正。 | 限制 smoke 或困难优化的迭代数。 |
| `--maple-args <ARGS>` | 空 | 输入文件名后追加的原始 MAPLE CLI 参数。 | MAPLE 新增但 SayukiClus 尚未建模的选项。 |

### Open Babel 选项

Open Babel preset 用于格式转换、加/删氢、3D 坐标生成和力场预优化。它不设置默
认能量 regex。

多数用户应通过 `[openbabel]` 设置这些值；CLI 形式适合临时调整力场预处理。

| 选项 | 默认值 | 含义 | 建议使用场景 |
| --- | --- | --- | --- |
| `--obabel-bin <COMMAND>`, `--openbabel-bin` | `obabel` | Open Babel 可执行程序。 | 服务器 wrapper 或绝对路径。 |
| `--obabel-gen3d`, `--openbabel-gen3d` | false | 传 `--gen3d`。 | 从稀疏输入生成初始 3D。 |
| `--obabel-add-hydrogens`, `--openbabel-add-hydrogens` | false | 传 `-h`，不能和 delete hydrogens 同用。 | 力场预优化前加氢。 |
| `--obabel-delete-hydrogens`, `--openbabel-delete-hydrogens` | false | 传 `-d`，不能和 add hydrogens 同用。 | 只比较重原子时删氢。 |
| `--obabel-minimize`, `--openbabel-minimize` | false | 传 `--minimize`。 | 便宜的预优化。 |
| `--obabel-ff <NAME>`, `--obabel-forcefield`, `--openbabel-ff` | 无 | 力场名称。 | 常见 `MMFF94` 或 `UFF`。 |
| `--obabel-steps <N>`, `--openbabel-steps` | Open Babel 内部默认 | 优化步数；不设置时 SayukiClus 不传该 flag。必须为正。 | 粗糙初始结构可增加。 |
| `--obabel-crit <VALUE>`, `--openbabel-crit` | Open Babel 内部默认 | 收敛阈值；不设置时 SayukiClus 不传该 flag。 | 想让预优化更一致时调。 |
| `--obabel-sd`, `--openbabel-sd` | false | 使用 steepest descent。 | 很粗糙结构可先用。 |
| `--obabel-newton`, `--openbabel-newton` | false | 使用 Newton2Num。 | SD 卡住时尝试。 |
| `--obabel-log`, `--openbabel-log` | false | 打印优化日志。 | 排查失败时开启。 |
| `--obabel-args <ARGS>`, `--openbabel-args` | 空 | 最后追加原始 Open Babel 参数。 | 当前未建模选项的逃生口。 |

## `sample`

`sample` 在一个采样工作目录中运行采样命令，并收集 multi-frame XYZ。

```bash
sayukiclus sample -i input.xyz -o sampled.xyz --engine crest
```

多数用户应通过 `[sample]`、`[crest]` 或 `[ase_sample]` 配置这些值；CLI 形式
适合 dry-run、服务器 smoke test 或临时采样参数。

| 选项 | 默认值 | 含义 | 建议使用场景 |
| --- | --- | --- | --- |
| `--config <PATH>` | 无 | 先加载配置，再用 CLI 覆盖。 | 保存 CREST 或 ASE 采样默认值。 |
| `-i`, `--input <PATH>` | `input.xyz` | 起始结构；接受 `.xyz`、`.gjf` 和内联 ORCA `.inp`，随后在采样 workdir 中写成规范 `input.xyz`。 | 单个起始结构采样。 |
| `-o`, `--output <PATH>` | `sampled.xyz` | 收集后的采样集合。 | 后续交给 `isostat`。 |
| `--engine <ENGINE>` | `crest` | 采样引擎；可选值：`crest`、`ase-md`；ASE 别名包括 `ase`, `ase-sample`, `ase-sampling`。 | CREST 做成熟 iMTD-GC 风格采样；ASE-MD 做自定义 MLFF/MD。 |
| `--sample-stride <N>`, `--trajectory-stride`, `--stride` | `1` | 保留第一帧，然后每 N 帧保留一帧。 | MD 轨迹很密时，进入 `isostat` 前先抽帧。 |
| `--crest-bin <COMMAND>` | `crest` | CREST 可执行程序或命令前缀。 | module wrapper 或绝对路径。 |
| `--crest-input <PATH>` | 无 | 复制 CREST 3 TOML input 到 sample workdir。 | 使用结构化 CREST v3/v4 input。 |
| `--crest-cinp <PATH>` | 无 | 复制 CREST xTB constraint input 到 sample workdir。 | 约束要贯穿 CREST 内部 xTB 阶段时使用。 |
| `--crest-fix-atoms <LIST>` | 关闭 | 在 CREST `--cinp` 文件中生成 `$fix` atoms block。 | 需要 CREST 内部 xTB 阶段精确固定原子时使用。 |
| `--crest-constrain-atoms <LIST>` | 关闭 | 在 CREST `--cinp` 文件中生成 `$constrain` atoms block。 | 使用较柔和的成对 harmonic 约束。 |
| `--crest-force-constant <F>` | xTB 默认 | 生成 `$constrain` block 的 force constant。 | 调整约束强弱；需要同时设置 `--crest-constrain-atoms`。 |
| `--crest-wall <auto|BOHR>` | 关闭 | 生成球形 `$wall` potential；数值半径单位为 Bohr，与 xTB input 一致。 | CREST 动力学中限制弱结合复合物解离。 |
| `--crest-wall-atoms <LIST|all>` | `all` | 生成 wall 使用的原子选择。 | 只有明确 cavity 目标时才用子集。 |
| `--crest-wall-potential <NAME>` | `logfermi` | 写入 `$wall` 的 potential 名称。 | `logfermi` 是实用默认值。 |
| `--crest-cma` | false | 追加 `$cma`，让结构围绕原点移动/取向后再评估 wall。 | xTB wall potential 以原点为中心时很有用。 |
| `--crest-runtype <TYPE>` | CREST 内部默认 | 可选值：`v3`, `v4`, `nci`, `entropy`, `screen`, `mdopt`；不设置时 SayukiClus 不传该 flag。 | 显式选择 CREST workflow。 |
| `--crest-mtd-routes <N>`, `--crest-routes` | 无 | 设置 CREST MTD route 数；SayukiClus 会传 `-nmtd <N>`，并与 `--threads`/`threads_per_route` 校验。 | 需要 12 条 MTD route 这类布局时使用。 |
| `--crest-threads-per-route <N>`, `--crest-cores-per-route`, `--crest-cpus-per-route` | 无 | 期望每条 MTD route 的线程数；与 route 数一起可推导总 `-T`，但实际线程分配仍由 CREST 内部决定。 | 例如 12 条 route、每条 8 线程，对应总 `-T 96`。 |
| `--crest-args <ARGS>` | 空 | 最后追加原始 CREST 参数。 | 当前未建模 CREST 选项。 |
| `--ase-python <COMMAND>` | `python3` | `--engine ase-md` 使用的 Python/shell 命令。 | virtualenv、Conda 或 MLFF 环境。 |
| `--ase-script <PATH>` | ase-md 必填 | 用户 ASE 采样脚本，会复制到 workdir。 | MD、随机扰动、MLFF、启发式构象生成。 |
| `--ase-output <PATH>`, `--ase-sample-output`, `--ase-sampled-output` | `ase_sampled.xyz` | ASE 脚本在 workdir 中写出的文件。 | 必须和脚本一致。 |
| `--ase-args <ARGS>` | 空 | 追加在 ASE 脚本后的原始参数。 | 传温度、步数、随机种子、模型路径等。 |
| `--ase-temperature <K>`, `--ase-temperature-k` | 无 | ASE-MD 温度 metadata 和环境变量。 | 在输出注释/report 中保留采样条件。 |
| `--ase-timestep <FS>`, `--ase-timestep-fs` | 无 | ASE-MD timestep metadata 和环境变量。 | 记录 MD 积分步长。 |
| `--ase-friction <VALUE>` | 无 | ASE-MD friction metadata 和环境变量。 | 记录 Langevin 或 thermostat 阻尼。 |
| `--ase-model <TEXT>` | 无 | ASE-MD 模型/calculator 标签。 | 记录 MLFF 模型或 calculator 类型。 |
| `--ase-seed <N>` | 无 | ASE-MD 随机种子 metadata 和环境变量。 | 保持脚本采样可复现。 |
| `--ase-device <TEXT>` | 无 | ASE-MD device 标签。 | 记录 `cpu`, `cuda`, `mps` 或站点自定义设备字符串。 |
| `--threads <N>`, `-T <N>` | 无 | 传给采样引擎的线程数，提供时必须为正。 | 与服务器资源一致。 |
| `--charge <N>` | CREST 不设置则不传；ASE-MD 为 `0` | 分子电荷。 | 带电体系需要。 |
| `--uhf <N>` | CREST 不设置则不传；ASE-MD 为 `0` | 未成对电子数。 | 开壳层体系需要。 |
| `--collect <MODE>` | `conformers` | `conformers`, `rotamers`, `both`。ASE-MD 目前只支持 `conformers`。 | CREST rotamer 对后续分析重要时用 `both`。 |
| `--conformers-output <PATH>` | 自动派生 | 单独写 conformers。 | 想保留 CREST conformer/rotamer 分流。 |
| `--rotamers-output <PATH>` | 自动派生 | 单独写 rotamers。 | 保留 CREST rotamer 输出。 |
| `--workdir <PATH>` | `.sayukiclus/sample-*` | 采样工作目录。 | 长 CREST job 配合 `--resume`。 |
| `--dry-run` | false | 打印计划采样命令。 | 正式跑 CREST/ASE 前建议先用。 |
| `--resume` | false | 复用 workdir 中已有的采样输出。 | 中断后继续。 |
| `--keepdir` | false | 给 CREST 传 `--keepdir`。 | 调试 CREST 内部目录。 |
| `-q`, `--quiet` | false | 不打印状态输出。 | 批处理脚本。 |

`mtd_routes` 和 `threads_per_route` 也可写在 `[crest]` 里。SayukiClus 会把
`mtd_routes` 作为 CREST `-nmtd` 传入，校验乘积、推导总 `-T`，并在命令前暴露
`SAYUKICLUS_CREST_MTD_ROUTES`、`SAYUKICLUS_CREST_THREADS_PER_ROUTE` 和
`SAYUKICLUS_CREST_TOTAL_THREADS`。CREST 没有独立的每条 MTD 线程数参数，所以
`threads_per_route` 是总线程预算推导，不是严格 route 绑核。

ASE-MD sample 脚本会收到：

| 变量 | 含义 |
| --- | --- |
| `SAYUKICLUS_ENGINE` | `ase-md`。 |
| `SAYUKICLUS_INPUT` | 输入 XYZ，通常是 `input.xyz`。 |
| `SAYUKICLUS_OUTPUT` | 预期输出 XYZ，通常是 `ase_sampled.xyz`。 |
| `SAYUKICLUS_CHARGE` | ASE-MD 解析后的电荷；fallback 为 `0`。 |
| `SAYUKICLUS_UHF` | ASE-MD 解析后的 UHF 数；fallback 为 `0`。 |
| `SAYUKICLUS_THREADS` | 只有设置 `--threads` 时存在。 |
| `SAYUKICLUS_TEMPERATURE_K` | 设置 `--ase-temperature` 时存在；六位小数 K 值。 |
| `SAYUKICLUS_TIMESTEP_FS` | 设置 `--ase-timestep` 时存在；六位小数 fs 值。 |
| `SAYUKICLUS_FRICTION` | 设置 `--ase-friction` 时存在。 |
| `SAYUKICLUS_MODEL` | 设置 `--ase-model` 时存在。 |
| `SAYUKICLUS_SEED` | 设置 `--ase-seed` 时存在。 |
| `SAYUKICLUS_DEVICE` | 设置 `--ase-device` 时存在。 |

收集后的 sample frame 会写入 `sample_engine=...`、`sample_stride=...`，以及
提供时的 `sample_temperature_K=...` 等 ASE-MD metadata。`isostat --report`
会在 provenance 区域汇总这些标签。

## `workflow`

`workflow` 先运行 source stage，再自动调用 `isostat`。

```bash
sayukiclus workflow --source run -i traj.xyz -o cluster.xyz --backend xtb
sayukiclus workflow --source sample -i input.xyz --engine crest -o cluster.xyz
sayukiclus workflow --source thermo -i outputs/isomers.orca-freq.xyz --energy-key G
sayukiclus workflow --source isostat -i outputs/isomers.free-energy.xyz --energy-key G
```

多数用户应通过 `[workflow]` 加 source/backend/isostat 配置段描述完整流程；CLI
形式适合一次性覆盖 source、输出名或资源参数。

| 选项 | 默认值 | 含义 | 建议使用场景 |
| --- | --- | --- | --- |
| `--config <PATH>` | 无 | 先加载配置，再用 CLI 覆盖。 | 可复用生产流程建议用配置。 |
| `--source <SOURCE>` | `run` | source stage；可选值：`run`、`sample`、`thermo`、`isostat`；别名包括 `runner`, `frames`, `sampling`, `crest`, `shermo`, `free-energy`, `cluster`, `sort`。 | 逐帧优化用 `run`，CREST/ASE-MD 采样用 `sample`，RRHO/qRRHO 回写用 `thermo`，纯后处理用 `isostat`。 |
| `-i`, `--input <PATH>` | run 为 `traj.xyz`，sample 为 `input.xyz`，thermo 为 `outputs/isomers.orca-freq.xyz`，isostat 为 `isomers.xyz` | source 输入；初始 `run`/`sample` source 接受 `.xyz`、`.gjf` 和内联 ORCA `.inp`，`thermo`/`isostat` 消费 XYZ 产物。 | 不改后处理参数即可切换 source。 |
| `-o`, `--output <PATH>` | `cluster.xyz` | 最终聚类输出，不是中间集合。 | 正式结果文件。 |
| `--report <PATH>`, `--report-output <PATH>` | 无 | 写 `isostat` 报告。 | 正式工作流建议开启。 |
| `--isomers-output <PATH>` | run 为 `isomers.xyz`；thermo 为 `outputs/isomers.free-energy.xyz` | `--source run` 或 `--source thermo` 的中间输出。 | 保留优化后结构，或保留写回自由能标签的结构。 |
| `--sample-output <PATH>` | `sampled.xyz` | `--source sample` 的中间输出。 | 保留原始采样集合。 |
| `--dry-run` | false | source stage dry-run。 | 检查命令但不执行外部程序。 |
| `--workdir <PATH>` | 由 source 派生 | source 工作目录：`run` 为 `.sayukiclus/run-*`，`sample` 为 `.sayukiclus/sample-*`，`thermo` 为 `.sayukiclus/orca-freq`。 | 配合 `--resume`，或让 thermo 指向 ORCA 频率日志。 |
| `--resume` | false | 复用已完成 source 工作。 | 中断后继续。 |
| `--charge <N>` | 由 source 派生 | 覆盖 source 电荷；`run` 从 frame comment 或 `0` 回退，`sample` 按 sample 规则处理。 | 根据 `--source` 传给 run 或 sample。 |
| `--uhf <N>` | 由 source 派生 | 覆盖 source UHF 数；`run` 从 multiplicity 派生，`sample` 按 sample 规则处理。 | 根据 `--source` 传给 run 或 sample。 |
| `-q`, `--quiet` | false | 不打印状态输出。 | 批处理脚本。 |

`workflow` 还接受：

- `--source run` 时的所有 `run` 核心和 backend 选项。
- `--source sample` 时的所有 `sample` 选项。
- `--source thermo` 时的热化学选项，包括 `--thermo-engine`、`--thermo-output`、
  `--log-pattern`、`-T`、`--pressure`、`--freq-scale`、`--freq-floor` 和
  `--symmetry`。
- 最终聚类阶段的所有 `isostat` 选项；`--source isostat` 时只启用这些后处理选项。

如果中间 `isomers.xyz` 或 `sampled.xyz` 需要人工检查、删改或重命名，建议分开跑
`run`/`sample` 和 `isostat`。如果流程固定且想一条命令复现，使用 `workflow`。

## `inspect`

`inspect` 从 run root 或 `.sayukiclus` 汇总 frame job 状态。它是离线工具：
只读取 `manifest.json` 和每个帧的 `status.json`，不会调用队列命令
（`squeue` 或 `qstat`）。

| 选项 | 默认值 | 含义 | 建议使用场景 |
| --- | --- | --- | --- |
| positional `PATH` | `.sayukiclus` | run root 或 `.sayukiclus` 目录。 | 指向具体 `.sayukiclus/run-*` 可只看一次 run。 |
| `-w`, `--workdir <PATH>` | `.sayukiclus` | 与 positional path 相同。 | 脚本中不方便放位置参数时使用。 |
| `--failed` | false | 只显示失败 frame。 | 快速定位需要看日志或重跑的 frame。 |
| `-h`, `--help` | false | 显示帮助。 | 查询。 |

## `doctor`

`doctor` 检查平台、配置读取、run/input 规划、sample 规划和 backend 可执行程序。
默认路径只做静态检查：它会解析配置中的程序路径，但不会执行这些程序。
`--probe-executables` 才会显式启用 version/capability 探测以及 ASE/RDKit
import；Python 探测使用隔离模式和安全工作目录，不会导入项目目录中同名的伪造
模块。RDKit（化学信息学工具包）仍不是 SayukiClus 的常规运行依赖。`--strict`
会让任何失败检查返回非零退出码。

多数用户应通过 `doctor --config sayuki.toml --strict` 检查单个真实任务，通过
`doctor --project --strict` 检查项目级 stage 连线，通过 `doctor --no-plan`
检查没有输入文件时的服务器环境。

| 选项 | 默认值 | 含义 | 建议使用场景 |
| --- | --- | --- | --- |
| `--config <PATH>` | 无 | 加载配置做规划检查。 | 上服务器前验证 `sayuki.toml`。 |
| `--project [PATH]` | `sayuki.project.toml` | 读取项目索引，按 stage 顺序检查配置、输入、模板、workdir、前序 stage 产物连线，以及 Gaussian/ORCA 模板中的核心和内存控制。 | 跑 `project init` 生成的生产链前使用。 |
| `--crest` | false | 额外检查 CREST。 | 跑 `sample --engine crest` 前使用。 |
| `--ase` | false | 额外检查 ASE Python/脚本可用性；只有配合 `--probe-executables` 才探测 import。 | 跑 `run --backend ase` 或 `sample --engine ase-md` 前使用。 |
| `--maple` | false | 额外检查 MAPLE 可执行程序。 | 在装有 MAPLE 的站点跑 `run --backend maple` 前使用。 |
| `--rdkit` | false | 额外解析可选扭转文件辅助脚本使用的 Python；只有配合 `--probe-executables` 才探测 RDKit import。 | 跑 `examples/rdkit_gentor_torsions.py` 或其他 RDKit/SMARTS 桥接脚本前使用。 |
| `--probe-executables` | false | 执行解析到的 version/capability 探测和隔离的 ASE/RDKit import；只有显式启用后才信任并运行配置中的程序路径。 | 验证可信环境时使用；检查刚收到的任务文件时保持关闭。 |
| `--strict` | false | 有失败检查就非零退出。 | CI 或服务器 preflight。 |
| `--no-plan` | false | 跳过 config/input planning。 | 只检查可执行程序是否存在。 |
| `--source <NAME>` | `run` 或 config | planning check 使用的 workflow source：`run`、`sample`、`thermo` 或 `isostat`。 | 检查 run/sample workflow；`thermo` 和 `isostat` 不需要外部 source binary plan。 |
| `--engine <NAME>` | `crest` 或 config | source 为 `sample` 时的采样引擎：`crest` 或 `ase-md`。 | 检查采样命令和必需脚本。 |
| `--backend <NAME>` | CLI 为 `generic`；config 可覆盖 | planning check 使用的 backend。 | 搭配各 `--*-bin` 检查 wrapper。 |
| `--xtb-bin <COMMAND>` | `xtb` | xTB 可执行程序。 | 检查 module wrapper。 |
| `--orca-bin <COMMAND>` | `orca` | ORCA 可执行程序。 | 默认静态检查路径；配合 `--probe-executables` 检查版本。 |
| `--gaussian-bin <COMMAND>` | `g16` | Gaussian 可执行程序。 | 检查 `g16`、`g09` 或 wrapper。 |
| `--mopac-bin <COMMAND>` | `mopac` | MOPAC 可执行程序。 | 检查 MOPAC 路径。 |
| `--ase-python <COMMAND>` | `python3` | ASE bridge 使用的 Python；配合 `--probe-executables` 时，直接 Python 可执行文件会有隔离的 `ase-import` 探测，自定义命令或非 Python wrapper 会给出警告并跳过。 | 检查虚拟环境或 Conda 环境。 |
| `--ase-script <PATH>` | 无 | planning check 使用的 ASE 脚本。 | 检查 `--backend ase` 时需要。 |
| `--rdkit-python <COMMAND>` | `python3` | `--rdkit` 使用的 Python 可执行文件；配合 `--probe-executables` 时，直接 Python 会有隔离的 `rdkit-import` 探测，自定义命令或非 Python wrapper 会给出警告并跳过。 | 指向已经安装 RDKit 的 Conda 或虚拟环境 Python。 |
| `--obabel-bin <COMMAND>`, `--openbabel-bin` | `obabel` | Open Babel 可执行程序。 | 检查 Open Babel 路径。 |
| `--input <PATH>` | `traj.xyz` 或 config | planning check 使用的输入。 | 指向小型测试 trajectory。 |
| `--workdir <PATH>` | 由 source 派生 | planning check 使用的工作目录。 | 检查续跑路径或权限。 |
| `--first <N>` | 全部 | 只规划前 `N` 个 frame。 | 快速 preflight。 |
| `--frames <LIST>` | 全部 | 只规划指定的 1-based frame 和范围。 | 回炉失败 frame 前检查命令计划。 |
| `-h`, `--help` | false | 显示帮助。 | 查询。 |

`doctor` 还接受和 `workflow` 相同的 run/backend/sample 选项；错误配置会在
planning 阶段暴露。无输入文件的服务器环境检查用 `--no-plan`，单阶段任务前的配置
/输入检查用 `--config sayuki.toml --strict`，多阶段项目用 `--project --strict`。
项目级检查会识别由前序 stage 产生的中间文件，并对 Gaussian `%NProc/%NProcShared/%Mem`
和 ORCA `%pal/%maxcore` 给出 OK/WARN/FAIL。
CREST 采样阶段会提示原生 TOML 里的 `chrg/uhf` 是否被 `[sample].charge/uhf`
覆盖。
项目内多个计算 stage 如果显式设置了 `charge`、`multiplicity` 或 `uhf`，
`doctor --project` 会检查它们是否一致；CREST/xTB 的 `uhf` 会按 `uhf + 1`
与 Gaussian/ORCA 的 multiplicity 对照。
Gaussian optfreq 可以直接进入热化学回写。若项目中存在 ORCA single-point
stage，项目检查还会确认 ORCA SP 输入来自前序 Gaussian 或 ORCA optfreq 几何，
而不是误接到 xTB/CREST 输出。
如果 Gaussian route/template 使用 `GenECP`，还会检查 SDD/ECP 元素组只包含
第四周期及以后的元素，1-3 周期元素应留在轻元素基组组里。
它不能替代真实小体系 smoke，因为
外部量化任务是否收敛仍取决于体系和后端设置。
