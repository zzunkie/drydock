#!/usr/bin/env bash
# Copy the last testnet demo run (.drydock/demo) into web/public/demo, where the web page
# reads it. Files are copied byte for byte: the page checks the passing report's SHA-256
# against the hash the fleet manager stored on chain.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SRC="$ROOT/.drydock/demo"
DEST="$ROOT/web/public/demo"
[ -f "$SRC/demo.json" ] || { echo "no demo run in $SRC; run scripts/demo-testnet.sh first"; exit 1; }
mkdir -p "$DEST"
rm -f "$DEST"/*.json
cp "$SRC"/demo.json "$SRC"/v2-*.json "$DEST"/
ls "$DEST"
