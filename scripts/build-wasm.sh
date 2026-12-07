#!/bin/sh
# Builds the wasm module that SayukiClus pages embed (crates/sayuki-wasm) to
# target/wasm32-unknown-unknown/wasm/, where crates/sayuki-web/build.rs looks
# for it unless SAYUKI_WASM names another file. Run it before `cargo build` when
# report.html should select again in the browser; a native build without it
# writes pages that say their build has no module. Packaging, CI, and the release
# workflow run it first. Needs `rustup target add wasm32-unknown-unknown`.
set -eu
cd "$(dirname "$0")/.."
# CARGO may carry a toolchain, as in `cargo +stable`, so it is split into words.
# shellcheck disable=SC2086
${CARGO:-cargo} build -p sayuki-wasm --target wasm32-unknown-unknown --profile wasm --locked "$@"
wasm=target/wasm32-unknown-unknown/wasm/sayuki_wasm.wasm
echo "Built $wasm ($(wc -c < "$wasm" | tr -d ' ') bytes)."
# The native build watches the module only once it exists; this makes it look.
touch crates/sayuki-web/build.rs
