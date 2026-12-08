# Shermo 与热化学回写设计草案

更新日期：2026-06-10。

SayukiClus 现在有第一版独立的 ORCA/Gaussian RRHO/qRRHO 热化学回写：
`thermo orca` 和 `thermo gaussian` 可以读取频率任务的 `run.log`，把 `ZPE=`、
`Ucorr=`/`Hcorr=`/`Gcorr=`、`H=`、`G=` 和频率诊断写回 XYZ comment，并让自由能
进入 `isostat` 排序和报告。`thermo import` 也可以从外部 Shermo/GoodVibes/用户
脚本 CSV/TSV 表格导入已经算好的 `G` 等 key。`thermo combine` 用于更标准的
生产路线：Gaussian 低/中等精度 opt+freq 给 `Gcorr`，ORCA 高精度 single-point
给 `E`，然后写出最终 `G = E_ORCA + Gcorr_Gaussian`。它仍不是完整 Shermo parity；
充分真实案例验证和更复杂标准态变体仍在后续范围内；第一版
`thermo ensemble` 已可按 `G` 或指定 energy key 输出 Boltzmann ensemble 报告。解析范围
固定为 SayukiClus 已有主线后端中的 ORCA/Gaussian，不规划 GAMESS/CP2K 等额外
程序 parser。

真实 dopamine Gaussian 频率日志上的 Shermo 2.6 数值对照和完整功能差距表见
[SayukiClus 与 Shermo 对照](shermo-comparison.zh.md)。

## 当前边界

- [x] `run` 可以从日志中用 `--energy-regex` 抽取一个数并写入 XYZ comment。
- [x] `isostat` 可以按 XYZ comment 中的能量聚类和排序。
- [x] `workflow --source isostat` 可以把已有 XYZ 的纯后处理写进配置文件或 wrapper。
- [x] `thermo orca` 提供 ORCA 频率日志到 `G=`/`H=`/`ZPE=` 和诊断标签的第一版 RRHO/qRRHO 回写。
- [x] `thermo gaussian` 提供 Gaussian 频率日志到 `G=`/`H=`/`ZPE=` 和诊断标签的第一版 RRHO/qRRHO 回写。
- [x] `thermo combine` 支持把高精度 single-point `E` 与频率任务 `Gcorr` 按 frame 顺序或 `source_frame`/自定义 key 组合为最终 `G`。
- [x] `workflow --source thermo` 可以先写回自由能标签，再调用 `isostat`。
- [x] `recipe write final-free-energy` 提供 ORCA RRHO/qRRHO 回写后的最终排序模板。
- [x] `recipe write gaussian-optfreq`、`recipe write orca-final-sp` 和
  `recipe write standard-free-energy` 提供 Gaussian optfreq -> ORCA single-point
  -> `thermo combine` -> `isostat --energy-key G` 标准路线模板。
- [x] 支持温度、压力、频率缩放、低频 floor、qRRHO 低频熵插值、gas-to-molar
  标准态修正，以及从 Gaussian/ORCA 日志逐帧读取或手动指定的转动对称数。
- [x] 支持 `thermo import` 从 Shermo/GoodVibes/用户脚本 CSV/TSV 表格按表头导入外部热化学数值，并可按 `source_frame`/自定义 key 对齐。
- [x] 支持 `thermo ensemble` 按 `G` 或指定 energy key 生成 Boltzmann 权重、
  ensemble-average energy 和相对最低点的构象自由能摘要。
- [x] 不把 GAMESS/CP2K 等额外程序 parser 纳入当前项目范围。
- [x] 已用 dopamine Gaussian 频率日志完成第一轮 Shermo 2.6 数值对照。
- [ ] 尚未实现完整 Shermo parity、CV/CP 计算或更复杂标准态变体。

## 目标

- [x] 定义稳定的 XYZ comment key。
- [x] 允许内置 ORCA/Gaussian RRHO/qRRHO 把热化学结果回写到 `isomers.xyz`。
- [x] 允许 Gaussian opt+freq 热校正与 ORCA single-point 电子能组合为最终自由能。
- [x] 允许外部 Shermo/脚本把热化学结果导入并回写到 `isomers.xyz`。
- [x] 让用户显式选择 `isostat` 使用电子能、焓或 Gibbs 自由能。
- [x] 在 `isostat` report 中记录使用的 energy key、thermo 温度、压力和来源。
- [ ] 避免把无模型的 regex 捕获误称为“自由能”。

## 建议 comment key

建议所有能量默认用 Hartree；温度用 K；压力用 atm。

| Key | 含义 |
| --- | --- |
| `E` 或 `energy` | 电子能，Hartree。 |
| `ZPE` | 零点能校正，Hartree。 |
| `Ucorr` | 内能热校正，Hartree。 |
| `Hcorr` | 热焓校正，Hartree。 |
| `Gcorr` | Gibbs 校正，Hartree；包含标准态修正。 |
| `H` | 总焓，Hartree。 |
| `G` | 总 Gibbs 自由能，Hartree。 |
| `Gstdcorr` | 标准态自由能修正，Hartree。 |
| `T` | 热化学温度，K。 |
| `P` | 压力，atm。 |
| `standard_state` | `gas` 或 `molar`。 |
| `concentration_m` | mol/L 浓度。 |
| `standard_state_reference` | 当前为 `ideal-gas`，说明标准态修正来源。 |
| `standard_state_correction_model` | `none` 或 `ideal-gas-pressure-to-concentration`。 |
| `standard_pressure_atm` | 标准态修正使用的压力，atm。 |
| `standard_concentration_m` | 标准态修正使用的浓度，mol/L。 |
| `standard_state_correction_hartree` | 标准态修正，Hartree；与 `Gstdcorr` 同值。 |
| `standard_state_correction_kcal_mol` | 标准态修正，kcal/mol。 |
| `freq_scale` | 频率缩放因子；四个 scale 相同时为数值，不同时为 `mixed`。 |
| `zpe_scale` | ZPE 频率缩放因子，对应 Shermo `sclZPE`。 |
| `heat_scale` | `U(T)-U(0)` / `H(T)-H(0)` 振动热贡献缩放因子，对应 Shermo `sclheat`。 |
| `entropy_scale` | 振动熵缩放因子，对应 Shermo `sclS`。 |
| `cv_scale` | CV 缩放因子，对应 Shermo `sclCV`；当前只记录，不计算 CV/CP。 |
| `freq_floor` | 频率 floor，cm-1。 |
| `freq_total` | 日志中解析到的频率数量。 |
| `freq_positive` | 正频率数量。 |
| `freq_used` | 热化学计算实际使用的频率数量。 |
| `imag_freqs` | 负频率/虚频数量。 |
| `qrrho_freqs` | qRRHO 插值影响的频率数量。 |
| `qrrho_cutoff` | qRRHO 低频熵插值阈值，cm-1。 |
| `qrrho_alpha` | qRRHO 阻尼指数。 |
| `thermo_source` | 例如 `sayukiclus-thermo`、`Shermo`、`GoodVibes`、`user-script`。 |
| `thermo_engine` | `orca`、`gaussian` 等解析来源。 |
| `thermo_model` | `rrho`、`qrrho` 等模型描述。 |
| `thermo_output_key` | 组合自由能写出的目标 key，通常是 `G`。 |
| `thermo_formula` | 组合自由能 key 级公式，例如 `G=E+Gcorr`，用于 final report provenance。 |
| `thermo_formula_detail` | 带方法标签的组合公式，例如 `G=E_ORCA(...)+Gcorr_Gaussian(...)`。 |
| `thermo_sp_label` | single-point 项的方法标签。 |
| `thermo_correction_label` | 热校正项的方法标签。 |
| `thermo_sp_key` | 组合自由能时使用的 single-point 能量 key，通常是 `E`。 |
| `thermo_correction_key` | 组合自由能时使用的热校正 key，通常是 `Gcorr`。 |
| `thermo_correction_engine` | 组合自由能时热校正来自的频率程序，例如 `gaussian`。 |
| `thermo_correction_model` | 组合自由能时热校正模型，例如 `qrrho`。 |
| `source_frame` | 结构最初来自哪一帧；`run` 收集到能量时写入，输入里已经有的值原样保留，所以经过后面每一步都不变，用于 `thermo import/combine --source-frame` 对齐。经过 `isostat` 以后它是在 `isostat` 输入里的位置，不再是 `run` 的帧号。 |
| `run_frame` | 这一步 `run` 自己的帧号，也就是放日志的 `frame_NNNNNN` 目录；`run` 收集到能量时写入。`thermo orca/gaussian` 按它找日志。没有它的旧文件退回 `source_frame`，再退回帧在文件里的位置；用哪个都先核对那个目录里的结构和这一帧的坐标一致，不一致就在工作目录里找坐标一致的那一帧，找不到就报错，不会拿别的构象的频率来算。 |

示例：

```text
E=-400.123456 G=-400.100001 Gcorr=0.023455 Gstdcorr=0.003030 imag_freqs=0 freq_total=42 T=298.15 P=1.0 standard_state=molar concentration_m=1.000000 standard_state_reference=ideal-gas standard_state_correction_model=ideal-gas-pressure-to-concentration standard_concentration_m=1.000000 standard_state_correction_kcal_mol=1.902921 thermo_source=sayukiclus-thermo thermo_engine=orca thermo_model=qrrho
```

## 已实现命令形状

```bash
sayukiclus thermo orca \
  -i outputs/isomers.orca-freq.xyz \
  -o outputs/isomers.free-energy.xyz \
  --workdir .sayukiclus/orca-freq \
  --thermo-model qrrho \
  --qrrho-cutoff 100 \
  --freq-scale 1.0 \
  --zpe-scale 0.9806 \
  --temperature 298.15 \
  --pressure 1.0 \
  --standard-state molar \
  --concentration 1.0

sayukiclus thermo gaussian \
  -i outputs/isomers.gaussian-freq.xyz \
  -o outputs/isomers.gaussian-free-energy.xyz \
  --workdir .sayukiclus/gaussian-freq

sayukiclus thermo combine \
  -i outputs/isomers.orca-sp.xyz \
  --corrections outputs/isomers.gaussian-free-energy.xyz \
  -o outputs/isomers.final-free-energy.xyz \
  --sp-energy-key E \
  --correction-key Gcorr \
  --output-key G \
  --source-frame

sayukiclus workflow --source thermo \
  -i outputs/isomers.orca-freq.xyz \
  --thermo-output outputs/isomers.free-energy.xyz \
  -o outputs/cluster.free-energy.xyz \
  --energy-key G

sayukiclus recipe write final-free-energy
sayukiclus recipe write gaussian-optfreq
sayukiclus recipe write orca-final-sp
sayukiclus recipe write standard-free-energy
sayukiclus workflow --config final-free-energy.toml --dry-run

sayukiclus thermo ensemble \
  -i outputs/isomers.final-free-energy.xyz \
  --energy-key G \
  --report outputs/ensemble.txt
```

## 外部导入命令形状

外部 Shermo/GoodVibes/用户脚本导入已支持 CSV/TSV 表头映射。默认按数据行顺序
对齐 XYZ frame；如果表格包含 `source_frame`、`source_index`、`frame` 或 `index`
列，可以加 `--source-frame` 允许表格是全集、XYZ 是筛选子集。也可以用
`--align-by label` 按自定义 comment metadata 对齐。能量单位约定为 Hartree：

```bash
sayukiclus thermo import \
  -i isomers.xyz \
  -o isomers.gibbs.xyz \
  --table shermo.csv \
  --energy-key G \
  --source-frame

sayukiclus isostat \
  -i isomers.gibbs.xyz \
  -o cluster.gibbs.xyz \
  --energy-key G \
  --report gibbs-isostat.txt
```

## 推荐生产路线

对有 Gaussian 和 ORCA 的生产环境，推荐顺序是：

```text
采样/粗筛 -> xTB 预优化 -> Gaussian opt+freq -> thermo gaussian 写 Gcorr
           -> ORCA 高精度 single-point -> thermo combine 写最终 G
           -> isostat --energy-key G
```

ORCA opt+freq 是没有 Gaussian 或 Gaussian 阶段不合适时的替代路线。纯 Gaussian
路线可以作为最省事的流程，但不应作为推荐的高精度生产主线。

## 数据对齐规则

- [x] 默认按 frame 顺序对齐。
- [x] 可选按 `source_frame` 或用户指定 ID 对齐。
- [x] 若 table frame 数和 XYZ frame 数不同，默认报错。
- [x] 显式对齐时允许表格/校正文件是全集，但当前 XYZ 中每个 frame 都必须匹配到唯一 ID。
- [x] 若缺少 `G` 等目标 key，默认报错。
- [x] 原始电子能不覆盖；自由能作为新 key 添加；`E`/`Energy` 会被拒绝为导入目标 key。
- [x] Shermo 式独立 ZPE、heat、entropy、CV scale factor 已实现；`freq_scale`
  仍可作为统一设置四者的快捷方式。

## 风险

- [ ] 不同程序的标准态、频率缩放和 qRRHO 模型细节不同。
- [ ] 频率虚频、低频处理和转子近似会显著改变排序。
- [x] 单点电子能和频率热校正可能来自不同 level，需要在 comment/report 记录。
- [ ] 溶液相自由能标准态修正需要明确写入模型信息。

## 实现顺序

- [x] Phase T1：确定 comment key 和最终排序入口。
- [x] Phase T2：写第一版 `thermo orca` / `thermo gaussian`，支持 ORCA/Gaussian 频率日志、RRHO/qRRHO 和 frame 顺序/`source_frame` 对齐。
- [x] Phase T3：支持 CSV/TSV 表头映射。
- [x] Phase T4：支持 `source_frame` 对齐和缺失值报告。
- [x] Phase T5：让 `workflow` 文档加入 Shermo interop 推荐流程。
- [x] Phase T5b：支持 high-level SP `E` + low-level freq `Gcorr` 的组合自由能写回。
- [x] Phase T5c：用真实 Gaussian dopamine 频率日志完成 Shermo 2.6 数值对照。
- [x] Phase T5d：支持按指定 XYZ energy key 的第一版 Boltzmann ensemble report。
- [ ] Phase T6：在充分验证前不宣称完整替代 Shermo 本身。
