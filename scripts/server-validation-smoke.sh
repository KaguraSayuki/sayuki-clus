#!/usr/bin/env sh
set -eu

bin_input="${SAYUKICLUS_BIN:-sayukiclus}"

case "$bin_input" in
  */*)
    if [ ! -x "$bin_input" ]; then
      echo "sayukiclus binary not found: $bin_input" >&2
      exit 1
    fi
    case "$bin_input" in
      /*)
        bin="$bin_input"
        ;;
      *)
        bin_dir="$(dirname "$bin_input")"
        bin_base="$(basename "$bin_input")"
        bin="$(cd "$bin_dir" && pwd)/$bin_base"
        ;;
    esac
    ;;
  *)
    if command -v "$bin_input" >/dev/null 2>&1; then
      bin="$(command -v "$bin_input")"
    else
      echo "sayukiclus binary not found: $bin_input" >&2
      exit 1
    fi
    ;;
esac

cleanup=1
if [ -n "${SAYUKICLUS_VALIDATION_ROOT:-}" ]; then
  root="$SAYUKICLUS_VALIDATION_ROOT"
  mkdir -p "$root"
  cleanup=0
else
  root="$(mktemp -d "${TMPDIR:-/tmp}/sayukiclus-server-validation.XXXXXX")"
fi

if [ "${SAYUKICLUS_KEEP_VALIDATION:-0}" = "1" ]; then
  cleanup=0
fi

cleanup_root() {
  if [ "$cleanup" -eq 1 ]; then
    rm -rf "$root"
  fi
}
trap cleanup_root EXIT

say() {
  printf '%s\n' "==> $*"
}

assert_file() {
  if [ ! -s "$1" ]; then
    echo "expected non-empty file: $1" >&2
    exit 1
  fi
}

write_traj() {
  cat >"$1" <<'EOF'
2
frame1
H 0 0 0
H 0 0 0.74
2
frame2
H 0 0 0
H 0 0 0.76
2
frame3
H 0 0 0
H 0 0 0.78
EOF
}

say "binary checks"
"$bin" --version
"$bin" --help >/dev/null

say "config-first fake workflow"
case_dir="$root/config-first"
mkdir -p "$case_dir"
cd "$case_dir"
write_traj traj.xyz
cat >sayuki.toml <<'EOF'
[workflow]
source = "run"
output = "cluster.xyz"
isomers_output = "isomers.xyz"
report = "workflow-report.txt"

[run]
input = "traj.xyz"
output = "isomers.xyz"
workdir = ".sayukiclus/config-run"
command = "cp input.xyz result.xyz && echo E=-1.0"
result_xyz = "result.xyz"
energy_regex = "E=([-+0-9.]+)"
jobs = 1

[isostat]
mode = "cregen"
EOF
"$bin" dev workflow --config sayuki.toml --dry-run >/dev/null
"$bin" dev workflow --config sayuki.toml -q
assert_file isomers.xyz
assert_file cluster.xyz
assert_file workflow-report.txt
"$bin" dev inspect .sayukiclus/config-run >/dev/null

say "failed-frame recovery"
case_dir="$root/recovery"
mkdir -p "$case_dir"
cd "$case_dir"
write_traj traj.xyz
"$bin" dev run \
  -i traj.xyz \
  -o recovery-isomers.xyz \
  --workdir .sayukiclus/recovery \
  --command "cp input.xyz result.xyz && echo E=-{index}.0" \
  --result-xyz result.xyz \
  --energy-regex 'E=([-+0-9.]+)' \
  --first 1 \
  -q
assert_file recovery-isomers.xyz
if "$bin" dev run \
  -i traj.xyz \
  -o recovery-isomers.xyz \
  --workdir .sayukiclus/recovery \
  --command "exit 7" \
  --result-xyz result.xyz \
  --energy-regex 'E=([-+0-9.]+)' \
  --frames 2 \
  --resume \
  -q \
  >expected-failure.stdout 2>expected-failure.stderr
then
  echo "expected frame 2 failure did not occur" >&2
  exit 1
fi
"$bin" dev inspect .sayukiclus/recovery --failed >failed.txt
grep -q "failed" failed.txt
"$bin" dev run \
  -i traj.xyz \
  -o recovery-isomers.xyz \
  --workdir .sayukiclus/recovery \
  --command "cp input.xyz result.xyz && echo E=-{index}.0" \
  --result-xyz result.xyz \
  --energy-regex 'E=([-+0-9.]+)' \
  --frames 2-3 \
  --append \
  --resume \
  -q
assert_file recovery-isomers.xyz
"$bin" isostat -i recovery-isomers.xyz -o recovery-cluster.xyz -q
assert_file recovery-cluster.xyz

say "Slurm/PBS prepare, worker, and collect without submitting"
for scheduler in slurm pbs; do
  case_dir="$root/scheduler-$scheduler"
  mkdir -p "$case_dir"
  cd "$case_dir"
  write_traj traj.xyz
  case "$scheduler" in
    slurm)
      submit_script="submit.slurm"
      ;;
    pbs)
      submit_script="submit.pbs"
      ;;
  esac
  "$bin" dev run \
    -i traj.xyz \
    -o scheduler-isomers.xyz \
    --workdir ".sayukiclus/$scheduler" \
    --command "cp input.xyz result.xyz && echo E=-2.0" \
    --result-xyz result.xyz \
    --energy-regex 'E=([-+0-9.]+)' \
    --scheduler "$scheduler" \
    --scheduler-array-throttle 2 \
    --scheduler-bin "$bin" \
    -q
  assert_file ".sayukiclus/$scheduler/$submit_script"
  worker_count=0
  for frame_dir in ".sayukiclus/$scheduler"/frame_*; do
    if [ ! -d "$frame_dir" ]; then
      continue
    fi
    worker_count=$((worker_count + 1))
    "$bin" dev run-worker --frame-dir "$frame_dir" >/dev/null
  done
  if [ "$worker_count" -eq 0 ]; then
    echo "no scheduler frame directories were prepared for $scheduler" >&2
    exit 1
  fi
  "$bin" dev run \
    -i traj.xyz \
    -o scheduler-isomers.xyz \
    --workdir ".sayukiclus/$scheduler" \
    --command "cp input.xyz result.xyz && echo E=-2.0" \
    --result-xyz result.xyz \
    --energy-regex 'E=([-+0-9.]+)' \
    --scheduler "$scheduler" \
    --scheduler-collect \
    -q
  assert_file scheduler-isomers.xyz
  "$bin" isostat -i scheduler-isomers.xyz -o scheduler-cluster.xyz -q
  assert_file scheduler-cluster.xyz
done

say "server validation smoke passed"
if [ "$cleanup" -eq 0 ]; then
  echo "Validation work root: $root"
fi
