# SayukiClus

SayukiClus is an independent Rust CLI for conformer and cluster workflows. It
is inspired by the public Molclus workflow, but it does not depend on Molclus,
BaneTask, BaneLib, or private source code.

The practical loop is:

```text
traj.xyz -> frame jobs -> isomers.xyz -> cluster.xyz
```

SayukiClus keeps work files under the current project, normally
`.sayukiclus/`, so it can be used from arbitrary folders instead of a program
installation directory.

## Status

Latest prerelease: `v0.4.0-alpha.8`.

This alpha fixes what agents ran into when they worked through the usability tasks: `collect` on a CREST stage no longer runs CREST again on the login node, a Gaussian template without its last blank line no longer fails every frame, and `collect` states the imaginary-frequency count of every frame it reads. It also ships the agent skill as `sayukiclus-skill.zip`. Projects made by earlier versions should add `memory_per_job` and `walltime` to the CREST stage's `[resources.crest]`. See the [release notes](docs/releases/v0.4.0-alpha.8.md).

## Quick Start

Install a release binary on a Linux server or a Mac without Rust:

```bash
curl -fsSL https://raw.githubusercontent.com/KaguraSayuki/sayuki-clus/main/scripts/install-release.sh | sh -s -- latest --prefix ~/.local --force
sayukiclus --version
```

The installer picks the build for the machine (Linux x86_64 or arm64, or macOS), checks it against the release's `SHA256SUMS`, installs it into `~/.local/bin` without administrator rights, and runs a short self-test. On Windows, download `sayukiclus-x86_64-pc-windows-msvc.zip` from the release page and unpack it; on Windows on Arm, such as a Snapdragon laptop, download `sayukiclus-aarch64-pc-windows-msvc.zip`. The Windows build is for working with files on your own PC, such as `isostat` and its HTML report, `generate`, and `thermo` on logs copied from the server; commands that run calculation programs are meant for the Linux cluster.

The easiest way to start is the numbered menu. Upload a `.gjf`, `.xyz`, or `.inp` file to a folder on the server, ideally with a job script that works there, then:

```bash
cd my-molecule
sayukiclus
```

It asks a few questions, creates the project, and from then on shows progress and takes the next step when you press Enter.

To work with commands instead, create a production project:

```bash
sayukiclus new dopamine-job
cd dopamine-job
```

Put a starting coordinate file in that directory. SayukiClus accepts XYZ,
standard Gaussian/GaussView `.gjf` Cartesian blocks, and ORCA `.inp` files with
inline `* xyz charge multiplicity` coordinates. If the file is not already the
template default `input.xyz`, set the first stage input, for example:

```toml
[sample]
input = "dopamine.gjf"
```

When `check`, `plan`, or `go` runs in an interactive terminal and the default
input is missing, SayukiClus can offer a numbered list of top-level
`.xyz`/`.gjf`/`.inp` coordinate files, write the selected value into the task
TOML, and continue. Then run the production loop:

```bash
sayukiclus check
sayukiclus plan crest
sayukiclus go crest
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
sayukiclus submit orca-final-sp
sayukiclus collect orca-final-sp
sayukiclus final --dry-run
sayukiclus final
```

Use the quick CREST/xTB route when you only need a first prescreen:

```bash
sayukiclus new --quick quick-job
cd quick-job
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

Clean up an existing multi-frame XYZ without creating a project:

```bash
sayukiclus isostat -i isomers.xyz -o cluster.xyz --report isostat.txt
```

Energies are read as Hartree unless the comment states a unit. Pass
`--energy-unit ev` for files that hold eV without saying so; extended XYZ from
ASE must set it.

Edit the generated TOML files for project settings. Resource settings start
from user-facing `[resources]` values and can be overridden per program:

```toml
[resources]
jobs = 8
cores_per_job = 4
max_queue_jobs = 12
walltime = "02:00:00"
memory_per_job = "8G"

[resources.gaussian]
jobs = 2
cores_per_job = 8
memory_per_job = "24G"
walltime = "12:00:00"

[resources.orca]
jobs = 4
cores_per_job = 16
memory_per_job = "32G"
walltime = "04:00:00"
```

Single task files and wrapper scripts remain available for development,
testing, and custom automation:

```bash
sayukiclus init --template xtb
sayukiclus plan sayuki.toml
sayukiclus go sayuki.toml
sayukiclus script write --config sayuki.toml --output run-sayuki.sh
./run-sayuki.sh --dry-run
```

Generate a reproducible torsion seed ensemble when you know the rotors to scan,
or ask SayukiClus to detect simple, RDKit-like, RDKit-strict, or chemically
filtered non-ring rotors:

```toml
[gentor]
input = "molecule.gjf"
output = "traj.xyz"
auto_torsions = true
rotor_mode = "chemical"
count = 24
seed = 1
dedup_thresh = 0.05
report = "outputs/gentor-report.txt"
angle_table = "outputs/gentor-angles.tsv"
rotor_audit = "outputs/gentor-rotors.tsv"
```

```bash
sayukiclus seed torsion --config gentor.toml
```

Use `rotor_mode = "rdkit-like"` when you want native RDKit-style endpoint
filtering without adding Python to the workflow. Use
`rotor_mode = "rdkit-strict"` when you want the same endpoint rule plus
native approximations of RDKit strict exclusions such as amide-like bonds and
tert-butyl or trihalomethyl caps. RDKit itself is BSD-3-Clause open source, but
SayukiClus keeps this path Rust-native and coordinate-graph based rather than
embedding RDKit or a full SMARTS engine.

Optional RDKit/SMARTS rotor perception stays outside the Rust core: write a
one-based torsion file with `examples/rdkit_gentor_torsions.py` or your own
script, then use `--torsion-file rdkit-torsions.txt` or
`[gentor].torsion_files`. Before running the helper on a server, use
`sayukiclus doctor --no-plan --rdkit --probe-executables` or add
`--rdkit-python /path/to/python` for a Conda/virtualenv interpreter. Pass
`--coordinate-input molecule.gjf` to the helper when RDKit reads a different
molecule file than SayukiClus, so the script can fail early if atom order or
elements do not match.

The longer `generate gentor` and `generate genmer` forms remain available for
older scripts; `seed torsion` and `seed assemble` are the shorter production
aliases.

On a server, use `check`, `plan`, scheduler submission, and collection as the
durable project controls:

```bash
sayukiclus check
sayukiclus plan gaussian-optfreq
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
sayukiclus status gaussian-optfreq
sayukiclus archive gaussian-optfreq
```

Long CLI commands are still supported, but they are development, testing,
debugging, wrapper-internal, or one-off override tools:

```bash
sayukiclus workflow --config sayuki.toml --jobs 32
sayukiclus run --config sayuki.toml --first 1 --dry-run
```

When developing from source, replace `sayukiclus` with `cargo run --`.

## Documentation

Versioned user docs live in `docs/` and are reviewed with the code. The
GitHub Wiki pages under `docs/wiki/` are generated from the canonical docs by
`scripts/sync-wiki-docs.sh`; update the manual/reference files first, then run
the sync script instead of editing long wiki pages by hand.

| English | 中文 |
| --- | --- |
| [Wiki Home](docs/index.en.md) | [文档首页](docs/index.zh.md) |
| [Manual](docs/manual.en.md) | [手册](docs/manual.zh.md) |
| [User Guide](docs/user-guide.en.md) | [用户指南](docs/user-guide.zh.md) |
| [Use an agent with the SayukiClus skill](docs/user-guide.en.md#use-an-agent) | [用 Agent 进行计算](docs/user-guide.zh.md#用-agent-进行计算) |
| [Configuration](docs/config.en.md) | [配置说明](docs/config.zh.md) |
| [CLI Reference](docs/cli-reference.en.md) | [CLI 参考](docs/cli-reference.zh.md) |
| [Backends](docs/backends.en.md) | [后端说明](docs/backends.zh.md) |
| [Molclus Gap](docs/molclus-gap.en.md) | [Molclus 差距对照](docs/molclus-gap.zh.md) |
| [Server Validation](docs/server-validation.en.md) | [服务器验证](docs/server-validation.zh.md) |
| [Troubleshooting](docs/troubleshooting.en.md) | [故障排查](docs/troubleshooting.zh.md) |

Additional developer and roadmap notes:

- [Packaging](docs/packaging.md)
- [Documentation Redesign Plan](docs/documentation-redesign-plan.md)
- [MLFF Roadmap](docs/mlff-roadmap.md)
- [Generator Design](docs/generator-design.zh.md)
- [Thermochemistry Interop](docs/thermochemistry-interop.zh.md)
- [Shermo Comparison](docs/shermo-comparison.zh.md)
- [Backend Research Notes](docs/backend-research.md)
- [Plan](Plan.md)
- [Agent Notes](AGENTS.md)

## Main Commands

Production commands:

- `new`: create a production project directory.
- `check`: run strict preflight checks before spending server time, including
  stage file links, whether each stage's program can be found, and whether a
  `.gjf`/`.inp` input agrees with the charge and spin set for the stages.
- `plan`: preview a project stage or single task file.
- `go`: run a project stage or single task file.
- `submit`: submit a scheduler-backed project stage.
- `collect`: collect a finished scheduler-backed project stage.
- `status`: list stages or inspect frame job status.
- `stop`: request cancellation of selected running or pending frame jobs.
- `failed`: list failed/cancelled/lost frame jobs for a stage.
- `log`: show the path and bounded tail of one frame's `run.log`.
- `retry`: retry failed frame jobs for a stage.
- `archive`: move failed/cancelled/lost frame work directories aside.
- `clean`: remove selected frame work directories after preview.
- `final`: run or preview the standard final free-energy cleanup chain.
- `isostat`: deduplicate, sort, filter, and report a multi-frame XYZ ensemble,
  inside a project or on its own.
  It can also write JSON/TSV results, count clusters over a threshold grid,
  extract cluster members as XYZ, and write a self-contained offline HTML report
  with charts and a 3D overlay.

Development, testing, and building-block commands:

- `init`: write a starter `sayuki.toml` task file from an xTB, CREST, or ASE
  template.
- `project`: create the lower-level project templates used by `new`.
- `stage`: run the lower-level project stage actions used by production
  aliases.
- `recipe`: list and write named multi-stage workflow recipes.
- `script`: write Linux/POSIX wrapper scripts around `workflow --config`.
- `seed` / `generate`: write initial `traj.xyz` structures from `.xyz`, `.gjf`,
  or inline ORCA `.inp` coordinate inputs; `seed torsion` / `generate gentor`
  supports explicit or auto-detected torsion lists, fixed seeds, collision
  filtering, optional chemical rotor filtering, optional distance-fingerprint
  duplicate filtering, reports, optional angle tables, and optional automatic
  rotor decision audits for export;
  `seed assemble` / `generate genmer` assembles first cluster/multimer seeds
  from fragment coordinate files with fixed seed replay, collision filtering,
  placement constraints, and distance/fragment/centroid/symmetry/shape
  duplicate filtering, optional fingerprint quantization, report-level
  rejection summaries, plus optional full duplicate-audit, accepted-assembly,
  and rejection-audit TSV export for large strict assembly jobs.
- `thermo`: compute a first Shermo-like ORCA/Gaussian RRHO or qRRHO
  thermochemistry pass and write correction, frequency diagnostic, `H=`, and
  `G=` labels into XYZ comments; `thermo combine` can add Gaussian
  opt/freq `Gcorr` to ORCA single-point `E`, and `thermo import` can add
  external Shermo/GoodVibes/user-script CSV/TSV values such as `G=`.
- `run`: split `traj.xyz`, run a generic command or backend preset per frame,
  and collect `isomers.xyz`.
- `sample`: run CREST-style sampling or an ASE-MD bridge and collect
  `sampled.xyz`.
- `workflow`: run `run -> isostat`, `sample -> isostat`, `thermo -> isostat`,
  or pure `isostat` in one command.
- `inspect`: summarize previous `.sayukiclus/run-*` directories.
- `doctor`: check config, paths, platform, run/sample planning, and external
  backend availability without executing configured programs by default; add
  `--probe-executables` when you explicitly want version, capability, and
  isolated Python import probes.

## Backends

Current runner presets:

- generic shell command
- xTB, including preliminary gas-phase g-xTB refinement through
  `[xtb].method = "gxtb"` and the `gxtb-refine` recipe; closed-shell and
  triplet g-xTB smokes have passed on `sayuki`
- ORCA
- Gaussian
- MOPAC
- ASE bridge
- Open Babel

CREST is exposed as sampling through `sample`, not as `run --backend crest`.
ASE has two roles: `run --backend ase` for per-frame optimization/single-point
bridge scripts, and `sample --engine ase-md` for user-provided ASE/MD
conformer generation scripts.

## Scope

Implemented highlights:

- multi-frame XYZ read/write with energy, charge, and spin parsing
- CREGEN-like filters: energy window, permutation-invariant RMSD, rotational
  constants, topology, Boltzmann weights with mirror degeneracy, cumulative
  population screening, atom-subset RMSD, distance/dihedral PCA report aids, and
  text reports
- directory-independent frame runner with parallel jobs, resume, manifests,
  inspection, config files, dry runs, and command placeholders
- failed-frame recovery through `inspect --failed`, `run --frames`, and
  `run --append`
- standalone `sample` command with CREST conformer/rotamer collection and an
  ASE-MD sampling bridge
- first ORCA/Gaussian frequency thermochemistry path through `thermo`, including
  RRHO/qRRHO `G=` label write-back and optional 1 atm to molar standard-state
  correction for final free-energy sorting, Shermo-style independent
  ZPE/heat/entropy/CV scale controls, plus `thermo combine` for the standard
  Gaussian opt/freq correction + ORCA single-point energy route and
  `source_frame`/custom-key alignment for imported or combined corrections
- Release packages for Linux x86_64 and arm64, macOS, and Windows, plus an installer for servers without Rust

Planned or deferred:

- richer ASE/MLFF validation with production calculators; CPU-only ASE bridge
  and sampler smokes have passed on `sayuki`
- MAPLE MLFF CLI preset, deferred while MAPLE is still early and changing
- full Shermo parity, external comparison validation, and richer temperature
  scans or weighted-ensemble thermochemistry behavior
- deeper `gentor` rotor perception for metal/edge cases and full
  SMARTS/RDKit-style graph-isomorphism deduplication for `genmer`

The previous Python prototype has been removed. The maintained implementation
is the Rust crate at the repository root; Python is only used for external
bridge examples such as ASE scripts.
