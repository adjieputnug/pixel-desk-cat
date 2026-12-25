#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN="${SCRIPT_DIR}/target/release/pixel-desk-cat"

if [[ ! -x "${BIN}" ]]; then
    if ! command -v cargo >/dev/null 2>&1; then
        echo "Error: ${BIN} not built and 'cargo' not found. Run ./installer.sh first." >&2
        exit 1
    fi
    echo "==> Building Pixel Desk Cat (Rust release)..."
    (cd "${SCRIPT_DIR}" && cargo build --release)
fi

exec "${BIN}" "$@"
