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

Install a SayukiClus release binary on Linux or macOS without Rust.
Windows users download the .zip from the release page instead.

Arguments:
  VERSION                  Release tag, such as v1.0.0. Defaults to latest,
                           the newest published release, prereleases included.

Options:
  --repo OWNER/REPO        GitHub repository. Default: KaguraSayuki/sayuki-clus
  --prefix PATH            Install prefix. Default: $HOME/.local
  --asset NAME             Release asset name. Default is inferred from platform.
  --force                  Overwrite an existing sayukiclus binary.
  --no-smoke               Skip post-install smoke checks.
  -h, --help               Show this help.

Downloads use GitHub CLI when it is installed, otherwise curl. Set GH_TOKEN
only to install from a private fork:
  GH_TOKEN=... scripts/install-release.sh v1.0.0 --repo OWNER/REPO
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

# Release archives: static Linux builds for x86_64 and arm64 clusters, and a
# macOS build for each of Apple silicon and Intel. Keep this list in step with
# the build matrix in .github/workflows/release.yml.
#
# A shell running under Rosetta on Apple silicon reports x86_64. The Intel build
# would run there too, translated, so ask macOS for the real processor and
# install the native build instead.
machine="$(uname -m)"
if [ "$(uname -s)" = Darwin ] && [ "$machine" = x86_64 ] \
  && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || echo 0)" = 1 ]; then
  machine=arm64
fi

if [ -z "$asset" ]; then
  case "$(uname -s)-$machine" in
    Linux-x86_64)
      asset="sayukiclus-x86_64-unknown-linux-musl.tar.gz"
      ;;
    Linux-aarch64 | Linux-arm64)
      asset="sayukiclus-aarch64-unknown-linux-musl.tar.gz"
      ;;
    Darwin-arm64)
      asset="sayukiclus-aarch64-apple-darwin.tar.gz"
      ;;
    Darwin-x86_64)
      asset="sayukiclus-x86_64-apple-darwin.tar.gz"
      ;;
    *)
      echo "unsupported platform: $(uname -s)-$(uname -m)" >&2
      echo "release binaries cover Linux x86_64 and arm64, and macOS; on Windows, download the .zip from the release page" >&2
      exit 1
      ;;
  esac
fi

tmp="$(mktemp -d "${TMPDIR:-/tmp}/sayukiclus-install.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT
archive="$tmp/$asset"

# curl_get URL ACCEPT: writes the body to stdout.
curl_get() {
  if ! command -v curl >/dev/null 2>&1; then
    echo "curl not found and gh download is unavailable" >&2
    return 1
  fi
  if [ -n "${GH_TOKEN:-}" ]; then
    # Keep the token out of curl's process arguments. The private header file
    # lives inside the installer-only temporary directory, is removed as soon
    # as curl exits, and is also covered by the EXIT trap on interruption.
    curl_headers="$tmp/curl-headers"
    (
      umask 077
      printf 'Authorization: Bearer %s\n' "$GH_TOKEN"
      printf 'Accept: %s\n' "$2"
    ) >"$curl_headers"
    if ! GH_TOKEN= curl -fsSL -H "@$curl_headers" "$1"; then
      rm -f "$curl_headers"
      return 1
    fi
    rm -f "$curl_headers"
  else
    curl -fsSL -H "Accept: $2" "$1"
  fi
}

# GitHub's own "latest" release never points at a prerelease, and every
# SayukiClus release before 1.0.0 is one: /releases/latest/download answered 404
# and `gh release download` without a tag found nothing. So "latest" here means
# the newest published release of either kind; a group that wants only stable
# releases pins a tag such as v1.0.0. It is resolved once, before any
# download, so the archive and its SHA256SUMS come from the same release even if
# another is published meanwhile. The list is newest first. Drafts are skipped:
# a token with push access would see them, and they have nothing to download.
# The JSON is read with awk rather than jq, which a cluster may not have. It is
# split on commas, and each piece is cut back to its first quote, so that compact
# JSON, where a key can follow `{` or `[`, reads the same as indented JSON.
# GitHub lists each release's `tag_name` before its `draft` flag.
latest_tag() {
  if command -v gh >/dev/null 2>&1; then
    tag="$(gh api "repos/$repo/releases?per_page=20" \
      --jq '[.[] | select(.draft | not)][0].tag_name // empty' 2>/dev/null || true)"
    if [ -n "$tag" ]; then
      echo "$tag"
      return 0
    fi
  fi
  curl_get "https://api.github.com/repos/$repo/releases?per_page=20" \
    application/vnd.github+json |
    tr ',' '\n' |
    awk '
      { sub(/^[^"]*/, "") }
      /^"tag_name"[[:space:]]*:/ {
        sub(/^[^:]*:[[:space:]]*"/, ""); sub(/".*/, ""); tag = $0
      }
      /^"draft"[[:space:]]*:[[:space:]]*true/ { tag = "" }
      /^"draft"[[:space:]]*:[[:space:]]*false/ {
        if (tag != "") { print tag; exit }
      }
    '
}

if [ "$version" = "latest" ]; then
  version="$(latest_tag || true)"
  if [ -z "$version" ]; then
    echo "could not find a published release of $repo" >&2
    exit 1
  fi
  echo "Latest release: $version"
fi

# Both download helpers take the release file name and write it into $tmp.
download_with_gh() {
  if ! command -v gh >/dev/null 2>&1; then
    return 1
  fi
  gh release download "$version" --repo "$repo" --pattern "$1" --dir "$tmp"
}

download_with_curl() {
  curl_get "https://github.com/$repo/releases/download/$version/$1" \
    application/octet-stream >"$tmp/$1" || {
    rm -f "$tmp/$1"
    return 1
  }
}

download() {
  download_with_gh "$1" 2>/dev/null || download_with_curl "$1"
}

if ! download "$asset"; then
  echo "could not download $asset from release $version of $repo" >&2
  exit 1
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

# Releases from v0.4.0-alpha.6 on carry SHA256SUMS, and installing one of them
# needs it: a manifest that cannot be downloaded, or that is empty, stops the
# install as a mismatch does, because a failed download must not quietly turn the
# check off. Only the releases before v0.4.0-alpha.6, which never had one, are
# installed without it.
checksums_optional() {
  case "$1" in
    v0.[0-3].*|v0.4.0-alpha.[1-5]) return 0 ;;
    *) return 1 ;;
  esac
}

if download SHA256SUMS 2>/dev/null && [ -s "$tmp/SHA256SUMS" ]; then
  expected="$(awk -v name="$(basename "$archive")" '$2 == name || $2 == "*" name { print $1 }' "$tmp/SHA256SUMS")"
  if command -v sha256sum >/dev/null 2>&1; then
    actual="$(sha256sum "$archive" | awk '{ print $1 }')"
  else
    actual="$(shasum -a 256 "$archive" | awk '{ print $1 }')"
  fi
  if [ -z "$expected" ] || [ "$expected" != "$actual" ]; then
    echo "checksum mismatch for $(basename "$archive"); not installing" >&2
    exit 1
  fi
  echo "Checksum verified: $(basename "$archive")"
elif checksums_optional "$version"; then
  echo "Release $version predates SHA256SUMS; installing without a checksum check."
else
  echo "could not download SHA256SUMS of release $version, or it is empty; not installing without a checksum check" >&2
  exit 1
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
