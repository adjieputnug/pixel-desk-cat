#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
VENV_DIR="${SCRIPT_DIR}/.venv"
DESKTOP_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}/applications"
DESKTOP_FILE="${DESKTOP_DIR}/pixel-desk-cat.desktop"

echo "Setting up Pixel Desk Cat in ${SCRIPT_DIR}..."

if ! command -v python3 >/dev/null 2>&1; then
    echo "Error: python3 is required but not installed." >&2
    exit 1
fi

if [[ ! -d "${VENV_DIR}" ]]; then
    python3 -m venv --system-site-packages "${VENV_DIR}"
fi

PYTHON_BIN="${VENV_DIR}/bin/python3"

if ! "${PYTHON_BIN}" -c "import PyQt5" >/dev/null 2>&1; then
    echo "Installing PyQt5 into .venv..."
    "${VENV_DIR}/bin/pip" install --upgrade pip
    "${VENV_DIR}/bin/pip" install "PyQt5>=5.15"
fi

if ! "${PYTHON_BIN}" -c "import evdev" >/dev/null 2>&1; then
    echo "Installing evdev into .venv..."
    "${VENV_DIR}/bin/pip" install "evdev>=1.6" || true
fi

chmod +x "${SCRIPT_DIR}/run.sh"

mkdir -p "${DESKTOP_DIR}"
cat > "${DESKTOP_FILE}" <<EOF
[Desktop Entry]
Type=Application
Name=Pixel Desk Cat
Comment=Lightweight pixelated Desktop Pet and Keyboard Cat
Exec="${SCRIPT_DIR}/run.sh"
Terminal=false
Categories=Utility;Amusement;
StartupNotify=false
EOF

echo "Installed desktop launcher: ${DESKTOP_FILE}"
echo "Done! Launch with: ${SCRIPT_DIR}/run.sh"
