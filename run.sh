#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# Prefer ultra-lightweight compiled Rust binary if available
if [[ -x "${SCRIPT_DIR}/target/release/pixel-desk-cat" ]]; then
    exec "${SCRIPT_DIR}/target/release/pixel-desk-cat" "$@"
fi

if [[ -x "${SCRIPT_DIR}/.venv/bin/python3" ]]; then
    PYTHON_BIN="${SCRIPT_DIR}/.venv/bin/python3"
else
    PYTHON_BIN="python3"
fi

if [[ -z "${QT_QPA_PLATFORM:-}" && "${XDG_SESSION_TYPE:-}" == "wayland" ]]; then
    export QT_QPA_PLATFORM=xcb
fi

exec "${PYTHON_BIN}" "${SCRIPT_DIR}/main.py" "$@"
