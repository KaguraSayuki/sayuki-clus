---
name: sayukiclus
description: Guide SayukiClus conformer screening, free-energy ranking, XYZ ensemble cleanup, and Slurm/PBS project recovery. Use for SayukiClus 项目准备、构象筛选、自由能排序和续算. Ask the user to choose the environment, resources, methods, and execution scope.
metadata:
  cli-baseline: "v0.4.0-alpha.7"
---

# SayukiClus

Use the `sayukiclus` CLI on the user's chosen machine. Speak the user's language. Keep decisions in the conversation and calculation state in the project's TOML, native inputs, and run directories.

## Establish what the user wants

Identify the input file or existing project, the intended result, and how far to go. For a status or log question, inspect that project and answer directly. An existing ensemble with energies can go straight to `isostat`. A new calculation needs the decisions below.

Ask in short rounds. Carry forward explicit answers. When a script, template or old project supplies a candidate value, quote the value and its source and ask whether to adopt it. The user can approve a whole named set of settings together. If they are unsure, offer a small number of choices with the scientific or cost consequence of each. Wait for the answer before any action that depends on it. When the user asks you to propose values first, show the complete proposal and stop until they approve it. A bare “continue” after an interruption, an error or a model switch resumes the conversation; it does not approve a proposal the user has not seen, so restate the proposal and ask. While the target or the settings are undecided, a draft in chat and inspection of the supplied inputs can still help.

| Decision | What to establish |
| --- | --- |
| Environment | Which machine, working directory, and local/Slurm/PBS execution? Which existing CLI and backend binaries, modules or site job script should this project use? Read a supplied script as text. Confirm the relevant setup lines before writing them into a runnable project. Ask separately before installing software, editing shell startup files or saving user-wide defaults. Without a module system, each backend's own environment must be set inside the job; see the project routes. |
| Resources | Confirm cores and memory per frame, concurrency, time limit, and any total frame or cost cap. For a scheduler, confirm queue/account as applicable. Show the peak request for the approved number of simultaneous frames. For CREST, confirm total threads and how many MTD runs to sample. |
| Method | Confirm charge and multiplicity for the chosen molecular state. Ask only about the requested stages: sampling model and conditions, gas or solvent model, optimization/frequency and single-point methods and basis sets, screening criteria, or thermal model, temperature and standard state. Surface conflicting values from coordinates and templates. |
| Execution | Distinguish inspecting, preparing inputs, running one named stage, and automatically advancing through named stages. Ask which actions may run, be collected or retried, and where to stop if scope is ambiguous. A request to prepare ends with the inputs and preview. |

For example, if a user says “用这个 XYZ 帮我算构象”, ask what ensemble or ranking they need and where they want it calculated. Once the target is known, ask about its limits and the molecular conditions. A quick project template asks for **96 CREST threads** and samples in dichloromethane at **373.15 K**. Show those values if proposing the template. A smaller allocation can change the number of MTD trajectories and merits a scientific choice.

## Prepare and execute

1. Read `sayukiclus --version` on the chosen host when available. The workflow below targets `0.4.0-alpha.7`. For another version, consult its help and the release changes needed for this task. If the CLI or a backend is missing, report which operation needs it and ask the user how to proceed.
2. For preparation or ensemble processing, read [Project routes and settings](references/project-routes.md). Use non-interactive production commands. Show the effective input, method, resource request, relevant native settings, and the results of `check` and the stage preview. Report a current-stage failure before spending compute time. Preparing inputs can finish even when the actual compute node is unavailable.
3. Before the first execution, summarize the approved host, stage(s), input, resources, frame limit, command and expected output. Proceed if the user has already authorized exactly that scope. In staged mode, return the outcome at the agreed boundary. In automatic mode, continue through the authorized stages while their conditions hold. For a new site, backend or native template, run one frame of the real structure before the batch, after saying so: one wrong template line fails every frame, and some backend problems show only on a real-sized molecule. Read the scheduler lines in the preview: each approved queue, core, memory and time value must appear. A missing or different one is a change of resources, so fix it or ask before submitting. Count frames in the **actual next-stage input** before launching frame jobs. A cap of 20 permits 18 frames. For 23, stop before submission and ask about a subset, changed screening, or a higher cap.
4. On resumption, check project status before acting. Track an existing submission by its job ID. For active jobs, partial output, failed frames, retries, or older thermochemistry, read [Status, recovery and result checks](references/recovery.md). A change of environment, resources, method, frame inclusion, or retry scope goes back to the user.
5. Deliver paths the user can open, including the relevant stage TOML or result ensemble. For per-conformer files such as Gaussian checkpoints, follow the provenance mapping in the recovery reference rather than guessing from frame numbers. Report what actually ran, the job ID if queued, counts of successful, failed and deliberately excluded frames, and the energy key, units and conditions of any ranking. For preparation, report what was previewed and what still requires the chosen host.
