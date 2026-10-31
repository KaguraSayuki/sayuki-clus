#!/usr/bin/env sh
set -eu

repo="${SAYUKICLUS_REPO:-KaguraSayuki/sayuki-clus}"
version="latest"
prefix="${PREFIX:-$HOME/.local}"
asset=""
smoke=1
force=0

usage() {
  cat <<'EOF'
Usage: scripts/install-release.sh [VERSION] [OPTIONS]

Install a SayukiClus release binary on a Linux server without Rust.

Arguments:
  VERSION                  Release tag, such as v0.4.0-alpha.5. Defaults to latest.

Options:
  --repo OWNER/REPO        GitHub repository. Default: KaguraSayuki/sayuki-clus
  --prefix PATH            Install prefix. Default: $HOME/.local
  --asset NAME             Release asset name. Default is inferred from platform.
  --force                  Overwrite an existing sayukiclus binary.
  --no-smoke               Skip post-install smoke checks.
  -h, --help               Show this help.

Private repository downloads work best with GitHub CLI already authenticated:
  gh auth login

Token fallback:
  GH_TOKEN=... scripts/install-release.sh v0.4.0-alpha.5
EOF
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    -h|--help)
      usage
      exit 0
      ;;
    --repo)
      shift
      repo="${1:?--repo requires OWNER/REPO}"
      ;;
    --prefix)
      shift
      prefix="${1:?--prefix requires PATH}"
      ;;
    --asset)
      shift
      asset="${1:?--asset requires NAME}"
      ;;
    --force)
      force=1
      ;;
    --no-smoke)
      smoke=0
      ;;
    --*)
      echo "unknown option: $1" >&2
      usage >&2
      exit 2
      ;;
    *)
      version="$1"
      ;;
  esac
  shift
done

if [ -z "$asset" ]; then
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
fi

tmp="$(mktemp -d "${TMPDIR:-/tmp}/sayukiclus-install.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT
archive="$tmp/$asset"

download_with_gh() {
  if ! command -v gh >/dev/null 2>&1; then
    return 1
  fi
  if [ "$version" = "latest" ]; then
    gh release download --repo "$repo" --pattern "$asset" --dir "$tmp"
  else
    gh release download "$version" --repo "$repo" --pattern "$asset" --dir "$tmp"
  fi
}

download_with_curl() {
  if ! command -v curl >/dev/null 2>&1; then
    echo "curl not found and gh download is unavailable" >&2
    return 1
  fi
  if [ "$version" = "latest" ]; then
    url="https://github.com/$repo/releases/latest/download/$asset"
  else
    url="https://github.com/$repo/releases/download/$version/$asset"
  fi
  if [ -n "${GH_TOKEN:-}" ]; then
    # Keep the token out of curl's process arguments. The private header file
    # lives inside the installer-only temporary directory, is removed as soon
    # as curl exits, and is also covered by the EXIT trap on interruption.
    curl_headers="$tmp/curl-headers"
    (
      umask 077
      printf 'Authorization: Bearer %s\n' "$GH_TOKEN"
      printf '%s\n' 'Accept: application/octet-stream'
    ) >"$curl_headers"
    if ! GH_TOKEN= curl -fsSL \
      -H "@$curl_headers" \
      "$url" \
      -o "$archive"
    then
      rm -f "$curl_headers"
      return 1
    fi
    rm -f "$curl_headers"
  else
    curl -fsSL "$url" -o "$archive"
  fi
}

if ! download_with_gh; then
  download_with_curl
fi

if [ ! -f "$archive" ]; then
  found="$(find "$tmp" -maxdepth 1 -name '*.tar.gz' -print | head -n 1)"
  if [ -n "$found" ]; then
    archive="$found"
  else
    echo "release asset was not downloaded: $asset" >&2
    exit 1
  fi
fi

tar -xzf "$archive" -C "$tmp"
if [ ! -x "$tmp/sayukiclus" ]; then
  echo "archive does not contain executable sayukiclus" >&2
  exit 1
fi

mkdir -p "$prefix/bin"
destination="$prefix/bin/sayukiclus"
if [ -e "$destination" ] && [ "$force" -ne 1 ]; then
  echo "$destination already exists; pass --force to overwrite" >&2
  exit 1
fi
install -m 0755 "$tmp/sayukiclus" "$destination"

if [ "$smoke" -eq 1 ]; then
  "$destination" --version
  smoke_script="$tmp/scripts/smoke-release.sh"
  if [ -x "$smoke_script" ]; then
    SAYUKICLUS_BIN="$destination" "$smoke_script"
  else
    "$destination" --help >/dev/null
  fi
fi

echo "Installed sayukiclus to $destination"
echo "Make sure $prefix/bin is in PATH."
