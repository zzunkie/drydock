#!/usr/bin/env bash
# Rehearse a Soroswap pair build against every Soroswap pair on mainnet, read-only.
#
#   ./examples/soroswap/rehearse.sh                    # the code the pairs run now
#   CANDIDATE=path/to/pair.wasm NAME=mine ./examples/soroswap/rehearse.sh
#   REPLAY=examples/soroswap/recorded/sdk30.fork.json CANDIDATE=... ./examples/soroswap/rehearse.sh
#
# With REPLAY the rehearsal runs offline from a saved fork instead of mainnet.
# Writes $OUT/$NAME.json (report), $NAME.fork.json (saved fork) and $NAME.md (summary).
# Exits like drydock check: 0 pass or warnings only, 1 blocked, 2 could not run.
#
# Without CANDIDATE the candidate is the Wasm the first pair runs, fetched from mainnet,
# so every call should match and the report shows how faithful the fork is (--verify)
# and which pairs need their entries restored or extended.
# Needs: Rust 1.91+, Stellar CLI 30.0.1. Nothing is signed or sent.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
HERE="$ROOT/examples/soroswap"
RPC=${RPC:-https://mainnet.sorobanrpc.com}
OUT=${OUT:-$ROOT/.drydock/soroswap}
NAME=${NAME:-current}
mkdir -p "$OUT"

members=()
while read -r pair; do members+=(--member "$pair"); done < "$HERE/pairs.txt"

if [ -z "${CANDIDATE:-}" ]; then
  CANDIDATE="$OUT/pair.wasm"
  stellar contract fetch --id "$(head -1 "$HERE/pairs.txt")" -o "$CANDIDATE" \
    --rpc-url "$RPC" --network-passphrase "Public Global Stellar Network ; September 2015"
fi

cd "$ROOT"
cargo build --release --quiet -p drydock
if [ -n "${REPLAY:-}" ]; then
  state=(--offline "$REPLAY")
else
  state=(--rpc "$RPC" --verify --save-fork "$OUT/$NAME.fork.json")
fi
time ./target/release/drydock check "${state[@]}" "${members[@]}" --candidate "$CANDIDATE" \
  --report "$OUT/$NAME.json" --summary "$OUT/$NAME.md"
