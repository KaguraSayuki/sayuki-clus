# Project routes and settings

Commands below run from the chosen project directory unless creating a new one. Replace the example filenames and stage names with the user's. For an existing project, read `sayuki.project.toml`, the selected stage TOML and its native template first. Resolve paths from that project. Refer to the matching CLI help for overrides.

## Choose the entry point

| Starting point | Preparation and stage names |
| --- | --- |
| One structure, quick CREST/GFN2-xTB screening | `sayukiclus new --quick --print` previews the index. Once preparation is authorized, `sayukiclus new --quick JOB` writes the project. The stage is `crest-xtb` in `00-crest-xtb.toml`. |
| Standard free-energy route | `sayukiclus new --print` previews the index. `sayukiclus new JOB` writes the full project. Its stages are `crest`, `gaussian-optfreq`, `orca-final-sp`, `gaussian-thermo`, `combine-free-energy` and `final-isostat`, in that order. |
| Existing project or task TOML | Use the stages and inputs in the project index. In a single-task directory a workflow can be previewed with `sayukiclus plan sayuki.toml`. For a project with active jobs, check `sayukiclus status` before picking a stage. |
| Multi-frame XYZ with energies | Use standalone `isostat`. Confirm the key, units, screening criteria and output paths. For example, if the user chose electronic energy in Hartree, preview with `sayukiclus isostat -i ensemble.xyz -o ranked.xyz --energy-key E --energy-unit hartree --dry-run`. Add the selected filter options to the preview and use the same arguments for the authorized write, omitting `--dry-run`. |

A single starting geometry can be XYZ, Cartesian Gaussian `.gjf`, or an ORCA `.inp` with an inline XYZ coordinate block. Set the first stage's actual input. For a multi-frame input intended for further computation, confirm the first required stage and wire its input and topology reference to the supplied ensemble/reference as applicable. Start with the existing structures when the user already has the candidates.

## Translate the approved settings

- **Host and software.** Use the approved backend path or job-specific module lines. `[scheduler]` holds `kind`, `queue`, `account` and `prelude` where applicable. A backend's `bin` and `setup` can select an existing installation. A copy of someone else's job script supplies potential values for discussion. Preserve the user's existing project settings outside this task.
- **CPU, memory and time.** Set `cores_per_job`, `memory_per_job` and `walltime` under `[resources]` or the backend override such as `[resources.gaussian]`. `jobs` controls frame concurrency locally or in a pool. `max_queue_jobs` throttles an array. Check both the per-frame needs and the peak allocation. In pool mode inspect the single allocation's memory against all concurrent workers. Align Gaussian `%NProcShared` and `%Mem`, or ORCA `%pal` and the per-process MB in `%maxcore`, with the approved request. The standard Gaussian template requests 24 cores, 240G and up to four concurrent array tasks.
- **CREST settings.** `[resources.crest].cores_per_job` is the total `-T`. In these templates `[crest].mtd_routes × [crest].threads_per_route` must equal that total. CREST receives the number of routes as `-nmtd` and manages the threads internally. At 16 threads, four routes × four and eight routes × two use different numbers of trajectories. Ask which sampling design the user intends. The stage points to a native TOML containing the model, `chrg`, `uhf` (multiplicity minus one), solvation and dynamics temperature. Reconcile any overrides in `[sample]` and any command arguments with the native file. Ask whether to collect conformers, rotamers or both if that choice matters.
- **Optimization and energy.** Match charge and multiplicity across stages that describe the same state. Apply the approved route, basis/ECP and solvent to the Gaussian/ORCA native input actually referenced by the stage. Changing these also changes the method labels in `04-combine-free-energy.toml`. Confirm the CREST screening conditions separately from the final thermal model, temperature, pressure and standard state. Use the selected energy key at each ranking stage.
- **Ensemble sorting.** `E` and `G` express different scientific requests. Use an explicit energy key for the intended observable. Ask about unlabelled units, especially extended XYZ with `Properties=`. The CLI supports a fallback unit via `--energy-unit` and honors units present in the file. Report relative energy windows in kcal/mol and RMSD thresholds in Å. For CREST 2/3 `crest_rotamers.xyz`, alpha.7 reads the comment energy before the weight and `!` provenance. Collecting rotamers or both with `sample` writes the energy as `E=`.

## Preview and run

Run `sayukiclus check` and `sayukiclus plan STAGE` with no interactive TTY. A suggested coordinate file can be taken back to the user. A `FAIL` on the target stage needs resolution. A module made available by a compute-node prelude may yield a warning. Distinguish the static checks from what was actually tested. `check --probe-executables` executes configured programs and needs scope for that probe.

Review the printed command as well as native inputs, since the preview may show a template path instead of its chemistry. Path, queue, command and output should agree with the approved scope. Backend execution on a cluster belongs on the selected allocation.

| Stage | Authorized action | Completion evidence |
| --- | --- | --- |
| CREST sampling (`crest-xtb` or `crest`) | `sayukiclus go STAGE` on an approved local compute host, or `sayukiclus submit STAGE` for a configured Slurm/PBS stage | The scheduler submits sampling as one whole-stage job. Read project `status`, the stage output and screening count when it finishes. |
| Per-frame Gaussian/ORCA calculations | `sayukiclus go STAGE` for a local stage or `sayukiclus submit STAGE` for a scheduler stage | In the scheduler path, follow the submission, then `sayukiclus collect STAGE` when workers finish. Check the actual frame ensemble before advancing. |
| Standard final chain | After the required Gaussian and ORCA outputs are ready, `sayukiclus final --dry-run` previews the three local post-processing stages. `sayukiclus final` writes them when all three are authorized. A single authorized post-processing stage can use `go STAGE`. | The standard chain combines each ORCA single-point `E` with the corresponding Gaussian `Gcorr`, then sorts by `G`. Read `outputs/cluster.final-free-energy.xyz`, `outputs/isostat.final-free-energy.txt` and `outputs/report.html`. The quick template instead produces `outputs/cluster.crest-screened.xyz`. |

The baseline manual and TOML reference specify the remaining options. [alpha.7 manual](https://github.com/KaguraSayuki/sayuki-clus/blob/v0.4.0-alpha.7/docs/manual.en.md) · [alpha.7 configuration](https://github.com/KaguraSayuki/sayuki-clus/blob/v0.4.0-alpha.7/docs/config.en.md)
