# Troubleshooting

> This page was written for SayukiClus 0.4. 1.0 retired the project files, stages, and commands such as `plan`, `submit`, `collect`, and `final` that it describes; for 1.0, read the [quick start](../../quickstart.en.md) and the [job reference](../../job-reference.en.md). What it says about `isostat`, `gen`, and `thermo` still holds.

Start with the production recovery commands:

```bash
sayukiclus check
sayukiclus plan <stage>
sayukiclus status
sayukiclus status <stage>
sayukiclus retry <stage>
sayukiclus collect <stage>
sayukiclus archive <stage>
```

Use lower-level commands only after these show where the problem is.

In a project, `sayukiclus status` shows a table with `STAGE COMMAND SCHED JOB
QUEUE FRAMES OUTPUT NEXT`. `QUEUE` is a best-effort Slurm/PBS lookup from the
recorded scheduler job id; `FRAMES` is local SayukiClus state from the run
workdir. If queue commands are unavailable or slow on the login node, use
`sayukiclus status --no-query` or `sayukiclus status <stage> --no-query`.

## Files Saved In Notepad

Config files, `.xyz`, `.gjf`, `.inp`, and templates can all be edited in Notepad. A byte-order mark, Windows line endings, "Unicode", and ANSI (GBK) are all read, and Chinese in comments and titles has no effect on the calculation.

Values such as paths are the exception. If a config saved as ANSI has Chinese in a value, SayukiClus names the line and says `save the file as UTF-8`. Save it as UTF-8, or use English on that line.

## Before A Large Job

On Slurm, `sayukiclus check` compares each stage with `sinfo`: a partition that does not exist, more CPUs than a node has, or more memory than a node has fails the check. Template values describe another cluster, so set `[scheduler].queue` and `[resources]` first. A queued stage with no `memory_per_job` or `walltime` gets a warning, on Slurm or PBS: its job script has no memory or time line, so the queue's default applies.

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

If `QUEUE` is `running` or `pending`, wait or inspect the scheduler job with
site tools. If it is `not-in-queue`, the job may have finished or been purged
from scheduler history; run `collect` to read local frame status. `FRAMES`
showing `never-started` means the job ended before those frames began, usually
because a `[scheduler].prelude` command failed; `status` prints the last line of
the job log, so fix that and run `retry <stage>`. If it is
`query-unavailable`, queue commands were missing or failed, but local frame
status is still useful.

Then inspect the scheduler work directory under `.sayukiclus/`. For Slurm/PBS,
array mode should call `sayukiclus run-worker` and pool mode should call
`sayukiclus run-pool`; backend chemistry should appear in frame logs, not in
the scheduler script itself. `scheduler.json` records the submit command, raw
submit output, parsed job id, and last collect summary for status display.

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
sayukiclus failed <stage>
sayukiclus log <stage> <frame>
sayukiclus retry <stage>
sayukiclus collect <stage>
```

`failed`, `log`, and `retry` print the reason from each frame's log and what to change, and the menu shows the same lines without being asked. Programs often print the cause and then crash, so the reason can sit far above the end of the log. `collect` includes it in its error too.

`retry` reruns the same input, so a frame whose settings are wrong fails again until they are changed, and `retry` says so. When an optimization ran out of steps, start from the geometry it reached:

```bash
sayukiclus retry <stage> --from-last-geometry
```

This works for xTB, Gaussian, and ORCA. In the menu it is "Continue the failed structures from their last geometry", offered when a frame stopped this way.

If one structure keeps failing and you do not want to wait for it, continue with the frames that worked:

```bash
sayukiclus collect <stage> --allow-failed
```

The failed structures do not enter later stages. In the menu this is "Continue with the structures that worked".

If retry still fails, inspect the specific frame:

```bash
sayukiclus log <stage> <frame> --lines 120
sayukiclus log <stage> <frame> --path-only
```

Common causes:

- backend executable not visible inside the scheduler environment;
- native input template path is wrong;
- Gaussian or ORCA license/environment setup is missing;
- SCF or geometry optimization failed;
- result XYZ was not produced.

After you have either fixed the setup or decided that the failed frame
sandbox is only evidence, use `archive` or `clean` instead of manually moving
directories:

```bash
sayukiclus archive <stage>
sayukiclus archive <stage> --force
sayukiclus clean <stage>
sayukiclus clean <stage> --force
```

Both commands preview by default. The default selection is failed, cancelled,
and lost frames. Add `--missing-result` for successful frame records whose
result file disappeared, or `--ok --older-than 14` after collection when you
are intentionally freeing disk space from old successful frame sandboxes.
Pending and running frames are protected unless explicitly selected with
`--include-active`.

## A Frame Failed Although The Program Finished

xTB, ORCA, and Gaussian frames need the program's own statement that the job finished and, for an optimization, that it converged. Exit status 0 and a result file are not enough: a program that runs out of optimization cycles still exits normally and leaves its last structure, and every later stage computed on that structure is wasted. The reason then reads, for example, `xTB printed no GEOMETRY OPTIMIZATION CONVERGED line, so the structure is not known to be converged`.

| Program | Lines a finished frame needs |
| --- | --- |
| xTB | `GEOMETRY OPTIMIZATION CONVERGED` |
| ORCA | `ORCA TERMINATED NORMALLY`, and neither the last SCF nor, in a coupled-cluster job, the last coupled-cluster iterations may have failed; for an optimization also `THE OPTIMIZATION HAS CONVERGED` and `orca.xyz` |
| Gaussian | `Normal termination of Gaussian` after the last job step starts; for an optimization also `Stationary point found` |

These lines were checked against logs from xTB 6.7.1, ORCA 6.1.1, and Gaussian 16 A.03, B.01, and C.01.

- ORCA's coupled-cluster iterations did not converge, as in DLPNO-CCSD(T): ORCA stops with `This wavefunction IS NOT FULLY CONVERGED!`, even when it calls the result nearly converged. Raise `MaxIter` in a `%mdci` block of the ORCA template, then `retry`.
- The log stops partway: the walltime or the node usually ended the job. Read it with `sayukiclus log <stage> <frame>`, raise `walltime` in `[resources]`, then `retry`.
- The optimization ran out of cycles: continue it with `sayukiclus retry <stage> --from-last-geometry`.
- The job really converged but your program version words these lines differently: send the maintainers the matching lines from `run.log`. Do not edit the log to get past the check.

`collect` and `--resume` apply the same check, so frames that an earlier SayukiClus version accepted are checked again.

## A Job Stops At `module load`

`check` fails with `no module system` when a stage's `[scheduler].prelude` calls `module` on a machine that has none, because the job would stop at that line. Delete the line, or use the lines from a job script that works here. The menu does this itself: it leaves out `module` lines where they cannot run and writes none when a program is already on `PATH`. `check` cannot tell whether a named module exists, only whether `module` does.

## Imaginary Frequencies

A frame with an imaginary frequency is a saddle point, not a minimum, and its `G` is unreliable. It still gets a `G` and still sorts, so SayukiClus warns instead of dropping it: when you `collect` the stage that ran the frequencies, in `thermo`, in the `isostat` summary, and on the menu's finished page. Reoptimize such frames unless you want a transition state.

`collect` also prints one `Frequencies:` line for a Gaussian or ORCA stage that ran frequencies, naming how many frames it read and, for each frame with an imaginary mode, how many and the lowest value; when none has one it says so. The count comes from the frequency table, Gaussian's `Frequencies --` lines or ORCA's `VIBRATIONAL FREQUENCIES` block, with no threshold. Gaussian's `Low frequencies ---` line is not a count: it also lists the six rotations and translations, which are often slightly negative in a true minimum.

## CREST Takes Too Long

CREST picks the metadynamics length from the size and flexibility of the molecule. A fixed `-mdlen` in `[crest].args` is in ps and is not scaled, so a long one can take days even for a small molecule. Projects created before this default changed have `args = "-mdlen 10000"`; delete that line, or set **Sampling length** in the menu.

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

When `isostat` reports missing energies, the error lists the keys it searched and
the comment of the first affected frame. For files from other programs, name the
label with `--energy-key`. If energies are not Hartree, state the unit in the
comment or pass `--energy-unit`. Extended XYZ without a unit is refused, so that eV
is never read as Hartree.

## Gaussian Frame Fails

Gaussian logs containing `Error termination` fail the frame, and so do logs without a final `Normal termination` (see above). Check:

- route section;
- `%Mem` and `%NProcShared`;
- `%Chk` path and storage policy;
- scheduler environment setup;
- the final part of `run.log`;
- `End of file in ZSymb`: Gaussian reached the end of the input inside the molecule section, so check that the template has `{coordinates}` after the charge and multiplicity line. SayukiClus adds the blank line Gaussian needs at the end of a rendered template.
- `FIO-F-/OPEN/` before any Gaussian termination line means Gaussian could not open the file named on the next line, usually because `GAUSS_SCRDIR` does not exist inside the job; create it in `[gaussian].setup`, for example `mkdir -p "$GAUSS_SCRDIR"`.

Use a one-frame test before submitting a large Gaussian stage.

## ORCA Frame Fails

Check:

- `orca` executable and license/environment;
- whether `orca` is really ORCA: on Ubuntu desktops `/usr/bin/orca` is the GNOME screen reader, which `sayukiclus check` reports, so set `[orca].bin` to the full path;
- `%pal` versus allocated cores; `prte-rmaps-base:alloc-error` or `not enough slots` means `mpirun` found fewer task slots than `%pal`, so regenerate the stage with `submit` if the Slurm script still has `--cpus-per-task=N` instead of `--ntasks=N`;
- `mpirun: not found` means the job's environment has no Open MPI: put its `bin` and `lib` on `PATH` and `LD_LIBRARY_PATH` in `[scheduler].prelude`;
- `MPI_Type_match_size` from Open MPI, often inside `LEANSCF`, comes from an Open MPI build that does not match ORCA's; a build with Fortran support has fixed it. A small test molecule can run with the wrong build, so test with the real structure;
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
topology_reference = "input.xyz"   # may also be .gjf or .inp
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
[Server Validation](../server-validation.en.md).
