# SayukiClus And Molclus Gap Notes

Updated: 2026-06-10.

This page compares public Molclus workflows with the current SayukiClus
implementation. SayukiClus does not depend on Molclus, BaneTask, BaneLib, or
private source code.

## Design Tradeoffs

SayukiClus is not trying to copy Molclus interactions verbatim. The goal is to
keep the production workflow ideas that are useful in computational chemistry:

- Keep the `traj.xyz -> isomers.xyz -> cluster.xyz` mental model.
- Keep staged work: sampling/prescreening -> DFT opt/freq -> high-level
  single points -> free-energy sorting.
- Keep failed-frame inspection, rerun, and merge workflows.
- Remove the need to memorize long command chains or organize jobs inside a
  program installation directory.
- Put detailed chemistry back into native CREST/xTB/Gaussian/ORCA templates,
  while SayukiClus handles project indexing, resources/schedulers, collection,
  thermochemistry combination, and reporting.

The recommended entry point is therefore `project init` to generate a project
directory and `stage` to inspect or execute stages. Lower-level `workflow`,
`run`, `thermo`, and `isostat` commands remain available for debugging,
scripting, and non-standard jobs.

## Overview

| Capability | Common Molclus workflow | Current SayukiClus status | Next step |
| --- | --- | --- | --- |
| Directory-independent use | Traditional workflows often follow Molclus directory conventions. | Implemented. Work files live under the current `.sayukiclus/` directory. | Keep this behavior. |
| Main loop | `traj.xyz -> isomers.xyz -> cluster.xyz`. | Implemented through `run -> isostat` or `workflow --source run`, and validated on `sayuki` with fake/xTB/ORCA/Gaussian jobs. | Keep this behavior. |
| Structure generation | `gentor` for conformers, `genmer` for clusters/multimers. | `generate gentor` exists with explicit torsions, simple auto torsion detection, first chemical rotor filtering including direct metal-ligand, biaryl, and aromatic-boundary guards, light element-pattern filters, and light duplicate filtering. `generate genmer` has a first rigid-fragment assembly MVP, one- or multi-fragment fixed-host placement, explicit-center/shell placement, host/guest nearest-distance and centroid-distance windows, host/guest discrete windows and selectors, host/guest centroid region centers, center-specific host/guest centroid region windows, first axis/plane region filters, first host/guest region occupancy requirements and rejection diagnostics with adaptive attempt hints, first partial output mode, fragment-pair nearest/centroid distance windows, first discrete pair multi-region windows, first fragment-type equivalence labels, first binding-site region labels, first acceptance quotas, and light distance/fragment/centroid/symmetry/shape fingerprint assembly deduplication. Current release scope is frozen at reproducible initial-seed generation. | Revisit full SMARTS/RDKit-level rotor perception and full graph-isomorphism deduplication only as future/optional work. |
| Per-frame external programs | Gaussian, ORCA, MOPAC, xTB, Open Babel, and others. | xTB, ORCA, Gaussian, MOPAC, Open Babel, ASE bridge, MAPLE CLI `sp`/`opt`/`freq`, and generic command exist; xTB/ORCA/Gaussian/ASE CPU smokes have passed on `sayuki`; MAPLE currently has fake-backend tests only. | Add real MAPLE/MLFF calculator validation and GPU setup notes; MAPLE TS/IRC/NEB/scan is not planned. |
| Sampling | Molclus can consume third-party sampled ensembles; CREST handles its own search. | `sample` can call CREST or ASE-MD and collect multi-frame XYZ output; CREST constraint passthrough plus generated `$fix`/`$constrain`/wall helpers exist; CREST and ASE-MD CPU smokes have passed through dopamine/server validation. | Add real MLFF sampling scripts and richer reports. |
| `isostat` / CREGEN-like post-processing | Deduplicate and sort by energy and structural differences. | Energy threshold, energy window, permutation-invariant RMSD, rotational constants, Boltzmann weights with mirror degeneracy, cumulative population screening, topology filtering, distance PCA, and explicit dihedral PCA/k-means reports exist. | Improve reports and recovery workflow docs. |
| Multi-stage refinement | Commonly semiempirical prescreening, DFT optimization/frequency/single point, then free-energy sorting. | Building blocks exist; the recommended standard chain is xTB/CREST prescreening -> Gaussian optfreq -> ORCA high-level SP -> `thermo combine` -> `isostat --energy-key G`, validated in the dopamine smoke. ORCA opt/freq is validated as a fallback; `project init` plus `stage run final` now make the standard cleanup chain a first-class entry point. | Keep improving real long-run documentation. |
| Free energy and thermochemistry | Often paired with Shermo or similar tools. | First ORCA/Gaussian RRHO/qRRHO write-back, concentration standard-state correction, Shermo-style independent scale controls, `thermo import`, `thermo combine`, `thermo ensemble`, and `source_frame` alignment exist; dopamine Gaussian frequency logs were compared against Shermo 2.6 and reduced to a lightweight regression test. Full Shermo parity and broader external validation are not replaced yet. | Keep the standard-route recipe smooth and expand validation cases. |
| Failure recovery | Users inspect failed jobs and rerun them. | `inspect --failed`, `run --frames`, `run --append`, and workflow passthrough exist. | Validate on real long runs. |
| Task records | Molclus has its own directory and intermediate-file conventions. | Each frame has `status.json`; run roots have `manifest.json`. | Validate records on long runs. |
| Installation | Molclus is distributed as a standalone program. | Linux prerelease binary and installer exist, and the no-Rust release smoke passed on `sayuki`. | Fold dev fixes into the next release. |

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

SayukiClus now has a first `generate gentor` prototype for torsion-scan
starting conformers. It supports explicit torsions and opt-in simple non-ring
rotatable-bond detection, plus optional chemical rotor filtering and light
distance-fingerprint duplicate filtering. Auto-detected torsions can also be
included or excluded by central-bond indices, selected central-bond atoms, or
light element patterns such as `C-N` and `C-*`. The first chemical mode skips
short central bonds, direct metal-ligand central bonds, direct biaryl bridges,
metal-bound donor-adjacent central bonds, acyl-hetero C(=O)-N/O/S bonds,
simple conjugated bridge bonds, and aromatic boundary bonds with mildly
stretched 5/6-membered ring geometries.
`generate genmer` now has a first rigid-fragment assembly MVP for
cluster/multimer starting structures, with optional `--dedup-thresh` light
distance-fingerprint assembly deduplication, one- or multi-fragment fixed-host
placement, explicit placement centers, shell placement, host/guest
nearest-distance bounds, host/guest discrete windows, host/guest selectors,
host/guest centroid region centers, center-specific host/guest centroid region
windows, first axis/plane region filters, first host/guest region and rejection diagnostics,
fragment-pair nearest-distance windows, fragment-pair centroid-distance
windows, first fragment-type equivalence labels, first symmetry-aware copy-pair signatures,
first binding-site region labels, and centroid-topology
assembly deduplication, plus first acceptance quotas for all/fragment/region
accepted-frame caps. Generator logic stays outside `run.rs`.

Planned:

- [x] First freeze inputs, outputs, and seed behavior in
  [generator-design.zh.md](generator-design.zh.md).
- [x] Implement explicit-torsion `generate gentor` as an independent module.
- [x] Add simple automatic rotatable-bond detection for `generate gentor`.
- [x] Add optional light distance-fingerprint duplicate filtering for
  generated seeds.
- [x] Add first chemical rotor mode for short, acyl-hetero, and simple
  conjugated central bonds.
- [x] Add first direct metal-ligand central-bond guard to chemical rotor mode.
- [x] Add first metal-bound donor-adjacent central-bond guard to chemical rotor
  mode.
- [x] Add first direct biaryl bridge guard to chemical rotor mode.
- [x] Add tolerant aromatic-boundary guards for mildly stretched 5/6-membered
  rings.
- [x] Add automatic torsion include/exclude filters for central bonds,
  central-bond atoms, and light element patterns.
- [ ] Future/optional: improve automatic rotor perception with complete
  SMARTS/RDKit-level aromatic edges, complex coordination semantics, and other
  chemically sensitive cases.
- [x] Implement a first `genmer`-like cluster assembler as an independent
  module.
- [x] Add first light distance-fingerprint duplicate assembly filtering for
  `genmer`.
- [x] Add first fixed-host, explicit-center, shell-radius, host/guest, and
  fragment-pair nearest/centroid distance-window rules for `genmer`.
- [x] Add first multi-fragment fixed-host support for `genmer`.
- [x] Add first host/guest discrete distance windows for `genmer`.
- [x] Add first discrete pair multi-region windows for `genmer`.
- [x] Add first host/guest selector controls for `genmer`.
- [x] Add first host/guest centroid-distance windows for `genmer`.
- [x] Add first explicit multi-center host/guest centroid region centers for
  `genmer`.
- [x] Add first center-specific host/guest centroid region windows for
  `genmer`.
- [x] Add first host/guest axis projection, axis-radius, and plane-side region
  filters for `genmer`.
- [x] Add first host/guest region diagnostics to `genmer` reports.
- [x] Add first pair/quota/dedup rejection diagnostics to `genmer` reports and errors.
- [x] Add first adaptive attempt hints to `genmer` reports and failed-attempt errors.
- [x] Add first centroid-topology dedup mode for `genmer`.
- [x] Add first fragment-type equivalence labels for `genmer` dedup modes.
- [x] Add first symmetry-aware copy-pair signature dedup mode for `genmer`.
- [x] Add first binding-site region labels for `genmer` symmetry and shape dedup.
- [x] Add first element-aware shape dedup mode for `genmer`.
- [x] Add first per-candidate region occupancy requirements for `genmer`.
- [x] Add first acceptance quotas for `genmer` accepted-frame balancing.
- [x] Add first partial output mode for strict `genmer` jobs.
- [x] Add optional full duplicate-audit TSV export for strict `genmer` jobs.
- [ ] Future/optional: add full graph-isomorphism filtering, richer
  binding-site equivalence, and advanced host/guest region expressions.

Current release scope is complete for `generate`: `gentor` and `genmer` are
reproducible initial-seed generators, not full conformer/packing engines.
Future SMARTS/RDKit and graph-isomorphism support may be revisited after the
main workflow, thermochemistry, backend, and release-validation tracks are
stable.

### 3. Shermo And Free Energy

Production Molclus workflows often need frequencies, thermal corrections,
entropy, Gibbs free energy, and Boltzmann populations. SayukiClus now has a
first ORCA/Gaussian RRHO/qRRHO write-back path, but it cannot fully replace
Shermo yet.

Planned:

- [x] Define the write-back format in
  [thermochemistry-interop.zh.md](thermochemistry-interop.zh.md).
- [x] Add built-in ORCA/Gaussian RRHO/qRRHO `G=` write-back through `sayukiclus thermo`.
- [x] Add external Shermo/script CSV/TSV import helper through `sayukiclus thermo import`.
- [x] Add a Shermo 2.6 numerical comparison using dopamine Gaussian frequency logs.
- [x] Reduce the dopamine Shermo 2.6 scale=1 comparison to a `ZPE/Gcorr/G/S` regression test.
- [x] Let `isostat` sort with the selected energy key.

### 4. Multi-Stage Production Templates

The command pieces can already be chained manually. The first named recipe is
implemented for xTB preoptimization, CREST sampling, ORCA DFT optimization,
ORCA high-level single points, ORCA frequency checks, and first ORCA/Gaussian
RRHO/qRRHO free-energy write-back. External CSV/TSV free-energy import now
exists through `thermo import`; Gaussian optfreq corrections plus ORCA
single-point energies can be combined through `thermo combine`.

Planned:

- [x] xTB prescreening recipe through `sayukiclus recipe write xtb-preopt`.
- [x] CREST sampling recipe through `sayukiclus recipe write crest-sample`.
- [x] ORCA DFT optimization recipe through `sayukiclus recipe write orca-opt`.
- [x] High-level ORCA single-point recipe through `sayukiclus recipe write orca-sp`.
- [x] ORCA frequency recipe through `sayukiclus recipe write orca-freq`.
- [x] Final free-energy recipe through `sayukiclus recipe write final-free-energy`.
- [x] Standard-route Gaussian opt/freq recipe through `sayukiclus recipe write gaussian-optfreq`.
- [x] Standard-route ORCA final SP recipe through `sayukiclus recipe write orca-final-sp`.
- [x] Standard-route final cleanup recipe through `sayukiclus recipe write standard-free-energy`.
- [x] First ORCA/Gaussian RRHO/qRRHO write-back through `sayukiclus thermo`.
- [x] External free-energy import helper through `sayukiclus thermo import`.
- [x] SP+thermal-correction combination helper through `sayukiclus thermo combine`.
- [x] Shermo 2.6 comparison case on dopamine Gaussian frequency logs.

### 5. Real Server Validation

Fake-backend tests cover the command loop. `sayuki` has passed release/fake/
xTB/CREST/ORCA/Gaussian/Shermo comparison smokes and an ASE CPU smoke; MAPLE
remains deferred until a suitable environment is available.

Planned:

- [x] No-Rust release binary install.
- [x] Fake backend smoke.
- [x] xTB smoke.
- [x] CREST smoke.
- [x] ASE smoke.

## Sources

- [Molclus FAQ](https://www.umsyar.com/730)
- [ResearchGate discussion](https://www.researchgate.net/post/How_to_get_the_center_structure_of_the_primary_cluster_of_a_few_conformers)
- [PMC article](https://pmc.ncbi.nlm.nih.gov/articles/PMC9482987/)
