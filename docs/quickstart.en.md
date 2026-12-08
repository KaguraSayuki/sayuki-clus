# SayukiClus Quick Start

In SayukiClus, a conformer search of one molecule is a **job**: a directory with the structure file and `job.toml`. The standard route samples with CREST, optimizes with Gaussian and computes frequencies, adds an ORCA single point, and ranks by free energy. The job stops after every step for you to look. A structure counts as finished only when its program says it converged; any other structure is held with a reason and does not go on.

This page takes one molecule from installation to results. The [manual](manual.en.md) covers the other tasks: your own methods, solvent clusters, someone else's ensemble, failures, batches, and hard cases.

## 1. Install

On a Linux cluster or a Mac, into your own directory, without root:

```bash
curl -fsSL https://raw.githubusercontent.com/KaguraSayuki/sayuki-clus/main/scripts/install-release.sh | sh -s -- latest --prefix ~/.local --force
sayukiclus --version
```

If your group has installed it already, add its `bin` directory to `PATH` instead, and skip the next section when the group's site settings are in place: `sayukiclus site show` says.

## 2. Site settings, once per cluster

Give SayukiClus a job script that works on this cluster:

```bash
sayukiclus site init --from job.sh
```

It writes the scheduler, queue, cores, memory, time limit, `module load` lines, and mail address of the script into `~/.sayukiclus/site.toml`, then submits a small probe job that runs each program once on a compute node. When the probe job has ended:

```bash
sayukiclus site probe
```

It lists what works and, for anything that does not, what to change. A colleague's settings work too: they run `sayukiclus site export`, and you run `sayukiclus site import site.toml`.

## 3. One molecule

Upload a `.gjf`, `.xyz`, or `.inp` file to the server, then:

```bash
sayukiclus new dopamine.gjf --solvent water
cd dopamine
sayukiclus check
sayukiclus go
```

- `new` makes `dopamine/` with a copy of the structure and a `job.toml`. Charge and multiplicity come from a `.gjf` or `.inp`; for an `.xyz`, give `--charge` and `--multiplicity`. `--quick` makes a CREST-only job.
- `check` prints the site, the molecule, each step's method and keep rule, and whether each program is found. Fix any `FAIL` first.
- `go` submits the next step and returns, so you can log out. On a machine without a scheduler, it runs the step here.

## 4. Progress and the next step

```bash
sayukiclus status
```

`status` shows each step, the queue, the held structures with their reasons, and what to do next. When a step ends, its wrap-up job removes duplicates, applies the step's keep rule (an energy window above the lowest structure), and rebuilds `results/`. Look at the results, then run `sayukiclus go` for the next step. `sayukiclus stop` cancels a running step.

## 5. Held structures

A structure is held when it **failed** (the program stopped with an error, or the scheduler stopped it), is **unconverged** (no convergence marker), or is **suspicious** (converged, but with an imaginary frequency, a changed bond, spin contamination, or an unstable wavefunction).

```bash
sayukiclus retry c017                  # again, from its last geometry
sayukiclus accept c023 --reason "imaginary mode at -18 cm-1 is a methyl rotation"
sayukiclus drop c031 --reason "Pd-N bond broken"
```

For a failure, `status` quotes the program's line and, when SayukiClus knows the cause, what to change first. Only suspicious structures can be accepted, and the reason is recorded. These commands act on the latest step; settle them before the next `go`. The [manual](manual.en.md#4-some-conformers-failed) has the causes and fixes, and how to send your group's maintainer everything they need.

## 6. Results

`results/` is rebuilt after every step and every `retry`, `accept`, or `drop`; download it whole with Xftp at any time.

| File | What for |
| --- | --- |
| `report.html` | Double-click it: the route, the ranked table, ΔG and population charts, a 3D view, and the held structures with their reasons. |
| `summary.csv` | For Excel: rank, ID, ΔG, population, each step's energies, imaginary modes. |
| `ensemble.xyz` | The final ensemble, lowest first, for VMD. |
| `structures/01_c017_dG0.00.gjf` | One file per final structure, for GaussView. |
| `methods.txt` | Programs, methods, keep rules, and decisions made by hand, for a methods section. |
| `steps/`, `held/`, `logs/` | What each step kept, the held structures with their logs, and the logs of the five lowest. |

In `report.html`, **Try another selection** shows what another energy window or RMSD would keep, and gives the line to put in `job.toml`.

Type `sayukiclus` alone at a terminal for a numbered menu that does all of the above without the commands.
