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
数组模式 -> 调度器数组作业 -> 每帧 run-worker -> 状态文件 -> collect
池模式   -> 一个调度器任务 -> run-pool -> 帧 worker -> 状态文件 -> collect
```

数组模式是默认值。共享集群上每次新提交都可能长时间排队时，池模式通常更适合
Gaussian 或 ORCA 这类长阶段。池模式中，一个 Slurm/PBS 任务申请整个阶段的资
源，SayukiClus 只在这个分配内启动配置允许数量的帧 worker。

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

## 观察和停止卡住的帧

调度器任务仍在运行时，用状态命令查看：

```bash
sayukiclus status
sayukiclus status gaussian-optfreq
```

项目总览会显示已记录的任务编号和尽力查询的队列标签。运行中（`running`）和等
待中（`pending`）表示调度器仍能看到任务；不在队列中（`not-in-queue`）通常表
示任务已经完成或离开调度器历史；查询不可用（`query-unavailable`）表示登录节
点不能运行队列命令。只想读取本地状态时使用 `--no-query`。

运行中的帧目录里会有心跳文件。如果某个后端优化震荡、难以收敛或明显卡住，只
停止这个帧：

```bash
sayukiclus stop gaussian-optfreq --frame 123
```

停止命令（`stop`）写入取消标记，不提交新任务，也不删除队列任务。运行中的
worker 会按低频共享文件系统检查来响应这个标记，默认间隔由
`SAYUKICLUS_CANCEL_POLL_SECONDS` 控制，为 30 秒。尚未开始的帧会在池监督器轮
到它时立即取消。

停止单个帧不会丢掉已经成功的帧，也不会取消整个池分配。调度器任务退出后，先
运行 `collect`；如果这些已取消或失败帧仍值得恢复，再只对它们运行 `retry`。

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
| run-root `scheduler.json` | 调度器提交状态、原始提交输出、解析出的任务编号和收集摘要。 |

## 重试失败帧

只重试失败帧：

```bash
sayukiclus retry gaussian-optfreq
sayukiclus collect gaussian-optfreq
```

重试路径复用项目阶段定义，并针对失败的原始帧编号。成功帧不需要重新计算。

## 归档或清理帧沙箱

失败帧目录里经常有有用证据：原生输入文件、后端日志和调度器 worker 状态。移
动或删除前先预览：

```bash
sayukiclus archive gaussian-optfreq
sayukiclus clean gaussian-optfreq
```

归档命令（`archive`）会把选定的帧沙箱移动到归档目录。清理命令（`clean`）会
删除它们。两个命令默认选择失败、已取消和失联帧，并且都必须传入强制执行选项
（`--force`）才会修改文件系统。若状态记录成功但配置的结果文件已经消失，使用
缺少结果选项（`--missing-result`）。只有在收集完成并且确实想释放旧成功帧目录
占用的磁盘空间时，才使用成功状态选项和时间过滤，例如 `--ok --older-than N`。

## 常见原因

| 现象 | 先检查 |
| --- | --- |
| 缺少输出构象集 | 调度器结束后是否运行了 `collect`？ |
| 大量帧立刻失败 | 可执行程序缺失、`PATH` 错误或模板损坏。 |
| 单个帧反复失败 | 检查该帧的 `run.log` 和原生输入。 |
| 单个帧疑似卡住 | 用 `status` 查看，检查 `heartbeat.json` 和 `run.log`，然后运行 `stop STAGE --frame N`。 |
| 能量缺失 | 后端输出中没有预期能量模式。 |
| 几何缺失 | 后端没有写出配置指定的结果 XYZ。 |
| 调度器任务运行了但没有帧状态 | 调度器脚本或 worker 路径错误。 |

## 不建议的做法

不要把手动编辑帧目录当作主要恢复策略。使用状态命令（`status`）、重试命令
（`retry`）、收集命令（`collect`）、归档命令（`archive`）和清理命令
（`clean`），这样清单和来源记录才能保持一致。

如果原生输入模板错误，先修正模板或任务文件，跑一个小测试，再重试受影响阶段。
