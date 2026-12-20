# Pixel Desk Cat

<p align="center">
  <img src="assets/demo-v2.gif" alt="Pixel Desk Cat Demo" width="640">
</p>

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

- **Keyboard Cat mode (default):** Sits behind a mini pixel desk and keyboard, taps paws as you type (both paws on `Space`/`Enter`), blinks periodically, and counts session taps. After 30 seconds idle it wanders off to play and **runs back fast to its desk** when you start typing or clicking again (full nap after 10 minutes).
- **Desktop Pet (Roam) mode:** Walks, sits, blinks, naps, plays solo (**zoomies** & mini-hops), and **jumps onto & perches on open windows/dialogs by default** (with smooth parabolic arcs and gentle gravity when dropped or when a window moves/closes).
- **Tray-only overlay:** Runs quietly in the system tray without cluttering your taskbar or pager.
- **Interactive:** Left-click to pet (happy face + floating pixel heart), drag to reposition anywhere, or right-click / use the system tray icon to change cat model, mode, scale (`2x`–`5x`), tap counter, `Always on Top`, `Jump on Windows`, or quit.
- **Multi-Cat Chaos Play:** Spawn multiple cats on screen at once (sharing a single global input listener & tray icon) via **Add Cat** / **Remove This Cat** in the right-click or tray menu, `--count N`, or `--cats model1,model2`. Multiple cats interact with chases, fleeing, and collision bounces with comic bubbles.
- **Persistent preferences:** Automatically remembers your selected cat model, mode, scale, and display options.
- **Wayland & X11 friendly:** `run.sh` defaults `QT_QPA_PLATFORM=xcb` on Wayland sessions so window positioning works reliably.

## Installation

```bash
git clone https://github.com/adjieputnug/pixel-desk-cat.git
cd pixel-desk-cat
chmod +x installer.sh
./installer.sh
```

`installer.sh` automatically handles everything across Linux distributions:
- Detects your package manager (`apt`, `dnf`, `pacman`, `zypper`, `xbps-install`, or `apk`) and installs any missing dependencies (`python3`, `PyQt5`, `evdev`, `wmctrl`) — skips `sudo` if already installed.
- Sets up a local `.venv` (reusing system packages and falling back to `pip` if needed).
- Generates the pixel-cat icon and registers the **Pixel Desk Cat** Start Menu shortcut, then refreshes desktop caches.
- Enables **Start on Login** automatically via `~/.config/autostart/pixel-desk-cat.desktop` (you can toggle **Run on Startup** on/off anytime from the system tray icon or right-click menu).

## Usage

```bash
./run.sh
```

Optional CLI flags (override saved preferences):

```bash
./run.sh --cat black_calico --mode keyboard --scale 4
./run.sh --cat white_gray --mode pet --scale 3
./run.sh --count 3 --mode pet
./run.sh --cats orange_white,black_calico,white_gray
```

You can also store a `"cats"` list in `~/.config/pixel-desk-cat/config.json` (e.g. `"cats": ["orange_white", "black_calico"]`) to automatically launch your favorite cats together whenever `--cat` and `--count` are not specified.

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
