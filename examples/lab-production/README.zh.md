# 组内 Gaussian/ORCA 标准生产流程示例

这个目录把一条常见的生产链拆成可复用阶段：

1. CREST/GFN2-xTB 在 100 C、DCM 中采样。
2. 在 6 kcal/mol 能量窗口内，按能量保留累积布居达到 99% 的构象。
3. Gaussian PBE0-D3(BJ) optfreq，默认模板适用于多巴胺这类只含 1-3 周期元素的体系：全体系使用 6-31G(d,p)，IEFPCM/DCM。
4. `workflow --source thermo` 从 Gaussian 频率日志写出 `G=`，并按 `G` 做 Gaussian
   热化学排序；不想再算高精度单点时，到这一步即可收尾。
5. 可选 ORCA wB97M-V/def2-TZVPP SMD/DCM single point。
6. `thermo combine` 拼接 ORCA 单点能和 Gaussian 频率校正，再按 `G` 做最终 `isostat`。

最快用法：

```bash
cp -R examples/lab-production my-job
cd my-job
cp /path/to/your/molecule.gjf .
$EDITOR 00-crest-100c.toml   # 设置 [sample].input = "molecule.gjf"

# 必看：按你的体系确认 Gaussian 模板；多巴胺默认模板不用改基组分组。
$EDITOR templates/gaussian-pbe0-631gdp-dcm.gjf

# 可选：按服务器 CREST 版本修正 CREST 原生 TOML 和剩余 raw args。
$EDITOR templates/crest-imtd-gc-100c.toml
$EDITOR 00-crest-100c.toml

bash run-fast.sh crest-dry-run
bash run-fast.sh crest
bash run-fast.sh gaussian-dry-run
bash run-fast.sh gaussian-submit
# 等 Slurm Gaussian array 完成：
bash run-fast.sh gaussian-collect
bash run-fast.sh gaussian-thermo
# 如果只需要 Gaussian optfreq 热化学结果，到这里读取 outputs/cluster.gaussian-thermo.xyz。
bash run-fast.sh orca-dry-run
bash run-fast.sh orca-submit
# 等 Slurm ORCA array 完成：
bash run-fast.sh orca-collect
sayukiclus stage run final
```

`stage run final` 等价于顺序执行 `gaussian-thermo -> combine-free-energy ->
final-isostat`。如果你想先审核收尾链，用 `sayukiclus stage dry-run final`。

如果你已经在交互式计算节点上运行 CREST，`crest` 步会直接占用当前节点；如果要通过
Slurm 包一层，可以用 `srun -c 96 bash run-fast.sh crest` 或把 `[crest].bin`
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
- CREST 阶段的 `chrg/uhf` 放在 `templates/crest-imtd-gc-100c.toml`，不要同时在
  `[sample]` 里写 `charge/uhf`，否则命令行参数会覆盖 CREST TOML。
- `00-crest-100c.toml` 里的 `-mdlen 10000` 是按“采样长度 10000 ps”写的占位项；
  sayuki 当前 CREST 3.0.2 帮助中参数名为 `-mdlen/-len`。如果你们本机脚本需要
  更细的 CREST flag，继续放在 `[crest].args` 或站点 wrapper 中；SayukiClus
  已建模 `mtd_routes -> -nmtd` 和总 `-T` 推导。
- 当前默认 Gaussian 模板是多巴胺/轻元素版本。若体系含第四周期及以后元素，
  再把 Gaussian route 改为 `PBE0/GenECP ...`，并在 GenECP basis/ECP 区只写
  实际出现的第四周期及以后元素使用 `SDD`；1-3 周期元素仍放在 `6-31G(d,p)`
  组里。不要把 Si/P/S/Cl 这类第三周期元素放进 SDD 组。
- ORCA 模板里 `%maxcore 10000` 是“每核 10000 MB”，配合 24 核约 240 GB。
- 除 CREST/xTB 粗筛阶段外，只要 XYZ comment 里已有 `G=` 等热化学量，默认排序会优
  先使用热化学能；`energy_key = "E"` 只应显式留给 CREST/xTB 这类没有热化学量的
  阶段。
- 这里展示的是流程模板，不宣称任何化学结论；质子化态、溶剂模型、频率尺度因子和
  qRRHO 参数仍需按项目设定确认。
