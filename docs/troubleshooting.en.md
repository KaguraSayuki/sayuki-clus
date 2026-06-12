# Troubleshooting

Start with the production recovery commands:

```bash
sayukiclus check
sayukiclus plan <stage>
sayukiclus status
sayukiclus status <stage>
sayukiclus retry <stage>
sayukiclus collect <stage>
```

Use lower-level commands only after these show where the problem is.

## Before A Large Job

Run:

```bash
sayukiclus check
sayukiclus plan <stage>
```

Confirm:

- the input path exists;
- the backend executable is found;
- the native template path is correct;
- resource requests match the queue;
- the planned command is the method you intended.

## A Scheduler Stage Did Not Produce Outputs

Check the stage:

```bash
sayukiclus status <stage>
sayukiclus collect <stage>
```

Then inspect the scheduler work directory under `.sayukiclus/`. For Slurm/PBS,
array mode should call `sayukiclus run-worker` and pool mode should call
`sayukiclus run-pool`; backend chemistry should appear in frame logs, not in
the scheduler script itself.

## A Running Frame Is Stuck

Check status and stop only the bad frame:

```bash
sayukiclus status <stage>
sayukiclus stop <stage> --frame 12
```

`stop` writes a frame-local cancellation marker. The running worker checks it
at a low shared-filesystem frequency, defaulting to 30 seconds. In pool mode,
the rest of the stage allocation can continue working on other frames.

## Some Frames Failed

Use:

```bash
sayukiclus status <stage>
sayukiclus retry <stage>
sayukiclus collect <stage>
```

If retry still fails, inspect the specific frame:

```bash
cat .sayukiclus/<stage-workdir>/frame_000001/run.log
```

Common causes:

- backend executable not visible inside the scheduler environment;
- native input template path is wrong;
- Gaussian or ORCA license/environment setup is missing;
- SCF or geometry optimization failed;
- result XYZ was not produced.

## Result XYZ Not Found

A frame command completed but did not write the configured result file.

Check:

- `run.log` in the failed frame directory;
- backend default result names such as `xtbopt.xyz`, `orca.xyz`,
  `gaussian.xyz`, `mopac.xyz`, `ase.xyz`, or `obabel.xyz`;
- custom `result` or `result_xyz` settings.

Single-point ORCA, Gaussian, MAPLE, and ASE stages may fall back to input
geometry if the adapter successfully parses energy but no optimized geometry is
expected.

## Energies Are Missing Or Wrong

Check whether the adapter parses the quantity you want. If not, use a custom
energy regex:

```toml
[run]
energy_regex = "FINAL ENERGY = ([-+0-9.EeDd]+)"
energy_unit = "hartree"
```

Accepted units include `hartree`, `kcal/mol`, `kj/mol`, and `ev`.

For final free-energy sorting, ensure the final XYZ comments contain `G=` and
run `isostat` with `energy_key = "G"` or `--energy-key G`.

## Gaussian Frame Fails

Gaussian logs containing `Error termination` fail the frame. Check:

- route section;
- `%Mem` and `%NProcShared`;
- `%Chk` path and storage policy;
- scheduler environment setup;
- the final part of `run.log`.

Use a one-frame test before submitting a large Gaussian stage.

## ORCA Frame Fails

Check:

- `orca` executable and license/environment;
- `%pal` versus allocated cores;
- memory blocks in the `.inp` template;
- convergence messages in `run.log`;
- whether the calculation should produce `orca.xyz`.

## CREST Sampling Output Is Missing

Check:

- `sample.log` in `.sayukiclus/sample-*`;
- whether CREST wrote `crest_conformers.xyz` or `crest_rotamers.xyz`;
- `[sample].collect`;
- `[crest].input` and `[crest].cinp` paths;
- CREST version-specific constraint parsing.

## Private Release Download Fails

Authenticate first:

```bash
gh auth login
gh auth status
```

Or use a token:

```bash
export GH_TOKEN=...
scripts/install-release.sh latest --prefix ~/.local --force
```

## Server Has No Rust

Use release binaries:

```bash
scripts/install-release.sh latest --prefix ~/.local --force
sayukiclus --version
```

Do not run `cargo` on production servers unless you intentionally want a source
build.

## Topology Filter Removes Too Much

Topology filtering compares inferred bond graphs. For flexible systems,
coordination changes, or unusual covalent radii, relax or disable it:

```toml
[isostat]
topology_check = "off"
# or
topology_check = "filter"
topology_scale = 1.35
topology_reference = "input.xyz"
```

## Still Stuck

Collect these before debugging deeper:

- `sayukiclus --version`
- `sayukiclus check` output
- `sayukiclus plan <stage>` output
- the relevant stage TOML
- the native backend input template
- `run.log` or `sample.log`
- scheduler stdout/stderr if applicable

For release and server acceptance procedures, see
[Server Validation](server-validation.en.md).
