# Server Validation Guide

Updated: 2026-06-11.

The goal is to validate release binaries, fake backends, real xTB, real CREST,
and real ASE workflows on servers. The `sayuki` server has passed release
installation smoke, the no-dependency server-validation smoke with the current
dev binary, and dopamine Slurm+xTB+Gaussian optfreq+ORCA single-point
production smokes. Real CREST sampling has passed through the dopamine
reproduction run, and the ASE CPU-only conda smoke has also passed.

## Acceptance Status

- [x] `v0.3.0-alpha.1` prerelease is published; the real production smoke on
  `sayuki` used the `v0.2.0-alpha.1` release install plus later `dev` fixes.
- [x] Linux `x86_64-unknown-linux-musl` archive is generated and uploaded.
- [x] Installer and release smoke scripts ship with the archive.
- [x] A no-dependency server validation smoke entry point exists:
  `scripts/server-validation-smoke.sh`.
- [x] Install and run the release binary on a no-Rust server.
- [x] Run fake backend smoke on a server.
- [x] Run Slurm/PBS prepare, worker, and collect smoke on a server.
- [x] Run real xTB smoke on a server.
- [x] Run real ORCA opt/freq smoke on a server.
- [x] Run real Gaussian single-point smoke on a server.
- [x] Run real Gaussian optfreq + ORCA single-point + `thermo combine`
  standard-route smoke on a server.
- [x] Run real CREST sampling smoke on a server.
- [x] Run real CREST 3 TOML passthrough + `--crest-cinp` smoke on a server.
- [x] Run real ASE smoke on a server.

## `sayuki` Validation Record

Date: 2026-06-10.

```text
host: Candle
OS: Ubuntu 24.04.4 LTS, Linux 6.17.0-22-generic, x86_64
Slurm partition: candle
release smoke: v0.2.0-alpha.1 passed
server-validation smoke root:
  ~/sayukiclus-runs/server-validation-20260610-113526
dopamine production smoke root:
  ~/sayukiclus-runs/dopamine-prod-20260610-114104
CREST/gentor reproduction smoke root:
  ~/sayukiclus-runs/dopamine-crest-prod-20260610-143915
ASE CPU smoke root:
  ~/sayukiclus-runs/ase-cpu-smoke-20260610-181426
CREST TOML+cinp smoke root:
  ~/Work/sayukiclus-runs/crest-toml-cinp-fix-smoke-20260611-102643
```

Real backend results:

```text
xTB: 6.7.1, Slurm job 669, 6/6 frames completed
ORCA: 6.1.1, Slurm jobs 677 and 679, opt/freq 2/2 frames completed
Gaussian: 16 C.02, Slurm job 681, SP 2/2 frames completed
CREST: 3.0.2, Slurm job 683, sample 11 frames -> cluster 8 frames
CREST TOML+cinp: Slurm job 715, sample 8 frames -> cluster 7 frames
Standard route: Gaussian optfreq job 705, ORCA final SP job 708, thermo combine
Open Babel: 3.1.1 executable found, --gen3d hung during dopamine input prep
ASE: 3.28.0 in conda env sayukiclus-ase-cpu, CPU-only smoke passed
```

CREST-seeded dopamine follow-up:

```text
Molclus gentor reproduction: 9-frame dopamine traj.xyz, SayukiClus fake-read 9/9 ok
CREST TOML + --crest-cinp smoke:
  binary: dev build installed as ~/.local/bin/sayukiclus 0.3.0-alpha.1
  work root: ~/Work/sayukiclus-runs/crest-toml-cinp-fix-smoke-20260611-102643
  command includes: --crest-input crest-smoke.toml --crest-cinp fix-constraints.inp
  cinp block: $fix atoms: 20,21
  Slurm job 715: COMPLETED, 00:00:07, exit 0:0, 4 CPUs
  outputs/sampled.toml-cinp-fix.xyz: 8 frames
  outputs/cluster.toml-cinp-fix.xyz: 7 frames
  note: CREST 3.0.2 on sayuki accepts $fix via --cinp. In dry parse tests,
        $constrain and $wall blocks passed through --cinp triggered CREST
        internal allocation errors or segfaults before any SayukiClus
        collection step.
xTB: Slurm job 684, 8/8 frames completed
ORCA: Slurm jobs 692 and 698, opt 6/6 and freq 4/4 frames completed
thermo qRRHO: outputs/isomers.free-energy.xyz, 4 frames
final G cluster: outputs/cluster.free-energy.xyz, 3 frames
Gaussian: Slurm job 702, SP 3/3 frames completed
summary: outputs/production-summary-crest.txt

Standard Gaussian+ORCA route:
  Gaussian optfreq job 705: 3/3 frames completed
  thermo gaussian qRRHO: outputs/isomers.gaussian-thermo.xyz, 3 frames
  ORCA final SP job 708: 3/3 frames completed
  thermo combine: outputs/isomers.final-free-energy.xyz, 3 frames
  final combined G cluster: outputs/cluster.final-free-energy.xyz, 3 frames
  failure checks: gaussian-optfreq failed 0, orca-sp-final failed 0
  summary: outputs/production-summary-standard-route.txt

ASE CPU-only smoke:
  conda env: ~/Software/anaconda3/envs/sayukiclus-ase-cpu
  ASE: 3.28.0, NumPy: 2.4.6, Python: 3.11.15
  doctor --ase: passed
  run --backend ase: 1/1 dopamine frame ok, outputs/isomers.ase-lj.xyz
  sample --engine ase-md: 4 sampled frames, outputs/sampled.ase-lj.xyz
  inspect .sayukiclus/ase-run: failed 0
```

The full dopamine walkthrough is currently documented in Chinese:
[Dopamine Production Smoke](dopamine-production.zh.md).

## 1. Install The Release Binary

The server does not need `cargo` or `rustc`. Private repositories require
`gh` authentication or `GH_TOKEN`.

```bash
gh auth login
scripts/install-release.sh v0.3.0-alpha.1 --prefix ~/.local --force
~/.local/bin/sayukiclus --version
```

Manual download:

```bash
gh release download v0.3.0-alpha.1 \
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

If ASE is not installed system-wide but conda is available, create a CPU-only
environment first. The following example uses ASE's built-in Lennard-Jones
calculator only as an interface smoke; it is not a chemistry recommendation.
The repository ships these smoke scripts as `examples/ase_lj_bridge.py` and
`examples/ase_lj_sampler.py`.

```bash
~/Software/anaconda3/bin/conda create -y -n sayukiclus-ase-cpu \
  -c conda-forge python=3.11 ase numpy

ASE_PY=~/Software/anaconda3/envs/sayukiclus-ase-cpu/bin/python
$ASE_PY -c "import ase, numpy; print(ase.__version__); print(numpy.__version__)"
```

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

- [x] Python can import ASE and the target calculator.
- [x] The script writes `ase.xyz` or the selected `--ase-result`.
- [x] The log contains parseable energy, preferably `ASE_ENERGY=<eV>`.

Reproduction command from `sayuki`:

```bash
cd ~/sayukiclus-runs/ase-cpu-smoke-20260610-181426
ASE_PY=~/Software/anaconda3/envs/sayukiclus-ase-cpu/bin/python

sayukiclus doctor --source run --backend ase --ase --strict \
  --input inputs/dopamine.seed.xyz \
  --workdir .sayukiclus/ase-doctor \
  --ase-python "$ASE_PY" \
  --ase-script scripts/ase_lj_bridge.py

sayukiclus run \
  -i inputs/dopamine.seed.xyz \
  -o outputs/isomers.ase-lj.xyz \
  --backend ase \
  --ase-python "$ASE_PY" \
  --ase-script scripts/ase_lj_bridge.py \
  --workdir .sayukiclus/ase-run \
  --first 1 \
  --jobs 1

sayukiclus sample \
  -i inputs/dopamine.seed.xyz \
  -o outputs/sampled.ase-lj.xyz \
  --engine ase-md \
  --ase-python "$ASE_PY" \
  --ase-script scripts/ase_lj_sampler.py \
  --ase-output ase_sampled.xyz \
  --ase-args "--frames 4 --displacement 0.05 --seed 7" \
  --workdir .sayukiclus/ase-sample \
  --threads 1 \
  --charge 0 \
  --uhf 0
```

## `doctor` Boundaries

- [x] `doctor --no-plan` is for executable checks without requiring input XYZ.
- [x] `doctor --config sayuki.toml --strict` is for real pre-run config/input
  checks.
- [x] `doctor --crest --no-plan --strict` checks that CREST can be called.
- [x] `doctor --ase` checks ASE Python/script visibility and ASE run or
  ASE-MD sample planning.
- [ ] `doctor` cannot prove a real chemistry job will converge; small smoke
  jobs are still required.
