# 后端

后端是外部程序的薄适配器。它们准备输入文件、运行命令、解析能量、收集几何并
报告状态。它们不隐藏外部程序的科学模型。

相关页面：[核心概念](Core-Concepts-zh)、[生产工作流](Production-Workflows-zh)、
[失败恢复](Failure-Recovery-zh)。

## 后端边界

SayukiClus 对每个后端都问同一组操作问题：

1. 这个帧应该得到什么输入文件？
2. 应该运行什么命令？
3. 应该收集什么输出几何？
4. 应该解析哪条能量信息？
5. 什么算成功或失败？
6. 应该把什么来源记录写入 XYZ 注释？

外部程序仍然负责化学：方法、基组、SCF 行为、溶剂模型、机器学习模型、力场和
原生输入语法。

## 典型角色

| 后端或工具 | 典型角色 |
| --- | --- |
| xTB | 便宜优化和粗筛。 |
| CREST | 通过 `sample` 采样，不是逐帧 `run` 后端。 |
| Gaussian | 优化/频率几何和热校正。 |
| ORCA | 高等级单点或 ORCA-only DFT 路线。 |
| MOPAC | 半经验兼容。 |
| Open Babel | 转换、加氢、三维生成和力场预优化。 |
| ASE | 用户自管 Python 计算器或分子动力学桥。 |
| MAPLE | 命令行单点、优化和频率检查。 |

## xTB

xTB 是便宜优化和粗筛工具。适配器运行 `xtb input.xyz --opt`，收集 `xtbopt.xyz`，
并解析 `TOTAL ENERGY`。

除非科学问题明确接受半经验排序作为答案，否则 xTB 更适合在昂贵方法前使用。

## CREST

CREST 通过 `sample` 暴露。CREST 负责构象或转子生成；SayukiClus 负责复制输入、
可选辅助约束、收集输出和后续排序。

## Gaussian 和 ORCA

标准路线使用 Gaussian 做优化/频率计算，使用 ORCA 做高等级单点。SayukiClus 保
持科学输入的原生形态：

- Gaussian 路线和 link0 设置留在 `.gjf`。
- ORCA 关键词和输入块留在 `.inp`。
- SayukiClus TOML 控制路径、资源、调度器行为和阶段链接。

## ASE 和 MAPLE

ASE 是用户自管 Python 脚本的桥。SayukiClus 设置环境变量并收集脚本输出。它不
嵌入 Python 机器学习包、不下载模型，也不管理 GPU 运行时。

MAPLE 是命令行适配器，支持单点、优化和频率任务。MAPLE 过渡态搜索、IRC、扫
描和 NEB 不是 SayukiClus 后端支持或计划支持的目标。

## 后端检查

大任务前：

```bash
sayukiclus check
sayukiclus plan <stage>
```

直接检查配置：

```bash
sayukiclus doctor --config sayuki.toml --crest
```

`doctor` 是预检查工具。它不能证明大型计算在科学上正确，但能抓到缺失可执行程
序、无效路径、断开的阶段链接，以及一些常见资源/模板冲突。
