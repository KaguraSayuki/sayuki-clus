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
- `sayuki.toml`

## GitHub Actions Release

The release workflow lives in `.github/workflows/release.yml`.

Recommended release flow:

```bash
git switch main
git merge --ff-only dev
git tag v0.3.0
git push origin main v0.3.0
```

Pushing a `v*` tag builds the Linux musl binary and attaches the archive to the
GitHub release.

## Private Repository Install

Because the repository is private, downloading the release from a server
requires GitHub authentication.

With GitHub CLI on the server:

```bash
gh auth login
gh release download v0.3.0 \
  -R KaguraSayuki/sayuki-clus \
  -p sayukiclus-x86_64-unknown-linux-musl.tar.gz
tar -xzf sayukiclus-x86_64-unknown-linux-musl.tar.gz
install -m 0755 sayukiclus ~/.local/bin/sayukiclus
```

With a token:

```bash
export GH_TOKEN=github_pat_or_ghp_token
scripts/install-release.sh v0.3.0
```

The token needs permission to read releases from the private repository.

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

The local script writes archives under `dist/`.

## Server Smoke Test

After installation:

```bash
sayukiclus --help
sayukiclus doctor --config sayuki.toml --crest
sayukiclus workflow --config sayuki.toml --dry-run
```

Then run a real xTB task only after the dry run shows the expected commands.
