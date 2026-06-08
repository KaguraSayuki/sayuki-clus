#!/bin/sh
set -eu

cp "${SAYUKICLUS_INPUT:-input.xyz}" "${SAYUKICLUS_OUTPUT:-ase.xyz}"
echo "ASE_ENERGY=-27.211386245988"
