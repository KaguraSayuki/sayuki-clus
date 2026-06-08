test "$SAYUKICLUS_INPUT" = input.xyz
printf '2\nE=-1.000000\nH 0 0 0\nH 0 0 1\n2\nE=-0.999990\nH 0 0 0\nH 0 0 2\n' > "${SAYUKICLUS_OUTPUT:-ase_sampled.xyz}"
echo "FAKE_ASE_SAMPLE threads=${SAYUKICLUS_THREADS:-1} charge=${SAYUKICLUS_CHARGE:-0} uhf=${SAYUKICLUS_UHF:-0}"
