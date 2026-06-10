# CREST/xTB 快速粗筛模板

这个目录只做 CREST/GFN2-xTB 采样和初筛，不进入 Gaussian 或 ORCA。

最快用法：

```bash
cp -R examples/lab-quick my-quick-job
cd my-quick-job
cp /path/to/input.xyz input.xyz

$EDITOR templates/crest-imtd-gc-100c.toml
$EDITOR 00-crest-xtb.toml

bash run-quick.sh dry-run
bash run-quick.sh run
```

结果：

- `outputs/sampled.crest-100c.xyz`：CREST 收集到的构象。
- `outputs/cluster.crest-pop5.xyz`：按 xTB 电子能、5% Boltzmann 权重和结构阈值筛选后的代表构象。
- `outputs/isostat.crest-pop5.txt`：筛选报告。

这个模板适合快速判断构象空间和后续 QC 任务规模。Gaussian/ORCA 阶段应使用完整
`lab-gaussian-orca` 模板；从 Gaussian/ORCA optfreq 开始，只要已经写出 `G=` 等热化学量，
排序就应按热化学数据进行。
