#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

if [[ -x "${SCRIPT_DIR}/.venv/bin/python3" ]]; then
    PYTHON_BIN="${SCRIPT_DIR}/.venv/bin/python3"
else
    PYTHON_BIN="python3"
fi

if ! command -v "${PYTHON_BIN}" >/dev/null 2>&1; then
    echo "Error: Python 3 not found. Please install Python 3 first." >&2
    exit 1
fi

if ! "${PYTHON_BIN}" -c "import PyQt5" >/dev/null 2>&1; then
    cat >&2 <<'EOF'
Error: PyQt5 is not installed for this Python environment.

Install it using your distro's package manager or run ./installer.sh:
  Debian / Ubuntu:  sudo apt install python3-pyqt5 python3-evdev
  Fedora:           sudo dnf install python3-qt5 python3-evdev
  Arch / Manjaro:   sudo pacman -S python-pyqt5 python-evdev
  openSUSE:         sudo zypper install python3-qt5 python3-evdev
  Or via venv/pip:  ./installer.sh
EOF
    exit 1
fi

# Default to XWayland (xcb) on Wayland sessions so QWidget.move() and frameless
# positioning work reliably across desktop environments.
if [[ -z "${QT_QPA_PLATFORM:-}" && "${XDG_SESSION_TYPE:-}" == "wayland" ]]; then
    export QT_QPA_PLATFORM=xcb
fi

exec "${PYTHON_BIN}" "${SCRIPT_DIR}/main.py" "$@"
