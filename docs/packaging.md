# Packaging And Server Installation

SayukiClus is written in Rust, but target servers do not need a Rust toolchain
when using release binaries.

## Release Archives

Each release carries one archive per platform group members use, and a
`SHA256SUMS` file:

| Archive | For |
| --- | --- |
| `sayukiclus-x86_64-unknown-linux-musl.tar.gz` | x86_64 Linux clusters and workstations |
| `sayukiclus-aarch64-unknown-linux-musl.tar.gz` | arm64 Linux clusters, such as Kunpeng or Graviton |
| `sayukiclus-aarch64-apple-darwin.tar.gz` | Macs with Apple silicon (M1 and later) |
| `sayukiclus-x86_64-apple-darwin.tar.gz` | Intel Macs |
| `sayukiclus-x86_64-pc-windows-msvc.zip` | Windows 10 and 11 PCs, without the Visual C++ Redistributable |
| `sayukiclus-aarch64-pc-windows-msvc.zip` | Windows on Arm PCs, such as Snapdragon laptops |

The Linux binaries are static and run on any distribution without system
libraries. Each platform archive contains the binary, `README.md`, `LICENSE`, `docs/`
without its archive and wiki mirror, `sayuki.toml`, `scripts/smoke-release.sh`,
`scripts/server-validation-smoke.sh`, and `scripts/orca-check.sh`, which runs
cheap ORCA calculations on a cluster and reads each output with `sayukiclus dev
evidence`, to check a new ORCA version before a group moves to it. Give each run
a fresh directory name. The script keeps the raw outputs there if archiving fails.

The Windows builds are for working with files on a PC: `isostat` and its HTML
report, `gen`, and `thermo` on logs copied from a server. Commands that
run calculation programs are meant for the Linux cluster; on Windows they run
through `cmd` and are not tested.

The release workflow also packages the agent instructions once as
`sayukiclus-skill.zip`, from the tagged `skills/sayukiclus` tree. This ZIP
contains `sayukiclus/SKILL.md` and its references and is covered by
`SHA256SUMS`. [Skill installation](manual.en.md#how-a-job-runs)

`workbench.html` is the offline page for viewing structures, making torsion and
cluster seeds, and removing duplicates ([manual](manual.en.md#the-workbench)). The x86_64 Linux build writes it with
`sayukiclus dev workbench`, from the packaged binary after its smoke test, and
the publish job attaches it beside the archives and lists it in `SHA256SUMS`.
Every binary embeds the same two wasm modules (`scripts/build-wasm.sh`):
`report.html`'s, which only selects, and the workbench's, so any binary writes
the same page.

## GitHub Actions Release

The release workflow lives in `.github/workflows/release.yml`.

Recommended release flow:

```bash
git switch main
git merge --ff-only dev
git tag v1.1.0-rc.1
git push origin main v1.1.0-rc.1
```

Pushing a `v*` tag runs the tests on x86_64 and arm64 Linux, builds each
archive on a runner that can execute it, unpacks the archive, and runs the
smoke script it carries. Both Mac archives build on an Apple silicon runner,
which runs the Intel build under Rosetta; without Rosetta that job fails rather
than release an Intel build that never ran. The publish job writes
`SHA256SUMS` and attaches everything to the GitHub release. Tags containing a
hyphen, such as `v1.1.0-rc.1`, are published as prereleases. If
`docs/releases/<tag>.md` exists, it is used as the release notes. Run the
workflow by hand from the Actions tab to build and test the archives without
publishing.

## Install

On a Linux server or a Mac, without Rust and without administrator rights:

```bash
curl -fsSL https://raw.githubusercontent.com/KaguraSayuki/sayuki-clus/main/scripts/install-release.sh | sh -s -- latest --prefix ~/.local --force
```

The 1.1 installer resolves `latest` to GitHub's latest stable release. To install a prerelease, pass its tag explicitly.

The installer picks the archive for the machine, checks it against
`SHA256SUMS` (releases before v0.4.0-alpha.6 have none and are installed
without the check), installs the binary into `$PREFIX/bin`, and runs
`scripts/smoke-release.sh` against it. It downloads with `gh` when that is
installed and logged in, otherwise with `curl`. Use `--no-smoke` only when the
machine cannot run the smoke checks for a known reason.

From a checkout instead:

```bash
git clone https://github.com/KaguraSayuki/sayuki-clus.git
cd sayuki-clus
scripts/install-release.sh v1.1.0-rc.1 --prefix ~/.local --force
```

Manual download:

```bash
curl -fLO https://github.com/KaguraSayuki/sayuki-clus/releases/download/v1.1.0-rc.1/sayukiclus-x86_64-unknown-linux-musl.tar.gz
curl -fLO https://github.com/KaguraSayuki/sayuki-clus/releases/download/v1.1.0-rc.1/SHA256SUMS
sha256sum --ignore-missing -c SHA256SUMS
tar -xzf sayukiclus-x86_64-unknown-linux-musl.tar.gz
install -m 0755 sayukiclus ~/.local/bin/sayukiclus
SAYUKICLUS_BIN=~/.local/bin/sayukiclus scripts/smoke-release.sh
```

On a Mac, a file downloaded with a browser is quarantined; clear it with
`xattr -d com.apple.quarantine sayukiclus`, or download with `curl` or the
installer, which do not set it. On Windows, download the `.zip` from the
release page, unpack it, and run `sayukiclus.exe` from PowerShell or Command
Prompt in that folder.

## Installer Options

```bash
scripts/install-release.sh --help
scripts/install-release.sh latest
scripts/install-release.sh v1.1.0-rc.1 --prefix /opt/sayukiclus --force
scripts/install-release.sh v1.1.0-rc.1 --no-smoke
GH_TOKEN=... scripts/install-release.sh latest --repo OWNER/PRIVATE-FORK
```

## Local Packaging

For the current machine:

```bash
scripts/package-release.sh
```

For a release target:

```bash
rustup target add aarch64-unknown-linux-musl
scripts/package-release.sh aarch64-unknown-linux-musl
```

Both Linux targets build from any Linux host with only `rustup`, because they
link with the `rust-lld` that ships with Rust. The Mac archives need a
Mac, and each Windows zip needs Git Bash on Windows with that processor. The script writes
archives under `dist/`, and runs `scripts/smoke-release.sh` when the target is
the current machine's own release target; otherwise it prints a skip message.

## Server Smoke Test

The installer runs `scripts/smoke-release.sh` against the installed binary. To check a cluster's programs and scheduler after that, set up the site and read the probe ([maintainer guide](maintainer-guide.en.md#3-site-settings)):

```bash
sayukiclus --version
sayukiclus site init --from job.sh
sayukiclus site probe
```
