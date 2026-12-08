# 配置说明

> 本页写于 SayukiClus 0.4。1.0 取消了这里描述的项目文件、stage 和 `plan`、`submit`、`collect`、`final` 等命令；1.0 的用法见 [快速开始](../../quickstart.zh.md) 和 [任务参考](../../job-reference.zh.md)。本页关于 `isostat`、`gen`、`thermo` 的内容仍然有效。

SayukiClus TOML 文件是长期任务状态。它回答用户问题：用什么输入、跑什么阶段、
需要多少资源、如何提交或收集任务、构象集如何筛选。

用生产命令操作这些文件：

```bash
sayukiclus check
sayukiclus plan crest
sayukiclus go crest
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
```

单任务文件：

```bash
sayukiclus check --config sayuki.toml
sayukiclus plan sayuki.toml
sayukiclus go sayuki.toml
```

## 项目文件和任务文件

| 文件 | 角色 |
| --- | --- |
| `sayuki.project.toml` | 项目索引，给阶段命名并指向阶段 TOML。 |
| `00-*.toml`, `01-*.toml` | 阶段任务文件，描述一次 SayukiClus 操作。 |
| 原生模板 | 后端化学输入，例如 `.gjf`、`.inp`、CREST TOML 或 xcontrol。 |

项目索引示例：

```toml
[stage.crest]
order = 0
command = "workflow"
config = "00-crest-100c.toml"
summary = "CREST/GFN2-xTB sampling and population cleanup"

[stage.gaussian-optfreq]
order = 1
command = "workflow"
config = "01-gaussian-optfreq.toml"
scheduler = "slurm"
summary = "Gaussian optfreq for selected conformers"
```

日常用户通常不需要改 `command`，主要改阶段文件和原生模板。

## 任务文件 section

| Section | 用户含义 |
| --- | --- |
| `[workflow]` | 选择 source 操作和最终输出。 |
| `[resources]` | 用用户语言描述任务数、核心、内存、时间和队列限制。 |
| `[scheduler]` | 选择本地、Slurm 或 PBS，以及调度器执行模式。 |
| `[run]` | 对 `traj.xyz` 的每个 frame 跑一个后端任务。 |
| `[sample]` | 从一个输入结构调用 CREST 或 ASE-MD 采样。 |
| `[isostat]` | 对构象集聚类、筛选、排序和报告。 |
| `[thermo]` | 读取频率日志、导入表格、组合能量或写 ensemble summary。 |
| 后端 section | 程序快捷设置和原生模板引用。 |

## 初始坐标输入

项目的第一个结构不必改名为 `input.xyz`。对于初始结构阶段，在对应任务字段中
指定即可：

```toml
[sample]
input = "molecule.gjf"

[run]
input = "traj.xyz"

[gentor]
input = "seed.inp"
```

支持的初始坐标格式包括 XYZ、标准 Gaussian/GaussView 的 `.gjf` 笛卡尔坐标块，
以及含内联 `* xyz charge multiplicity` 坐标块的 ORCA `.inp` 文件。ORCA 的
`xyzfile` 输入只是引用另一个文件；请直接使用被引用的 XYZ，或把坐标改成内联
块。

这层导入只服务起始结构和生成器片段。`isostat`、`thermo` 和阶段中间文件仍然
消费 SayukiClus 写出的 XYZ，因为它们依赖 frame 注释、能量标签和来源元数据。

配置优先命令发现 `input.xyz` 这类模板默认文件不存在时，交互式终端会列出任务
文件旁边顶层的 `.xyz`、`.gjf`、`.inp` 候选文件，并把选择写入 TOML。非交互运
行不会猜测，只会打印建议写入的 TOML 行。

## 生成器任务示例

扭转生成通常写在 `[gentor]` 里。生成的 `traj.xyz` 可以继续交给后续 `run` 或
`workflow --source run` 阶段：

```toml
[gentor]
input = "molecule.gjf"
output = "traj.xyz"
auto_torsions = true
rotor_mode = "chemical"       # 简单模式（simple）、RDKit 风格模式（rdkit-like）、RDKit 严格模式（rdkit-strict）或化学模式（chemical）
torsion_files = ["rdkit-torsions.txt"]  # 可选外部 RDKit/SMARTS 桥
count = 24
seed = 1
dedup_thresh = 0.05
report = "outputs/gentor-report.txt"
angle_table = "outputs/gentor-angles.tsv"
rotor_audit = "outputs/gentor-rotors.tsv"
```

角度表（`angle_table`）是可选项，等价于命令行的 `--angle-table`。它把已接受
帧的扭转角选择写成制表符分隔文件，供审计或外部作图/复用；它不影响转子识别
或帧接受规则。
转子审计文件（`rotor_audit`）也是可选项，等价于命令行的 `--rotor-audit`。
它把每个自动转子决策写成制表符分隔文件；它不影响显式扭转文件、转子识别或候
选帧接受规则。
自动扭转角任务开启报告（`report`）时，报告会先写出紧凑的自动转子摘要
（`auto_rotor_summary`），再写出逐键决策明细。

片段装配通常写在 `[genmer]` 里。片段和副本数建议用数组表达，这样任务文件比
长命令更容易检查：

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
dedup_audit = "outputs/genmer-duplicates.tsv"
assembly_table = "outputs/genmer-assemblies.tsv"
rejection_audit = "outputs/genmer-rejections.tsv"
```

复杂主客体任务也可以在同一个 section 中声明区域和等价标签：

```toml
[genmer]
fragments = ["host.xyz", "guest-a.xyz", "guest-b.xyz"]
copies = [1, 2, 2]
placement_preset = "host-guest"
fixed_fragment = 1
host_guest_regions = ["2.0,0.0,1.0:1.5-3.0", "-2.0,0.0,1.0:1.5-3.0"]
host_guest_region_labels = ["1:pocket", "2:pocket"]
host_guest_region_requirements = ["site:pocket=1"]
fragment_labels = ["2:guest", "3:guest"]
dedup_mode = "symmetry"
dedup_quantize = 0.01
allow_partial = true
```

如果杂原子在等价片段内的位置应当影响重复过滤，可使用形状去重模式
（`dedup_mode = "shape"`）。形状模式仍是原生分组距离近似，不是完整图同构或
SMARTS 匹配。
只有在希望把重复比较变粗时，才设置去重量化步长（`dedup_quantize`）。该字段
不会改变所选去重模式的分组方式，只会把最终指纹距离按指定埃步长取整；默认关
闭。
设置报告路径（`report`）后，片段装配报告会先写出生成摘要
（`generation_summary`），让严格任务在详细计数之前先显示请求帧数、接受帧数、
尝试次数、总拒绝次数、接受率和主导拒绝类别。重复拒绝还会写入有上限的重复匹
配审计（`duplicate_match_summary` 和 `duplicate_matches`），包括按已接受帧分
组的汇总、匹配到的已接受帧和指纹 RMS 差异。可据此判断是应放宽去重阈值
（`dedup_thresh`），还是切换去重模式。
如果有上限的报告不够用，可设置重复审计路径（`dedup_audit`）。它的值是制表符
分隔文件路径；在成功、部分输出或诊断失败运行中，SayukiClus 会把每一次重复匹
配写到这里，而试运行不会创建文件。
如果脚本需要已接受帧台账，可设置接受装配表路径（`assembly_table`）。它会在
成功、部分输出或诊断失败运行中写出制表符分隔文件，列为帧编号、尝试编号和原
子数（`frame`、`attempt`、`atom_count`）。
如果严格放置任务需要逐条查看所有被拒绝尝试，可设置拒绝审计路径
（`rejection_audit`）。它会在成功、部分输出或诊断失败运行中写出制表符分隔文
件，列为尝试编号、拒绝类别、拒绝原因和细节（`attempt`、`category`、`reason`、
`detail`）。

## 最小单任务示例

```toml
[workflow]
source = "run"
output = "cluster.xtb.xyz"
ensemble_output = "isomers.xtb.xyz"
report = "isostat.xtb.txt"

[resources]
jobs = 8
cores_per_job = 4
memory_per_job = "8G"
walltime = "02:00:00"

[run]
input = "traj.xyz"
output = "isomers.xtb.xyz"
backend = "xtb"
work_dir = ".sayukiclus/xtb"
resume = true

[xtb]
bin = "xtb"
gfn = "2"
opt_level = "tight"

[isostat]
mode = "cregen"
energy_window = 6.0
rmsd_threshold = 0.25
report = "isostat.xtb.txt"
```

`isostat` 把没有写单位的能量当作 Hartree。其他文件设置 `energy_unit = "ev"`，可
选值与 `[run].energy_unit` 相同。扩展 XYZ 必须设置。

气相 g-xTB 精修仍使用 `xtb` backend，并在同一 section 选择 method：

```toml
[run]
backend = "xtb"

[xtb]
bin = "/opt/gxtb/bin/xtb"
method = "gxtb"
opt_level = "tight"
```

`[xtb].method` 当前接受 `gxtb`，并兼容 `g-xtb` alias。它不能与
`[xtb].gfn` 或结构化 `solvent`、`solvent_model`、`solvent_reference` 同时
设置，因为当前受支持的 g-xTB 路线仅限气相。`[resources.xtb]` precedence 和
xcontrol key 继续复用。显式写 `[run].uhf = 0` 会强制 unrestricted g-xTB；普通
闭壳层在没有显式 UHF 时不会写该 flag。

## Isostat 结果文件

`[isostat]` 可以请求与 CLI 相同的结果文件，`workflow`、`stage` 和 `go` 也会写
出它们。命令行参数优先于这些配置项。

```toml
[isostat]
input = "outputs/isomers.xtb.xyz"
output = "outputs/cluster.xtb.xyz"
report = "outputs/isostat.xtb.txt"
json = "outputs/isostat.xtb.json"
tsv = "outputs/isostat.xtb.tsv"
html = "outputs/isostat.xtb.html"
html_max_members = 24
sweep_energy = [0.05, 0.1, 0.25, 0.5, 1.0]
sweep_geometry = [0.025, 0.05, 0.1, 0.2, 0.4]
sweep_rmsd = ["off", 0.125, 0.25]
sweep_output = "outputs/isostat.xtb-sweep.tsv"
extract_clusters = "1-3"
extract_output = "outputs/cluster.xtb-members.xyz"
extract_align = true
```

| 配置项 | 含义 |
| --- | --- |
| `json`, `tsv` | 机器可读结果。也接受 `json_output` 和 `tsv_output`。 |
| `html`, `html_max_members` | 单文件报告，以及每个簇的成员结构上限。 |
| `sweep` | `true` 或 `false`。未设置时，只要有 `html`、`sweep_output` 或任一网格项就会扫描。设为 `false` 时保留网格配置但跳过扫描。 |
| `sweep_energy`, `sweep_geometry`, `sweep_rmsd` | 阈值网格，可写数组或逗号分隔的字符串。`"off"` 只能用于 `sweep_rmsd`。`cregen` 模式下 `sweep_geometry` 和 `"off"` 都会报错。 |
| `sweep_output` | 含全部网格点的 TSV。 |
| `extract_clusters`, `extract_output`, `extract_align` | 要写成 XYZ 的簇、输出文件，以及是否把成员叠合到代表结构。`extract_output` 需要同时设置 `extract_clusters`。 |

## 资源

优先用 `[resources]` 表达用户意图：

```toml
[resources]
jobs = 8
cores_per_job = 4
max_queue_jobs = 16
memory_per_job = "8G"
walltime = "02:00:00"

[resources.gaussian]
jobs = 2
cores_per_job = 8
memory_per_job = "24G"
walltime = "12:00:00"
```

含义：

| Key | 含义 |
| --- | --- |
| `jobs` | 本地并行帧数，或池模式中同一个调度器分配内的帧 worker 数。 |
| `cores_per_job` | 每个帧任务的核心数；池模式总 CPU 申请为 `jobs * cores_per_job`。 |
| `max_queue_jobs` | 调度器数组任务的同时运行上限；池模式忽略它并使用 `jobs`。 |
| `memory_per_job` | 每个 frame job 或 scheduler task 的内存请求。 |
| `walltime` | scheduler walltime 请求。 |

后端专属资源 section 会覆盖默认资源。Gaussian `%NProcShared`、ORCA `%pal` 等后端
原生键仍作为高级兼容控制存在。如果两层资源冲突，SayukiClus 会报配置错误，而不
是静默猜测。

对 CREST，`[resources.crest].cores_per_job` 是传给 CREST `-T` 的总线程预算。
如果要控制 iMTD-GC 的 MTD 条数，并让 SayukiClus 从“条数 x 每条线程数”推导总
线程数，可在 `[crest]` 中写：

```toml
[resources.crest]
cores_per_job = 96

[crest]
mtd_routes = 12
threads_per_route = 8
```

SayukiClus 会校验 `mtd_routes * threads_per_route == cores_per_job`，或在只给出
其中两项时推导第三项。`mtd_routes` 会作为 CREST `-nmtd` 传入；`threads_per_route`
没有对应的 CREST 原生独立参数，只用于推导总 `-T` 并和 `mtd_routes` 一起导出为
`SAYUKICLUS_CREST_*` 环境变量。调度器申请仍由 `[resources]`/Slurm 控制，CREST
内部仍会按自己的逻辑分配总线程。

## Scheduler

笔记本检查和小任务用 local：

```toml
[scheduler]
kind = "local"
```

`source = "sample"` 的阶段也可以写 `[scheduler]`，这样 `sayukiclus submit <stage>` 会把整个阶段作为一个作业提交，核数、内存和时间来自 `[resources.crest]`。

队列阶段用 Slurm 或 PBS：

```toml
[scheduler]
kind = "slurm"
mode = "array"
queue = "cpu"
account = "project"
job_name = "sayuki-gaussian"
prelude = "module load gaussian"
```

数组模式（`mode = "array"`）是默认值：一个调度器数组任务处理一个帧，并调用
`sayukiclus run-worker`。池模式（`mode = "pool"`）只提交一个阶段级任务，并调
用 `sayukiclus run-pool`；池监督器在这个调度器分配内自己推进帧队列。池模式
适合新任务排队时间很长的共享集群，也适合用
`sayukiclus stop STAGE --frame N` 停止坏帧而不创建新的调度器任务。

SayukiClus 自己不保留物理核心。核心隔离属于 Slurm/PBS 的任务分配，通常由控
制组或 CPU 集合完成。SayukiClus 只保证自己启动的活动帧 worker 不超过申请的
资源，并通过 `cores_per_job`、Gaussian 的 `%NProcShared` 或 ORCA 的 `%pal` 把每
个帧的后端 CPU 预算传下去。

后端化学逻辑留在 SayukiClus 后端适配器和原生输入模板里，不塞进生成的调度器
脚本。

## 后端环境

账号相关环境命令放进 `setup`：

```toml
[gaussian]
setup = '''
export GAUSSIAN_HOME=/opt/gaussian/g16
source "$GAUSSIAN_HOME/bsd/g16.profile"
'''
bin = "g16"
template = "templates/gaussian-pbe0-631gdp-dcm.gjf"
```

方法、基组、route 和多行后端控制尽量放在原生输入模板中。

## TOML 词汇原则

TOML key 是用户界面。新文档和模板应优先使用可读的任务语言，例如 `input`、
`output`、`ensemble_output`、`work_dir`、`jobs`、`cores_per_job`、
`memory_per_job`、`walltime`、`template`、`report`、`energy_key`，以及
`geometry_threshold`、`rmsd_threshold` 这类完整阈值名称。

已有内部风格或后端风格 key 继续兼容。新增友好 alias 时，两种写法都必须有测试，
文档优先推荐用户友好写法。没有明确迁移说明时，不破坏旧任务文件。

## CLI 覆盖顺序

配置先加载，CLI flag 只覆盖本次运行。小实验可以这样做：

```bash
sayukiclus plan sayuki.toml --jobs 1
sayukiclus go sayuki.toml --resume
```

如果覆盖项变成正式流程的一部分，应写回 TOML 文件。

## 更多参考

- [手册](manual.zh.md)：用户解释。
- [CLI 参考](cli-reference.zh.md)：精确 flag 和可选值。
- [后端说明](backends.zh.md)：后端特定行为。
