# 组内 Gaussian/ORCA 标准生产流程示例

这个目录把一条常见的生产链拆成可复用阶段：

1. CREST/GFN2-xTB 在 100 C、DCM 中采样。
2. 保留 Boltzmann 权重大于 5% 的构象。
3. Gaussian PBE0-D3(BJ) optfreq，默认模板适用于多巴胺这类只含 1-3 周期元素的体系：全体系使用 6-31G(d,p)，IEFPCM/DCM。
4. ORCA wB97M-V/def2-TZVPP SMD/DCM single point。
5. `thermo gaussian` + `thermo combine` 拼接 ORCA 单点能和 Gaussian 频率校正，再按 `G` 做最终 `isostat`。

最快用法：

```bash
cp -R examples/lab-production my-job
cd my-job
cp /path/to/your/input.xyz input.xyz

# 必看：按你的体系确认 Gaussian 模板；多巴胺默认模板不用改基组分组。
$EDITOR templates/gaussian-pbe0-631gdp-dcm.gjf

# 可选：按服务器 CREST 版本修正 --nrun/--mdlen 等 raw args。
$EDITOR 00-crest-100c.toml

bash run-fast.sh crest-dry-run
bash run-fast.sh crest
bash run-fast.sh gaussian-dry-run
bash run-fast.sh gaussian-submit
# 等 Slurm Gaussian array 完成：
bash run-fast.sh gaussian-collect
bash run-fast.sh orca-dry-run
bash run-fast.sh orca-submit
# 等 Slurm ORCA array 完成：
bash run-fast.sh orca-collect
bash run-fast.sh final
```

如果你已经在交互式计算节点上运行 CREST，`crest` 步会直接占用当前节点；如果要通过
Slurm 包一层，可以用 `srun -c 96 bash run-fast.sh crest` 或把 `[crest].bin`
改成站点 wrapper。

注意事项：

- `00-crest-100c.toml` 里的 `--mdlen 10000` 是按“采样长度 10000”写的占位项；
  不同 CREST 版本可能叫法不同，实际以本机 `crest --help` 为准。SayukiClus
  目前只把总线程数传给 CREST；“24 条 MTD、每条 MTD 8 核”这类更细的分配请写在
  `[crest].args` 或站点 wrapper 中。
- 当前默认 Gaussian 模板是多巴胺/轻元素版本。若体系含第四周期及以后元素，
  再把 Gaussian route 改为 `PBE0/GenECP ...`，并在 GenECP basis/ECP 区只写
  实际出现的第四周期及以后元素使用 `SDD`；1-3 周期元素仍放在 `6-31G(d,p)`
  组里。不要把 Si/P/S/Cl 这类第三周期元素放进 SDD 组。
- ORCA 模板里 `%maxcore 10000` 是“每核 10000 MB”，配合 24 核约 240 GB。
- 这里展示的是流程模板，不宣称任何化学结论；质子化态、溶剂模型、频率尺度因子和
  qRRHO 参数仍需按项目设定确认。
