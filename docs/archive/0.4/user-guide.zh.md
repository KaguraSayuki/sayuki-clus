# 用户指南

> 本页写于 SayukiClus 0.4。1.0 取消了这里描述的项目文件、stage 和 `plan`、`submit`、`collect`、`final` 等命令；1.0 的用法见 [快速开始](../../quickstart.zh.md) 和 [任务参考](../../job-reference.zh.md)。本页关于 `isostat`、`gen`、`thermo` 的内容仍然有效。

这份指南记录常用流程。完整教学顺序见 [SayukiClus 手册](manual.zh.md)，精确选
项见 [CLI 参考](cli-reference.zh.md)。

## 用 Agent 进行计算

从源码检出安装时，将完整的 `skills/sayukiclus` 文件夹放入 Agent 客户端的技能目录。如果选用的发布版本带有 `sayukiclus-skill.zip`，将压缩包直接解压到技能目录。DeepSeek Harness（dsh）对应的入口为 `~/.dsh/skills/sayukiclus/SKILL.md`，同目录应有随包提供的 `references/`。

在 dsh 聊天框输入 `/sayukiclus`，后接空格和任务。例如“/sayukiclus 用 ligand.xyz 准备 CREST 构象初筛。先问我在哪算、给多少资源、用什么方法，到预览为止。”也可以只查已有作业，或授权连续执行指定阶段并设定帧数上限。CLI 和计算后端由用户在选定的计算主机上提供。

## 用菜单代替下面的流程

下面的流程都可以不记命令：把分子文件和提交脚本上传到一个文件夹，输入 `sayukiclus`，按提示操作。详见[手册 1.3 节](manual.zh.md)。

## 流程 1：快速 CREST/xTB 粗筛

需要便宜的第一批构象时使用：

```bash
sayukiclus new --quick quick-job
cd quick-job
cp /path/to/molecule.gjf .
$EDITOR 00-crest-xtb.toml   # 设置 [sample].input = "molecule.gjf"
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

初始坐标输入可以是 XYZ 文件、Gaussian/GaussView 输入文件(`.gjf`)，或含内联
`* xyz charge multiplicity` 坐标块的 ORCA 输入文件(`.inp`)。如果默认的
`input.xyz` 不存在，交互式 `check`、`plan` 和 `go` 会列出顶层候选坐标文件，
并把选择结果写入任务文件中的 `[sample].input`。

检查：

- `outputs/cluster.crest-screened.xyz`
- `outputs/isostat.crest-screened.txt`
- 阶段失败时看 `.sayukiclus/crest-xtb/` 日志。

适合：

- 检查输入是否合理；
- 快速 population 过滤；
- 在昂贵 DFT 前准备更小的构象集。

不适合：

- 最终自由能排序；
- 替代 Gaussian/ORCA 频率或单点阶段。

## 流程 2：标准 Gaussian/ORCA 生产路线

默认生产路线：

```bash
sayukiclus new molecule-job
cd molecule-job
cp /path/to/molecule.gjf .
$EDITOR 00-crest-100c.toml   # 设置 [sample].input = "molecule.gjf"
$EDITOR templates/gaussian-pbe0-631gdp-dcm.gjf
$EDITOR templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp
sayukiclus check
sayukiclus plan crest
sayukiclus go crest
sayukiclus submit gaussian-optfreq
sayukiclus status
sayukiclus collect gaussian-optfreq
sayukiclus submit orca-final-sp
sayukiclus status orca-final-sp
sayukiclus collect orca-final-sp
sayukiclus final --dry-run
sayukiclus final
```

阶段逻辑：

| 阶段 | 为什么存在 | 主要输出 |
| --- | --- | --- |
| `crest` | 便宜采样和粗筛构象。 | `outputs/cluster.crest-screened.xyz` |
| `gaussian-optfreq` | 优化并计算频率校正。 | `outputs/isomers.gaussian-optfreq.xyz` |
| `orca-final-sp` | 计算更高等级单点能。 | `outputs/isomers.orca-sp-final.xyz` |
| `final` | ORCA 能量 + Gaussian 校正，再按 `G` 排序。 | `outputs/cluster.final-free-energy.xyz` |

提交前总是先跑：

```bash
sayukiclus check
sayukiclus plan <stage>
```

队列任务结束后：

```bash
sayukiclus status
sayukiclus status <stage>
sayukiclus collect <stage>
```

项目级 `status` 表会显示每个阶段的调度器、已记录任务编号、队列状态、本地帧摘
要、产物是否存在和建议下一步。队列查询是尽力而为的；如果登录节点不能运行队列
命令（`squeue` 或 `qstat`），可以用 `sayukiclus status --no-query` 只读取本地
SayukiClus 状态。

如果阶段仍在运行，但某个帧卡住：

```bash
sayukiclus stop <stage> --frame 12
```

如果 `status` 显示失败帧：

```bash
sayukiclus retry <stage>
sayukiclus collect <stage>
```

收集到有用证据或确认重试路径后，可以用归档命令或清理命令管理生成的帧沙箱：

```bash
sayukiclus archive <stage>
sayukiclus clean <stage>
```

两个命令默认只预览，并且必须传入强制执行选项（`--force`）才会移动或删除帧目
录。

## 流程 3：单 TOML 任务文件

小型方法测试或自定义单阶段任务可以这样跑：

```bash
sayukiclus init --template xtb
$EDITOR sayuki.toml
sayukiclus check --config sayuki.toml
sayukiclus plan sayuki.toml
sayukiclus go sayuki.toml
```

TOML 文件是长期任务状态。CLI flag 只是临时覆盖：

```bash
sayukiclus plan sayuki.toml --jobs 1
sayukiclus go sayuki.toml --resume
```

需要固定 shell 入口时：

```bash
sayukiclus script write --config sayuki.toml --output run-sayuki.sh
./run-sayuki.sh --dry-run
```

## 流程 4：生成初始结构

构象空间主要由扭转角决定时，使用扭转生成命令（`gentor`）：

```toml
[gentor]
input = "molecule.gjf"
output = "traj.xyz"
auto_torsions = true
rotor_mode = "chemical"  # 简单模式（simple）、RDKit 风格模式（rdkit-like）、RDKit 严格模式（rdkit-strict）或化学模式（chemical）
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

需要片段装配时，使用片段装配命令（`genmer`）：

```toml
[genmer]
fragments = ["host.xyz", "guest.xyz"]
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

```bash
sayukiclus seed assemble --config genmer-host-guest.toml
```

然后把生成的 `traj.xyz` 交给后端阶段。

## 流程 5：导入或组合热化学

用 `thermo gaussian` 或 `thermo orca` 读取频率日志并写入热化学标签。标准高等
级单点 + 低等级频率校正路线用 `thermo combine`。来自 Shermo、GoodVibes 或本地
脚本表格时用 `thermo import`。

关键用户决策是最终排序能量 key。按自由能排序时使用 `G`：

```bash
sayukiclus isostat \
  -i outputs/isomers.final-free-energy.xyz \
  -o outputs/cluster.final-free-energy.xyz \
  --energy-key G \
  --report outputs/isostat.final-free-energy.txt
```

生成的生产项目中，`sayukiclus final` 已经包含这个最终链。

需要复核结果时，加上 `--html isostat.html`，把这一个文件拷回本地即可。它会显示
能量、布居、每个簇的 3D 叠合，以及簇数随阈值的变化。详见手册的
[isostat 结果文件](manual.zh.md#441-结果文件阈值扫描和-html-报告)。

## 命令怎么选

| 任务 | 使用 |
| --- | --- |
| 正常生产项目 | `new`, `check`, `plan`, `go`, `submit`, `collect`, `archive`, `clean`, `final` |
| 单任务文件 | `init`，然后 `plan sayuki.toml` 和 `go sayuki.toml` |
| 调试生成的项目 | `stage`, `workflow`, `doctor`, `inspect` |
| 生成候选结构 | `seed torsion` 或 `seed assemble` |
| 直接测试逐帧后端 | `run` |
| 直接测试采样 | `sample` |
| 直接清理构象集 | `isostat` |
| 直接做热化学回写 | `thermo` |

## 下一步读什么

- [手册](manual.zh.md)：完整用户解释。
- [配置说明](config.zh.md)：TOML 字段和兼容说明。
- [后端说明](backends.zh.md)：后端行为和限制。
- [故障排查](troubleshooting.zh.md)：常见失败。
