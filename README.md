# Pixel Desk Cat

<p align="center">
  <img src="assets/demo-v3.gif" alt="Pixel Desk Cat Demo" width="760">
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
- **Multi-Cat Chaos, Auto-Capacity & Bed-Rest Care:** Spawn up to **20 cats** at once via **Add Cat** / **Remove Last Cat**, `--count N`, or `--cats model1,model2`. Desk and media rows pack cleanly from the right edge, and any extra cats beyond the bottom row's capacity automatically overflow into Free Roam so desks never overlap. Occasionally when roaming cats collide, they swirl into a cartoon **Tom & Jerry dust cloud** (`POW!`, `BAM!`, `BONK!`, `WHACK!`, `RUSUH!`) — one cat ends up **injured** (forehead bandage, orbiting dizzy stars, `OUCH!` bubble), and if a cat fights too often, it lies down in a cozy **care bed** (`PET_BED`) with a floating healing cross while the other cat comes over to nurse it back to health (`GET WELL!`, `SORRY!`, `CARE!`)!
- **Cursor Play:** Toggle **Cursor Play** in the tray menu to make your cats chase your mouse cursor in 2D across the screen and celebrate when catching it (`GOTCHA!`, `POUNCE!`, `BAP!`, `TAG!`).
- **Watch Video & Listen Music Mode (Full Unicode/CJK Support):** Automatically distinguishes **watching videos** vs **listening to music** (including music played on regular YouTube in your browser via MPRIS title/artist/album detection, plus Spotify, YouTube Music, SoundCloud, etc.) and decodes UTF-8 `busctl` metadata cleanly with lazy system-font fallback (`fontdue` + `fc-match`) for Japanese, Korean, Chinese, and other Unicode titles:
  - **Video:** Cats walk to the **bottom-right corner** and sit still with a persistent word-wrapped `Watching <title>` bubble (up to 5 lines, fallback `WATCHING!`) while rapidly grabbing and munching popcorn.
  - **Music:** Cats walk to the **bottom-right corner**, put on **headphones**, keep a word-wrapped `Listening <title>` bubble (up to 5 lines, fallback `LISTENING!`), and randomly perform across **dancing**, **electric guitars** (Gibson Les Paul Cherry Sunburst, Fender Telecaster Butterscotch Blonde, Fender Stratocaster Electric Blue), **DJ turntable**, **synthesizer keyboard**, and **drum kit** with floating pixel music notes (`♪` `♫`). If you type on your keyboard while listening, the cat seamlessly switches to **typing at its desk while wearing headphones** and still keeps the `Listening <title>` bubble and notes!
- **Click-Through & Hover See-Through:** Enabled by default (`Click-Through (Pass Clicks)`) using X11 input shape so mouse clicks pass cleanly to apps underneath, and smoothly fades transparent (`alpha 80/255`) whenever your cursor approaches so cats never obscure text or buttons underneath (works across Linux desktops via Hyprland `hyprctl`, KDE Plasma Wayland KWin, X11 `QueryPointer`, and `evdev`); toggle it off anytime in the tray if you want to drag or click-to-pet directly.
- **Tray-Only & Single-Instance:** Runs quietly in the system tray (`ksni`) without cluttering the taskbar or pager, and uses a single-instance lock (`$XDG_RUNTIME_DIR/pixel-desk-cat.lock`) to prevent duplicate processes.
- **Persistent preferences:** Saves your selected cat model, `"cats"` list, scale (`2x`–`5x`), and toggles in `~/.config/pixel-desk-cat/config.json`.

## System Tray Controls

All controls are accessible from the **Pixel Desk Cat** system tray icon:

| Menu Item | Action |
| --- | --- |
| **Pet All Cats** | Triggers happy face and floating pixel heart on all active cats |
| **Cat Model** | Switch between the 7 pixel-art cat models |
| **Add Cat** | Spawn a `Random Cat` or pick a specific model (up to 20 cats with auto-overflow to Free Roam) |
| **Remove Last Cat** | Remove the most recently added cat *(shown when > 1 cat is active)* |
| **Scale** | Resize pixel scale (`2x`, `3x`, `4x`, `5x`) |
| **Always Free Roam** | Keep cats roaming continuously instead of waiting 30s idle |
| **Cursor Play** | Make cats chase your mouse cursor in 2D across the screen |
| **Click-Through (Pass Clicks)** | Let mouse clicks pass through cat windows and fade transparent on hover *(on by default)* |
| **Jump on Windows** | Allow roaming cats to jump onto and walk across open windows/dialogs |
| **Watch Video Mode** | Cats walk to the bottom-right corner and watch (`Watching <title>` up to 5 wrapped lines + popcorn) while a video plays |
| **Listen Music Mode** | Cats wear headphones and randomly dance, play electric guitar (Les Paul, Telecaster, Stratocaster), spin DJ turntables, play synth keyboard, play drums, or type at their desk (`Listening <title>` + `♪` `♫`) when music or YouTube music plays |
| **Show Tap Counter** | Toggle the key/click counter badge at the desk |
| **Reset Tap Counter** | Reset the session tap counter back to `0` |
| **Always on Top** | Keep cat windows above other windows |
| **Run on Startup** | Enable or disable XDG autostart on login |
| **About** | Show version, authors, MIT license, reference, and GitHub URL |
| **Quit All** | Close all cats and exit cleanly |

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

## Usage & CLI Options

```bash
./run.sh
```

| Flag | Description |
| --- | --- |
| `--cat <MODEL>` | Start with a specific cat model (overrides saved `cat_id`) |
| `--cats <M1,M2>` | Launch comma-separated cat models at startup (1–20) |
| `--scale <2-5>` | Pixel scale multiplier (`2`–`5`, default `4`) |
| `--count <1-20>` | Number of cats to launch at startup (default `1`) |
| `--export-icon <PATH>` | Export the `64x64` pixel-cat PNG icon and exit |
| `-h`, `--help` | Show CLI help message |

Examples:

```bash
./run.sh --cat black_calico --scale 4
./run.sh --count 3
./run.sh --cats orange_white,black_calico,white_gray
```

## Configuration (`~/.config/pixel-desk-cat/config.json`)

Preferences are stored automatically in `~/.config/pixel-desk-cat/config.json`. You can also add a `"cats"` array to launch multiple favorite models automatically whenever `--cat` and `--count` are not specified:

```json
{
  "cat_id": "orange_white",
  "cats": ["orange_white", "black_calico"],
  "scale": 4,
  "show_counter": true,
  "always_on_top": true,
  "jump_on_windows": true,
  "watch_video": true,
  "listen_music": true,
  "click_through": true,
  "cursor_play": false,
  "always_roam": false
}
```

## Enabling Global Keyboard & Cursor Detection (Wayland & X11)

Global keystroke, click, and relative cursor detection uses Linux `evdev` (`/dev/input/event*`) with automatic X11 fallback. By default, only users in the `input` group have read access to `/dev/input/event*`.

To enable full global detection on Wayland while using other applications:

```bash
sudo usermod -aG input $USER
```

Then **log out and log back in** (or reboot) for the new group membership to take effect.

Note that Linux lock screens intentionally block third-party overlay windows for security, so the cat cannot appear on the lock screen.

## Authors

- **Adjie Putra Nugraha**
- **Patricia Hamdoyo**

## License

MIT License — see [LICENSE](LICENSE).
