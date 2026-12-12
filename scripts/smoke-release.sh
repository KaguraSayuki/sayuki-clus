#!/usr/bin/env sh
set -eu

bin="${SAYUKICLUS_BIN:-sayukiclus}"

if ! command -v "$bin" >/dev/null 2>&1 && [ ! -x "$bin" ]; then
  echo "sayukiclus binary not found: $bin" >&2
  exit 1
fi

tmp="$(mktemp -d "${TMPDIR:-/tmp}/sayukiclus-smoke.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT

"$bin" --version
"$bin" --help >/dev/null

# Released binaries carry the pages' two wasm modules (scripts/build-wasm.sh);
# the release workflow sets SAYUKICLUS_REQUIRE_WASM=1 so one built without them
# fails, and checks that the binary writes the workbench page it publishes.
if [ "${SAYUKICLUS_REQUIRE_WASM:-0}" = 1 ]; then
  "$bin" dev build-info >"$tmp/build-info.txt"
  for module in report workbench; do
    grep -q "^$module module: [0-9]" "$tmp/build-info.txt" || {
      echo "this build has no $module module" >&2
      exit 1
    }
  done
  "$bin" dev workbench -o "$tmp/workbench.html" >/dev/null
  grep -q 'sayukiWasm' "$tmp/workbench.html" || {
    echo "workbench.html has no module loader" >&2
    exit 1
  }
fi

cat >"$tmp/isomers.xyz" <<'EOF'
2
E=-1.000000
H 0 0 0
H 0 0 1.00
2
E=-0.999999
H 0 0 0
H 0 0 1.02
EOF

"$bin" isostat \
  -i "$tmp/isomers.xyz" \
  -o "$tmp/cluster.xyz" \
  --pca \
  --pccap 1 \
  --report "$tmp/isostat-report.txt" \
  -q

test -s "$tmp/cluster.xyz"
grep -q '^\[pca\]' "$tmp/isostat-report.txt"

"$bin" isostat \
  -i "$tmp/isomers.xyz" \
  -o "$tmp/cluster-outputs.xyz" \
  --json "$tmp/isostat.json" \
  --tsv "$tmp/isostat.tsv" \
  --html "$tmp/isostat.html" \
  --sweep-output "$tmp/isostat-sweep.tsv" \
  --extract-clusters 1 \
  --extract-output "$tmp/isostat-members.xyz" \
  -q

grep -q '"schema_version": 1' "$tmp/isostat.json"
grep -q '^cluster' "$tmp/isostat.tsv"
grep -q "default-src 'none'" "$tmp/isostat.html"
grep -q '^energy_kcal_mol' "$tmp/isostat-sweep.tsv"
test -s "$tmp/isostat-members.xyz"

cat >"$tmp/traj.xyz" <<'EOF'
1
E=-1.000000
H 0 0 0
EOF

# The Windows build is for files on a PC; external programs run on the Linux
# cluster, so on Windows only the local commands are checked. Commands that run
# programs would fail there for two reasons. Windows runs them through cmd, where
# these POSIX fake programs cannot work. And a work directory is substituted into
# shell commands, so SayukiClus refuses characters such as '~' and '\' that Windows
# paths often contain: the GitHub runner's temporary folder is the short name
# C:\Users\RUNNER~1\..., which stopped even the dry run below.
case "$(uname -s)" in
  MINGW* | MSYS* | CYGWIN*) windows=1 ;;
  *) windows=0 ;;
esac

if [ "$windows" -eq 0 ]; then
  "$bin" dev workflow \
    -i "$tmp/traj.xyz" \
    --command "cp input.xyz result.xyz && echo E=-1.0" \
    --result-xyz result.xyz \
    --energy-regex 'E=([-+0-9.]+)' \
    --dry-run \
    -o "$tmp/workflow-cluster.xyz" \
    --isomers-output "$tmp/workflow-isomers.xyz" \
    --workdir "$tmp/work" \
    >/dev/null

  "$bin" dev run \
    -i "$tmp/traj.xyz" \
    -o "$tmp/maple-isomers.xyz" \
    --backend maple \
    --maple-bin "sh -c 'cp input.xyz maple_opt.xyz && printf \"Energy: -1.234\\n\" > maple.out' sh" \
    --maple-model ani2x \
    --maple-task opt \
    --maple-device cpu \
    --maple-opt-method lbfgs \
    --maple-opt-level medium \
    --workdir "$tmp/maple-work" \
    -q

  test -s "$tmp/maple-isomers.xyz"
  grep -q 'E=-1.234' "$tmp/maple-isomers.xyz"
  grep -q '^#model=ani2x' "$tmp/maple-work/frame_000001/maple.inp"
  test -s "$tmp/maple-work/frame_000001/maple_opt.xyz"
fi

# A job is made and read back on every platform, with no program to run: `new`
# checks the structure, and `status` reads the job it wrote.
cat >"$tmp/water.xyz" <<'EOF'
3
water
O 0.000 0.000 0.117
H 0.000 0.757 -0.467
H 0.000 -0.757 -0.467
EOF
# Check each command's exit status before its output. A grep -q pipeline can
# close stdout early and report success even if the CLI panics on a broken pipe.
"$bin" new "$tmp/water.xyz" --quick -o "$tmp/water-job" >"$tmp/new.txt"
grep -q 'Route: sample (crest sample)' "$tmp/new.txt"
"$bin" status "$tmp/water-job" >"$tmp/status.txt"
grep -q 'sample' "$tmp/status.txt"
"$bin" </dev/null >"$tmp/usage.txt"
grep -q 'sayukiclus new molecule.gjf' "$tmp/usage.txt"

# The menu has to start and leave cleanly on a server, with no terminal attached:
# closed input ends it wherever it is waiting.
mkdir -p "$tmp/menu"
case "$bin" in
  */*) menu_bin=$(cd "$(dirname "$bin")" && pwd)/$(basename "$bin") ;;
  *) menu_bin=$bin ;;
esac
(cd "$tmp/menu" && "$menu_bin" menu </dev/null) >"$tmp/menu.txt"
grep -q '^SayukiClus ' "$tmp/menu.txt"

echo "SayukiClus release smoke test passed."
