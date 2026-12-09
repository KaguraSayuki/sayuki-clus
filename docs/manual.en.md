# SayukiClus Manual

This manual walks through the six things people do with SayukiClus, one section each. Read the [quick start](quickstart.en.md) first: it installs SayukiClus, sets up the site, and runs one job. Every field of `job.toml` and `site.toml` is in the [job reference](job-reference.en.md), every option in the [command reference](command-reference.md), and the tools `gen`, `isostat`, and `thermo` are explained in [Tools](tools.en.md). Whoever looks after SayukiClus for your group should read the [maintainer guide](maintainer-guide.en.md).

| Task | Section |
| --- | --- |
| A flexible molecule, with your own methods, ranked by free energy | [1](#1-a-flexible-molecule-with-your-own-methods) |
| A molecule with a few solvent molecules, or a host and guest | [2](#2-a-molecule-with-solvent-molecules) |
| An ensemble someone gave you: remove duplicates and rank it | [3](#3-an-ensemble-someone-gave-you) |
| Some conformers failed: find out why and carry on | [4](#4-some-conformers-failed) |
| A batch of 5 to 20 similar molecules on one route | [5](#5-a-batch-of-molecules) |
| A system that is hard to converge, such as a transition-metal intermediate | [6](#6-a-system-that-is-hard-to-converge) |

## How a job runs

A job is a directory with a structure file and `job.toml`. Its route is a list of steps, and each step runs one program on every structure the previous step kept. The standard route has three: `sample` (CREST), `dft` (Gaussian optimization and frequencies), and `sp` (ORCA single point); the final energy is `sp.E + dft.Gcorr`, a free energy.

After every step, the wrap-up sorts each structure into one of four states:

- **converged**: the program said it converged, and no check found anything;
- **unconverged**: no positive evidence, such as an optimization that ran out of cycles;
- **suspicious**: converged, but with an imaginary frequency, a changed bond, spin contamination, an unstable wavefunction, or a frequency table short of modes;
- **failed**: the program stopped with an error, or was killed or stopped by the scheduler.

Only converged structures, and suspicious ones you accept, go on. The others are held with their reason. The wrap-up then removes duplicates and applies the step's keep rule, rebuilds `results/`, and stops for you to look: `sayukiclus go` starts the next step. With `advance = "auto"` under `[route]`, the job goes on by itself while few structures are held; held structures still never go on.

You can do all of this without learning the commands: type `sayukiclus` alone at a terminal for the numbered menu. It makes jobs, runs the next step, handles held structures, and changes the common settings, each with the same function the command calls. An agent can drive SayukiClus too: install the `sayukiclus-skill.zip` of a release into your agent's skills directory (for DeepSeek Harness, `~/.dsh/skills/sayukiclus/SKILL.md`). The agent first asks which machine, how many resources, which methods, and how far to go, and waits for your approval before each submission, retry, acceptance, or dropped structure.

## 1. A flexible molecule with your own methods

Make the job and open its `job.toml` before the first `go`:

```bash
sayukiclus new ligand.gjf --solvent dichloromethane
cd ligand
```

Unless you choose, the Gaussian step takes your `.gjf` route line, and each step otherwise takes the site's default method, then SayukiClus's own. To choose them yourself, add a `[[step]]` table for each step you change; the name picks the step of the route:

```toml
[[step]]
name = "dft"
method = "B3LYP/6-31G(d) EmpiricalDispersion=GD3BJ"   # the method only; SayukiClus adds Opt Freq and the solvent
pilot = 3                                             # the 3 lowest first; the rest after you have looked

[[step]]
name = "sp"
method = "wB97M-V def2-TZVPP TightSCF"
```

- `method` is the method and basis only, in the program's own keywords: `B3LYP/Def2SVP EmpiricalDispersion=GD3BJ` for Gaussian and `B3LYP D3BJ def2-TZVP` for ORCA, not a paper's `B3LYP-D3(BJ)/def2-SVP`, which `check` refuses. SayukiClus adds the job keywords of the step (`Opt Freq` for `dft`), the solvent, and the resources. `method = "from-input"` takes your `.gjf` route as written instead, and a path to a `.gjf` or `.inp` uses that file as a template.
- `pilot = 3` runs the three lowest structures of the step and stops. When their logs look right, the next `go` runs the rest.
- A large molecule whose sampling must fit its time limit can add CREST options to the `sample` step, such as `options = "-mquick"`.
- The keep rule of each step decides how many structures go on. `wide` keeps 6 kcal/mol after sampling, `standard` keeps 3 kcal/mol after the DFT step, and `final` ranks the end result. To keep more, write a table, such as `keep = { preset = "standard", energy_window = 5.0 }`.

Then:

```bash
sayukiclus check     # methods, keep rules, programs, scheduler; fix any FAIL first
sayukiclus go        # submit the sampling step
sayukiclus status    # where it stands; run go again after each step
```

When the last step has ended, `results/` holds what you came for:

- `structures/01_c017_dG0.00.gjf` and so on: the lowest conformers, one file each, for GaussView;
- `ensemble.xyz`: every final conformer, lowest first, for VMD;
- `summary.csv`: rank, ID, ΔG, population, and each step's energies, for Excel;
- `methods.txt`: programs, methods, keep rules, and decisions made by hand, for a methods section;
- `report.html`: the same tables and charts with a 3D view, offline.

To see how many conformers another threshold would keep, open `report.html` and use **Try another selection**. It selects again with the same code, and gives the `keep =` line to put in `job.toml`; the next `go` applies it. Methods, keep rules, and resources may change between steps; the molecule, charge, multiplicity, and solvent may not, because the results were computed with them ([what may change](job-reference.en.md#changing-a-job-that-has-run)).

## 2. A molecule with solvent molecules

Make starting structures with `gen assemble`, look at them, then optimize each one with the quick route.

```bash
sayukiclus gen assemble --fragment methanol.xyz --fragment water.xyz --copies 3 \
  --placement-preset host-guest --count 20 -o seeds.xyz
```

Each `--fragment` is one molecule as an XYZ file, and `--copies` counts the fragment before it. `host-guest` keeps the first fragment in place and places the others around it, near enough to touch and far enough not to collide. For a cluster of equal molecules, use `--placement-preset cluster` with one fragment and its copies. [Tools](tools.en.md#12-gen-assemble-rigid-fragment-assembly) explains the box, shell, and distance options.

Look at the seeds before spending time on them: open `seeds.xyz` in VMD, or in the **workbench**, which plays the frames in 3D (see [below](#the-workbench)). Then:

```bash
sayukiclus new --quick seeds.xyz --charge 0 --multiplicity 1
cd seeds
sayukiclus go
```

The quick route on a file of several structures optimizes each one with xTB (the `opt` step) and ranks them by that energy, after removing duplicates. Give the charge and multiplicity of the whole cluster, because an XYZ file does not carry them. To refine the best of them with DFT, make a standard job from `results/ensemble.xyz`: a file of several structures starts at the DFT step, with nothing to sample.

### The workbench

Each release has a `workbench.html` asset. Download it once and open it in a browser; it works offline and sends no file anywhere. It opens `.xyz` files of one or many frames, `.gjf` and `.inp` files, and Gaussian and ORCA logs, whose geometries play as a trajectory with their energies. Its tabs run the same code as the command line:

- **Torsion seeds**: click bonds in the 3D view to turn them, then make the seeds (`gen torsion`).
- **Cluster seeds**: the shown structure is a fragment; set its copies, add others, choose a box or a shell (`gen assemble`).
- **Remove duplicates**: `isostat` on the shown file, in `cregen` or `fast` mode.

Every result downloads as XYZ, and each field names the option it sets. The energy unit chosen under **Remove duplicates** (`--energy-unit`) applies to the trajectory's energies too; an extended XYZ file, whose energies are usually eV without saying so, shows none until you choose one.

## 3. An ensemble someone gave you

`isostat` needs no job. Give it a multi-frame XYZ whose comment lines carry energies:

```bash
sayukiclus isostat -i ensemble.xyz -o unique.xyz --mode cregen --report unique.txt
```

`--mode cregen` removes duplicates as CREST's CREGEN does, by energy (0.05 kcal/mol for electronic energies), RMSD (0.125 Å), and rotational constants, counting mirror images as the same structure. `unique.xyz` holds one structure per cluster, lowest first, and `unique.txt` lists each cluster's members and Boltzmann weight. The energies are read from the comment lines (`E=`, `G=`, CREST's bare number, ORCA's `E`, xTB's `energy:`); name another label with `--energy-key`, and use `--energy-key G` for free energies, which never fall back to electronic energies.

To see how many fewer a stricter threshold leaves, add an HTML report:

```bash
sayukiclus isostat -i ensemble.xyz -o unique.xyz --mode cregen --html unique.html
```

`unique.html` counts the clusters over a grid of energy and RMSD thresholds, every point through the same decision as the run, and draws each cluster's members over its representative. A plateau in the counts means the result does not hang on the exact threshold. Then run `isostat` again with the threshold you chose, such as `--rmsd-thresh 0.25`. The workbench's **Remove duplicates** tab does the same in a browser. [Tools](tools.en.md#2-deduplicate-and-rank-isostat) explains each rule.

## 4. Some conformers failed

`status` lists the held structures of the latest step, with the reason of each:

```bash
sayukiclus status
```

For a failed calculation it quotes the program's own line and, for a cause SayukiClus knows, what to change:

| Cause | What to change |
| --- | --- |
| A program or library not found, ORCA without `mpirun` | The load lines under `[programs.NAME]` in `site.toml` |
| `GAUSS_SCRDIR` missing, disk full | The scratch directory in the load lines, or space |
| Out of memory, or exit status 137 | The step's `memory_gb` in `job.toml` |
| The scheduler's time limit | The step's `walltime` |
| A route or `!` line the program cannot read | The step's `method` |
| A charge and multiplicity that do not fit | Make a new job with the right ones |

Change the setting first: a retry of the same input in the same environment fails the same way. Then:

```bash
sayukiclus retry c017              # from its last geometry
sayukiclus retry --all-failed      # every failed structure of the latest step
sayukiclus retry c017 --from-input # from the geometry the step started from
sayukiclus drop c031 --reason "dissociated"
```

An unconverged structure, such as an optimization that ran out of cycles, usually needs only `retry`, which goes on from its last geometry. Failed and unconverged structures can be retried or dropped, not accepted. The logs and the last geometries of held structures are in `results/held/`.

Settle the held structures before you start the next step. `go` starts it with the structures that passed, and `retry`, `accept`, and `drop` act only on the latest step, so a structure still held then stays out.

When you need your group's maintainer, run `sayukiclus dev bundle` in the job directory and send them the `<job>-bundle.zip` it writes. It holds `status`, `check`, `job.toml`, the state, the logs of the held structures, the scheduler output, and the site settings, and changes nothing. It also holds your paths, user name, and site settings, so send it to the maintainer, not to a public page.

## 5. A batch of molecules

Put the structure files in one folder and make one job for each:

```bash
sayukiclus new *.gjf --solvent water
sayukiclus go        # from this folder: the next step of every job
sayukiclus status    # one table: JOB, STEP, RESULT, NEXT
```

`go` and `status` in a folder without `job.toml` take every subdirectory that has one, and carry on past a job that fails. The `NEXT` column says what each job waits for: `you: review, then sayukiclus go NAME`, `you: check NAME/results/held/`, or `wait` with the time left. Run `go` again whenever jobs wait for you: for a job whose step is still running, it reports the progress and submits nothing.

For one method in every job, set it once in your `site.toml` before `new`, under `[default_methods]` (see the [job reference](job-reference.en.md#sitetoml)), or edit each `job.toml`. The menu makes a batch the same way: pick several files under "Make jobs from structure files".

## 6. A system that is hard to converge

A transition-metal intermediate tends to have structures that do not converge, show an imaginary frequency, or lose a metal-ligand bond. SayukiClus holds each of them with its reason; the work is to decide, before the next step spends its time, which to run again, which to leave out, and which are fine.

Before the first `go`:

- Run a pilot. `pilot = 3` on the `dft` step runs the three lowest and stops, so a wrong method or basis costs three calculations, not fifty. The menu suggests it for a job with a transition metal.
- Tell the bond check about your metal. A metal-ligand bond counts as a bond up to 1.30 times the sum of covalent radii. For a longer bond, name the pair under `[checks]`, such as `bonds = { "Pd-N" = 2.6 }`, in Å.
- Keep `advance = "review"`, the default, so every step stops for you.

After a step, `status` lists the held structures with their reasons:

- **unconverged**: `retry` goes on from the last geometry. For one that keeps failing, give the step more cycles in its method, such as `Opt(MaxCycles=200)`, and retry.
- **imaginary freq**: a small imaginary mode from a methyl rotation or a flat surface may be fine; a large one means the structure is not a minimum. Accept the first with a reason, and retry or drop the second.
- **bond change**: the sentence names the bond and both distances. A bond whose two distances lie near the cutoff "may only have shifted"; look at it, and accept it if the bond did not change.
- **spin contaminated** or **unstable wavefunction**: the open-shell solution is not the one you want; change the method or the guess and retry, or drop it.
- **missing modes**: the frequency table has fewer modes than the molecule, from a partial Hessian or a log cut short. Retry it, or accept it with a reason if the Hessian was partial on purpose.

```bash
sayukiclus accept c023 --reason "imaginary mode at -18 cm-1 is a methyl rotation"
sayukiclus drop c031 --reason "Pd-N bond broken"
```

`results/report.html` draws each held structure over the geometry its step started from, with the changed bonds marked, and `results/held/` has each held calculation's log and optimization path (`ID_STEP_trj.xyz`) for GaussView or VMD. Accepted structures and their reasons are recorded in `methods.txt`.
