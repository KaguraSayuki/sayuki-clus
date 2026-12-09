# SayukiClus Maintainer Guide

This page is for the person who looks after SayukiClus for a research group: installs it, writes the site settings, chooses the group's methods, and helps members when a job goes wrong. None of it needs root or a system administrator. Members need only the [quick start](quickstart.en.md) and the [manual](manual.en.md); every field named here is in the [job reference](job-reference.en.md).

## 1. Install

SayukiClus is one static binary. Each release has an archive for x86_64 and arm64 Linux, for Apple silicon and Intel Macs, and for Windows, plus `SHA256SUMS`. On a cluster, the installer picks the archive, checks it against `SHA256SUMS`, installs the binary into `PREFIX/bin`, and runs the smoke test it ships:

```bash
curl -fsSL https://raw.githubusercontent.com/KaguraSayuki/sayuki-clus/main/scripts/install-release.sh | sh -s -- latest --prefix ~/.local --force
```

For the whole group, install into a directory the group can read, such as a shared software directory, and give the group read access:

```bash
curl -fsSL https://raw.githubusercontent.com/KaguraSayuki/sayuki-clus/main/scripts/install-release.sh | sh -s -- latest --prefix /share/grp/sayukiclus --force
chmod -R g+rX /share/grp/sayukiclus
```

Members add `/share/grp/sayukiclus/bin` to `PATH` in their `~/.bashrc`. To update, run the same line again; a job carries the version of its own state, and a wrap-up job already in the queue runs the binary that is at that path when it starts, so update between steps when you can. A pinned version, such as `v1.0.0`, replaces `latest` in the line.

Windows and Mac builds are for files on a PC: `isostat`, `gen`, `thermo`, and `report.html` and `workbench.html` in a browser. Jobs are meant for the Linux cluster.

## 2. Programs in your own directory

SayukiClus runs CREST, xTB, Gaussian, and ORCA; it does not install them. Install them as you would for your own jobs, under your home or the group's directory, or use the cluster's modules. Each program's `load` lines in `site.toml` are written into every calculation's `run.sh` before the program runs:

```toml
[programs.gaussian]
load = """
export g16root=/share/grp/apps
source $g16root/g16/bsd/g16.profile
export GAUSS_SCRDIR=/tmp
"""

[programs.orca]
load = """
export PATH=/share/grp/apps/orca_6_1_1:$PATH
export LD_LIBRARY_PATH=/share/grp/apps/orca_6_1_1:$LD_LIBRARY_PATH
module load openmpi/4.1
"""

[programs.crest]
load = "export PATH=/share/grp/apps/crest:$PATH"
```

`command` names the program when it is not called `crest`, `xtb`, `g16`, or `orca`. ORCA is started by its full path, because it refuses to run in parallel otherwise; give it the Open MPI it was built with.

Members run the programs as themselves, so every directory on the way to a program must let them in. The probe below checks this for each member who runs it, and names the first closed directory with the `chmod` its owner can run, such as `chmod g+x /share/grp/apps`.

## 3. Site settings

Start from a job script that works on the cluster, such as the one you submit Gaussian with:

```bash
sayukiclus site init --from g16.sh
```

It reads the scheduler (Slurm or PBS), queue, account, cores, memory, time limit, `module load` lines, and mail address into `~/.sayukiclus/site.toml`, then submits a probe job. On a compute node, the probe loads each program and runs one cheap single point with the site's cores and memory (Gaussian HF/3-21G, ORCA HF-3c, xTB GFN2, and `crest --version`), and checks that `sayukiclus` runs there, that job dependencies and mail work, and whether compute nodes may submit jobs, which `advance = "auto"` needs. When the probe job has ended:

```bash
sayukiclus site probe
```

It lists what works and what to change. Fix the load lines in `site.toml` and run `sayukiclus site init` again, which probes the settings in place; `site init --from job.sh --force` reads a script again and keeps the keys it does not set. Without a scheduler, the probe runs at once on this machine. `sayukiclus site show` prints the settings in force and the file each came from.

The scheduler fields:

```toml
[scheduler]
kind = "slurm"          # local, slurm, or pbs
queue = "cpu"
account = "grp"         # left out when not needed
cores = 32              # for each calculation
memory_gb = 120
walltime = "24:00:00"
max_queued_jobs = 20    # array tasks in the queue at once
notify = "mail"         # mail to the user, an address, or none
```

`notify = "mail"` asks the scheduler to mail whoever submitted the step when its wrap-up job ends. The scheduler sends it as its own user, so check that a probe's mail arrives.

PBS is experimental in 1.0. SayukiClus writes PBS Pro scripts (`#PBS -J` arrays, `PBS_ARRAY_INDEX`, `qsub -W depend=afterany:ID`), tested against a simulated PBS but not yet on a real cluster. On a PBS cluster, run the probe, look at the scripts of the first real step in `.sayuki/jobs/`, and report what fails.

## 4. Share the settings with the group

Members combine up to three site files, field by field, the first one found winning:

1. their own `~/.sayukiclus/site.toml`, or `$SAYUKICLUS_HOME/site.toml`;
2. the file `$SAYUKICLUS_SITE` names;
3. `share/sayukiclus/site.toml` beside the binary's `bin/`, for a group install.

For a group install, write the group's file once:

```bash
sayukiclus site export -o /share/grp/sayukiclus/share/sayukiclus/site.toml
chmod g+r /share/grp/sayukiclus/share/sayukiclus/site.toml
```

Every member then has the group's settings with no step of their own, and a member who needs another queue or more memory sets only that field in their own `site.toml`. Without a group install, send the exported file and have each member run `sayukiclus site import site.toml`.

`site export` writes your combined settings, so set `notify = "mail"` in place of your own address before you share it, and leave `account` out when members charge different accounts.

Have each member run `sayukiclus site init` once, with no options. With the group's settings in place it writes nothing, says so, and probes them as that member, which finds a directory closed to them; `sayukiclus site probe` reads the findings as before.

## 5. The group's methods

A job's `method` may name a method from the site, so the group's choices live in one place:

```toml
[methods]
"PBE0-D3BJ/6-31G(d,p)" = "methods/pbe0.gjf"                        # a template, relative to this file
"r2SCAN-3c" = { program = "orca", keywords = "r2SCAN-3c TightSCF" }

[default_methods]
gaussian = "PBE0-D3BJ/6-31G(d,p)"
orca = "r2SCAN-3c"
```

- A template is a `.gjf` or `.inp` file with the placeholders `{charge}`, `{multiplicity}`, `{coordinates}`, `{nproc}`, `{mem}`, `{maxcore}`, `{solvent}`, and `{title}`; SayukiClus fills them for each calculation. Use one for anything the method line cannot say, such as a `%maxcore`, a basis-set block, or an ECP.
- The ORCA `sample` step uses `GOAT SURFF` by default, independently of the site's DFT default. For subsequent gas-phase g-xTB steps, load the dedicated executable in the ORCA environment. Both stages have run on ORCA 7.0.0 in a two-core allocation.
- ORCA 7.0's MOIST solvation (`IEFPCM(water)`, a `%moist` block), process groups (a `%pal` block with `nprocs {nproc}` and `nprocs_group N`), and `UseGPU true` go in a template too. `check` refuses `PALn` on a `!` line, MOIST beside SMD or a `%cpcm` block, and a range-separated hybrid on the GPU, and ORCA 7 no longer takes part of a keyword for the whole; the job reference has the rules. ORCA's `! g-xTB` needs the g-xTB binary from the Grimme group: put `export XTBEXE=/path/to/that/binary` in the load lines of `[programs.orca]`, because the regular xtb that ORCA runs as `otool_xtb` computes GFN2-xTB instead, which SayukiClus then fails.
- `[default_methods]` is what a step of that program uses when `job.toml` names no method (for Gaussian, only when the uploaded `.gjf` has no route either). A member writes `method = "site:r2SCAN-3c"` to pick another named method.
- `site export` writes each template's text into the exported file, so the file works on its own.

`sayukiclus check` in a job prints the method each step will use, and `methods.txt` in its results records the method each structure ran with.

## 6. Help a member

Ask for `sayukiclus status` and `sayukiclus check` in the job directory first. For anything more, ask the member to run:

```bash
sayukiclus dev bundle
```

in the job directory, and to send you the `<job>-bundle.zip` it writes. It changes nothing in the job, and holds:

| Entry | What it is |
| --- | --- |
| `README.txt` | Version, platform, paths, and what was left out or cut |
| `status.txt`, `check.txt` | The two commands as they stand |
| `job.toml` and the job's small files | The job as written |
| `sayuki/state.json` | Every structure's state, energies, and decisions |
| `.sayuki/STEP/ID/` | The work directories of held structures and of a running batch: inputs, `run.sh`, logs |
| `sayuki/jobs/` | The scheduler scripts and their output |
| `site/` | The combined site settings, where each came from, and the last probe |

Large logs are cut to their head and tail, and binary files are left out. The archive holds the member's paths, user name, and site settings; keep it within the group.

Most failures are the environment, not the chemistry. `status` quotes the program's line and says what to change for the causes SayukiClus knows: a program or library not found, ORCA without `mpirun` or with a mismatched Open MPI, a missing `GAUSS_SCRDIR`, memory, a full disk, a method line the program cannot read, or a charge and multiplicity that do not fit. A calculation killed with exit status 137 hit the memory limit. Fix the setting, then `sayukiclus retry --all-failed`.

## 7. Projects from 0.4

1.0 does not run 0.4 project files or stage commands. `sayukiclus dev migrate` in a 0.4 project, or in a folder of them, writes a `job.toml` for the standard and quick projects that the 0.4 `new` or menu made. It carries over the molecule, charge and multiplicity, the solvent, the Gaussian route and ORCA keywords as methods, and the selection, cores, memory, time limits, and thermochemistry settings that were changed from the template. `--dry-run` prints the proposal and writes nothing.

For any other project, it reports what it could not convert, prints a proposed `job.toml`, and exits 1; check the proposal and save it by hand. Results computed with 0.4 are not carried over: the job starts from its first step. The 0.4 menu's `~/.sayukiclus/defaults.toml` becomes `site.toml` the first time a 1.0 command reads the site, and the old file stays for a 0.4 binary.
