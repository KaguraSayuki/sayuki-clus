#!/usr/bin/env sh
set -eu

# Builds one release archive under dist/. The release workflow runs this script
# for every target, so the archive layout is defined only here.
#
#   scripts/package-release.sh                              the current machine
#   scripts/package-release.sh x86_64-unknown-linux-musl     Linux x86_64 servers
#   scripts/package-release.sh aarch64-unknown-linux-musl    Linux arm64 servers
#   scripts/package-release.sh aarch64-apple-darwin          Macs with Apple silicon
#   scripts/package-release.sh x86_64-apple-darwin           Intel Macs
#   scripts/package-release.sh x86_64-pc-windows-msvc        Windows, from Git Bash
#   scripts/package-release.sh aarch64-pc-windows-msvc       Windows on Arm, from Git Bash
#
# Release targets cover the machines group members use: x86_64 and arm64 Linux
# clusters, Macs, and Windows PCs on x86_64 or Arm. The two Linux builds are
# static, so they run on any distribution; `.cargo/config.toml` links them
# without a cross C toolchain. Macs get one archive per processor rather than a
# universal binary, which would carry both builds and be twice the size; the
# installer picks the right one. Linux and macOS archives are .tar.gz with files
# at the top level, which the installer relies on; Windows archives are .zip,
# which Explorer opens.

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
  Darwin-arm64) host_target="aarch64-apple-darwin" ;;
  Darwin-x86_64) host_target="x86_64-apple-darwin" ;;
  MINGW*-x86_64 | MSYS*-x86_64 | CYGWIN*-x86_64) host_target="x86_64-pc-windows-msvc" ;;
  MINGW*-aarch64 | MSYS*-aarch64 | MINGW*-arm64 | MSYS*-arm64) host_target="aarch64-pc-windows-msvc" ;;
  *) host_target="" ;;
esac

exe=""
case "${target:-$host_target}" in
  *-windows-*) exe=".exe" ;;
esac

# The pages' wasm module goes into every released binary; build.rs embeds it
# from where this leaves it. It needs `rustup target add wasm32-unknown-unknown`.
CARGO="$cargo_bin" scripts/build-wasm.sh

case "$target" in
  "")
    "$cargo_bin" build --release --locked
    binary="target/release/sayukiclus$exe"
    suffix="$(uname -s | tr '[:upper:]' '[:lower:]')-$(uname -m)"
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
# Usability-test participants may read the documentation that ships with the
# program, so the test protocol, its materials, and its reports stay out of the
# archive: they name the expected answers. They remain in the repository.
rm -rf "$stage/docs/usability" "$stage/docs/usability-test.zh.md"
# The archive holds the 0.4 pages and old development records, and the wiki
# mirrors the pages that ship; neither helps someone running this release.
rm -rf "$stage/docs/archive" "$stage/docs/wiki"
cp examples/sayuki.toml "$stage/sayuki.toml"
mkdir -p "$stage/scripts"
cp scripts/smoke-release.sh "$stage/scripts/"
cp scripts/server-validation-smoke.sh "$stage/scripts/"
# The ORCA version check runs on the cluster, where the archive is unpacked.
cp scripts/orca-check.sh "$stage/scripts/"

can_smoke=0
if [ -z "$target" ] || [ "$target" = "$host_target" ]; then
  can_smoke=1
fi

if [ "${SKIP_SMOKE:-0}" != "1" ] && [ "$can_smoke" -eq 1 ]; then
  SAYUKICLUS_BIN="$binary" SAYUKICLUS_REQUIRE_WASM=1 sh scripts/smoke-release.sh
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
