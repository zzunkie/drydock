#!/usr/bin/env bash
# List every pair the Soroswap factory on mainnet has created, one address per line.
#
# Read-only: each call is simulated through Stellar RPC, nothing is signed or sent.
# Stellar CLI wants a source account for the simulation; any existing mainnet account
# works, the default is the USDC issuer only because it is well known.
# Needs: Stellar CLI 30.0.1.
set -euo pipefail
FACTORY=${FACTORY:-CA4HEQTL2WPEUYKYKCDOHCDNIV4QHNJ7EL4J4NQ6VADP7SYHVRYZ7AW2}
SOURCE=${SOURCE:-GA5ZSEJYB37JRC5AVCIA5MOP4RHTM335X2KGX3IHOJAPP5RE34K4KZVN}
NET=(--rpc-url "${RPC:-https://mainnet.sorobanrpc.com}"
  --network-passphrase "Public Global Stellar Network ; September 2015")

call() { stellar contract invoke --id "$FACTORY" --source-account "$SOURCE" "${NET[@]}" --send=no -- "$@"; }

count=$(call all_pairs_length | tr -d '"')
echo "factory $FACTORY has $count pairs" >&2
for ((i = 0; i < count; i++)); do
  call all_pairs --n "$i" | tr -d '"'
done
