#!/usr/bin/env sh
set -eu

# Builds one release archive under dist/. The release workflow runs this script
# for every target, so the archive layout is defined only here.
#
#   scripts/package-release.sh                              the current machine
#   scripts/package-release.sh x86_64-unknown-linux-musl     Linux x86_64 servers
#   scripts/package-release.sh aarch64-unknown-linux-musl    Linux arm64 servers
#   scripts/package-release.sh universal-apple-darwin        macOS, Intel and Apple Silicon
#   scripts/package-release.sh x86_64-pc-windows-msvc        Windows, from Git Bash
#   scripts/package-release.sh aarch64-pc-windows-msvc       Windows on Arm, from Git Bash
#
# Release targets cover the machines group members use: x86_64 and arm64 Linux
# clusters, Macs, and Windows PCs on x86_64 or Arm. The two Linux builds are static, so they run on any
# distribution; `.cargo/config.toml` links them without a cross C toolchain.
# `universal-apple-darwin` is not a Rust target: it builds both Mac targets and
# joins them with lipo, so a Mac user downloads one file without knowing which
# processor their Mac has. Linux and macOS archives are .tar.gz with files at the
# top level, which the installer relies on; Windows archives are .zip, which
# Explorer opens.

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

host="$(uname -s)-$(uname -m)"
case "$host" in
  Linux-x86_64) host_target="x86_64-unknown-linux-musl" ;;
  Linux-aarch64 | Linux-arm64) host_target="aarch64-unknown-linux-musl" ;;
  Darwin-*) host_target="universal-apple-darwin" ;;
  MINGW*-x86_64 | MSYS*-x86_64 | CYGWIN*-x86_64) host_target="x86_64-pc-windows-msvc" ;;
  MINGW*-aarch64 | MSYS*-aarch64 | MINGW*-arm64 | MSYS*-arm64) host_target="aarch64-pc-windows-msvc" ;;
  *) host_target="" ;;
esac

exe=""
case "${target:-$host_target}" in
  *-windows-*) exe=".exe" ;;
esac

case "$target" in
  "")
    "$cargo_bin" build --release --locked
    binary="target/release/sayukiclus$exe"
    suffix="$(uname -s | tr '[:upper:]' '[:lower:]')-$(uname -m)"
    ;;
  universal-apple-darwin)
    "$cargo_bin" build --release --locked --target x86_64-apple-darwin
    "$cargo_bin" build --release --locked --target aarch64-apple-darwin
    mkdir -p target/universal-apple-darwin/release
    binary="target/universal-apple-darwin/release/sayukiclus"
    lipo -create -output "$binary" \
      target/x86_64-apple-darwin/release/sayukiclus \
      target/aarch64-apple-darwin/release/sayukiclus
    suffix="$target"
    ;;
  *)
    "$cargo_bin" build --release --locked --target "$target"
    binary="target/$target/release/sayukiclus$exe"
    suffix="$target"
    ;;
esac

if [ ! -x "$binary" ]; then
  echo "binary not found: $binary" >&2
  exit 1
fi

mkdir -p dist
stage="$(mktemp -d "${TMPDIR:-/tmp}/sayukiclus-package.XXXXXX")"
trap 'rm -rf "$stage"' EXIT

cp "$binary" "$stage/sayukiclus$exe"
cp README.md LICENSE "$stage/"
cp -R docs "$stage/docs"
cp examples/sayuki.toml "$stage/sayuki.toml"
mkdir -p "$stage/scripts"
cp scripts/smoke-release.sh "$stage/scripts/"
cp scripts/server-validation-smoke.sh "$stage/scripts/"

can_smoke=0
if [ -z "$target" ] || [ "$target" = "$host_target" ]; then
  can_smoke=1
fi

if [ "${SKIP_SMOKE:-0}" != "1" ] && [ "$can_smoke" -eq 1 ]; then
  SAYUKICLUS_BIN="$binary" sh scripts/smoke-release.sh
elif [ "${SKIP_SMOKE:-0}" != "1" ]; then
  echo "Skipping smoke test for target $suffix on host $host"
fi

if [ -n "$exe" ]; then
  archive="dist/sayukiclus-$suffix.zip"
  rm -f "$archive"
  if command -v zip >/dev/null 2>&1; then
    archive_path="$(pwd)/$archive"
    (cd "$stage" && zip -qr "$archive_path" .)
  elif command -v powershell >/dev/null 2>&1; then
    powershell -NoProfile -Command \
      "Compress-Archive -Path '$(cygpath -w "$stage")\\*' -DestinationPath '$(cygpath -w "$(pwd)/$archive")'"
  else
    echo "neither zip nor powershell is available to write $archive" >&2
    exit 1
  fi
else
  archive="dist/sayukiclus-$suffix.tar.gz"
  tar -C "$stage" -czf "$archive" .
fi
echo "Wrote $archive"
