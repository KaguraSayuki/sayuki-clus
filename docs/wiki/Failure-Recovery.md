# Failure Recovery

SayukiClus keeps frame execution independent so failed structures can be
inspected and retried without throwing away successful work.

Related pages: [Core Concepts](Core-Concepts), [Production Workflows](Production-Workflows),
[Backends](Backends).

## Before Running

Use preflight and dry runs:

```bash
sayukiclus check
sayukiclus plan <stage>
```

Check the generated native inputs and planned commands before submitting a
large job. A failed dry run is much cheaper than a failed scheduler allocation.

## Scheduler Lifecycle

Scheduler stages are asynchronous:

```text
submit -> scheduler array -> run-worker per frame -> status files -> collect
```

Submit the stage:

```bash
sayukiclus submit gaussian-optfreq
```

After the queue jobs finish, collect:

```bash
sayukiclus collect gaussian-optfreq
sayukiclus status gaussian-optfreq
```

`collect` reads per-frame status and writes the stage output ensemble. It does
not submit new queue jobs by itself.

## Inspecting Failures

If a stage reports failed frames:

```bash
sayukiclus status gaussian-optfreq
```

Inspect the frame work directory:

```text
.sayukiclus/.../frame_000123/
```

Useful files usually include:

| File | Use |
| --- | --- |
| `input.xyz` | The geometry given to the backend. |
| `run.log` | Backend stdout/stderr or captured command output. |
| generated `.gjf`, `.inp`, `.mop`, or similar | Native backend input. |
| `status.json` | SayukiClus frame status record. |

## Retrying Failed Frames

Retry only failed frames:

```bash
sayukiclus retry gaussian-optfreq
sayukiclus collect gaussian-optfreq
```

The retry path reuses the project stage definition and targets failed original
frame numbers. Successful frames do not need to be recomputed.

## Common Causes

| Symptom | First check |
| --- | --- |
| Missing output ensemble | Did `collect` run after scheduler completion? |
| Many frames failed immediately | Missing executable, bad PATH, or broken template. |
| One frame fails repeatedly | Inspect that frame's `run.log` and native input. |
| Energy missing | Backend output did not contain the expected energy pattern. |
| Geometry missing | Backend did not write the configured result XYZ. |
| Scheduler job ran but no frame status exists | Scheduler script or worker path is wrong. |

## What Not To Do

Avoid manually editing frame directories as the primary recovery strategy. Use
`status`, `retry`, and `collect` so manifests and provenance remain consistent.

If a native input template is wrong, fix the template or task file, rerun a
small test, then retry the affected stage.
