# ORCA 7.0.0 reference logs

Run the offline integration test with `cargo test --locked --test orca7_reference`.
It reads each output with `sayukiclus dev evidence`, the job model's own readers,
and needs no ORCA.

ORCA 7.0.0 (`Program Version 7.0.0 - RELEASE -`) ran `scripts/orca-check.sh` on
a Linux cluster node, with the xtb 6.8.0 that the site installed as `otool_xtb`
and no `XTBEXE`, twice: the second run added `unstable` and `unstable-restart`,
and its other fourteen outputs trimmed to the same files as the first. Each
`NAME.inp` is the input the script wrote, unchanged. Each `NAME.out` keeps only the lines the readers look for, in their original order and
spacing: the version line, every geometry under `CARTESIAN COORDINATES
(ANGSTROEM)`, SCF and optimization verdicts, final energies, the frequency table
and symmetry number, `<S**2>`, the stability verdicts, ORCA's thermochemistry
summary (`optfreq`), the input-error box, `[file ...]: Error` lines, xtb's
unknown-option warning, and the termination lines. The working directory, host
name, user name, and process ID are gone with the lines that held them.
`expected.csv` holds what each one reads as. `goat.out` contains the final table, ensemble announcement and termination from an ORCA 7.0.0 GOAT/SURFF run on ethanol. `tests/v11_selection.rs` pairs this excerpt with synthetic tetrahedral coordinates to exercise the sampling gate.

| Case | Calculation | Reads as |
| --- | --- | --- |
| `sp`, `parallel` | HF-3c water; `parallel` with `%pal nprocs 2` | converged |
| `opt` | HF-3c ethanol optimization | converged |
| `opt-cycles` | the same with `%geom MaxIter 2 end` | unconverged, out of cycles |
| `scf-cycles` | HF-3c water with `%scf MaxIter 3 end` | unconverged, SCF |
| `optfreq` | HF-3c water `Opt Freq` | converged, symmetry number 2 |
| `uhf` | UHF HF-3c allyl radical | converged, then held: `<S**2>` 0.9965 |
| `stability` | the same with `STABPerform` | stable, held by `<S**2>` as above |
| `unstable`, `unstable-restart` | UHF HF-3c H2 at 1.4 Å from `guess hcore`, `STABPerform`; `unstable` with `STABRestartUHFifUnstable false` | unstable, followed, then stable; held: `<S**2>` 0.5997 for a singlet |
| `unknown-keyword`, `partial-keyword` | `NOSUCHKEYWORD`; `TIGHTSC` | failed, ! line |
| `moist` | `IEFPCM(water)`, ORCA 7's MOIST | converged |
| `moist-smd` | MOIST beside SMD in `%cpcm` | failed: ORCA stops with status 55 |
| `gxtb` | `! g-xTB` | failed: xtb ignored `--gxtb` and ran GFN2-xTB |
| `xtb2` | `XTB2 Opt` of ethanol | converged |

What the logs showed, against the readers written for ORCA 6.1.1:

- Every ORCA 6.1.1 marker is printed unchanged: the termination lines, `THE
  OPTIMIZATION HAS CONVERGED`, the out-of-cycles sentence, `SCF CONVERGED AFTER`
  and `SCF NOT CONVERGED`, `FINAL SINGLE POINT ENERGY`, the frequency table,
  `Symmetry Number:`, `<S**2>`, and the input-error box.
- The stability verdict reads `The lowest eigenvalue of the stability matrix of
  2.234e-01 indicates that the wavefunction is stable`, not the `Stability
  Analysis indicates ...` wording issue #33 quoted, which the reader had used.
- MOIST beside SMD stops with `[file ...]: Error (ORCA/MOIST): SMD is not
  available with moist` and no `ORCA finished by error termination` line.
- `! g-xTB` calls `otool_xtb ... --gxtb`; a regular xtb warns `Unknown option
  '--gxtb' provided`, computes GFN2-xTB, and ORCA ends normally with that energy.
  The manual says g-xTB needs its own binary, as `otool_xtb` or named by `XTBEXE`.
- The thermochemistry agrees with ORCA's own: ZPE 0.02363732 Eh against
  SayukiClus's 0.02363731, and G−E(el) 0.00595547 Eh against 0.00595562.
- ORCA 7.0.0 refuses `TIGHTSC`, a part of `TIGHTSCF`; its change log lists a fix
  of "erroneous partial matches of simple input keywords".
- An instability reads `Lowest Eigenvalue of the stability matrix:
  -0.168739640061` and `* The wavefunction in try  1/ 5 is unstable.     *`.
  ORCA then displaces the orbitals, converges the SCF again, and analyses the new
  solution, which it found stable (lowest eigenvalue 2.755e-01). It did so in
  `unstable` too, whose `STABRestartUHFifUnstable false` changed nothing: the two
  trimmed outputs are the same. Both are held all the same, by the broken-symmetry
  singlet's `<S**2>`.

A log whose last try is still unstable has not been seen: the reader holds a
structure on the try line or a negative lowest eigenvalue, and `orca-check.sh`
now has an `unstable-rhf` case, a restricted reference with the restart off, for
the next run.
