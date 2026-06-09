# Shermo 与热化学回写设计草案

更新日期：2026-06-08。

SayukiClus 当前不能替代 Shermo。这个文档只定义未来如何和 Shermo 或其他热化
学校正工具互操作，让自由能可以进入 `isostat` 排序和报告。

## 当前边界

- [x] `run` 可以从日志中用 `--energy-regex` 抽取一个数并写入 XYZ comment。
- [x] `isostat` 可以按 XYZ comment 中的能量聚类和排序。
- [x] `workflow --source isostat` 可以把已有 XYZ 的纯后处理写进配置文件或 wrapper。
- [x] `recipe write final-free-energy` 提供外部 `G=` 回写后的最终排序模板。
- [x] SayukiClus 不计算 ZPE。
- [x] SayukiClus 不计算热校正、熵、焓或 Gibbs 自由能。
- [x] SayukiClus 不处理 quasi-harmonic correction 或频率缩放。
- [x] SayukiClus 不替代 Shermo 的热化学模型。

## 目标

- [x] 定义稳定的 XYZ comment key。
- [ ] 允许外部 Shermo/脚本把热化学结果回写到 `isomers.xyz`。
- [x] 让用户显式选择 `isostat` 使用电子能、焓或 Gibbs 自由能。
- [ ] 在 report 中记录使用的 energy key、温度、压力和来源。
- [ ] 避免把无模型的 regex 捕获误称为“自由能”。

## 建议 comment key

建议所有能量默认用 Hartree；温度用 K；压力用 atm。

| Key | 含义 |
| --- | --- |
| `E` 或 `energy` | 电子能，Hartree。 |
| `ZPE` | 零点能校正，Hartree。 |
| `Hcorr` | 热焓校正，Hartree。 |
| `Gcorr` | Gibbs 校正，Hartree。 |
| `H` | 总焓，Hartree。 |
| `G` | 总 Gibbs 自由能，Hartree。 |
| `T` | 热化学温度，K。 |
| `P` | 压力，atm。 |
| `freq_scale` | 频率缩放因子。 |
| `thermo_source` | 例如 `Shermo`、`GoodVibes`、`user-script`。 |
| `thermo_model` | quasi-harmonic、RRHO 等模型描述。 |

示例：

```text
E=-400.123456 G=-400.100001 T=298.15 P=1.0 thermo_source=Shermo thermo_model=RRHO
```

## 未来命令形状

先不实现，候选接口如下：

```bash
sayukiclus thermo import \
  -i isomers.xyz \
  -o isomers.gibbs.xyz \
  --table shermo.csv \
  --energy-key G \
  --temperature 298.15 \
  --pressure 1.0

sayukiclus isostat \
  -i isomers.gibbs.xyz \
  -o cluster.gibbs.xyz \
  --energy-key G \
  --report gibbs-isostat.txt

sayukiclus recipe write final-free-energy
sayukiclus workflow --config final-free-energy.toml --dry-run
```

## 数据对齐规则

- [ ] 默认按 frame 顺序对齐。
- [ ] 可选按 `source_frame` 或用户指定 ID 对齐。
- [ ] 若 table frame 数和 XYZ frame 数不同，默认报错。
- [ ] 若缺少 `G` 等目标 key，默认报错。
- [ ] 原始电子能不覆盖；自由能作为新 key 添加。

## 风险

- [ ] 不同程序的标准态、频率缩放和 quasi-harmonic 模型不同。
- [ ] 频率虚频、低频处理和转子近似会显著改变排序。
- [ ] 单点电子能和频率热校正可能来自不同 level，需要在 comment/report 记录。
- [ ] 溶液相自由能标准态修正需要明确写入模型信息。

## 实现顺序

- [x] Phase T1：确定 comment key 和最终排序入口。
- [ ] Phase T2：写 `thermo import`，只支持 frame 顺序对齐。
- [ ] Phase T3：支持 CSV/TSV 表头映射。
- [ ] Phase T4：支持 `source_frame` 对齐和缺失值报告。
- [x] Phase T5：让 `workflow` 文档加入 Shermo interop 推荐流程。
- [ ] Phase T6：在充分验证前不尝试替代 Shermo 本身。
