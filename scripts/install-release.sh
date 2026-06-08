#!/usr/bin/env sh
set -eu

repo="${SAYUKICLUS_REPO:-KaguraSayuki/sayuki-clus}"
version="${1:-latest}"
prefix="${PREFIX:-$HOME/.local}"

case "$(uname -s)-$(uname -m)" in
  Linux-x86_64)
    asset="sayukiclus-x86_64-unknown-linux-musl.tar.gz"
    ;;
  *)
    echo "unsupported platform: $(uname -s)-$(uname -m)" >&2
    echo "currently packaged release binaries target Linux-x86_64" >&2
    exit 1
    ;;
esac

if [ "$version" = "latest" ]; then
  url="https://github.com/$repo/releases/latest/download/$asset"
else
  url="https://github.com/$repo/releases/download/$version/$asset"
fi

tmp="$(mktemp -d "${TMPDIR:-/tmp}/sayukiclus-install.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT

archive="$tmp/$asset"
if [ -n "${GH_TOKEN:-}" ]; then
  curl -fsSL -H "Authorization: Bearer $GH_TOKEN" "$url" -o "$archive"
else
  curl -fsSL "$url" -o "$archive"
fi

tar -xzf "$archive" -C "$tmp"
mkdir -p "$prefix/bin"
install -m 0755 "$tmp/sayukiclus" "$prefix/bin/sayukiclus"

echo "Installed sayukiclus to $prefix/bin/sayukiclus"
echo "Make sure $prefix/bin is in PATH."
