#!/usr/bin/env sh
set -eu

target="${1:-}"
cargo_bin="${CARGO:-}"
if [ -z "$cargo_bin" ]; then
  if command -v cargo >/dev/null 2>&1; then
    cargo_bin="cargo"
  elif [ -x "$HOME/.cargo/bin/cargo" ]; then
    cargo_bin="$HOME/.cargo/bin/cargo"
  else
    echo "cargo not found; set CARGO=/path/to/cargo" >&2
    exit 1
  fi
fi

if [ -n "$target" ]; then
  "$cargo_bin" build --release --locked --target "$target"
  binary="target/$target/release/sayukiclus"
  suffix="$target"
else
  "$cargo_bin" build --release --locked
  binary="target/release/sayukiclus"
  suffix="$(uname -s | tr '[:upper:]' '[:lower:]')-$(uname -m)"
fi

if [ ! -x "$binary" ]; then
  echo "binary not found: $binary" >&2
  exit 1
fi

mkdir -p dist
stage="$(mktemp -d "${TMPDIR:-/tmp}/sayukiclus-package.XXXXXX")"
trap 'rm -rf "$stage"' EXIT

cp "$binary" "$stage/sayukiclus"
cp README.md LICENSE "$stage/"
cp examples/sayuki.toml "$stage/sayuki.toml"

archive="dist/sayukiclus-$suffix.tar.gz"
tar -C "$stage" -czf "$archive" .
echo "Wrote $archive"
