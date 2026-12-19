#!/usr/bin/env bash
# Build two upgrade candidates of Soroswap's pair contract from its public source
# (github.com/soroswap/core, Apache-2.0), pinned to the commit below:
#
#   pair-sdk30.wasm               the pair ported from soroban-sdk 20.2 to 30.1, storage unchanged
#   pair-sdk30-contracttype.wasm  the same port with the pair's DataKey rewritten as a
#                                 #[contracttype] enum, the way current examples write storage keys
#
# The two patches in this directory are the whole change. Output goes to .drydock/soroswap/.
# Needs: git, Rust 1.91+ with the wasm32v1-none target.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
HERE="$ROOT/examples/soroswap"
OUT=${OUT:-$ROOT/.drydock/soroswap}
SRC="$OUT/soroswap-core"
COMMIT=2adfed2e30cdc37a9d783509be3f89c84b7a1186
mkdir -p "$OUT"

if [ ! -d "$SRC/.git" ]; then
  git clone --quiet https://github.com/soroswap/core "$SRC"
fi
git -C "$SRC" fetch --quiet origin "$COMMIT"
git -C "$SRC" checkout --quiet --force "$COMMIT"
git -C "$SRC" clean --quiet -fdx contracts/pair contracts/factory-interface

build() {
  cargo build --quiet --release --target wasm32v1-none \
    --manifest-path "$SRC/contracts/pair/Cargo.toml" --target-dir "$OUT/target"
  cp "$OUT/target/wasm32v1-none/release/soroswap_pair.wasm" "$OUT/$1"
  echo "$1 $(shasum -a 256 "$OUT/$1" | cut -d' ' -f1)"
}

git -C "$SRC" apply "$HERE/port-sdk30.patch"
build pair-sdk30.wasm
git -C "$SRC" apply "$HERE/contracttype-keys.patch"
build pair-sdk30-contracttype.wasm
