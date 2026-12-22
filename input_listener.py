"""Global keyboard and mouse listener using Linux evdev.

Works on both Wayland and X11 when the current user has read access to
`/dev/input/event*` (typically via membership in the `input` group).
If permission is denied, the listener degrades gracefully without crashing.
"""

from __future__ import annotations

import select
import threading

from PyQt5.QtCore import QThread, pyqtSignal

try:
    import evdev
    from evdev import ecodes

    HAS_EVDEV = True
except ImportError:
    evdev = None  # type: ignore[assignment]
    ecodes = None  # type: ignore[assignment]
    HAS_EVDEV = False


_LEFT_KEYS = {
    "KEY_Q", "KEY_W", "KEY_E", "KEY_R", "KEY_T",
    "KEY_A", "KEY_S", "KEY_D", "KEY_F", "KEY_G",
    "KEY_Z", "KEY_X", "KEY_C", "KEY_V", "KEY_B",
    "KEY_1", "KEY_2", "KEY_3", "KEY_4", "KEY_5",
    "KEY_TAB", "KEY_CAPSLOCK", "KEY_LEFTSHIFT", "KEY_LEFTCTRL",
    "KEY_LEFTALT", "KEY_LEFTMETA", "KEY_ESC", "KEY_GRAVE",
}

_BOTH_KEYS = {
    "KEY_SPACE",
    "KEY_ENTER",
    "KEY_KPENTER",
}


class GlobalInputListener(QThread):
    """Background thread emitting signals on global key/mouse presses."""

    key_pressed = pyqtSignal(str)
    mouse_pressed = pyqtSignal()
    mouse_moved = pyqtSignal(int, int)

    def __init__(self, parent=None) -> None:
        super().__init__(parent)
        self._stop_event = threading.Event()
        self.available: bool = False
        self.status_message: str = "Initializing..."

    def stop(self) -> None:
        self._stop_event.set()
        self.wait(1000)

    def _classify_key(self, code: int) -> str:
        name = ecodes.KEY.get(code, "")
        if isinstance(name, (list, tuple)):
            name = name[0] if name else ""
        if name == "KEY_SPACE":
            return "space"
        if name in ("KEY_ENTER", "KEY_KPENTER"):
            return "enter"
        if name in _BOTH_KEYS:
            return "both"
        if name in _LEFT_KEYS:
            return "left"
        return "right"

    def _open_devices(self) -> list:
        devices = []
        denied = False
        for path in evdev.list_devices():
            try:
                dev = evdev.InputDevice(path)
                caps = dev.capabilities()
                is_keyboard = False
                is_mouse = False
                if ecodes.EV_KEY in caps:
                    keys = caps[ecodes.EV_KEY]
                    is_keyboard = ecodes.KEY_A in keys or ecodes.KEY_SPACE in keys
                    is_mouse = ecodes.BTN_LEFT in keys
                has_rel_xy = False
                if ecodes.EV_REL in caps:
                    rels = caps[ecodes.EV_REL]
                    has_rel_xy = ecodes.REL_X in rels or ecodes.REL_Y in rels
                if is_keyboard or is_mouse or has_rel_xy:
                    devices.append(dev)
                else:
                    dev.close()
            except PermissionError:
                denied = True
            except OSError:
                continue

        if not devices:
            if denied:
                self.status_message = (
                    "Inactive (permission denied on /dev/input/event*). "
                    "Run: sudo usermod -aG input $USER (then re-login)."
                )
            else:
                self.status_message = (
                    "Inactive (no readable input devices). "
                    "Run: sudo usermod -aG input $USER (then re-login)."
                )
        return devices

    def run(self) -> None:
        if not HAS_EVDEV:
            self.available = False
            self.status_message = "Inactive (python-evdev not installed)."
            return

        try:
            devices = self._open_devices()
        except PermissionError:
            self.available = False
            self.status_message = (
                "Inactive (permission denied). "
                "Run: sudo usermod -aG input $USER (then re-login)."
            )
            return
        except OSError as exc:
            self.available = False
            self.status_message = f"Inactive (input error: {exc})."
            return

        if not devices:
            self.available = False
            return

        self.available = True
        self.status_message = f"Active ({len(devices)} device(s))"
        fd_map = {dev.fd: dev for dev in devices}

        try:
            while not self._stop_event.is_set():
                try:
                    readable, _, _ = select.select(list(fd_map.keys()), [], [], 0.25)
                except (OSError, ValueError):
                    break

                for fd in readable:
                    dev = fd_map.get(fd)
                    if dev is None:
                        continue
                    try:
                        dx = 0
                        dy = 0
                        for event in dev.read():
                            if event.type == ecodes.EV_REL:
                                if event.code == ecodes.REL_X:
                                    dx += event.value
                                elif event.code == ecodes.REL_Y:
                                    dy += event.value
                                continue
                            if event.type == ecodes.EV_SYN and (dx != 0 or dy != 0):
                                self.mouse_moved.emit(dx, dy)
                                dx = 0
                                dy = 0
                                continue
                            # value == 1 means key/button down (ignore repeat/up)
                            if event.type != ecodes.EV_KEY or event.value != 1:
                                continue
                            if event.code in (
                                ecodes.BTN_LEFT,
                                ecodes.BTN_RIGHT,
                                ecodes.BTN_MIDDLE,
                            ):
                                self.mouse_pressed.emit()
                            else:
                                self.key_pressed.emit(self._classify_key(event.code))
                        if dx != 0 or dy != 0:
                            self.mouse_moved.emit(dx, dy)
                    except BlockingIOError:
                        continue
                    except OSError:
                        fd_map.pop(fd, None)
                        try:
                            dev.close()
                        except OSError:
                            pass
                if not fd_map:
                    break
        finally:
            for dev in fd_map.values():
                try:
                    dev.close()
                except OSError:
                    pass
