# Pixel Desk Cat

<p align="center">
  <img src="assets/demo-v2.gif" alt="Pixel Desk Cat Demo" width="640">
</p>

An ultra-lightweight (~4 MB RAM), **100% pure Rust** pixelated **Keyboard Cat & Free-Roam Desktop Pet** for Linux (`x11rb` + `ksni`, zero Python/Qt runtime overhead). Works across Linux distributions on **X11** and **Wayland** (via XWayland + KWin Wayland scripting).

## Cat Models

Switch between 7 built-in pixel-art cats anytime from the system tray menu (your choice is saved automatically in `~/.config/pixel-desk-cat/config.json`):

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

- **Unified Keyboard Cat & Free Roam:** Starts behind a mini pixel desk and keyboard, tapping paws as you type (both paws on `Space`/`Enter`), blinking, and counting session taps. After 30 seconds idle (or anytime with **Always Free Roam** enabled), it enters **Free Roam** — walking in 2D, running (**Run** & **Zoomies**), doing mini-hops, **jumping onto & perching on open windows/dialogs** (`wmctrl` + KDE KWin Wayland), and **running back fast to its desk** when typing or clicking resumes (full nap after 10 minutes).
- **Multi-Cat Chaos & Tom & Jerry Fight Cloud:** Spawn multiple cats at once via **Add Cat** / **Remove Last Cat**, `--count N`, or `--cats model1,model2`. When roaming cats collide, they swirl into a cartoon **Tom & Jerry dust cloud** (`POW!`, `BAM!`, `BONK!`, `WHACK!`, `RUSUH!`) before bursting apart into chase/flee!
- **Cursor Play:** Toggle **Cursor Play** in the tray menu to make your cats chase your mouse cursor in 2D across the screen and celebrate when catching it.
- **Click-Through (Pass Clicks):** Enabled by default (`Click-Through (Pass Clicks)`) using X11 input shape so mouse clicks pass cleanly to apps underneath; toggle it off anytime in the tray if you want to drag or click-to-pet directly.
- **Tray-Only & Single-Instance:** Runs quietly in the system tray (`ksni`) without cluttering the taskbar or pager, and uses a single-instance lock (`$XDG_RUNTIME_DIR/pixel-desk-cat.lock`) to prevent duplicate processes.
- **Persistent preferences:** Saves your selected cat model, `"cats"` list, scale (`2x`–`5x`), and toggles in `~/.config/pixel-desk-cat/config.json`.

## Installation

```bash
git clone https://github.com/adjieputnug/pixel-desk-cat.git
cd pixel-desk-cat
chmod +x installer.sh
./installer.sh
```

`installer.sh` automatically handles everything across Linux distributions:
- Detects your package manager (`apt-get`, `dnf`, `pacman`, `zypper`, `xbps-install`, or `apk`) and installs `cargo`, `rustc`, and `wmctrl` if missing — skips `sudo` if already installed.
- Builds the optimized Rust binary (`cargo build --release`).
- Exports the `64x64` pixel-cat icon directly from Rust, registers the **Pixel Desk Cat** Start Menu shortcut, and refreshes desktop caches.
- Enables **Start on Login** via `~/.config/autostart/pixel-desk-cat.desktop` (toggle **Run on Startup** on/off anytime from the system tray).

## Usage

```bash
./run.sh
```

Optional CLI flags (override saved preferences):

```bash
./run.sh --cat black_calico --scale 4
./run.sh --count 3
./run.sh --cats orange_white,black_calico,white_gray
```

You can also store a `"cats"` list in `~/.config/pixel-desk-cat/config.json` (e.g. `"cats": ["orange_white", "black_calico"]`) to automatically launch your favorite cats together whenever `--cat` and `--count` are not specified.

## Enabling Global Keyboard & Cursor Detection (Wayland & X11)

Global keystroke, click, and relative cursor detection uses Linux `evdev` (`/dev/input/event*`) with automatic X11 fallback. By default, only users in the `input` group have read access to `/dev/input/event*`.

To enable full global detection on Wayland while using other applications:

```bash
sudo usermod -aG input $USER
```

Then **log out and log back in** (or reboot) for the new group membership to take effect.

Note that Linux lock screens intentionally block third-party overlay windows for security, so the cat cannot appear on the lock screen.

## License

MIT License — see [LICENSE](LICENSE).
