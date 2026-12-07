# CREST/xTB 快速粗筛模板

> **这是 SayukiClus 0.4 的项目示例。** 1.0 不再用项目和阶段文件：`sayukiclus new molecule.xyz` 生成一个 `job.toml`，`sayukiclus go` 逐步运行。这里的文件保留为 0.4 标准项目模板的原样记录：`sayukiclus dev migrate` 按它们的取值把 `new` 或 0.4 菜单生成的项目转成 `job.toml`，测试也用它们构造 0.4 项目。下面的用法属于 0.4，要用 SayukiClus 0.4 运行。

这个目录只做 CREST/GFN2-xTB 采样和初筛，不进入 Gaussian 或 ORCA。

不想记命令时，在这个文件夹里输入 `sayukiclus`，按菜单提示操作，下面的文件和命令都不用手动处理。

最快用法：

```bash
sayukiclus new --quick my-quick-job
cd my-quick-job
cp /path/to/molecule.gjf .
$EDITOR 00-crest-xtb.toml   # 设置 [sample].input = "molecule.gjf"，并按机器改线程数

$EDITOR templates/crest-imtd-gc-100c.toml   # chrg、uhf、溶剂

sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

`run-quick.sh` 是同一流程的脚本版本，需要外层包装时使用。

`00-crest-xtb.toml` 里的 96 核 / 12 条路线 / 每条 8 线程是 sayuki 实机示例；
按你的 Slurm 分配改 `[resources.crest].cores_per_job`、`[crest].mtd_routes`
和 `[crest].threads_per_route`，或删掉后两项让 CREST 只按总 `-T` 运行。

初始坐标文件可以是 XYZ、Gaussian/GaussView 输入文件(`.gjf`)，或含内联
`* xyz charge multiplicity` 坐标块的 ORCA 输入文件(`.inp`)。如果你没有手动
修改 `00-crest-xtb.toml`，交互式 `sayukiclus check` 或 `sayukiclus plan
crest-xtb` 会列出顶层候选坐标文件并写回 `[sample].input`。

结果：

- `outputs/sampled.crest-100c.xyz`：CREST 收集到的构象。
- `outputs/cluster.crest-screened.xyz`：按 xTB 电子能、能量窗口、99% 累积布居和结构阈值筛选后的代表构象。
- `outputs/isostat.crest-screened.txt`：筛选报告。

这个模板适合快速判断构象空间和后续 QC 任务规模。Gaussian/ORCA 阶段应使用完整
`lab-gaussian-orca` 模板；从 Gaussian/ORCA optfreq 开始，只要已经写出 `G=` 等热化学量，
排序就应按热化学数据进行。
