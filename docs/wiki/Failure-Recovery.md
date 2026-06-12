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
array mode -> scheduler array -> run-worker per frame -> status files -> collect
pool mode  -> one scheduler job -> run-pool -> frame workers -> status files -> collect
```

Array mode is the default. Pool mode is usually better for long Gaussian or
ORCA stages on shared clusters where every new submission may wait in the
queue. In pool mode, one Slurm/PBS job requests the stage allocation and
SayukiClus starts only the configured number of frame workers inside that
allocation.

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

## Watching And Stopping Stuck Frames

Use `status` while the scheduler job is still active:

```bash
sayukiclus status
sayukiclus status gaussian-optfreq
```

The project overview includes the recorded job id and a best-effort queue
label. `running` and `pending` mean the scheduler still sees the job;
`not-in-queue` usually means the job finished or left scheduler history;
`query-unavailable` means the login node could not run the queue command. Use
`--no-query` for a purely local status read.

Running frames have a heartbeat file in their frame directory. If a backend is
oscillating, failing to converge, or otherwise stuck, stop only that frame:

```bash
sayukiclus stop gaussian-optfreq --frame 123
```

`stop` writes a cancellation marker rather than submitting or deleting a queue
job. A running worker checks the marker at a low shared-filesystem frequency,
defaulting to 30 seconds through `SAYUKICLUS_CANCEL_POLL_SECONDS`. A frame that
has not started yet is cancelled immediately when the pool reaches it.

Stopping a frame does not throw away successful frames and does not cancel the
whole pool allocation. After the scheduler job exits, run `collect`, then
`retry` only the cancelled or failed frames if they are still scientifically
worth recovering.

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
| run-root `scheduler.json` | Scheduler submit state, raw submit output, parsed job id, and collect summary. |

## Retrying Failed Frames

Retry only failed frames:

```bash
sayukiclus retry gaussian-optfreq
sayukiclus collect gaussian-optfreq
```

The retry path reuses the project stage definition and targets failed original
frame numbers. Successful frames do not need to be recomputed.

## Archiving Or Cleaning Frame Sandboxes

Failed frame directories often contain useful evidence: native input files,
backend logs, and scheduler worker state. Preview before moving or deleting
them:

```bash
sayukiclus archive gaussian-optfreq
sayukiclus clean gaussian-optfreq
```

`archive` moves selected frame sandboxes into an archive directory. `clean`
removes them. Both commands default to failed, cancelled, and lost frames, and
both require `--force` before changing the filesystem. Use `--missing-result`
when the status record is successful but the configured result file is gone.
Use `--ok --older-than N` only after collection when you intentionally want to
free disk from old successful frame directories.

## Common Causes

| Symptom | First check |
| --- | --- |
| Missing output ensemble | Did `collect` run after scheduler completion? |
| Many frames failed immediately | Missing executable, bad PATH, or broken template. |
| One frame fails repeatedly | Inspect that frame's `run.log` and native input. |
| One frame appears stuck | Use `status`, inspect `heartbeat.json` and `run.log`, then `stop STAGE --frame N`. |
| Energy missing | Backend output did not contain the expected energy pattern. |
| Geometry missing | Backend did not write the configured result XYZ. |
| Scheduler job ran but no frame status exists | Scheduler script or worker path is wrong. |

## What Not To Do

Avoid manually editing frame directories as the primary recovery strategy. Use
`status`, `retry`, `collect`, `archive`, and `clean` so manifests and
provenance remain consistent.

If a native input template is wrong, fix the template or task file, rerun a
small test, then retry the affected stage.
