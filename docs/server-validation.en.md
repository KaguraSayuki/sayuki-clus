# Server Validation Guide

Updated: 2026-07-13.

The goal is to validate release binaries, fake backends, real xTB, real g-xTB,
real CREST, and real ASE workflows on servers. The `sayuki` server has passed
release installation smoke, the no-dependency server-validation smoke with the
current dev binary, and dopamine Slurm+xTB+Gaussian optfreq+ORCA single-point
production smokes. Official g-xTB v2.0.1 is installed as the user module
`gxtb/2.0.1`; its closed-shell, open-shell, recipe, and resume smokes passed
with the current dev source. Real CREST sampling has passed through the
dopamine reproduction run, and the ASE CPU-only conda smoke has also passed.
On 2026-06-13, obsolete local `sayukiclus` binaries and old build directories
were removed from the server account so future validation starts from an
explicit release or source-archive install under `~/Work`. Real MAPLE CLI
validation is deferred until a machine with a usable MAPLE environment is
available.

## Acceptance Status

- [x] `v0.4.0-alpha.8` prerelease is the next release target. It skipped the
  target-server confirmation by the maintainer's decision; its CREST `collect`
  and Gaussian template fixes were confirmed on a test server with Slurm.
- [x] `v0.4.0-alpha.7` fixes ran on a test server with Slurm through the full
  CREST, Gaussian, ORCA, thermochemistry, and final route, including a retry
  after a partial collect.
- [x] Linux `x86_64-unknown-linux-musl` archive is generated and uploaded.
- [x] Installer and release smoke scripts ship with the archive.
- [x] A no-dependency server validation smoke entry point exists:
  `scripts/server-validation-smoke.sh`.
- [x] Install and run the release binary on a no-Rust server.
- [x] Run fake backend smoke on a server.
- [x] Run Slurm/PBS prepare, worker, and collect smoke on a server.
- [x] Run real xTB smoke on a server.
- [x] Install g-xTB v2.0.1 as a versioned module and run real gas-phase g-xTB
  closed-shell/open-shell, recipe, provenance, resume, and Slurm smokes on a
  server.
- [x] Run real ORCA opt/freq smoke on a server.
- [x] Run real Gaussian single-point smoke on a server.
- [x] Run real Gaussian optfreq + ORCA single-point + `thermo combine`
  standard-route smoke on a server.
- [x] Run real CREST sampling smoke on a server.
- [x] Run real CREST 3 TOML passthrough + `--crest-cinp` smoke on a server.
- [x] Run real ASE smoke on a server.
- [ ] Run real MAPLE CLI smoke on a server or workstation with MAPLE installed.

## `sayuki` Validation Record

Date: 2026-06-11.

```text
host: Candle
OS: Ubuntu 24.04.4 LTS, Linux 6.17.0-22-generic, x86_64
Slurm partition: candle
```

Validated backend results:

```text
xTB: 6.7.1, frame execution and collection passed
ORCA: 6.1.1, opt/freq and final single-point stages passed
Gaussian: 16 C.02, single-point and optfreq stages passed
CREST: 3.0.2, sampling and CREGEN-style post-processing passed
CREST TOML+cinp: TOML passthrough and external $fix --cinp smoke passed
Standard route: Gaussian optfreq + ORCA final single point + thermo combine passed
Open Babel: 3.1.1 executable found, --gen3d hung during dopamine input prep
ASE: 3.28.0 in conda env sayukiclus-ase-cpu, CPU-only smoke passed
```

Production-route checks:

```text
Molclus gentor reproduction: 9-frame dopamine traj.xyz, SayukiClus fake-read ok
xTB: CREST-seeded cluster optimization passed
ORCA: opt and freq follow-up stages passed
thermo qRRHO: outputs/isomers.free-energy.xyz, 4 frames
final G cluster: outputs/cluster.free-energy.xyz, 3 frames
Gaussian: CREST-seeded single-point stage passed
summary: outputs/production-summary-crest.txt

Standard Gaussian+ORCA route:
  Gaussian optfreq: passed
  thermo gaussian qRRHO: outputs/isomers.gaussian-thermo.xyz, 3 frames
  ORCA final SP: passed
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

CREST 3.0.2 note:
  External $fix blocks passed through --cinp are accepted. On this server build,
  $constrain and $wall blocks passed through --cinp failed inside CREST's own
  dry parser before SayukiClus collection, so validate those blocks on the
  target CREST build before production use.
```

The full dopamine walkthrough is currently documented in Chinese:
[Dopamine Production Smoke](dopamine-production.zh.md).

Maintenance update on 2026-06-13: older `~/.local/bin/sayukiclus*` binaries
from earlier alpha installs and old source build directories were removed from
the `sayuki` account. The retained validation artifacts live under `~/Work`
for developer inspection; user-facing server validation should install the
target release explicitly before running the smoke scripts.

### g-xTB validation update

Date: 2026-07-13.

```text
upstream release: g-xTB v2.0.1, modified xTB 6.7.1 build 140526
archive sha256: cdfb81164f8d3300fc451dbbf2414528b533e71f7a30ec824b564cd30d6d9e5c
install prefix: ~/Software/gxtb/2.0.1
module: gxtb/2.0.1 (default), conflicts with xtb modules
validation root: ~/Work/sayuki-clus-gxtb-v2.0.1-validation
SayukiClus source: dev base c9f48c8e plus the g-xTB working diff
strict doctor: --gxtb capability passed
closed-shell H2O tight optimization: E=-76.437641532471 Eh, no implicit --uhf 0
triplet O2 tight optimization: E=-150.341004874165 Eh, MULT=3, UHF=2
gxtb-refine recipe: real config-first workflow passed
provenance: E, source_frame=1, and method=gxtb collected
resume: identical command reused without touching run.log and inspect showed reused=1; changed acc reran
gas-phase guard: structured solvent request rejected before execution
Slurm array: job 2010 loaded gxtb/2.0.1, worker/collect passed 1/1 frame
Rust tests: 354 passed, 0 failed on the server
```

## 1. Install The Release Binary

The server does not need `cargo` or `rustc`. Private repositories require
`gh` authentication or `GH_TOKEN`.

```bash
gh auth login
scripts/install-release.sh v0.4.0-alpha.8 --prefix ~/.local --force
~/.local/bin/sayukiclus --version
```

Manual download:

```bash
gh release download v0.4.0-alpha.8 \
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
sayukiclus doctor --backend xtb --xtb-bin xtb --input traj.xyz --strict --probe-executables
sayukiclus run -i traj.xyz -o xtb-isomers.xyz --backend xtb --first 1 --jobs 1
sayukiclus isostat -i xtb-isomers.xyz -o xtb-cluster.xyz --report xtb-isostat.txt
```

Acceptance:

- [ ] `doctor` finds xTB.
- [ ] `frame_000001/run.log` shows a normal xTB finish.
- [ ] `xtb-isomers.xyz` comments contain energies.

### 5.1. g-xTB gas-phase smoke

Use the official g-xTB-enabled xTB binary and do not add ALPB/GBSA settings:

```bash
module load gxtb/2.0.1
GXTB_BIN="$(command -v xtb)"
sayukiclus doctor --backend xtb --xtb-method gxtb --xtb-bin "$GXTB_BIN" --input traj.xyz --strict --probe-executables
sayukiclus run -i traj.xyz -o gxtb-isomers.xyz --backend xtb --xtb-method gxtb --xtb-bin "$GXTB_BIN" --first 1 --jobs 1
sayukiclus isostat -i gxtb-isomers.xyz -o gxtb-cluster.xyz --report gxtb-isostat.txt
```

On servers without that module, set `GXTB_BIN` to the explicit path of an
official g-xTB-enabled xTB binary instead.

Acceptance:

- [x] `doctor` reports that the executable advertises `--gxtb`.
- [x] The rendered closed-shell command does not contain an implicit `--uhf 0`.
- [x] A triplet test renders `--uhf 2` and completes with `MULT=3`, `UHF=2`.
- [x] `gxtb-isomers.xyz` contains `E=`, `source_frame=`, and `method=gxtb`.
- [x] An identical command reuses the completed frame without touching
  `run.log`; a changed command does not reuse it.
- [x] The generated `gxtb-refine` recipe completes a real config-first run.
- [x] A Slurm array worker loads `gxtb/2.0.1`, executes one real frame, and
  collects with `ok=1`, `failed=0`.

## 6. CREST Smoke

CREST is a sampling workflow, so it belongs under `sample`, not
`run --backend crest`.

```bash
sayukiclus doctor --crest --no-plan --strict --probe-executables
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
sayukiclus doctor --ase --backend ase --ase-python "$ASE_PY" --ase-script my_ase_bridge.py --input traj.xyz --strict --probe-executables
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
  --strict \
  --probe-executables
```

Acceptance:

- [x] Python can import ASE and the target calculator.
- [x] The script writes `ase.xyz` or the selected `--ase-result`.
- [x] The log contains parseable energy, preferably `ASE_ENERGY=<eV>`.

Reproduction command from `sayuki`:

```bash
cd <ase-smoke-workdir>
ASE_PY=~/Software/anaconda3/envs/sayukiclus-ase-cpu/bin/python

sayukiclus doctor --source run --backend ase --ase --strict --probe-executables \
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

- [x] `doctor --no-plan` performs static executable checks without requiring
  input XYZ.
- [x] `doctor --config sayuki.toml --strict` is for real pre-run config/input
  checks.
- [x] `doctor --crest --no-plan --strict --probe-executables` checks that CREST
  can be called.
- [x] `doctor --ase` checks ASE Python/script visibility and planning;
  `--probe-executables` explicitly enables an isolated `import ase` version
  probe for direct Python executables.
- [ ] `doctor` cannot prove a real chemistry job will converge; small smoke
  jobs are still required.
