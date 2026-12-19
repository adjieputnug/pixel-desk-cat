#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
VENV_DIR="${SCRIPT_DIR}/.venv"
DATA_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}"
DESKTOP_DIR="${DATA_DIR}/applications"
DESKTOP_FILE="${DESKTOP_DIR}/pixel-desk-cat.desktop"
ICON_DIR="${DATA_DIR}/icons/hicolor/64x64/apps"
ICON_FILE="${ICON_DIR}/pixel-desk-cat.png"
AUTOSTART_DIR="${XDG_CONFIG_HOME:-${HOME}/.config}/autostart"
AUTOSTART_FILE="${AUTOSTART_DIR}/pixel-desk-cat.desktop"

echo "==> Installing Pixel Desk Cat..."

# ---------------------------------------------------------------------------
# 1. Detect missing dependencies
# ---------------------------------------------------------------------------
need_python=0
need_pyqt5=0
need_evdev=0
need_wmctrl=0

if ! command -v python3 >/dev/null 2>&1; then
    need_python=1
    need_pyqt5=1
    need_evdev=1
else
    python3 -c "import PyQt5" >/dev/null 2>&1 || need_pyqt5=1
    python3 -c "import evdev" >/dev/null 2>&1 || need_evdev=1
fi

command -v wmctrl >/dev/null 2>&1 || need_wmctrl=1

# ---------------------------------------------------------------------------
# 2. Install system packages automatically if anything is missing
# ---------------------------------------------------------------------------
install_system_packages() {
    local sudo_cmd=""
    if [[ "${EUID}" -ne 0 ]]; then
        if command -v sudo >/dev/null 2>&1; then
            sudo_cmd="sudo"
        else
            echo "Note: 'sudo' not found; skipping system package install."
            return 0
        fi
    fi

    if command -v apt-get >/dev/null 2>&1; then
        echo "==> Detected apt-get. Installing dependencies..."
        ${sudo_cmd} apt-get update -y && \
            ${sudo_cmd} apt-get install -y python3 python3-venv python3-pyqt5 python3-evdev wmctrl || true
    elif command -v dnf >/dev/null 2>&1; then
        echo "==> Detected dnf. Installing dependencies..."
        ${sudo_cmd} dnf install -y python3 python3-qt5 python3-evdev wmctrl || true
    elif command -v pacman >/dev/null 2>&1; then
        echo "==> Detected pacman. Installing dependencies..."
        ${sudo_cmd} pacman -S --needed --noconfirm python python-pyqt5 python-evdev wmctrl || true
    elif command -v zypper >/dev/null 2>&1; then
        echo "==> Detected zypper. Installing dependencies..."
        ${sudo_cmd} zypper --non-interactive install python3 python3-qt5 python3-evdev wmctrl || true
    elif command -v xbps-install >/dev/null 2>&1; then
        echo "==> Detected xbps-install. Installing dependencies..."
        ${sudo_cmd} xbps-install -Sy python3 python3-PyQt5 python3-evdev wmctrl || true
    elif command -v apk >/dev/null 2>&1; then
        echo "==> Detected apk. Installing dependencies..."
        ${sudo_cmd} apk add python3 py3-pip py3-qt5 py3-evdev wmctrl || true
    else
        echo "Note: No supported package manager detected; falling back to pip venv."
    fi
}

if [[ "${need_python}" -eq 1 || "${need_pyqt5}" -eq 1 || "${need_evdev}" -eq 1 || "${need_wmctrl}" -eq 1 ]]; then
    install_system_packages
else
    echo "==> All system dependencies are already installed."
fi

if ! command -v python3 >/dev/null 2>&1; then
    echo "Error: python3 could not be found. Please install Python 3 and re-run ./installer.sh." >&2
    exit 1
fi

# ---------------------------------------------------------------------------
# 3. Create .venv (reusing system packages) & install any missing pip deps
# ---------------------------------------------------------------------------
if [[ ! -d "${VENV_DIR}" ]]; then
    python3 -m venv --system-site-packages "${VENV_DIR}"
fi

PYTHON_BIN="${VENV_DIR}/bin/python3"

if ! "${PYTHON_BIN}" -c "import PyQt5" >/dev/null 2>&1; then
    echo "==> Installing PyQt5 via pip..."
    "${VENV_DIR}/bin/pip" install --upgrade pip
    "${VENV_DIR}/bin/pip" install "PyQt5>=5.15"
fi

if ! "${PYTHON_BIN}" -c "import evdev" >/dev/null 2>&1; then
    echo "==> Installing evdev via pip..."
    "${VENV_DIR}/bin/pip" install "evdev>=1.6" || true
fi

chmod +x "${SCRIPT_DIR}/run.sh"

# ---------------------------------------------------------------------------
# 4. Generate Start Menu icon & desktop launcher
# ---------------------------------------------------------------------------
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
echo "==> Installed icon: ${ICON_FILE}"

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
echo "==> Installed desktop launcher: ${DESKTOP_FILE}"

# Enable automatic launch on desktop login (XDG Autostart)
mkdir -p "${AUTOSTART_DIR}"
cat > "${AUTOSTART_FILE}" <<EOF
[Desktop Entry]
Type=Application
Name=Pixel Desk Cat
Comment=Lightweight pixelated Desktop Pet and Keyboard Cat
Exec="${SCRIPT_DIR}/run.sh"
Icon=${ICON_FILE}
Terminal=false
Categories=Utility;Amusement;
StartupNotify=false
X-GNOME-Autostart-enabled=true
EOF
chmod 644 "${AUTOSTART_FILE}"
echo "==> Enabled autostart on login: ${AUTOSTART_FILE}"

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

# ---------------------------------------------------------------------------
# 5. Friendly note about global keyboard detection permission
# ---------------------------------------------------------------------------
if ! id -nG "${USER}" 2>/dev/null | tr ' ' '\n' | grep -qx "input"; then
    echo ""
    echo "Tip: To enable global keyboard detection while typing in other apps, run:"
    echo "  sudo usermod -aG input \$USER"
    echo "Then log out and log back in."
fi

echo ""
echo "==> Done! Launch 'Pixel Desk Cat' from your Start Menu or run: ${SCRIPT_DIR}/run.sh"
