#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DATA_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}"
DESKTOP_DIR="${DATA_DIR}/applications"
DESKTOP_FILE="${DESKTOP_DIR}/pixel-desk-cat.desktop"
ICON_DIR="${DATA_DIR}/icons/hicolor/64x64/apps"
ICON_FILE="${ICON_DIR}/pixel-desk-cat.png"
AUTOSTART_DIR="${XDG_CONFIG_HOME:-${HOME}/.config}/autostart"
AUTOSTART_FILE="${AUTOSTART_DIR}/pixel-desk-cat.desktop"
BIN="${SCRIPT_DIR}/target/release/pixel-desk-cat"

echo "==> Installing Pixel Desk Cat (Pure Rust)..."

# ---------------------------------------------------------------------------
# 1. Detect missing dependencies (Rust toolchain + wmctrl)
# ---------------------------------------------------------------------------
need_cargo=0
need_wmctrl=0

command -v cargo >/dev/null 2>&1 || need_cargo=1
command -v wmctrl >/dev/null 2>&1 || need_wmctrl=1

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
            ${sudo_cmd} apt-get install -y cargo rustc wmctrl || true
    elif command -v dnf >/dev/null 2>&1; then
        echo "==> Detected dnf. Installing dependencies..."
        ${sudo_cmd} dnf install -y cargo rust wmctrl || true
    elif command -v pacman >/dev/null 2>&1; then
        echo "==> Detected pacman. Installing dependencies..."
        ${sudo_cmd} pacman -S --needed --noconfirm rust wmctrl || true
    elif command -v zypper >/dev/null 2>&1; then
        echo "==> Detected zypper. Installing dependencies..."
        ${sudo_cmd} zypper --non-interactive install cargo rust wmctrl || true
    elif command -v xbps-install >/dev/null 2>&1; then
        echo "==> Detected xbps-install. Installing dependencies..."
        ${sudo_cmd} xbps-install -Sy cargo rust wmctrl || true
    elif command -v apk >/dev/null 2>&1; then
        echo "==> Detected apk. Installing dependencies..."
        ${sudo_cmd} apk add cargo rust wmctrl || true
    else
        echo "Note: No supported package manager detected."
    fi
}

if [[ "${need_cargo}" -eq 1 || "${need_wmctrl}" -eq 1 ]]; then
    install_system_packages
else
    echo "==> All system dependencies are already installed."
fi

if ! command -v cargo >/dev/null 2>&1; then
    echo "Error: Rust 'cargo' is required. Install via https://rustup.rs and re-run ./installer.sh." >&2
    exit 1
fi

# ---------------------------------------------------------------------------
# 2. Build optimized release binary
# ---------------------------------------------------------------------------
echo "==> Building release binary..."
(cd "${SCRIPT_DIR}" && cargo build --release)
chmod +x "${SCRIPT_DIR}/run.sh"

# ---------------------------------------------------------------------------
# 3. Export Start Menu icon & register desktop/autostart entries
# ---------------------------------------------------------------------------
mkdir -p "${ICON_DIR}"
"${BIN}" --export-icon "${ICON_FILE}"
echo "==> Installed icon: ${ICON_FILE}"

mkdir -p "${DESKTOP_DIR}"
cat > "${DESKTOP_FILE}" <<EOF
[Desktop Entry]
Type=Application
Name=Pixel Desk Cat
Comment=Ultra-lightweight pixelated Desktop Pet and Keyboard Cat
Exec="${SCRIPT_DIR}/run.sh"
Icon=${ICON_FILE}
Terminal=false
Categories=Utility;Amusement;
StartupNotify=false
EOF
chmod 644 "${DESKTOP_FILE}"
echo "==> Installed desktop launcher: ${DESKTOP_FILE}"

mkdir -p "${AUTOSTART_DIR}"
cat > "${AUTOSTART_FILE}" <<EOF
[Desktop Entry]
Type=Application
Name=Pixel Desk Cat
Comment=Ultra-lightweight pixelated Desktop Pet and Keyboard Cat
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

if ! id -nG "${USER}" 2>/dev/null | tr ' ' '\n' | grep -qx "input"; then
    echo ""
    echo "Tip: To enable global keyboard & cursor detection on Wayland while using other apps, run:"
    echo "  sudo usermod -aG input \$USER"
    echo "Then log out and log back in."
fi

echo ""
echo "==> Done! Launch 'Pixel Desk Cat' from your Start Menu or run: ${SCRIPT_DIR}/run.sh"
