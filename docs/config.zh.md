# 配置说明

SayukiClus 的推荐用法是配置文件优先。把 `sayuki.toml` 当作当前项目或当前计
算阶段的任务文件：输入、后端、并行数、阈值和输出名都写在这里；CLI 只负责选
择配置、dry-run 审核、续跑和少量一次性覆盖。

```bash
sayukiclus init --template xtb
sayukiclus workflow --config sayuki.toml --dry-run
sayukiclus workflow --config sayuki.toml
```

CREST 采样阶段可用 `sayukiclus init --template crest -o crest.toml`，ASE bridge
阶段可用 `sayukiclus init --template ase -o ase.toml`。需要阶段化模板时先运行
`sayukiclus recipe list`，再选择当前阶段，例如 `xtb-preopt`、
`gaussian-optfreq`、`orca-final-sp` 或 `standard-free-energy`。
`examples/sayuki.toml` 仍保留为包含主要 section 的参考模板。

同一组选项的命令行形式见 [CLI 参考](cli-reference.zh.md)。CLI 参考是低层接口
说明，不建议新用户把长命令当作主要工作方式。

原则上，SayukiClus 的 TOML 描述“流程怎么编排”：输入输出、阶段衔接、资源、
调度、收集和后处理。程序本身已经有成熟输入格式时，复杂化学细节优先放回原生
模板：CREST 3 用 TOML input，xTB 用 xcontrol/input，Gaussian 用 `.gjf`
模板，ORCA 用 `.inp` 模板。SayukiClus 只保留常用快捷键和 raw-args 逃生口。

## 推荐项目布局

标准多阶段生产链可用项目生成器起步：

```bash
sayukiclus project init lab-gaussian-orca -o my-job
cd my-job
sayukiclus stage list
sayukiclus stage dry-run crest
sayukiclus stage submit gaussian-optfreq
sayukiclus stage collect gaussian-optfreq
sayukiclus stage dry-run final
sayukiclus stage run final
```

只想快速做 CREST/GFN2-xTB 采样和粗筛时，用轻量模板：

```bash
sayukiclus project init lab-quick -o quick-job
```

这种目录有三层：

- `sayuki.project.toml`：项目索引，记录 stage 名、阶段文件和 `stage` 入口。
- `00-*.toml` / `01-*.toml`：SayukiClus 阶段文件，负责流程、资源、调度和收集。
- `templates/*`：程序原生输入模板，例如 CREST TOML、xTB xcontrol、Gaussian
  `.gjf` 和 ORCA `.inp`。

日常使用时优先记住 `stage`：`stage list` 看有哪些阶段，`stage dry-run <name>`
审核单阶段，`stage submit/collect <name>` 处理 Slurm/PBS 阵列，`stage run final`
执行标准热化学收尾链。阶段 TOML 和原生模板仍然留在目录里，方便精修方法、基组、
溶剂模型、核心数和内存。

单阶段或自定义流程也可以保持轻量布局：

```text
project/
  sayuki.toml
  traj.xyz
  constraints.inp
  outputs/
  .sayukiclus/
```

- `sayuki.toml`：当前阶段的任务文件，建议纳入版本控制。
- `traj.xyz`：`run` 的候选结构输入；采样任务也可以用 `input.xyz`。
- `constraints.inp`：可选的 CREST/xTB 约束文件，需要时在配置中引用。
- `outputs/`：建议放最终或阶段性结果，例如 `cluster.xtb.xyz`、`cluster.dft.xyz`。
- `.sayukiclus/`：SayukiClus 自动创建的工作目录、frame 日志和中间文件。

路径可以相对当前工作目录，也可以写绝对路径。对需要复制进 frame/sample 工作
目录的脚本、CREST input 和 constraint 文件，SayukiClus 会在计划阶段解析路径。

## 多阶段任务文件

复杂流程建议一个阶段一个配置文件，而不是把所有预筛、优化、频率、单点和采样
都塞进一个巨大 TOML：

```text
xtb.toml       # xTB 粗优化和第一轮 isostat
dft-opt.toml   # Gaussian/ORCA 优化少量候选
freq.toml      # ORCA 频率检查和阶段频率日志
sp.toml        # 高级单点或特殊能量解析
free-energy.toml  # ORCA RRHO G/free-energy 回写和最终清理
crest.toml     # CREST sampling 后聚类
ase.toml       # ASE/MLFF 桥接实验
maple.toml     # MAPLE CLI 优化或单点阶段
```

这种写法更接近实际计算记录：每个文件对应一个可复现阶段，阶段之间通过
`input`/`output` 文件衔接。临时试验可在命令行覆盖，例如：

```bash
sayukiclus init xtb -o xtb.toml
sayukiclus init crest -o crest.toml
sayukiclus recipe list
sayukiclus recipe write xtb-preopt -o xtb-preopt.toml
sayukiclus recipe write crest-sample -o crest-sample.toml
sayukiclus recipe write gaussian-optfreq -o gaussian-optfreq.toml
sayukiclus recipe write orca-final-sp -o orca-final-sp.toml
sayukiclus recipe write standard-free-energy -o standard-free-energy.toml
sayukiclus script write --config xtb-preopt.toml --output run-xtb.sh
sayukiclus script write --config crest-sample.toml --output run-crest.sh
sayukiclus script write --config gaussian-optfreq.toml --output run-gaussian-optfreq.sh
sayukiclus script write --config orca-final-sp.toml --output run-orca-final-sp.sh
sayukiclus script write --config standard-free-energy.toml --output run-standard-free-energy.sh
sayukiclus workflow --config xtb-preopt.toml --dry-run
```

`script write` 输出 Linux/POSIX shell wrapper，面向服务器和类 Unix 本地环境。由
于当前打包生产目标固定为 Linux，暂不生成 Windows batch/PowerShell 脚本。

## 最小任务文件

```toml
[run]
input = "traj.xyz"
output = "isomers.xyz"
backend = "xtb"
resume = true

[resources]
jobs = 8
cores_per_job = 4
max_queue_jobs = 32
walltime = "02:00:00"
memory_per_job = "8G"

[xtb]
gfn = "2"
opt_level = "tight"
solvent = "water"
solvent_model = "alpb"

[isostat]
mode = "cregen"
energy_window = 6.0
rmsd_thresh = 0.25
report = "isostat-report.txt"

[workflow]
source = "run"
output = "cluster.xyz"

[scheduler]
kind = "slurm"
```

## 程序路径与环境

如果服务器没有配置 module，或者某个程序需要同时设置 `PATH`、
`LD_LIBRARY_PATH` 等多行环境变量，不建议把这些路径塞进很长的 `bin`。推荐在
后端段写一个多行 `setup`，取一个一眼能看懂的变量名，然后在 `bin` 或原生模板
里引用它：

```toml
[orca]
setup = '''
export ORCA_HOME=/home/alice/Software/orca_6_1_1
export PATH="$ORCA_HOME:$PATH"
export LD_LIBRARY_PATH="$ORCA_HOME:$LD_LIBRARY_PATH"
'''
bin = "$ORCA_HOME/orca"
template = "templates/orca-final-sp.inp"

[gaussian]
setup = '''
export GAUSSIAN_HOME=/home/alice/Software/gaussian/g16
source "$GAUSSIAN_HOME/bsd/g16.profile"
'''
bin = "g16"
template = "templates/gaussian-optfreq.gjf"
```

`[run].setup` 会在所有 frame 任务前执行，`[xtb].setup`、`[orca].setup`、
`[gaussian].setup` 等只在对应后端生效。采样阶段同理：`[sample].setup` 是共享
采样环境，`[crest].setup` 和 `[ase_sample].setup` 只在对应 sampler 生效。
Slurm/PBS 阵列任务也会执行 run 后端的这些片段，因为它们会被写进 worker 的实
际命令。集群已经有 module 时，继续用 `[scheduler].prelude = "module load orca"`
也可以；`setup` 更适合每个账号软件路径不同、需要多行 `export/source` 的情
况。

## 完整配置段参考

多数用户应优先在配置文件中设置这些值；CLI 参数只用于一次性覆盖、调试或脚本
内部调用。

### `[resources]`

推荐用户优先用这个段落描述资源，而不是记住每个后端自己的线程字段。
SayukiClus 会把这些键映射到 xTB `parallel`、ORCA `pal`、Gaussian
`nprocshared`、CREST/ASE-MD `threads` 和 Slurm/PBS `cpus_per_task`。

| 键 | 别名 | 含义 |
| --- | --- | --- |
| `jobs` | `local_jobs`, `frame_jobs`, `workers` | 同时处理多少个 frame；映射到 `[run].jobs`。 |
| `cores_per_job` | `cores`, `cpus_per_job`, `threads_per_job`, `threads`, `nprocs`, `parallel` | 每个 frame 或 sampler 使用多少 CPU core。 |
| `max_queue_jobs` | `array_throttle`, `throttle`, `max_running` | Slurm/PBS array 最多同时运行多少个任务。 |
| `memory_per_job` | `mem_per_job`, `mem`, `memory` | 每个 Slurm/PBS array task 的内存。 |
| `walltime` | `time`, `time_per_job`, `job_time` | 每个 Slurm/PBS array task 的 walltime。 |

`[resources]` 是默认值；需要给某个程序单独设置时，增加后端覆盖段：

```toml
[resources]
jobs = 8
cores_per_job = 4
max_queue_jobs = 24
memory_per_job = "8G"
walltime = "02:00:00"

[resources.gaussian]
jobs = 2
cores_per_job = 8
max_queue_jobs = 6
memory_per_job = "24G"
walltime = "12:00:00"

[resources.orca]
jobs = 4
cores_per_job = 16
memory_per_job = "32G"
walltime = "04:00:00"
```

支持的覆盖段包括 `[resources.run]`、`[resources.sample]`、
`[resources.xtb]`、`[resources.orca]`、`[resources.gaussian]`、
`[resources.g16]`、`[resources.mopac]`、`[resources.ase]`、
`[resources.maple]`、
`[resources.openbabel]`、`[resources.obabel]`、`[resources.crest]`、
`[resources.ase-md]` 和 `[resources.ase_sample]`。运行 `run` 时只应用当前
`[run].backend` 对应的覆盖；运行 `sample` 时只应用当前 `[sample].engine`
对应的覆盖。目前 `sample` 阶段只使用 `cores_per_job` 作为 sampler threads；
`max_queue_jobs`、`memory_per_job` 和 `walltime` 只对 `run` 阶段的 Slurm/PBS
array 任务生效。

如果同时写 `[resources].cores_per_job = 8` 和 `[orca].pal = 4` 这类旧字段，且
数值不同，SayukiClus 会直接报错。要么只写 `[resources]`，要么把旧字段作为高
级覆盖并保持数值一致。

### `[generate]`、`[gentor]`、`[genmer]`

控制 `sayukiclus generate gentor --config ...` 和
`sayukiclus generate genmer --config ...`。项目文件中的 stage 可以写
`command = "generate gentor"` 或 `command = "generate genmer"`，`doctor --project`
会把 generator 输出识别为后续 stage 的前序产物。

`[generate]` 是两个 generator 共享的轻量默认层：

| 键 | 别名 | 含义 |
| --- | --- | --- |
| `output` | `output_path` | 默认生成的 multi-frame XYZ。 |
| `report` | `report_output`, `report_path` | 默认 generator report。 |
| `count` | `frames`, `n` | 默认接受 frame 数。 |
| `seed` | 无 | 默认随机种子。 |
| `dry_run` | `dry-run` | 只计划，不写文件。 |

`[gentor]` 覆盖 torsion 生成设置：

| 键 | 别名 | 含义 |
| --- | --- | --- |
| `input` | `input_path` | 单帧起始 XYZ。 |
| `output` | `output_path` | 输出 `traj.xyz`。 |
| `report` | `report_output`, `report_path` | gentor report。 |
| `torsions` | `torsion` | 字符串或数组，例如 `["1-2-3-4"]`。 |
| `auto_torsions` | `auto_torsion`, `auto`, `detect_torsions` | 自动识别简单非环 torsion。 |
| `auto_include_bonds` | `include_bonds`, `only_bonds`, `auto_only_bonds` | 从自动识别结果中保留的 1-based 中心键，字符串或数组，例如 `["2-3"]`。 |
| `auto_exclude_bonds` | `exclude_bonds`, `skip_bonds`, `auto_skip_bonds` | 从自动识别结果中排除的 1-based 中心键，字符串或数组。 |
| `auto_include_patterns` | `auto_include_pattern`, `include_patterns`, `include_pattern`, `only_patterns`, `only_pattern` | 元素模式，例如 `["C-N", "C-*"]`；只保留匹配的自动 torsion 中心键。 |
| `auto_exclude_patterns` | `auto_exclude_pattern`, `exclude_patterns`, `exclude_pattern`, `skip_patterns`, `skip_pattern` | 元素模式，例如 `["C-N", "C-*"]`；丢弃匹配的自动 torsion 中心键。 |
| `auto_include_atoms` | `include_atoms`, `only_atoms` | 1-based 原子列表；只保留中心键触碰任一所列原子的自动 torsion。 |
| `auto_exclude_atoms` | `exclude_atoms`, `skip_atoms`, `freeze_atoms`, `frozen_atoms` | 1-based 原子列表；丢弃中心键触碰任一所列原子的自动 torsion。 |
| `rotor_mode` | `auto_torsion_mode`, `rotor_perception` | `simple` 或 `chemical`。 |
| `count` | `frames`, `n` | 接受 frame 数。 |
| `seed` | 无 | 随机种子。 |
| `angle_step` | `step`, `grid` | torsion 网格步长。 |
| `collision_min_distance` | `collision`, `min_distance` | 非键合碰撞阈值。 |
| `dedup_thresh` | `dedup_threshold`, `fingerprint_thresh`, `fingerprint_threshold` | 距离指纹轻量去重阈值。 |
| `max_attempts` | `attempts` | 最大尝试次数。 |

`[genmer]` 覆盖片段装配设置：

| 键 | 别名 | 含义 |
| --- | --- | --- |
| `fragments` | `fragment`, `frag` | fragment XYZ 字符串或数组。 |
| `copies` | `copy`, `fragment_copies` | 每个 fragment 的 copies；数量需和 `fragments` 一致。 |
| `output` | `output_path` | 输出 `traj.xyz`。 |
| `report` | `report_output`, `report_path` | genmer report。 |
| `count` | `frames`, `n` | 接受 assembly 数。 |
| `seed` | 无 | 随机种子。 |
| `box_size` | `box` | 随机放置立方盒边长。 |
| `fixed_fragment` | `fixed_fragment_index`, `host_fragment`, `host` | 固定输入坐标的一个 1-based fragment type。 |
| `fixed_fragments` | `fixed_fragment_list`, `host_fragments`, `hosts`, `fixed_hosts` | 固定输入坐标的多个 1-based fragment type；接受字符串或列表，每个 fixed type 必须只有一个 copy。 |
| `placement_center` | `center`, `origin`, `placement_origin`, `shell_center` | 随机盒/球壳放置中心，接受 `x,y,z` 字符串或三元素数组；未显式设置时，fixed fragments 使用合并原子质心作为放置中心。 |
| `min_radius` | `placement_min_radius`, `shell_min_radius` | 非固定片段质心到放置中心的最小距离。 |
| `max_radius` | `placement_max_radius`, `shell_max_radius` | 非固定片段质心到放置中心的最大距离。 |
| `host_guest_min_distance` | `host_guest_min_dist`, `host_guest_min`, `host_min_distance`, `guest_min_distance` | 任一 fixed host 与每个非固定 guest copy 的最近原子距离下限；需要至少一个 fixed fragment。 |
| `host_guest_max_distance` | `host_guest_max_dist`, `host_guest_max`, `host_max_distance`, `guest_max_distance` | 任一 fixed host 与每个非固定 guest copy 的最近原子距离上限；需要至少一个 fixed fragment。 |
| `host_guest_distance_windows` | `host_guest_distance_window`, `host_guest_windows`, `host_guest_window`, `host_windows`, `host_window`, `guest_windows`, `guest_window` | 任一 fixed host 与每个非固定 guest copy 的最近距离允许窗口，例如 `["1.8-2.2", "3.8-4.2"]`；需要至少一个 fixed fragment。 |
| `host_guest_centroid_min_distance` | `host_guest_centroid_min_dist`, `host_guest_centroid_min`, `host_centroid_min_distance`, `guest_centroid_min_distance` | 每个指定 guest copy 到任一 selected fixed-host 质心或显式 `host_guest_centers` 点的片段质心距离下限。 |
| `host_guest_centroid_max_distance` | `host_guest_centroid_max_dist`, `host_guest_centroid_max`, `host_centroid_max_distance`, `guest_centroid_max_distance` | 每个指定 guest copy 到任一 selected fixed-host 质心或显式 `host_guest_centers` 点的片段质心距离上限。 |
| `host_guest_centroid_distance_windows` | `host_guest_centroid_distance_window`, `host_guest_centroid_windows`, `host_guest_centroid_window`, `host_centroid_windows`, `host_centroid_window`, `guest_centroid_windows`, `guest_centroid_window` | host/guest 片段质心距离允许窗口，例如 `["2.0-3.0", "5.0-6.0"]`；使用 fixed-host 质心、显式 `host_guest_centers` 和 selector。 |
| `host_guest_centers` | `host_guest_center`, `host_guest_region_centers`, `host_guest_region_center`, `guest_centers`, `guest_center`, `region_centers`, `region_center` | 额外显式质心区域中心，例如 `["0,0,0", "10,0,0"]` 或扁平数字数组；可在没有 fixed host 时使用质心窗口。 |
| `host_guest_regions` | `host_guest_region`, `host_guest_centroid_regions`, `host_guest_centroid_region`, `guest_regions`, `guest_region`, `region_windows`, `region_window` | 带独立窗口的显式 guest 质心区域，例如 `["0,0,0:1.8-2.2", "10,0,0:3.5-4.0"]`；每个指定 guest 质心必须命中其中一个 region。 |
| `host_guest_region_labels` | `host_guest_region_label`, `binding_site_labels`, `binding_site_label`, `site_labels`, `site_label`, `region_labels`, `region_label` | 显式 host/guest region 的等价标签，例如 `["1:pocket", "2:pocket"]`；`symmetry` 去重会对同标签 region 使用 site-local 签名。 |
| `host_guest_axis` | `host_guest_region_axis`, `guest_axis`, `region_axis` | 轴向向量，用于围绕每个 fixed-host 质心或显式 host/guest center 做有符号投影和轴半径过滤。 |
| `host_guest_axis_min_projection` | `host_guest_axis_projection_min`, `guest_axis_min_projection`, `axis_min_projection` | guest 质心沿 `host_guest_axis` 的最小有符号投影。 |
| `host_guest_axis_max_projection` | `host_guest_axis_projection_max`, `guest_axis_max_projection`, `axis_max_projection` | guest 质心沿 `host_guest_axis` 的最大有符号投影。 |
| `host_guest_axis_min_radius` | `host_guest_axis_radius_min`, `guest_axis_min_radius`, `axis_min_radius` | guest 质心到 host/guest axis 的最小距离。 |
| `host_guest_axis_max_radius` | `host_guest_axis_radius_max`, `guest_axis_max_radius`, `axis_max_radius` | guest 质心到 host/guest axis 的最大距离。 |
| `host_guest_plane_normal` | `host_guest_plane`, `guest_plane_normal`, `region_plane_normal`, `plane_normal` | 平面法向量，用于保留每个 region center 某一侧的 guest 质心。 |
| `host_guest_plane_side` | `guest_plane_side`, `region_plane_side`, `plane_side` | `positive` 或 `negative`；设置 plane normal 但不设置 side 时默认为 `positive`。 |
| `host_guest_hosts` | `host_guest_host`, `host_guest_host_fragments`, `host_guest_host_fragment` | 只让指定 fixed fragment type 参与 host/guest 距离规则，例如 `[1, 2]`；不设置时使用全部 fixed fragments。 |
| `host_guest_guests` | `host_guest_guest`, `host_guest_guest_fragments`, `host_guest_guest_fragment` | 只约束指定非固定 fragment type，例如 `[3]`；不设置时约束全部 non-fixed fragments。 |
| `pair_min_distances` | `pair_min_distance`, `fragment_pair_min_distances`, `fragment_pair_min_distance` | fragment-type pair 下限，例如 `["1-2:1.5"]`；每个 pair instance 的最近原子距离必须不小于该值。 |
| `pair_max_distances` | `pair_max_distance`, `fragment_pair_max_distances`, `fragment_pair_max_distance` | fragment-type pair 上限，例如 `["1-2:4.0"]`；每个 pair instance 的最近原子距离必须不大于该值。 |
| `pair_centroid_min_distances` | `pair_centroid_min_distance`, `pair_center_min_distances`, `pair_center_min_distance`, `fragment_pair_centroid_min_distances`, `fragment_pair_centroid_min_distance` | fragment-type pair 质心距离下限，例如 `["1-2:2.0"]`；每个 pair instance 的两个片段质心必须至少相隔该距离。 |
| `pair_centroid_max_distances` | `pair_centroid_max_distance`, `pair_center_max_distances`, `pair_center_max_distance`, `fragment_pair_centroid_max_distances`, `fragment_pair_centroid_max_distance` | fragment-type pair 质心距离上限，例如 `["1-2:4.0"]`；每个 pair instance 的两个片段质心必须不超过该距离。 |
| `pair_distance_windows` | `pair_distance_window`, `pair_windows`, `pair_window`, `fragment_pair_distance_windows`, `fragment_pair_distance_window` | fragment-type pair 最近距离允许窗口，例如 `["1-2:1.8-2.2", "1-2:3.8-4.2"]`；每个 pair instance 必须落在该 fragment pair 的任一窗口内。 |
| `pair_centroid_distance_windows` | `pair_centroid_distance_window`, `pair_centroid_windows`, `pair_centroid_window`, `pair_center_distance_windows`, `pair_center_distance_window`, `pair_center_windows`, `pair_center_window`, `fragment_pair_centroid_distance_windows`, `fragment_pair_centroid_distance_window` | fragment-type pair 质心距离允许窗口，例如 `["1-2:2.0-3.0", "1-2:5.0-6.0"]`；每个 pair instance 的质心距离必须落在该 fragment pair 的任一窗口内。 |
| `min_distance` | `min_dist`, `collision_min_distance`, `collision` | 片段间最小距离。 |
| `dedup_thresh` | `dedup_threshold`, `duplicate_thresh`, `duplicate_threshold` | 距离指纹轻量去重阈值。 |
| `dedup_mode` | `dedup`, `dedup_perception` | `distance`、`fragment`、`centroid` 或 `symmetry` 距离指纹模式。 |
| `fragment_labels` | `fragment_label`, `fragment_symmetry_labels`, `fragment_symmetry_label`, `symmetry_labels`, `symmetry_label` | fragment type 等价标签，例如 `["1:guest", "2:guest"]`；相同标签的类型会在 `fragment`、`centroid` 和 `symmetry` 去重模式中共享同一身份。 |
| `acceptance_quotas` | `acceptance_quota`, `accepted_quotas`, `accepted_quota`, `quotas`, `quota` | accepted frame 配额规则，例如 `["all=20", "region:pocket=5", "fragment:guest=10"]`。 |
| `max_attempts` | `attempts` | 最大尝试次数。 |

### `[run]`

控制 `sayukiclus run` 和 `workflow --source run`。

| 键 | 别名 | 含义 |
| --- | --- | --- |
| `input` | `input_path` | 输入 multi-frame XYZ。 |
| `output` | `output_path` | 收集后的输出 XYZ。 |
| `backend` | 无 | `generic`, `xtb`, `orca`, `gaussian`, `mopac`, `ase`, `maple`, `openbabel`。 |
| `command` | `command_template` | 通用 shell 命令模板。 |
| `setup` | `before_run` | 每个 frame 命令前执行的 shell 片段，适合所有后端共享的环境变量。 |
| `result_xyz` | `result` | 每个 frame 目录中的结果 XYZ。 |
| `workdir` | `work_root` | frame 工作根目录。 |
| `first` | 无 | 只规划/处理前 N 个 frame。 |
| `frames` | `frame_indices` | 只规划/处理指定的 1-based frame 和范围，例如 `"1,5,9-12"`。 |
| `jobs` | 无 | 并行 frame 数；普通用户建议改用 `[resources].jobs`。 |
| `resume` | 无 | 复用已成功 frame 目录。 |
| `append` | 无 | 把本次成功结果追加到已有输出 XYZ。 |
| `dry_run` | `dry-run` | 只打印计划命令。 |
| `energy_regex` | 无 | 从 `run.log` 抽取能量。 |
| `energy_unit` | `energy_units`, `unit` | `hartree`, `kcal/mol`, `kj/mol`, `ev`。 |
| `charge` | 无 | 覆盖电荷。 |
| `multiplicity` | `mult` | 覆盖自旋多重度。 |
| `uhf` | 无 | 覆盖未成对电子数。 |

### `[isostat]`

控制构象集合排序和聚类。

| 键 | 别名 | 含义 |
| --- | --- | --- |
| `input` | `input_path` | standalone `isostat` 输入集合。 |
| `output` | `output_path` | standalone `isostat` 输出集合。 |
| `report` | `report_output`, `report_path` | CREGEN-like 文本报告；包含过滤统计、能量 key provenance，并在存在 thermo metadata 时记录来源。 |
| `mode` | 无 | `fast` 或 `cregen`。 |
| `geom_thresh` | `geom_threshold` | 距离矩阵几何阈值。 |
| `energy_thresh` | `energy_threshold`, `energy_threshold_kcal` | 重复结构能量阈值，kcal/mol。 |
| `energy_window` | `energy_window_kcal`, `ewin` | 相对最低能窗口，kcal/mol。 |
| `rmsd_thresh` | `rmsd_threshold`, `rmsd_threshold_angstrom` | 最佳叠合 RMSD 阈值。 |
| `rot_thresh` | `rot_threshold`, `rotational_threshold`, `bthr` | 相对转动常数阈值。 |
| `boltzmann_thresh` | `boltzmann_threshold`, `min_boltzmann_weight` | 最小 Boltzmann 权重。 |
| `temperature` | `t` | Boltzmann 温度，K。 |
| `top` | 无 | 排序后只保留前 N 个 cluster。 |
| `energy_key` | `energy_keys` | XYZ comment 能量 key；可用字符串或数组。默认候选键热化学优先，`G`/free-energy 存在时优先于 `E`；CREST/xTB 阶段建议显式写 `energy_key = "E"`。 |
| `subrmsd_atoms` | `subrmsd`, `rmsd_atoms`, `compare_atoms` | 几何/RMSD 比较使用的 1-based 原子列表。 |
| `pca` | `cluster_analysis` | 在 summary/report 中启用 PCA 坐标。 |
| `pca_components` | `pccap`, `pc_cap` | PCA 主成分数量。 |
| `pca_exclude_atoms` | `pcaex`, `pca_exclude` | PCA 中排除的 1-based 原子列表。 |
| `dihedral_pca` | `dihedral_pca_dihedrals`, `dihedrals`, `torsions` | 用于 sin/cos PCA 报告特征的显式 1-based 二面角；可用字符串或数组。 |
| `kmeans` | `k_means`, `dihedral_kmeans`, `dihedral_k_means` | 二面角 PCA 坐标的仅报告 k-means 分组数量。 |
| `topology` | `topology_check`, `topology_mode` | `off` 或 `filter`。 |
| `topology_scale` | `bond_scale` | 成键判断 scale。 |
| `topology_reference` | `reference`, `reference_topology`, `origin` | 拓扑过滤参考 XYZ。 |

### `[thermo]`

控制 `sayukiclus thermo <engine>`、`thermo combine`、`thermo ensemble` 和
`workflow --source thermo`。当前实现是第一版 ORCA/Gaussian RRHO/qRRHO
热化学子集：读取频率任务的 `run.log`，把 `ZPE=`、`H=`、`G=` 以及校正/频率
诊断 metadata 写入 XYZ comment，也可以对 `G` 应用 gas-to-concentration
标准态修正；完整 Shermo parity 仍留给后续验证。

| 键 | 别名 | 含义 |
| --- | --- | --- |
| `engine` | `program` | 频率日志 parser：`orca` 或 `gaussian`。 |
| `model` | `thermo_model`, `low_freq_model` | 热化学模型：`rrho` 或 `qrrho`。 |
| `input` | `input_path` | 频率阶段的输入 XYZ。 |
| `output` | `output_path` | 带热化学标签的输出 XYZ。 |
| `workdir` | `work_root` | 包含 `frame_000001/run.log` 等文件的工作根目录。 |
| `log_pattern` | 无 | 显式频率日志路径模板，支持 `{index}`、`{index:06}`、`{frame}` 或 `{source_index}`。 |
| `temperature` | `t` | 热化学温度，K。 |
| `pressure` | `pressure_atm`, `p` | 理想气体压力，atm。 |
| `standard_state` | `state`, `thermo_standard_state` | 最终 Gibbs 标准态：`gas`、`molar`，或 `0.1M` / `0.1mol/L` 这样的浓度标签。 |
| `concentration` | `concentration_molar`, `standard_concentration` | `standard_state = "molar"` 使用的摩尔浓度；设置后也会选择 `molar`。 |
| `freq_scale` | `frequency_scale`, `scale` | 同时设置 ZPE、heat、entropy 和 CV scale。 |
| `zpe_scale` | `scl_zpe`, `sclZPE`, `zpve_scale` | ZPE 频率缩放因子。 |
| `heat_scale` | `scl_heat`, `sclheat`, `thermal_scale` | `U(T)-U(0)` / `H(T)-H(0)` 振动热贡献缩放因子。 |
| `entropy_scale` | `scl_s`, `sclS`, `s_scale` | 振动熵缩放因子。 |
| `cv_scale` | `scl_cv`, `sclCV` | CV 缩放因子；当前只记录 provenance，不计算 CV/CP。 |
| `freq_floor` | `frequency_floor`, `low_freq` | 计算振动项前把低于该 cm-1 阈值的正频率抬高。 |
| `qrrho_cutoff` | `qrrho_threshold`, `interp_cutoff` | qRRHO 低频熵插值阈值，cm-1。 |
| `qrrho_alpha` | `qrrho_exponent` | qRRHO 阻尼指数。 |
| `symmetry` | `symmetry_number`, `sigma` | 转动对称数。 |
| `ensemble_energy_key` | `energy_key`, `free_energy_key` | `thermo ensemble` 使用的能量 key；默认 `G`。 |
| `ensemble_report` | `ensemble_report_path`, `report`, `report_output`, `report_path` | `thermo ensemble` 的可选文本报告路径。 |
| `dry_run` | `dry-run` | 只打印计划写入，不读取频率日志或创建输出。 |

### `[workflow]`

控制一键工作流。

| 键 | 别名 | 含义 |
| --- | --- | --- |
| `source` | `pipeline` | `run`、`sample`、`thermo` 或 `isostat`。 |
| `output` | `cluster_output` | 最终聚类输出。 |
| `report` | `report_output`, `report_path` | 最终 `isostat` 报告。 |
| `isomers_output` | `intermediate_output` | `source = "run"` 或 `source = "thermo"` 的中间输出。 |
| `sample_output` | `sampled_output` | `source = "sample"` 的中间输出。 |

其他 source 和 `isostat` 选项来自 `[run]`、`[sample]`、后端配置段和
`[thermo]`、`[isostat]`。
使用 `source = "thermo"` 时会先做内置 RRHO/qRRHO 回写，再做 `isostat`。当外部
Shermo/脚本已经把校正自由能标签写回 `[isostat].input` 指向的 XYZ 时，可使用
`source = "isostat"` 做纯后处理。

### `[scheduler]`

控制 `run` 和 `workflow --source run` 的执行层。`local` 使用本机 worker pool；
`slurm` 和 `pbs` 会生成 array job 脚本，每个 array task 调用
`sayukiclus run-worker` 执行一个 frame。

| 键 | 别名 | 含义 |
| --- | --- | --- |
| `kind` | `type`, `scheduler` | `local`, `slurm`, 或 `pbs`。 |
| `submit` | 无 | 为 true 时准备脚本后立即调用 `sbatch`/`qsub`。 |
| `collect` | 无 | 为 true 时从已完成 frame 目录收集 `isomers.xyz`。 |
| `array_throttle` | `throttle`, `max_running` | Slurm/PBS array 同时运行任务上限。 |
| `queue` | `partition` | Slurm partition 或 PBS queue。 |
| `account` | `project` | Slurm account 或 PBS project/account。 |
| `time` | `walltime` | 单个 array task walltime；普通用户建议改用 `[resources].walltime`。 |
| `mem` | `memory` | 单个 array task 内存；普通用户建议改用 `[resources].memory_per_job`。 |
| `cpus_per_task` | `ncpus`, `cores_per_task` | 单个 array task CPU 数；普通用户建议改用 `[resources].cores_per_job`。 |
| `nodes` | 无 | 单个 array task 节点数。 |
| `prelude` | `module_load` | worker 执行前插入的 shell 片段，例如 `module load xtb`。 |
| `job_name` | `name` | Slurm/PBS job name。 |
| `bin` | `sayukiclus_bin` | array task 中调用的 SayukiClus binary。 |

并行策略：

- 推荐写 `[resources].cores_per_job`，SayukiClus 会自动映射到当前后端。
- xTB：映射为 `xtb.parallel`，并设置 OMP/MKL/OpenBLAS 线程环境。
- Gaussian：映射为 `gaussian.nprocshared`，并设置 OMP/MKL/OpenBLAS 线程环境。
- ORCA：映射为 `orca.pal`；SayukiClus 默认把 OMP/MKL/OpenBLAS 线程压到 `1`，
  避免每个 `%pal` rank 再额外开线程。
- 显式 `scheduler.cpus_per_task` 或 `[resources].cores_per_job` 不能小于后端并
  行数。

### `[sample]`

控制 `sayukiclus sample` 和 `workflow --source sample`。

| 键 | 别名 | 含义 |
| --- | --- | --- |
| `input` | `input_path` | 采样输入 XYZ。 |
| `output` | `output_path` | 收集后的采样 XYZ。 |
| `workdir` | `work_root` | sample 工作根目录。 |
| `engine` | 无 | `crest` 或 `ase-md`。 |
| `setup` | `before_run` | sample 命令前执行的共享 shell 片段。 |
| `sample_stride` | `trajectory_stride`, `stride` | 写出 sampled XYZ 前，保留第一帧并每 N 帧保留一帧。 |
| `threads` | `t` | 传给 sampler 的线程数；普通用户建议改用 `[resources].cores_per_job`。 |
| `charge` | 无 | 分子电荷。 |
| `uhf` | 无 | 未成对电子数。 |
| `collect` | 无 | `conformers`, `rotamers`, `both`。 |
| `conformers_output` | `conformer_output`, `conf_output` | 单独 conformer 输出。 |
| `rotamers_output` | `rotamer_output`, `rot_output` | 单独 rotamer 输出。 |
| `dry_run` | `dry-run` | 只打印采样命令。 |
| `resume` | 无 | 复用已有采样输出。 |
| `keepdir` | `keep_dir` | 给 CREST 传 `--keepdir`。 |
| `crest_input` | `crest_input_path`, `input_toml` | CREST TOML input 快捷键。 |
| `crest_cinp` | `cinp`, `constraints` | CREST constraint input 快捷键。 |
| `crest_runtype` | `runtype`, `run_type` | CREST runtype 快捷键。 |
| `ase_python` | `ase_python_bin` | ASE-MD Python/shell 命令。 |
| `ase_script` | `ase_runner`, `ase_bridge` | ASE 采样脚本。 |
| `ase_output` | `ase_sample_output`, `ase_sampled_output` | ASE-MD workdir 内输出文件。 |
| `ase_args` | 无 | 追加给 ASE 脚本的原始参数。 |
| `ase_temperature` | `ase_temperature_k`, `temperature`, `temperature_k` | ASE-MD 温度 metadata/env 值。 |
| `ase_timestep` | `ase_timestep_fs`, `timestep`, `timestep_fs` | ASE-MD timestep metadata/env 值。 |
| `ase_friction` | `friction`, `thermostat_friction`, `langevin_friction` | ASE-MD friction metadata/env 值。 |
| `ase_model` | `model`, `model_label`, `calculator` | ASE-MD 模型/calculator 标签。 |
| `ase_seed` | `seed`, `random_seed`, `rng_seed` | ASE-MD 随机种子。 |
| `ase_device` | `device`, `accelerator`, `backend_device` | ASE-MD device 标签。 |

### `[crest]`

CREST 采样选项：

建议把 CREST 3 的 method、charge/uhf、溶剂、动力学和 cregen 细节写进
`[crest].input` 指向的原生 TOML。`[sample]` 里的 `charge/uhf` 会以命令行形式
覆盖 CREST TOML，仅在临时覆盖时使用。

| 键 | 别名 | 含义 |
| --- | --- | --- |
| `bin` | `crest_bin` | CREST 可执行程序或命令前缀。 |
| `setup` | `before_run` | CREST 命令前执行的 shell 片段，适合设置 `CREST_HOME`、xTB 路径或 source 环境。 |
| `args` | `crest_args` | 最后追加的原始 CREST 参数。 |
| `input` | `input_toml`, `toml` | 复制到 workdir 的 CREST TOML input。 |
| `cinp` | `constraints`, `constraint_input` | 复制到 workdir 的 CREST 约束输入。 |
| `fix_atoms` | `fixed_atoms`, `crest_fix_atoms` | 在复制/生成的 `--cinp` 文件中生成 `$fix` atoms block。 |
| `constrain_atoms` | `constraint_atoms`, `constrained_atoms`, `crest_constrain_atoms` | 生成 `$constrain` atoms block。 |
| `force_constant` | `constraint_force_constant`, `constrain_force_constant` | 生成 `$constrain` block 的 force constant。 |
| `wall` | `wall_sphere`, `sphere`, `wall_radius` | 生成球形 `$wall`；可用 `auto` 或 Bohr 单位数值半径。 |
| `wall_atoms` | `wall_atom_list`, `wall_selection` | 生成 `$wall` 使用的原子选择；默认 `all`。 |
| `wall_potential` | `potential` | 生成 `$wall` 使用的 potential 名称；默认 `logfermi`。 |
| `cma` | `center_mass`, `center_of_mass` | 添加 `$cma`，用于以原点为中心的 wall setup。 |
| `runtype` | `run_type` | `v3`, `v4`, `nci`, `entropy`, `screen`, `mdopt`。 |

### `[xtb]`

建议把约束、固定原子、scan、wall/constrain 和高级优化 block 写进 xTB 原生
xcontrol 文件，再用 `input` 或 `xcontrol` 引用；`gfn`、`opt_level`、`solvent`
这些键适合做常见短配置或临时覆盖。

| 键 | 别名 | 含义 |
| --- | --- | --- |
| `bin` | `xtb_bin` | xTB 可执行程序。 |
| `setup` | `before_run` | xTB 命令前执行的 shell 片段，例如账号本地的 `XTBHOME`/`PATH` 设置。 |
| `args` | `xtb_args` | 最后追加的原始 xTB 参数。 |
| `gfn` | 无 | xTB GFN level。 |
| `opt_level` | `opt` | xTB 优化等级。 |
| `acc` | 无 | SCC accuracy。 |
| `etemp` | 无 | 电子温度。 |
| `cycles` | 无 | 优化 cycles。 |
| `parallel` | 无 | xTB `-P` 进程数；高级覆盖，普通用户建议改用 `[resources].cores_per_job`。 |
| `solvent_model` | 无 | `alpb` 或 `gbsa`。 |
| `solvent` | 无 | 隐式溶剂名。 |
| `solvent_reference` | 无 | 额外 solvation reference token。 |
| `input` | `xcontrol` | xTB input/xcontrol 文件。 |
| `namespace` | 无 | xTB namespace。 |
| `strict` | 无 | 传 xTB `--strict`。 |
| `copy_input` | `copy` | 传 xTB `--copy`。 |
| `no_restart` | `norestart` | 传 xTB `--norestart`。 |

### `[orca]`

| 键 | 别名 | 含义 |
| --- | --- | --- |
| `bin` | `orca_bin` | ORCA 可执行程序。 |
| `setup` | `before_run` | ORCA 命令前执行的 shell 片段，适合设置 `ORCA_HOME`、`PATH` 和 `LD_LIBRARY_PATH`。 |
| `input` | `input_name`, `input_file` | 生成的 ORCA 输入文件名。 |
| `template` | `template_file`, `input_template` | 外部 ORCA `.inp` 模板；支持 `{charge}`, `{multiplicity}`, `{input_xyz}`, `{coordinates}`, `{pal}`。 |
| `keywords` | `simple_input` | ORCA simple input 行。 |
| `blocks` | `extra_blocks` | 额外 ORCA blocks。 |
| `pal` | `nprocs`, `parallel` | ORCA `%pal` nprocs；高级覆盖，普通用户建议改用 `[resources].cores_per_job`。 |

### `[gaussian]`

| 键 | 别名 | 含义 |
| --- | --- | --- |
| `bin` | `gaussian_bin` | Gaussian 可执行程序。 |
| `setup` | `before_run` | Gaussian 命令前执行的 shell 片段，适合 source `g16.profile`。 |
| `input` | `input_name`, `input_file`, `gjf` | 生成的 Gaussian 输入文件名。 |
| `template` | `template_file`, `input_template` | 外部 Gaussian `.gjf` 模板；支持 `{charge}`, `{multiplicity}`, `{coordinates}`, `{mem}`, `{nproc}`, `{nprocshared}`, `{chk}`。 |
| `route` | `keywords` | Gaussian route section。 |
| `title` | 无 | Gaussian title section。 |
| `link0` | `link0_lines` | 额外 Link 0 行。 |
| `extra_sections` | `extra_section`, `sections` | 坐标后的额外 section。 |
| `mem` | `memory` | `%Mem`。 |
| `nprocshared` | `nproc`, `parallel`, `threads` | `%NProcShared`/`%NProc`；高级覆盖，普通用户建议改用 `[resources].cores_per_job`。 |
| `chk` | `checkpoint` | `%Chk`；设为 `none` 或空字符串可关闭。 |
| `no_chk` | `no_checkpoint` | 为 true 时关闭 `%Chk`。 |

### `[mopac]`

| 键 | 别名 | 含义 |
| --- | --- | --- |
| `bin` | `mopac_bin` | MOPAC 可执行程序。 |
| `setup` | `before_run` | MOPAC 命令前执行的 shell 片段。 |
| `input` | `input_name`, `input_file`, `mop` | 生成的 MOPAC 输入文件名。 |
| `keywords` | `keyword_line` | MOPAC keyword line。 |
| `title` | `comment` | MOPAC title/comment。 |
| `extra_lines` | `extra_section`, `extra_sections` | 坐标后的额外行。 |

### `[openbabel]`

| 键 | 别名 | 含义 |
| --- | --- | --- |
| `bin` | `obabel_bin`, `openbabel_bin` | Open Babel 可执行程序。 |
| `setup` | `before_run` | Open Babel 命令前执行的 shell 片段。 |
| `args` | `obabel_args` | 最后追加的原始 Open Babel 参数。 |
| `gen3d` | 无 | 传 `--gen3d`。 |
| `add_hydrogens` | `hydrogens`, `h` | 传 `-h`。 |
| `delete_hydrogens` | `delete_h`, `d` | 传 `-d`。 |
| `minimize` | `minimise` | 传 `--minimize`。 |
| `ff` | `forcefield`, `force_field` | 力场。 |
| `steps` | 无 | 最小化步数。 |
| `crit` | `criterion` | 最小化收敛阈值。 |
| `sd` | `steepest_descent` | 使用 steepest descent。 |
| `newton` | `newton2num` | 使用 Newton2Num。 |
| `log` | 无 | 打印最小化日志。 |

### `[maple]`

`[maple]` 配置 `run --backend maple`。

| 键 | 别名 | 含义 |
| --- | --- | --- |
| `bin` | `maple_bin` | MAPLE 可执行程序或 wrapper 命令。 |
| `setup` | `before_run` | MAPLE 命令前执行的 shell 片段，适合 module load、conda/venv 激活或 GPU 环境变量。 |
| `input` | `input_name`, `input_file`, `inp` | 生成的 MAPLE 输入文件名。 |
| `model` | 无 | `#model` header。 |
| `task` | `job`, `run_type` | MAPLE task：`sp`、`opt` 或 `freq`；TS/IRC/scan 不支持。 |
| `device` | 无 | 可选 `#device` header。 |
| `opt_method` | `method` | MAPLE 优化 `method` 参数。 |
| `opt_level` | `level` | MAPLE 优化收敛 `level` 参数。 |
| `opt_max_iter` | `max_iter`, `cycles` | MAPLE 优化 `max_iter` 参数。 |
| `args` | `maple_args` | 输入文件名后追加的原始 MAPLE CLI 参数。 |

### `[ase]`

`[ase]` 同时作用于 `run --backend ase` 和 `sample --engine ase-md`。

| 键 | 别名 | 含义 |
| --- | --- | --- |
| `python` | `python_bin`, `ase_python` | Python/shell 命令。 |
| `setup` | `before_run` | ASE bridge 或 ASE-MD 命令前执行的 shell 片段，适合 conda/venv 激活。 |
| `script` | `runner`, `bridge` | ASE 脚本路径。 |
| `result` | `result_xyz`, `output` | run bridge 结果 XYZ。 |
| `energy_regex` | 无 | run bridge 能量 regex。 |
| `energy_unit` | `energy_units`, `unit` | run bridge 能量单位。 |
| `args` | `sample_args`, `ase_args` | ASE-MD 采样参数。 |
| `sample_output` | `sampled_output`, `ase_sample_output` | ASE-MD 采样输出。 |
| `sample_temperature` | `sample_temperature_k`, `temperature`, `temperature_k` | ASE-MD 温度 metadata/env 值。 |
| `sample_timestep` | `sample_timestep_fs`, `timestep`, `timestep_fs` | ASE-MD timestep metadata/env 值。 |
| `sample_friction` | `friction`, `thermostat_friction`, `langevin_friction` | ASE-MD friction metadata/env 值。 |
| `sample_model` | `model`, `model_label`, `calculator` | ASE-MD 模型/calculator 标签。 |
| `sample_seed` | `seed`, `random_seed`, `rng_seed` | ASE-MD 随机种子。 |
| `sample_device` | `device`, `accelerator`, `backend_device` | ASE-MD device 标签。 |

### `[ase_sample]`

`[ase_sample]` 只覆盖 ASE-MD sampling。

| 键 | 别名 | 含义 |
| --- | --- | --- |
| `python` | `python_bin`, `ase_python` | Python/shell 命令。 |
| `setup` | `before_run` | 只用于 ASE-MD sampling 的 shell 片段；会追加在 `[ase].setup` 后面。 |
| `script` | `runner`, `bridge` | ASE 采样脚本。 |
| `output` | `sample_output`, `sampled_output`, `result` | ASE-MD 采样输出。 |
| `args` | `ase_args` | ASE-MD 采样参数。 |
| `temperature` | `temperature_k`, `sample_temperature`, `sample_temperature_k` | ASE-MD 温度 metadata/env 值。 |
| `timestep` | `timestep_fs`, `sample_timestep`, `sample_timestep_fs` | ASE-MD timestep metadata/env 值。 |
| `friction` | `thermostat_friction`, `langevin_friction`, `sample_friction` | ASE-MD friction metadata/env 值。 |
| `model` | `model_label`, `calculator`, `sample_model` | ASE-MD 模型/calculator 标签。 |
| `seed` | `random_seed`, `rng_seed`, `sample_seed` | ASE-MD 随机种子。 |
| `device` | `accelerator`, `backend_device`, `sample_device` | ASE-MD device 标签。 |

## CLI 覆盖规则

配置文件先加载，命令行参数后应用。配置文件是可复现的主状态；CLI 覆盖只推荐
用于一次性试验、smoke test、调试或服务器资源差异。例如：

```bash
sayukiclus workflow --config sayuki.toml --xtb-gfn 1 --jobs 16
```

这样可以保留可复用配置，同时快速覆盖某次实验的参数。确认覆盖有价值后，再把
它写回对应阶段的 TOML 文件。

## 路径规则

- 主输入/输出路径可以是相对路径或绝对路径。
- 后端在 frame 目录中生成的输入文件名必须是相对路径，且不能包含 `..`。
- CREST input 和 constraint 文件会被复制到 sample 工作目录。
- ASE bridge 脚本会被复制到 frame 或 sample 工作目录。
