# gentor / genmer 风格生成器设计草案

更新日期：2026-06-08。

本阶段不实现生成器代码，只先固定边界。生成器应该是独立模块，不能塞进
`run.rs` 或 backend adapter。

## 总目标

- [ ] `gentor`-like：从单个分子或片段生成初始构象集合。
- [ ] `genmer`-like：从多个片段生成团簇、多聚体、主客体或溶剂化初始结构。
- [ ] 输出统一为 multi-frame `traj.xyz`，交给 `run`、`sample` 或 `isostat`。
- [ ] 所有随机过程必须支持固定 seed，保证任务可复现。

## 非目标

- [x] 本阶段不重写 CREST 的 iMTD-GC。
- [x] 本阶段不把力场或 MLFF 优化逻辑放进生成器。
- [x] 本阶段不让生成器直接调用 Gaussian/ORCA/xTB；优化仍走 `run`。
- [x] 本阶段不把 Shermo/热化学逻辑和生成器混在一起。

## `gentor`-like 扭转构象生成

候选输入：

- [ ] `input.xyz`
- [ ] 可选 torsion 列表，例如 `1-2-3-4`
- [ ] 每个 torsion 的角度步长或候选角度
- [ ] 原子冻结/排除列表
- [ ] 最大 frame 数
- [ ] 随机 seed
- [ ] 碰撞阈值

候选输出：

- [ ] `traj.xyz`
- [ ] `generator-report.txt`
- [ ] comment 中记录 `source=gentor-like`、`seed`、`torsion_id`、`angle`

需要解决的问题：

- [ ] 自动识别可旋转键。
- [ ] 处理环、共轭键、酰胺键和金属配位。
- [ ] 去掉明显碰撞结构。
- [ ] 生成后做轻量去重，避免把重复结构交给昂贵优化。
- [ ] 保持原子顺序不变。

## `genmer`-like 团簇装配

候选输入：

- [ ] 一个或多个片段 XYZ。
- [ ] 每个片段的数量。
- [ ] 盒子、球壳或距离范围。
- [ ] 主体/客体固定规则。
- [ ] 片段间最小距离。
- [ ] 最大尝试次数。
- [ ] 随机 seed。

候选输出：

- [ ] `traj.xyz`
- [ ] `assembly-report.txt`
- [ ] comment 中记录 `source=genmer-like`、`seed`、`fragment_count`

需要解决的问题：

- [ ] 片段刚体随机平移和旋转。
- [ ] 碰撞检查和最小距离检查。
- [ ] 可选中心片段固定。
- [ ] 多组分数量约束。
- [ ] 近似对称或重复装配去重。
- [ ] 大体系输出数量控制。

## 模块边界

建议未来结构：

```text
src/generate.rs
src/generate/gentor.rs
src/generate/genmer.rs
```

CLI 形状待定：

```bash
sayukiclus generate gentor -i input.xyz -o traj.xyz --seed 1
sayukiclus generate genmer --fragment a.xyz --fragment b.xyz -o traj.xyz --seed 1
```

## 实现顺序

- [ ] Phase G1：只支持用户显式 torsion 列表的 `gentor` prototype。
- [ ] Phase G2：加入自动 rotatable bond detection。
- [ ] Phase G3：加入 collision filter 和轻量距离指纹去重。
- [ ] Phase G4：实现单中心多片段 `genmer` prototype。
- [ ] Phase G5：加入多片段数量约束、seed replay 和 assembly report。
- [ ] Phase G6：和 `workflow` 连接为 `generate -> run -> isostat`。
