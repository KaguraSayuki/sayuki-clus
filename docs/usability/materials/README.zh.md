# 可用性测试材料

这里是 `docs/usability-test.zh.md` 第 3 节里用公开分子准备的材料。三轮测试（M0 基线、各 beta、1.0.0 发布前）都用同一份，不要改。确实要改时，在规程第 10 节记一笔。

| 任务 | 文件 | 内容 |
| --- | --- | --- |
| T1 | `T1/dopamine.gjf` | 多巴胺，中性单重态 |
| T2 | `T2/phenol.xyz`、`T2/water.xyz` | 苯酚、水各一个分子 |
| T5 | `T5/pea-4-*.gjf` | 8 个对位取代苯乙胺：H、F、Cl、Br、CH3、OCH3、OH、NO2 |

`.gjf` 按 GaussView 保存的样子写：路由行是它默认的 `# opt b3lyp/6-31g(d)`，标题是 `Title Card Required`。这不是题目要求的方法，参与者要按题目自己改，这正是 T1 要观察的一点。

## 怎么做出来的

结构按标准键长、键角搭出初猜，再用 GFN2-xTB 优化（ORCA 6.1.1 的 `XTB2 Opt`，通过 `sayukiclus run --backend orca`），每个都正常收敛，键连接和初猜一致。只是起点，参与者的路线里还会再做构象搜索和优化，所以不需要更好的方法。

## 不在这里的材料

- T3 的系综：对 `T5/pea-4-OMe.gjf` 的结构跑 CREST 3.0.2（GFN-FF，373.15 K，ALPB 水），取 `crest_rotamers.xyz` 的 125 帧，注释行只留能量，和 `crest_conformers.xyz` 的写法一样。0.4 的 `isostat` 读不了 `crest_rotamers.xyz` 原来的注释行（能量后面还有权重和 `!`），T3 测的不是这个，所以改了写法。文件有 160 KB，和快照放在一起。
- T1 后半段、T4、T6 的项目快照：里面有计算日志，按规程第 9 节放在组内存储上，不进仓库。快照用便宜的方法算，做法见规程第 3 节。
