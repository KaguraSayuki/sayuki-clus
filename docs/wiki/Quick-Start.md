# Quick Start

This page is the shortest path from an input structure to a SayukiClus project.
It assumes the external chemistry programs are already available on the server.

Related pages: [Core Concepts](Core-Concepts), [Production Workflows](Production-Workflows),
[Failure Recovery](Failure-Recovery).

## Install A Release Binary

SayukiClus publishes a Linux x86_64 release archive for servers without Rust.
For the latest prerelease:

```bash
gh auth login
scripts/install-release.sh latest --prefix ~/.local --force
sayukiclus --version
```

For a pinned release:

```bash
scripts/install-release.sh v0.4.0-alpha.3 --prefix ~/.local --force
```

The repository is private, so server downloads need either an authenticated
GitHub CLI session or `GH_TOKEN`.

## Create A Standard Project

```bash
sayukiclus new molecule-job
cd molecule-job
cp /path/to/molecule.gjf .
$EDITOR 00-crest-100c.toml   # set [sample].input = "molecule.gjf"
```

The starting coordinate may be `.xyz`, a standard Gaussian/GaussView `.gjf`
Cartesian input, or an ORCA `.inp` file with inline `* xyz charge multiplicity`
coordinates. If the generated task still points at a missing `input.xyz`,
interactive `check` or `plan` can list top-level coordinate candidates and write
the selected input into the TOML file.

The standard project is meant for a production route:

1. CREST/GFN2-xTB sampling and cleanup.
2. Gaussian optimization and frequency calculation.
3. ORCA high-level single points.
4. Final free-energy combination and `isostat` cleanup.

Before running, open the generated native input templates and make sure the
method, basis, solvent, charge, multiplicity, and resource assumptions match
the scientific task.

```bash
$EDITOR templates/gaussian-pbe0-631gdp-dcm.gjf
$EDITOR templates/orca-wb97mv-def2-tzvpp-smd-dcm.inp
```

## Check And Preview

Always check before spending queue time:

```bash
sayukiclus check
sayukiclus status
sayukiclus plan crest
```

`check` catches missing files, broken stage links, missing external programs,
and obvious resource/template mismatches. `status` shows the stage overview,
recorded scheduler job id, queue label, local frame summary, and next action.
`plan` prints the commands and files without creating work directories or
running chemistry programs.

## Run The Standard Route

```bash
sayukiclus go crest
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
sayukiclus submit orca-final-sp
sayukiclus collect orca-final-sp
sayukiclus final --dry-run
sayukiclus final
```

Important outputs:

```text
outputs/cluster.crest-pop5.xyz
outputs/isomers.gaussian-optfreq.xyz
outputs/isomers.orca-sp-final.xyz
outputs/isomers.final-free-energy.xyz
outputs/cluster.final-free-energy.xyz
```

The final file is sorted by combined free-energy labels, not only electronic
energy.

## Quick Prescreen

Use the quick template when you only need a first CREST/xTB ensemble reduction:

```bash
sayukiclus new --quick quick-job
cd quick-job
cp /path/to/molecule.gjf .
$EDITOR 00-crest-xtb.toml
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

This route stops at `outputs/cluster.crest-pop5.xyz`.

## Next

- Read [Core Concepts](Core-Concepts) if the project files are unfamiliar.
- Read [Production Workflows](Production-Workflows) before adapting the
  standard route.
- Read [Failure Recovery](Failure-Recovery) before submitting long scheduler
  jobs.
