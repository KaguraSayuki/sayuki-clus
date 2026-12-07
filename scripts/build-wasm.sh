#!/bin/sh
# Builds the two wasm modules that SayukiClus pages embed, both from
# crates/sayuki-wasm, into target/wasm32-unknown-unknown/wasm/:
#   sayuki_report.wasm     report.html's, which answers only `select`;
#   sayuki_workbench.wasm  workbench.html's, built with the `workbench` feature,
#                          which also reads files and generates seeds.
# crates/sayuki-web/build.rs embeds both from there, unless SAYUKI_WASM_DIR names
# another directory that holds them. Run it before `cargo build`; a native build
# without them writes pages that say their build has no module, and refuses to
# write workbench.html. Packaging, CI, and the release workflow run it first.
# Needs `rustup target add wasm32-unknown-unknown`.
set -eu
cd "$(dirname "$0")/.."
dir=target/wasm32-unknown-unknown/wasm
# Both builds write the same cdylib, so each is copied out before the next.
# CARGO may carry a toolchain, as in `cargo +stable`, so it is split into words.
# shellcheck disable=SC2086
${CARGO:-cargo} build -p sayuki-wasm --target wasm32-unknown-unknown --profile wasm --locked "$@"
cp "$dir/sayuki_wasm.wasm" "$dir/sayuki_report.wasm"
# shellcheck disable=SC2086
${CARGO:-cargo} build -p sayuki-wasm --features workbench --target wasm32-unknown-unknown --profile wasm --locked "$@"
cp "$dir/sayuki_wasm.wasm" "$dir/sayuki_workbench.wasm"
for module in report workbench; do
  echo "Built $dir/sayuki_$module.wasm ($(wc -c < "$dir/sayuki_$module.wasm" | tr -d ' ') bytes)."
done
# The native build watches the modules only once they exist; this makes it look.
touch crates/sayuki-web/build.rs
