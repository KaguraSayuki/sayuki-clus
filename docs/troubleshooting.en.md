# Troubleshooting

## `cargo: command not found`

Use the installed Rust path:

```bash
/Users/hikarisakurai/.cargo/bin/cargo test
```

Release binaries do not require Cargo on servers.

## `--command is required unless a backend preset supplies one`

You selected `run` without a generic command or known backend preset. Add
`--command`, or set `--backend` to `xtb`, `orca`, `gaussian`, `mopac`, `ase`,
or `openbabel`.

## `expected sample output not found`

The sampler command ran, but the expected output file was not created.

Check:

- `sample.log` inside `.sayukiclus/sample-*`
- CREST output name: `crest_conformers.xyz` or `crest_rotamers.xyz`
- ASE output path: `SAYUKICLUS_OUTPUT` or `--ase-output`

## `result XYZ not found`

A frame command completed but did not write the configured result file.

Check:

- `run.log` in the failed `frame_XXXXXX` directory
- `--result-xyz`
- backend default result names such as `xtbopt.xyz`, `orca.xyz`,
  `gaussian.xyz`, `mopac.xyz`, `ase.xyz`, or `obabel.xyz`

## Energies Are Missing Or Wrong

Use `--energy-regex` with a capture group:

```bash
--energy-regex 'FINAL ENERGY = ([-+0-9.EeDd]+)'
```

Set `--energy-unit` to `hartree`, `kcal/mol`, `kj/mol`, or `ev` if the captured
value is not Hartree.

The SayukiClus Gaussian adapter has built-in patterns for common post-HF and
TDDFT outputs, but method-specific energies may still need custom regexes.

## Gaussian Frame Fails

Logs containing `Error termination` fail the frame. Inspect:

```bash
sayukiclus inspect .sayukiclus/run-... --failed
cat .sayukiclus/run-.../frame_000001/run.log
```

Checkpoint files are kept according to Gaussian behavior and the selected
`%Chk` line; use `--gaussian-no-chk` when no checkpoint is desired.

## Topology Filter Removes Too Much

`--topology-check filter` compares bond graphs. For flexible systems,
coordination changes, or unusual covalent radii, use:

```bash
--topology-check off
--topology-scale 1.35
--topology-reference input.xyz
```

## Private Release Download Fails

For private repositories, authenticate first:

```bash
gh auth login
gh auth status
```

Or use a token:

```bash
export GH_TOKEN=...
scripts/install-release.sh v0.3.0-alpha.1 --prefix ~/.local --force
```

## Server Has No Rust

Use release binaries:

```bash
scripts/install-release.sh v0.3.0-alpha.1 --prefix ~/.local --force
sayukiclus --version
```

Do not run `cargo` on the server unless you intentionally want a source build.

## When To Stop And Inspect

Before spending server time, run:

```bash
sayukiclus workflow --config sayuki.toml --dry-run
sayukiclus doctor --config sayuki.toml --strict
```

The dry run should show the exact planned command and work directory.

If you only want to check server executables and do not have input files yet,
use:

```bash
sayukiclus doctor --backend xtb --no-plan --strict
sayukiclus doctor --crest --no-plan --strict
```

For full acceptance steps, see the [Server Validation Guide](server-validation.en.md).
