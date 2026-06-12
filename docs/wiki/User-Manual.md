# SayukiClus User Manual

This wiki page is a compact copy of the user path. The versioned repository
manual remains the canonical source:

- https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/manual.en.md
- https://github.com/KaguraSayuki/sayuki-clus/blob/dev/docs/manual.zh.md

## 1. Quick Start

Install:

```bash
gh auth login
scripts/install-release.sh latest --prefix ~/.local --force
```

Create a standard project:

```bash
sayukiclus new molecule-job
cd molecule-job
cp /path/to/input.xyz input.xyz
sayukiclus check
sayukiclus plan crest
```

Run:

```bash
sayukiclus go crest
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
sayukiclus submit orca-final-sp
sayukiclus collect orca-final-sp
sayukiclus final --dry-run
sayukiclus final
```

## 2. Core Files

| File | Meaning |
| --- | --- |
| `sayuki.project.toml` | Project index with stage names and task files. |
| `00-*.toml`, `01-*.toml` | Stage task files for SayukiClus orchestration. |
| `templates/*` | Native backend inputs. |
| `input.xyz` | Single structure input for generated projects. |
| `traj.xyz` | Candidate structures for per-frame runs. |
| `isomers.xyz` | Collected optimized or evaluated ensemble. |
| `cluster.xyz` | Final filtered and sorted ensemble. |
| `.sayukiclus/` | Work directories, logs, manifests, and scheduler state. |

## 3. Production Commands

| Command | Meaning |
| --- | --- |
| `new` | Create a production project. |
| `check` | Strict preflight checks. |
| `status` | List stages or failed frames. |
| `plan` | Dry-run a stage or task file. |
| `go` | Run a local stage or task file. |
| `submit` | Submit a scheduler-backed stage. |
| `collect` | Collect a submitted stage. |
| `retry` | Retry failed frames. |
| `final` | Run the standard final free-energy cleanup chain. |

## 4. Troubleshooting Loop

Before a large job:

```bash
sayukiclus check
sayukiclus plan <stage>
```

After scheduler jobs finish:

```bash
sayukiclus collect <stage>
sayukiclus status <stage>
```

If frames failed:

```bash
sayukiclus retry <stage>
sayukiclus collect <stage>
```

When backend details are needed, inspect the frame `run.log` under
`.sayukiclus/`.
