# SayukiClus 与 Shermo 对照

更新日期：2026-06-10。

本文记录 SayukiClus 现有热化学功能和 Shermo 2.6 的对应关系。结论先说清楚：
SayukiClus 现在是一个工作流内置的 Shermo-like 子集，适合把 ORCA/Gaussian
频率日志中的热校正写回 XYZ、参与 `isostat --energy-key G` 排序，并支持
Gaussian opt/freq 校正加 ORCA 高精度 single-point 的生产路线；它还不是 Shermo
本体的完整替代。

## 真实对照环境

对照使用 `sayuki` 上的 dopamine 标准路线频率日志：

```text
source: dopamine standard-route frequency logs from the sayuki validation run
frequency level: Gaussian 16 C.02, B3LYP/6-31G(d) EmpiricalDispersion=GD3BJ Opt Freq
frames: 3
Shermo: 2.6, 2024-Feb-11
SayukiClus: 当前 dev binary
```

Shermo 2.6 默认参数和 SayukiClus qRRHO 对齐方式：

```bash
Shermo frame.log \
  -noset \
  -T 298.15 \
  -P 1 \
  -sclZPE 1.0 \
  -sclheat 1.0 \
  -sclS 1.0 \
  -ilowfreq 2

sayukiclus thermo gaussian \
  -i outputs/isomers.gaussian-optfreq.xyz \
  -o outputs/isomers.gaussian-thermo.xyz \
  --workdir .sayukiclus/gaussian-optfreq \
  --thermo-model qrrho \
  --freq-scale 1.0 \
  -q
```

这里 `-ilowfreq 2` 是 Shermo 的 Grimme entropy interpolation；SayukiClus
`--thermo-model qrrho` 使用同一类低频熵插值，默认 cutoff 为 `100 cm-1`。Shermo
2.6 的 `intpvib` 阈值来自默认设置，当前版本不接受 `-intpvib` 命令行参数。

## 数值对照

### 默认 scale = 1.0

| Frame | dZPE / Ha | dGcorr / Ha | dG / Ha | dS / J mol-1 K-1 |
| --- | ---: | ---: | ---: | ---: |
| 1 | `+2.78e-7` | `-1.23e-6` | `-2.28e-6` | `+1.44e-2` |
| 2 | `-3.50e-7` | `-1.37e-6` | `-1.37e-6` | `+1.39e-2` |
| 3 | `+1.96e-7` | `-1.56e-6` | `-1.93e-6` | `+1.51e-2` |

其中 `dX = SayukiClus - Shermo`。这个量级说明当前实现和 Shermo 在默认
qRRHO 设置下基本一致；差异主要来自 Shermo 屏幕输出精度、常数/质量/转动量处理
细节，以及低频插值实现细节。

同一批 frame 上，SayukiClus 的 RRHO 与 qRRHO `Gcorr` 差异为：

| Frame | RRHO `Gcorr` - qRRHO `Gcorr` / Ha |
| --- | ---: |
| 1 | `-0.000988` |
| 2 | `-0.000997` |
| 3 | `-0.001221` |

这相当于约 `0.62-0.77 kcal/mol`，说明 dopamine 这种有柔性低频模式的小分子已经
能明显看到 qRRHO 的影响。

### ZPE 与频率缩放

本次 Gaussian 频率级别是 `B3LYP/6-31G(d)` 加 GD3BJ。`6-31G(d)` 等同常写法
`6-31G*`；NIST CCCBDB 的预计算振动频率 scale factor 表中，B3LYP/6-31G* 的频率
缩放因子列为 `0.961`。这不是带 GD3BJ 的专门因子，只能作为近邻参考。Shermo
手册示例中也常用 `sclZPE=0.9806` 作为 B3LYP/6-31G(d) 类任务的 ZPE-only 缩放
示例。

SayukiClus 现在支持 `--zpe-scale`、`--heat-scale`、`--entropy-scale` 和
`--cv-scale`，并保留 `--freq-scale` 作为同时设置四者的快捷方式；Shermo 对应的
四个独立参数是：

```text
sclZPE
sclheat
sclS
sclCV
```

因此有两种不同对照：

1. **Shermo 只设 `sclZPE=0.9806`**：对应 SayukiClus `--zpe-scale 0.9806`。
2. **Shermo 四个 scale 都设 `0.9806`**：对应 SayukiClus `--freq-scale 0.9806`。

实测结果：

| 设置 | Frame | dZPE / Ha | dGcorr / Ha | dG / Ha |
| --- | ---: | ---: | ---: | ---: |
| Shermo 只 `sclZPE=0.9806` | 1 | `-1.36e-8` | `-1.52e-6` | `-2.27e-6` |
| Shermo 只 `sclZPE=0.9806` | 2 | `+2.24e-7` | `-1.79e-6` | `-1.30e-6` |
| Shermo 只 `sclZPE=0.9806` | 3 | `+4.55e-7` | `-1.30e-6` | `-1.97e-6` |
| Shermo 四项 scale 均为 `0.9806` | 1 | `-1.36e-8` | `-1.22e-5` | `-1.28e-5` |
| Shermo 四项 scale 均为 `0.9806` | 2 | `+2.24e-7` | `-1.23e-5` | `-1.19e-5` |
| Shermo 四项 scale 均为 `0.9806` | 3 | `+4.55e-7` | `-1.25e-5` | `-1.26e-5` |

结论：独立 scale 参数已经补齐，可以复刻 Shermo 的 `sclZPE/sclheat/sclS/sclCV`
设置。需要注意的是 SayukiClus 仍不计算 CV/CP；`cv_scale` 只是为了记录和传递
Shermo 设置。

## 功能对照表

| 能力 | Shermo 2.6 | SayukiClus 当前状态 | 状态 |
| --- | --- | --- | --- |
| Gaussian 频率日志输入 | 支持 Gaussian 09/16 `freq` 或 `opt freq` 输出。 | `thermo gaussian` 支持 Gaussian 频率 `run.log`。 | 已实现子集 |
| ORCA 频率日志输入 | 支持 ORCA `freq` 或 `opt freq` 输出。 | `thermo orca` 支持 ORCA 频率 `run.log`。 | 已实现子集 |
| GAMESS-US/NWChem/CP2K/xtb 频率日志输入 | 支持。 | 不计划纳入当前 parser；可用 `thermo import` 接外部表格。 | 未实现/不规划 |
| `.shm` 输入/导出 | 支持 Shermo 私有 `.shm` 格式和 `outshm`。 | 不支持 `.shm`。 | 未实现 |
| 电子能读取 | 从输出文件读取，也可用参数覆盖。 | 从频率阶段 XYZ comment 的 `E` 读取；`thermo combine` 可用 ORCA SP `E`。 | 已实现子集 |
| ZPE/U/H/G 校正 | 输出 ZPE、热校正、总 U/H/G。 | 写入 `ZPE/Ucorr/Hcorr/Gcorr/U/H/G`。 | 已实现 |
| 熵 S | 输出平移/转动/振动/总熵。 | 写入总 `S`，不拆分贡献。 | 部分实现 |
| CV/CP | 输出总量和贡献。 | 不计算、不写回；`cv_scale` 仅作为 provenance。 | 未实现 |
| 分项贡献 | 输出 translation/rotation/vibration/electronic 贡献。 | 不输出分项。 | 未实现 |
| 每个振动模式贡献 | `prtvib` 可输出屏幕或 `vibcontri.txt`。 | 不输出逐模式贡献。 | 未实现 |
| 配分函数 q | 输出多种 q。 | 不输出。 | 未实现 |
| RRHO | `ilowfreq=0`。 | `--thermo-model rrho`。 | 已实现 |
| 低频 raise/floor | `ilowfreq=1`，`ravib`。 | `--freq-floor` 会抬高低频后计算。 | 部分实现 |
| Grimme qRRHO entropy interpolation | `ilowfreq=2`。 | `--thermo-model qrrho`。 | 已实现子集 |
| Minenkov/Otlyotov U+S interpolation | `ilowfreq=3`。 | 不支持。 | 未实现 |
| 低频插值阈值 | `intpvib` 默认 `100 cm-1`，settings 可改。 | `--qrrho-cutoff` 可改。 | 已实现 |
| 独立频率缩放 | `sclZPE`、`sclheat`、`sclS`、`sclCV`。 | `--zpe-scale`、`--heat-scale`、`--entropy-scale`、`--cv-scale`；`--freq-scale` 同时设置四者。 | 已实现 |
| qRRHO 阻尼指数 | Shermo 固定模型实现。 | `--qrrho-alpha` 暴露为参数。 | 已实现/语义不同 |
| 虚频处理为实频 | `imagreal`。 | 记录 `imag_freqs`，不把虚频当实频参与。 | 未实现 |
| 温度/压力单点 | `-T`、`-P`。 | `--temperature`、`--pressure`。 | 已实现 |
| 温度/压力扫描 | 支持范围和步长扫描。 | 不支持扫描；需用户多次运行。 | 未实现 |
| 浓度/标准态修正 | `conc`，可从当前状态到目标浓度。 | `--standard-state molar --concentration` 支持 1 atm 到指定 M。 | 部分实现 |
| 点群自动识别 | 支持。 | 不识别点群。 | 未实现 |
| 转动对称数 | 可自动来自点群，也可指定点群。 | 默认 `symmetry=1`，可手动 `--symmetry`。 | 部分实现 |
| 原子质量策略 | 可读输出、按元素平均质量、最丰同位素、手动改质量。 | 依赖日志/内部元素质量；不提供 mass policy。 | 部分实现 |
| 电子激发贡献 | 支持电子项。 | 目前只处理基态简并为 1 的情况。 | 未实现子集 |
| 多构象权重/ensemble 热力学 | Shermo 可做构象权重和加权热化学。 | `isostat` 可做 Boltzmann 权重，但不做 Shermo 风格 ensemble 热力学平均。 | 部分实现 |
| 外部 CSV/TSV 导入 | Shermo 本体不是这个工作流入口。 | `thermo import` 可导入 Shermo/GoodVibes/脚本表格。 | SayukiClus 额外能力 |
| 高精度 SP + 低精度频率校正 | 需用户手工或脚本组合。 | `thermo combine` 写 `G = E_SP + Gcorr_freq` 并记录 provenance。 | SayukiClus 额外能力 |
| XYZ comment 回写 | Shermo 输出文本，不负责 SayukiClus XYZ pipeline。 | 写回 multi-frame XYZ，直接接 `isostat --energy-key G`。 | SayukiClus 额外能力 |
| Slurm/frame 工作流集成 | 不是 Shermo 目标。 | 与 `run`、`workflow`、`inspect`、`isostat` 集成。 | SayukiClus 额外能力 |

## 当前已实现的 Shermo-like 命令

### `thermo orca` / `thermo gaussian`

已实现：

- 读取 ORCA/Gaussian 频率日志。
- 计算并写回 `ZPE`、`Ucorr`、`Hcorr`、`Gcorr`、`U`、`H`、`G`、`S`。
- 记录 `T`、`P`、`standard_state`、`freq_scale`、`freq_floor`、频率数量和虚频数量。
- 支持 RRHO 与 Grimme-style qRRHO entropy interpolation。
- 支持 Shermo-style 独立 `zpe_scale`、`heat_scale`、`entropy_scale`、`cv_scale`。
- 支持 gas-to-molar 标准态修正。
- 支持 `workflow --source thermo` 后直接 `isostat --energy-key G`。
- 已将本页 dopamine scale=1 对照精简为单元测试 fixture，覆盖 `ZPE`、`Gcorr`、`G` 和 `S` 容差。

未实现：

- Shermo 的所有输入程序 parser。
- `.shm`。
- CV/CP、配分函数、分项贡献、逐振动模式贡献。
- 温度/压力扫描。
- 自动点群和转动对称数。
- 原子质量策略和同位素手工修改。
- `imagreal`。
- Shermo `ilowfreq=3`。
- Shermo 风格 ensemble 热力学平均。
- CV/CP 计算；当前只记录 `cv_scale`。

### `thermo import`

已实现：

- 按 CSV/TSV 表头导入外部 `G`、`H` 等 key。
- 默认按 frame 顺序对齐。
- 可用 `--source-frame` 或 `--align-by <KEY>` 按表格列和 XYZ comment metadata 对齐；显式对齐时允许表格是全集、XYZ 是子集。
- 保留原始 `E`，写入 `thermo_source=external-import`。

未实现：

- 缺失值/重复值的详细报告。
- 单位自动识别和转换；当前约定导入值为 Hartree。

### `thermo combine`

已实现：

- 按 frame 顺序组合高精度 single-point `E` 与频率热校正 `Gcorr`。
- 可用 `--source-frame` 或 `--align-by <KEY>` 按两边 XYZ comment metadata 对齐。
- 默认写 `G = E + Gcorr`。
- 保留 `thermo_correction_engine`、`thermo_correction_model`、`T/P`、频率参数等来源信息。
- 已在 dopamine 标准路线验证：Gaussian optfreq job 705 + ORCA final SP job 708。

未实现：

- 多个 SP level 或多个 correction source 的矩阵式组合。
- 自动检查几何是否真正等价；当前默认顺序模式检查 frame 数，显式对齐模式检查 ID 和 key 是否存在。

## 建议后续优先级

1. 将 Gaussian optfreq -> ORCA single-point -> `thermo combine` 标准路线抽成更顺手的 recipe/template。
2. 增加更多方法/体系的 Shermo 或脚本对比例子。
3. 只在用户明确需要时再考虑 CV/CP、分项贡献、温度扫描和 `.shm`；这些更像
   Shermo 本体能力，不是 SayukiClus 排序工作流的最短路径。

## 参考

- Shermo 2.6 手册：`sayuki:/home/sayuki/Software/Shermo/Shermo_manual_2.6.pdf`
- Shermo 引用：Tian Lu, Qinxue Chen, *Computational and Theoretical Chemistry* 1200, 113249 (2021), DOI: <https://doi.org/10.1016/j.comptc.2021.113249>
- NIST CCCBDB：<https://cccbdb.nist.gov/>
- NIST CCCBDB vibrational scaling factors：<https://cccbdb.nist.gov/vibscalejustx.asp>
