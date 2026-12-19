"""Optional window/dialog geometry tracker using `wmctrl`.

Provides top-edge ledges so the roaming desktop cat can jump onto and perch on
open windows and dialogs. Degrades gracefully to an empty list when `wmctrl` is
not installed or unavailable.
"""

from __future__ import annotations

import shutil
import subprocess


def get_window_ledges(
    exclude_title: str = "Pixel Desk Cat",
    min_y: int = 80,
    min_width: int = 120,
) -> list[tuple[int, int, int]]:
    """Return `(x, y, width)` tuples for top edges of open windows/dialogs."""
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

