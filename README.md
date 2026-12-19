# Pixel Desk Cat

A lightweight, pixelated **Desktop Pet & Keyboard Cat** for Linux built with Python 3 and PyQt5. Works on both **X11** and **Wayland** desktop environments across Linux distributions.

## Cat Models

Switch between 7 built-in pixel-art cats anytime from the right-click menu or system tray icon (your choice is saved automatically in `~/.config/pixel-desk-cat/config.json`):

| ID | Name |
| --- | --- |
| `orange_white` | Orange White Cat *(default)* |
| `white_gray` | White Gray Cat |
| `black` | Black Cat |
| `orange` | Orange Cat |
| `white_calico` | White Calico Cat |
| `black_calico` | Black Calico Cat |
| `black_white` | Black White Cat |

## Features

- **Keyboard Cat mode (default):** Sits behind a mini pixel desk and keyboard, taps paws as you type (both paws on `Space`/`Enter`), blinks periodically, counts session taps, and naps after 30 seconds of inactivity.
- **Desktop Pet (Roam) mode:** Walks, sits, blinks, naps, and **jumps onto & perches on open windows/dialogs by default** (with smooth parabolic arcs and gentle gravity when dropped or when a window moves/closes).
- **Tray-only overlay:** Runs quietly in the system tray without cluttering your taskbar or pager.
- **Interactive:** Left-click to pet (happy face + floating pixel heart), drag to reposition anywhere, or right-click / use the system tray icon to change cat model, mode, scale (`2x`–`5x`), tap counter, `Always on Top`, `Jump on Windows`, or quit.
- **Multi-Cat support:** Spawn multiple cats on screen at once (sharing a single global input listener & tray icon) via **Add Cat** / **Remove This Cat** in the right-click or tray menu, or `--count N` at startup.
- **Persistent preferences:** Automatically remembers your selected cat model, mode, scale, and display options.
- **Wayland & X11 friendly:** `run.sh` defaults `QT_QPA_PLATFORM=xcb` on Wayland sessions so window positioning works reliably.

## Installation

### Option 1: Universal Installer (Recommended)

```bash
git clone https://github.com/adjieputnug/pixel-desk-cat.git
cd pixel-desk-cat
chmod +x install.sh run.sh
./install.sh
```

This sets up a local `.venv` (reusing system packages when available, installing `PyQt5`/`evdev` via `pip` if missing), generates a `64x64` pixel-cat icon in `~/.local/share/icons/hicolor/64x64/apps/pixel-desk-cat.png`, registers the Start Menu launcher in `~/.local/share/applications/pixel-desk-cat.desktop`, and refreshes icon/menu caches automatically.

### Option 2: System Packages

Install Python 3, PyQt5, `evdev`, and `wmctrl` with your distro's package manager:

- **Debian / Ubuntu:** `sudo apt install python3 python3-pyqt5 python3-evdev wmctrl`
- **Fedora:** `sudo dnf install python3 python3-qt5 python3-evdev wmctrl`
- **Arch / Manjaro:** `sudo pacman -S python python-pyqt5 python-evdev wmctrl`
- **openSUSE:** `sudo zypper install python3 python3-qt5 python3-evdev wmctrl`

Then run:

```bash
./run.sh
```

## Usage

```bash
./run.sh
```

Optional CLI flags (override saved preferences):

```bash
./run.sh --cat black_calico --mode keyboard --scale 4
./run.sh --cat white_gray --mode pet --scale 3
./run.sh --count 3 --mode pet
```

## Enabling Global Keyboard Detection (Wayland & X11)

Global keystroke and mouse-click detection uses Linux `evdev` (`/dev/input/event*`). By default, only users in the `input` group have read access.

Without `input` group access, the app still runs normally (Desktop Pet roaming, click-to-pet, drag, and keyboard animation when the cat window has focus).

To enable global detection while using other applications:

```bash
sudo usermod -aG input $USER
```

Then **log out and log back in** (or reboot) for the new group membership to take effect.

Note that Linux lock screens intentionally block third-party overlay windows for security, so the cat cannot appear on the lock screen.

## License

MIT License — see [LICENSE](LICENSE).
