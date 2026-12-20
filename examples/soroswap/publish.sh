#!/usr/bin/env bash
# Summarize the recorded Soroswap runs in examples/soroswap/recorded/ for the web page:
# per run the verdict counts, the fidelity check, the change in metered CPU instructions
# and estimated fees over calls that succeed on both, and each pair's verdict with its
# first findings, and the replayed transactions with their verdicts. Writes
# web/public/mainnet/soroswap.json.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
REC=${REC:-$ROOT/examples/soroswap/recorded}
DEST=${DEST:-$ROOT/web/public/mainnet}
mkdir -p "$DEST"

report() { # id: the report, gzipped or not
  if [ -f "$REC/$1.json.gz" ]; then gunzip -c "$REC/$1.json.gz"; else cat "$REC/$1.json"; fi
}

run() { # id, label, change
  report "$1" | jq -c --arg id "$1" --arg label "$2" --arg change "$3" '
  def spread: if length == 0 then null else
      (map(.p) | sort) as $p | (map(.f) | sort) as $f
      | {calls: length, pct: {min: $p[0], median: $p[length / 2 | floor], max: $p[-1]},
         fee: {min: $f[0], median: $f[length / 2 | floor], max: $f[-1]}}
    end;
  def costs: [.[]
      | select(.current.cost and .candidate.cost and (.current.outcome | has("Ok"))
          and (.candidate.outcome | has("Ok")) and .current.cost.instructions > 0)
      | {p: ((.candidate.cost.instructions - .current.cost.instructions) * 100 / .current.cost.instructions),
         f: (.candidate.cost.fee - .current.cost.fee)}] | spread;
  def cut: if type == "string" and length > 240 then .[0:240] + "…" else . end;
  def tally: reduce .[] as $x ({pass: 0, warn: 0, block: 0};
      .[if $x.verdict == "info" then "pass" else $x.verdict end] += 1);
  {
    id: $id, label: $label, change: $change,
    ledger, state_source, current_wasm, candidate_wasm, spec_identical, calls, verdict,
    counts: (.members | tally),
    fidelity: ([.members[].verified // empty] | {calls: (map(.calls) | add), matched: (map(.matched) | add), moved: (map(.moved // 0) | add)}),
    cost: ([.members[].calls[]] | costs),
    transactions: ((.transactions // []) as $t | if ($t | length) == 0 then null else {
      n: ($t | length),
      reproduced: ([$t[] | select(.reproduced)] | length),
      first_ledger: ($t | map(.ledger) | min), last_ledger: ($t | map(.ledger) | max),
      counts: ($t | tally),
      cost: ($t | costs),
      list: [$t[] | {
        h: .hash, l: .ledger, c: .contract, fn: .function, v: .verdict, r: .reproduced,
        d: ((.differs_from_chain // []) | map(cut)), m: .members,
        f: [.findings[] | select(.severity != "info") | {s: .severity, w: .what, b: (.before | cut), x: (.after | cut)}][0:3],
        n: ([.findings[] | select(.severity != "info")] | length)
      }]
    } end),
    members: [.members[] | {
      a: .address, v: .verdict,
      f: [.findings[] | select(.severity != "info") | {s: .severity, c: .call, w: .what, b: (.before | cut), x: (.after | cut)}][0:3],
      n: ([.findings[] | select(.severity != "info")] | length)
    }]
  }'
}

{
  run current "The code the pairs run now" "the deployed pair Wasm, rehearsed against itself"
  run sdk30 "Ported to soroban-sdk 30" "port-sdk30.patch: soroban-sdk 20.2 to 30.1, storage layout unchanged"
  run sdk30-contracttype "Port with contracttype storage keys" "contracttype-keys.patch: DataKey rewritten as a #[contracttype] enum"
} | jq -s '{factory: "CA4HEQTL2WPEUYKYKCDOHCDNIV4QHNJ7EL4J4NQ6VADP7SYHVRYZ7AW2", runs: .}' > "$DEST/soroswap.json"
ls -l "$DEST/soroswap.json"
