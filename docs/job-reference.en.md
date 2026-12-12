# SayukiClus 1.0 Job Reference

This page lists the commands, `job.toml`, and `site.toml` of 1.1.0-rc.1. Start with the [quick start](quickstart.en.md); the [manual](manual.en.md) shows the fields in use, task by task.

What 1.x promises to keep is listed under [The 1.x contract](#the-1x-contract) at the end of this page.

## Commands

| Command | What it does |
| --- | --- |
| `new [FILE...]` | Makes one job directory per structure file (`.xyz`, `.gjf`, `.com`, `.inp`), named after the file. With one file, `-o DIR` names another directory. Options are `--quick` (same as `--preset quick`), `--charge`, `--multiplicity`, `--solvent`, and `--force`, which replaces an existing `job.toml`. With no file, it lists the structure files here. |
| `check [JOB]` | Checks the site, the molecule, each step's method and keep rule, whether each program is on PATH, and the scheduler. It exits 1 on any `FAIL`. |
| `go [JOB...]` | Runs or submits the next step. With no argument, it takes this directory when it is a job, else every subdirectory with a `job.toml`. |
| `status [JOB...]` | Prints each step, the held structures and their reasons, decisions made by hand, the queue, and the final ensemble. With several jobs, it prints one table. It also wraps up a batch whose wrap-up job is gone. |
| `results [JOB]` | Rebuilds `results/` from the state. |
| `retry [ID...]` | Runs held structures of the latest step again. `--all-unconverged` and `--all-failed` pick structures by state. A retry starts from the last geometry; `--from-input` starts from the step's input instead. `--prepare` only writes the inputs, and the next `go` runs them. |
| `accept ID... --reason TEXT` | Lets suspicious structures pass. The reason is required. |
| `drop ID... [--reason TEXT]` | Leaves structures out of the selection. |
| `stop [JOB]` | Cancels a running step's wrap-up job, then its array job. A step running on this machine stops with Ctrl-C. |
| `site init [--from SCRIPT] [--molecule FILE] [--no-probe] [--force]` | Writes the site settings, then submits a probe job. |
| `site probe` | Reads the findings of the last probe. |
| `site show`, `site export [-o FILE]`, `site import FILE` | Shows, exports, or imports the site settings. |
| `isostat`, `gen`, `thermo` | Tools that need no job. See [Tools](tools.en.md) and the [command reference](command-reference.md). |

`retry`, `accept`, and `drop` act on the job in this directory, or on the one `--job DIR` names. Exit codes: 0 done, 1 the command could not do it, 2 the command line is wrong. The tools `isostat`, `gen`, and `thermo` exit 2 as well for a wrong option or a `--config` file their options cannot be read from.

## The job directory

```text
dopamine/
  dopamine.gjf          a copy of the structure file
  job.toml              the job; edit it by hand
  .sayuki/state.json    each structure's state, energies, and decisions; SayukiClus keeps it, do not edit
  .sayuki/<step>/<ID>/  each calculation's input, run.sh, log, and exit_code
  .sayuki/jobs/         the scripts and outputs of Slurm or PBS jobs
  results/              see section 6 of the quick start; rebuilt whole every time, so keep your own files elsewhere
```

Structure IDs: the starting structure is `input`, and the conformers from sampling are `c001`, `c002`, and so on. A structure keeps its ID through every later step, in file names, in `summary.csv`, and as `id=` in `ensemble.xyz`.

## `job.toml`

```toml
schema = 1

[molecule]
structure = "dopamine.gjf"
charge = 1              # read from a .gjf or .inp when left out
multiplicity = 1
solvent = "water"       # left out, or gas, is the gas phase

[route]
preset = "standard"     # quick, standard, or custom
advance = "review"      # review or auto
max_held = 0.1          # used only with auto

[[step]]                # overrides the preset step of the same name; with custom, these are the route
name = "dft"
method = "B3LYP/6-31G(d) EmpiricalDispersion=GD3BJ"
keep = { preset = "standard", energy_window = 5.0 }
pilot = 3
cores = 32
memory_gb = 64
walltime = "48:00:00"

[final]
energy = "sp.E + dft.Gcorr"
keep = "final"

[checks]
bonds = { "Pd-N" = 2.6 }

[thermo]
temperature = 298.15

[resources]
parallel = 4

[results]
structures = ["gjf", "xyz"]
```

An unknown field is an error, so a misspelled name is caught rather than ignored.

### `[molecule]`

- `structure`: the structure file, relative to the job directory. A file with several structures starts at the first calculation step, with nothing to sample.
- `charge`, `multiplicity`: read from a `.gjf` or `.inp`, or from XYZ comments that start with them (as the files of `results/` do) or give `charge=` and `multiplicity=` (as `gen assemble` may), when left out. A job computes every structure with one charge and multiplicity, so a file whose frames state different ones is refused.
- `solvent`: one name for every program, in any case. The names are:
  - water (h2o);
  - dichloromethane (dcm, ch2cl2);
  - methanol (meoh);
  - acetonitrile (mecn, acn);
  - chloroform (chcl3);
  - toluene;
  - tetrahydrofuran (thf);
  - dmso.

  Gaussian gets `SCRF=(IEFPCM,Solvent=...)`, ORCA gets SMD, and CREST and xTB get ALPB.

### `[route]`

- `preset`:
  - `quick`: `sample` only (CREST, keep `wide`). The final energy is `sample.E`. With a file of several structures, such as cluster seeds from `gen assemble`, it is `opt` instead: xTB optimizes each structure, keep `wide`, and the final energy is `opt.E`.
  - `standard`: three steps. The final energy is `sp.E + dft.Gcorr`.
    - `sample`: CREST, keep `wide`.
    - `dft`: Gaussian optimization and frequencies, keep `standard`.
    - `sp`: ORCA single point, keep `all`.
  - `custom`: only the `[[step]]` entries, each with its `kind` and `program`.
- `advance`:
  - `review` (the default) stops after every step.
  - `auto` retries unconverged structures once from their last geometry. It goes on to the next step while at most `max_held` (default 0.1) of a step's structures are held.

  Held structures never go on in either mode. `auto` under a scheduler needs compute nodes that can submit jobs; `site probe` checks this.

### `[[step]]`

- `name`: appears in directory names, in the final energy, and in file names.
- `kind`: `sample`, `opt`, `freq`, `optfreq`, or `sp`.
- `program`: `crest`, `xtb`, `gaussian`, or `orca`. To sample with ORCA 7, set `program = "orca"` on the first `sample` step. Its default method is `GOAT SURFF`. SayukiClus checks the final GOAT table against `input.finalensemble.xyz` and admits each frame only with a finite Hartree energy and `converged=true`.
- `method` takes one of these forms:
  - Left out, or `default`:
    - Gaussian takes the uploaded `.gjf`'s route, then the site default, then the built-in `PBE1PBE/6-31G(d,p) EmpiricalDispersion=GD3BJ Int=UltraFine`.
    - For frequency, optimization and single-point steps, ORCA takes the site default, then the built-in `wB97M-V def2-TZVPP TightSCF`.
    - CREST and xTB take `gfn2`.
  - Keywords, such as `"B3LYP/6-31G(d)"` or `"r2SCAN-3c"`. SayukiClus adds the job keywords for the step's kind (Opt, Freq) and the solvent. They are the program's own keywords, not a paper's notation: Gaussian writes `B3LYP/Def2SVP EmpiricalDispersion=GD3BJ` and ORCA `B3LYP D3BJ def2-TZVP`. `check` and `go` refuse `def2-SVP` in a Gaussian method and `D3(BJ)` in either, which the programs stop on, and give the program's name for it.
  - `"from-input"`: the uploaded `.gjf`'s route, or the `.inp`'s `!` lines and blocks, as written. `check` compares their job keywords with the step's kind.
  - `"site:NAME"`: a method from the site's `[methods]`.
  - A path ending in `.gjf`, `.com`, or `.inp`: a template file with the placeholders `{charge}`, `{multiplicity}`, `{coordinates}`, `{nproc}`, `{mem}`, `{maxcore}`, `{solvent}`, and `{title}`. A template that writes another charge or multiplicity than the job's in their place is refused by `check` and `go`.

  CREST takes `gfn2`, `gfn1`, `gfnff`, or `gfn2//gfnff`. xTB takes `gfn2`, `gfn1`, `gfn0`, or `gfnff`. `check` warns when a template sets its own solvent, or none, and that differs from `[molecule] solvent`. ORCA 7's MOIST solvent models (`IEFPCM(water)`, `SSVPE`, `LPB`, `SLIC`, `NONLOCAL`, `DPCM`, `GSOLV`, `SOLVENT(name)`, a `%moist` block) count as a template's own solvent. `check` and `go` refuse MOIST beside SMD, DRACO, or a `%cpcm` block, which ORCA 7 stops on. A method given as keywords gets `[molecule] solvent` as SMD in a `%cpcm` block, so a MOIST method is written as an `.inp` template with the solvent in its MOIST keyword. `{solvent}` writes `CPCM(name)`, which MOIST takes over: with a MOIST cavity such as `SVDW-DROP` that is the manual's first example, and beside a MOIST model `check` warns, because MOIST would add both.

  An ORCA template may run on an NVIDIA GPU with `UseGPU true` in `%method`, which needs ORCA's CUDA build. `check` and `go` refuse it with a range-separated hybrid (the ωB97 family, `wr2SCAN`, CAM-, LC-, LRC-, COACH, the range-separated double hybrids, LibXC's, or `RangeSepEXX true`): ORCA 7.0.0's manual says their energies are not correct on the GPU, and the run would end normally. Any other `UseGPU` is warned: 7.0.0 computes only RI-JK on the GPU, so the method needs `RIJK` or `RI-JK`, and SayukiClus asks the scheduler for no GPU, so request one in the enclosing allocation (e.g. Slurm `--gres=gpu:1`). In that allocation, run `sayukiclus go` with a site file that sets `[scheduler] kind = "local"` and loads the CUDA build through `[programs.orca]`. ORCA 7 also no longer accepts part of a keyword for the whole; a template that relied on that stops with `UNRECOGNIZED OR DUPLICATED KEYWORD`, which the held structure's reason quotes. `! g-xTB` runs only through the g-xTB binary from the Grimme group, installed as `otool_xtb` or named by `XTBEXE`: with a regular xtb, ORCA 7.0.0 runs GFN2-xTB and ends normally, and SayukiClus fails the calculation because the log shows xtb ignored `--gxtb`. `check` warns about a g-xTB method while `[programs.orca] load` sets no `XTBEXE`. Gas-phase `opt` and `sp` with the dedicated g-xTB executable have been verified on ORCA 7.0.0. `check` refuses solvated g-xTB.
- `keep`: the selection after the step. Write a preset name, or a table `{ preset = "...", field = value }`.
  - The presets:
    - `wide`: a 6 kcal/mol energy window, with duplicates removed.
    - `standard` and `final`: a 3 kcal/mol window, with duplicates removed at an RMSD of 0.20 Å.
    - `all`: every structure that passed the gate. A table with `preset = "all"` may still set `energy_window`, `population`, or `max_structures`; they apply without removing duplicates.
  - The table fields:
    - `quantity` on a frequency step. `E` (default) screens by electronic energy. `G` uses Gibbs energy at the job temperature. `E_or_G` retains structures within either window, each measured from its own minimum, then uses G for ranking, duplicate thresholds and populations. Both Gibbs modes require a G computed with the current `[thermo]` settings. Each discard records its screening quantity and temperature.
    - `energy_window`, in kcal/mol;
    - `rmsd`, in Å, permutation-invariant;
    - `energy_threshold`, in kcal/mol, for duplicates;
    - `population`, a cumulative Boltzmann population;
    - `max_structures`.

  Duplicates are removed by isostat in CREGEN mode. A threshold the table leaves out takes CREGEN's default. With no protected centers, populations count a chiral structure whose mirror image is not among the structures as two, as isostat does, under every preset, `all` included.
- `pilot = N`: runs the N lowest structures first and stops for review, whatever `advance` says. The next `go` runs the rest. In the first step of a multi-structure file, "lowest" is by the energies in the file's comment lines; frames without one follow in file order.
- `cores`, `memory_gb`, `walltime`: the resources of each calculation of this step. They override `[resources]` and the site. SayukiClus writes them into the input as Gaussian's `%NProcShared` and `%Mem` and ORCA's `%pal` and `%maxcore`, unless a template sets its own. `check` and `go` refuse an ORCA method whose `!` line sets a process count of its own with `PALn`, or ORCA 7's `PALn(ixj)`, because it would disagree with the step's cores; ORCA 7's process groups go in a template's `%pal` block as `nprocs {nproc}` and `nprocs_group N`. An `.inp` used `from-input` loses its `%pal`, `%maxcore`, and `PALn` instead.
- `options`: more command-line options for a CREST or xTB step, such as `options = "-mquick"` for a large molecule whose sampling must fit its time limit. They go after the options the job sets, and `methods.txt` records them. Options the job sets itself are refused with the field to change instead: charge and multiplicity (`--chrg`, `--uhf`), threads (`-T`, `-P`), solvent (`--alpb`, `--gbsa`), level (`--gfn2`, `--gfnff`, ...), and for xTB the kind of run (`--opt`, `--ohess`, ...). Gaussian and ORCA take their keywords in the method.

### `[final]`

- `energy`: `step.quantity` terms joined by `+` or `-`. A quantity is `E`, `G`, `H`, `Gcorr`, `Hcorr`, or `ZPE`. The ranking is by `G` when the sum is a free energy, else by `E`. A sum is a free energy while some step's `Gcorr` remains after the signs, counting `G` as `E + Gcorr`: `dft.G - dft.Gcorr` is dft's electronic energy.
- `keep`: the selection of the final ensemble. The default is `final`.

### `[checks]`

These are the suspicious checks that run after the convergence gate. A structure a check finds something on is suspicious and held.

| Field | Default | Meaning |
| --- | --- | --- |
| `protected_centers` | `[]` | 1-based indices of tetrahedral atoms, e.g. `[1, 5]`. All input frames must agree. Inversion, a change of ligands or an undefined configuration holds the result before selection. Protection disables mirror matching and mirror degeneracy for the job. Set this before the first calculation. |
| `topology` | true | A bond changed against the geometry the step started from. |
| `bond_scale`, `metal_bond_scale` | 1.25, 1.30 | The factor on the sum of covalent radii that defines a bond. |
| `bonds` | none | Cutoffs in Å for element pairs, such as `{ "Pd-N" = 2.6 }`. |
| `imaginary` | true | An imaginary frequency at a minimum. |
| `imaginary_cutoff` | 0 | Imaginary modes smaller than this, in cm⁻¹, are ignored. |
| `spin`, `spin_tolerance` | true, 0.1 | How far an open shell's `<S**2>` may differ from its ideal value. |
| `stability` | true | Wavefunction stability, when the program printed a stability analysis. |

A frequency step whose table has fewer vibrational modes than the molecule (3N-6, or one for a diatomic) is held as `missing modes`, because a partial Hessian or a log cut short would leave their zero-point energy out of G. It has no setting: if the Hessian was partial on purpose, `accept` the structure with that reason. Its geometry and electronic energy can then be used. A final free energy still requires a complete correction. Each frequency step reads its log's last frequency analysis, so the energy and the frequencies belong to the same calculation.

A bond change says when both distances lie within 0.15 Å of the cutoff (`both near the 2.70 A cutoff, so it may only have shifted`). The structure is still held: look at it, and `accept` it with a reason if the bond did not change.

The topology check compares each structure with the geometry its step started from, so it reports what the step changed. A bond already broken in the structure file or a seed is the same before and after, and nothing reports it: look at the input when the coordination matters. A metal–hydrogen contact that tightens, such as an agostic Cu–H, can cross the cutoff and hold every conformer that forms it; `accept` them with a reason if the contact belongs to the intermediate, or set a pair cutoff such as `bonds = { "Cu-H" = 1.9 }` for later steps.

A failed calculation shows the program's own line for the cause and, for causes SayukiClus knows, what to change: a program or library the job could not find, ORCA without `mpirun` or with a mismatched Open MPI, a `GAUSS_SCRDIR` that does not exist, memory, a full disk, a route or `!` line the program cannot read, a charge and multiplicity that do not fit. A program killed with exit status 137, usually by the job's memory limit, is failed with that reason. These are failed, not unconverged, so `advance = "auto"` does not run them again.

### `[thermo]`

| Field | Default | Meaning |
| --- | --- | --- |
| `temperature` | 298.15 | In K. |
| `model` | `qrrho` | `qrrho` or `rrho`. |
| `standard_state` | 1 M in solution, 1 atm in the gas phase | `gas` for 1 atm, or a concentration such as `"1M"`. |
| `freq_scale` | 1.0 | Scale factor for the frequencies. |
| `qrrho_cutoff` | 100 | In cm⁻¹. |

The free energy includes the electronic entropy R ln M of the job's multiplicity M, which shifts every structure of an open-shell job by the same -RT ln M.

When `[thermo]` changes, the next `go` recomputes corrections from the frequency logs before screening. Finishing a pilot or retry and reviewing structures with `accept` or `drop` follow the same order. The job checks each log against the digest saved when the calculation finished. For older jobs without a digest, the log must reproduce the recorded electronic energy and corrections at the old settings. If verification fails, the structure has no G at the new settings and any final sum requiring it is incomplete. Restore its original `run.log` and run `go` again.

`results` rebuilds the files from the saved selection. Until a new selection is made, `methods.txt`, the report's step table and its interactive selection use the recorded rules and energy expression, even after you edit `job.toml`.

### `[resources]` and `[results]`

- `[resources]` sets the resources of each calculation:
  - `cores`, `memory_gb`, and `walltime` apply to each calculation.
  - `parallel` is how many calculations run at once on this machine.

  The order of precedence is the step's fields, then `[resources]`, then the site's `[scheduler]`. With none of them set, a calculation gets 1 core and 4 GB.
- `[results] structures`: the formats of the files in `results/structures/`. The default is `["gjf", "xyz"]`, and an empty list writes none. `ensemble.xyz` is always written.

### Changing a job that has run

- The molecule is fixed once the first step has started, because the results were computed with it. The molecule is the structure file, charge, multiplicity, and solvent. For another molecule or solvent, make a new job with `new`. When `job.toml` is edited by hand to change the charge, multiplicity, or solvent after that, `go`, `retry`, and the wrap-up refuse to run anything until it is changed back; `status`, `results`, `accept`, and `drop` still work. Rebuilt results carry the electronic state of the recorded calculation.
- The method, keep rules, and resources may change at any time. Results that exist keep the method they ran with, and `retry` and later batches use the new settings. Each calculation records its method when its inputs are written, and `methods.txt` reports the method of each structure from that record, naming the structures of each method when a step ran with more than one. Energies of two methods are not ranked together without a person: `go` refuses to run the rest of a pilot whose method changed until `retry` has run the pilot's structures with the new method (`retry` takes a converged structure whose method is not the step's), `status` lists a step that ranks more than one method, and `advance = "auto"` stops there.
- A changed `keep` applies at the next `go`, which selects again and says so: the latest step's, while no later step has started, and `[final] keep`. A changed `[final] energy` or `[thermo]` applies the same way: the final ensemble is summed and selected again. `status` says when one is waiting. A step whose structures went on to the next step keeps its selection. To try a rule before writing it, use **Try another selection** in `results/report.html`: it selects with the same code and gives the line to write.
- `pilot` applies only before its step's first batch.
- `advance` may change at any time. It decides what happens after the next wrap-up.

The menu's settings follow the same rules for the solvent, charge and multiplicity, advance, pilot, and method, and keep the file's comments.

## `site.toml`

Site settings need only user permissions. SayukiClus looks in these places, highest priority first, and combines the files it finds field by field:

1. `~/.sayukiclus/site.toml`, or `$SAYUKICLUS_HOME/site.toml` when that variable is set.
2. The file `$SAYUKICLUS_SITE` names.
3. `../share/sayukiclus/site.toml` beside the binary, for a group installation.

```toml
schema = 1

[scheduler]
kind = "slurm"             # local, slurm, or pbs
queue = "cpu"              # one word, as are account and walltime
account = "grp"            # left out when not needed
cores = 32                 # for each calculation
memory_gb = 120
walltime = "24:00:00"
max_queued_jobs = 20       # array tasks queued at once
notify = "mail"            # mail (to the user the scheduler knows), an e-mail address, or none

[programs.gaussian]
load = "module load gaussian/16"
[programs.orca]
load = """
export PATH=$HOME/apps/orca_6_1_1:$PATH
export LD_LIBRARY_PATH=$HOME/apps/orca_6_1_1:$LD_LIBRARY_PATH
"""
command = "orca"           # only when the program is not called crest, xtb, g16, or orca

[methods]
"PBE0-D3BJ/6-31G(d,p)" = "methods/pbe0.gjf"                       # a template, relative to this file
"r2SCAN-3c" = { program = "orca", keywords = "r2SCAN-3c TightSCF" }

[default_methods]
gaussian = "PBE0-D3BJ/6-31G(d,p)"
```

- `kind = "pbs"` writes PBS Pro scripts: arrays with `#PBS -J`, the task number from `PBS_ARRAY_INDEX`, and dependencies with `qsub -W depend=afterany:ID`. PBS is experimental in 1.0: it is tested against a simulated PBS Pro, not yet a real cluster, so look over the first submission's scripts in `.sayuki/jobs/`; `check` says so too.
- `notify = "mail"` asks the scheduler for mail when the wrap-up job ends. The scheduler sends it as its own user, so a mail program set up only for your login user does not deliver it. `site probe` cannot tell whether mail arrives; check your inbox after the probe.

`site export` writes the text of each template into the exported file, so the file can be sent on its own. `site import` copies it into `~/.sayukiclus/`.

## The 1.x contract

Through every 1.x release, the names below keep their meaning. A name may be added, but none is renamed or removed, and a file 1.0 reads is read the same way. `tests/contract.rs` checks each list against the code and against this page.

- Commands: `new`, `go`, `status`, `results`, `retry`, `accept`, `drop`, `stop`, `check`, and `site` (`init`, `probe`, `show`, `export`, `import`), and the tools `isostat`, `gen`, and `thermo`. Their options are documented by `--help`.
- Exit codes: `0` done, `1` the command could not do it, `2` the command line is wrong.
- `job.toml` under `schema = 1`:
  - the tables `[molecule]`, `[route]`, `[[step]]`, `[final]`, `[checks]`, `[thermo]`, `[resources]`, and `[results]`, with the fields this page lists for each;
  - the words `preset` takes: `quick`, `standard`, `custom`; `advance`: `review`, `auto`; `kind`: `sample`, `opt`, `freq`, `optfreq`, `sp`; `program`: `crest`, `xtb`, `gaussian`, `orca`; `[thermo] model`: `rrho`, `qrrho`;
  - the `keep` presets `wide`, `standard`, `final`, and `all`, and the table fields `preset`, `quantity` (`E`, `G`, `E_or_G`), `energy_window`, `rmsd`, `energy_threshold`, `population`, and `max_structures`;
  - the solvent names and their aliases under `[molecule]`, and `gas`.
- `site.toml` under `schema = 1`: `[scheduler]` with `kind` (`local`, `slurm`, `pbs`), `queue`, `account`, `cores`, `memory_gb`, `walltime`, `max_queued_jobs`, and `notify`; `[programs.NAME]` with `load` and `command`; `[methods]`, whose tables take `program` and `keywords`; and `[default_methods]`. The program names are `crest`, `xtb`, `gaussian`, and `orca`.
- The four structure states:
  - `converged`: the program said so, and no check found anything;
  - `unconverged`: no positive evidence of convergence, such as an optimization that ran out of cycles or output SayukiClus does not know;
  - `suspicious`: converged, and a check in `[checks]` found something;
  - `failed`: the calculation ended with an error, was killed, or was stopped by the scheduler.

  Only `converged` structures, and `suspicious` ones a person accepted, go on to the next step.
- The layout of `results/`:

  | Entry | What it holds |
  | --- | --- |
  | `summary.csv` | One row per final structure, UTF-8 with a BOM. |
  | `ensemble.xyz` | The final ensemble, lowest first. |
  | `structures/` | One file per final structure, `NN_ID_dG0.00` (or `dE`) with the formats of `[results] structures`. |
  | `steps/` | `N-NAME.xyz`, what each step kept. |
  | `held/` | `held.xyz`, the held structures at their last geometry, and each held calculation's log as `ID_STEP.log` with its optimization path as `ID_STEP_trj.xyz`. |
  | `logs/` | The logs of the lowest final structures, `NN_ID_STEP.log`. |
  | `methods.txt` | Programs, methods, keep rules, and decisions made by hand. |
  | `report.html` | The offline report. What the page shows may change; its file name does not. |

- The columns of `summary.csv`, in this order: `rank`, `id`, `dG_kcal` (`dE_kcal` when the final energy is not a free energy), `population_pct`, `G_hartree` (or `E_hartree`), then `STEP_E_hartree` for every step and `STEP_G_hartree` for every step with frequencies, in route order, then `imaginary`, `frame` (counted from 1), and `vmd_frame` (counted from 0).
- The keys of XYZ comment lines, as `key=value` words, after the job's charge and multiplicity, which start every comment line of `results/` and every title line of `structures/*.xyz`:
  - `ensemble.xyz`: `id=`, `G=` or `E=`, `dG_kcal=` or `dE_kcal=`, `population=`, `rank=`, and with `G=` the temperature `T=` in K and `standard_state=` with `standard_pressure_atm=` or `standard_concentration_m=`;
  - `steps/`: `id=`, `step=`, and the step's `E=`, `dE_kcal=`, and any verified `G=` with its temperature and standard state;
  - `held/held.xyz`: `id=`, `step=`, `state=`, `geometry=` (`last`, or `step-input` when the step left none), and `reason=`;
  - `held/*_trj.xyz`: `id=`, `step=`, and `geometry=N/TOTAL`.

  Readers of XYZ files, `isostat` among them, also take the energy keys of files written before 1.0: `G`, `FreeEnergy`, `free_energy`, `Gibbs`, `E`, `Energy`, and `energy`, the `energy:` of xTB, the `E` of ORCA's `.xyz`, and the bare number of CREST.

Not covered: `.sayuki/`, which only SayukiClus reads and which carries its own version; the hidden `dev` commands; the wording of messages and of `status`; and the options of `isostat`, `gen`, and `thermo`, which are kept where possible and documented by their `--help`, the [command reference](command-reference.md), and [Tools](tools.en.md).
