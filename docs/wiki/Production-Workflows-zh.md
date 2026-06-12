# 生产工作流

本页说明 SayukiClus 的主要工作流形状，以及什么时候使用它们。精确命令语法请查
版本化 CLI 参考；Wiki 重点解释阶段逻辑。

相关页面：[快速开始](Quick-Start-zh)、[后端](Backends-zh)、[Isostat 构象集清理](Isostat-zh)。

## 选择路线

| 路线 | 适用场景 |
| --- | --- |
| 快速 CREST/xTB | 需要便宜粗筛或方法测试构象集。 |
| 标准 Gaussian/ORCA | 需要 Gaussian 优化/频率校正加 ORCA 高等级单点。 |
| ORCA-only | 希望优化/频率和单点都用 ORCA。 |
| 已有构象集清理 | 已经有带能量标签的多帧 XYZ。 |
| 生成候选结构路线 | 需要先用 `gentor` 或 `genmer` 生成种子。 |

## 快速 CREST/xTB 粗筛

```bash
sayukiclus new --quick quick-job
cd quick-job
cp /path/to/molecule.gjf .
$EDITOR 00-crest-xtb.toml   # 设置 [sample].input = "molecule.gjf"
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

这条路线适合在昂贵 DFT 前使用。它产生：

```text
outputs/cluster.crest-pop5.xyz
```

这个结果不是最终自由能答案，而是由便宜模型缩减后的构象集。

## 标准 Gaussian/ORCA 路线

标准生产路线是：

```text
CREST/GFN2-xTB 采样
Gaussian Opt Freq
ORCA 最终单点
thermo combine
isostat --energy-key G
```

命令：

```bash
sayukiclus new molecule-job
cd molecule-job
cp /path/to/molecule.gjf .
$EDITOR 00-crest-100c.toml   # 设置 [sample].input = "molecule.gjf"
sayukiclus check
sayukiclus plan crest
sayukiclus go crest
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
sayukiclus submit orca-final-sp
sayukiclus collect orca-final-sp
sayukiclus final --dry-run
sayukiclus final
```

最终清理使用由高等级单点能和低等级频率校正组合得到的 `G` 标签。因此写入最终
构象集前，值得先看 `final --dry-run`。

## 调度器阶段

调度器阶段是异步的：

```text
数组模式 -> Slurm/PBS 数组作业 -> 每帧 run-worker -> 状态文件 -> collect
池模式   -> 一个 Slurm/PBS 任务 -> run-pool -> 帧 worker -> 状态文件 -> collect
```

生成的调度器脚本不应该包含后端化学逻辑。它只准备队列执行并调用
数组模式的 `sayukiclus run-worker`，或池模式的 `sayukiclus run-pool`；后端适
配器仍负责创建输入、运行外部程序和解析输出。

站点适合数组任务且调度很快时，用数组模式。希望整个阶段只提交一次调度器任务
时，用池模式。池模式一次申请资源，最多启动配置允许数量的帧 worker，真实核心
隔离仍由 Slurm/PBS 的正常资源分配机制负责。

长阶段：

```bash
sayukiclus submit gaussian-optfreq
# 等队列任务结束
sayukiclus collect gaussian-optfreq
sayukiclus status gaussian-optfreq
```

如果某个正在运行的帧卡住：

```bash
sayukiclus stop gaussian-optfreq --frame 123
```

这个命令只给该帧写入取消标记，不取消整个调度器分配，也不提交替代任务。

如果部分帧失败：

```bash
sayukiclus retry gaussian-optfreq
sayukiclus collect gaussian-optfreq
```

## 已有构象集清理

如果其他程序已经生成带能量标签的多帧 XYZ，可以直接使用 `isostat` 或任务文件：

```bash
sayukiclus isostat \
  -i isomers.xyz \
  -o cluster.xyz \
  --energy-key E \
  --report isostat.txt
```

只有输入中确实有可比较的自由能标签时，才使用 `--energy-key G`。

## 生成候选结构路线

起始构象集还不存在时，使用 [候选结构生成](Candidate-Generation-zh)：

```text
generate gentor/genmer -> traj.xyz -> run/sample/workflow -> isostat
```

生成器不优化，也不排序能量。它们为后续化学计算创建可复现种子。
