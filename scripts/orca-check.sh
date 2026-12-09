#!/usr/bin/env sh
# Checks a new ORCA version against SayukiClus (Plan.md, phase O7, ORCA 7.0).
#
# It runs small, cheap ORCA calculations whose outputs carry each line the job
# model reads from ORCA (core/evidence.rs, core/diagnose.rs, core/thermo.rs): a
# normal and an error termination, an optimization that converges and one that
# runs out of cycles, an SCF that does not converge, a frequency table with its
# symmetry number, <S**2> of an open shell, a stability analysis of a stable
# wavefunction, of an unstable one that ORCA follows, and of one a restricted
# reference cannot follow, an unknown and a partial keyword, a parallel run,
# ORCA 7's MOIST solvation alone and beside SMD, and g-xTB and xTB through ORCA's
# xtb interface. g-xTB needs the g-xTB binary as otool_xtb or named by XTBEXE;
# with a regular xtb, ORCA 7.0.0 runs GFN2-xTB instead, which reads as failed.
# With --goat it adds GOAT with SURFF, a candidate sampling step for 1.1.
#
# Every calculation is HF-3c or a tight-binding method on water, ethanol, H2, or
# the allyl radical, so the whole run takes minutes on one node. What is checked,
# markers, tables, and error lines, does not depend on the method (AGENTS.md).
#
# Usage, on a node where ORCA runs, after loading it as site.toml's
# [programs.orca] load does:
#
#   sh orca-check.sh [--goat] [DIR]
#
# or under Slurm, for example:
#
#   sbatch --ntasks=2 --mem=4G --time=00:30:00 --wrap 'module load orca/7.0.0 && sh orca-check.sh'
#
# DIR defaults to ./orca-check. Use a fresh directory name for each run so that
# ORCA cannot read old restart files and the archive has only this run's logs.
# NPROCS (default 2) is the parallel case's process
# count. When `sayukiclus dev evidence` is available (SAYUKICLUS names the
# binary), each output is read as the job model would read it and summary.txt
# says whether the verdict is the one expected; without it, the outputs are only
# collected. Either way the outputs are packed into DIR.tar.gz.
#
# The outputs name your paths, user name, and host. Send DIR.tar.gz to the
# maintainer of SayukiClus, not to the repository: fixtures made from it keep
# only the lines a test needs, with placeholders (AGENTS.md).
set -eu

goat=0
dir=orca-check
for arg in "$@"; do
  case "$arg" in
    --goat) goat=1 ;;
    -h | --help)
      awk 'NR > 1 && /^#/ { sub(/^# ?/, ""); print; next } NR > 1 { exit }' "$0"
      exit 0
      ;;
    -*)
      echo "unknown option $arg; see --help" >&2
      exit 2
      ;;
    *) dir="$arg" ;;
  esac
done
nprocs="${NPROCS:-2}"

# ORCA must be started by its full path to run in parallel; SayukiClus resolves
# a bare `orca` the same way in run.sh.
orca="$(command -v orca 2>/dev/null || true)"
if [ -z "$orca" ]; then
  echo "orca is not on PATH; load it as site.toml's [programs.orca] load does" >&2
  exit 1
fi
case "$orca" in
  /*) ;;
  *) orca="$(cd "$(dirname "$orca")" && pwd)/$(basename "$orca")" ;;
esac

sayukiclus="${SAYUKICLUS:-sayukiclus}"
evidence=0
if "$sayukiclus" dev evidence --help >/dev/null 2>&1; then
  evidence=1
fi

mkdir -p "$(dirname "$dir")"
if ! mkdir "$dir"; then
  echo "cannot create a fresh output directory: $dir; choose a new DIR" >&2
  exit 1
fi
cd "$dir"
root="$(pwd)"
if [ -e "$root.tar.gz" ] || [ -L "$root.tar.gz" ]; then
  echo "archive already exists: $root.tar.gz; choose a new DIR" >&2
  rmdir "$root"
  exit 1
fi

water='O      0.000000    0.000000    0.117300
H      0.000000    0.757200   -0.469200
H      0.000000   -0.757200   -0.469200'

ethanol='C      1.187900   -0.382900    0.000000
C      0.000000    0.552600    0.000000
O     -1.186700   -0.247200    0.000000
H     -1.923700    0.385000    0.000000
H      2.098500    0.230600    0.000000
H      1.193800   -1.028600    0.881300
H      1.193800   -1.028600   -0.881300
H      0.038300    1.205900    0.883100
H      0.038300    1.205900   -0.883100'

# Stretched H2, the stability page's example of an unstable restricted solution.
h2='H      0.000000    0.000000    0.000000
H      0.000000    0.000000    1.400000'

allyl='C      0.000000    0.410000    0.000000
C      1.230000   -0.210000    0.000000
C     -1.230000   -0.210000    0.000000
H      0.000000    1.500000    0.000000
H      2.150000    0.360000    0.000000
H     -2.150000    0.360000    0.000000
H      1.270000   -1.290000    0.000000
H     -1.270000   -1.290000    0.000000'

# make_input NAME "KEYWORDS" BLOCKS CHARGE MULT GEOMETRY writes NAME/NAME.inp.
make_input() {
  mkdir -p "$1"
  {
    printf '! %s\n' "$2"
    [ -n "$3" ] && printf '%s\n' "$3"
    printf '* xyz %s %s\n%s\n*\n' "$4" "$5" "$6"
  } >"$1/$1.inp"
}

# summary.txt: what each case should read as, what SayukiClus read, whether the
# two agree, and the state the gate gave; NAME/evidence.txt has the reasons.
row() {
  printf '%-16s %-8s %-12s %-12s %-6s %s\n' "$1" "$2" "$3" "$4" "$5" "$6" >>summary.txt
}
: >summary.txt
row case task expected read match state

# Several cases deliberately fail inside ORCA. Record that exit status while
# keeping shell and filesystem failures fatal.
run_orca() (
  cd "$1"
  rc=0
  "$orca" "$1.inp" >"$1.out" 2>&1 || rc=$?
  echo "$rc" >exit_code
)

# run NAME TASK MULT EXPECTED: runs NAME/NAME.inp and reads its output.
run() {
  name="$1"
  echo "running $name"
  run_orca "$name"
  read_verdict=-
  state=-
  match=-
  if [ "$evidence" = 1 ]; then
    # The input is the structure the calculation was given, which a single
    # point keeps and an optimization's bond check starts from.
    "$sayukiclus" dev evidence "$name/$name.out" --program orca --task "$2" \
      --multiplicity "$3" --input "$name/$name.inp" >"$name/evidence.txt" 2>&1 || echo "could not read evidence for $name; see $name/evidence.txt" >&2
    read_verdict="$(sed -n 's/^verdict: \([a-z]*\).*/\1/p' "$name/evidence.txt")"
    state="$(sed -n 's/^state: \([a-z]*\).*/\1/p' "$name/evidence.txt")"
    if [ "$read_verdict" = "$4" ]; then match=yes; else match=NO; fi
  fi
  row "$name" "$2" "$4" "${read_verdict:--}" "$match" "${state:--}"
}

make_input sp "HF-3c" "" 0 1 "$water"
run sp sp 1 converged

make_input opt "HF-3c Opt" "" 0 1 "$ethanol"
run opt opt 1 converged

make_input opt-cycles "HF-3c Opt" "%geom MaxIter 2 end" 0 1 "$ethanol"
run opt-cycles opt 1 unconverged

make_input scf-cycles "HF-3c" "%scf MaxIter 3 end" 0 1 "$water"
run scf-cycles sp 1 unconverged

make_input optfreq "HF-3c Opt Freq" "" 0 1 "$water"
run optfreq optfreq 1 converged

# UHF on the allyl radical is spin contaminated: converged, then held by the
# <S**2> check.
make_input uhf "UHF HF-3c" "" 0 2 "$allyl"
run uhf sp 2 converged

make_input stability "UHF HF-3c" "%scf STABPerform true end" 0 2 "$allyl"
run stability sp 2 converged

# A restricted guess for stretched H2 converges to an unstable solution. ORCA
# 7.0.0 prints "The wavefunction in try  1/ 5 is unstable.", converges the
# broken-symmetry solution, and analyses that, which is stable: it did so in
# unstable too, whose STABRestartUHFifUnstable false changed nothing. Both are
# held by <S**2>, 0.60 for a singlet (tests/fixtures/orca7).
make_input unstable "UHF HF-3c" '%scf
  guess hcore
  STABPerform true
  STABRestartUHFifUnstable false
end' 0 1 "$h2"
run unstable sp 1 converged

make_input unstable-restart "UHF HF-3c" '%scf
  guess hcore
  STABPerform true
end' 0 1 "$h2"
run unstable-restart sp 1 converged

# A restricted reference for the same H2, with the restart off, cannot follow an
# instability into UHF. It looks for the words ORCA prints when the last analysis
# is still unstable, which no log has shown yet: converged either way, and held
# by the stability check if ORCA reports the instability last.
make_input unstable-rhf "RHF HF-3c" '%scf
  STABPerform true
  STABRestartUHFifUnstable false
end' 0 1 "$h2"
run unstable-rhf sp 1 converged

make_input unknown-keyword "HF-3c NOSUCHKEYWORD" "" 0 1 "$water"
run unknown-keyword sp 1 failed

# ORCA 7 no longer takes part of a keyword for the whole one.
make_input partial-keyword "HF-3c TIGHTSC" "" 0 1 "$water"
run partial-keyword sp 1 failed

make_input parallel "HF-3c" "%pal nprocs $nprocs end" 0 1 "$water"
run parallel sp 1 converged

make_input moist "HF-3c IEFPCM(water)" "" 0 1 "$water"
run moist sp 1 converged

# MOIST beside SMD in a %cpcm block, which ORCA 7 stops on and `check` refuses.
make_input moist-smd "HF-3c IEFPCM(water)" '%cpcm
  smd true
  SMDsolvent "water"
end' 0 1 "$water"
run moist-smd sp 1 failed

# ORCA's regular xtb ignores --gxtb and runs GFN2-xTB, which the job model fails.
gxtb_expected=failed
[ -n "${XTBEXE:-}" ] && gxtb_expected=converged
make_input gxtb "g-xTB" "" 0 1 "$water"
run gxtb sp 1 "$gxtb_expected"

make_input xtb2 "XTB2 Opt" "" 0 1 "$ethanol"
run xtb2 opt 1 converged

if [ "$goat" = 1 ]; then
  # GOAT writes its ensemble beside the output; the job model has no reader for
  # it yet, so it is collected without a verdict.
  make_input goat "GOAT SURFF" "%pal nprocs $nprocs end" 0 1 "$ethanol"
  echo "running goat"
  run_orca goat
  row goat - - - - -
fi

# The program's own version line, for the record.
grep -h -m1 'Program Version' sp/sp.out >version.txt 2>/dev/null || true

cd .. || exit 1
base="$(basename "$root")"
# Stage the archive on this filesystem. Publish it only after both find and tar
# succeed; all raw logs remain in the new directory if packaging fails.
list="$root/files.list"
archive="$root/archive.tmp"
trap 'rm -f "$list" "$archive"' EXIT
find "$base" -type f \( -name '*.inp' -o -name '*.out' -o -name '*.xyz' \
  -o -name '*.txt' -o -name 'exit_code' \) -print >"$list"
tar czf "$archive" -T "$list"
if [ -d "$base.tar.gz" ]; then
  echo "archive destination is a directory: $base.tar.gz" >&2
  exit 1
fi
mv -f "$archive" "$base.tar.gz"

cat "$root/summary.txt"
if [ "$evidence" = 0 ]; then
  echo "sayukiclus dev evidence was not found (set SAYUKICLUS); the outputs were collected without verdicts"
fi
echo "packed $(pwd)/$base.tar.gz; send it to the maintainer, not to the repository"
