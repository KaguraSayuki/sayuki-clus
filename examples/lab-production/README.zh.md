# 组内 Gaussian/ORCA 标准生产流程示例

> **这是 SayukiClus 0.4 的项目示例。** 1.0 不再用项目和阶段文件：`sayukiclus new molecule.xyz` 生成一个 `job.toml`，`sayukiclus go` 逐步运行。这里的文件保留为 0.4 标准项目模板的原样记录：`sayukiclus dev migrate` 按它们的取值把 `new` 或 0.4 菜单生成的项目转成 `job.toml`，测试也用它们构造 0.4 项目。下面的用法属于 0.4，要用 SayukiClus 0.4 运行。

这个目录把一条常见的生产链拆成可复用阶段：

1. CREST/GFN2-xTB 在 100 C、DCM 中采样。
2. 在 6 kcal/mol 能量窗口内，按能量保留累积布居达到 99% 的构象。
3. Gaussian PBE0-D3(BJ) optfreq，默认模板适用于多巴胺这类只含 1-3 周期元素的体系：全体系使用 6-31G(d,p)，IEFPCM/DCM。
4. `workflow --source thermo` 从 Gaussian 频率日志写出 `G=`，并按 `G` 做 Gaussian
   热化学排序；不想再算高精度单点时，到这一步即可收尾。
5. 可选 ORCA wB97M-V/def2-TZVPP SMD/DCM single point。
6. `thermo combine` 拼接 ORCA 单点能和 Gaussian 频率校正，再按 `G` 做最终 `isostat`。

不想记命令时，在这个文件夹里输入 `sayukiclus`，按菜单提示操作，下面的文件和命令都不用手动处理。

最快用法：

```bash
sayukiclus new my-job
cd my-job
cp /path/to/your/molecule.gjf .
$EDITOR 00-crest-100c.toml   # 设置 [sample].input = "molecule.gjf"

# 必看：这些文件里的体系信息和集群设置都是示例值。
$EDITOR templates/crest-imtd-gc-100c.toml             # chrg、uhf、溶剂
$EDITOR 01-gaussian-optfreq.toml                      # charge、multiplicity、队列、内存
$EDITOR 02-orca-final-sp.toml                         # charge、multiplicity、队列、内存
$EDITOR templates/gaussian-pbe0-631gdp-dcm.gjf        # 方法、基组、溶剂
$EDITOR templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp  # 方法、基组、溶剂

sayukiclus check
sayukiclus plan crest
sayukiclus go crest
sayukiclus plan gaussian-optfreq
sayukiclus submit gaussian-optfreq
# 等 Slurm Gaussian array 完成：
sayukiclus collect gaussian-optfreq
sayukiclus go gaussian-thermo
# 如果只需要 Gaussian optfreq 热化学结果，到这里读取 outputs/cluster.gaussian-thermo.xyz。
sayukiclus plan orca-final-sp
sayukiclus submit orca-final-sp
# 等 Slurm ORCA array 完成：
sayukiclus collect orca-final-sp
sayukiclus final --dry-run
sayukiclus final
```

`final` 等价于顺序执行 `gaussian-thermo -> combine-free-energy -> final-isostat`。
`run-fast.sh` 是同一流程的脚本版本，需要外层包装时使用。

如果你已经在交互式计算节点上运行 CREST，`go crest` 会直接占用当前节点；如果要通过
Slurm 包一层，可以用 `srun -c 96 sayukiclus go crest` 或把 `[crest].bin`
改成站点 wrapper。模板里的 `[crest].mtd_routes = 12` 会传给 CREST `-nmtd 12`；
`threads_per_route = 8` 用于校验/推导总 `-T 96`。CREST 没有独立的每条 MTD
绑核参数，实际线程分配仍由 CREST 内部逻辑和 Slurm 请求共同决定。

注意事项：

- 初始坐标文件可以是 XYZ、Gaussian/GaussView 输入文件(`.gjf`)，或含内联
  `* xyz charge multiplicity` 坐标块的 ORCA 输入文件(`.inp`)。如果你没有手
  动改 `00-crest-100c.toml`，交互式 `sayukiclus check` 或 `sayukiclus plan
  crest` 会列出顶层候选坐标文件并写回 `[sample].input`。
- 这套示例故意让 SayukiClus 只管流程、路径、资源和收集，让 CREST/xTB/Gaussian/
  ORCA 尽量读自己的原生输入文件。CREST 3 细节在
  `templates/crest-imtd-gc-100c.toml`；如果你另设 xTB 预优化阶段，可用
  `templates/xtb-preopt.xcontrol` 并在对应阶段写 `[xtb].input = ".../xtb-preopt.xcontrol"`。
- 电荷和多重度写在 `templates/crest-imtd-gc-100c.toml`、`01-gaussian-optfreq.toml`
  和 `02-orca-final-sp.toml` 三处。它们与 `.gjf`/`.inp` 输入不一致时，`check` 会报错。
- `check` 查不到 `crest` 时报错；`g16` 和 `orca` 由 `[scheduler].prelude` 在作业里
  加载，登录节点查不到时只显示 `WARN`。
- CREST 阶段的 `chrg/uhf` 放在 `templates/crest-imtd-gc-100c.toml`，不要同时在
  `[sample]` 里写 `charge/uhf`，否则命令行参数会覆盖 CREST TOML。
- `00-crest-100c.toml` 不设 `-mdlen`，由 CREST 按分子大小和柔性决定长度。固定长度的
  单位是 ps，不随分子大小变化，写长了小分子也可能跑几天。需要固定长度或其他 CREST
  flag 时写进 `[crest].args`；SayukiClus 已建模 `mtd_routes -> -nmtd` 和总 `-T` 推导。
- 当前默认 Gaussian 模板是多巴胺/轻元素版本。若体系含第四周期及以后元素，
  再把 Gaussian route 改为 `PBE1PBE/GenECP ...`，并在 GenECP basis/ECP 区只写
  实际出现的第四周期及以后元素使用 `SDD`；1-3 周期元素仍放在 `6-31G(d,p)`
  组里。不要把 Si/P/S/Cl 这类第三周期元素放进 SDD 组。
- ORCA 模板里 `%maxcore 10000` 是“每核 10000 MB”，配合 24 核约 240 GB。
- 除 CREST/xTB 粗筛阶段外，只要 XYZ comment 里已有 `G=` 等热化学量，默认排序会优
  先使用热化学能；`energy_key = "E"` 只应显式留给 CREST/xTB 这类没有热化学量的
  阶段。
- 这里展示的是流程模板，不宣称任何化学结论；质子化态、溶剂模型、频率尺度因子和
  qRRHO 参数仍需按项目设定确认。
