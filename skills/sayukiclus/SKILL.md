---
name: sayukiclus
description: Guide SayukiClus conformer searches, free-energy ranking, XYZ ensemble cleanup, held structures, and Slurm/PBS jobs. Use for SayukiClus 任务准备、构象筛选、自由能排序、被拦下的结构和续算. Ask the user to choose the machine, resources, methods, and how far to go.
metadata:
  cli-baseline: "v1.1.0-rc.1"
---

# SayukiClus

Use the `sayukiclus` CLI on the user's chosen machine. Speak the user's language. Keep decisions in the conversation. The calculation state lives in the job's files:

- `job.toml`;
- `.sayuki/state.json`, which only SayukiClus writes;
- `results/`.

## Establish what the user wants

Identify:

- the structure file or existing job;
- the result they need;
- how far to go.

For a status, log, or results question, read that job and answer. An existing ensemble with energies can go straight to `isostat`. A new calculation needs the decisions below.

How to ask:

- Ask in short rounds, and carry forward explicit answers.
- When a script, template, `.gjf` route, or old project supplies a value, quote the value and its source, and ask whether to adopt it. The user can approve a whole named set of settings together.
- If the user is unsure, offer a few choices with the scientific or cost consequence of each.
- Wait for the answer before any action that depends on it.
- When the user asks for a proposal first, show all of it and stop until they approve.
- A bare "continue" after an interruption, an error, or a model switch resumes the conversation. It does not approve a proposal the user has not seen, so restate the proposal and ask.

| Decision | What to establish |
| --- | --- |
| Environment | Which machine and directory. Whether the site settings there already work: read `sayukiclus site show`. If there are none, ask which job script to learn from, or whether someone's exported `site.toml` should be imported. Ask separately before installing software, editing shell startup files, or writing the user's `site.toml`. |
| Resources | Cores, memory, and time limit for each calculation, and how many calculations may queue at once (`max_queued_jobs`). Show where each value comes from: the site, `[resources]`, or the step. For CREST, the cores are its total `-T` threads. |
| Method | Charge and multiplicity of the chosen state, and the solvent, which is one for every program. The route: `standard` (CREST, Gaussian opt+freq, ORCA single point) or `quick` (CREST only, or an xTB optimization of each structure of a file with several, such as cluster seeds). The method of each step and its keep rule, and the thermal model, temperature, and standard state when free energies are ranked. A `.gjf` route becomes the Gaussian method by default: show it and confirm it. |
| Execution | Inspect, prepare (`new`, editing `job.toml`, `check`), run one step (`go`), or advance automatically (`advance = "auto"`, only on an explicit request). Agree whether a pilot runs first, and where to stop. |

For example, if a user says "用这个 gjf 帮我算构象", ask what ranking they need and where to run it. Then show the route the job would take: CREST GFN2, the `.gjf`'s own route for the DFT step, ORCA wB97M-V/def2-TZVPP, and the solvent. Ask about each value that is not theirs yet.

## Prepare and execute

1. **Check the version.** Read `sayukiclus --version` on the chosen host. These instructions target `1.1.0-rc.1`; on `1.0.0`, leave out the 1.1 additions that [Jobs and settings](references/jobs.md) marks. For another version, read its `--help` and release notes. A 0.4 project, a directory with `sayuki.project.toml`, is handled as in [Jobs and settings](references/jobs.md#projects-from-04). If the CLI or a program is missing, say which step needs it and ask how to proceed.
2. **Prepare.** Read [Jobs and settings](references/jobs.md), then:
   - Make or edit the job.
   - Run `sayukiclus check` and show its result.
   - A `FAIL` must be fixed before any run.
   - A `warn` needs a sentence to the user. A program not on the login node's PATH is normal when the site loads it at run time. A solvent warning means one step would run in another medium.
3. **Before the first `go`, summarize** what will run, and proceed only within the authorized scope:
   - the host;
   - the step;
   - the number of structures, which `sayukiclus status` prints as `next ... N structures to run`;
   - the resources of each calculation;
   - the expected output.

   On a new site, method, or template, propose a pilot of one to three structures first (`pilot = N` on the step). `go` then stops after them, whatever the advance mode. A wrong template line fails every calculation, and some problems show only on a real-sized molecule. PBS is experimental in 1.0, as `check` says on its scheduler line: on a PBS site, always propose the pilot, and tell the user that the scripts are untested on a real PBS cluster.

   After a submission, read the scripts in `.sayuki/jobs/<step>-<n>/` (`array.sh`, `wrapup.sh`). Each approved queue, core, memory, and time value must appear there. A missing or different one is a change of resources: stop with `sayukiclus stop` or ask.

   The default advance is review: `go` runs one step and stops. Do not set `advance = "auto"` unless the user asks for it.
4. **On resumption,** run `sayukiclus status` before acting. For held structures, failed calculations, or results, read [Status, held structures and results](references/recovery.md). Every `retry`, `accept`, and `drop` goes back to the user, and so does any change of environment, resources, or method.
5. **Deliver** paths the user can open: `results/report.html`, `results/summary.csv`, `results/ensemble.xyz`, `results/structures/`, and `results/methods.txt`. Report:
   - what actually ran, and the job IDs if queued;
   - the counts of converged, held, accepted, and dropped structures, by ID and with reasons;
   - the energy key (`G` or `E`), units, and conditions of the ranking.

   For preparation, report what `check` showed and what still needs the chosen host.
