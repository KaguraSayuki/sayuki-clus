# 快速开始

本页给出从一个输入结构进入 SayukiClus 项目的最短路径。这里假定服务器上已经可
以调用所需的外部化学程序。

相关页面：[核心概念](Core-Concepts-zh)、[生产工作流](Production-Workflows-zh)、
[失败恢复](Failure-Recovery-zh)。

## 安装发布二进制包

SayukiClus 为没有 Rust 环境的服务器发布 Linux x86_64 压缩包。安装最新预发布版：

```bash
gh auth login
scripts/install-release.sh latest --prefix ~/.local --force
sayukiclus --version
```

安装固定版本：

```bash
scripts/install-release.sh v0.4.0-alpha.3 --prefix ~/.local --force
```

仓库是私有的，所以服务器下载需要已经登录的 GitHub CLI，或设置 `GH_TOKEN`。

## 创建标准项目

```bash
sayukiclus new molecule-job
cd molecule-job
cp /path/to/molecule.gjf .
$EDITOR 00-crest-100c.toml   # 设置 [sample].input = "molecule.gjf"
```

起始坐标可以是 `.xyz`、标准 Gaussian/GaussView 的 `.gjf` 笛卡尔坐标输入，或
含内联 `* xyz charge multiplicity` 坐标的 ORCA `.inp` 文件。如果生成的任务
仍指向不存在的 `input.xyz`，交互式 `check` 或 `plan` 会列出顶层候选坐标文
件，并把选择写入 TOML。

标准项目面向生产路线：

1. CREST/GFN2-xTB 采样和清理。
2. Gaussian 优化和频率计算。
3. ORCA 高等级单点。
4. 最终自由能组合和 `isostat` 清理。

正式运行前，打开生成的原生输入模板，确认方法、基组、溶剂、总电荷、自旋多重
度和资源假设都符合任务。

```bash
$EDITOR templates/gaussian-pbe0-631gdp-dcm.gjf
$EDITOR templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp
```

## 检查和预览

花队列时间前总是先检查：

```bash
sayukiclus check
sayukiclus status
sayukiclus plan crest
```

`check` 会检查缺失文件、断开的阶段链接、缺失外部程序，以及明显的资源/模板冲
突。`status` 显示阶段总览、已记录调度器任务编号、队列标签、本地帧摘要和建议
下一步。`plan` 只打印命令和文件计划，不创建工作目录，也不运行化学程序。

## 运行标准路线

```bash
sayukiclus go crest
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
sayukiclus submit orca-final-sp
sayukiclus collect orca-final-sp
sayukiclus final --dry-run
sayukiclus final
```

重要输出：

```text
outputs/cluster.crest-pop5.xyz
outputs/isomers.gaussian-optfreq.xyz
outputs/isomers.orca-sp-final.xyz
outputs/isomers.final-free-energy.xyz
outputs/cluster.final-free-energy.xyz
```

最终文件按组合自由能标签排序，不只是电子能。

## 快速粗筛

只需要第一轮 CREST/xTB 构象集缩减时，使用快速模板：

```bash
sayukiclus new --quick quick-job
cd quick-job
cp /path/to/molecule.gjf .
$EDITOR 00-crest-xtb.toml
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

这条路线停在 `outputs/cluster.crest-pop5.xyz`。

## 下一步

- 项目文件不熟时，读 [核心概念](Core-Concepts-zh)。
- 修改标准路线前，读 [生产工作流](Production-Workflows-zh)。
- 提交长队列任务前，读 [失败恢复](Failure-Recovery-zh)。
