#!/usr/bin/env bash
# Check the recorded evidence in this repository with the prebuilt CLI: no Rust, no keys,
# nothing signed or sent. Prints one line per check and exits 1 if any of them fails.
#
# Needs: bash, curl, jq, python3, on Linux x86_64 (glibc 2.34 or newer) or macOS on Apple
# silicon. To use a build of your own instead of the release, set DRYDOCK=<path to drydock>
# and CANDIDATES=<folder with the demo vault Wasm files, for example artifacts/demo-vault>.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
for tool in curl jq python3; do
  command -v "$tool" > /dev/null || { echo "verify.sh needs $tool"; exit 2; }
done
WORK=$(mktemp -d) || exit 2
trap 'rm -rf "${WORK:?}"' EXIT

DEMO=web/public/demo
SOROSWAP=examples/soroswap/recorded
AQUARIUS=examples/aquarius/recorded
K2=examples/k2/recorded
RELEASE=https://github.com/zzunkie/drydock/releases/latest/download
RPC=https://soroban-testnet.stellar.org
HORIZON=https://horizon-testnet.stellar.org
MANAGER=$(jq -r .manager $DEMO/demo.json)
GOOD=$(jq -r .passing_candidate $DEMO/demo.json)

passed=0 failed=0
section() { printf '\n%s\n' "$1"; }
check() { # description, command...
  local what=$1
  shift
  if "$@" > "$WORK/log" 2>&1; then
    passed=$((passed + 1)) && echo "  ok    $what"
  else
    failed=$((failed + 1)) && echo "  FAIL  $what"
    tail -n 5 "$WORK/log" | cut -c1-300 | sed 's/^/          /'
  fi
}
sha() { python3 -c 'import hashlib, sys; print(hashlib.sha256(open(sys.argv[1], "rb").read()).hexdigest())' "$1"; }
exits() { # wanted exit code, command...
  local want=$1 got=0
  shift
  "$@" || got=$?
  [ "$got" -eq "$want" ] || { echo "exit code $got, expected $want"; return 1; }
}
refuses() { # text the refusal must contain, command...
  local text=$1 out
  shift
  if out=$("$@" 2>&1); then echo "accepted: $out"; return 1; fi
  echo "$out"
  grep -q "$text" <<< "$out"
}

section "Release"
release() {
  local cli
  cli="drydock-$(uname -s)-$(uname -m).tar.gz"
  for f in "$cli" demo-vault-candidates.tar.gz SHA256SUMS; do
    curl -fsSL --retry 2 "$RELEASE/$f" -o "$WORK/$f" || return 1
  done
  for f in "$cli" demo-vault-candidates.tar.gz; do
    [ "$(awk -v f="$f" '$2 == f {print $1}' "$WORK/SHA256SUMS")" = "$(sha "$WORK/$f")" ] || { echo "$f does not match SHA256SUMS"; return 1; }
    tar -xzf "$WORK/$f" -C "$WORK" || return 1
  done
}
if [ -z "${DRYDOCK:-}" ]; then
  check "download the CLI and the candidates, and match their checksums" release
  DRYDOCK="$WORK/drydock"
fi
CANDIDATES=${CANDIDATES:-$WORK/demo-vault}
[ -x "$DRYDOCK" ] || { echo "no drydock binary for $(uname -s) $(uname -m); build it and set DRYDOCK and CANDIDATES"; exit 2; }

section "Six candidates on the recorded testnet state, offline"
demo() { # candidate, more arguments for drydock check
  local c=$1
  shift
  "$DRYDOCK" check --offline "$DEMO/$c.fork.json" --manager "$MANAGER" --tag stable \
    --candidate "$CANDIDATES/$c.wasm" --scenarios examples/demo-vault.toml \
    --report "$WORK/$c.json" "$@"
}
verdicts() { jq -r '[.members[].verdict] | join(" ")' "$1"; }
replays() { # candidate, exit code, verdicts on the vaults holding 100, 250 and 1,000
  exits "$2" demo "$1" || return 1
  [ "$(jq -r .candidate_wasm "$WORK/$1.json")" = "$(jq -r .candidate_wasm "$DEMO/$1.json")" ] || { echo "not the recorded candidate"; return 1; }
  [ "$(verdicts "$WORK/$1.json")" = "$3" ] && [ "$(verdicts "$DEMO/$1.json")" = "$3" ]
}
check "v2-compatible       pass  pass  pass" replays v2-compatible 0 "info info info"
check "v2-enum-reorder     pass  pass  pass" replays v2-enum-reorder 0 "info info info"
check "v2-key-rename       block block block" replays v2-key-rename 1 "block block block"
check "v2-required-field   block block block" replays v2-required-field 1 "block block block"
check "v2-fee-regression   pass  pass  block" replays v2-fee-regression 1 "info info block"
check "v2-auth-regression  block block block" replays v2-auth-regression 1 "block block block"

section "Attempts to get past the check, offline"
one_member() {
  exits 1 demo v2-fee-regression --member "$(jq -r '.vaults[0]' $DEMO/demo.json)" || return 1
  [ "$(verdicts "$WORK/v2-fee-regression.json")" = "info info block" ]
}
no_calls() {
  echo 'include_getters = false' > "$WORK/empty.toml"
  refuses "nothing was compared" "$DRYDOCK" check --offline "$DEMO/v2-key-rename.fork.json" \
    --manager "$MANAGER" --tag stable --candidate "$CANDIDATES/v2-key-rename.wasm" \
    --scenarios "$WORK/empty.toml" --report "$WORK/empty.json"
}
cut_report() {
  jq '.members |= .[:1]' "$WORK/v2-compatible.json" > "$WORK/cut.json" || return 1
  refuses "1 of the 3 members" "$DRYDOCK" approve --report "$WORK/cut.json" --source nobody
}
check "naming only the vault that passes still rehearses all three" one_member
check "a rehearsal that makes no calls gives no verdict" no_calls
check "a blocked report cannot be approved" \
  refuses "blocks this upgrade" "$DRYDOCK" approve --report "$DEMO/v2-fee-regression.json" --source nobody
check "a report with two members removed cannot be approved" cut_report

section "On testnet, read-only"
served() {
  curl -fsSL --retry 2 https://drydock-nu.vercel.app/demo/v2-compatible.json -o "$WORK/served.json" || return 1
  [ "$(sha "$WORK/served.json")" = "$REPORT" ]
}
# The manager's Release("stable") entry, read from RPC, must hold the candidate and report hashes.
release_record() {
  python3 - "$MANAGER" > "$WORK/request.json" <<'PY' || return 1
import base64, json, struct, sys
contract = base64.b32decode(sys.argv[1])[1:33]
text = lambda kind, b: struct.pack(">II", kind, len(b)) + b + bytes(-len(b) % 4)
key = (struct.pack(">II", 6, 1) + contract  # contract data of a contract
       + struct.pack(">III", 16, 1, 2) + text(15, b"Release") + text(14, b"stable")
       + struct.pack(">I", 1))  # persistent
print(json.dumps({"jsonrpc": "2.0", "id": 1, "method": "getLedgerEntries",
                  "params": {"keys": [base64.b64encode(key).decode()]}}))
PY
  curl -fsSL --retry 2 -H 'Content-Type: application/json' -d @"$WORK/request.json" "$RPC" -o "$WORK/entry.json" || return 1
  jq -er '.result.entries[0].xdr' "$WORK/entry.json" | holds "$GOOD" "$REPORT"
}
holds() { # hashes that must all appear in the base64 XDR on stdin
  python3 -c 'import base64, sys
data = base64.b64decode(sys.stdin.read())
missing = [h for h in sys.argv[1:] if bytes.fromhex(h) not in data]
sys.exit("not found: " + ", ".join(missing) if missing else 0)' "$@"
}
transaction() { # hash, hashes its envelope must hold
  local tx=$1
  shift
  curl -fsSL --retry 2 "$HORIZON/transactions/$tx" -o "$WORK/tx.json" || return 1
  jq -e .successful "$WORK/tx.json" && jq -er .envelope_xdr "$WORK/tx.json" | holds "$@"
}
fleet_runs() {
  "$DRYDOCK" fleet --rpc "$RPC" --manager "$MANAGER" --tag stable > "$WORK/fleet.json" || return 1
  jq -e --arg h "$GOOD" '.tag.wasm_hash == $h
    and (.members | length == 3 and all(.executable.kind == "follows_tag"))' "$WORK/fleet.json"
}
live() {
  exits 1 "$DRYDOCK" check --rpc "$RPC" --manager "$MANAGER" --tag stable --verify \
    --candidate "$CANDIDATES/v2-fee-regression.wasm" --scenarios examples/demo-vault.toml \
    --report "$WORK/live.json" --save-fork "$WORK/live.fork.json" || return 1
  [ "$(verdicts "$WORK/live.json")" = "info info block" ] &&
    jq -e '[.members[].verified] | (map(.calls) | add) == 24 and (map(.matched) | add) == 24' "$WORK/live.json"
}
REPORT=$(sha $DEMO/v2-compatible.json)
check "the web page serves the approved report, byte for byte" served
check "the approval transaction succeeded and carries the report's hash" \
  transaction "$(jq -r .approve_tx $DEMO/demo.json)" "$REPORT" "$GOOD"
check "the upgrade transaction succeeded and carries the candidate's hash" \
  transaction "$(jq -r .upgrade_tx $DEMO/demo.json)" "$GOOD"
check "the fleet manager stores both hashes in its release record" release_record
check "all three vaults follow the tag, and it runs the approved code" fleet_runs
check "a live rehearsal blocks the fee change; 24 of 24 calls match the network" live

section "Soroswap on mainnet: 232 pairs, 334 transactions, offline"
recorded() { # run, pairs blocked, transactions blocked, transactions that match the chain
  gunzip -c "$SOROSWAP/$1.json.gz" | jq -e --argjson p "$2" --argjson t "$3" --argjson r "$4" '
    def blocked: map(select(.verdict == "block")) | length;
    (.members | length == 232 and blocked == $p)
    and (.transactions | length == 334 and blocked == $t and (map(select(.reproduced)) | length) == $r)
    and ([.members[].verified] | (map(.calls) | add) == 2320 and (map(.matched) | add) == 2320)'
}
# Two pairs and three of their transactions, run again from the saved fork.
soroswap() { # run, exit code, verdict of every transaction
  gunzip -c "$SOROSWAP/$1.fork.json.gz" > "$WORK/$1.fork.json" || return 1
  exits "$2" "$DRYDOCK" check --offline "$WORK/$1.fork.json" \
    --member CATUJXDUO7SSSTAKSUV5YU6RSTB4B5AVIHQDV26QTCXOB46T6SLMWNMY \
    --member CAM7DY53G63XA4AJRS24Z6VFYAFSSF76C3RZ45BE5YU3FQS5255OOABP \
    --tx 1e99e40310b9dba45216cd86a0c12f6068e79651d3a531da1f17e5945f0eef9a \
    --tx 4de0c53df981c17ba126e1aa68bb758416762a8fd5a02afc4a3933e5eb86d17e \
    --tx cf4a5de1ab59069b988ee9c25bcf8c8f6a736713f0ecd9c25cf32903635412d8 \
    --candidate "$SOROSWAP/pair-$1.wasm" --report "$WORK/$1.json" || return 1
  jq -e --arg v "$3" --arg h "$(gunzip -c "$SOROSWAP/$1.json.gz" | jq -r .candidate_wasm)" '
    .candidate_wasm == $h and (.members | length == 2 and all(.verdict == $v))
    and (.transactions | length == 3 and all(.verdict == $v and .reproduced))' "$WORK/$1.json"
}
check "recorded control:        0 pairs,   0 transactions blocked, 297 match the chain" recorded current 0 0 297
check "recorded SDK 30 port:    0 pairs,   0 transactions blocked, 299 match the chain" recorded sdk30 0 0 299
check "recorded rewritten keys: 232 pairs, 334 transactions blocked, 299 match the chain" recorded sdk30-contracttype 232 334 299
check "rerun on two pairs: the SDK 30 port passes, with three transactions" soroswap sdk30 0 info
check "rerun on two pairs: rewritten keys are blocked, with three transactions" soroswap sdk30-contracttype 1 block

if [ -f "$AQUARIUS/key-rename.fork.json.gz" ]; then
  section "Aquarius on mainnet: 32 upgradeable pools, offline"
  # The candidate is the pools' own Wasm, taken from the saved fork, with one byte changed.
  renamed_key() {
    gunzip -c "$AQUARIUS/key-rename.fork.json.gz" > "$WORK/aquarius.fork.json" || return 1
    python3 - "$WORK/aquarius.fork.json" "$WORK/key-rename.wasm" <<'PY' || return 1
import json, sys
current = "ba2e2579b70bb3bf1df0ce47908b4c490bb17a926d3836fd5fc033e598b556b5"
entries = json.load(open(sys.argv[1]))["snapshot"]["ledger_entries"]
codes = [e["entry"]["data"].get("contract_code") for e in entries]
wasm = bytes.fromhex(next(c["code"] for c in codes if c and c["hash"] == current))
assert wasm.count(b"ReserveAReserveB") == 1
open(sys.argv[2], "wb").write(wasm.replace(b"ReserveAReserveB", b"ReserveXReserveB"))
PY
    members=()
    while read -r pool; do members+=(--member "$pool"); done < examples/aquarius/pools.txt
    exits 1 "$DRYDOCK" check --offline "$WORK/aquarius.fork.json" "${members[@]}" \
      --candidate "$WORK/key-rename.wasm" --report "$WORK/aquarius.json" || return 1
    jq -e '.spec_identical and (.members | length == 32 and all(.verdict == "block"))' "$WORK/aquarius.json"
  }
  check "one renamed storage key: identical spec, 32 of 32 pools blocked" renamed_key
fi

section "K2 on mainnet: five debt tokens, offline"
# The build the tokens ran until December 19, 2026, from a public archive of mainnet's Wasm files.
PREVIOUS=b4f4256cea989f83831193b1a59a713542f76fe0216061ad31fd36e62094790a
ARCHIVE=https://raw.githubusercontent.com/stellar-experimental/contract-wasms/78a595f46a94c36010e5c4860e80db66d2f50adb/contracts
rollback() {
  curl -fsSL --retry 2 "$ARCHIVE/$PREVIOUS.wasm" -o "$WORK/k2.wasm" || return 1
  [ "$(sha "$WORK/k2.wasm")" = "$PREVIOUS" ] || { echo "the download does not match its hash"; return 1; }
  gunzip -c "$K2/previous.fork.json.gz" > "$WORK/k2.fork.json" || return 1
  members=()
  while read -r token; do members+=(--member "$token"); done < examples/k2/tokens.txt
  exits 1 "$DRYDOCK" check --offline "$WORK/k2.fork.json" "${members[@]}" \
    --candidate "$WORK/k2.wasm" --report "$WORK/k2.json" || return 1
  jq -e '.interface == [] and (.members | length == 5 and all(.verdict == "block"))' "$WORK/k2.json"
}
check "the build they ran before: same functions, 5 of 5 tokens blocked" rollback

printf '\n%d passed, %d failed\n' "$passed" "$failed"
[ "$failed" -eq 0 ]
