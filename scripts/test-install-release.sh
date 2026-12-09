#!/usr/bin/env sh
# Tests scripts/install-release.sh against local fixtures, without the network.
#
# A fake `gh` serves release files from a fixture directory, one folder per tag,
# and a fake `curl` always fails, so every download goes through the fixtures.
# The archive holds a shell script named sayukiclus. Each case installs into its
# own prefix and checks whether the installer went on or stopped:
#
# - a release with a matching SHA256SUMS installs;
# - a release that should have SHA256SUMS and has none, or an empty one, or one
#   whose sum differs, installs nothing;
# - a release from before v0.4.0-alpha.6, which never had SHA256SUMS, installs
#   with a note.
#
# CI runs it on every push, beside the release smoke test.
set -eu

root="$(cd "$(dirname "$0")/.." && pwd)"
installer="$root/scripts/install-release.sh"
work="$(mktemp -d "${TMPDIR:-/tmp}/sayukiclus-install-test.XXXXXX")"
trap 'rm -rf "$work"' EXIT

case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) asset=sayukiclus-x86_64-unknown-linux-musl.tar.gz ;;
  Linux-aarch64 | Linux-arm64) asset=sayukiclus-aarch64-unknown-linux-musl.tar.gz ;;
  Darwin-arm64) asset=sayukiclus-aarch64-apple-darwin.tar.gz ;;
  Darwin-x86_64) asset=sayukiclus-x86_64-apple-darwin.tar.gz ;;
  *) echo "skipped: no release asset for $(uname -s)-$(uname -m)"; exit 0 ;;
esac

sum() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{ print $1 }'
  else
    shasum -a 256 "$1" | awk '{ print $1 }'
  fi
}

# The archive every fixture release serves.
mkdir -p "$work/payload"
printf '#!/bin/sh\necho "sayukiclus fixture"\n' >"$work/payload/sayukiclus"
chmod 755 "$work/payload/sayukiclus"
tar -czf "$work/$asset" -C "$work/payload" sayukiclus
good="$(sum "$work/$asset")"

fixtures="$work/releases"
release() {
  mkdir -p "$fixtures/$1"
  cp "$work/$asset" "$fixtures/$1/$asset"
}
release v1.0.0
printf '%s  %s\n' "$good" "$asset" >"$fixtures/v1.0.0/SHA256SUMS"
release v1.0.0-beta.9
printf '%s  %s\n' "$good" "$asset" >"$fixtures/v1.0.0-beta.9/SHA256SUMS"
release v1.0.0-beta.8
release v1.0.0-beta.7
: >"$fixtures/v1.0.0-beta.7/SHA256SUMS"
release v1.0.0-beta.6
printf '%s  %s\n' "0000000000000000000000000000000000000000000000000000000000000000" "$asset" \
  >"$fixtures/v1.0.0-beta.6/SHA256SUMS"
release v0.4.0-alpha.5

mkdir -p "$work/bin"
cat >"$work/bin/gh" <<EOF
#!/bin/sh
if [ "\$1" = api ] && [ "\$2" = repos/KaguraSayuki/sayuki-clus/releases/latest ]; then
  echo v1.0.0
  exit 0
fi
# gh release download TAG --repo R --pattern NAME --dir DIR
[ "\$1 \$2" = "release download" ] || exit 1
tag=\$3; shift 3
while [ \$# -gt 0 ]; do
  case "\$1" in
    --pattern) name=\$2; shift ;;
    --dir) dir=\$2; shift ;;
  esac
  shift
done
[ -f "$fixtures/\$tag/\$name" ] || exit 1
cp "$fixtures/\$tag/\$name" "\$dir/\$name"
EOF
printf '#!/bin/sh\nexit 22\n' >"$work/bin/curl"
chmod 755 "$work/bin/gh" "$work/bin/curl"

failures=0
# expect TAG installs|refuses TEXT: runs the installer and checks its outcome and
# that its output names TEXT.
expect() {
  prefix="$work/prefix-$1"
  if PATH="$work/bin:$PATH" sh "$installer" "$1" --prefix "$prefix" --no-smoke \
    >"$work/out" 2>&1; then
    outcome=installs
  else
    outcome=refuses
  fi
  if [ "$outcome" != "$2" ] || ! grep -q "$3" "$work/out"; then
    echo "FAIL: $1 $outcome, expected $2 with \"$3\":" >&2
    sed 's/^/  /' "$work/out" >&2
    failures=$((failures + 1))
  elif [ "$outcome" = installs ] && [ ! -x "$prefix/bin/sayukiclus" ]; then
    echo "FAIL: $1 said it installed, but $prefix/bin/sayukiclus is missing" >&2
    failures=$((failures + 1))
  elif [ "$outcome" = refuses ] && [ -e "$prefix/bin/sayukiclus" ]; then
    echo "FAIL: $1 refused, but installed $prefix/bin/sayukiclus" >&2
    failures=$((failures + 1))
  else
    echo "ok: $1 $outcome"
  fi
}

expect latest installs "Latest release: v1.0.0$"
expect v1.0.0-beta.9 installs "Checksum verified"
expect v1.0.0-beta.8 refuses "could not download SHA256SUMS"
expect v1.0.0-beta.7 refuses "could not download SHA256SUMS"
expect v1.0.0-beta.6 refuses "checksum mismatch"
expect v0.4.0-alpha.5 installs "predates SHA256SUMS"

if [ "$failures" -ne 0 ]; then
  echo "$failures installer case(s) failed" >&2
  exit 1
fi
echo "installer checks passed"
