# Packaging And Server Installation

SayukiClus is written in Rust, but target servers do not need a Rust toolchain
when using release binaries.

## Release Artifact

The first packaged target is:

- `sayukiclus-x86_64-unknown-linux-musl.tar.gz`

This is intended for x86_64 Linux servers and should not require system Rust
libraries. The archive contains:

- `sayukiclus`
- `README.md`
- `LICENSE`
- `docs/`
- `sayuki.toml`
- `scripts/smoke-release.sh`
- `scripts/server-validation-smoke.sh`

## GitHub Actions Release

The release workflow lives in `.github/workflows/release.yml`.

Recommended release flow:

```bash
git switch main
git merge --ff-only dev
git tag v0.4.0-alpha.5
git push origin main v0.4.0-alpha.5
```

Pushing a `v*` tag builds the Linux musl binary, runs the release smoke test,
and attaches the archive to the GitHub release. Tags containing a hyphen, such
as `v0.4.0-alpha.5`, are published as GitHub prereleases. If
`docs/releases/<tag>.md` exists, it is used as the release notes.

## Private Repository Install

Because the repository is private, downloading the release from a server
requires GitHub authentication.

Recommended path with GitHub CLI on the server:

```bash
gh auth login
gh repo clone KaguraSayuki/sayuki-clus
cd sayuki-clus
scripts/install-release.sh v0.4.0-alpha.5 --prefix ~/.local --force
```

The installer is not part of the release archive, so it comes from this checkout.
The installer prefers `gh release download`, installs the binary into
`$PREFIX/bin`, and runs `scripts/smoke-release.sh` against the installed binary.
Use `--no-smoke` only when the server cannot run the smoke checks for a known
reason.

With a token:

```bash
export GH_TOKEN=github_pat_or_ghp_token
scripts/install-release.sh v0.4.0-alpha.5 --prefix ~/.local --force
```

The token needs permission to read releases from the private repository.

Manual download remains possible:

```bash
gh release download v0.4.0-alpha.5 \
  -R KaguraSayuki/sayuki-clus \
  -p sayukiclus-x86_64-unknown-linux-musl.tar.gz
tar -xzf sayukiclus-x86_64-unknown-linux-musl.tar.gz
install -m 0755 sayukiclus ~/.local/bin/sayukiclus
SAYUKICLUS_BIN=~/.local/bin/sayukiclus scripts/smoke-release.sh
```

## Installer Options

```bash
scripts/install-release.sh --help
scripts/install-release.sh latest --repo KaguraSayuki/sayuki-clus
scripts/install-release.sh v0.4.0-alpha.5 --prefix /opt/sayukiclus --force
scripts/install-release.sh v0.4.0-alpha.5 --no-smoke
```

## Local Packaging

For the current machine:

```bash
scripts/package-release.sh
```

For a specific Rust target:

```bash
rustup target add x86_64-unknown-linux-musl
scripts/package-release.sh x86_64-unknown-linux-musl
```

The local script writes archives under `dist/`. It runs
`scripts/smoke-release.sh` automatically when the built target can execute on
the current host. For cross-target archives that cannot execute locally, it
prints a skip message after packaging.

## Server Smoke Test

After installation:

```bash
sayukiclus --version
sayukiclus --help
sayukiclus doctor --config sayuki.toml --crest
sayukiclus workflow --config sayuki.toml --dry-run
```

Then run a real xTB or CREST task only after the dry run shows the expected
commands.
