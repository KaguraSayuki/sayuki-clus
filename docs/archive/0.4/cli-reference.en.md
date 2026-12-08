# CLI Reference

> This page was written for SayukiClus 0.4. 1.0 retired the project files, stages, and commands such as `plan`, `submit`, `collect`, and `final` that it describes; for 1.0, read the [quick start](../../quickstart.en.md) and the [job reference](../../job-reference.en.md). What it says about `isostat`, `gen`, and `thermo` still holds.

This page documents the current SayukiClus command line surface. It is meant
to complement `sayukiclus <command> --help`: help output is compact, while this
page explains defaults, accepted values, and when an option is useful.

This is the complete command reference. The production command layer comes
first because it is what users should type during normal work. Lower-level
commands are still documented because they are useful for custom task files,
tests, debugging, wrappers, and implementation checks.

## General Rules

- `--config <PATH>` loads `sayuki.toml` first. CLI options override config.
- Initial structure inputs for `run`, `sample`, `seed torsion`, and
  `seed assemble` fragments may be `.xyz`, standard Gaussian/GaussView
  `.gjf` Cartesian inputs, or ORCA `.inp` files with inline `* xyz charge
  multiplicity` coordinate blocks. `isostat` and `thermo` remain XYZ-based
  post-processing commands.
- Config-first entry points can help fill missing initial inputs. If
  `[run].input`, `[sample].input`, or `[gentor].input` is missing or still
  points at a missing template default, an interactive terminal can choose a
  top-level `.xyz`/`.gjf`/`.inp` candidate and write it back to the task TOML.
  Non-TTY runs print the exact `[section].input = "..."` suggestion instead.
- Main paths may be relative or absolute. Frame-local generated filenames such
  as `--gaussian-input-name` must be relative and must not contain `..`.
- Work directories default to `.sayukiclus/run-*` or `.sayukiclus/sample-*`
  under the current directory, so inputs do not need to be placed beside the
  executable.
- Energy values written by `run` are normalized to Hartree in XYZ comments.
  `isostat` reports energy differences in kcal/mol.
- In option tables, "SayukiClus default" means the CLI sets that value.
  "xTB/CREST/Open Babel internal default" means SayukiClus omits the
  corresponding flag and lets the external program decide. "Source-derived"
  means the value follows the selected `--source` stage.
- Atom lists are 1-based. Use commas, spaces, and ranges such as `1-6,9,12`.
- In `isostat` and `workflow`, `-T` means temperature. In `sample`, `-T` is an
  alias for `--threads`.

## Command Map

Top-level and common help options:

| Option | Meaning |
| --- | --- |
| `-h`, `--help` | Show command help. Subcommands also accept it. |
| `--help-all` | Show the full advanced option list for commands that keep compact default help, currently `run` and `workflow`. |
| `--version` | Print the SayukiClus version. |

Production commands:

| Command | Main purpose | Typical input | Typical output | Use when |
| --- | --- | --- | --- | --- |
| `menu` | Numbered guided menu | molecule files or a project in the folder | project and next step | You do not want to learn the commands or config. Plain `sayukiclus` opens it too. |
| `new` | Create a production project directory | project name or template | project directory | You want the normal user-facing start instead of remembering `project init ...`. |
| `check` | Run strict preflight checks | project or task file | terminal diagnostics | You want to catch missing inputs, bad configs, and missing programs before spending server time. |
| `plan` | Preview a project stage or task file | stage name or TOML | planned commands | You want to review a stage without writing work directories or submitting jobs. |
| `go` | Run a local stage or task file | stage name or TOML | stage outputs | You reviewed the plan and want the local step to run now. |
| `submit` | Submit a scheduler-backed stage | stage name | scheduler job | You want Slurm/PBS to run a configured stage. A sampling stage such as CREST goes as one job. |
| `collect` | Collect a scheduler-backed stage | stage name | stage outputs | Submitted jobs have finished and you want SayukiClus to gather results. Failed frames stop it unless you pass `--allow-failed`, which continues with the frames that worked. |
| `status` | Show project or frame job status | project/stage | terminal table | You need to see planned, queued, running, cancelled, failed, or completed stages. |
| `stop` | Request frame cancellation | stage name plus frame list | cancel markers | A queued or running frame is stuck and should stop without resubmitting the whole stage. |
| `failed` | List failed frames | stage name | failed-frame table | You need the retry set without reading the full status table. |
| `log` | Read one frame log | stage name plus frame number | log path and tail | You need backend details without navigating deep work directories. |
| `retry` | Retry failed frame jobs | stage name | appended stage output | A submitted or local run has failed frames that should be rerun. |
| `final` | Run the standard final cleanup chain | project | final `cluster.xyz` | Gaussian thermochemistry and ORCA single points are ready for the final free-energy sorting chain. |

Development, testing, and building-block commands:

| Command | Main purpose | Typical input | Typical output | Use when |
| --- | --- | --- | --- | --- |
| `project` | Write a project-level workflow directory | project template name | `sayuki.project.toml` plus stage files | You want the fastest Gaussian/ORCA standard production scaffold instead of copying many TOML files by hand. |
| `stage` | Read the project index and run named stages | `sayuki.project.toml` | stage outputs | You want one `stage` layer instead of manually composing `workflow`, `thermo`, and `isostat`. |
| `init` | Write a starter task file | template name | `sayuki.toml` | You want to start from config-first templates instead of a long CLI command. |
| `recipe` | List or write named recipes | recipe name | stage TOML | You want a named multi-stage starting point such as xTB preoptimization or CREST sampling. |
| `script` | Write Linux/POSIX wrapper scripts | task file | shell script | You want a repeatable project command around `workflow --config`. |
| `seed` | Generate initial structures | `.xyz`, `.gjf`, or inline `.inp` | `traj.xyz` | You want reproducible torsion or fragment starting structures before `run`; alias for `generate`. |
| `isostat` | Cluster and sort an ensemble | `isomers.xyz` | `cluster.xyz` | You already have optimized or sampled structures. |
| `thermo` | Write thermochemistry labels | ORCA/Gaussian frequency XYZ/logs, external tables, or SP+correction XYZ files | `isomers.free-energy.xyz` | You want built-in RRHO/qRRHO write-back, table import, or high-level SP plus frequency-correction combination. |
| `run` | Run one job per XYZ frame | `traj.xyz` | `isomers.xyz` | You need xTB, ORCA, Gaussian, MOPAC, Open Babel, ASE, or a custom command per frame. |
| `sample` | Run one sampling engine | `.xyz`, `.gjf`, or inline `.inp` | `sampled.xyz` | You want CREST conformers/rotamers or an ASE-MD sampling script. |
| `workflow` | Source stage plus `isostat` | `traj.xyz`, `.gjf`, `.inp`, or downstream XYZ | `cluster.xyz` | You want one command for `run -> isostat` or `sample -> isostat`. |
| `inspect` | Summarize prior frame jobs | `.sayukiclus` | terminal table | You need to see which frames failed or were reused. |
| `doctor` | Check environment and planned commands | config/input paths | terminal table | You are testing, debugging, or need the lower-level checker behind `check`. |

## `menu`

```bash
sayukiclus
sayukiclus menu
```

`sayukiclus` with no command opens the menu at a terminal. When its output is piped or captured it prints help as before, so scripts are unaffected.

Outside a project, the menu lists projects in subfolders, molecule files, and files of several structures in the current folder. A file of several structures starts a project at the Gaussian step, with no CREST sampling. **Generate structures** rotates the bonds of one molecule or assembles molecules into clusters, and writes a new file of several structures here.

Inside a project, it shows progress and the next step, and calls the matching production command. It runs the `check` checks first and does not submit when the current stage has a `FAIL`. When structures fail, it shows why and what to change. **Change settings** covers charge, multiplicity, solvent, the Gaussian and ORCA methods and basis sets, sampling temperature and length, and the cluster settings. Changing a method or solvent also updates the labels recorded in the final XYZ comments.

| File or variable | Meaning |
| --- | --- |
| `~/.sayukiclus/defaults.toml` | Saved cluster settings. It can be copied to group members. |
| `SAYUKICLUS_HOME` | Use this folder instead of `~/.sayukiclus`. |

## Production Commands

The production verbs are thin aliases over the lower-level commands. They do
not introduce a separate execution path; they make the user-facing path shorter
and keep stage/task behavior aligned with `project`, `stage`, `workflow`, and
`doctor`.

```bash
sayukiclus new dopamine-job
cd dopamine-job
sayukiclus check
sayukiclus plan crest
sayukiclus go crest
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
sayukiclus stop gaussian-optfreq --frame 12
sayukiclus failed gaussian-optfreq
sayukiclus log gaussian-optfreq 12
sayukiclus final --dry-run
sayukiclus final
```

`check` verifies stage file links, looks up stage programs and `sbatch`/`qsub` in
PATH, and compares `.gjf`/`.inp` charge and spin with the stage settings. A program
provided by `setup` or `[scheduler].prelude` only warns when it cannot be found.
`--probe-executables` also runs version probes.

| Production command | Lower-level equivalent |
| --- | --- |
| `new dopamine-job` | `project init lab-gaussian-orca -o dopamine-job` |
| `new --quick quick-job` | `project init lab-quick -o quick-job` |
| `check` | `doctor --project --strict` in projects, or `doctor --config sayuki.toml --strict` in single-task directories |
| `plan crest` | `stage dry-run crest` |
| `plan sayuki.toml` | `workflow --config sayuki.toml --dry-run` |
| `go crest` | `stage run crest` |
| `go sayuki.toml` | `workflow --config sayuki.toml` |
| `submit gaussian-optfreq` | `stage submit gaussian-optfreq` |
| `collect gaussian-optfreq` | `stage collect gaussian-optfreq` |
| `status` | Project status overview in projects, or `inspect` outside projects |
| `status gaussian-optfreq` | `stage status gaussian-optfreq` |
| `status --no-query` | Project status overview without calling `squeue` or `qstat` |
| `stop gaussian-optfreq --frame 12` | `stage stop gaussian-optfreq --frame 12` |
| `failed gaussian-optfreq` | `stage failed gaussian-optfreq` |
| `log gaussian-optfreq 12` | `stage log gaussian-optfreq 12` |
| `retry gaussian-optfreq` | `stage retry gaussian-optfreq --failed` |
| `final --dry-run` | `stage dry-run final` |
| `final` | `stage run final` |

## `project`

`project init` writes a complete project directory with `sayuki.project.toml`,
stage TOML files, native backend templates, and a wrapper. The full template
contains Gaussian/ORCA/CREST/xTB files; the quick template contains only
CREST/xTB. It does not run external chemistry programs and does not overwrite
existing files unless `--force` is passed.

```bash
sayukiclus new dopamine-job
sayukiclus new --quick quick-job
sayukiclus project init lab-gaussian-orca -o dopamine-job
sayukiclus project init --print
```

Available project templates:

| Template | Default output directory | Purpose |
| --- | --- | --- |
| `lab-gaussian-orca` | `sayuki-lab-gaussian-orca` | CREST/GFN2-xTB sampling, Gaussian optfreq, ORCA high-level single points, `thermo combine`, and final `isostat`. |
| `lab-quick` | `sayuki-lab-quick` | CREST/GFN2-xTB sampling with energy-window and cumulative-population prescreening only; no Gaussian/ORCA stages. |

Write options:

| Option | Default | Meaning | Suggested use |
| --- | --- | --- | --- |
| `--template <NAME>` | `lab-gaussian-orca` | Project template. Positional template names are also accepted. | Select the standard production route or quick prescreening. |
| `-o`, `--output <DIR>` | template default | Output project directory. | Use one directory per molecule or project, such as `dopamine-job`. |
| `--force` | false | Overwrite generated files. | Use only after reviewing local edits. |
| `--print`, `--stdout` | false | Print only `sayuki.project.toml` instead of writing files. | Preview the project index. |

After generation, enter the directory, add an initial coordinate file, and
review the first stage. If the file is not named `input.xyz`, set
`[sample].input` in the first stage TOML or let an interactive `check`/`plan`
write it for you:

```bash
cd dopamine-job
sayukiclus plan crest
```

Quick projects start from `00-crest-xtb.toml`.

The `stage` command reads `sayuki.project.toml` and runs named stages directly;
the generated stage TOML files and `run-fast.sh` / `run-quick.sh` remain
transparent lower-level files and wrappers.

## `stage`

`stage` is the project-level remote control. It reads `[stage.*]` entries from
`sayuki.project.toml`, then calls the existing `generate`, `workflow`,
`thermo`, or `isostat` command instead of duplicating execution logic.

```bash
sayukiclus status
sayukiclus plan crest
sayukiclus go crest
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
sayukiclus retry gaussian-optfreq
sayukiclus final

sayukiclus stage list
sayukiclus stage dry-run crest
sayukiclus stage run crest
sayukiclus stage submit gaussian-optfreq
sayukiclus stage collect gaussian-optfreq
sayukiclus stage status gaussian-optfreq
sayukiclus stage status gaussian-optfreq --no-query
sayukiclus stage failed gaussian-optfreq
sayukiclus stage log gaussian-optfreq 12
sayukiclus stage log gaussian-optfreq 12 --lines 120
sayukiclus stage stop gaussian-optfreq --frame 12
sayukiclus stage retry gaussian-optfreq --failed
sayukiclus stage archive gaussian-optfreq --force
sayukiclus stage clean gaussian-optfreq --force
sayukiclus stage run gaussian-thermo
sayukiclus stage run combine-free-energy
sayukiclus stage run final-isostat
sayukiclus stage run final
```

| Subcommand | Meaning |
| --- | --- |
| `list` | List stage names, config files, underlying commands, scheduler hints, and summaries. |
| `plan`, `dry-run` | Add dry-run flags for the selected stage and review the plan. |
| `run` | Run a local stage or a stage that does not need submit/collect. |
| `submit` | Add `--scheduler-submit` for a `workflow` scheduler stage. A `source = "sample"` stage instead gets a job script that runs `sayukiclus go <stage>`. It needs `[scheduler]`, and the job is recorded in the work directory's `scheduler.json`. |
| `collect` | Add `--scheduler-collect` for a `workflow` scheduler stage. With `--allow-failed`, `isostat` still runs after failed frames, as long as at least one frame worked. On a `source = "sample"` stage it reads back the sampler output the job wrote and reruns only `isostat`; it never starts CREST, refuses while the job is still in the queue, and stops if the output is missing. |
| `status` | For a `workflow` stage with `source = "run"`, read `[run].workdir`, print scheduler/job/queue information, and show all frame status, including failed, cancelled, lost, running, and pending frames. |
| `failed` | Print the same scheduler/job summary, then show only failed, cancelled, and lost frame jobs for retry planning. |
| `log` | Print the selected frame work directory, `run.log` path, frame status, and a bounded tail of the log. It is offline and does not query Slurm/PBS. |
| `stop`, `cancel` | Write cancellation markers for selected frames in a scheduler-backed `run` workdir. |
| `retry --failed` | Read failed frames and add `--frames ... --append --resume`; Slurm/PBS stages resubmit those failed frames, then use `stage collect`. |
| `clean` | Preview or remove selected frame work directories. By default it selects failed, cancelled, and lost frames and requires `--force` before deleting anything. |
| `archive` | Preview or move selected frame work directories into an archive directory. By default it selects failed, cancelled, and lost frames and requires `--force` before moving anything. |

Built-in chains:

| Name | Meaning |
| --- | --- |
| `final`, `standard-free-energy`, `free-energy` | Run `gaussian-thermo -> combine-free-energy -> final-isostat` in order; supports `dry-run` and `run`. |

Common options:

| Option | Default | Meaning |
| --- | --- | --- |
| `-p`, `--project <PATH>` | `sayuki.project.toml` | Project index file; stages execute relative to the project file directory. |
| `--no-query` | false | For `status` and `failed`, skip Slurm/PBS queue commands and read local status files only. |
| `--lines <N>` | `80` | For `log`, print at most the last N lines of `run.log`. |
| `--path-only` | false | For `log`, print only the resolved `run.log` path for piping into editors or site-specific tools. |
| `--failed` | false | Required by `retry`; builds the frame list from failed records in the stage workdir. |
| `--from-last-geometry` | false | `retry` only. Start each failed frame from the geometry its job reached instead of its original structure. Works for xTB, Gaussian, and ORCA. |
| `--frame <N>` | none | For `stop`, request cancellation of one 1-based frame. |
| `--frames <LIST>` | none | For `stop`, request cancellation of several 1-based frames or ranges, for example `1,5,9-12`. |
| `--force` | false | For `clean` and `archive`, apply the filesystem change. Without it the command is a preview. |
| `--status <LIST>` | `failed,cancelled,lost` | For `clean` and `archive`, choose statuses: `failed`, `cancelled`, `lost`, `missing-result`, `ok`, `bad`, or `all`. |
| `--archive-dir <DIR>` | `.sayukiclus/archive/<stage>-<timestamp>` | Archive root used by `stage archive`. |
| `--older-than <DAYS>` | none | For `clean` and `archive`, only select frame directories last modified at least this many days ago. |
| `--include-active` | false | Allows explicitly selected `pending` or `running` frames; by default active frames are protected. |

Cleanup and archive commands do not rewrite `manifest.json` or per-frame
`status.json`; they only remove or move generated frame sandboxes. Use them
after `status` has shown failed/cancelled/lost frames, or after successful
collection when you want to free disk space with an explicit selector such as
`--ok --older-than 14`.

### Project Status Table

Inside a project directory, `sayukiclus status` prints a production overview
instead of the simple `stage list` index:

```text
STAGE COMMAND SCHED JOB QUEUE FRAMES OUTPUT NEXT
```

`FRAMES` is compact local state from the run work directory, for example
`ok=12/16,failed=1,running=2,pending=1`. `OUTPUT` reports whether the main
configured stage output exists. `NEXT` suggests the next command: `plan`,
`submit`, `collect`, `retry`, `inspect`, or `done`. An existing output does not
make a stage `done` while a job submitted after the last `collect` has results
in the frame directories, as after `retry`: `NEXT` stays `collect` until they are
collected.

When a scheduler-backed run stage has a recorded job id, `status` tries a
best-effort queue lookup. Slurm uses `squeue -h -j <JOBID> -o %T`; PBS uses
`qstat -f <JOBID>` and falls back to plain `qstat <JOBID>`. Queue labels
include `running`, `pending`, `completed`, `cancelled`, `failed`,
`not-in-queue`, `query-unavailable`, and `unknown`. These labels are
informational: missing scheduler commands, purged jobs, or site-specific output
do not make `status` fail. Use `sayukiclus status --no-query` or
`sayukiclus status <stage> --no-query` on slow or offline login nodes.

## `init`

`init` writes a starter task file. It does not run external chemistry programs
and does not overwrite existing files unless `--force` is passed.

```bash
sayukiclus init --template xtb
sayukiclus init crest -o crest.toml
sayukiclus init ase --print
```

| Option | Default | Meaning | Suggested use |
| --- | --- | --- | --- |
| `--template <NAME>` | `xtb` | Starter config: `xtb`, `crest`, or `ase`. Positional template names are also accepted. | Pick the first stage you want to run. |
| `-o`, `--output <PATH>` | `sayuki.toml` | Output task file path. | Use `xtb.toml`, `crest.toml`, or `ase.toml` for multi-stage projects. |
| `--force` | false | Overwrite an existing output file. | Use only after reviewing or backing up local edits. |
| `--print`, `--stdout` | false | Print the template instead of writing a file. | Preview templates or pipe into another tool. |

After writing a template, edit paths and backend settings, then run:

```bash
sayukiclus plan sayuki.toml
sayukiclus go sayuki.toml
```

## `recipe`

`recipe` manages named task-file recipes. Recipes are more specific than
`init` templates: they encode a stage name, output naming, workdir naming, and
recommended review flow.

```bash
sayukiclus recipe list
sayukiclus recipe write xtb-preopt
sayukiclus recipe write gxtb-refine
sayukiclus recipe write crest-sample
sayukiclus recipe write orca-opt
sayukiclus recipe write orca-sp
sayukiclus recipe write orca-freq
sayukiclus recipe write gaussian-optfreq
sayukiclus recipe write orca-final-sp
sayukiclus recipe write final-free-energy
sayukiclus recipe write standard-free-energy
sayukiclus recipe write xtb-preopt -o xtb.toml
sayukiclus recipe write xtb-preopt --print
```

Available recipes:

| Recipe | Default output | Purpose |
| --- | --- | --- |
| `xtb-preopt` | `xtb-preopt.toml` | xTB preoptimization followed by CREGEN-like `isostat` cleanup. |
| `gxtb-refine` | `gxtb-refine.toml` | Gas-phase g-xTB refinement and reranking of a CREST-selected ensemble. |
| `crest-sample` | `crest-sample.toml` | CREST conformer sampling followed by CREGEN-like `isostat` cleanup. |
| `orca-opt` | `orca-opt.toml` | ORCA DFT optimization followed by CREGEN-like `isostat` cleanup. |
| `orca-sp` | `orca-sp.toml` | ORCA high-level single points followed by CREGEN-like `isostat` cleanup. |
| `orca-freq` | `orca-freq.toml` | ORCA harmonic frequency checks with electronic-energy cleanup. |
| `gaussian-optfreq` | `gaussian-optfreq.toml` | Gaussian `Opt Freq` stage for the standard free-energy route. |
| `orca-final-sp` | `orca-final-sp.toml` | ORCA high-level single points on Gaussian opt/freq geometries. |
| `final-free-energy` | `final-free-energy.toml` | ORCA RRHO `G=` write-back followed by final CREGEN-like cleanup. |
| `standard-free-energy` | `standard-free-energy.toml` | Final `isostat` after Gaussian thermochemistry plus ORCA SP `thermo combine`. |

Write options:

| Option | Default | Meaning | Suggested use |
| --- | --- | --- | --- |
| `-o`, `--output <PATH>` | recipe default | Output task file. | Use stage names such as `xtb.toml` when organizing a project. |
| `--force` | false | Overwrite an existing output file. | Use only after reviewing local edits. |
| `--print`, `--stdout` | false | Print the recipe instead of writing a file. | Preview or pipe into another command. |

## `script`

`script write` generates a small Linux/POSIX shell wrapper around
`sayukiclus workflow --config`. Windows batch/PowerShell generation is not in
scope for the current Linux-server target. By default the wrapper runs
`doctor --strict` before launching the workflow. Set
`SAYUKICLUS_SKIP_DOCTOR=1` when you intentionally want to skip that preflight.

```bash
sayukiclus script write --config sayuki.toml --output run-sayuki.sh
./run-sayuki.sh --dry-run
./run-sayuki.sh --resume
SAYUKICLUS_SKIP_DOCTOR=1 ./run-sayuki.sh --dry-run
```

Write options:

| Option | Default | Meaning | Suggested use |
| --- | --- | --- | --- |
| `--config <PATH>` | `sayuki.toml` | Task file passed to `workflow --config` and `doctor --config`. | Match the stage file, such as `xtb-preopt.toml`. |
| `-o`, `--output <PATH>` | `run-sayuki.sh` | Output shell script path. | Use names like `run-xtb.sh` for stage wrappers. |
| `--force` | false | Overwrite an existing script. | Use only after reviewing local edits. |
| `--print`, `--stdout` | false | Print the script instead of writing it. | Preview or pipe into another tool. |
| `--no-doctor` | false | Omit the strict doctor preflight from the generated script. | Use for very small local smoke wrappers or unusual environments. |

## `generate`

`generate` creates initial multi-frame XYZ files before any expensive backend
calculation. `gentor` is a small Molclus-style torsion generator that uses
explicit torsions or opt-in auto-detected torsions. `genmer` is a first
Molclus-style fragment assembler for cluster/multimer seeds. These generators
do not call xTB, ORCA, Gaussian, CREST, or ASE; feed their `traj.xyz` into
`run` or `workflow --source run`. Both subcommands support `--config`, and can
be used as project stages. Prefer project commands such as
`command = "seed torsion"` or `command = "seed assemble"`; downstream
`workflow` or `isostat` stages can read the generated `traj.xyz`. The older
`generate gentor` / `generate genmer` forms remain stable for scripts.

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

`gentor` currently expects one supported coordinate frame. Atom indices are 1-based.
For explicit torsions, the central bond is the second-third atom and
SayukiClus rotates the side containing the fourth atom. With `--auto-torsions`,
SayukiClus infers a simple covalent graph, skips ring bonds, picks one torsion
per non-ring heavy-atom bridge bond, and prefers heavy atoms as torsion
endpoints. `--rotor-mode rdkit-like` is a native coordinate-graph
approximation of RDKit's common rotatable-bond SMARTS: it still skips rings,
but also requires a non-hydrogen continuation on both sides of the central
bond, so terminal methyl-like caps are not selected automatically.
`--rotor-mode rdkit-strict` adds native approximations of RDKit strict
exclusions for amide-like C(=O)-N/O/S bonds, trihalomethyl caps, and
tert-butyl caps. RDKit is BSD-3-Clause open source, but SayukiClus does not
import RDKit or evaluate full SMARTS in this path. `--rotor-mode chemical`
additionally skips short central bonds, acyl-hetero C(=O)-N/O/S bonds, simple
conjugated bridge bonds, and first-pass direct metal-ligand central bonds,
central bonds involving metal-bound N/O/P/S donor atoms, direct biaryl bridges,
plus aryl-hetero / aryl-vinyl aromatic boundary bonds while retaining
aryl-alkyl single bonds.
The aromatic-boundary guard also tolerates mildly stretched 5/6-membered
aromatic-ring geometries when enough short pi-like bonds remain in the ring.
Complex coordination geometries, complete SMARTS-level aromatic perception,
and other edge cases are still future work; use explicit `--torsion` entries when the
automatic heuristic is too broad or too conservative. `--auto-include-bonds`,
`--auto-exclude-bonds`, `--auto-include-patterns`,
`--auto-exclude-patterns`, `--auto-include-atoms`, and
`--auto-exclude-atoms` provide a lighter middle path by filtering only the
auto-detected central bonds. Pattern filters match element pairs on the central
bond, such as `C-N`, `N-C`, `C-*`, or `*-O`; matching is order-insensitive.
The atom filters match central bonds that touch any listed 1-based atom, so
they are useful for keeping or freezing a region during auto detection without
affecting explicit `--torsion` entries.
When `--report` is enabled, auto detection writes a compact
`auto_rotor_summary` before the detailed `auto_rotor_decisions` section. The
summary gives inspected, accepted, rejected, and reason-count totals; the
detailed section then records each central bond, element pair, accepted/rejected
state, reason label, and selected torsion when one exists. Reason labels such
as `ring-bond`, `rdkit-like-terminal-heavy-degree`,
`rdkit-strict-amide-like`, `rdkit-strict-tert-butyl-cap`,
`chemical-acyl-hetero-bond`, `not-included-bond`, and `excluded-atom` make the
automatic heuristic auditable before a large backend run.
Use `--angle-table` when you also want a plain TSV of accepted frame indices,
attempt numbers, angle signatures, and one column per one-based torsion label.
That table is an audit/export helper; it does not change rotor perception,
collision filtering, or duplicate filtering.
Use `--rotor-audit` when you want the full automatic rotor decision stream as
TSV. It records central bond, element pair, accepted flag, reason label, and
selected torsion, including rejected candidates that would otherwise only
appear in the prose report. This is useful for comparing `simple`,
`rdkit-like`, `rdkit-strict`, and `chemical` modes without changing generation
behavior.
When all automatic candidates are rejected and `--report` is enabled,
`gentor` still writes a zero-frame diagnostic report before returning an
error. Standard error also includes a compact count by reason label, which is
usually enough to choose between explicit torsions, `--rotor-mode simple`,
`--rotor-mode rdkit-like`, `--rotor-mode rdkit-strict`, or less restrictive
include/exclude filters.
`--dedup-thresh` is an optional light prefilter based on sorted interatomic
distance fingerprints. It is useful for avoiding obvious duplicate seeds, but
it is not a replacement for the final `isostat` energy/RMSD clustering step.

Read the options by intent: input/output options choose files; torsion
selection options decide which central bonds may move; sampling options decide
count, seed, and angle grid; rejection options handle collisions and duplicate
prefiltering; reporting options make the result auditable.

| Option | Default | Meaning | Suggested use |
| --- | --- | --- | --- |
| `--config <PATH>` | none | Load `[generate]` and `[gentor]` before CLI overrides. | Use the generator as a project stage or reproducible task file. |
| `-i`, `--input <PATH>` | `input.xyz` | Single-frame starting structure; accepts `.xyz`, `.gjf`, and inline ORCA `.inp`. | Use a roughly reasonable 3D structure with the atom order you want to preserve. |
| `-o`, `--output <PATH>` | `traj.xyz` | Generated multi-frame XYZ. | Feed this into `run`, xTB prescreening, or another workflow stage. |
| `--torsion <A-B-C-D>`, `--torsions` | required unless `--auto-torsions` is set | Explicit 1-based torsion. Repeat the flag or pass comma-separated entries. | Start with known rotors from a Molclus/gentor tutorial or your own chemical judgment. |
| `--torsion-file <PATH>`, `--rdkit-torsions` | off | Read explicit 1-based torsions from a text file. Lines may contain `A-B-C-D` entries; `#` starts a comment. | Use `examples/rdkit_gentor_torsions.py --coordinate-input molecule.gjf` or another RDKit/SMARTS helper without making RDKit a SayukiClus runtime dependency. |
| `--auto-torsions`, `--auto`, `--detect-torsions` | false | Detect simple non-ring rotatable bonds from the input geometry and append them to any explicit torsions. | Useful for quick seeds; inspect the report before production. |
| `--auto-include-bonds <A-B>`, `--include-bonds` | off | Keep only matching 1-based central bonds from auto-detected torsions. | Let auto detection find candidates, then restrict production to important rotors. |
| `--auto-exclude-bonds <A-B>`, `--exclude-bonds` | off | Drop matching 1-based central bonds from auto-detected torsions. | Remove chemically uninteresting or problematic automatically detected rotors. |
| `--auto-include-patterns <E-F>`, `--include-patterns` | off | Keep auto-detected torsions whose central bond matches an element pattern such as `C-N` or `C-*`. | Restrict automatic torsions by chemistry without listing every atom index. |
| `--auto-exclude-patterns <E-F>`, `--exclude-patterns` | off | Drop auto-detected torsions whose central bond matches an element pattern such as `C-N` or `C-*`. | Skip broad bond classes while retaining explicit torsions. |
| `--auto-include-atoms <LIST>`, `--include-atoms` | off | Keep auto-detected torsions whose central bond touches any listed 1-based atom or range. | Restrict automatic torsions to a flexible region without listing every bond. |
| `--auto-exclude-atoms <LIST>`, `--exclude-atoms`, `--freeze-atoms` | off | Drop auto-detected torsions whose central bond touches any listed 1-based atom or range. | Freeze a scaffold or surface region during automatic torsion selection. |
| `--rotor-mode <MODE>`, `--auto-torsion-mode` | `simple` | Automatic torsion mode: `simple` keeps the first non-ring heavy-atom bridge heuristic; `rdkit-like` adds native heavy-endpoint filtering inspired by RDKit rotatable-bond SMARTS; `rdkit-strict` adds native approximations of RDKit strict amide-like, trihalomethyl, and tert-butyl exclusions; `chemical` adds conservative short-bond, acyl-hetero, conjugation, metal, and aromatic-boundary guards. | Use `rdkit-like` when you want RDKit-style endpoint filtering without Python; use `rdkit-strict` when you want closer RDKit strict parity inside the Rust core; use `chemical` for cleaner unattended seeds; use `simple` to reproduce earlier behavior. |
| `--count <N>`, `-n`, `--frames` | `24` | Number of accepted frames to write. | Keep small for server smoke tests; increase before production prescreening. |
| `--seed <N>` | `1` | Deterministic random seed. | Record it for replay. |
| `--angle-step <DEG>` | `60` | Torsion angle grid step; must divide 360 exactly. | Use `120`, `90`, or `60` for coarse-to-finer rotor coverage. |
| `--collision-min-distance <A>`, `--collision`, `--min-distance` | `0.75` | Reject nonbonded atom pairs closer than this distance. Bonded pairs are ignored. | Tighten for cleaner starts, loosen for strained systems. |
| `--dedup-thresh <A>`, `--dedup-threshold` | off | Reject candidates whose sorted distance-fingerprint RMS difference to an accepted frame is at or below this threshold. | Enable for quick generator cleanup; disable or loosen if a terminal torsion is intentionally sampled. |
| `--max-attempts <N>` | `count * 100` | Random attempts before giving up. | Increase when collision filtering rejects too many frames. |
| `--allow-partial` | off | Write the accepted frames when `--count` cannot be reached, instead of failing. | Use when you do not know how many distinct states a molecule has. |
| `--report <PATH>` | none | Write a generator report with seed, torsions, an auto-rotor summary, detailed auto-rotor decisions, attempts, and accepted angles. | Recommended for reproducible production inputs. |
| `--angle-table <PATH>`, `--angle-table-output` | none | Write a TSV angle table for accepted frames, keyed by frame, attempt, signature, and one-based torsion labels. | Use when you want to audit, plot, or reuse the exact angle choices outside SayukiClus. |
| `--rotor-audit <PATH>`, `--rotor-audit-output` | none | Write a TSV table for automatic rotor decisions, including rejected central bonds, reason labels, and selected torsions when available. | Use when auto detection inspects many candidate bonds or when you need to compare rotor modes outside the prose report. |
| `--dry-run` | false | Validate and plan without writing output. | Check torsion lists and collision settings. |
| `-q`, `--quiet` | false | Suppress summary output. | Use in scripts. |

`genmer` expects each `--fragment` to be a single-frame coordinate file. It
places rigid fragment copies in a cubic box with random rotations/translations,
rejects inter-fragment contacts below `--min-distance`, can use
`--dedup-thresh` for light distance-fingerprint deduplication, preserves atom
order by fragment order, and writes `generator=genmer` provenance.
`--placement-preset` provides named defaults for common starts: `free` leaves
placement unconstrained, `cluster` uses spherical cluster placement,
`host-guest` defaults the first single-copy fragment to a fixed host and adds
loose host-contact limits, and `surface` adds the same host default plus a
positive-side `0,0,1` plane. Presets only fill unset options, so explicit
radius, center, fixed-host, distance, axis, or plane settings override them.
`--dedup-mode fragment` keeps distances grouped by fragment-type pairs so
different fragment types are not fully mixed by global distance sorting.
`--dedup-mode centroid` compares fragment-centroid distances grouped by
fragment-type pairs, which ignores rigid-fragment orientation and interchangeable
copy labels when only the assembly topology matters.
`--dedup-mode symmetry` uses per-fragment-copy atom-distance signatures grouped
by fragment type or label, so same-type copy exchange and simple atom-order
symmetry are ignored while rigid-fragment orientation can still separate seeds.
`--dedup-mode shape` uses the same grouped-distance idea but also groups by
atom-element pairs. It is useful when simple atom-order and same-copy exchange
should be ignored while heteroatom placement inside otherwise equivalent
fragments should still produce distinct seeds. It is not full graph
isomorphism or SMARTS matching.
`--fixed-fragment` can keep one fragment type fixed in its input coordinates,
while `--fixed-fragments` can keep several single-copy host fragment types
fixed. Remaining fragments are placed around the fixed host centroid by
default, using the combined fixed-host atom centroid when more than one host is
fixed.
`--placement-center` can explicitly choose the random cube or shell center.
`--min-radius` and `--max-radius` switch non-fixed fragment-centroid placement
from the full cube to a spherical shell around the active placement center.
With fixed hosts, `--host-guest-min-distance` and
`--host-guest-max-distance` further constrain each guest copy by its nearest
atom-atom distance to any fixed host. `--host-guest-distance-window` can be
repeated for multiple allowed host-contact shells. `--host-guest-centroid-min-distance`,
`--host-guest-centroid-max-distance`, and `--host-guest-centroid-window` apply
the same idea to guest fragment centroids against selected fixed-host
centroids or explicit `--host-guest-center` points, which is useful for coarse
host shells, cavities, or binding-site regions. `--host-guest-center` can be
repeated; each guest centroid only has to match one selected host-derived or
explicit center. `--host-guest-region` adds center-specific centroid windows
such as `0,0,0:1.8-2.2`, so different pockets can use different radial ranges.
`--host-guest-axis` adds first signed projection and radial
filters around each selected center, and `--host-guest-plane-normal` /
`--host-guest-plane-side` add a first one-sided half-space filter.
`--host-guest-region-label I:LABEL` can mark explicit `--host-guest-region`
entries as equivalent binding sites; `--dedup-mode symmetry` and
`--dedup-mode shape` then compare matching guests with site-local
atom-distance signatures for same-label regions.
`--host-guest-region-requirement KEY=N` requires at least `N` selected guest
copies in a region/site key within each generated candidate. `KEY` accepts
`all`, `region:1`, `region:pocket`, or `site:pocket`.
`--acceptance-quota KEY=N` limits how many accepted frames can match a category
such as `all`, `fragment:1`, `fragment:guest`, `region:1`, or `region:pocket`.
`--allow-partial` writes the non-empty accepted subset when strict constraints
exhaust `--max-attempts` before `--count` is reached.
`--host-guest-hosts` and `--host-guest-guests` can narrow those
host/guest rules to selected fixed-host or non-fixed-guest fragment types. `--pair-min-distance` and
`--pair-max-distance` generalize that idea to any fragment-type pair such as
`1-2:3.5`. `--pair-centroid-min-distance` and
`--pair-centroid-max-distance` constrain the centroid-to-centroid distance for
selected fragment-type pairs, which is useful for coarse shell or binding-site
regions. `--pair-distance-window` and `--pair-centroid-window` can be repeated
for discrete multi-region rules such as `1-2:1.8-2.2` plus `1-2:3.8-4.2`;
each pair instance must fall in one allowed window for that fragment pair. It
is a seed generator, not a force-field optimizer; run xTB/DFT cleanup
afterwards.
`--fragment-label I:LABEL` can declare fragment-type equivalence labels for
`--dedup-mode fragment`, `--dedup-mode centroid`, `--dedup-mode symmetry`, and
`--dedup-mode shape`; same-label types share the same dedup identity without
changing atom order or generation.

When `--report` is set, `genmer` first writes `generation_summary`: requested
frames, accepted frames, attempts, total rejections, acceptance rate,
per-category rejection counts, and dominant rejection categories. It then writes
the detailed host/guest region diagnostics: checked/passed counts plus separate
rejection counters for nearest-distance, centroid-distance, axis
projection/radius, plane-side rules, and pair nearest/centroid min/max/window
rejection reasons. Reports and failed attempt errors also include adaptive
attempt hints such as increasing attempts, loosening distance windows, relaxing
quotas, or changing deduplication settings when one rejection source dominates.
For duplicate filtering, reports include `dedup_duplicate_audit`, a
`duplicate_match_summary` grouped by matched accepted frame, and a bounded
`duplicate_matches` table. Rows show `attempt`, `accepted_frame`, `rms_delta`,
`threshold`, `mode`, and `fingerprint_len`, so users can see whether candidates
are narrowly under the threshold or are collapsing because the selected
fingerprint mode is too coarse.
If no requested frames can be accepted and `--report` is set, `genmer` still
writes a diagnostic report before returning an error. The report has zero
accepted frames but preserves the rejection counters, preset/default expansion,
fragment list, and adaptive hints.

```toml
[genmer]
fragments = ["host.xyz", "guest.gjf"]
copies = [1, 4]
placement_preset = "host-guest"
box_size = 12.0
count = 50
seed = 1
output = "traj.xyz"
report = "outputs/genmer-report.txt"
```

```bash
sayukiclus seed assemble --config genmer-host-guest.toml
```

Read the options by intent: input options define fragment types and copies;
placement options choose fixed hosts, centers, shells, presets, axes, and
planes; rejection options define collisions, host/guest windows, pair windows,
region occupancy, and quotas; deduplication options decide what counts as the
same assembly; reporting options preserve diagnostics for later review.

| Option | Default | Meaning | Suggested use |
| --- | --- | --- | --- |
| `--config <PATH>` | none | Load `[generate]` and `[genmer]` before CLI overrides. | Use fragment assembly as a project stage or reproducible task file. |
| `--fragment <PATH>`, `--frag` | required | Single-frame fragment coordinate file. Repeat for multiple fragment types. | Put fragments in the atom order you want preserved in each generated frame. |
| `--copies <N>`, `--fragment-count` | `1` for the most recent fragment | Number of copies for the preceding `--fragment`. | Use immediately after each fragment for clear multi-component setups. |
| `--placement-preset <MODE>`, `--preset` | off | Named placement defaults: `free`, `cluster`, `host-guest`, or `surface`. | Start with a readable production setup, then override only the distances or regions that matter. |
| `--fixed-fragment <N>`, `--host-fragment` | off | Keep one 1-based fragment type fixed in its input coordinates; that fragment must have exactly one copy. | Use for simple host/guest seeds where the host geometry should stay centered and recognizable. |
| `--fixed-fragments <I,J>`, `--host-fragments` | off | Keep multiple 1-based fragment types fixed; each fixed fragment type must have exactly one copy. | Use for multi-host, surface, or binding-site models assembled from several fixed components. |
| `--placement-center <X,Y,Z>`, `--center` | origin, or fixed-host atom centroid when fixed fragments are set | Explicit center for random cube or shell placement. | Place fragments around a known binding-site or cavity point without fixing a host fragment. |
| `-o`, `--output <PATH>` | `traj.xyz` | Generated multi-frame assembly XYZ. | Feed into xTB prescreening or another cleanup stage. |
| `--count <N>`, `-n`, `--frames` | `24` | Number of accepted assemblies to write. | Start small for smoke tests. |
| `--seed <N>` | `1` | Deterministic random seed. | Record it for replay. |
| `--box-size <A>`, `--box` | `8.0` | Side length of the random placement cube in Angstrom. | Increase when collision rejection is too high. |
| `--min-radius <A>`, `--placement-min-radius` | off | Minimum centroid distance from the placement center for non-fixed fragments. | Keep guests outside the host core or cavity center. |
| `--max-radius <A>`, `--placement-max-radius` | `box_size / 2` when any radius control is enabled | Maximum centroid distance from the placement center for non-fixed fragments. | Build a shell around a selected center instead of filling the full cube. |
| `--host-guest-min-distance <A>`, `--host-min-distance` | off | Minimum nearest atom-atom distance from any fixed host to each non-fixed guest copy. Requires at least one fixed fragment. | Reject guests that penetrate the host surface while leaving global `--min-distance` looser. |
| `--host-guest-max-distance <A>`, `--host-max-distance` | off | Maximum nearest atom-atom distance from any fixed host to each non-fixed guest copy. Requires at least one fixed fragment. | Keep generated guests in contact range instead of merely inside a centroid shell. |
| `--host-guest-distance-window <A-B>`, `--host-guest-window` | off | Allowed nearest atom-atom window from any fixed host to each non-fixed guest copy; repeat for multiple allowed shells. | Let guests occupy one of several host-contact ranges without naming each fragment pair. |
| `--host-guest-centroid-min-distance <A>`, `--host-centroid-min-distance` | off | Minimum guest fragment-centroid distance to any selected fixed-host centroid or explicit host/guest center. | Keep guest centers outside a host core or exclusion zone. |
| `--host-guest-centroid-max-distance <A>`, `--host-centroid-max-distance` | off | Maximum guest fragment-centroid distance to any selected fixed-host centroid or explicit host/guest center. | Keep guest centers inside a coarse shell, cavity, or binding region. |
| `--host-guest-centroid-window <A-B>`, `--host-guest-centroid-distance-window` | off | Allowed host/guest centroid-distance window; repeat for multiple coarse allowed regions. | Seed guests into several coarse host regions while leaving atom-contact cleanup to later stages. |
| `--host-guest-center <X,Y,Z>`, `--host-guest-region-center` | off | Add an explicit centroid region center; repeat or pass multiple triples. Centroid rules use these plus fixed-host centroids, and explicit centers can be used without fixed hosts. | Seed guest fragments around several known cavity, pocket, or grid points. |
| `--host-guest-region <X,Y,Z:A-B>` | off | Add a center-specific guest-centroid distance window; repeat for multiple pockets or shells. | Give different cavity, pocket, or grid centers different allowed radial ranges. |
| `--host-guest-region-label <I:LABEL>`, `--binding-site-label` | off | Treat same-label explicit host/guest regions as equivalent binding sites in `symmetry` and `shape` dedup modes. | Deduplicate equivalent pockets after declaring several region centers. |
| `--host-guest-region-requirement <KEY=N>` | off | Require at least `N` selected guest copies in `all`, `region:<I\|LABEL>`, or `site:<LABEL>` for each generated candidate. | Ensure a pocket or equivalent site is occupied inside every seed structure. |
| `--host-guest-axis <X,Y,Z>` | off | Axis vector used with projection and radial filters around each selected region center. | Keep guests along a channel, pore axis, or binding approach direction. |
| `--host-guest-axis-min-projection <A>` / `--host-guest-axis-max-projection <A>` | off | Signed guest-centroid projection bounds along `--host-guest-axis`. | Keep guests in front of, behind, or within a segment along an axis. |
| `--host-guest-axis-min-radius <A>` / `--host-guest-axis-max-radius <A>` | off | Guest-centroid radial distance bounds from `--host-guest-axis`. | Limit guests to a cylinder or exclude the central line. |
| `--host-guest-plane-normal <X,Y,Z>` | off | Plane normal through each selected region center; the default side is `positive`. | Keep guests on one side of a surface or binding-plane approximation. |
| `--host-guest-plane-side <SIDE>` | `positive` when a plane normal is set | Side to keep: `positive` or `negative`. | Flip the allowed half-space without changing the normal vector. |
| `--host-guest-hosts <I,J>` | all fixed fragments | Limit host/guest distance rules to selected fixed fragment types. | Use when several fragments are fixed but only part of the host should define the contact window. |
| `--host-guest-guests <I,J>` | all non-fixed fragments | Limit host/guest distance rules to selected non-fixed fragment types. | Keep solvent or spectator fragments out of a host/guest contact rule. |
| `--pair-min-distance <I-J:A>`, `--fragment-pair-min-distance` | off | Pair-specific nearest atom-atom lower bound for fragment types `I` and `J`; repeat or pass comma-separated entries. | Tighten one fragment pair without making global `--min-distance` too strict. |
| `--pair-max-distance <I-J:A>`, `--fragment-pair-max-distance` | off | Pair-specific nearest atom-atom upper bound for fragment types `I` and `J`; repeat or pass comma-separated entries. | Require selected fragment pairs to form a contact while other pairs remain unconstrained. |
| `--pair-centroid-min-distance <I-J:A>`, `--fragment-pair-centroid-min-distance` | off | Pair-specific fragment-centroid lower bound for fragment types `I` and `J`; repeat or pass comma-separated entries. | Keep selected fragment centers outside a coarse exclusion region. |
| `--pair-centroid-max-distance <I-J:A>`, `--fragment-pair-centroid-max-distance` | off | Pair-specific fragment-centroid upper bound for fragment types `I` and `J`; repeat or pass comma-separated entries. | Keep selected fragment centers inside a coarse shell or binding region. |
| `--pair-distance-window <I-J:A-B>`, `--pair-window` | off | Pair-specific nearest atom-atom allowed window for fragment types `I` and `J`; repeat for multiple allowed regions. | Keep a host/guest pair in one of several contact shells or binding pockets. |
| `--pair-centroid-window <I-J:A-B>`, `--pair-centroid-distance-window`, `--pair-center-window` | off | Pair-specific fragment-centroid allowed window for fragment types `I` and `J`; repeat for multiple allowed centroid regions. | Approximate several coarse spatial regions before backend cleanup. |
| `--min-distance <A>`, `--collision` | `1.2` | Reject inter-fragment atom pairs closer than this distance. Intra-fragment contacts are ignored. | Tighten for cleaner starts; loosen for compact clusters. |
| `--dedup-thresh <A>`, `--dedup-threshold` | off | Reject candidates whose sorted distance-fingerprint RMS difference to an accepted frame is at or below this threshold. | Remove equivalent or near-duplicate random assemblies quickly; disable it when you want more raw random seeds. |
| `--dedup-mode <MODE>` | `distance` | Distance-fingerprint mode: `distance` for global sorting, `fragment` for fragment-type-pair grouping, `centroid` for fragment-centroid topology, `symmetry` for copy-pair atom-distance signatures, or `shape` for element-aware grouped-distance signatures. | Use `fragment` for multi-component clusters, `centroid` when rigid-fragment orientation should not create a distinct seed, `symmetry` when atom order/copy exchange should be ignored, and `shape` when heteroatom placement should still distinguish assemblies. |
| `--dedup-quantize <A>` | off | Round the final dedup fingerprint distances to this Angstrom step before duplicate comparison; aliases include `--dedup-quantum` and `--fingerprint-quantize`. | Use a small value such as `0.01` when tiny coordinate noise keeps near-identical assemblies just outside `--dedup-thresh`; leave off for maximum numerical detail. |
| `--dedup-audit <PATH>` | none | Write a full TSV duplicate-match audit while keeping the human report bounded. | Use for large strict jobs where you need every duplicate rejection, not just the first report examples. |
| `--assembly-table <PATH>` | none | Write a TSV table of accepted assembly frames with frame, attempt, and atom-count columns. The same accepted attempt is written in each XYZ comment as `genmer_attempt=<N>`. | Use when scripts or notebooks need the accepted-frame ledger without parsing the prose report. |
| `--rejection-audit <PATH>` | none | Write a TSV table of every rejected assembly attempt with category, reason, and detail columns. | Use when strict placement jobs need the complete rejection trail behind the summary counters. |
| `--fragment-label <I:LABEL>` | off | Treat same-label fragment types as equivalent in `fragment`, `centroid`, `symmetry`, and `shape` dedup modes. | Use for user-declared equivalent guests, sites, or fragment types before full isomorphism support. |
| `--acceptance-quota <KEY=N>` | off | Limit accepted frames matching `all`, `fragment:<I|LABEL>`, `region:<I|LABEL>`, or `site:<LABEL>`; repeat for multiple quotas. | Balance several fragment/site classes instead of letting the first easy class fill all requested frames. |
| `--allow-partial` | off | Write the non-empty accepted subset when max attempts end before `--count` is reached. | Recover usable strict-constraint seeds for large systems instead of discarding them. |
| `--max-attempts <N>` | `count * 100` | Random attempts before giving up. | Increase for dense or many-copy assemblies. |
| `--report <PATH>` | none | Write an assembly report with fragments, copies, attempts, and accepted frames. | Recommended for reproducible production inputs. |
| `--dry-run` | false | Validate and plan without writing output. | Check fragment files and counts. |
| `-q`, `--quiet` | false | Suppress summary output. | Use in scripts. |

## `isostat`

`isostat` reads a multi-frame XYZ, deduplicates similar structures, sorts by
energy, computes Boltzmann weights, and optionally writes a CREGEN-like report.

```bash
sayukiclus isostat -i isomers.xyz -o cluster.xyz
```

Most users should set these values through `[isostat]`; CLI forms are mainly
for quick threshold comparisons or script overrides.

| Option | Default | Meaning | Suggested use |
| --- | --- | --- | --- |
| `--config <PATH>` | none | Load config before CLI overrides. | Keep stable thresholds in `sayuki.toml`. |
| `-i`, `--input <PATH>` | `isomers.xyz` | Input multi-frame XYZ. | Use explicit paths in scripted workflows. |
| `-o`, `--output <PATH>` | `cluster.xyz` | Output clustered XYZ. | Use a run-specific name when comparing thresholds. |
| `--report <PATH>`, `--report-output <PATH>` | none | Write a text report with filters, representatives, members, weights, energy-key provenance, and thermo metadata when present. | Recommended for serious runs and later review. |
| `--dry-run` | false | Print the planned input, output, report, and filter thresholds without reading or writing XYZ. | Use when checking final-stage scripts. |
| `--mode <MODE>` | `fast` | Select the duplicate rules. Accepted values: `fast` (the distance fingerprint decides, and RMSD and rotational constants can only tighten it), `cregen` (the RMSD and rotational rules of CREGEN in CREST, including the mirror image). | Use `cregen` when documenting CREST/CREGEN-style cleanup. |
| `--geom-thresh <VALUE>` | `0.1` | Distance-fingerprint threshold in Angstrom, `fast` mode only. | Tighten for rigid molecules; loosen when noisy optimizations split duplicates. |
| `--energy-thresh <VALUE>` | `0.25`; `0.05` for `cregen` on electronic energies | Maximum energy difference in kcal/mol for structures to merge as duplicates. | Increase slightly for noisy semiempirical jobs; keep small for high-level single points. |
| `--energy-window <VALUE>`, `--ewin <VALUE>` | off | Keep only frames within this kcal/mol window from the minimum. | Common CREGEN-like cleanup uses around `6.0`. |
| `--rmsd-thresh <VALUE>`, `--rmsd-threshold`, `--rmsd` | off; `0.125` for `cregen` | Permutation-invariant RMSD threshold in Angstrom. Chemically equivalent atoms are matched as well as superimposed, so a methyl rotation is not a new structure. | Use to separate mirror images or when distance fingerprints alone are too permissive. |
| `--subrmsd-atoms <LIST>`, `--subrmsd` | off | Restrict fingerprint, RMSD, and rotational comparison to selected atoms, and turn off mirror degeneracy. | Use for surface-bound species, constrained scans, or ignoring labile solvent/protons. |
| `--pca`, `--cluster-analysis` | false | Add distance-fingerprint PCA coordinates to summary/report. | Use for diagnosing ensemble diversity, not for final thermochemistry. |
| `--pca-components <N>`, `--pccap`, `--pc-cap` | `2` | Number of PCA components to report. | Use `2` for quick plots, `3` when a third coordinate helps separate families. |
| `--pca-exclude-atoms <LIST>`, `--pcaex`, `--pca-exclude` | off | Exclude atoms from PCA setup. | Ignore counterions, surface atoms, or a fixed scaffold in diagnostic PCA. |
| `--dihedral-pca <LIST>`, `--dihedral-pca-dihedrals`, `--dihedrals` | off | Add explicit 1-based dihedrals, such as `1-2-3-4,2-3-4-5`, as sin/cos PCA report features. | Diagnose torsional families without changing duplicate filtering. |
| `--kmeans <N>`, `--k-means`, `--dihedral-kmeans` | off | Group the full sin/cos feature space into `N` report-only families, independent of `--pca-components`. | Use after `--dihedral-pca` when a torsional ensemble needs rough labels. |
| `--rot-thresh <VALUE>`, `--rot-threshold`, `--bthr` | off; `0.01` for `cregen` | Relative rotational-constant threshold. | Add to reduce false duplicates for compact molecules with similar distance fingerprints. |
| `--boltzmann-thresh <F>`, `--boltzmann-threshold`, `--min-weight` | off | Drop clusters with Boltzmann weight below fraction `F`. If the population is so spread out that all weights fall below it, the command fails. | Use only after energies are reliable, e.g. `0.001`; prefer `--cumulative-population` for prescreening. |
| `--cumulative-population <F>`, `--cum-pop` | off | Keep clusters in energy order until they cover population share `F` (0 to 1). | Use `0.99` with `--energy-window` for prescreening. |
| `--mirror-degeneracy <on\|off>` | `on` | Count mirror-image conformers that are not clusters of their own in the weights. | Leave on; turn off only to get bare Boltzmann weights. |
| `--topology-check <MODE>`, `--topology` | `off` | Filter structures whose inferred bond graph differs from the reference. Accepted values: `off`, `filter`. | Use after quantum optimizations that may dissociate or rearrange. |
| `--topology-scale <VALUE>`, `--bond-scale` | `1.25` | Bond cutoff scale for topology inference. | Increase only when normal bonds are missed; lowering can over-filter. |
| `--topology-reference <PATH>`, `--reference`, `--origin` | bond graph shared by the most frames | Reference `.xyz`, `.gjf`, or `.inp` for topology filtering. Enables topology filtering if it was off. | Use an initial reactant/product geometry when the minimum frame is not the desired topology. |
| `-T <VALUE>`, `--temperature <VALUE>` | `T` of free-energy frames, else `298.15` | Temperature in K for Boltzmann weights. Disagreeing with the `T` of free energies is an error. | Match the experimental or simulation temperature. |
| `--top <N>` | off | Keep first `N` clusters after energy sorting. Weights are not renormalized. | Quickly export a small candidate set for expensive single points. |
| `--energy-key <KEYS>` | built-in keys | Comment keys used as energy labels, comma or space separated. The default order prefers thermochemistry keys, so `G`/free-energy labels win over `E` when present. A file mixing free and electronic energies is an error, and an explicit `G` never falls back to `Energy =` or a bare number. | Set `E` explicitly for CREST/xTB stages; use the default or `G` when Gaussian/ORCA thermochemistry is present. |
| `--energy-unit <UNIT>` | `hartree` | Unit of energies whose comment states none: `hartree`, `kcal/mol`, `kj/mol`, or `ev`. A unit in the comment wins. Extended XYZ (with `Properties=`) must set it. | ASE and MLFF results are usually `ev`. |
| `-q`, `--quiet` | false | Suppress table output. | Use in scripts that only need files and exit codes. |

Recommended scenarios:

- First pass after xTB/CREST: `--mode cregen --energy-window 6.0 --cumulative-population 0.99 --rmsd-thresh 0.25 --report isostat.txt`.
- Fragile reactions or dissociation risk: add `--topology-check filter --topology-reference input.xyz`.
- Surface or constrained systems: use `--subrmsd-atoms` and possibly `--pca-exclude-atoms` to ignore fixed atoms.
- Torsional diagnostics: add `--dihedral-pca 1-2-3-4 --kmeans 3 --report isostat.txt`; this is report-only and does not replace CREST's full automatic clustering.
- High-level single-point ranking: keep thresholds tight and avoid Boltzmann filtering until energies are final.

### Result Files And Threshold Sweep

These options add files beside `cluster.xyz`. They read the finished result and never change clustering, and `--report` and the stdout table keep their formats. A bad request, such as a cluster the run did not keep, fails before any file is written. An output may not share a path with the input or with another output.

| Option | Default | Meaning | Suggested use |
| --- | --- | --- | --- |
| `--json <PATH>`, `--json-output <PATH>` | none | Write clusters, member frames, energies, weights, thresholds, provenance, and the sweep when there is one. The file carries `schema_version`. | Use for scripts and notebooks. |
| `--tsv <PATH>`, `--tsv-output <PATH>` | none | Write one row per member frame. Run-wide facts come first as `#` lines. | Use for spreadsheets, `awk`, and pandas with `comment="#"`. |
| `--html <PATH>`, `--html-output <PATH>` | none | Write one self-contained report page with energy and population charts, the cluster table, a 3D overlay, and the sweep. Turns the sweep on. | Copy the file from the server and open it in any browser. |
| `--html-max-members <N>` | `24` | Member structures per cluster in the 3D overlay. They are picked evenly by RMSD and include the farthest member. | Raise it to inspect one loose cluster; lower it to shrink the page. |
| `--sweep` | off, on with `--html` | Count clusters over a threshold grid and print one line per threshold. | Use when you are unsure which threshold is doing the work. |
| `--no-sweep` | off | Skip the sweep, including the one `--html` adds. Wins over `--sweep` when it comes later. | Use for a quick page on very large ensembles. |
| `--sweep-energy <LIST>` | `0.05,0.1,0.25,0.5,1` | Energy grid in kcal/mol. The run's own threshold is always added. | Narrow the grid around a value you are considering. |
| `--sweep-geom <LIST>`, `--sweep-geometry <LIST>` | `0.025,0.05,0.1,0.2,0.4` | Fingerprint grid in Angstrom. Rejected in `cregen` mode, which does not use this threshold. | Use in `fast` mode. |
| `--sweep-rmsd <LIST>` | `off,0.0625,0.125,0.25,0.5`; no `off` for `cregen` | RMSD grid in Angstrom. `off` skips the RMSD test at that point. | Check whether an RMSD test changes anything. |
| `--sweep-output <PATH>` | none | Write every grid point as TSV, with a `current` column marking the run's thresholds. | Use for your own plots. The grid is limited to 4096 points. |
| `--extract-clusters <LIST>` | off | Write the representative and members of these 1-based clusters as XYZ, such as `1,3-5`. Numbers match the `cluster` field in `cluster.xyz`. | Compare structures in an external viewer. |
| `--extract-output <PATH>` | `cluster-members.xyz` | Output file for `--extract-clusters`. | Use one file per comparison. |
| `--extract-align <on\|off>` | `on` | Move members onto the representative. Only proper rigid motion is used, so atom order and chirality never change. | Turn off to keep the original coordinates. |

Sweep counts use the same decision code as a real run, with the energy-window and topology filters applied and `--top` and the population filters left out. Read a plateau as "this threshold has stopped mattering here". It means an equal cluster count, not proof of identical membership.

## `thermo`

`thermo` computes a first Shermo-like thermochemistry pass. The current engines
are `orca` and `gaussian`: it reads frequency `run.log` files, applies
ideal-gas RRHO or qRRHO terms, writes `ZPE=`, `Ucorr=`, `Hcorr=`, `Gcorr=`,
`U=`, `H=`, `G=`, `S=`, `T=`, `P=`, `Gstdcorr=`, `standard_state=...`,
`standard_concentration_m=...`, `standard_pressure_atm=...`,
`standard_state_correction_kcal_mol=...`, frequency count diagnostics,
`freq_scale=`, `zpe_scale=`, `heat_scale=`, `entropy_scale=`, `cv_scale=`,
`thermo_engine=...`, and `thermo_model=...` labels into XYZ comments. When
`--thermo-model qrrho` is selected, qRRHO parameters are written as well. `G`
is then available for
`isostat --energy-key G`.

This is an independent subset for workflow integration, not full Shermo
parity. Parser scope is intentionally limited to ORCA/Gaussian for this
project. qRRHO currently implements Grimme-style entropy interpolation for
low-frequency modes, and `--standard-state molar`, `--concentration <M>`, or a
compact state like `--standard-state 0.1M` adds a concentration standard-state
correction to `G`. Broader Shermo parity still needs external standard-state
variants.
`thermo import` is the separate table-import helper for Shermo, GoodVibes, or
user-script outputs that already contain corrected values. It reads a CSV/TSV
column by header name, aligns rows to XYZ frames in order by default, and can
instead match comment metadata with `--source-frame` or `--align-by <KEY>`.
It preserves the original electronic `E=...` label, writes a new key such as
`G=...`, and tags the frame with `thermo_source=external-import`.
`thermo ensemble` reads `G` or another selected energy key from a multi-frame
XYZ and writes a Boltzmann population report, including the weighted average
energy and the conformational free-energy term relative to the minimum frame.

For the usual Gaussian + ORCA production route, use Gaussian at a lower or
medium level for `Opt Freq`, parse its `Gcorr`, run high-level ORCA
single-points on the same frame order, then use `thermo combine` to write final
`G = E_ORCA + Gcorr_Gaussian`. ORCA opt/freq remains a useful fallback when
Gaussian is unavailable; pure Gaussian workflows are the simplest route, not
the preferred high-accuracy route.

```bash
sayukiclus thermo orca -i outputs/isomers.orca-freq.xyz -o outputs/isomers.free-energy.xyz
sayukiclus thermo orca --thermo-model qrrho --qrrho-cutoff 100 -i outputs/isomers.orca-freq.xyz -o outputs/isomers.qrrho.xyz
sayukiclus thermo orca --standard-state molar --concentration 1.0 -i outputs/isomers.orca-freq.xyz -o outputs/isomers.1m.xyz
sayukiclus thermo gaussian -i outputs/isomers.gaussian-freq.xyz --workdir .sayukiclus/gaussian-freq -o outputs/isomers.gaussian-free-energy.xyz
sayukiclus thermo combine -i outputs/isomers.orca-sp.xyz --corrections outputs/isomers.gaussian-free-energy.xyz -o outputs/isomers.final-free-energy.xyz --source-frame
sayukiclus thermo import -i isomers.xyz -o isomers.gibbs.xyz --table shermo.csv --energy-key G --source-frame
sayukiclus thermo ensemble -i outputs/isomers.final-free-energy.xyz --energy-key G --report outputs/ensemble.txt
sayukiclus shermo orca --config final-free-energy.toml --dry-run
```

| Option | Default | Meaning | Suggested use |
| --- | --- | --- | --- |
| positional engine | `orca` in generated recipes | Frequency log parser: `orca` or `gaussian`. | Use `gaussian` for Gaussian frequency logs with `Frequencies --` lines. |
| `--config <PATH>` | none | Load `[thermo]` config before CLI overrides. | Use the generated `final-free-energy.toml` recipe. |
| `-i`, `--input <PATH>` | `outputs/isomers.orca-freq.xyz` | XYZ from the frequency stage. | Normally produced by `recipe write orca-freq`; set explicitly for Gaussian. |
| `-o`, `--output <PATH>` | `outputs/isomers.free-energy.xyz` | XYZ with thermochemistry labels. | Feed into `isostat --energy-key G`. |
| `--workdir <PATH>` | `.sayukiclus/orca-freq` | Work root containing `frame_000001/run.log`, etc. | Match the frequency stage workdir. |
| `--log-pattern <TEXT>` | derived from `--workdir` | Log path pattern with `{index}`, `{index:06}`, `{frame}`, or `{source_index}` placeholders. | Use if logs live outside SayukiClus frame directories. |
| `-T`, `--temperature <K>` | `298.15` | Thermochemistry temperature. | Match the intended standard-state correction. |
| `--pressure <ATM>` | `1.0` | Ideal-gas pressure. | Use the same pressure across all frames. |
| `--standard-state <NAME>` | `gas` | Standard state for final `G`: `gas`, `molar`, or a concentration label such as `0.1M` / `0.1mol/L`. | Use `molar` or a compact concentration label for 1 atm to concentration correction. |
| `--concentration <M>` | `1.0` | Molar concentration used by `--standard-state molar`; setting this option also selects `molar`. | Use `1.0` for 1 M. |
| `--thermo-model <NAME>` | `rrho` | Thermochemistry model: `rrho` or `qrrho`. | Use `qrrho` for low-frequency entropy interpolation. |
| `--freq-scale <VALUE>` | `1.0` | Set ZPE, heat, entropy, and CV scale factors together. | Use when one method/basis scale should apply to all vibrational terms. |
| `--zpe-scale <VALUE>` | `freq-scale` | ZPE frequency scale factor; aliases: `--sclZPE`, `--scl-zpe`. | Reproduce Shermo `sclZPE`. |
| `--heat-scale <VALUE>` | `freq-scale` | `U(T)-U(0)` / `H(T)-H(0)` vibrational heating scale; aliases: `--sclheat`, `--scl-heat`. | Reproduce Shermo `sclheat`. |
| `--entropy-scale <VALUE>` | `freq-scale` | Vibrational entropy scale factor; aliases: `--sclS`, `--scl-s`. | Reproduce Shermo `sclS`. |
| `--cv-scale <VALUE>` | `freq-scale` | CV scale factor, recorded as provenance only; SayukiClus does not compute CV/CP yet. Aliases: `--sclCV`, `--scl-cv`. | Record Shermo `sclCV` settings. |
| `--freq-floor <CM-1>` | `0` | Raise positive frequencies below this value before vibrational terms. | Truhlar-style floor; usually leave at `0` when using qRRHO interpolation. |
| `--qrrho-cutoff <CM-1>` | `100` | qRRHO damping cutoff for low-frequency entropy interpolation. | Used only by `--thermo-model qrrho`. |
| `--qrrho-alpha <VALUE>` | `4` | qRRHO damping exponent. | Keep the default unless matching a published protocol. |
| `--symmetry <N>` | read from each frame's log, else `1` | Rotational symmetry number. | Set it to hold one value for every frame; `1` ignores the log. The value and its source are written as `symmetry_number=` and `symmetry_source=` (`log`, `config`, or `default`). A log reports the geometry as computed, so a CREST structure with slight numerical asymmetry stays at `1` until you set it. |
| `--dry-run` | false | Print the planned write without reading input XYZ/frequency logs or creating output. | Check stage paths and output labels. |
| `-q`, `--quiet` | false | Suppress per-frame output. | Use in scripts. |

Import-specific options:

| Option | Default | Meaning | Suggested use |
| --- | --- | --- | --- |
| `thermo import` | n/a | Import an external CSV/TSV table instead of parsing frequency logs. | Use for Shermo, GoodVibes, or script-generated free energies. |
| `--table <PATH>` | required | CSV/TSV table with a header matching `--energy-key`. | The default importer aligns data rows to XYZ frames by order. |
| `--energy-key <KEY>` | `G` | Table column and XYZ comment key to import. | Use `G`, `H`, or another new key; `E`/`Energy` is rejected to avoid overwriting electronic energies. |
| `--align-by <KEY>` | order | Match table rows by a table column and XYZ comment metadata key instead of order; `source_frame` accepts table columns `source_frame`, `source_index`, `frame`, or `index`. | Use when the table is a superset and the XYZ is a filtered subset. |
| `--source-frame` | false | Shortcut for `--align-by source_frame`. | Use when Shermo/script tables keep original frame numbers. |

Combine-specific options:

| Option | Default | Meaning | Suggested use |
| --- | --- | --- | --- |
| `thermo combine` | n/a | Combine a high-level single-point XYZ with a frequency-correction XYZ. | Use after Gaussian `Opt Freq` plus ORCA high-level single-points. |
| `-i`, `--input <PATH>` | `outputs/isomers.orca-sp.xyz` | XYZ containing high-level electronic energies. | Usually the ORCA single-point stage. |
| `--corrections <PATH>` | `outputs/isomers.gaussian-thermo.xyz` | XYZ containing `Gcorr` or another correction key. | Usually the output of `thermo gaussian`. |
| `-o`, `--output <PATH>` | `outputs/isomers.final-free-energy.xyz` | XYZ with combined final labels. | Feed into `isostat --energy-key G`. |
| `--sp-energy-key <KEY>` | `E` | Single-point energy key in the SP XYZ. | Leave as `E` for SayukiClus ORCA output. |
| `--correction-key <KEY>` | `Gcorr` | Thermal correction key in the correction XYZ. | Use `Gcorr` for Gibbs free-energy ranking. |
| `--output-key <KEY>` | `G` | Final combined key to write. | Use `G` for downstream `isostat`. |
| `--sp-method-label <TEXT>` | none | Method label for the single-point term, written as `thermo_sp_label`. | Use `E_ORCA(...)` in production templates. |
| `--correction-method-label <TEXT>` | none | Method label for the frequency-correction term, written as `thermo_correction_label`. | Use `Gcorr_Gaussian(...)` in production templates. |
| `--align-by <KEY>` | order | Match SP and correction frames by XYZ comment metadata instead of order. | Use when either file has been filtered or reordered. |
| `--source-frame` | false | Shortcut for `--align-by source_frame`. | Common for SayukiClus `run` outputs and recovered/filtered ensembles. |

Ensemble-specific options:

| Option | Default | Meaning | Suggested use |
| --- | --- | --- | --- |
| `thermo ensemble` | n/a | Compute Boltzmann weights and ensemble summaries from an existing XYZ. | Use after `thermo combine`, `thermo import`, or any route that writes `G=` labels. |
| `-i`, `--input <PATH>` | `isomers.xyz` | Input multi-frame XYZ with the selected energy key. | Usually `outputs/isomers.final-free-energy.xyz`. |
| `--energy-key <KEY>` | `G` | Comment key used for Boltzmann weights. | Use `G` for Gibbs/free-energy ensembles or `E` for electronic-energy-only summaries. |
| `-T`, `--temperature <K>` | `298.15` | Boltzmann temperature. | Match the thermochemistry/isostat temperature. |
| `--report <PATH>` | stdout | Text report path. | Use `outputs/ensemble.txt` in production projects. |

## `run`

`run` splits a multi-frame XYZ into frame directories, executes a command or
backend preset in each directory, and collects result XYZ files into
`isomers.xyz`.

```bash
sayukiclus run -i traj.xyz -o isomers.xyz --backend xtb --jobs 8
```

### Core Options

Most users should set these values through `[run]` and backend-specific config
sections; CLI forms are mainly for one-off overrides or `--first 1 --dry-run`
checks.

| Option | Default | Meaning | Suggested use |
| --- | --- | --- | --- |
| `--config <PATH>` | none | Load config before CLI overrides. | Keep backend settings in `sayuki.toml`. |
| `-i`, `--input <PATH>` | `traj.xyz` | Input multi-frame XYZ. | Use for candidate ensembles before optimization. |
| `-o`, `--output <PATH>` | `isomers.xyz` | Collected multi-frame XYZ. | Use separate names for preopt, opt, and single-point stages. |
| `--dry-run` | false | Print planned commands without executing them. | Always run before a new backend or server queue. |
| `--command <COMMAND>` | required with `--backend generic` | Shell command run inside each frame directory. | Use for unsupported programs or hand-written wrappers. |
| `--backend <NAME>` | `generic` | `generic`, `xtb`, `orca`, `gaussian`, `mopac`, `ase`, `openbabel`; aliases include `g16`, `g09`, `obabel`. | Prefer presets when available because they set result files and energy regexes. |
| `--charge <N>` | from frame comment or `0` | Override charge for every frame. | Use when XYZ comments do not contain charge. |
| `--multiplicity <N>`, `--mult <N>` | from frame comment or `1` | Override spin multiplicity. | Needed for radicals, ions, and transition-metal guesses. |
| `--uhf <N>` | `multiplicity - 1` | Override unpaired electron count. | xTB/CREST-style UHF count may differ from multiplicity convention. |
| `--result-xyz <PATH>` | generic: `input.xyz`; presets may override | Result XYZ produced in each frame directory. | Required for generic commands unless the command edits `input.xyz`. |
| `--workdir <PATH>` | `.sayukiclus/run-*` | Work root for frame directories. | Use a stable path with `--resume`. |
| `--first <N>` | all frames | Process only first `N` frames. | Smoke test a backend before launching all frames. |
| `--frames <LIST>` | all frames | Process selected 1-based frames and ranges, for example `1,5,9-12`. | Rerun failed frames reported by `inspect --failed`. |
| `--append` | false | Append successful new frames to the existing output XYZ. | Merge recovered frames into a previous `isomers.xyz`. |
| `--jobs <N>` | `1` | Number of concurrent local frame jobs, or pool-mode frame workers inside one scheduler allocation. Must be positive. | Workstation/single-node tests; in scheduler pool mode this is the number of active frames. |
| `--scheduler <NAME>` | `local` | Frame executor: `local`, `slurm`, `pbs`. | Generate scheduler jobs on servers. |
| `--scheduler-mode <MODE>`, `--scheduler-strategy` | `array` | Scheduler execution mode: `array` or `pool`. | Use `pool` when a whole stage should be one Slurm/PBS submission. |
| `--scheduler-submit` | false | Call `sbatch`/`qsub` after preparing scripts. | Use after dry-run and script review. |
| `--scheduler-collect` | false | Collect finished Slurm/PBS frame directories. | Build `isomers.xyz` after the scheduler job finishes. |
| `--scheduler-array-throttle <N>`, `--array-throttle` | off | Limit simultaneously running Slurm/PBS array tasks. Ignored in pool mode. | Avoid queue or license floods in array mode. |
| `--scheduler-queue <NAME>`, `--scheduler-partition` | none | Slurm partition or PBS queue. | Match server policy. |
| `--scheduler-account <NAME>` | none | Slurm account or PBS project/account. | Clusters requiring project accounting. |
| `--scheduler-time <TIME>` | none | Walltime for each scheduler task or pool allocation. | Example: `02:00:00`. |
| `--scheduler-mem <SIZE>` | none | Memory for each scheduler task or pool allocation. | Example: `8G`. |
| `--scheduler-cpus-per-task <N>`, `--cpus-per-task` | backend parallelism | CPUs for each frame job. In pool mode the generated request is `jobs * cpus_per_task`. | Must not be smaller than `--xtb-parallel`, `--gaussian-nprocshared`, or `--orca-pal`. |
| `--scheduler-nodes <N>` | none | Nodes for each scheduler task or pool allocation. | Multi-node tasks or site policy. |
| `--scheduler-prelude <TEXT>` | empty | Shell snippet before worker execution. | `module load xtb`, environment activation, etc. |
| `--scheduler-job-name <NAME>` | `sayukiclus` | Slurm/PBS job name. | Distinguish stages. |
| `--scheduler-bin <COMMAND>` | current executable | SayukiClus binary called inside scheduler workers. | Use when login and compute node paths differ. |
| `--resume` | false | Reuse successful frame directories in `--workdir`. | Continue interrupted runs without rerunning completed frames. |
| `--energy-regex <REGEX>` | chosen backend preset decides | Regex with first capture group extracting energy from `run.log`. | Override for nonstandard logs, excited states, thermochemistry, or ONIOM. |
| `--energy-unit <UNIT>` | generic: `hartree`; presets may override | Captured energy unit: `hartree`, `kcal/mol`, `kj/mol`, `ev`. | Required when custom regex does not capture Hartree. |
| `-q`, `--quiet` | false | Suppress status output. | Use in batch scripts. |

Command placeholders for generic commands and presets:

| Placeholder | Expands to |
| --- | --- |
| `{input}` | `input.xyz` |
| `{output}` | configured result filename |
| `{index}`, `{frame}` | 1-based frame index |
| `{workdir}` | frame directory path |
| `{charge}` | resolved charge |
| `{multiplicity}`, `{mult}` | resolved multiplicity |
| `{uhf}` | resolved unpaired electron count |

Slurm/PBS scheduler flow with the default array mode:

```bash
sayukiclus run --config sayuki.toml --scheduler slurm --dry-run
sayukiclus run --config sayuki.toml --scheduler slurm --scheduler-submit
sayukiclus run --config sayuki.toml --scheduler slurm --scheduler-collect --workdir .sayukiclus/xtb-prod
```

Array mode generates one scheduler array task per frame. Each array task calls
the hidden `sayukiclus run-worker --frame-dir ...` command. Avoid writing
Slurm/PBS scripts that duplicate backend chemistry logic unless you are
debugging SayukiClus itself.

Pool mode uses one scheduler submission for the whole stage:

```bash
sayukiclus run --config sayuki.toml --scheduler slurm --scheduler-mode pool --dry-run
sayukiclus run --config sayuki.toml --scheduler slurm --scheduler-mode pool --scheduler-submit
sayukiclus status gaussian-optfreq
sayukiclus stop gaussian-optfreq --frame 12
sayukiclus collect gaussian-optfreq
```

In pool mode, the generated Slurm/PBS script requests one allocation with
`jobs * scheduler_cpus_per_task` CPUs and runs `sayukiclus run-pool`. The pool
supervisor starts at most `jobs` frame workers at a time. Slurm/PBS cgroups or
cpusets own actual core isolation on a shared cluster; SayukiClus does not try
to lock physical cores from user space. It controls how many backend processes
it starts inside the allocation, which prevents SayukiClus itself from
oversubscribing the CPUs it requested.

Frame cancellation is marker-based. `stop` writes a `cancel` file into the
selected frame directory; a running backend is checked at a low shared-filesystem
frequency, controlled by `SAYUKICLUS_CANCEL_POLL_SECONDS` and defaulting to 30
seconds. This keeps status/stop responsive enough for stuck frames without
hammering network storage. A frame that has not started yet is cancelled as
soon as the worker opens it.

Parallelism and CPU binding policy:

- xTB: `--xtb-parallel` is used for scheduler CPU inference and OMP/MKL/OpenBLAS thread variables.
- Gaussian: `--gaussian-nprocshared` is used for scheduler CPU inference and OMP/MKL/OpenBLAS thread variables.
- ORCA: `--orca-pal` is used for scheduler CPU inference; OMP/MKL/OpenBLAS thread variables default to `1` so each `%pal` rank does not spawn extra threaded work.
- Explicit `--scheduler-cpus-per-task` errors when smaller than backend parallelism.
- In pool mode, total requested CPUs are `jobs * scheduler_cpus_per_task`; set
  `jobs` to the number of frames that may run at once, not the total number of
  frames in the stage.

### xTB Options

The xTB preset builds `xtb input.xyz --opt ...`, collects `xtbopt.xyz`, and
extracts `TOTAL ENERGY` in Hartree.

Most users should set these values through `[xtb]`; CLI forms are useful for
temporarily testing GFN levels, parallelism, or convergence controls.

| Option | Default | Meaning | Suggested use |
| --- | --- | --- | --- |
| `--xtb-bin <COMMAND>` | `xtb` | xTB executable. | Set to a module path or wrapper script on servers. |
| `--xtb-method <NAME>` | none | Select the xTB method override; currently `gxtb`. | Requires a g-xTB-enabled xTB binary; gas phase only and conflicts with `--xtb-gfn` and structured solvent settings. |
| `--xtb-gfn <N>` | none | Pass `--gfn N`. | Use `2` for typical organic conformers, `1` when appropriate for heavier systems. |
| `--xtb-opt-level <LEVEL>`, `--xtb-opt` | xTB internal default | Pass `--opt <LEVEL>`. SayukiClus omits this flag when unset. | Use `tight`/`vtight` before final clustering; `loose` for prefilters. |
| `--xtb-acc <REAL>` | xTB internal default | Pass `-a`. SayukiClus omits this flag when unset. Lower is tighter. | Tighten if SCF noise affects ranking. |
| `--xtb-etemp <REAL>` | xTB internal default | Pass `--etemp`. SayukiClus omits this flag when unset. | Useful for difficult electronic convergence. |
| `--xtb-cycles <N>` | xTB internal default | Pass `--cycles`. SayukiClus omits this flag when unset. | Increase for difficult optimizations. |
| `--xtb-parallel <N>` | xTB internal default | Pass `-P`. SayukiClus omits this flag when unset. | Coordinate with `--jobs`: total cores are roughly `jobs * xtb_parallel`. |
| `--xtb-solvent <NAME>` | none | Solvent name for implicit solvent. | Use when conformer ordering depends on solvent. |
| `--xtb-solvent-model <MODEL>` | `alpb` if solvent is set | Select solvent model. Accepted values: `alpb`, `gbsa`. Requires `--xtb-solvent`. | Keep `alpb` unless you need `gbsa` compatibility. |
| `--xtb-solvent-reference <REF>` | none | Extra solvation reference token. Requires `--xtb-solvent`. | Use for xTB reference states such as `bar1M`. |
| `--xtb-input <PATH>` | none | Pass an absolute path to xTB `--input`. | Use for xcontrol constraints or advanced xTB blocks. |
| `--xtb-namespace <NAME>` | none | Pass `--namespace`. | Avoid file collisions in unusual xTB workflows. |
| `--xtb-strict` | false | Pass `--strict`. | Turn xTB warnings into hard failures. |
| `--xtb-copy-input` | false | Pass `--copy`. | Copy xcontrol into each xTB run. |
| `--xtb-no-restart` | false | Pass `--norestart`. | Avoid stale restart behavior. |
| `--xtb-args <ARGS>` | empty | Append raw xTB arguments last. | Escape hatch for options not modeled yet. |

For `--xtb-method gxtb`, normal closed shells omit `--uhf` because upstream
g-xTB interprets even `--uhf 0` as unrestricted. Explicit `--uhf 0` preserves
that upstream force-unrestricted behavior. Successful XYZ comments record
`method=gxtb`; resume reuse also requires an exact command match.

### ORCA Options

The ORCA preset writes `orca.inp`, runs `orca orca.inp`, collects `orca.xyz`,
and extracts `FINAL SINGLE POINT ENERGY`.

Most users should set these values through `[orca]`; CLI forms are useful for
temporarily testing routes, `pal`, or wrapper paths.

| Option | Default | Meaning | Suggested use |
| --- | --- | --- | --- |
| `--orca-bin <COMMAND>` | `orca` | ORCA executable. | Set to the full ORCA path or a module wrapper. |
| `--orca-keywords <TEXT>`, `--orca-simple-input` | `B97-3c Opt XYZFILE` | Simple input line after `!`. `XYZFILE` is appended if missing. | Put method, basis, Opt/SP, and `XYZFILE` style options here. |
| `--orca-blocks <TEXT>` | empty | Extra ORCA blocks before coordinates. | Add `%scf`, `%mdci`, `%cpcm`, constraints, or memory blocks. |
| `--orca-pal <N>` | none | Write `%pal nprocs N end`. Must be positive. | Coordinate with `--jobs` to avoid oversubscription. |
| `--orca-input-name <PATH>`, `--orca-input-file` | `orca.inp` | Generated input filename inside each frame directory. | Change only to satisfy wrapper conventions. |

If an ORCA job exits successfully but does not write `orca.xyz`, SayukiClus
writes the input geometry as an ORCA fallback result and still records the
parsed `FINAL SINGLE POINT ENERGY`.

### Gaussian Options

The Gaussian preset writes `gaussian.gjf`, runs `g16 < gaussian.gjf`, extracts
common SCF, MPn, CCSD(T), and TD-HF/TD-DFT energies, and recovers coordinates
from the last orientation block. Logs containing `Error termination` fail the
frame. If no optimized coordinates are parseable and the log is otherwise
successful, SayukiClus writes the input geometry as a single-point fallback.

Most users should set these values through `[gaussian]`; CLI forms are useful
for temporarily changing the route, resources, or checkpoint policy.

| Option | Default | Meaning | Suggested use |
| --- | --- | --- | --- |
| `--gaussian-bin <COMMAND>` | `g16` | Gaussian executable. Aliases `g16`/`g09` also select this backend. | Set to cluster wrapper command if needed. |
| `--gaussian-route <TEXT>`, `--gaussian-keywords` | `#P B3LYP/6-31G(d) Opt` | Route section. Leading `#` is optional. | Use MP2, post-HF, TDDFT, frequency, or single-point routes here. |
| `--gaussian-input-name <PATH>`, `--gaussian-input-file` | `gaussian.gjf` | Generated input filename inside each frame directory. | Keep default unless a wrapper expects a fixed name. |
| `--gaussian-title <TEXT>` | `SayukiClus frame` | Title section. | Useful for tracing batch jobs. |
| `--gaussian-link0 <TEXT>` | empty | Extra raw Link 0 lines. | Add `%OldChk`, `%RWF`, `%NoSave`, or site-specific controls. |
| `--gaussian-extra-section <TEXT>`, `--gaussian-extra-sections` | empty | Extra sections after coordinates. | Use for modredundant constraints, basis/ECP blocks, or scan definitions. |
| `--gaussian-mem <SIZE>` | none | Write `%Mem=SIZE`. | Use server allocation, e.g. `8GB`. |
| `--gaussian-nprocshared <N>`, `--gaussian-nproc`, `--gaussian-parallel` | none | Write `%NProcShared=N` in generated inputs; templates may use `%NProc` or `%NProcShared`. Must be positive. | Coordinate with `--jobs` and scheduler cores. |
| `--gaussian-chk <PATH>` | `gaussian.chk` | Write `%Chk=PATH`. | Keep checkpoint files for restart, frequency, or orbital analysis. |
| `--gaussian-no-chk` | false | Do not write `%Chk`. | Use when scratch policy forbids keeping chk files. |

Suggested Gaussian scenarios:

- MP2 optimization: `--gaussian-route "MP2/6-31G(d) Opt"` and keep `--gaussian-chk`.
- TDDFT single point: use a TD route and set `--energy-regex` if you need a
  specific excited-state value rather than the SayukiClus Gaussian adapter's
  built-in total-energy patterns.
- Failed optimizations: use `sayukiclus log <stage> <frame>` for the backend
  log; frames with `Error termination` are failed and can be reviewed with
  `failed <stage>` or `inspect --failed`.

### MOPAC Options

The MOPAC preset writes `mopac.mop`, runs MOPAC, cats `.out` and `.arc` into
`run.log`, collects `mopac.xyz`, and extracts `FINAL HEAT OF FORMATION` as
kcal/mol unless `--energy-unit` is explicitly set.

Most users should set these values through `[mopac]`; CLI forms are useful for
temporary keyword or executable changes.

| Option | Default | Meaning | Suggested use |
| --- | --- | --- | --- |
| `--mopac-bin <COMMAND>` | `mopac` | MOPAC executable. | Set to a module wrapper on servers. |
| `--mopac-keywords <TEXT>` | `PM7` | MOPAC keyword line. | Add `PRECISE`, solvent, charge/spin keywords, or method changes. |
| `--mopac-input-name <PATH>`, `--mopac-input-file` | `mopac.mop` | Generated input filename. | Keep default unless a wrapper expects another name. |
| `--mopac-title <TEXT>` | `SayukiClus frame` | First comment line. | Useful for log tracing. |
| `--mopac-extra-lines <TEXT>`, `--mopac-extra-section` | empty | Extra lines after coordinates. | Use for extra MOPAC sections. |

### ASE Bridge Options

`run --backend ase` is for user-provided Python scripts that optimize or
single-point each frame. The script is copied into every frame directory.

Most users should set these values through `[ase]`; CLI forms are useful for
temporarily changing the Python environment, script, or energy parser.

| Option | Default | Meaning | Suggested use |
| --- | --- | --- | --- |
| `--ase-python <COMMAND>`, `--ase-python-bin` | `python3` | Python or shell command used to run the script. | Use a virtualenv path on servers. |
| `--ase-script <PATH>`, `--ase-runner`, `--ase-bridge` | required | User ASE bridge script. | Use for MLFF, custom calculators, constraints, or calculator chains. |
| `--ase-result <PATH>`, `--ase-result-xyz` | `ase.xyz` | Result XYZ written by the bridge. | Must match what the script writes. |
| `--ase-energy-regex <REGEX>` | `ASE_ENERGY=...` or `ASE_ENERGY: ...` | Regex for energy in `run.log`. | Override when script logs another label. |
| `--ase-energy-unit <UNIT>` | `ev` | ASE energy unit, unless global `--energy-unit` is set. | ASE calculators usually report eV. |

Environment variables passed to the ASE run script:

| Variable | Meaning |
| --- | --- |
| `SAYUKICLUS_INPUT` | Input XYZ, normally `input.xyz`. |
| `SAYUKICLUS_OUTPUT` | Expected output XYZ. |
| `SAYUKICLUS_CHARGE` | Resolved charge. |
| `SAYUKICLUS_MULTIPLICITY` | Resolved multiplicity. |
| `SAYUKICLUS_UHF` | Resolved UHF count. |
| `SAYUKICLUS_FRAME_INDEX` | 1-based frame index. |

### MAPLE Options

The MAPLE preset writes `maple.inp`, runs the MAPLE CLI, parses `Energy:` as
Hartree, collects `maple_opt.xyz` for optimization jobs, and falls back to the
input geometry for single-point and frequency jobs. TS, IRC, NEB, and PES scan
collection are not supported or planned for the MAPLE backend. Most users should set
these values through `[maple]`; CLI forms are useful for wrapper paths,
model/device changes, or small smoke tests.

| Option | Default | Meaning | Suggested use |
| --- | --- | --- | --- |
| `--maple-bin <COMMAND>` | `maple` | MAPLE executable or wrapper command. | Set to a module wrapper or full path on servers. |
| `--maple-input-name <PATH>`, `--maple-input-file` | `maple.inp` | Generated MAPLE input filename inside each frame directory. | Keep default unless a wrapper expects another name. |
| `--maple-model <NAME>` | `ani2x` | `#model` header written to MAPLE input. | Choose a MAPLE-supported model for the element set. |
| `--maple-task <TASK>` | `opt` | MAPLE task header. Accepted values: `sp`, `opt`, `freq`; other MAPLE tasks are not supported. | Use `opt` for geometry cleanup, `sp` for single-point MLFF energies, or `freq` for a frequency-check geometry handoff. |
| `--maple-device <DEVICE>` | none | Optional `#device` header such as `cpu` or `gpu0`. | Keep device selection explicit on shared servers. |
| `--maple-opt-method <M>`, `--maple-method` | MAPLE default | Optimization `method` parameter. | Use values such as `lbfgs` when you want a reproducible route. |
| `--maple-opt-level <L>`, `--maple-level` | MAPLE default | Optimization convergence `level` parameter. | Use `tight`, `medium`, or another MAPLE level as appropriate. |
| `--maple-opt-max-iter <N>`, `--maple-max-iter`, `--maple-cycles` | MAPLE default | Optimization `max_iter` parameter. Must be positive. | Bound quick smoke tests or difficult optimizations. |
| `--maple-args <ARGS>` | empty | Raw MAPLE CLI arguments appended after the input file. | Escape hatch for MAPLE options not modeled yet. |

### Open Babel Options

The Open Babel preset is for conversion, hydrogen handling, 3D generation, and
force-field preoptimization. SayukiClus does not set an energy regex for this
adapter.

Most users should set these values through `[openbabel]`; CLI forms are useful
for temporary force-field preprocessing changes.

| Option | Default | Meaning | Suggested use |
| --- | --- | --- | --- |
| `--obabel-bin <COMMAND>`, `--openbabel-bin` | `obabel` | Open Babel executable. | Set to a module wrapper if needed. |
| `--obabel-gen3d`, `--openbabel-gen3d` | false | Pass `--gen3d`. | Generate initial 3D structures from sparse inputs. |
| `--obabel-add-hydrogens`, `--openbabel-add-hydrogens` | false | Pass `-h`. Cannot combine with delete hydrogens. | Add hydrogens before force-field preopt. |
| `--obabel-delete-hydrogens`, `--openbabel-delete-hydrogens` | false | Pass `-d`. Cannot combine with add hydrogens. | Remove hydrogens for heavy-atom comparisons. |
| `--obabel-minimize`, `--openbabel-minimize` | false | Pass `--minimize`. | Run cheap preoptimization. |
| `--obabel-ff <NAME>`, `--obabel-forcefield`, `--openbabel-ff` | none | Force field for minimization. | Typical values are `MMFF94` or `UFF`. |
| `--obabel-steps <N>`, `--openbabel-steps` | Open Babel internal default | Minimization steps. SayukiClus omits this flag when unset. Must be positive. | Increase for rough initial geometries. |
| `--obabel-crit <VALUE>`, `--openbabel-crit` | Open Babel internal default | Convergence criterion. SayukiClus omits this flag when unset. | Tighten only for preoptimization consistency. |
| `--obabel-sd`, `--openbabel-sd` | false | Use steepest descent. | Useful for very rough structures. |
| `--obabel-newton`, `--openbabel-newton` | false | Use Newton2Num. | Try when steepest descent stalls. |
| `--obabel-log`, `--openbabel-log` | false | Print minimization log. | Enable for troubleshooting. |
| `--obabel-args <ARGS>`, `--openbabel-args` | empty | Append raw Open Babel args last. | Escape hatch for unsupported options. |

## `sample`

`sample` runs one sampling command in a sample work directory and collects a
multi-frame XYZ.

```bash
sayukiclus sample -i input.xyz -o sampled.xyz --engine crest
```

Most users should set these values through `[sample]`, `[crest]`, or
`[ase_sample]`; CLI forms are useful for dry-runs, server smoke tests, or
temporary sampling controls.

| Option | Default | Meaning | Suggested use |
| --- | --- | --- | --- |
| `--config <PATH>` | none | Load config before CLI overrides. | Store CREST or ASE sampling defaults. |
| `-i`, `--input <PATH>` | `input.xyz` | Starting structure; accepts `.xyz`, `.gjf`, and inline ORCA `.inp`, then writes canonical `input.xyz` inside the sample workdir. | Use one starting structure for CREST or ASE-MD sampling. |
| `-o`, `--output <PATH>` | `sampled.xyz` | Collected sampled ensemble. | Feed this into `isostat` or `workflow`. |
| `--engine <ENGINE>` | `crest` | Sampling engine. Accepted values: `crest`, `ase-md`. Aliases for ASE include `ase`, `ase-sample`, `ase-sampling`. | Use CREST for established iMTD-GC style sampling; ASE-MD for custom MLFF/MD scripts. |
| `--sample-stride <N>`, `--trajectory-stride`, `--stride` | `1` | Keep the first collected frame and then every Nth frame. | Thin dense MD trajectories before `isostat`. |
| `--crest-bin <COMMAND>` | `crest` | CREST executable or shell command prefix. | Use module wrappers or full paths. |
| `--crest-input <PATH>` | none | CREST 3 TOML input copied into the sample workdir. | Use for structured CREST v3/v4 inputs. |
| `--crest-cinp <PATH>` | none | CREST xTB constraint input copied into the sample workdir. | Use when constraints should apply throughout CREST's internal xTB stages. |
| `--crest-fix-atoms <LIST>` | off | Generate a `$fix` atoms block in the CREST `--cinp` file. | Use for exact fixed-atom xTB stages inside CREST. |
| `--crest-constrain-atoms <LIST>` | off | Generate a `$constrain` atoms block in the CREST `--cinp` file. | Use for softer pairwise harmonic constraints. |
| `--crest-force-constant <F>` | xTB default | Force constant for generated `$constrain` blocks. | Tighten or loosen generated constraints; requires `--crest-constrain-atoms`. |
| `--crest-wall <auto|BOHR>` | off | Generate a spherical `$wall` potential. Numeric radii are in Bohr, matching xTB input. | Confine weak complexes during CREST dynamics. |
| `--crest-wall-atoms <LIST|all>` | `all` | Atom selection for the generated wall. | Use a subset only when you know the intended cavity target. |
| `--crest-wall-potential <NAME>` | `logfermi` | Potential name written in `$wall`. | `logfermi` is the practical default for confinement. |
| `--crest-cma` | false | Add `$cma` so the structure is shifted/aligned around the origin before wall evaluation. | Helpful because xTB wall potentials are origin-centered. |
| `--crest-runtype <TYPE>` | CREST internal default | Accepted values: `v3`, `v4`, `nci`, `entropy`, `screen`, `mdopt`. SayukiClus omits this flag when unset. | Select the CREST workflow explicitly. |
| `--crest-mtd-routes <N>`, `--crest-routes` | none | Set the CREST MTD route count; SayukiClus passes this as `-nmtd <N>` and validates it against `--threads`/`threads_per_route`. | Use for layouts such as 12 MTD routes. |
| `--crest-threads-per-route <N>`, `--crest-cores-per-route`, `--crest-cpus-per-route` | none | Intended thread count per MTD route; with the route count it can derive total `-T`, but CREST still owns internal thread distribution. | For example, 12 routes x 8 threads gives total `-T 96`. |
| `--crest-args <ARGS>` | empty | Append raw CREST args last. | Use for CREST options not modeled yet. |
| `--ase-python <COMMAND>` | `python3` | Python/shell command for `--engine ase-md`. | Use a virtualenv or MLFF environment. |
| `--ase-script <PATH>` | required for `ase-md` | User ASE sampling script copied into the workdir. | Generate conformers with MD, random distortions, MLFF, or custom heuristics. |
| `--ase-output <PATH>`, `--ase-sample-output`, `--ase-sampled-output` | `ase_sampled.xyz` | Output file the ASE script writes inside the workdir. | Must match the script. |
| `--ase-args <ARGS>` | empty | Extra raw args after the ASE script. | Pass script-specific temperatures, steps, seeds, or model paths. |
| `--ase-temperature <K>`, `--ase-temperature-k` | none | ASE-MD temperature metadata and environment value. | Keep sampler settings visible in output comments/reports. |
| `--ase-timestep <FS>`, `--ase-timestep-fs` | none | ASE-MD timestep metadata and environment value. | Record the MD integration step. |
| `--ase-friction <VALUE>` | none | ASE-MD friction metadata and environment value. | Record Langevin or thermostat damping. |
| `--ase-model <TEXT>` | none | ASE-MD model/calculator label. | Record the MLFF model or calculator family. |
| `--ase-seed <N>` | none | ASE-MD random seed metadata and environment value. | Make scripted sampling reproducible. |
| `--ase-device <TEXT>` | none | ASE-MD device label. | Record `cpu`, `cuda`, `mps`, or a site-specific device string. |
| `--threads <N>`, `-T <N>` | none | Threads passed to the sampling engine. Must be positive when provided. | Match server allocation. |
| `--charge <N>` | CREST: omitted unless set; ASE-MD: `0` | Molecular charge. | Required for charged systems. |
| `--uhf <N>` | CREST: omitted unless set; ASE-MD: `0` | Unpaired electron count. | Required for open-shell systems. |
| `--collect <MODE>` | `conformers` | `conformers`, `rotamers`, or `both`. ASE-MD currently supports `conformers` only. | Use `both` when CREST rotamers matter for downstream analysis. |
| `--conformers-output <PATH>` | derived split path | Write collected conformers separately. | Keep CREST conformers and rotamers separate. |
| `--rotamers-output <PATH>` | derived split path | Write collected rotamers separately. | Preserve CREST rotamer output. |
| `--workdir <PATH>` | `.sayukiclus/sample-*` | Sample work root. | Use with `--resume` for long CREST jobs. |
| `--dry-run` | false | Print planned sampling command. | Recommended before real CREST/ASE jobs. |
| `--resume` | false | Reuse existing collected sample output in `--workdir`. | Continue after interrupted sampling. |
| `--keepdir` | false | Pass `--keepdir` to CREST. | Keep CREST internal directories for debugging. |
| `-q`, `--quiet` | false | Suppress status output. | Use in scripts. |

`mtd_routes` and `threads_per_route` can also be set under `[crest]`.
SayukiClus passes `mtd_routes` as CREST `-nmtd`, validates the product,
derives the total `-T` when needed, and prefixes the command with
`SAYUKICLUS_CREST_MTD_ROUTES`, `SAYUKICLUS_CREST_THREADS_PER_ROUTE`, and
`SAYUKICLUS_CREST_TOTAL_THREADS`. CREST has no separate per-MTD thread flag, so
`threads_per_route` is a total-budget derivation rather than strict route
binding.

ASE-MD sample scripts receive:

| Variable | Meaning |
| --- | --- |
| `SAYUKICLUS_ENGINE` | `ase-md`. |
| `SAYUKICLUS_INPUT` | Input XYZ, normally `input.xyz`. |
| `SAYUKICLUS_OUTPUT` | Expected output XYZ, normally `ase_sampled.xyz`. |
| `SAYUKICLUS_CHARGE` | Charge resolved for ASE-MD; fallback `0`. |
| `SAYUKICLUS_UHF` | UHF count resolved for ASE-MD; fallback `0`. |
| `SAYUKICLUS_THREADS` | Present only when `--threads` is set. |
| `SAYUKICLUS_TEMPERATURE_K` | Present when `--ase-temperature` is set; six-decimal K value. |
| `SAYUKICLUS_TIMESTEP_FS` | Present when `--ase-timestep` is set; six-decimal fs value. |
| `SAYUKICLUS_FRICTION` | Present when `--ase-friction` is set. |
| `SAYUKICLUS_MODEL` | Present when `--ase-model` is set. |
| `SAYUKICLUS_SEED` | Present when `--ase-seed` is set. |
| `SAYUKICLUS_DEVICE` | Present when `--ase-device` is set. |

Collected sample frames receive `sample_engine=...`, `sample_stride=...`, and
ASE-MD metadata labels such as `sample_temperature_K=...` when those values are
provided. `isostat --report` summarizes these labels in its provenance section.

## `workflow`

`workflow` runs a source stage and then calls `isostat`.

```bash
sayukiclus workflow --source run -i traj.xyz -o cluster.xyz --backend xtb
sayukiclus workflow --source sample -i input.xyz --engine crest -o cluster.xyz
sayukiclus workflow --source thermo -i outputs/isomers.orca-freq.xyz --energy-key G
sayukiclus workflow --source isostat -i outputs/isomers.free-energy.xyz --energy-key G
```

Most users should describe full pipelines through `[workflow]` plus the
source/backend/isostat config sections; CLI forms are useful for one-off source,
output, or resource overrides.

| Option | Default | Meaning | Suggested use |
| --- | --- | --- | --- |
| `--config <PATH>` | none | Load config before CLI overrides. | Preferred for repeatable production runs. |
| `--source <SOURCE>` | `run` | Select source stage. Accepted values: `run`, `sample`, `thermo`, `isostat`. Aliases include `runner`, `frames`, `sampling`, `crest`, `shermo`, `free-energy`, `cluster`, `sort`. | Use `run` for per-frame optimizers; `sample` for CREST/ASE-MD; `thermo` for RRHO/qRRHO write-back; `isostat` for pure post-processing. |
| `-i`, `--input <PATH>` | `traj.xyz` for `run`, `input.xyz` for `sample`, `outputs/isomers.orca-freq.xyz` for `thermo`, `isomers.xyz` for `isostat` | Source input; initial `run`/`sample` sources accept `.xyz`, `.gjf`, and inline ORCA `.inp`, while `thermo`/`isostat` consume XYZ outputs. | One command can switch source without changing downstream isostat options. |
| `-o`, `--output <PATH>` | `cluster.xyz` | Final clustered XYZ. | This is not the intermediate ensemble. |
| `--report <PATH>`, `--report-output <PATH>` | none | Write isostat report. | Recommended for production workflows. |
| `--isomers-output <PATH>` | `isomers.xyz` for `run`; `outputs/isomers.free-energy.xyz` for `thermo` | Intermediate output for `--source run` or `--source thermo`. | Keep optimized structures or free-energy-labelled structures for later stages. |
| `--sample-output <PATH>` | `sampled.xyz` | Intermediate output for `--source sample`. | Keep raw sampled ensemble before clustering. |
| `--dry-run` | false | Dry-run the source stage. | Check commands without running source jobs. |
| `--workdir <PATH>` | source-derived | Source work root: `.sayukiclus/run-*` for `run`, `.sayukiclus/sample-*` for `sample`, `.sayukiclus/orca-freq` for `thermo`. | Use with `--resume` or to point thermo at ORCA frequency logs. |
| `--resume` | false | Reuse completed source work where supported. | Continue interrupted workflows. |
| `--charge <N>` | source-derived | Override source charge. `run` falls back to frame comments or `0`; `sample` follows sample rules. | Passed to run or sample depending on `--source`. |
| `--uhf <N>` | source-derived | Override source UHF count. `run` derives from multiplicity; `sample` follows sample rules. | Passed to run or sample depending on `--source`. |
| `-q`, `--quiet` | false | Suppress status output. | Use in batch scripts. |

`workflow` also accepts:

- All `run` core and backend options when `--source run`.
- All `sample` options when `--source sample`.
- Thermochemistry options from `thermo` when `--source thermo`, including
  `--thermo-engine`, `--thermo-output`, `--log-pattern`, `-T`, `--pressure`,
  `--freq-scale`, `--freq-floor`, and `--symmetry`.
- All `isostat` options for the final clustering stage; with `--source isostat`,
  these are the only active workflow options.

Use `workflow` for short, repeatable pipelines. Use separate `run`/`sample` and
`isostat` commands when you want to inspect or manually edit the intermediate
ensemble before clustering.

## `inspect`

`inspect` summarizes completed frame jobs from a run root or `.sayukiclus`.
It is deliberately offline: it reads `manifest.json` and per-frame
`status.json` files only, and never calls `squeue` or `qstat`.

| Option | Default | Meaning | Suggested use |
| --- | --- | --- | --- |
| positional `PATH` | `.sayukiclus` | Run root or `.sayukiclus` directory. | Point directly at `.sayukiclus/run-*` for one run. |
| `-w`, `--workdir <PATH>` | `.sayukiclus` | Same role as positional path. | Useful in scripts where positional paths are inconvenient. |
| `--failed` | false | Show only failed frame jobs. | Quickly find frames to inspect or rerun. |
| `-h`, `--help` | false | Show help. | Reference. |

## `doctor`

`doctor` checks platform, config loading, input planning, sample planning, and
backend binary availability. Its default path is static: it resolves configured
programs but does not execute them. `--probe-executables` explicitly opts into
version/capability probes and ASE/RDKit imports; Python probes use isolated mode
and a safe working directory so project-local shadow modules are not imported.
RDKit remains optional rather than a normal SayukiClus runtime dependency.
With `--strict`, any failed check returns a nonzero exit status.

Most users should use `doctor --config sayuki.toml --strict` for one real task,
`doctor --project --strict` for project-level stage links, and
`doctor --no-plan` for no-input server environment checks.

| Option | Default | Meaning | Suggested use |
| --- | --- | --- | --- |
| `--config <PATH>` | none | Load config for planning checks. | Validate `sayuki.toml` before a run. |
| `--project [PATH]` | `sayuki.project.toml` | Load a project index and check stage configs, inputs, templates, workdirs, links to earlier stage outputs, and Gaussian/ORCA core-memory controls in templates. | Use before running a `project init` production chain. |
| `--crest` | false | Also check CREST availability. | Use before `sample --engine crest`. |
| `--ase` | false | Also check ASE Python/script availability; importability is tested only with `--probe-executables`. | Use before `run --backend ase` or `sample --engine ase-md`. |
| `--maple` | false | Also check MAPLE executable availability. | Use before `run --backend maple` on a site where MAPLE is installed. |
| `--rdkit` | false | Also resolve the selected Python for optional torsion-file helpers; importability is tested only with `--probe-executables`. | Use before running `examples/rdkit_gentor_torsions.py` or another RDKit/SMARTS bridge. |
| `--probe-executables` | false | Execute resolved version/capability probes and isolated ASE/RDKit imports. Configured program paths are trusted and run only after this explicit opt-in. | Use when validating an environment you trust; omit for routine inspection of a newly received task. |
| `--strict` | false | Exit nonzero if any check fails. | Use in CI or server preflight scripts. |
| `--no-plan` | false | Skip config/input planning checks. | Check binary availability without requiring input files. |
| `--source <NAME>` | `run` or config | Workflow source for planning checks: `run`, `sample`, `thermo`, or `isostat`. | Check run/sample workflows; `thermo` and `isostat` have no external source binary plan. |
| `--engine <NAME>` | `crest` or config | Sample engine when source is `sample`: `crest` or `ase-md`. | Check sampling commands and required scripts. |
| `--backend <NAME>` | CLI: `generic`; config may override | Backend preset for planning checks. | Use with backend-specific `--*-bin` options. |
| `--xtb-bin <COMMAND>` | `xtb` | xTB executable for checks. | Verify module wrappers. |
| `--orca-bin <COMMAND>` | `orca` | ORCA executable for checks. | Verify its path statically, or its version with `--probe-executables`. |
| `--gaussian-bin <COMMAND>` | `g16` | Gaussian executable for checks. | Verify `g16`, `g09`, or wrapper availability. |
| `--mopac-bin <COMMAND>` | `mopac` | MOPAC executable for checks. | Verify MOPAC path. |
| `--ase-python <COMMAND>` | `python3` | Python command for ASE bridge checks. With `--probe-executables`, direct Python executables get an isolated `ase-import` probe; custom command strings or non-Python wrappers warn and skip it. | Verify virtualenv or Conda environment. |
| `--ase-script <PATH>` | none | ASE script used for planning checks. | Required when checking `--backend ase`. |
| `--rdkit-python <COMMAND>` | `python3` | Python executable used by `--rdkit`. With `--probe-executables`, direct Python executables get an isolated `rdkit-import` probe; custom command strings or non-Python wrappers warn and skip it. | Point at the Conda/virtualenv Python that has RDKit installed. |
| `--obabel-bin <COMMAND>`, `--openbabel-bin` | `obabel` | Open Babel executable for checks. | Verify Open Babel path. |
| `--input <PATH>` | `traj.xyz` or config | Input used for planning checks. | Point at a small test trajectory. |
| `--workdir <PATH>` | source-derived | Work root used for planning checks. | Check resume paths or permissions. |
| `--first <N>` | all frames | Plan only first `N` frames. | Fast preflight. |
| `--frames <LIST>` | all frames | Plan selected 1-based frames and ranges. | Check recovery commands before rerunning failures. |
| `-h`, `--help` | false | Show help. | Reference. |

`doctor` also accepts the same run/backend/sample options as `workflow`;
unsupported or misconfigured backend options are caught during planning. Use
`--no-plan` for no-input server environment checks,
`--config sayuki.toml --strict` for one-stage config/input checks, and
`--project --strict` for multi-stage projects. Project checks recognize
intermediate files produced by earlier stages and report OK/WARN/FAIL for
Gaussian `%NProc/%NProcShared/%Mem` and ORCA `%pal/%maxcore`.
For CREST sampling stages, it reports whether native TOML `chrg/uhf` settings
are overridden by `[sample].charge/uhf`.
When multiple calculation stages explicitly set `charge`, `multiplicity`, or
`uhf`, `doctor --project` checks them for consistency; CREST/xTB `uhf` values
are compared to Gaussian/ORCA multiplicity through `uhf + 1`.
Gaussian optfreq can be followed directly by thermochemistry. When an ORCA
single-point stage is present, project checks also verify that ORCA SP reads
geometry from an earlier Gaussian or ORCA optfreq stage instead of accidentally
reading xTB/CREST output.
If a Gaussian route/template uses `GenECP`, project checks also verify that
SDD/ECP element groups contain only period-4-or-later elements while period
1-3 elements stay in the light-element basis group. It does not replace small
real smoke jobs, because convergence still depends on the system and backend
settings.
