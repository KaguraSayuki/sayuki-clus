# Status, held structures and results

## Read the job

Start with `sayukiclus status` in the job, or in the folder above several jobs for one table. Read these together:

- each step;
- the queue;
- the held structures with their reasons;
- the decisions made by hand;
- the `Next:` line.

A running step shows how many calculations have finished and the time left. Do not act on a step until its wrap-up has run: `status` says so. When a scheduler job ended without a wrap-up, `status` does the wrap-up itself.

Each calculation lives in `.sayuki/<step>/<ID>/`:

- `run.sh`;
- the program input;
- `run.log`;
- `exit_code`, once it ended.

Structure IDs are fixed: `input` is the starting structure, and `c001`, `c002`, and so on are CREST's conformers. The same ID names a structure in every later step, in `summary.csv`, and as `id=` in `ensemble.xyz`.

## Held structures

The gate holds a structure for one of these reasons:

- **Failed**: the program stopped with an error, or the scheduler stopped it.
- **Unconverged**: there is no convergence marker in the log.
- **Suspicious**: it converged, but a check found something: a bond formed or broken against the step's starting geometry, an imaginary frequency at a minimum, spin contamination, an unstable wavefunction, or a frequency table with fewer modes than the molecule (`missing modes`, from a partial Hessian or a log cut short).

A held structure never goes on to the next step.

1. List the held structures from `status`, by ID, state, and reason. Read their logs, which are in `results/held/` with the optimization path, or in `.sayuki/<step>/<ID>/run.log`.
   - Quote the lines that matter.
   - Distinguish a program error from an environment failure, such as a program that did not start, a missing library, or a scratch directory. A failed reason quotes the program's line as `ORCA log: "..."` and, for a known cause, says what to change; `exit status 137` usually means the job's memory limit. When every calculation of a step fails alike, the cause is usually the site: propose the change to the load lines or resources, then retry once the user approves.
   - `results/report.html` draws a held structure with the bond it broke or formed, over the geometry it was compared with.
2. Present the choices that apply, with their cost and scientific consequence:
   - `sayukiclus retry ID...` runs again from the last geometry; `--from-input` starts from the step's input instead. `--all-unconverged` and `--all-failed` select by state, and `--prepare` writes the inputs for review before the next `go` runs them. A method change in `job.toml` before a retry applies to the retry. These are all of its options; check `sayukiclus retry --help` before proposing any other, and change a retry's method, cores, or time in `job.toml` instead.
   - `sayukiclus drop ID... --reason TEXT` leaves structures out.
   - `sayukiclus accept ID... --reason TEXT` lets a suspicious structure pass. Failed and unconverged structures cannot be accepted. Accept only on the user's explicit decision and in their words; the reason is kept in `methods.txt`.

   A missing conformer can change the minimum and the populations; say so.
3. These commands act on the latest step only. Run exactly the IDs the user approved. Report the outcome from `status` afterwards, not from what was intended.

   Settle a step's held structures before `go` starts the next step: once it has, they can no longer be retried, and the next steps run without them. Never plan to run a later step first and come back to an earlier one.

**Imaginary frequencies.** The reason gives the count and the lowest mode, such as `1 imaginary frequency, lowest -303.7 cm-1`. It is read from the frequency table: Gaussian's `Frequencies --` lines or ORCA's `VIBRATIONAL FREQUENCIES` block. Never count modes from Gaussian's `Low frequencies ---` line, which includes rotations and translations and is often negative for a true minimum. A small mode may be numerical noise, and several large ones mean a saddle point: the user decides. Report the modes and the log path.

**Bond changes.** A reason such as `bond Pd1-N6 broken (2.20 -> 3.05 A)` names the atoms (1-based) and both distances. When both lie within 0.15 Å of the cutoff, the reason adds `both near the ... cutoff, so it may only have shifted`: say so, and mention `[checks] bonds = { "Pd-N" = 2.6 }` as a per-pair cutoff the user may choose for later steps.

- A metal–hydrogen contact that tightens, such as an agostic Cu–H at 2.1 Å, can cross the cutoff and change the metal's coordination number, which holds every conformer that forms it. Whether it belongs to the intermediate is the user's chemical decision: they may `accept` the structures with that reason, or set a `Cu-H` cutoff below the contact for later steps.
- The check compares each structure with the geometry its step started from. A bond already broken in the input file or a seed is the same before and after, so nothing reports it. When the user names a target coordination, check each input structure against it yourself (`report.html` draws them) and report any that differ.

**When it needs the maintainer.** A cause neither the log nor the site settings explain, such as a program the load lines do not start on compute nodes, goes to the group's maintainer: `sayukiclus dev bundle` in the job directory writes `<job>-bundle.zip` with `status`, `check`, the state, the held structures' work directories, the scheduler output, and the site settings, and changes nothing. It holds the user's paths, user name, and site settings: tell the user, and offer it for the maintainer only, never for a public issue.

**Automatic advance.** `advance = "auto"` retries unconverged structures once from their last geometry, and goes on only while at most `max_held` of a step's structures are held. It never passes a held structure on, and never reruns one the scheduler stopped. If the user turned it on, report each step it took.

## Results

If a frequency log fails verification after a thermochemistry change, restore the original `run.log` for that step and structure before rerunning `go`. Older jobs without a log digest must reproduce their saved corrections. Never substitute another conformer's log. Rebuilding with `results` uses the saved selection, including the rules and final expression in effect at that time.

`results/` is rebuilt from the state after every wrap-up, `retry`, `accept`, and `drop`; `sayukiclus results` rebuilds it by hand. Do not put files in it.

| File | Read it for |
| --- | --- |
| `summary.csv` | The ranking: rank, ID, ΔE or ΔG in kcal/mol, population, each step's energies, imaginary count, `frame`, and 0-based `vmd_frame`. |
| `ensemble.xyz` | The final ensemble with `id=`, `E=` or `G=`, `population=`, and `rank=` in each comment. `isostat --energy-key G` reads it back. |
| `structures/NN_cXXX_dG0.00.gjf`, `.xyz` | One file per final structure. |
| `logs/` | The program outputs of the five lowest structures. |
| `held/` | `held.xyz` and each held calculation's log and path. |
| `methods.txt` | Programs, methods, keep rules, thermochemistry settings, outcome per step, and decisions by hand, for a methods section. A step that ran with more than one method, such as a retry after a method change, names the structures of each. |
| `report.html` | All of the above on one offline page. Its **Try another selection** shows what another keep rule would keep and gives the `keep =` line; a rule the user chose there is a change of method like any other: write the line into `job.toml` only on their approval, then `go` selects again. |

When reporting a final `G` ranking, give the following:

- the electronic method (the `sp` step) and the correction method (the `dft` step's `Gcorr`);
- the temperature, the model, and the standard state from `methods.txt`;
- the converged, held, accepted, and dropped structures, by ID;
- the paths.

If only electronic energies were ranked, say `E`.

The final ranking is `dG_kcal` and `G_hartree` in `summary.csv` (or `dE_kcal` and `E_hartree`), and `ensemble.xyz`: the `[final] energy` expression, such as the `sp` step's E plus the `dft` step's Gcorr. A `STEP_G_hartree` column, such as `dft_G_hartree`, is that step's own G at its own electronic energy; never report it as the final G.

## Several jobs

In a folder of jobs, `status` prints one line per job: `JOB STEP RESULT NEXT`. Held structures are counted by the check that held them. The NEXT column starts with `you:` when a person must act, and with `wait` while the scheduler works. `go` in that folder runs the next step of every job, and carries on past a job that fails. Ask before running `go` for all of them, and report each job's line.
