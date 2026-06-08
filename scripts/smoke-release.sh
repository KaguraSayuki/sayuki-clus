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

cat >"$tmp/traj.xyz" <<'EOF'
1
E=-1.000000
H 0 0 0
EOF

"$bin" workflow \
  -i "$tmp/traj.xyz" \
  --command "cp input.xyz result.xyz && echo E=-1.0" \
  --result-xyz result.xyz \
  --energy-regex 'E=([-+0-9.]+)' \
  --dry-run \
  -o "$tmp/workflow-cluster.xyz" \
  --isomers-output "$tmp/workflow-isomers.xyz" \
  --workdir "$tmp/work" \
  >/dev/null

echo "SayukiClus release smoke test passed."
