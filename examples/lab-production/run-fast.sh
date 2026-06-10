#!/usr/bin/env bash
set -euo pipefail

cmd="${1:-help}"

case "$cmd" in
  dry-run|crest-dry-run)
    sayukiclus workflow --config 00-crest-100c.toml --dry-run
    ;;
  gaussian-dry-run)
    sayukiclus workflow --config 01-gaussian-optfreq.toml --dry-run
    ;;
  orca-dry-run)
    sayukiclus workflow --config 02-orca-final-sp.toml --dry-run
    ;;
  final-dry-run)
    sayukiclus workflow --config 03-gaussian-thermo.toml --dry-run
    sayukiclus thermo combine --config 04-combine-free-energy.toml --dry-run
    sayukiclus isostat --config 05-final-isostat.toml --dry-run
    ;;
  gaussian-thermo-dry-run|gaussian-final-dry-run)
    sayukiclus workflow --config 03-gaussian-thermo.toml --dry-run
    ;;
  crest)
    sayukiclus workflow --config 00-crest-100c.toml
    ;;
  gaussian-submit)
    sayukiclus workflow --config 01-gaussian-optfreq.toml --scheduler-submit
    ;;
  gaussian-collect)
    sayukiclus workflow --config 01-gaussian-optfreq.toml --scheduler-collect
    ;;
  orca-submit)
    sayukiclus workflow --config 02-orca-final-sp.toml --scheduler-submit
    ;;
  orca-collect)
    sayukiclus workflow --config 02-orca-final-sp.toml --scheduler-collect
    ;;
  gaussian-thermo|gaussian-final)
    sayukiclus workflow --config 03-gaussian-thermo.toml
    ;;
  final)
    sayukiclus workflow --config 03-gaussian-thermo.toml
    sayukiclus thermo combine --config 04-combine-free-energy.toml
    sayukiclus isostat --config 05-final-isostat.toml
    ;;
  *)
    cat <<'USAGE'
Usage:
  bash run-fast.sh crest-dry-run
  bash run-fast.sh crest
  bash run-fast.sh gaussian-dry-run
  bash run-fast.sh gaussian-submit
  bash run-fast.sh gaussian-collect
  bash run-fast.sh gaussian-thermo-dry-run
  bash run-fast.sh gaussian-thermo
  bash run-fast.sh orca-dry-run
  bash run-fast.sh orca-submit
  bash run-fast.sh orca-collect
  bash run-fast.sh final-dry-run
  bash run-fast.sh final
USAGE
    ;;
esac
