# 故障排查

## `cargo: command not found`

使用本机 Rust 绝对路径：

```bash
/Users/hikarisakurai/.cargo/bin/cargo test
```

服务器使用 release binary 时不需要 Cargo。

## `--command is required unless a backend preset supplies one`

你运行了 `run`，但既没有提供通用命令，也没有选择已知后端。添加 `--command`，
或把 `--backend` 设为 `xtb`、`orca`、`gaussian`、`mopac`、`ase` 或
`openbabel`。

## `expected sample output not found`

采样命令运行了，但没有生成预期输出。

检查：

- `.sayukiclus/sample-*` 下的 `sample.log`
- CREST 输出名：`crest_conformers.xyz` 或 `crest_rotamers.xyz`
- ASE 输出路径：`SAYUKICLUS_OUTPUT` 或 `--ase-output`

## `result XYZ not found`

某个 frame 命令结束了，但没有写出配置的结果文件。

检查：

- 失败 `frame_XXXXXX` 目录中的 `run.log`
- `--result-xyz`
- 后端默认结果名，如 `xtbopt.xyz`、`orca.xyz`、`gaussian.xyz`、
  `mopac.xyz`、`ase.xyz`、`obabel.xyz`

## 能量缺失或不对

使用带捕获组的 `--energy-regex`：

```bash
--energy-regex 'FINAL ENERGY = ([-+0-9.EeDd]+)'
```

如果捕获值不是 Hartree，把 `--energy-unit` 设为 `hartree`、`kcal/mol`、
`kj/mol` 或 `ev`。

Gaussian post-HF 和 TDDFT 的常见输出已有默认覆盖，但特殊方法仍可能需要自定
义 regex。

## Gaussian frame 失败

日志包含 `Error termination` 时该 frame 会失败。检查：

```bash
sayukiclus inspect .sayukiclus/run-... --failed
cat .sayukiclus/run-.../frame_000001/run.log
```

checkpoint 文件按 Gaussian 行为和 `%Chk` 设置保留；如果不想写 checkpoint，
使用 `--gaussian-no-chk`。

## Topology filter 删太多结构

`--topology-check filter` 会比较键连图。对于柔性体系、配位变化或特殊半径情
况，可以尝试：

```bash
--topology-check off
--topology-scale 1.35
--topology-reference input.xyz
```

## 私有 release 下载失败

私有仓库需要先认证：

```bash
gh auth login
gh auth status
```

或使用 token：

```bash
export GH_TOKEN=...
scripts/install-release.sh v0.2.0-alpha.1 --prefix ~/.local --force
```

## 服务器没有 Rust

使用 release binary：

```bash
scripts/install-release.sh v0.2.0-alpha.1 --prefix ~/.local --force
sayukiclus --version
```

除非明确想源码编译，否则不要在服务器上跑 `cargo`。

## 正式跑服务器前先检查

```bash
sayukiclus workflow --config sayuki.toml --dry-run
sayukiclus doctor --config sayuki.toml --strict
```

dry run 应该显示预期命令和工作目录。

如果只是确认服务器有没有后端程序、暂时没有输入文件，用：

```bash
sayukiclus doctor --backend xtb --no-plan --strict
sayukiclus doctor --crest --no-plan --strict
```

真正的验收步骤见 [服务器验证手册](server-validation.zh.md)。
