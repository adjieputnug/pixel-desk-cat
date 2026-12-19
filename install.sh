#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
VENV_DIR="${SCRIPT_DIR}/.venv"
DATA_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}"
DESKTOP_DIR="${DATA_DIR}/applications"
DESKTOP_FILE="${DESKTOP_DIR}/pixel-desk-cat.desktop"
ICON_DIR="${DATA_DIR}/icons/hicolor/64x64/apps"
ICON_FILE="${ICON_DIR}/pixel-desk-cat.png"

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

# Generate Start Menu icon from the built-in pixel sprite
mkdir -p "${ICON_DIR}"
(
    cd "${SCRIPT_DIR}"
    QT_QPA_PLATFORM=offscreen "${PYTHON_BIN}" -c "
import sys
from PyQt5.QtWidgets import QApplication
import sprites
app = QApplication(sys.argv)
pm = sprites.create_tray_icon('orange_white').pixmap(64, 64)
if not pm.save('${ICON_FILE}', 'PNG'):
    raise SystemExit('Failed to save icon')
"
)
echo "Installed icon: ${ICON_FILE}"

mkdir -p "${DESKTOP_DIR}"
cat > "${DESKTOP_FILE}" <<EOF
[Desktop Entry]
Type=Application
Name=Pixel Desk Cat
Comment=Lightweight pixelated Desktop Pet and Keyboard Cat
Exec="${SCRIPT_DIR}/run.sh"
Icon=${ICON_FILE}
Terminal=false
Categories=Utility;Amusement;
StartupNotify=false
EOF
chmod 644 "${DESKTOP_FILE}"
echo "Installed desktop launcher: ${DESKTOP_FILE}"

# Refresh icon and desktop menu caches when available
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "${DATA_DIR}/icons/hicolor" >/dev/null 2>&1 || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "${DESKTOP_DIR}" >/dev/null 2>&1 || true
fi
if command -v kbuildsycoca6 >/dev/null 2>&1; then
    kbuildsycoca6 --noincremental >/dev/null 2>&1 || true
elif command -v kbuildsycoca5 >/dev/null 2>&1; then
    kbuildsycoca5 --noincremental >/dev/null 2>&1 || true
fi

echo "Done! Launch from your application menu or run: ${SCRIPT_DIR}/run.sh"
