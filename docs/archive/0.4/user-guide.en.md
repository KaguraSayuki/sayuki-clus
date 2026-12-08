# User Guide

> This page was written for SayukiClus 0.4. 1.0 retired the project files, stages, and commands such as `plan`, `submit`, `collect`, and `final` that it describes; for 1.0, read the [quick start](../../quickstart.en.md) and the [job reference](../../job-reference.en.md). What it says about `isostat`, `gen`, and `thermo` still holds.

Use this guide for common workflows. For the full teaching sequence, read the
[SayukiClus Manual](manual.en.md). For exact options, use the
[CLI Reference](cli-reference.en.md).

## Use an agent

Install the entire `skills/sayukiclus` folder from the source checkout in your agent's skills directory. For a release that includes `sayukiclus-skill.zip`, extract the ZIP directly into that directory. DeepSeek Harness (dsh) expects `~/.dsh/skills/sayukiclus/SKILL.md` with the accompanying `references/` folder.

In dsh, start a message with `/sayukiclus`, followed by a space and your request. For example, “/sayukiclus Prepare a CREST screening project for ligand.xyz. Ask me where to run it and what resources and method to use. Stop after the preview.” You can also ask for a stage's status or authorize named stages and a frame limit. Install or select the CLI and calculation programs on the machine you choose for the calculation.

## The Menu Covers These Workflows

You can follow these workflows without the commands: upload a molecule file and a job script to a folder, type `sayukiclus`, and follow the prompts. See [section 1.3 of the manual](manual.en.md).

## Workflow 1: Quick CREST/xTB Prescreening

Use this when you want a cheap first conformer set.

```bash
sayukiclus new --quick quick-job
cd quick-job
cp /path/to/molecule.gjf .
$EDITOR 00-crest-xtb.toml   # set [sample].input = "molecule.gjf"
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

Initial coordinate inputs may be `.xyz`, standard Gaussian/GaussView `.gjf`
Cartesian inputs, or ORCA `.inp` files with inline `* xyz charge multiplicity`
blocks. If the default `input.xyz` is missing, interactive `check`, `plan`, and
`go` can offer top-level coordinate candidates and write the selected
`[sample].input` value into the task file.

Check:

- `outputs/cluster.crest-screened.xyz`
- `outputs/isostat.crest-screened.txt`
- `.sayukiclus/crest-xtb/` logs if the stage fails.

Good for:

- input sanity checks;
- fast population filtering;
- preparing a smaller ensemble before expensive DFT.

Not good for:

- final free-energy ranking;
- replacing Gaussian/ORCA frequency or single-point stages.

## Workflow 2: Standard Gaussian/ORCA Production Route

Use this for the default production route:

```bash
sayukiclus new molecule-job
cd molecule-job
cp /path/to/molecule.gjf .
$EDITOR 00-crest-100c.toml   # set [sample].input = "molecule.gjf"
$EDITOR templates/gaussian-pbe0-631gdp-dcm.gjf
$EDITOR templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp
sayukiclus check
sayukiclus plan crest
sayukiclus go crest
sayukiclus submit gaussian-optfreq
sayukiclus status
sayukiclus collect gaussian-optfreq
sayukiclus submit orca-final-sp
sayukiclus status orca-final-sp
sayukiclus collect orca-final-sp
sayukiclus final --dry-run
sayukiclus final
```

Stage logic:

| Stage | Why it exists | Main output |
| --- | --- | --- |
| `crest` | Sample and prescreen conformers cheaply. | `outputs/cluster.crest-screened.xyz` |
| `gaussian-optfreq` | Optimize and compute frequency corrections. | `outputs/isomers.gaussian-optfreq.xyz` |
| `orca-final-sp` | Compute higher-level single-point energies. | `outputs/isomers.orca-sp-final.xyz` |
| `final` | Combine ORCA energies with Gaussian corrections and sort by `G`. | `outputs/cluster.final-free-energy.xyz` |

Before submission, always run:

```bash
sayukiclus check
sayukiclus plan <stage>
```

After scheduler jobs finish:

```bash
sayukiclus status
sayukiclus status <stage>
sayukiclus collect <stage>
```

The project-level `status` table shows each stage's scheduler, recorded job id,
queue state, local frame summary, output existence, and suggested next action.
Queue lookup is best-effort; if the login node cannot run `squeue` or `qstat`,
use `sayukiclus status --no-query` to read only local SayukiClus state.

If one frame is stuck while the stage is still running:

```bash
sayukiclus stop <stage> --frame 12
```

If `status` reports failed frames:

```bash
sayukiclus retry <stage>
sayukiclus collect <stage>
```

After you have collected useful evidence or confirmed the retry path, use
`archive` or `clean` to manage generated frame sandboxes:

```bash
sayukiclus archive <stage>
sayukiclus clean <stage>
```

Both commands preview by default and require `--force` before moving or
deleting frame directories.

## Workflow 3: One TOML Task File

Use this for small method tests or custom single-stage jobs:

```bash
sayukiclus init --template xtb
$EDITOR sayuki.toml
sayukiclus check --config sayuki.toml
sayukiclus plan sayuki.toml
sayukiclus go sayuki.toml
```

The TOML file is the durable task state. CLI flags are temporary overrides:

```bash
sayukiclus plan sayuki.toml --jobs 1
sayukiclus go sayuki.toml --resume
```

For repeatable shell entry points:

```bash
sayukiclus script write --config sayuki.toml --output run-sayuki.sh
./run-sayuki.sh --dry-run
```

## Workflow 4: Generate Starting Structures

Use `gentor` when torsions define the conformer space:

```toml
[gentor]
input = "molecule.gjf"
output = "traj.xyz"
auto_torsions = true
rotor_mode = "chemical"  # simple, rdkit-like, rdkit-strict, or chemical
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

Use `genmer` when you need fragment assemblies:

```toml
[genmer]
fragments = ["host.xyz", "guest.xyz"]
copies = [1, 4]
placement_preset = "host-guest"
box_size = 12.0
count = 50
seed = 1
output = "traj.xyz"
report = "outputs/genmer-report.txt"
dedup_audit = "outputs/genmer-duplicates.tsv"
assembly_table = "outputs/genmer-assemblies.tsv"
rejection_audit = "outputs/genmer-rejections.tsv"
```

```bash
sayukiclus seed assemble --config genmer-host-guest.toml
```

Then run a backend stage on the generated `traj.xyz`.

## Workflow 5: Import Or Combine Thermochemistry

Use `thermo gaussian` or `thermo orca` to read frequency logs and write
thermochemistry labels. Use `thermo combine` for the standard high-level
single-point plus lower-level frequency-correction route. Use `thermo import`
when values come from Shermo, GoodVibes, or a local script table.

The important user decision is the final energy key. For free-energy sorting,
use `G`:

```bash
sayukiclus isostat \
  -i outputs/isomers.final-free-energy.xyz \
  -o outputs/cluster.final-free-energy.xyz \
  --energy-key G \
  --report outputs/isostat.final-free-energy.txt
```

In generated projects, `sayukiclus final` already performs this final chain.

To review the result, add `--html isostat.html` and copy that one file to your
own machine. It shows the energies, the population, a 3D overlay of each cluster,
and how the cluster count responds to the thresholds. See the manual's
[isostat result files](manual.en.md#441-result-files-threshold-sweeps-and-the-html-report).

## Choosing Commands

| If you are doing this | Use |
| --- | --- |
| Normal production project | `new`, `check`, `plan`, `go`, `submit`, `collect`, `archive`, `clean`, `final` |
| Single task file | `init`, then `plan sayuki.toml` and `go sayuki.toml` |
| Debugging a generated project | `stage`, `workflow`, `doctor`, `inspect` |
| Generating candidates | `seed torsion` or `seed assemble` |
| Direct per-frame backend tests | `run` |
| Direct sampling tests | `sample` |
| Direct ensemble cleanup | `isostat` |
| Direct thermochemistry write-back | `thermo` |

## What To Read Next

- [Manual](manual.en.md): full user-facing explanation.
- [Configuration](config.en.md): TOML fields and compatibility notes.
- [Backend Guide](backends.en.md): backend behavior and limits.
- [Troubleshooting](troubleshooting.en.md): common failures.
