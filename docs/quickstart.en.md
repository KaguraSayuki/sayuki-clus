# SayukiClus 1.0 Quick Start

This page is for 1.0.0-beta.1 and later. In SayukiClus, a conformer search of one molecule is a **job**: a directory with the structure file and `job.toml`. The standard route is CREST sampling, then a Gaussian optimization with frequencies, then an ORCA single point, and it ends with a ranking by free energy. The job stops after every step for you to review. A structure counts as finished only when its program says it converged; any other structure is held with a reason and does not go on to the next step.

Every setting is in the [job reference](job-reference.en.md). The tools that need no job, `isostat`, `gen`, and `thermo`, are covered by their chapters in the [manual](manual.en.md).

## 1. Install

On a Linux server or a Mac, into your own directory, with no root:

```bash
curl -fsSL https://raw.githubusercontent.com/KaguraSayuki/sayuki-clus/main/scripts/install-release.sh | sh -s -- latest --prefix ~/.local --force
sayukiclus --version
```

## 2. Site settings, once per cluster

Pick a job script that works on this cluster and let SayukiClus read it:

```bash
sayukiclus site init --from job.sh
```

The command writes these settings from the script into `~/.sayukiclus/site.toml`:

- the scheduler, queue, cores, memory, and time limit;
- the `module load` lines;
- the mail address.

It then submits a small probe job. On a compute node, the probe runs each program at its cheapest level and checks job dependencies and mail. When the probe job has ended, run:

```bash
sayukiclus site probe
```

It lists what works and, for anything that does not, what to change. For a directory you cannot enter, it names the directory and the `chmod` its owner needs to run. Everything works with user permissions.

When someone in your group has already done this, ask them to run `sayukiclus site export` and send you the file. Then run `sayukiclus site import site.toml`. `sayukiclus site show` prints the settings in force and where each one came from.

## 3. One molecule

Upload a `.gjf`, `.xyz`, or `.inp` file to a directory on the server, then:

```bash
sayukiclus new dopamine.gjf --solvent water
cd dopamine
sayukiclus check
sayukiclus go
```

- `new` makes `dopamine/` with a copy of the structure and a `job.toml`.
  - If the file gives charge and multiplicity (`.gjf` and `.inp` do), those are used.
  - If it does not (most `.xyz` files), give them with `--charge` and `--multiplicity`. Otherwise `new` writes 0 and 1 with a comment that asks you to check them.
  - `--quick` makes a CREST-only screening job.
- `check` prints the site, the molecule, each step's method and keep rule, whether each program can be found, and the scheduler. Fix any `FAIL` first.
- `go` runs or submits the next step. Under Slurm or PBS it submits an array job and a wrap-up job and returns, so you can log out.

## 4. Progress and the next step

```bash
sayukiclus status
```

`status` shows:

- each step;
- the held structures and their reasons;
- the queue;
- what to do next.

When a step ends, its wrap-up job removes duplicates, applies the step's keep rule, and rebuilds `results/`. Review the results, then run `sayukiclus go` again to start the next step. On a site without job dependencies, the next `status` or `go` does the wrap-up on the login node. `sayukiclus stop` cancels a running step.

## 5. Held structures

A structure is held for one of three reasons:

- **Failed**: the program stopped with an error, or the scheduler stopped it (time limit, `scancel`, node failure).
- **Unconverged**: the output has no convergence marker.
- **Suspicious**: it converged, but it has an imaginary frequency, a changed bond, spin contamination, or an unstable wavefunction.

```bash
sayukiclus retry c017                  # again from its last geometry; --from-input starts from the step's input
sayukiclus retry --all-unconverged     # every unconverged structure of the step
sayukiclus accept c023 --reason "imaginary mode at -18 cm-1 is a methyl rotation"
sayukiclus drop c031 --reason "Pd-N bond broken"
```

For a failed structure, `status` quotes the program's line for the cause and, when SayukiClus knows it, what to change, such as a load line in `site.toml` or `memory_gb`. Change that first; a retry of the same input in the same environment fails the same way.

Failed and unconverged structures can only be retried or dropped. Only a suspicious structure can be accepted, and the reason is required; it is recorded in `methods.txt`. These commands act on the latest step.

When you need your group's maintainer, run `sayukiclus dev bundle` in the job directory and send them the `<job>-bundle.zip` it writes. It holds `status`, `check`, `job.toml`, the state, the logs of the held structures, the scheduler output, and the site settings, and changes nothing in the job. It also holds your paths, user name, and site settings, so it is for the maintainer, not for a public page.

## 6. Results

`results/` is rebuilt after every wrap-up and every `retry`, `accept`, or `drop`, so you can download it whole with Xftp at any time:

| File | What for |
| --- | --- |
| `report.html` | Open it by double-click. It shows the route, the ranked table, the ΔG and population charts, a 3D view, and the held structures with their reasons and broken bonds. |
| `summary.csv` | Open it in Excel. It has the rank, ID, ΔG, population, each step's energies, and the number of imaginary modes. |
| `ensemble.xyz` | The final ensemble, lowest first, for VMD. `vmd_frame` in `summary.csv` counts its frames from 0. |
| `structures/01_c017_dG0.00.gjf` | One file per final structure, for GaussView. |
| `steps/` | What each step kept. |
| `held/` | The held structures, with their logs and optimization paths. |
| `logs/` | The logs of the five lowest structures. |
| `methods.txt` | Programs, methods, keep rules, and decisions made by hand, for a methods section. |

`sayukiclus results` rebuilds the folder by hand.

From 1.0.0-beta.2, **Try another selection** in `report.html` shows what another keep rule would keep from the final ensemble, or, before the last step, from the latest step. Change the energy window, RMSD, population, or count, and the page selects again with SayukiClus's own code, compiled into the page. To use the rule, set the `keep =` line it gives in `job.toml` where it says, and run `sayukiclus go`. Each held structure is drawn over the geometry it was compared with.

## 7. A batch of molecules

```bash
sayukiclus new *.gjf --solvent water   # one job directory per file
sayukiclus go                          # from the folder above them: the next step of every job
sayukiclus status                      # one table, one line per job
```

## 8. The menu

Type `sayukiclus` alone at a terminal to open the numbered menu. From it you can make jobs, run the next step, handle held structures, and change settings. Every option calls one of the commands above. Every setting you change is written to `job.toml` or `site.toml`.

## 9. Settings people change

Edit `job.toml`; `sayukiclus check` reads it back. Every field is in the [job reference](job-reference.en.md).

```toml
[molecule]
solvent = "dichloromethane"

[[step]]
name = "sample"
options = "-mquick"                                   # more CREST options, here for a large molecule

[[step]]
name = "dft"
method = "B3LYP/6-31G(d) EmpiricalDispersion=GD3BJ"   # the method only; SayukiClus adds Opt Freq and the solvent
pilot = 3                                             # run the 3 lowest first, the rest after you review

[route]
advance = "auto"   # go on to the next step by itself; held structures still never go on
```

## 10. Projects from 0.4

1.0 does not run 0.4 project files or stage commands. Run `sayukiclus dev migrate` in a 0.4 project, or in the folder that holds several. It writes `job.toml` for the standard and quick projects that `new` or the 0.4 menu made. `--dry-run` prints the proposal and writes nothing. Results computed with 0.4 are not carried over: the converted job starts from its first step.

For any other project, it says what it could not convert and prints a proposed `job.toml` for you to check and save. The 0.4 menu's `~/.sayukiclus/defaults.toml` becomes `site.toml` the first time a 1.0 command runs.

## 11. With an agent

Each release has a `sayukiclus-skill.zip` asset. Extract it into your agent's skills directory; for DeepSeek Harness, the skill should end up at `~/.dsh/skills/sayukiclus/SKILL.md`. With it, the agent first asks which machine, how many resources, which methods, and how far to go. Before each submission, retry, acceptance, or dropped structure, it waits for your approval.

## 12. The workbench

Each release from 1.0.0-beta.2 also has a `workbench.html` asset. Download it once and open it in a browser. It works offline and sends no file anywhere. It opens `.xyz` files with one or many frames, `.gjf` and `.inp` files, and Gaussian and ORCA logs, whose geometries play as a trajectory with their energies. It has three tabs:

- **Torsion seeds** lists the bonds that can turn and picks the ones worth turning. Click a bond in the 3D view to pick it or leave it out, then make the seeds. This is `sayukiclus gen torsion`.
- **Cluster seeds** takes the shown structure as a fragment. Set its copies and whether it stays in place, add other fragments, choose a box or a shell, and make the seeds. This is `sayukiclus gen assemble`.
- **Remove duplicates** runs `isostat` on the shown file, in `cregen` or `fast` mode.

Every result is listed under Files and downloads as XYZ. Each field is labelled with the command-line option it sets, and an empty field keeps the command's default.
