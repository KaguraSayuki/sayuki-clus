# SayukiClus And Molclus Gap Notes

Updated: 2026-06-08.

This page compares public Molclus workflows with the current SayukiClus
implementation. SayukiClus does not depend on Molclus, BaneTask, BaneLib, or
private source code.

## Overview

| Capability | Common Molclus workflow | Current SayukiClus status | Next step |
| --- | --- | --- | --- |
| Directory-independent use | Traditional workflows often follow Molclus directory conventions. | Implemented. Work files live under the current `.sayukiclus/` directory. | Keep this behavior. |
| Main loop | `traj.xyz -> isomers.xyz -> cluster.xyz`. | Implemented through `run -> isostat` or `workflow --source run`. | Validate on servers. |
| Structure generation | `gentor` for conformers, `genmer` for clusters/multimers. | Not implemented. Use external CREST, ASE-MD, or user tools for now. | Design independent generator modules first. |
| Per-frame external programs | Gaussian, ORCA, MOPAC, xTB, Open Babel, and others. | xTB, ORCA, Gaussian, MOPAC, Open Babel, ASE bridge, and generic command exist. | Real server validation. |
| Sampling | Molclus can consume third-party sampled ensembles; CREST handles its own search. | `sample` can call CREST or ASE-MD and collect multi-frame XYZ output; `recipe write crest-sample` covers the named CREST sampling stage. | Real CREST/ASE validation. |
| `isostat` / CREGEN-like post-processing | Deduplicate and sort by energy and structural differences. | Energy threshold, energy window, RMSD, rotational constants, Boltzmann, topology filtering, and PCA reports exist. | Improve reports and recovery workflow docs. |
| Multi-stage refinement | Commonly semiempirical prescreening, DFT optimization/frequency/single point, then free-energy sorting. | Building blocks exist; `recipe write xtb-preopt` covers xTB prescreening, `recipe write crest-sample` covers CREST sampling, `recipe write orca-opt` covers ORCA DFT optimization, `recipe write orca-sp` covers high-level ORCA single points, `recipe write orca-freq` covers ORCA frequency checks, and `recipe write final-free-energy` covers ORCA RRHO/qRRHO `G=` write-back plus final sorting. Built-in thermo can also parse Gaussian frequency logs when configured. | Validate the full chain with real tools. |
| Free energy and thermochemistry | Often paired with Shermo or similar tools. | First ORCA/Gaussian RRHO/qRRHO write-back exists through `thermo`; full Shermo parity, more specialized standard-state variants, and ensemble behavior are not replaced yet. | Validate against real ORCA/Gaussian/Shermo cases. |
| Failure recovery | Users inspect failed jobs and rerun them. | `inspect --failed`, `run --frames`, `run --append`, and workflow passthrough exist. | Validate on real long runs. |
| Task records | Molclus has its own directory and intermediate-file conventions. | Each frame has `status.json`; run roots have `manifest.json`. | Validate records on long runs. |
| Installation | Molclus is distributed as a standalone program. | Linux prerelease binary and installer exist. | Validate release on no-Rust servers. |

## Near-Parity Areas

- [x] Default file names follow `traj.xyz`, `isomers.xyz`, and `cluster.xyz`.
- [x] Inputs do not need to live inside the program installation directory.
- [x] `isostat` covers the core deduplication, sorting, and Boltzmann summary.
- [x] Backend adapters are split from the generic scheduler.
- [x] Gaussian post-HF and TDDFT use cases can be handled with route sections
  and `--energy-regex`.
- [x] ASE bridge support leaves room for MLFF optimization or sampling.

## Main Gaps

### 1. Failed-Frame Recovery

`inspect --failed` can find failed frames, and `run --frames` can rerun only
those original 1-based frame numbers. `--append` preserves existing
`isomers.xyz` frames and appends newly recovered successful results.

Implemented:

- [x] `sayukiclus run --frames 1,5,9-12`
- [x] `sayukiclus run --append`
- [x] `workflow --source run` passes `--frames` and `--append`
- [x] Documentation for `inspect --failed -> run --frames ... --append --resume`

### 2. `gentor` / `genmer` Generators

SayukiClus does not currently generate torsion-scan conformers or
cluster/multimer starting structures. These should not be folded into
`run.rs`.

Planned:

- [x] First freeze inputs, outputs, and seed behavior in
  [generator-design.zh.md](generator-design.zh.md).
- [ ] Implement a `gentor`-like torsion generator as an independent module.
- [ ] Implement a `genmer`-like cluster assembler as an independent module.

### 3. Shermo And Free Energy

Production Molclus workflows often need frequencies, thermal corrections,
entropy, Gibbs free energy, and Boltzmann populations. SayukiClus now has a
first ORCA/Gaussian RRHO/qRRHO write-back path, but it cannot fully replace
Shermo yet.

Planned:

- [x] Define the write-back format in
  [thermochemistry-interop.zh.md](thermochemistry-interop.zh.md).
- [x] Add built-in ORCA/Gaussian RRHO/qRRHO `G=` write-back through `sayukiclus thermo`.
- [ ] Add external Shermo/script import helpers and validated comparison cases.
- [x] Let `isostat` sort with the selected energy key.

### 4. Multi-Stage Production Templates

The command pieces can already be chained manually. The first named recipe is
implemented for xTB preoptimization, CREST sampling, ORCA DFT optimization,
ORCA high-level single points, ORCA frequency checks, and first ORCA/Gaussian
RRHO/qRRHO free-energy write-back. Full Shermo parity and broader import
helpers are still not complete.

Planned:

- [x] xTB prescreening recipe through `sayukiclus recipe write xtb-preopt`.
- [x] CREST sampling recipe through `sayukiclus recipe write crest-sample`.
- [x] ORCA DFT optimization recipe through `sayukiclus recipe write orca-opt`.
- [x] High-level ORCA single-point recipe through `sayukiclus recipe write orca-sp`.
- [x] ORCA frequency recipe through `sayukiclus recipe write orca-freq`.
- [x] Final free-energy recipe through `sayukiclus recipe write final-free-energy`.
- [x] First ORCA/Gaussian RRHO/qRRHO write-back through `sayukiclus thermo`.
- [ ] External free-energy import helper or validated Shermo/script comparison.

### 5. Real Server Validation

Fake-backend tests cover the command loop, but real production validation is
still pending.

Planned:

- [ ] No-Rust release binary install.
- [ ] Fake backend smoke.
- [ ] xTB smoke.
- [ ] CREST smoke.
- [ ] ASE smoke.

## Sources

- [Molclus FAQ](https://www.umsyar.com/730)
- [ResearchGate discussion](https://www.researchgate.net/post/How_to_get_the_center_structure_of_the_primary_cluster_of_a_few_conformers)
- [PMC article](https://pmc.ncbi.nlm.nih.gov/articles/PMC9482987/)
