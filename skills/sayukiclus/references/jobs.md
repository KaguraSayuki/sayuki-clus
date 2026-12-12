# Jobs and settings

Commands run in the job directory unless they name one. Read `job.toml` before changing a job. The full reference of every field is the [job reference](https://github.com/KaguraSayuki/sayuki-clus/blob/v1.1.0-rc.1/docs/job-reference.en.md), and of every command's options the [command reference](https://github.com/KaguraSayuki/sayuki-clus/blob/v1.1.0-rc.1/docs/command-reference.md).

## Choose the entry point

| Starting point | What to do |
| --- | --- |
| One structure, CREST screening only | `sayukiclus new mol.xyz --quick` writes `mol/job.toml` with one step, `sample`. |
| Cluster seeds or another file of several structures, quickly | `sayukiclus new seeds.xyz --quick`: the structures are already the ensemble, so its one step is `opt`, an xTB optimization of each. |
| The standard free-energy route | `sayukiclus new mol.gjf` writes a job with the steps `sample` (CREST), `dft` (Gaussian opt+freq), and `sp` (ORCA single point). The final energy is `G = sp.E + dft.Gcorr`. |
| Several structures with one route | `sayukiclus new a.gjf b.gjf ...` makes one job each. `go` and `status` in the folder above take every job there, and `status` prints one table. |
| An existing job | `sayukiclus status`, then read `job.toml`. |
| Multi-frame XYZ with energies | Standalone `isostat`. Confirm the energy key, units, criteria, and output paths. For example, for electronic energies in Hartree: `sayukiclus isostat -i ensemble.xyz -o ranked.xyz --energy-key E --energy-unit hartree --dry-run`. Then run the same arguments without `--dry-run` once authorized. |
| The user wants to see structures, pick torsions by hand, or assemble a cluster on their own computer | Point them to `workbench.html` on the release page: an offline page that runs `gen torsion`, `gen assemble`, and `isostat` in the browser. What it makes downloads as XYZ, which can start a job. |

`new` takes `--charge`, `--multiplicity`, and `--solvent` for every file it is given.

- **Charge and multiplicity.** When the file states them (`.gjf`, `.inp`), the file wins and `--charge` is not used. When it does not (most `.xyz`), `new` writes 0 and 1 with a comment asking for a check. Confirm them with the user either way.
- **Multi-frame input.** A structure file with several frames skips sampling and starts at the first calculation step.

## Translate the approved settings

**Site** (`~/.sayukiclus/site.toml`, `sayukiclus site show`):

- `sayukiclus site init --from job.sh` reads a working job script into the user's `site.toml`: the scheduler, queue, cores, memory, time limit, load lines, and mail address. It then submits a probe job, so the user must approve that submission, or use `--no-probe`.
- `sayukiclus site probe` reads the findings once the probe job has ended. It reports:
  - each program run at its cheapest level;
  - job dependencies;
  - mail;
  - submission from compute nodes, which `advance = "auto"` needs;
  - a directory the user cannot enter, with the `chmod` its owner must run.
- `[programs.X] load` holds the lines that make a program available: `module load ...`, or `export PATH=...` for a program in a home directory. Job scripts run them before the program.
  - ORCA with `%pal` needs the Open MPI it was built with on `PATH` and `LD_LIBRARY_PATH` in its load lines.
  - Gaussian needs `g16root` or `GAUSS_EXEDIR`, and a `GAUSS_SCRDIR` that exists.
- A group's exported file is installed with `sayukiclus site import FILE`. Never edit another person's files.

**Job** (`job.toml`; `sayukiclus check` reads it back):

- **Molecule.** Set `[molecule] solvent` to one name for every program: water, dichloromethane, methanol, acetonitrile, chloroform, toluene, tetrahydrofuran, or dmso. Without it, every step runs in the gas phase. Charge, multiplicity, and solvent are fixed once the first step has started; a different molecule or solvent is a new job. `go` refuses to run after a hand edit changes them; change them back rather than working around it.
- **Method.** Set the `method` of a step with `[[step]] name = "dft"`:
  - **Keywords**, such as `method = "B3LYP/6-31G(d) EmpiricalDispersion=GD3BJ"`. SayukiClus adds Opt, Freq, and the solvent. Translate the user's method into the program's own keywords before writing it; never copy a paper's notation. Gaussian: `B3LYP/Def2SVP EmpiricalDispersion=GD3BJ` (def2 basis sets have no hyphen, dispersion is `EmpiricalDispersion=GD3BJ`). ORCA: `B3LYP D3BJ def2-TZVP` (space-separated words, `D3BJ`, hyphenated def2). `check` refuses Gaussian's `def2-SVP` and `D3(BJ)` in either program; show the user the translated line and let them approve it.
  - **`from-input`** uses the uploaded `.gjf` route or `.inp` `!` lines as written. With `method` left out, a `.gjf` route is used this way by default.
  - **A template file** (`.gjf`, `.com`, `.inp`) with placeholders.
  - **`site:NAME`** names a method from the site's `[methods]`.

  A template's own solvent keywords are used as written, and `check` warns when they disagree with `[molecule] solvent`.
- **1.1 sampling and refinement.** With user approval, choose `program = "orca"` for the first `sample` step to use GOAT/SURFF. For gas-phase g-xTB optimization or single points, check the ORCA site's dedicated g-xTB executable (`XTBEXE`).
- **1.1 stereochemistry and screening.** Ask which 1-based tetrahedral centers to preserve before setting `[checks] protected_centers`. A frequency step can use `keep = { preset = "standard", quantity = "G" }` or `quantity = "E_or_G"` for the union. Confirm the temperature. The default screens by E. For a standalone ensemble, confirm whether to count each representative once or use `thermo ensemble --degeneracy recorded`.
- **Selection.** `keep = "wide"`, `"standard"`, `"final"`, or `"all"`, or a table such as `keep = { preset = "standard", energy_window = 5.0, rmsd = 0.25 }`. Under `all`, a table's `energy_window`, `population`, and `max_structures` still apply, without removing duplicates. Report windows in kcal/mol and RMSD in Å.
- **Resources.** Set `cores`, `memory_gb`, and `walltime` per step or under `[resources]`; they override the site's `[scheduler]`. Gaussian's `%NProcShared` and `%Mem`, and ORCA's `%pal` and `%maxcore`, are filled from these values. Do not write them into a template, and do not write ORCA's `PALn` on a `!` line: `check` refuses it. An `.inp` used `from-input` loses all of these.
- **ORCA 7 MOIST solvation** (`IEFPCM(water)`, `SOLVENT(name)`, a `%moist` block, ...): only in an `.inp` template with the solvent in the MOIST keyword. A keyword method in a solvent gets SMD in a `%cpcm` block, and ORCA 7 stops on SMD, DRACO, or `%cpcm` beside MOIST, so `check` refuses it. Set `[molecule] solvent` to the same solvent so the other steps match.
- **ORCA g-xTB** (`! g-xTB`): it runs only through the g-xTB binary from the Grimme group. Ask the maintainer to add `export XTBEXE=/path/to/that/binary` to `[programs.orca] load`; `check` warns until then. Without it ORCA 7.0.0 computes GFN2-xTB and ends normally, and SayukiClus fails the calculation with a reason that quotes xtb's `Unknown option '--gxtb'`. ORCA 7.0's g-xTB has no solvation, so use it only in a gas-phase job.
- **ORCA on a GPU** (`UseGPU true` in `%method`, ORCA 7's CUDA build): `check` refuses it with a range-separated hybrid such as wB97M-V, the built-in ORCA method, because ORCA 7.0.0 computes their energies wrongly on the GPU. Suggest a global hybrid with `RIJK`, and tell the user that SayukiClus requests no GPU from the scheduler.
- **Pilot.** `pilot = N` on a step runs its N lowest structures first and stops. If the method changes after the pilot, `go` refuses to run the rest until `retry ID...` has run the pilot's structures with the new method, so two methods are never ranked together.
- **Program options.** `options = "-mquick"` on a CREST or xTB step adds command-line options after the job's own. Propose one only for a reason the user accepts, such as a sampling that must fit its time limit; it changes how the step searches, and `methods.txt` records it. Options the job sets (charge, threads, solvent, level) are refused.
- **Thermochemistry.** `[thermo]` sets the temperature, `qrrho` or `rrho`, the standard state (1 M in solution, 1 atm in the gas phase), the frequency scale, and the qRRHO cutoff. Confirm them separately from CREST's sampling conditions. A change after the frequency step has run is applied at the next `go`, which computes the thermochemistry again from the logs and sums the final ensemble again; so is a change of `[final] energy`.

Edit only the fields the user approved, and keep their comments. An unknown field is an error, so `check` catches a misspelling.

## Preview and run

`sayukiclus check` prints the following, each marked `ok`, `warn`, or `FAIL`:

- the site;
- the molecule;
- each step's method and keep rule;
- each program;
- the scheduler.

Distinguish what it tested, which is the files and PATH, from what only a run shows. `check` never runs a calculation; the site probe did, on a compute node.

| Action | What it does | Completion evidence |
| --- | --- | --- |
| `sayukiclus go` | Runs the next step on this machine, or under Slurm/PBS submits it as one array job (one task per structure) plus a one-core wrap-up job. Then it returns. | `status` shows the step `done` with its counts. `results/` is rebuilt, and `results/steps/N-name.xyz` holds what the step kept. |
| `sayukiclus go` after a pilot | Runs the rest of the step. | As above. |
| `sayukiclus stop` | Cancels a submitted step: its wrap-up job, then its array. | `status` wraps the step up once both have left the queue. Stopped calculations are failed. |

A site without job dependencies wraps up on the next `status` or `go`. A calculation the scheduler stopped (time limit, `scancel`, node failure) is failed, whatever its partial log shows.

## Projects from 0.4

A directory with `sayuki.project.toml` is a 0.4 project. 1.0 does not run it.

1. Propose `sayukiclus dev migrate --dry-run` there, or in the folder that holds several projects, and show the proposed `job.toml` and its notes.
2. Once the user approves, run it without `--dry-run`. It writes `job.toml` only for the standard and quick projects that `new` or the 0.4 menu made.
3. For any other project, it prints why and a proposal for the user to check and save by hand.

0.4 results are not carried over: the job starts from its first step. If the user needs a 0.4 run finished, it needs the 0.4 binary.
