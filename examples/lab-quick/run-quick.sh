#!/usr/bin/env bash
set -euo pipefail

cmd="${1:-help}"

case "$cmd" in
  dry-run|plan)
    sayukiclus workflow --config 00-crest-xtb.toml --dry-run
    ;;
  run|crest|xtb)
    sayukiclus workflow --config 00-crest-xtb.toml
    ;;
  *)
    cat <<'USAGE'
Usage:
  bash run-quick.sh dry-run
  bash run-quick.sh run

Outputs:
  outputs/sampled.crest-100c.xyz
  outputs/cluster.crest-pop5.xyz
  outputs/isostat.crest-pop5.txt
USAGE
    ;;
esac
