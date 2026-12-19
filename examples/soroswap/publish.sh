#!/usr/bin/env bash
# Summarize the recorded Soroswap runs in examples/soroswap/recorded/ for the web page:
# per run the verdict counts, the fidelity check, and each pair's verdict with its first
# findings. Writes web/public/mainnet/soroswap.json.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
REC="$ROOT/examples/soroswap/recorded"
DEST="$ROOT/web/public/mainnet"
mkdir -p "$DEST"

run() { # id, label, change
  jq -c --arg id "$1" --arg label "$2" --arg change "$3" '{
    id: $id, label: $label, change: $change,
    ledger, state_source, current_wasm, candidate_wasm, spec_identical, calls, verdict,
    counts: (reduce .members[] as $m ({pass: 0, warn: 0, block: 0};
      .[if $m.verdict == "info" then "pass" else $m.verdict end] += 1)),
    fidelity: ([.members[].verified // empty] | {calls: (map(.calls) | add), matched: (map(.matched) | add), moved: (map(.moved // 0) | add)}),
    members: [.members[] | {
      a: .address, v: .verdict,
      f: [.findings[] | select(.severity != "info") | {s: .severity, c: .call, w: .what, b: .before, x: .after}][0:3],
      n: ([.findings[] | select(.severity != "info")] | length)
    }]
  }' "$REC/$1.json"
}

{
  run current "The code the pairs run now" "the deployed pair Wasm, rehearsed against itself"
  run sdk30 "Ported to soroban-sdk 30" "port-sdk30.patch: soroban-sdk 20.2 to 30.1, storage layout unchanged"
  run sdk30-contracttype "Port with contracttype storage keys" "contracttype-keys.patch: DataKey rewritten as a #[contracttype] enum"
} | jq -s '{factory: "CA4HEQTL2WPEUYKYKCDOHCDNIV4QHNJ7EL4J4NQ6VADP7SYHVRYZ7AW2", runs: .}' > "$DEST/soroswap.json"
ls -l "$DEST/soroswap.json"
