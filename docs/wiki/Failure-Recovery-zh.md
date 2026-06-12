# 失败恢复

SayukiClus 保持帧执行独立，因此失败结构可以单独检查和重试，不需要丢掉已经成
功的工作。

相关页面：[核心概念](Core-Concepts-zh)、[生产工作流](Production-Workflows-zh)、
[后端](Backends-zh)。

## 运行前

先做预检查和预览：

```bash
sayukiclus check
sayukiclus plan <stage>
```

提交大型任务前，检查生成的原生输入和计划命令。失败的预览比失败的队列分配便
宜得多。

## 调度器生命周期

调度器阶段是异步的：

```text
submit -> 调度器数组作业 -> 每帧 run-worker -> 状态文件 -> collect
```

提交阶段：

```bash
sayukiclus submit gaussian-optfreq
```

队列任务结束后收集：

```bash
sayukiclus collect gaussian-optfreq
sayukiclus status gaussian-optfreq
```

`collect` 读取每帧状态并写出阶段输出构象集。它不会自己提交新的队列任务。

## 检查失败

如果阶段报告失败帧：

```bash
sayukiclus status gaussian-optfreq
```

检查帧工作目录：

```text
.sayukiclus/.../frame_000123/
```

常用文件：

| 文件 | 用途 |
| --- | --- |
| `input.xyz` | 交给后端的几何。 |
| `run.log` | 后端标准输出/错误或捕获的命令输出。 |
| 生成的 `.gjf`、`.inp`、`.mop` 等 | 原生后端输入。 |
| `status.json` | SayukiClus 帧状态记录。 |

## 重试失败帧

只重试失败帧：

```bash
sayukiclus retry gaussian-optfreq
sayukiclus collect gaussian-optfreq
```

重试路径复用项目阶段定义，并针对失败的原始帧编号。成功帧不需要重新计算。

## 常见原因

| 现象 | 先检查 |
| --- | --- |
| 缺少输出构象集 | 调度器结束后是否运行了 `collect`？ |
| 大量帧立刻失败 | 可执行程序缺失、`PATH` 错误或模板损坏。 |
| 单个帧反复失败 | 检查该帧的 `run.log` 和原生输入。 |
| 能量缺失 | 后端输出中没有预期能量模式。 |
| 几何缺失 | 后端没有写出配置指定的结果 XYZ。 |
| 调度器任务运行了但没有帧状态 | 调度器脚本或 worker 路径错误。 |

## 不建议的做法

不要把手动编辑帧目录当作主要恢复策略。使用 `status`、`retry` 和 `collect`，
这样清单和来源记录才能保持一致。

如果原生输入模板错误，先修正模板或任务文件，跑一个小测试，再重试受影响阶段。
