# SayukiClus 1.0.0-rc.1 reference data

Run the offline integration tests with `cargo test --locked --test rc1_reference`.
The input structures come from the public usability materials. The Gaussian
fixtures retain only the frequency calculation's relevant lines. The test suite
does not require a scheduler or any external chemistry programs.

## CREST CREGEN

CREST 3.0.2 sampled dopamine, 4-fluorophenethylamine and phenol using GFN-FF
in the gas phase. Each input is the resulting `crest_rotamers.xyz` with
the original Hartree-formatted comments. CREGEN used the matching
`crest_best.xyz` as its reference structure:

```sh
crest seed.xyz --cregen ensemble.xyz --ewin 6.0 --ethr 0.05 --rthr 0.125 --bthr 0.01 -T 2
sayukiclus isostat --mode cregen --energy-key E --energy-window 6.0 \
  --energy-thresh 0.05 --rmsd-thresh 0.125 --rot-thresh 0.01 \
  -i ensemble.xyz -o isostat.xyz --report isostat.txt
```

| Molecule | Input rotamers | CREGEN conformers | SayukiClus clusters |
| --- | ---: | ---: | ---: |
| Dopamine | 152 | 40 | 50 |
| 4-Fluorophenethylamine | 48 | 8 | 8 |
| Phenol | 2 | 1 | 1 |

The lowest electronic energy agrees for all three ensembles. For dopamine,
CREGEN reports 152 unique points after duplicate removal and groups those into
40 conformers in a separate rotamer pass. SayukiClus reports 50 clusters from
its duplicate comparisons, which use permutation-invariant RMSD and an unscaled
relative rotational-constant threshold. The CREGEN implementation uses an
anisotropy-scaled threshold and a distinct pass for grouping rotamers. The
comparison does not assign the ten additional SayukiClus representatives to
individual matching rules. The test records both counts and checks the minimum
energy and energy ordering on the SayukiClus side. The original CREGEN energy
lists retain each reference conformer's relative electronic energy.
[CREGEN 3.0.2 implementation](https://github.com/crest-lab/crest/blob/v3.0.2/src/cregen.f90#L1352-L1471)

## Shermo thermochemistry

Gaussian 16 C.02 produced the HF/3-21G optimization and frequency outputs on
Slurm. The five excerpts are one phenol frame and four
4-fluorophenethylamine frames. The paired XYZ files contain the optimized
coordinates used for the SayukiClus runs.

Shermo 2.6 used 298.15 K and 1 atm, Grimme entropy interpolation
(`ilowfreq=2`, `intpvib=100` cm⁻¹), the masses in Gaussian's output
(`defmass=3`), all scale factors equal to one and `PGlabel=C1` to force
rotational symmetry number 1 for this comparison. The test runs
`sayukiclus thermo gaussian --thermo-model qrrho --qrrho-cutoff 100 --symmetry 1`
at the matching temperature and pressure. The CSV references retain the printed
precision of Shermo. Energies are in Hartree and entropy is in J mol⁻¹ K⁻¹.
The test requires each energy difference and the entropy difference expressed
as `T × |ΔS|` to be below 0.01 kcal/mol.
