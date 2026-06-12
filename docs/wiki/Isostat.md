# Isostat

`isostat` is the CREGEN-like ensemble cleanup step. It reads a labeled
multi-frame XYZ, filters and clusters structures, ranks representatives, and
writes a smaller output ensemble.

Related pages: [Candidate Generation](Candidate-Generation), [Production Workflows](Production-Workflows),
[Failure Recovery](Failure-Recovery).

## What `isostat` Does Not Do

`isostat` does not optimize structures and does not compute energies. It trusts
the labels already present in the input XYZ. If the input has bad energies,
wrong `G` labels, or incomparable methods, `isostat` cannot repair that.

## Design Goal

The design goal is traceable reduction. A large ensemble should become a
ranked, filtered ensemble without losing the explanation of why frames were
kept, merged, or removed.

The central rule is energy plus geometry:

- Energy alone would merge unrelated conformers that happen to have similar
  energies.
- Geometry alone would keep redundant high-energy structures.
- SayukiClus sorts by energy and merges frames only when both tests pass.

## Default Algorithm

1. Read all frames and resolve the energy key.
2. Sort frames by energy.
3. Optionally remove frames outside `--energy-window`.
4. Optionally remove frames with a different inferred topology.
5. Build sorted interatomic-distance fingerprints.
6. Merge a frame into an existing cluster only when the energy and geometry
   thresholds both match.
7. Optionally require RMSD or rotational-constant similarity.
8. Compute Boltzmann weights.
9. Optionally filter low-population clusters or keep only `--top N`.
10. Optionally write PCA or dihedral-family diagnostics.

The representative of a cluster is the lowest-energy member encountered for
that cluster after sorting.

## Choosing The Energy Key

Early stages often use electronic energy:

```bash
sayukiclus isostat \
  -i isomers.xtb.xyz \
  -o cluster.xtb.xyz \
  --energy-key E \
  --report isostat.xtb.txt
```

Free-energy stages should use `G` only after thermochemistry labels exist:

```bash
sayukiclus isostat \
  -i outputs/isomers.final-free-energy.xyz \
  -o outputs/cluster.final-free-energy.xyz \
  --energy-key G \
  --report outputs/isostat.final-free-energy.txt
```

The report lists selected and observed energy keys. Use it to confirm that the
intended key was present and used.

## Geometry Tests

The default structural test is a sorted distance fingerprint. It is fast,
translation/rotation invariant, and useful for first-pass duplicate detection.
It is not full graph isomorphism.

Add stricter checks when needed:

| Option | Use when |
| --- | --- |
| `--rmsd-thresh` | Mirror-image or close-fingerprint cases should be separated. |
| `--rot-thresh` | CREGEN-like rotational filtering is desired. |
| `--topology-check filter` | Failed optimizations may dissociate or rearrange bonds. |
| `--subrmsd-atoms` | Only part of a constrained or surface-bound system should define duplicate geometry. |

If too many structures merge, lower `--geom-thresh` or add RMSD. If too few
merge, loosen geometry first, then check whether the energy threshold is
splitting structurally similar frames.

## Boltzmann And PCA Diagnostics

Boltzmann filtering is meaningful only when the energy model is reliable enough
for population interpretation. Use it cautiously during cheap prescreening and
more confidently after final free-energy labels are available.

PCA, dihedral PCA, and k-means labels are report diagnostics. They describe
ensemble diversity and torsional families; they do not replace the clustering
criteria.

## Reading The Report

An `isostat` report records:

- input and output paths;
- frame counts and filter counts;
- selected and observed energy keys;
- thresholds and topology mode;
- representative source frames;
- member frames and member energies;
- Boltzmann weights;
- optional PCA or dihedral labels;
- thermochemistry metadata when present.

For final workflows, the report is the audit trail showing that the final
cluster was ranked by combined free-energy labels rather than lower-level
electronic energies.
