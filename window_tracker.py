"""Optional window/dialog geometry tracker using `wmctrl` and KDE KWin Wayland.

Provides top-edge ledges so the roaming desktop cat can jump onto and perch on
open windows and dialogs. Supports X11/XWayland via `wmctrl` and KDE Plasma 6
Wayland via `org.kde.KWin /Scripting` (`gdbus` + `journalctl`), degrading
gracefully to an empty list if neither is available.
"""

from __future__ import annotations

import os
import re
import shutil
import subprocess
import time
from pathlib import Path

_KWIN_CACHE_TTL_SEC = 4.0
_kwin_cache_ts = 0.0
_kwin_cache_ledges: list[tuple[int, int, int]] = []
_KWIN_PLUGIN_NAME = "pdc_window_ledges"
_KWIN_LEDGE_RE = re.compile(r"PDC_LEDGE:(\d+):(-?\d+),(-?\d+),(\d+)")


def _get_wmctrl_ledges(
    exclude_title: str = "Pixel Desk Cat",
    min_y: int = 80,
    min_width: int = 120,
) -> list[tuple[int, int, int]]:
    if shutil.which("wmctrl") is None:
        return []

    try:
        proc = subprocess.run(
            ["wmctrl", "-lG"],
            capture_output=True,
            text=True,
            timeout=0.5,
            check=False,
        )
    except (OSError, subprocess.SubprocessError):
        return []

    if proc.returncode != 0:
        return []

    ledges: list[tuple[int, int, int]] = []
    exclude_lower = exclude_title.lower()

    for line in proc.stdout.splitlines():
        parts = line.split(None, 7)
        if len(parts) < 8:
            continue
        _win_id, desktop, x_str, y_str, w_str, _h_str, _host, title = parts
        if desktop == "-1":
            continue
        if exclude_lower and exclude_lower in title.lower():
            continue
        try:
            x = int(x_str)
            y = int(y_str)
            w = int(w_str)
        except ValueError:
            continue
        if y < min_y or w < min_width:
            continue
        ledges.append((x, y, w))

    return ledges


def _get_kwin_wayland_ledges(
    exclude_title: str = "Pixel Desk Cat",
    min_y: int = 40,
    min_width: int = 120,
) -> list[tuple[int, int, int]]:
    global _kwin_cache_ts, _kwin_cache_ledges

    now = time.monotonic()
    if now - _kwin_cache_ts < _KWIN_CACHE_TTL_SEC:
        return list(_kwin_cache_ledges)

    if shutil.which("gdbus") is None or shutil.which("journalctl") is None:
        return []

    _kwin_cache_ts = now
    nonce = str(int(time.time() * 1000) % 100000000)
    exclude_js = exclude_title.lower().replace("\\", "\\\\").replace('"', '\\"')
    runtime_dir = Path(os.environ.get("XDG_RUNTIME_DIR", "/tmp"))
    script_path = runtime_dir / "pdc_kwin_ledges.js"

    js = (
        "const list = workspace.windowList();\n"
        "for (let i = 0; i < list.length; i++) {\n"
        "  const w = list[i];\n"
        "  if (!w || !w.normalWindow || w.minimized) continue;\n"
        "  const cap = (w.caption || '').toLowerCase();\n"
        f'  if ("{exclude_js}" && cap.indexOf("{exclude_js}") !== -1) continue;\n'
        "  const g = w.frameGeometry;\n"
        "  if (!g) continue;\n"
        f'  console.warn("PDC_LEDGE:{nonce}:" + Math.round(g.x) + "," + Math.round(g.y) + "," + Math.round(g.width));\n'
        "}\n"
    )

    try:
        script_path.write_text(js, encoding="utf-8")
        # Ensure previous run is unloaded before loading fresh nonce script
        subprocess.run(
            [
                "gdbus", "call", "--session",
                "--dest", "org.kde.KWin",
                "--object-path", "/Scripting",
                "--method", "org.kde.kwin.Scripting.unloadScript",
                _KWIN_PLUGIN_NAME,
            ],
            capture_output=True,
            timeout=0.5,
            check=False,
        )
        load = subprocess.run(
            [
                "gdbus", "call", "--session",
                "--dest", "org.kde.KWin",
                "--object-path", "/Scripting",
                "--method", "org.kde.kwin.Scripting.loadScript",
                str(script_path),
                _KWIN_PLUGIN_NAME,
            ],
            capture_output=True,
            text=True,
            timeout=0.5,
            check=False,
        )
        if load.returncode != 0:
            return list(_kwin_cache_ledges)

        subprocess.run(
            [
                "gdbus", "call", "--session",
                "--dest", "org.kde.KWin",
                "--object-path", "/Scripting",
                "--method", "org.kde.kwin.Scripting.start",
            ],
            capture_output=True,
            timeout=0.5,
            check=False,
        )
        time.sleep(0.08)
        subprocess.run(
            [
                "gdbus", "call", "--session",
                "--dest", "org.kde.KWin",
                "--object-path", "/Scripting",
                "--method", "org.kde.kwin.Scripting.unloadScript",
                _KWIN_PLUGIN_NAME,
            ],
            capture_output=True,
            timeout=0.5,
            check=False,
        )

        logs = subprocess.run(
            [
                "journalctl", "--user",
                "-u", "plasma-kwin_wayland.service",
                "-n", "60", "--no-pager",
            ],
            capture_output=True,
            text=True,
            timeout=0.6,
            check=False,
        )
    except (OSError, subprocess.SubprocessError):
        return list(_kwin_cache_ledges)

    ledges: list[tuple[int, int, int]] = []
    seen: set[tuple[int, int, int]] = set()
    for match in _KWIN_LEDGE_RE.finditer(logs.stdout):
        found_nonce, x_s, y_s, w_s = match.groups()
        if found_nonce != nonce:
            continue
        x, y, w = int(x_s), int(y_s), int(w_s)
        if y < min_y or w < min_width:
            continue
        entry = (x, y, w)
        if entry not in seen:
            seen.add(entry)
            ledges.append(entry)

    _kwin_cache_ledges = ledges
    return list(ledges)


def get_window_ledges(
    exclude_title: str = "Pixel Desk Cat",
    min_y: int = 80,
    min_width: int = 120,
) -> list[tuple[int, int, int]]:
    """Return `(x, y, width)` tuples for top edges of open windows/dialogs."""
    ledges = _get_wmctrl_ledges(exclude_title=exclude_title, min_y=min_y, min_width=min_width)
    if ledges:
        return ledges
    return _get_kwin_wayland_ledges(
        exclude_title=exclude_title,
        min_y=min(min_y, 40),
        min_width=min_width,
    )


def hide_from_taskbar(win_id: int) -> None:
    """Ask the window manager to omit `win_id` from taskbar and pager."""
    if shutil.which("wmctrl") is None or win_id <= 0:
        return

    hex_id = f"0x{win_id:08x}"
    try:
        subprocess.run(
            ["wmctrl", "-i", "-r", hex_id, "-b", "add,skip_taskbar,skip_pager"],
            capture_output=True,
            timeout=0.5,
            check=False,
        )
    except (OSError, subprocess.SubprocessError):
        pass
