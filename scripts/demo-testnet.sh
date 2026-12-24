#!/usr/bin/env bash
# End-to-end demo on Stellar testnet.
#
#  1. Deploy a fleet manager and three demo vaults that follow its tag "stable".
#  2. Rehearse every upgrade candidate against the live vaults with drydock.
#  3. Approve the candidate that passed and publish it to the whole fleet in one
#     transaction. Show that the manager refuses a candidate nobody approved.
#
# Needs: Rust (wasm32v1-none target), Stellar CLI 30.0.1, jq, curl.
# Keys are fresh testnet identities kept in ./.demo-keys (git-ignored), funded by friendbot.
# Writes every report, saved fork and a summary with transaction hashes to .drydock/demo/.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
KEYS="$ROOT/.demo-keys"
NET=(--network testnet --config-dir "$KEYS")
OUT="$ROOT/.drydock/demo"
mkdir -p "$OUT"
# Setup commands write their errors here; the last lines are shown if the script stops.
LOG="$OUT/setup.log"
: > "$LOG"
trap 'code=$?; [ "$code" -eq 0 ] || { echo "stopped with exit code $code; last lines of $LOG:" >&2; tail -n 10 "$LOG" >&2; }' EXIT
say() { printf '\n\033[1m== %s\033[0m\n' "$*"; }
# Transaction hash from the explorer link Stellar CLI prints.
txhash() { grep -o 'tx/[0-9a-f]\{64\}' | head -1 | cut -d/ -f2; }

say "Build contracts and drydock"
./scripts/build-contracts.sh
cargo build --release --quiet -p drydock
DRYDOCK="$ROOT/target/release/drydock"

say "Testnet identities"
for id in drydock-admin drydock-checker; do
  if ! stellar keys address "$id" --config-dir "$KEYS" > /dev/null 2>&1; then
    stellar keys generate "$id" --fund "${NET[@]}" > /dev/null 2>> "$LOG"
  fi
done
ADMIN=$(stellar keys address drydock-admin --config-dir "$KEYS")
CHECKER=$(stellar keys address drydock-checker --config-dir "$KEYS")
echo "admin   $ADMIN"
echo "checker $CHECKER"

say "Upload v1 and deploy the fleet manager"
V1=$(stellar contract upload --wasm artifacts/demo-vault/v1.wasm --source drydock-admin "${NET[@]}" 2>> "$LOG")
MANAGER=$(stellar contract deploy --wasm artifacts/fleet-manager/fleet-manager.wasm \
  --source drydock-admin "${NET[@]}" -- --admin "$ADMIN" --checker "$CHECKER" 2>> "$LOG")
stellar contract invoke --id "$MANAGER" --source drydock-admin "${NET[@]}" -- \
  create_tag --tag stable --wasm_hash "$V1" > /dev/null 2>> "$LOG"
echo "manager $MANAGER"
echo "v1      $V1"

say "Spawn three vaults on tag \"stable\" (balances 100, 250, 1000)"
i=0
VAULTS=()
for balance in 100 250 1000; do
  i=$((i + 1))
  salt=$(printf '%064x' "$(( $(date +%s) * 10 + i ))")
  args=$(jq -nc --arg owner "$ADMIN" --arg b "$balance" \
    '[{"address": $owner}, {"i128": {"hi": 0, "lo": ($b | tonumber)}}, {"u32": 100}]')
  member=$(stellar contract invoke --id "$MANAGER" --source drydock-admin "${NET[@]}" -- \
    spawn --tag stable --salt "$salt" --constructor_args "$args" 2>> "$LOG" | tr -d '"')
  VAULTS+=("$member")
  echo "vault $i  $member  balance $balance"
done

say "Extend the fleet's entries by about 60 days (testnet entries archive after ~7)"
# A maintained fleet keeps these alive; drydock warns when any is within 7 days of archiving.
KEEP=1036800
keep() {
  stellar contract extend "$@" --ledgers-to-extend "$KEEP" --source drydock-admin "${NET[@]}" \
    >> "$OUT/extend.log" 2>&1 || { tail -n 5 "$OUT/extend.log"; exit 1; }
}
POSITION_KEY=$(echo '{"vec":[{"symbol":"Position"}]}' | stellar xdr encode --type ScVal --input json --output single-base64)
for member in "${VAULTS[@]}"; do
  keep --id "$member"
  keep --id "$member" --key-xdr "$POSITION_KEY"
done
keep --wasm-hash "$V1"
keep --id "$MANAGER"
for key in '{"executable_tag":"stable"}' '{"vec":[{"symbol":"Members"},{"string":"stable"}]}'; do
  keep --id "$MANAGER" --key-xdr "$(echo "$key" | stellar xdr encode --type ScVal --input json --output single-base64)"
done
echo "vault instances and balances, v1 code, the manager, its tag and member list: +$KEEP ledgers"

say "Rehearse every candidate against the live vaults"
CANDIDATES=()
for candidate in v2-compatible v2-enum-reorder v2-key-rename v2-required-field v2-fee-regression v2-auth-regression; do
  set +e
  "$DRYDOCK" check --manager "$MANAGER" --tag stable \
    --candidate "artifacts/demo-vault/$candidate.wasm" \
    --scenarios examples/demo-vault.toml --verify \
    --report "$OUT/$candidate.json" --save-fork "$OUT/$candidate.fork.json" > "$OUT/$candidate.txt"
  code=$?
  set -e
  printf '%-22s %s\n' "$candidate" "$(grep '^Verdict' "$OUT/$candidate.txt")"
  [ "$code" -le 1 ] || { cat "$OUT/$candidate.txt"; exit "$code"; }
  CANDIDATES+=("$candidate")
done

say "Publishing a blocked candidate is refused on chain (no approval)"
BAD=$(stellar contract upload --wasm artifacts/demo-vault/v2-fee-regression.wasm --source drydock-admin "${NET[@]}" 2>> "$LOG")
if stellar contract invoke --id "$MANAGER" --source drydock-admin "${NET[@]}" -- \
  upgrade --tag stable --to "$BAD" > "$OUT/refused.txt" 2>&1; then
  echo "unexpected: upgrade went through"; exit 1
fi
REFUSED=$(grep -o 'Error(Contract, #[0-9]*)' "$OUT/refused.txt" | head -1)
echo "$REFUSED (NoApproval)"

say "Approve the passing candidate and publish it to the whole fleet"
REPORT="$OUT/v2-compatible.json"
GOOD=$(stellar contract upload --wasm artifacts/demo-vault/v2-compatible.wasm --source drydock-admin "${NET[@]}" 2>> "$LOG")
[ "$GOOD" = "$(jq -r .candidate_wasm "$REPORT")" ] || { echo "uploaded hash differs from the rehearsed one"; exit 1; }
# drydock approve refuses blocked reports and signs through Stellar CLI with the checker key.
"$DRYDOCK" approve --report "$REPORT" --source drydock-checker -- --config-dir "$KEYS" > "$OUT/approve.txt" 2>&1 \
  || { cat "$OUT/approve.txt"; exit 1; }
APPROVE_TX=$(txhash < "$OUT/approve.txt")
echo "approved  tx $APPROVE_TX"
stellar contract invoke --id "$MANAGER" --source drydock-admin "${NET[@]}" -- \
  upgrade --tag stable --to "$GOOD" > "$OUT/upgrade.txt" 2>&1 || { cat "$OUT/upgrade.txt"; exit 1; }
UPGRADE_TX=$(txhash < "$OUT/upgrade.txt")
echo "upgraded  tx $UPGRADE_TX"
keep --wasm-hash "$GOOD"
keep --id "$MANAGER" --key-xdr "$(echo '{"vec":[{"symbol":"Release"},{"string":"stable"}]}' \
  | stellar xdr encode --type ScVal --input json --output single-base64)"

say "Every vault now runs the new code with its state intact"
for member in $(stellar contract invoke --id "$MANAGER" --source drydock-admin "${NET[@]}" --send=no -- \
  members --tag stable 2>> "$LOG" | jq -r '.[]'); do
  v=$(stellar contract invoke --id "$member" --source drydock-admin "${NET[@]}" --send=no -- version 2>> "$LOG")
  b=$(stellar contract invoke --id "$member" --source drydock-admin "${NET[@]}" --send=no -- balance 2>> "$LOG")
  echo "$member  version $v  balance $b"
done

jq -n --arg manager "$MANAGER" --arg admin "$ADMIN" --arg checker "$CHECKER" --arg v1 "$V1" \
  --arg good "$GOOD" --arg bad "$BAD" --arg refused "$REFUSED" \
  --arg approve_tx "$APPROVE_TX" --arg upgrade_tx "$UPGRADE_TX" \
  --arg at "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
  --arg run "${GITHUB_RUN_ID:+$GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID}" \
  --args '{network: "testnet", at: $at, manager: $manager, tag: "stable", admin: $admin,
    checker: $checker, v1: $v1, vaults: $ARGS.positional, passing_candidate: $good,
    refused: {wasm: $bad, error: $refused}, approve_tx: $approve_tx, upgrade_tx: $upgrade_tx}
    + if $run == "" then {} else {run: $run} end' \
  "${VAULTS[@]}" > "$OUT/demo.json"
echo
echo "Reports, saved forks and demo.json: $OUT"
