#!/usr/bin/env bash
# Build the fleet manager and every demo-vault candidate into artifacts/.
# Needs: Rust with the wasm32v1-none target, Stellar CLI 30.0.1.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/artifacts"
TMP="$(mktemp -d)"
trap 'rm -rf "${TMP:?}"' EXIT
mkdir -p "$OUT/demo-vault" "$OUT/fleet-manager" "$OUT/adversarial"
cd "$ROOT/contracts"

build() { # build <package> <features or ""> <dest>
  local pkg=$1 features=$2 dest=$3
  local args=(--package "$pkg" --out-dir "$TMP")
  if [ -n "$features" ]; then args+=(--features "$features"); fi
  if ! stellar contract build "${args[@]}" > "$TMP/build.log" 2>&1; then
    cat "$TMP/build.log" >&2
    exit 1
  fi
  mv "$TMP/${pkg//-/_}.wasm" "$dest"
  printf '%-48s %s\n' "${dest#"$ROOT"/}" "$(shasum -a 256 "$dest" | cut -c1-16)"
}

build demo-vault "" "$OUT/demo-vault/v1.wasm"
for candidate in v2-compatible v2-enum-reorder v2-key-rename v2-required-field v2-fee-regression v2-auth-regression; do
  build demo-vault "$candidate" "$OUT/demo-vault/$candidate.wasm"
done
build fleet-manager "" "$OUT/fleet-manager/fleet-manager.wasm"
# Not a demo candidate: crates/drydock/tests/adversarial.rs checks that it is blocked.
build demo-vault adversarial-retype "$OUT/adversarial/retype.wasm"
