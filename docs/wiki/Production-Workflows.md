# Production Workflows

This page describes the main SayukiClus workflow shapes and when to use them.
For exact command syntax, use the versioned CLI reference; the wiki focuses on
the logic of the stages.

Related pages: [Quick Start](Quick-Start), [Backends](Backends), [Isostat](Isostat).

## Choosing A Route

| Route | Use when |
| --- | --- |
| Quick CREST/xTB | You need a cheap prescreen or method-test ensemble. |
| Standard Gaussian/ORCA | You want Gaussian opt/freq corrections plus ORCA high-level single points. |
| ORCA-only | You prefer ORCA for both optimization/frequency and single-point stages. |
| Existing ensemble cleanup | You already have a multi-frame XYZ with energy labels. |
| Generated candidate route | You need `gentor` or `genmer` seeds before external optimization. |

## Quick CREST/xTB Prescreen

```bash
sayukiclus new --quick quick-job
cd quick-job
cp /path/to/molecule.gjf .
$EDITOR 00-crest-xtb.toml   # set [sample].input = "molecule.gjf"
sayukiclus check
sayukiclus plan crest-xtb
sayukiclus go crest-xtb
```

This route is useful before expensive DFT work. It produces:

```text
outputs/cluster.crest-pop5.xyz
```

The result is not a final free-energy answer. It is a reduced ensemble based on
the cheap model used by the quick route.

## Standard Gaussian/ORCA Route

The standard production route is:

```text
CREST/GFN2-xTB sampling
Gaussian Opt Freq
ORCA final single points
thermo combine
isostat --energy-key G
```

Commands:

```bash
sayukiclus new molecule-job
cd molecule-job
cp /path/to/molecule.gjf .
$EDITOR 00-crest-100c.toml   # set [sample].input = "molecule.gjf"
sayukiclus check
sayukiclus plan crest
sayukiclus go crest
sayukiclus submit gaussian-optfreq
sayukiclus collect gaussian-optfreq
sayukiclus submit orca-final-sp
sayukiclus collect orca-final-sp
sayukiclus final --dry-run
sayukiclus final
```

The final cleanup uses `G` labels from combined high-level single-point energy
and lower-level frequency correction. This is why `final --dry-run` is worth
checking before writing the final cluster.

## Scheduler Stages

Scheduler stages are asynchronous:

```text
array mode -> Slurm/PBS array -> run-worker per frame -> status files -> collect
pool mode  -> one Slurm/PBS job -> run-pool -> frame workers -> status files -> collect
```

The generated scheduler script should not contain backend chemistry logic. It
only prepares queue execution and calls either `sayukiclus run-worker` in
array mode or `sayukiclus run-pool` in pool mode; backend adapters still create
inputs, run external programs, and parse outputs.

Use array mode when your site likes array jobs and can schedule them quickly.
Use pool mode when a whole stage should be one scheduler submission. Pool mode
requests one allocation, starts at most the configured number of frame workers,
and lets Slurm/PBS provide actual core isolation through its normal allocation
mechanism.

For long stages:

```bash
sayukiclus submit gaussian-optfreq
# wait for queue jobs
sayukiclus collect gaussian-optfreq
sayukiclus status gaussian-optfreq
```

If a running frame is stuck:

```bash
sayukiclus stop gaussian-optfreq --frame 123
```

The command writes a cancellation marker for that frame. It does not cancel the
whole scheduler allocation and does not submit a replacement job.

If some frames failed:

```bash
sayukiclus retry gaussian-optfreq
sayukiclus collect gaussian-optfreq
```

## Existing Ensemble Cleanup

If another program already produced a multi-frame XYZ with energy labels, use
`isostat` directly or through a task file:

```bash
sayukiclus isostat \
  -i isomers.xyz \
  -o cluster.xyz \
  --energy-key E \
  --report isostat.txt
```

Use `--energy-key G` only when the input really has comparable free-energy
labels.

## Generated Candidate Route

Use [Candidate Generation](Candidate-Generation) when the starting ensemble
does not exist yet:

```text
generate gentor/genmer -> traj.xyz -> run/sample/workflow -> isostat
```

Generators do not optimize or rank structures. They create reproducible seeds
for later chemistry.
