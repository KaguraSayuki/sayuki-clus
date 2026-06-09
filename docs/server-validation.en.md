# Server Validation Guide

Updated: 2026-06-08.

The goal is to validate release binaries, fake backends, real xTB, real CREST,
and real ASE workflows on servers without a Rust toolchain. Current status:
documentation and release artifacts exist; real server validation is still
pending.

## Acceptance Status

- [x] `v0.2.0-alpha.1` prerelease is published.
- [x] Linux `x86_64-unknown-linux-musl` archive is generated and uploaded.
- [x] Installer and release smoke scripts ship with the archive.
- [x] A no-dependency server validation smoke entry point exists:
  `scripts/server-validation-smoke.sh`.
- [ ] Install and run the binary on a no-Rust server.
- [ ] Run fake backend smoke on a server.
- [ ] Run Slurm/PBS prepare, worker, and collect smoke on a server.
- [ ] Run real xTB smoke on a server.
- [ ] Run real CREST smoke on a server.
- [ ] Run real ASE smoke on a server.

## 1. Install The Release Binary

The server does not need `cargo` or `rustc`. Private repositories require
`gh` authentication or `GH_TOKEN`.

```bash
gh auth login
scripts/install-release.sh v0.2.0-alpha.1 --prefix ~/.local --force
~/.local/bin/sayukiclus --version
```

Manual download:

```bash
gh release download v0.2.0-alpha.1 \
  -R KaguraSayuki/sayuki-clus \
  -p sayukiclus-x86_64-unknown-linux-musl.tar.gz
tar -xzf sayukiclus-x86_64-unknown-linux-musl.tar.gz
install -m 0755 sayukiclus ~/.local/bin/sayukiclus
```

Acceptance:

- [ ] `sayukiclus --version` prints the version.
- [ ] `sayukiclus --help` prints the command list.
- [ ] No server Rust toolchain is used.

## 2. No-Dependency Smoke

The release archive includes `scripts/smoke-release.sh`. Use it to confirm the
binary runs; it is not a real xTB/CREST/ASE chemistry validation.

```bash
SAYUKICLUS_BIN=~/.local/bin/sayukiclus scripts/smoke-release.sh
```

Acceptance:

- [ ] `--version`, `--help`, and basic `isostat` smoke pass.
- [ ] If it fails, record OS, shell, and libc/musl details.

## 3. Minimum Server Validation Smoke

After the binary-level smoke passes, run the broader no-dependency server
validation entry point:

```bash
SAYUKICLUS_BIN=~/.local/bin/sayukiclus scripts/server-validation-smoke.sh
```

This script does not call Rust, xTB, CREST, ASE, Slurm, or PBS submit commands.
It validates:

- config-first `workflow --config sayuki.toml --dry-run` and execution;
- fake `traj.xyz -> isomers.xyz -> cluster.xyz` collection;
- failed-frame recovery through `inspect --failed`, `run --frames`, and
  `run --append`;
- Slurm and PBS script preparation, manual `run-worker` execution, and
  `--scheduler-collect`.

Keep the work directory for inspection when debugging:

```bash
SAYUKICLUS_BIN=~/.local/bin/sayukiclus \
SAYUKICLUS_KEEP_VALIDATION=1 \
scripts/server-validation-smoke.sh
```

Acceptance:

- [ ] The script prints `server validation smoke passed`.
- [ ] `config-first/cluster.xyz` and `config-first/workflow-report.txt` exist
  when the work root is kept.
- [ ] `recovery/failed.txt` records the expected failed frame before rerun.
- [ ] `scheduler-slurm/.sayukiclus/slurm/submit.slurm` and
  `scheduler-pbs/.sayukiclus/pbs/submit.pbs` are generated.
- [ ] The script does not require `cargo`, `rustc`, `sbatch`, `qsub`, xTB,
  CREST, or ASE.

## 4. Manual Fake Backend Smoke

This validates the `traj.xyz -> isomers.xyz -> cluster.xyz` loop without
spending quantum chemistry resources.

```bash
mkdir -p /tmp/sayuki-server-smoke
cd /tmp/sayuki-server-smoke
cat > traj.xyz <<'XYZ'
2
E=-1.0
H 0 0 0
H 0 0 0.74
2
E=-0.9
H 0 0 0
H 0 0 0.76
XYZ

sayukiclus run \
  -i traj.xyz \
  -o isomers.xyz \
  --command "cp input.xyz result.xyz && echo E=-1.0" \
  --result-xyz result.xyz \
  --energy-regex 'E=([-+0-9.]+)' \
  --workdir .sayukiclus/fake \
  --jobs 1

sayukiclus isostat -i isomers.xyz -o cluster.xyz --report isostat.txt
sayukiclus inspect .sayukiclus/fake
```

Acceptance:

- [ ] `isomers.xyz` exists.
- [ ] `cluster.xyz` exists.
- [ ] `inspect` reports successful frames.

## 5. xTB Smoke

Start with environment checks before launching real work.

```bash
sayukiclus doctor --backend xtb --xtb-bin xtb --input traj.xyz --strict
sayukiclus run -i traj.xyz -o xtb-isomers.xyz --backend xtb --first 1 --jobs 1
sayukiclus isostat -i xtb-isomers.xyz -o xtb-cluster.xyz --report xtb-isostat.txt
```

Acceptance:

- [ ] `doctor` finds xTB.
- [ ] `frame_000001/run.log` shows a normal xTB finish.
- [ ] `xtb-isomers.xyz` comments contain energies.

## 6. CREST Smoke

CREST is a sampling workflow, so it belongs under `sample`, not
`run --backend crest`.

```bash
sayukiclus doctor --crest --no-plan --strict
sayukiclus sample \
  -i input.xyz \
  -o crest-sampled.xyz \
  --engine crest \
  --crest-bin crest \
  --crest-runtype v3 \
  --threads 4 \
  --workdir .sayukiclus/crest-smoke
sayukiclus isostat -i crest-sampled.xyz -o crest-cluster.xyz --mode cregen --report crest-isostat.txt
```

Acceptance:

- [ ] `crest_conformers.xyz` or another collectable output exists in the
  sample workdir.
- [ ] `crest-sampled.xyz` is a multi-frame XYZ.
- [ ] `isostat` processes the CREST result.

## 7. ASE Smoke

ASE has two roles: `run --backend ase` for per-frame optimization/single point,
and `sample --engine ase-md` for user-scripted sampling.

```bash
sayukiclus doctor --ase --backend ase --ase-python python3 --ase-script my_ase_bridge.py --input traj.xyz --strict
sayukiclus run \
  -i traj.xyz \
  -o ase-isomers.xyz \
  --backend ase \
  --ase-python python3 \
  --ase-script my_ase_bridge.py \
  --first 1 \
  --jobs 1

sayukiclus doctor --source sample --engine ase-md \
  --input input.xyz \
  --ase-python python3 \
  --ase-script my_ase_sampler.py \
  --strict
```

Acceptance:

- [ ] Python can import ASE and the target calculator.
- [ ] The script writes `ase.xyz` or the selected `--ase-result`.
- [ ] The log contains parseable energy, preferably `ASE_ENERGY=<eV>`.

## `doctor` Boundaries

- [x] `doctor --no-plan` is for executable checks without requiring input XYZ.
- [x] `doctor --config sayuki.toml --strict` is for real pre-run config/input
  checks.
- [x] `doctor --crest --no-plan --strict` checks that CREST can be called.
- [x] `doctor --ase` checks ASE Python/script visibility and ASE run or
  ASE-MD sample planning.
- [ ] `doctor` cannot prove a real chemistry job will converge; small smoke
  jobs are still required.
