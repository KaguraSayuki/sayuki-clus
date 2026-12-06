# Status, recovery and result checks

## Read the selected project

Start with `sayukiclus status` in the project. For an offline or copied project use `sayukiclus status --no-query`. Read the stage, job ID, queue, frame counts, output and `NEXT` together. For a frame-based stage, `sayukiclus failed STAGE` lists problem frames and `sayukiclus log STAGE N` shows one frame (1-based). For whole-stage CREST jobs use project status, the scheduler job log and the sampling work directory.

Pending/running workers or an indeterminate queue require following the existing job. `NEXT` can already say `collect` while workers are active. Wait for their terminal states before collecting. When an ended job wrote no output or never started workers, inspect its job log for setup errors. Reconcile the queue, frame records and actual files before deciding on resubmission.

## Handle partial collections

1. Identify the stage, affected frame numbers and reasons. Include the log lines relevant to the failure and distinguish the backend result from any downstream filtering error. Even a nonzero `collect` can write an ensemble containing the successful frames.
2. Present the choices that apply: correct the cause and retry the failed set, accept a partial ensemble, or stop. State the change in resource use or scientific coverage. A missing conformer can affect the minimum and population estimates. Use `sayukiclus collect STAGE --allow-failed` only with approval to exclude the listed frames.
3. `sayukiclus retry STAGE` executes locally or submits a new job for the CLI's failed/recoverable set. Compare that set and its cost with the user's authorization first. If only a narrower subset was approved, resolve the mismatch before running. For an optimization, discuss `--from-last-geometry` if a usable geometry exists. Honor the retry limit and stop if the attempted remedy fails again without a new reason to proceed.
4. After the retry's workers succeed, follow `NEXT=collect` and run the authorized `sayukiclus collect STAGE` again. Verify the recovered frame identities in the collected **pre-filter ensemble** before judging which representatives the subsequent `isostat` retained. An older output file can still be present throughout a retry. A previously run downstream stage may also need regeneration. Confirm the scope before replacing its results.

When testing recollection on an already completed project, operate on a test copy and check that its selected work directory contains the inspected frames. For an authorized production collection, use the designated project. Retain raw logs and restart data needed by later stages.

## Interpret backend evidence

- xTB can leave `xtbopt.xyz` after hitting the cycle limit. An optimization needs its convergence evidence in the log. ORCA optimizations need normal termination, the converged-optimization marker and the optimized geometry. For Gaussian Opt/Freq, check the optimization and termination of the final job step. Inspect frequency warnings and imaginary modes before interpreting minimum free energies.
- For an ORCA coupled-cluster failure (including a DLPNO-CCSD(T) single point), examine the MDCI iteration diagnostic. An annotated final energy `(Wavefunction not fully converged!)` also holds the frame. Discuss `MaxIter` in `%mdci` if appropriate, including the cost. A genuine SCF failure has its own diagnosis. Change electronic settings and retry only within explicit user choices.

## Preserve conformer identity for thermochemistry

Use the collected frequency-stage ensemble and its matching work directory with `thermo gaussian` or `thermo orca`. On alpha.7, `run_frame` identifies the producing stage's frame directory and log. `source_frame` traces the upstream conformer and supports cross-stage alignment for `thermo combine`. Keep both keys. Let the CLI match coordinates when an old XYZ lacks `run_frame` or a number points to a different structure. If matching fails, obtain the correct ensemble, frame directories or logs before producing a ranking.

If thermochemistry already ran under alpha.6, identify the frequency logs, affected ensemble and dependent products. Propose rerunning the thermal post-processing against the archived logs with alpha.7, then recomputing the dependent combination and ranking. Reuse verified underlying calculations. For a standard project with all three post-processing stages approved, `sayukiclus final --dry-run` previews that chain. For a custom project read the actual stages.

When reporting a final `G` ranking, give the electronic method, correction method, conditions, successful and excluded conformers, and the final ensemble/report paths. If only electronic energies are available, describe the `E` ranking accordingly. [alpha.7 fixes and migration notes](https://github.com/KaguraSayuki/sayuki-clus/releases/tag/v0.4.0-alpha.7)
