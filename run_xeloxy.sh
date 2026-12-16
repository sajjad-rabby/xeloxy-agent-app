#!/usr/bin/env bash
# XELOXY launcher (Linux/macOS) — Dream • Plan • Execute
set -euo pipefail

cd "$(dirname "$0")"

# A checkout keeps its own profile, named explicitly: the program never
# adopts a .xeloxy folder from the working directory on its own.
export XELOXY_HOME="${XELOXY_HOME:-$PWD/.xeloxy}"

# Cargo writes to <target directory>/<profile>. The launcher reads the same
# folder, so a machine that keeps its build cache elsewhere still starts the
# binary it just built.
TARGET_DIR="${CARGO_TARGET_DIR:-target}"
case "$TARGET_DIR" in
    /*) ;;
    *) TARGET_DIR="$PWD/$TARGET_DIR" ;;
esac

BIN="$TARGET_DIR/release/xeloxy"
if [ ! -x "$BIN" ]; then
    echo "[XELOXY] release binary missing - building (first run only)..."
    cargo build --release --target-dir "$TARGET_DIR" -p xeloxy
fi

echo "[XELOXY] starting on http://127.0.0.1:4173 ..."
exec "$BIN" serve --port 4173
