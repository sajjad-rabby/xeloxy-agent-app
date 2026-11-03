#!/usr/bin/env bash
# XELOXY launcher (Linux/macOS) — Dream • Plan • Execute
set -euo pipefail

cd "$(dirname "$0")"

BIN="target/release/xeloxy"
if [ ! -x "$BIN" ]; then
    echo "[XELOXY] release binary missing - building (first run only)..."
    cargo build --release -p xeloxy
fi

echo "[XELOXY] starting on http://127.0.0.1:4173 ..."
exec "$BIN" serve --port 4173
