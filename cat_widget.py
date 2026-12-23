"""Frameless transparent Desktop Pet & Keyboard Cat widget."""

from __future__ import annotations

import json
import math
import os
import random
import time
from pathlib import Path

from PyQt5.QtCore import QPoint, QPointF, Qt, QTimer
from PyQt5.QtGui import QColor, QCursor, QFont, QPainter, QPen, QPolygonF
from PyQt5.QtWidgets import QAction, QActionGroup, QApplication, QMenu, QSystemTrayIcon, QWidget

from input_listener import GlobalInputListener
from window_tracker import get_window_ledges, hide_from_taskbar
from sprites import (
    CAT_MODEL_IDS,
    CAT_MODELS,
    DEFAULT_CAT_ID,
    create_tray_icon,
    get_keyboard_frames,
    get_overlays,
    get_pet_frames,
)

SLEEP_TIMEOUT_SEC = 600.0
IDLE_ROAM_TIMEOUT_SEC = 30.0
IDLE_SLEEP_TIMEOUT_SEC = 600.0
TAP_RESET_MS = 140
HAPPY_DURATION_MS = 900
OVERLAY_RESERVE_PX = 36  # Extra vertical space above sprite for heart/zzz & counter

_CONFIG_DIR = Path(os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config")) / "pixel-desk-cat"
CONFIG_PATH = _CONFIG_DIR / "config.json"


def _autostart_path() -> Path:
    cfg_home = Path(os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config"))
    return cfg_home / "autostart" / "pixel-desk-cat.desktop"


def is_autostart_enabled() -> bool:
    """Return True if the XDG autostart desktop entry currently exists."""
    return _autostart_path().is_file()


def set_autostart_enabled(enabled: bool) -> None:
    """Enable or disable XDG autostart on login."""
    path = _autostart_path()
    if enabled:
        repo_dir = Path(__file__).resolve().parent
        run_sh = repo_dir / "run.sh"
        data_home = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local" / "share"))
        icon_file = data_home / "icons" / "hicolor" / "64x64" / "apps" / "pixel-desk-cat.png"
        entry = (
            "[Desktop Entry]\n"
            "Type=Application\n"
            "Name=Pixel Desk Cat\n"
            "Comment=Lightweight pixelated Desktop Pet and Keyboard Cat\n"
            f'Exec="{run_sh}"\n'
            f"Icon={icon_file}\n"
            "Terminal=false\n"
            "Categories=Utility;Amusement;\n"
            "StartupNotify=false\n"
            "X-GNOME-Autostart-enabled=true\n"
        )
        try:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(entry, encoding="utf-8")
        except OSError:
            pass
    else:
        try:
            if path.exists():
                path.unlink()
        except OSError:
            pass


def load_config() -> dict:
    """Load saved preferences from ~/.config/pixel-desk-cat/config.json."""
    try:
        if CONFIG_PATH.is_file():
            data = json.loads(CONFIG_PATH.read_text(encoding="utf-8"))
            if isinstance(data, dict):
                return data
    except (OSError, json.JSONDecodeError):
        pass
    return {}


def save_config(data: dict) -> None:
    """Persist user preferences to ~/.config/pixel-desk-cat/config.json."""
    try:
        merged = load_config()
        merged.update(data)
        _CONFIG_DIR.mkdir(parents=True, exist_ok=True)
        CONFIG_PATH.write_text(json.dumps(merged, indent=2) + "\n", encoding="utf-8")
    except OSError:
        pass


class CatWidget(QWidget):
    """Always-on-top, frameless pixelated desk cat with selectable models."""

    def __init__(
        self,
        mode: str | None = None,
        scale: int | None = None,
        cat_id: str | None = None,
        manager: CatManager | None = None,
        shared_listener: GlobalInputListener | None = None,
        offset_x: int = 0,
    ) -> None:
        super().__init__()
        self._manager = manager
        self._owns_listener = shared_listener is None
        self._offset_x = offset_x
        cfg = load_config()

        resolved_mode = mode if mode is not None else cfg.get("mode", "keyboard")
        self.mode = resolved_mode if resolved_mode in ("keyboard", "pet") else "keyboard"

        resolved_scale = scale if scale is not None else cfg.get("scale", 4)
        try:
            self.scale = max(2, min(5, int(resolved_scale)))
        except (TypeError, ValueError):
            self.scale = 4

        resolved_cat = cat_id if cat_id is not None else cfg.get("cat_id", DEFAULT_CAT_ID)
        self.cat_id = resolved_cat if resolved_cat in CAT_MODEL_IDS else DEFAULT_CAT_ID

        self.always_on_top = bool(cfg.get("always_on_top", True))
        self.show_counter = bool(cfg.get("show_counter", True))
        self.jump_on_windows = bool(cfg.get("jump_on_windows", True))
        self.cursor_play = bool(cfg.get("cursor_play", False))
        self.click_through = bool(cfg.get("click_through", True))
        self.tap_count = 0

        # Animation state
        self._last_activity = time.monotonic()
        self._current_kb_frame = "idle_open"
        self._last_paw = "right"
        self._is_sleeping = False
        self._is_happy = False
        self._blink_active = False
        self._sleep_toggle = False
        self._idle_roaming = False
        self._returning_to_desk = False
        self._desk_pos: QPoint | None = None

        # Floating heart animation
        self._heart_ticks = 0

        # Play & multi-cat chaos ("rusuh") state
        self._play_mode = ""  # "" | "run" | "zoomies" | "chase" | "flee" | "cursor"
        self._play_target: CatWidget | None = None
        self._play_bubble_ticks = 0
        self._play_bubble_text = ""
        self._chaos_cooldown_until = 0.0
        self._pet_vy = 0.0
        self._cursor_catch_until = 0.0
        self._tracked_cursor = QCursor.pos()
        self._last_qcursor = QCursor.pos()

        # Tom & Jerry 90s/2000s cartoon fight cloud state
        self._fight_ticks = 0
        self._fight_center = QPoint()
        self._fight_word = "POW!"
        self._fight_opponent: CatWidget | None = None

        # Pet roam & jump/ledge state
        self._pet_state = "sit"  # "sit" | "walk" | "sleep" | "jump" | "fall"
        self._pet_dir = 1  # 1 = right, -1 = left
        self._pet_walk_frame = 0
        self._pet_state_until = time.monotonic() + random.uniform(3.0, 6.0)
        self._cached_ledges: list[tuple[int, int, int]] = []
        self._current_ledge: tuple[int, int, int] | None = None
        self._jump_start = QPoint()
        self._jump_target = QPoint()
        self._jump_step = 0
        self._jump_total_steps = 16
        self._jump_target_ledge: tuple[int, int, int] | None = None
        self._fall_vy = 0.0

        # Drag state
        self._dragging = False
        self._drag_offset = QPoint()
        self._press_global_pos = QPoint()
        self._moved_during_press = False

        # Cached sprites
        self._kb_frames: dict = {}
        self._pet_frames_right: dict = {}
        self._pet_frames_left: dict = {}
        self._overlays: dict = {}
        self._load_sprites()

        # Global input listener (shared when managed by CatManager)
        if shared_listener is not None:
            self.listener = shared_listener
        else:
            self.listener = GlobalInputListener(self)
            self.listener.start()
        self.listener.key_pressed.connect(self._on_global_key)
        self.listener.mouse_pressed.connect(self._on_global_mouse)
        self.listener.mouse_moved.connect(self._on_global_mouse_move)

        # Window setup
        self._apply_window_flags()
        self.setAttribute(Qt.WA_TranslucentBackground, True)
        self.setAttribute(Qt.WA_NoSystemBackground, True)
        self.setFocusPolicy(Qt.StrongFocus)
        self.setWindowTitle("Pixel Desk Cat")
        self._update_size()
        self._place_initial_position()

        # System tray icon (owned by CatManager when running in multi-cat mode)
        self._tray: QSystemTrayIcon | None = None
        if self._manager is None and QSystemTrayIcon.isSystemTrayAvailable():
            self._tray = QSystemTrayIcon(create_tray_icon(self.cat_id), self)
            self._tray.setToolTip("Pixel Desk Cat")
            self._tray.setContextMenu(self._build_menu())
            self._tray.show()

        # Timers
        self._tap_reset_timer = QTimer(self)
        self._tap_reset_timer.setSingleShot(True)
        self._tap_reset_timer.timeout.connect(self._reset_kb_pose)

        self._happy_timer = QTimer(self)
        self._happy_timer.setSingleShot(True)
        self._happy_timer.timeout.connect(self._end_happy)

        self._blink_timer = QTimer(self)
        self._blink_timer.timeout.connect(self._do_blink)
        self._blink_timer.start(3600)

        self._blink_end_timer = QTimer(self)
        self._blink_end_timer.setSingleShot(True)
        self._blink_end_timer.timeout.connect(self._end_blink)

        # Main animation loop (~60ms tick)
        self._tick_timer = QTimer(self)
        self._tick_timer.timeout.connect(self._on_tick)
        self._tick_timer.start(60)
        self._tick_count = 0

    # ------------------------------------------------------------------
    # Config persistence
    # ------------------------------------------------------------------
    def _save_preferences(self) -> None:
        save_config(
            {
                "cat_id": self.cat_id,
                "mode": self.mode,
                "scale": self.scale,
                "show_counter": self.show_counter,
                "always_on_top": self.always_on_top,
                "jump_on_windows": self.jump_on_windows,
                "cursor_play": self.cursor_play,
                "click_through": self.click_through,
            }
        )

    # ------------------------------------------------------------------
    # Setup & sizing
    # ------------------------------------------------------------------
    def _load_sprites(self) -> None:
        self._kb_frames = get_keyboard_frames(scale=self.scale, cat_id=self.cat_id)
        self._pet_frames_right = get_pet_frames(
            scale=self.scale, flip_x=False, cat_id=self.cat_id
        )
        self._pet_frames_left = get_pet_frames(
            scale=self.scale, flip_x=True, cat_id=self.cat_id
        )
        self._overlays = get_overlays(scale=self.scale)

    def _apply_skip_taskbar(self) -> None:
        if self.isVisible():
            hide_from_taskbar(int(self.winId()))

    def showEvent(self, event) -> None:
        super().showEvent(event)
        QTimer.singleShot(80, self._apply_skip_taskbar)

    def _apply_window_flags(self) -> None:
        flags = Qt.FramelessWindowHint | Qt.Tool
        if self.always_on_top:
            flags |= Qt.WindowStaysOnTopHint
        if self.click_through:
            flags |= Qt.WindowTransparentForInput
        was_visible = self.isVisible()
        self.setWindowFlags(flags)
        if was_visible:
            self.show()
            QTimer.singleShot(80, self._apply_skip_taskbar)

    def _update_size(self) -> None:
        if self.mode == "keyboard" and not self._idle_roaming:
            pm = self._kb_frames["idle_open"]
        else:
            pm = self._pet_frames_right["sit_1"]
        self.setFixedSize(pm.width(), pm.height() + OVERLAY_RESERVE_PX)

    def _screen_geom(self):
        screen = QApplication.primaryScreen()
        return screen.availableGeometry() if screen else None

    def _place_initial_position(self) -> None:
        geom = self._screen_geom()
        if geom is None:
            return
        raw_x = geom.right() - self.width() - 32 - self._offset_x
        x = max(geom.left(), min(geom.right() - self.width(), raw_x))
        y = geom.bottom() - self.height() - 12
        self.move(x, y)

    # ------------------------------------------------------------------
    # Input handling
    # ------------------------------------------------------------------
    def _wake_up(self) -> None:
        self._last_activity = time.monotonic()
        self._is_sleeping = False
        self._play_mode = ""
        self._play_target = None
        self._play_bubble_ticks = 0
        self._fight_ticks = 0
        self._fight_opponent = None
        self._pet_vy = 0.0
        if self._idle_roaming and not self._returning_to_desk and not self.cursor_play:
            if self._desk_pos is not None:
                self._returning_to_desk = True
                self._is_happy = False
                self._current_ledge = None
                self._pet_state = "walk"
                self._pet_dir = 1 if self._desk_pos.x() >= self.x() else -1
                self.update()
            else:
                self._idle_roaming = False
                self._current_ledge = None
                self._pet_state = "sit"
                self._update_size()
                self._reset_kb_pose()

    def _trigger_tap(self, kind: str) -> None:
        self._wake_up()
        self.tap_count += 1

        if kind in ("space", "enter", "both"):
            self._current_kb_frame = "tap_both"
        elif kind == "left":
            self._current_kb_frame = "tap_left"
            self._last_paw = "left"
        elif kind == "right":
            self._current_kb_frame = "tap_right"
            self._last_paw = "right"
        else:
            if self._last_paw == "left":
                self._current_kb_frame = "tap_right"
                self._last_paw = "right"
            else:
                self._current_kb_frame = "tap_left"
                self._last_paw = "left"

        self._tap_reset_timer.start(TAP_RESET_MS)
        self.update()

    def _on_global_key(self, kind: str) -> None:
        self._trigger_tap(kind)

    def _on_global_mouse(self) -> None:
        if self.mode == "keyboard":
            self._trigger_tap("alternate")
        else:
            self._wake_up()

    def _on_global_mouse_move(self, dx: int, dy: int) -> None:
        geom = self._screen_geom()
        nx = self._tracked_cursor.x() + dx
        ny = self._tracked_cursor.y() + dy
        if geom is not None:
            nx = max(geom.left(), min(geom.right(), nx))
            ny = max(geom.top(), min(geom.bottom(), ny))
        self._tracked_cursor = QPoint(nx, ny)

    def keyPressEvent(self, event) -> None:
        """Fallback keyboard animation when the cat window has focus."""
        if event.isAutoRepeat():
            return
        key = event.key()
        if key in (Qt.Key_Space, Qt.Key_Return, Qt.Key_Enter):
            self._trigger_tap("space")
        else:
            self._trigger_tap("alternate")
        super().keyPressEvent(event)

    def _reset_kb_pose(self) -> None:
        if self._is_happy:
            self._current_kb_frame = "happy"
        elif self._is_sleeping:
            self._current_kb_frame = "sleep_2" if self._sleep_toggle else "sleep_1"
        else:
            self._current_kb_frame = "idle_blink" if self._blink_active else "idle_open"
        self.update()

    def _pet_cat(self) -> None:
        self._wake_up()
        self._is_happy = True
        self._heart_ticks = 18
        if self.mode == "keyboard" and not self._idle_roaming:
            self._current_kb_frame = "happy"
        else:
            self._pet_state = "sit"
            self._pet_state_until = time.monotonic() + 2.5
        self._happy_timer.start(HAPPY_DURATION_MS)
        self.update()

    def _end_happy(self) -> None:
        self._is_happy = False
        self._reset_kb_pose()

    def _trigger_play_bubble(self, text: str, ticks: int = 28) -> None:
        self._play_bubble_text = text
        self._play_bubble_ticks = ticks

    def _get_roaming_siblings(self) -> list[CatWidget]:
        if self._manager is None:
            return []
        return [
            c
            for c in self._manager.cats
            if c is not self
            and (c.mode == "pet" or c._idle_roaming)
            and not c._is_sleeping
            and not c._returning_to_desk
            and not c._dragging
        ]

    def _start_mini_hop(self, dx: int, geom, floor_y: int) -> None:
        tx = self.x() + dx
        if self._current_ledge is not None:
            lx, _ly, lw = self._current_ledge
            tx = max(lx, min(max(lx, lx + lw - self.width()), tx))
            ty = self.y()
        else:
            if geom is not None:
                tx = max(geom.left(), min(max(geom.left(), geom.right() - self.width()), tx))
            ty = floor_y
        self._jump_start = QPoint(self.x(), self.y())
        self._jump_target = QPoint(tx, ty)
        self._jump_target_ledge = self._current_ledge
        self._jump_step = 0
        self._jump_total_steps = 10
        self._pet_dir = 1 if dx >= 0 else -1
        self._pet_state = "jump"

    def _start_roam_jump(self, geom) -> None:
        """Jump freely to any random X, Y position across the whole screen."""
        if geom is None:
            return
        max_x = max(geom.left(), geom.right() - self.width())
        max_y = max(geom.top(), geom.bottom() - self.height() - 12)
        tx = random.randint(geom.left(), max_x)
        ty = random.randint(geom.top() + 20, max(geom.top() + 20, max_y))
        self._start_jump_to(QPoint(tx, ty), None)

    def _toggle_cursor_play(self, checked: bool) -> None:
        self.cursor_play = checked
        self._save_preferences()
        if checked:
            self._is_sleeping = False
            self._returning_to_desk = False
            self._idle_roaming = True
            self._current_ledge = None
            self._update_size()
            self._play_mode = "cursor"
            self._pet_state = "walk"
            self._trigger_play_bubble("CURSOR!", 28)
        else:
            if self._play_mode == "cursor":
                self._play_mode = ""
        if self._manager is not None:
            self._manager._refresh_tray()
        self.update()

    def _do_blink(self) -> None:
        if self._is_sleeping or self._is_happy:
            return
        self._blink_active = True
        if self._current_kb_frame == "idle_open":
            self._current_kb_frame = "idle_blink"
        self._blink_end_timer.start(160)
        self._blink_timer.setInterval(random.randint(2800, 5200))
        self.update()

    def _end_blink(self) -> None:
        self._blink_active = False
        if self._current_kb_frame == "idle_blink":
            self._current_kb_frame = "idle_open"
        self.update()

    # ------------------------------------------------------------------
    # Tick loop (sleep & roam)
    # ------------------------------------------------------------------
    def _on_tick(self) -> None:
        self._tick_count += 1
        now = time.monotonic()
        idle_sec = now - self._last_activity

        if self._heart_ticks > 0:
            self._heart_ticks -= 1
            self.update()

        if self._play_bubble_ticks > 0:
            self._play_bubble_ticks -= 1
            self.update()

        # Keyboard Cat leaves the desk to roam and play after 30s idle
        if (
            self.mode == "keyboard"
            and not self._idle_roaming
            and not self._is_happy
            and not self._dragging
            and idle_sec >= IDLE_ROAM_TIMEOUT_SEC
        ):
            self._desk_pos = QPoint(self.x(), self.y())
            self._idle_roaming = True
            self._is_sleeping = False
            self._current_ledge = None
            self._update_size()
            self._pet_state = "walk"
            self._pet_dir = random.choice([-1, 1])
            self._pet_state_until = now + random.uniform(2.5, 5.0)
            self.update()

        if self._is_sleeping and self._tick_count % 10 == 0:
            self._sleep_toggle = not self._sleep_toggle
            if self.mode == "keyboard" and not self._idle_roaming:
                self._current_kb_frame = "sleep_2" if self._sleep_toggle else "sleep_1"
            self.update()

        if self._returning_to_desk and not self._dragging:
            if self._desk_pos is None:
                self._returning_to_desk = False
                self._idle_roaming = False
                self._pet_state = "sit"
                self._update_size()
                self._reset_kb_pose()
            else:
                dx = self._desk_pos.x() - self.x()
                dy = self._desk_pos.y() - self.y()
                step = max(8, self.scale * 3)
                if abs(dx) <= step and abs(dy) <= step:
                    self._returning_to_desk = False
                    self._idle_roaming = False
                    self._pet_state = "sit"
                    self._update_size()
                    self.move(self._desk_pos)
                    self._reset_kb_pose()
                else:
                    if dx != 0:
                        self._pet_dir = 1 if dx > 0 else -1
                    nx = self.x() + (dx if abs(dx) <= step else (step if dx > 0 else -step))
                    ny = self.y() + (dy if abs(dy) <= step else (step if dy > 0 else -step))
                    self.move(nx, ny)
                    self._pet_state = "walk"
                    if self._tick_count % 2 == 0:
                        self._pet_walk_frame = 1 - self._pet_walk_frame
                    self.update()
            return

        if (self.mode == "pet" or self._idle_roaming) and not self._dragging:
            geom = self._screen_geom()
            floor_y = (geom.bottom() - self.height() - 12) if geom is not None else self.y()

            if self.jump_on_windows and self._tick_count % 30 == 0:
                self._cached_ledges = get_window_ledges()

            # Verify current ledge still exists (within tolerance)
            if self._current_ledge is not None and self._pet_state not in ("jump", "fall"):
                lx, ly, lw = self._current_ledge
                matched = next(
                    (
                        (x, y, w)
                        for x, y, w in self._cached_ledges
                        if abs(x - lx) <= 20 and abs(y - ly) <= 20 and abs(w - lw) <= 20
                    ),
                    None,
                )
                if not self.jump_on_windows or (self._cached_ledges and matched is None):
                    self._current_ledge = None
                    self._pet_state = "fall"
                    self._fall_vy = 1.0
                elif matched is not None:
                    self._current_ledge = matched

            if self._pet_state == "jump":
                self._jump_step += 1
                t = min(1.0, self._jump_step / max(1, self._jump_total_steps))
                dx = self._jump_target.x() - self._jump_start.x()
                dy = self._jump_target.y() - self._jump_start.y()
                arc_height = max(48, min(140, abs(dy) // 2 + 48))
                nx = int(self._jump_start.x() + dx * t)
                ny = int(self._jump_start.y() + dy * t - arc_height * 4.0 * t * (1.0 - t))
                self.move(nx, ny)
                if t >= 1.0:
                    self.move(self._jump_target)
                    self._current_ledge = self._jump_target_ledge
                    self._pet_state = "sit"
                    self._pet_state_until = now + random.uniform(2.0, 4.0)
                self.update()
            elif self._fight_ticks > 0:
                self._fight_ticks -= 1
                if self._fight_ticks % 6 == 0:
                    self._fight_word = random.choice(
                        ["POW!", "BAM!", "BONK!", "WHACK!", "SMACK!", "ZAP!", "MEOW!", "BAP!"]
                    )
                jitter_x = random.randint(-18, 18)
                jitter_y = random.randint(-12, 12)
                self.move(self._fight_center.x() + jitter_x, self._fight_center.y() + jitter_y)
                if self._fight_ticks == 0:
                    other = self._fight_opponent
                    self._fight_opponent = None
                    bounce_dx = random.randint(100, 170)
                    dir_self = -1 if (other is not None and self.x() <= other.x()) else 1
                    self._start_mini_hop(dir_self * bounce_dx, geom, self.y())
                    self._play_mode = "chase" if other is not None else "zoomies"
                    self._play_target = other
                    self._pet_state_until = now + random.uniform(3.0, 5.0)
                    self._chaos_cooldown_until = now + 4.0
                    self._trigger_play_bubble(random.choice(["KEJAR!", "AWAS!", "MEOW!"]), 28)
                self.update()
            elif self._pet_state == "fall":
                self._fall_vy = min(18.0, self._fall_vy + 1.4)
                new_y = self.y() + int(self._fall_vy)
                landed = False
                if self.jump_on_windows:
                    cx = self.x() + self.width() // 2
                    for lx, ly, lw in sorted(self._cached_ledges, key=lambda l: l[1]):
                        ledge_top = ly - self.height() + 8
                        if lx <= cx <= lx + lw and self.y() <= ledge_top <= new_y:
                            self.move(self.x(), ledge_top)
                            self._current_ledge = (lx, ly, lw)
                            landed = True
                            break
                if not landed and new_y >= floor_y:
                    self.move(self.x(), floor_y)
                    self._current_ledge = None
                    landed = True
                if landed:
                    self._fall_vy = 0.0
                    self._pet_state = "sit"
                    self._pet_state_until = now + random.uniform(2.0, 4.0)
                else:
                    self.move(self.x(), new_y)
                self.update()
            elif self.cursor_play and self._fight_ticks == 0 and self._pet_state not in ("jump", "fall"):
                qpos = QCursor.pos()
                if qpos != self._last_qcursor:
                    self._tracked_cursor = QPoint(qpos.x(), qpos.y())
                    self._last_qcursor = QPoint(qpos.x(), qpos.y())
                cpos = self._tracked_cursor
                target_x = cpos.x() - self.width() // 2
                target_y = cpos.y() - self.height() // 2
                if geom is not None:
                    target_x = max(geom.left(), min(max(geom.left(), geom.right() - self.width()), target_x))
                    target_y = max(geom.top(), min(max(geom.top(), geom.bottom() - self.height() - 12), target_y))
                dx = target_x - self.x()
                dy = target_y - self.y()
                dist = math.hypot(dx, dy)
                self._current_ledge = None
                self._is_sleeping = False
                self._play_mode = "cursor"
                if dist <= 55:
                    if now >= self._cursor_catch_until:
                        self._cursor_catch_until = now + 1.2
                        self._heart_ticks = 14
                        self._trigger_play_bubble(random.choice(["BAP!", "GOTCHA!", "MEOW!", "POUNCE!"]), 24)
                        hop_dx = random.choice([-1, 1]) * random.randint(55, 95)
                        self._start_mini_hop(hop_dx, geom, self.y())
                    else:
                        self._pet_state = "sit"
                else:
                    self._pet_state = "walk"
                    if dx != 0:
                        self._pet_dir = 1 if dx > 0 else -1
                    speed = max(9, self.scale * 3 + 2) if dist > 220 else max(6, self.scale * 2 + 1)
                    nx = int(self.x() + (dx / dist) * speed)
                    ny = int(self.y() + (dy / dist) * speed)
                    self.move(nx, ny)
                    if self._tick_count % 2 == 0:
                        self._pet_walk_frame = 1 - self._pet_walk_frame
                self.update()
            elif not self._is_happy:
                # Multi-cat Tom & Jerry fight cloud collision!
                if (
                    not self._is_sleeping
                    and self._pet_state not in ("jump", "fall")
                    and self._fight_ticks == 0
                    and now >= self._chaos_cooldown_until
                ):
                    siblings = self._get_roaming_siblings()
                    for other in siblings:
                        if (
                            now >= other._chaos_cooldown_until
                            and other._pet_state not in ("jump", "fall")
                            and other._fight_ticks == 0
                            and abs(other.x() - self.x()) < 95
                            and abs(other.y() - self.y()) < 65
                        ):
                            mid = QPoint((self.x() + other.x()) // 2, (self.y() + other.y()) // 2)
                            self._fight_ticks = 32
                            self._fight_center = mid
                            self._fight_word = random.choice(["POW!", "BAM!", "BONK!", "WHACK!"])
                            self._fight_opponent = other
                            self._current_ledge = None
                            self._chaos_cooldown_until = now + 5.0
                            other._fight_ticks = 32
                            other._fight_center = mid
                            other._fight_word = random.choice(["SMACK!", "ZAP!", "MEOW!", "BAP!"])
                            other._fight_opponent = self
                            other._current_ledge = None
                            other._chaos_cooldown_until = now + 5.0
                            self.update()
                            other.update()
                            break

                if self._idle_roaming and idle_sec >= IDLE_SLEEP_TIMEOUT_SEC:
                    if not self._is_sleeping:
                        self._is_sleeping = True
                        self._play_mode = ""
                        self._play_target = None
                        self._pet_state = "sleep"
                        self.update()
                elif now >= self._pet_state_until:
                    self._play_mode = ""
                    self._play_target = None
                    siblings = self._get_roaming_siblings()
                    roll = random.random()

                    if siblings and roll < 0.25:
                        target = random.choice(siblings)
                        self._play_mode = "chase"
                        self._play_target = target
                        self._pet_state = "walk"
                        self._pet_dir = 1 if target.x() >= self.x() else -1
                        self._pet_vy = random.uniform(-0.4, 0.4)
                        self._pet_state_until = now + random.uniform(2.8, 4.8)
                        self._trigger_play_bubble(random.choice(["KEJAR!", "TAG!"]), 28)
                    elif self.jump_on_windows and roll < 0.48:
                        if not self._start_random_jump(geom, floor_y):
                            self._start_roam_jump(geom)
                    elif roll < 0.65:
                        # Super-fast ZOOMIES (clearly faster than normal run!)
                        self._current_ledge = None
                        self._play_mode = "zoomies"
                        self._pet_state = "walk"
                        self._pet_dir = random.choice([-1, 1])
                        self._pet_vy = random.uniform(-0.7, 0.7)
                        self._pet_state_until = now + random.uniform(1.8, 3.2)
                        self._trigger_play_bubble(random.choice(["ZOOMIES!!", "NYOOM!!"]), 28)
                    elif roll < 0.78:
                        # Normal playful RUN across the screen
                        self._current_ledge = None
                        self._play_mode = "run"
                        self._pet_state = "walk"
                        self._pet_dir = random.choice([-1, 1])
                        self._pet_vy = random.uniform(-0.5, 0.5)
                        self._pet_state_until = now + random.uniform(2.5, 4.5)
                    elif roll < 0.88:
                        # Free 2D jump to anywhere on screen (top, middle, or bottom)
                        self._start_roam_jump(geom)
                        self._trigger_play_bubble(random.choice(["HOP!", "POUNCE!"]), 22)
                    elif roll < 0.94:
                        self._is_happy = True
                        self._heart_ticks = 18
                        self._pet_state = "sit"
                        self._pet_state_until = now + random.uniform(1.5, 2.5)
                        self._happy_timer.start(HAPPY_DURATION_MS)
                    else:
                        self._pet_state = "sit" if self._pet_state == "walk" else "walk"
                        self._pet_dir = random.choice([-1, 1])
                        self._pet_vy = random.uniform(-0.35, 0.35)
                        self._pet_state_until = now + random.uniform(2.0, 4.5)
                    self.update()

                if self._pet_state == "walk":
                    if self._current_ledge is not None:
                        lx, _ly, lw = self._current_ledge
                        min_x = lx
                        max_x = max(lx, lx + lw - self.width())
                        min_y = max_y = self.y()
                    elif geom is not None:
                        min_x = geom.left()
                        max_x = max(geom.left(), geom.right() - self.width())
                        min_y = geom.top() + 12
                        max_y = max(min_y, geom.bottom() - self.height() - 12)
                    else:
                        min_x = max_x = self.x()
                        min_y = max_y = self.y()

                    if self._play_mode == "chase" and self._play_target is not None:
                        if self._play_target in self._get_roaming_siblings():
                            if self._play_target.x() > self.x() + 10:
                                self._pet_dir = 1
                            elif self._play_target.x() < self.x() - 10:
                                self._pet_dir = -1
                            dy_t = self._play_target.y() - self.y()
                            self._pet_vy = 0.6 if dy_t > 12 else (-0.6 if dy_t < -12 else 0.0)
                        else:
                            self._play_mode = ""
                            self._play_target = None
                    elif self._play_mode == "flee" and self._play_target is not None:
                        if self._play_target in self._get_roaming_siblings():
                            self._pet_dir = -1 if self._play_target.x() >= self.x() else 1
                            self._pet_vy = -0.6 if self._play_target.y() >= self.y() else 0.6
                        else:
                            self._play_mode = ""
                            self._play_target = None

                    if self._play_mode == "zoomies":
                        # Zoomies is MUCH faster than normal run!
                        step = max(14, self.scale * 5)
                        anim_mod = 1
                    elif self._play_mode in ("run", "chase", "flee"):
                        step = max(6, self.scale * 2 + 2)
                        anim_mod = 2
                    else:
                        step = max(2, self.scale)
                        anim_mod = 4

                    new_x = self.x() + self._pet_dir * step
                    if new_x <= min_x:
                        new_x = min_x
                        self._pet_dir = 1
                    elif new_x >= max_x:
                        new_x = max_x
                        self._pet_dir = -1

                    if self._current_ledge is None:
                        new_y = int(self.y() + self._pet_vy * step)
                        if new_y <= min_y:
                            new_y = min_y
                            self._pet_vy = abs(self._pet_vy) if self._pet_vy != 0 else 0.4
                        elif new_y >= max_y:
                            new_y = max_y
                            self._pet_vy = -abs(self._pet_vy) if self._pet_vy != 0 else -0.4
                    else:
                        new_y = self.y()

                    self.move(new_x, new_y)
                    if self._tick_count % anim_mod == 0:
                        self._pet_walk_frame = 1 - self._pet_walk_frame
                        self.update()

    # ------------------------------------------------------------------
    # Painting
    # ------------------------------------------------------------------
    def paintEvent(self, event) -> None:
        painter = QPainter(self)
        painter.setRenderHint(QPainter.Antialiasing, False)

        if self.mode == "keyboard" and not self._idle_roaming:
            pm = self._kb_frames.get(self._current_kb_frame, self._kb_frames["idle_open"])
        else:
            frames = self._pet_frames_right if self._pet_dir >= 0 else self._pet_frames_left
            if self._pet_state in ("jump", "fall"):
                pm = frames["jump"]
            elif self._is_happy:
                pm = frames["happy"]
            elif self._is_sleeping or self._pet_state == "sleep":
                pm = frames["sleep_2" if self._sleep_toggle else "sleep_1"]
            elif self._pet_state == "walk":
                pm = frames["walk_2" if self._pet_walk_frame else "walk_1"]
            else:
                pm = frames["sit_2" if self._blink_active else "sit_1"]

        painter.drawPixmap(0, OVERLAY_RESERVE_PX, pm)

        # Speed lines behind the cat during ultra-fast zoomies!
        if (self.mode == "pet" or self._idle_roaming) and self._play_mode == "zoomies" and self._pet_state == "walk":
            painter.setPen(QPen(QColor(255, 240, 180, 210), 2))
            line_x0 = 2 if self._pet_dir >= 0 else self.width() - 18
            for offset_y in (OVERLAY_RESERVE_PX + 8, OVERLAY_RESERVE_PX + 18, OVERLAY_RESERVE_PX + 28):
                lx1 = line_x0 + random.randint(0, 6)
                painter.drawLine(lx1, offset_y, lx1 + 14, offset_y)

        # Tom & Jerry 90s/2000s swirling cartoon fight cloud!
        if self._fight_ticks > 0:
            cx = self.width() // 2
            cy = OVERLAY_RESERVE_PX + pm.height() // 2
            t = self._tick_count * 0.65
            # Billowing dust cloud puffs
            painter.setPen(QPen(QColor("#8C7A6B"), 2))
            for i in range(6):
                ang = t + i * (math.pi / 3.0)
                px = cx + math.cos(ang) * 14
                py = cy + math.sin(ang) * 9
                r = 13 + (i % 2) * 4
                shade = QColor(245, 240, 225, 235) if i % 2 == 0 else QColor(215, 208, 195, 225)
                painter.setBrush(shade)
                painter.drawEllipse(QPointF(px, py), r, r * 0.85)
            # Orbiting yellow cartoon stars
            painter.setBrush(QColor("#FFD93D"))
            painter.setPen(QPen(QColor("#E67E22"), 1))
            for i in range(3):
                sang = -t * 1.3 + i * (2.0 * math.pi / 3.0)
                sx = cx + math.cos(sang) * 24
                sy = cy + math.sin(sang) * 14
                pts = []
                for k in range(8):
                    ra = k * (math.pi / 4.0)
                    rr = 6.5 if k % 2 == 0 else 2.6
                    pts.append(QPointF(sx + math.cos(ra) * rr, sy + math.sin(ra) * rr))
                painter.drawPolygon(QPolygonF(pts))
            # Impact word inside the dust cloud
            font = QFont("Monospace", 8, QFont.Bold)
            painter.setFont(font)
            painter.setPen(QColor("#D62828"))
            painter.drawText(0, cy - 10, self.width(), 20, Qt.AlignCenter, self._fight_word)

        if self._heart_ticks > 0:
            heart = self._overlays["heart"]
            float_offset = (18 - self._heart_ticks) * 1.2
            hx = (self.width() - heart.width()) // 2 + 12
            hy = int(OVERLAY_RESERVE_PX - float_offset)
            painter.drawPixmap(hx, max(0, hy), heart)

        if self._is_sleeping:
            zzz = self._overlays["zzz"]
            zx = self.width() - zzz.width() - 8
            zy = 6 if self._sleep_toggle else 12
            painter.drawPixmap(zx, zy, zzz)

        if self.show_counter and self.mode == "keyboard" and not self._idle_roaming:
            text = f"{self.tap_count}"
            font = QFont("Monospace", 9, QFont.Bold)
            painter.setFont(font)
            fm = painter.fontMetrics()
            tw = fm.horizontalAdvance(text) + 12
            th = fm.height() + 4
            bx = 6
            by = 6
            painter.setBrush(QColor(43, 33, 30, 200))
            painter.setPen(QPen(QColor("#F28C38"), 1))
            painter.drawRoundedRect(bx, by, tw, th, 4, 4)
            painter.setPen(QColor("#FFFBF5"))
            painter.drawText(bx, by, tw, th, Qt.AlignCenter, text)

        if self._play_bubble_ticks > 0 and self._play_bubble_text:
            font = QFont("Monospace", 8, QFont.Bold)
            painter.setFont(font)
            fm = painter.fontMetrics()
            tw = min(self.width() - 4, fm.horizontalAdvance(self._play_bubble_text) + 12)
            th = fm.height() + 5
            bx = max(2, (self.width() - tw) // 2)
            by = 4
            painter.setBrush(QColor(48, 36, 28, 225))
            painter.setPen(QPen(QColor("#FFC857"), 2))
            painter.drawRoundedRect(bx, by, tw, th, 6, 6)
            painter.setPen(QColor("#FFFBF0"))
            elided = fm.elidedText(self._play_bubble_text, Qt.ElideRight, max(10, tw - 8))
            painter.drawText(bx + 4, by, tw - 8, th, Qt.AlignCenter, elided)

        painter.end()

    # ------------------------------------------------------------------
    # Mouse drag / click / context menu
    # ------------------------------------------------------------------
    def mousePressEvent(self, event) -> None:
        if event.button() == Qt.LeftButton:
            self._dragging = True
            self._moved_during_press = False
            self._press_global_pos = event.globalPos()
            self._drag_offset = event.globalPos() - self.frameGeometry().topLeft()
            event.accept()
        elif event.button() == Qt.RightButton:
            self._build_menu().exec_(event.globalPos())
            event.accept()

    def mouseMoveEvent(self, event) -> None:
        if self._dragging and (event.buttons() & Qt.LeftButton):
            if (event.globalPos() - self._press_global_pos).manhattanLength() > 5:
                self._moved_during_press = True
            self.move(event.globalPos() - self._drag_offset)
            event.accept()

    def mouseReleaseEvent(self, event) -> None:
        if event.button() == Qt.LeftButton and self._dragging:
            self._dragging = False
            if not self._moved_during_press:
                self._pet_cat()
            elif self.mode == "pet" or self._idle_roaming:
                self._current_ledge = None
                geom = self._screen_geom()
                floor_y = (geom.bottom() - self.height() - 12) if geom is not None else self.y()
                if self.y() < floor_y:
                    self._cached_ledges = get_window_ledges() if self.jump_on_windows else []
                    self._pet_state = "fall"
                    self._fall_vy = 1.0
            event.accept()

    # ------------------------------------------------------------------
    # Menu & actions
    # ------------------------------------------------------------------
    def _build_menu(self) -> QMenu:
        menu = QMenu(self)

        # Cat model selector
        cat_menu = menu.addMenu("Cat Model")
        cat_group = QActionGroup(cat_menu)
        for cid, label in CAT_MODELS:
            act = QAction(label, cat_menu, checkable=True)
            act.setChecked(self.cat_id == cid)
            act.triggered.connect(lambda checked, c=cid: self.set_cat(c))
            cat_group.addAction(act)
            cat_menu.addAction(act)

        # Mode switch (v1.8.0 feature)
        mode_menu = menu.addMenu("Mode")
        mode_group = QActionGroup(mode_menu)
        kb_act = QAction("Keyboard Cat", mode_menu, checkable=True)
        kb_act.setChecked(self.mode == "keyboard")
        kb_act.triggered.connect(lambda: self.set_mode("keyboard"))
        pet_act = QAction("Desktop Pet (Roam)", mode_menu, checkable=True)
        pet_act.setChecked(self.mode == "pet")
        pet_act.triggered.connect(lambda: self.set_mode("pet"))
        mode_group.addAction(kb_act)
        mode_group.addAction(pet_act)
        mode_menu.addAction(kb_act)
        mode_menu.addAction(pet_act)

        # Scale switch
        scale_menu = menu.addMenu("Scale")
        scale_group = QActionGroup(scale_menu)
        for s in (2, 3, 4, 5):
            act = QAction(f"{s}x", scale_menu, checkable=True)
            act.setChecked(self.scale == s)
            act.triggered.connect(lambda checked, val=s: self.set_scale(val))
            scale_group.addAction(act)
            scale_menu.addAction(act)

        counter_act = QAction("Show Tap Counter", menu, checkable=True)
        counter_act.setChecked(self.show_counter)
        counter_act.triggered.connect(self._toggle_counter)
        menu.addAction(counter_act)

        reset_act = QAction("Reset Tap Counter", menu)
        reset_act.triggered.connect(self._reset_counter)
        menu.addAction(reset_act)

        top_act = QAction("Always on Top", menu, checkable=True)
        top_act.setChecked(self.always_on_top)
        top_act.triggered.connect(self._toggle_always_on_top)
        menu.addAction(top_act)

        jump_act = QAction("Jump on Windows", menu, checkable=True)
        jump_act.setChecked(self.jump_on_windows)
        jump_act.triggered.connect(self._toggle_jump_on_windows)
        menu.addAction(jump_act)

        cursor_act = QAction("Play with Cursor", menu, checkable=True)
        cursor_act.setChecked(self.cursor_play)
        cursor_act.triggered.connect(self._toggle_cursor_play)
        menu.addAction(cursor_act)

        click_act = QAction("Click-Through (Pass Clicks)", menu, checkable=True)
        click_act.setChecked(self.click_through)
        click_act.triggered.connect(self._toggle_click_through)
        menu.addAction(click_act)

        autostart_act = QAction("Run on Startup", menu, checkable=True)
        autostart_act.setChecked(is_autostart_enabled())
        autostart_act.triggered.connect(self._toggle_autostart)
        menu.addAction(autostart_act)

        menu.addSeparator()

        status_act = QAction(f"Global Input: {self.listener.status_message}", menu)
        status_act.setEnabled(False)
        menu.addAction(status_act)

        # Multi-cat actions
        if self._manager is not None:
            menu.addSeparator()
            add_menu = menu.addMenu("Add Cat")
            rand_act = QAction("Random Cat", add_menu)
            rand_act.triggered.connect(lambda: self._manager.spawn_cat())
            add_menu.addAction(rand_act)
            add_menu.addSeparator()
            for cid, label in CAT_MODELS:
                act = QAction(label, add_menu)
                act.triggered.connect(lambda checked=False, c=cid: self._manager.spawn_cat(cat_id=c))
                add_menu.addAction(act)

            if len(self._manager.cats) > 1:
                remove_act = QAction("Remove This Cat", menu)
                remove_act.triggered.connect(lambda: self._manager.remove_cat(self))
                menu.addAction(remove_act)

        menu.addSeparator()

        quit_label = "Quit All" if self._manager is not None else "Quit"
        quit_act = QAction(quit_label, menu)
        quit_act.triggered.connect(self.quit_app)
        menu.addAction(quit_act)

        return menu

    def set_cat(self, cat_id: str) -> None:
        if cat_id not in CAT_MODEL_IDS or cat_id == self.cat_id:
            return
        self.cat_id = cat_id
        self._load_sprites()
        if self._tray:
            self._tray.setIcon(create_tray_icon(self.cat_id))
            self._tray.setContextMenu(self._build_menu())
        self._save_preferences()
        self.update()

    def set_mode(self, mode: str) -> None:
        if mode not in ("keyboard", "pet") or mode == self.mode:
            return
        self.mode = mode
        self._returning_to_desk = False
        self._idle_roaming = False
        self._current_ledge = None
        self._play_mode = ""
        self._play_target = None
        self._wake_up()
        self._update_size()
        if mode == "pet":
            self._pet_state = "sit"
            self._pet_state_until = time.monotonic() + 3.0
        if self._tray:
            self._tray.setContextMenu(self._build_menu())
        self._save_preferences()
        self.update()

    def set_scale(self, scale: int) -> None:
        scale = max(2, min(5, scale))
        if scale == self.scale:
            return
        self.scale = scale
        self._load_sprites()
        self._update_size()
        if self._tray:
            self._tray.setContextMenu(self._build_menu())
        self._save_preferences()
        self.update()

    def _toggle_counter(self, checked: bool) -> None:
        self.show_counter = checked
        self._save_preferences()
        self.update()

    def _reset_counter(self) -> None:
        self.tap_count = 0
        self.update()

    def _start_jump_to(self, target_pos: QPoint, target_ledge: tuple[int, int, int] | None) -> None:
        self._jump_start = QPoint(self.x(), self.y())
        self._jump_target = target_pos
        self._jump_target_ledge = target_ledge
        self._jump_step = 0
        self._jump_total_steps = 16
        self._pet_dir = 1 if target_pos.x() >= self.x() else -1
        self._pet_state = "jump"

    def _start_random_jump(self, geom, floor_y: int) -> bool:
        ledges = get_window_ledges()
        self._cached_ledges = ledges
        if self._current_ledge is None:
            if not ledges:
                return False
            ledge = random.choice(ledges)
            lx, ly, lw = ledge
            max_tx = max(lx, lx + lw - self.width())
            tx = random.randint(lx, max_tx)
            ty = ly - self.height() + 8
            self._start_jump_to(QPoint(tx, ty), ledge)
            return True
        else:
            # Either jump to another ledge or back down to the screen floor
            others = [l for l in ledges if l != self._current_ledge]
            if others and random.random() < 0.5:
                ledge = random.choice(others)
                lx, ly, lw = ledge
                max_tx = max(lx, lx + lw - self.width())
                tx = random.randint(lx, max_tx)
                ty = ly - self.height() + 8
                self._start_jump_to(QPoint(tx, ty), ledge)
            else:
                if geom is not None:
                    tx = random.randint(geom.left(), max(geom.left(), geom.right() - self.width()))
                else:
                    tx = self.x()
                self._start_jump_to(QPoint(tx, floor_y), None)
            return True

    def _toggle_jump_on_windows(self, checked: bool) -> None:
        self.jump_on_windows = checked
        if not checked and self._current_ledge is not None:
            self._current_ledge = None
            self._pet_state = "fall"
            self._fall_vy = 1.0
        self._save_preferences()

    def _toggle_autostart(self, checked: bool) -> None:
        set_autostart_enabled(checked)
        if self._manager is not None:
            self._manager._refresh_tray()

    def _toggle_always_on_top(self, checked: bool) -> None:
        self.always_on_top = checked
        self._save_preferences()
        self._apply_window_flags()

    def _toggle_click_through(self, checked: bool) -> None:
        self.click_through = checked
        self._save_preferences()
        self._apply_window_flags()
        if self._manager is not None:
            self._manager._refresh_tray()

    def quit_app(self) -> None:
        if self._manager is not None:
            self._manager.quit_all()
        else:
            self.close()
            QApplication.instance().quit()

    def closeEvent(self, event) -> None:
        if self._owns_listener:
            self.listener.stop()
        else:
            try:
                self.listener.key_pressed.disconnect(self._on_global_key)
                self.listener.mouse_pressed.disconnect(self._on_global_mouse)
                self.listener.mouse_moved.disconnect(self._on_global_mouse_move)
            except (TypeError, RuntimeError):
                pass
        if self._tray:
            self._tray.hide()
        super().closeEvent(event)


class CatManager:
    """Manages one or more CatWidgets sharing a single input listener and tray icon."""

    def __init__(self) -> None:
        self.cats: list[CatWidget] = []
        self.listener = GlobalInputListener()
        self.listener.start()

        self._tray: QSystemTrayIcon | None = None
        if QSystemTrayIcon.isSystemTrayAvailable():
            self._tray = QSystemTrayIcon(create_tray_icon(DEFAULT_CAT_ID))
            self._tray.setToolTip("Pixel Desk Cat")
            self._tray.setContextMenu(self._build_tray_menu())
            self._tray.show()

    def _build_tray_menu(self) -> QMenu:
        menu = QMenu()

        add_menu = menu.addMenu("Add Cat")
        rand_act = QAction("Random Cat", add_menu)
        rand_act.triggered.connect(lambda: self.spawn_cat())
        add_menu.addAction(rand_act)
        add_menu.addSeparator()
        for cid, label in CAT_MODELS:
            act = QAction(label, add_menu)
            act.triggered.connect(lambda checked=False, c=cid: self.spawn_cat(cat_id=c))
            add_menu.addAction(act)

        count_act = QAction(f"Active Cats: {len(self.cats)}", menu)
        count_act.setEnabled(False)
        menu.addAction(count_act)

        autostart_act = QAction("Run on Startup", menu, checkable=True)
        autostart_act.setChecked(is_autostart_enabled())
        autostart_act.triggered.connect(self._toggle_autostart)
        menu.addAction(autostart_act)

        cursor_act = QAction("Play with Cursor", menu, checkable=True)
        cursor_act.setChecked(any(c.cursor_play for c in self.cats))
        cursor_act.triggered.connect(self._toggle_cursor_play_all)
        menu.addAction(cursor_act)

        click_act = QAction("Click-Through (Pass Clicks)", menu, checkable=True)
        click_act.setChecked(all(c.click_through for c in self.cats) if self.cats else True)
        click_act.triggered.connect(self._toggle_click_through_all)
        menu.addAction(click_act)

        menu.addSeparator()
        quit_act = QAction("Quit All", menu)
        quit_act.triggered.connect(self.quit_all)
        menu.addAction(quit_act)
        return menu

    def _toggle_autostart(self, checked: bool) -> None:
        set_autostart_enabled(checked)
        self._refresh_tray()

    def _toggle_cursor_play_all(self, checked: bool) -> None:
        for cat in self.cats:
            cat._toggle_cursor_play(checked)
        self._refresh_tray()

    def _toggle_click_through_all(self, checked: bool) -> None:
        for cat in self.cats:
            cat.click_through = checked
            cat._save_preferences()
            cat._apply_window_flags()
        self._refresh_tray()

    def _refresh_tray(self) -> None:
        if self._tray is None:
            return
        if self.cats:
            self._tray.setIcon(create_tray_icon(self.cats[0].cat_id))
        self._tray.setContextMenu(self._build_tray_menu())

    def spawn_cat(
        self,
        cat_id: str | None = None,
        mode: str | None = None,
        scale: int | None = None,
        offset_x: int | None = None,
    ) -> CatWidget:
        if cat_id is None and self.cats:
            used = {c.cat_id for c in self.cats}
            available = [cid for cid in CAT_MODEL_IDS if cid not in used]
            cat_id = random.choice(available if available else list(CAT_MODEL_IDS))

        if offset_x is None:
            offset_x = (len(self.cats) * 150) % 900

        cat = CatWidget(
            mode=mode,
            scale=scale,
            cat_id=cat_id,
            manager=self,
            shared_listener=self.listener,
            offset_x=offset_x,
        )
        self.cats.append(cat)
        cat.show()
        self._refresh_tray()
        return cat

    def remove_cat(self, cat: CatWidget) -> None:
        if cat in self.cats:
            self.cats.remove(cat)
        cat.close()
        if not self.cats:
            self.quit_all()
        else:
            self._refresh_tray()

    def quit_all(self) -> None:
        for cat in list(self.cats):
            cat.close()
        self.cats.clear()
        self.listener.stop()
        if self._tray:
            self._tray.hide()
        app = QApplication.instance()
        if app is not None:
            app.quit()
