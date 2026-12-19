"""Frameless transparent Desktop Pet & Keyboard Cat widget."""

from __future__ import annotations

import json
import os
import random
import time
from pathlib import Path

from PyQt5.QtCore import QPoint, Qt, QTimer
from PyQt5.QtGui import QColor, QFont, QPainter, QPen
from PyQt5.QtWidgets import QAction, QActionGroup, QApplication, QMenu, QSystemTrayIcon, QWidget

from input_listener import GlobalInputListener
from sprites import (
    CAT_MODEL_IDS,
    CAT_MODELS,
    DEFAULT_CAT_ID,
    create_tray_icon,
    get_keyboard_frames,
    get_overlays,
    get_pet_frames,
)

SLEEP_TIMEOUT_SEC = 30.0
TAP_RESET_MS = 140
HAPPY_DURATION_MS = 900
OVERLAY_RESERVE_PX = 36  # Extra vertical space above sprite for heart/zzz & counter

_CONFIG_DIR = Path(os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config")) / "pixel-desk-cat"
CONFIG_PATH = _CONFIG_DIR / "config.json"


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
        _CONFIG_DIR.mkdir(parents=True, exist_ok=True)
        CONFIG_PATH.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    except OSError:
        pass


class CatWidget(QWidget):
    """Always-on-top, frameless pixelated desk cat with selectable models."""

    def __init__(
        self,
        mode: str | None = None,
        scale: int | None = None,
        cat_id: str | None = None,
    ) -> None:
        super().__init__()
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
        self.tap_count = 0

        # Animation state
        self._last_activity = time.monotonic()
        self._current_kb_frame = "idle_open"
        self._last_paw = "right"
        self._is_sleeping = False
        self._is_happy = False
        self._blink_active = False
        self._sleep_toggle = False

        # Floating heart animation
        self._heart_ticks = 0

        # Pet roam state
        self._pet_state = "sit"  # "sit" | "walk" | "sleep"
        self._pet_dir = 1  # 1 = right, -1 = left
        self._pet_walk_frame = 0
        self._pet_state_until = time.monotonic() + random.uniform(3.0, 6.0)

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

        # Global input listener
        self.listener = GlobalInputListener(self)
        self.listener.key_pressed.connect(self._on_global_key)
        self.listener.mouse_pressed.connect(self._on_global_mouse)
        self.listener.start()

        # Window setup
        self._apply_window_flags()
        self.setAttribute(Qt.WA_TranslucentBackground, True)
        self.setAttribute(Qt.WA_NoSystemBackground, True)
        self.setFocusPolicy(Qt.StrongFocus)
        self.setWindowTitle("Pixel Desk Cat")
        self._update_size()
        self._place_initial_position()

        # System tray icon
        self._tray: QSystemTrayIcon | None = None
        if QSystemTrayIcon.isSystemTrayAvailable():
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

    def _apply_window_flags(self) -> None:
        flags = Qt.FramelessWindowHint | Qt.Tool
        if self.always_on_top:
            flags |= Qt.WindowStaysOnTopHint
        was_visible = self.isVisible()
        self.setWindowFlags(flags)
        if was_visible:
            self.show()

    def _update_size(self) -> None:
        if self.mode == "keyboard":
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
        x = geom.right() - self.width() - 32
        y = geom.bottom() - self.height() - 12
        self.move(x, y)

    # ------------------------------------------------------------------
    # Input handling
    # ------------------------------------------------------------------
    def _wake_up(self) -> None:
        self._last_activity = time.monotonic()
        self._is_sleeping = False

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
        if self.mode == "keyboard":
            self._current_kb_frame = "happy"
        else:
            self._pet_state = "sit"
            self._pet_state_until = time.monotonic() + 2.5
        self._happy_timer.start(HAPPY_DURATION_MS)
        self.update()

    def _end_happy(self) -> None:
        self._is_happy = False
        self._reset_kb_pose()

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

        if not self._is_sleeping and not self._is_happy and idle_sec >= SLEEP_TIMEOUT_SEC:
            self._is_sleeping = True
            if self.mode == "pet":
                self._pet_state = "sleep"
            else:
                self._current_kb_frame = "sleep_1"
            self.update()

        if self._is_sleeping and self._tick_count % 10 == 0:
            self._sleep_toggle = not self._sleep_toggle
            if self.mode == "keyboard":
                self._current_kb_frame = "sleep_2" if self._sleep_toggle else "sleep_1"
            self.update()

        if self.mode == "pet" and not self._dragging and not self._is_happy:
            if not self._is_sleeping and now >= self._pet_state_until:
                if self._pet_state == "walk":
                    self._pet_state = "sit"
                    self._pet_state_until = now + random.uniform(3.0, 7.0)
                else:
                    self._pet_state = "walk"
                    self._pet_dir = random.choice([-1, 1])
                    self._pet_state_until = now + random.uniform(2.5, 6.0)
                self.update()

            if self._pet_state == "walk":
                geom = self._screen_geom()
                if geom is not None:
                    step = max(2, self.scale)
                    new_x = self.x() + self._pet_dir * step
                    if new_x <= geom.left():
                        new_x = geom.left()
                        self._pet_dir = 1
                    elif new_x + self.width() >= geom.right():
                        new_x = geom.right() - self.width()
                        self._pet_dir = -1
                    self.move(new_x, self.y())
                if self._tick_count % 4 == 0:
                    self._pet_walk_frame = 1 - self._pet_walk_frame
                    self.update()

    # ------------------------------------------------------------------
    # Painting
    # ------------------------------------------------------------------
    def paintEvent(self, event) -> None:
        painter = QPainter(self)
        painter.setRenderHint(QPainter.Antialiasing, False)

        if self.mode == "keyboard":
            pm = self._kb_frames.get(self._current_kb_frame, self._kb_frames["idle_open"])
        else:
            frames = self._pet_frames_right if self._pet_dir >= 0 else self._pet_frames_left
            if self._is_happy:
                pm = frames["happy"]
            elif self._is_sleeping or self._pet_state == "sleep":
                pm = frames["sleep_2" if self._sleep_toggle else "sleep_1"]
            elif self._pet_state == "walk":
                pm = frames["walk_2" if self._pet_walk_frame else "walk_1"]
            else:
                pm = frames["sit_2" if self._blink_active else "sit_1"]

        painter.drawPixmap(0, OVERLAY_RESERVE_PX, pm)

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

        if self.show_counter and self.mode == "keyboard":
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

        # Mode switch
        mode_menu = menu.addMenu("Mode")
        mode_group = QActionGroup(mode_menu)
        for key, label in (("keyboard", "Keyboard Cat"), ("pet", "Desktop Pet (Roam)")):
            act = QAction(label, mode_menu, checkable=True)
            act.setChecked(self.mode == key)
            act.triggered.connect(lambda checked, m=key: self.set_mode(m))
            mode_group.addAction(act)
            mode_menu.addAction(act)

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

        menu.addSeparator()

        status_act = QAction(f"Global Input: {self.listener.status_message}", menu)
        status_act.setEnabled(False)
        menu.addAction(status_act)

        menu.addSeparator()

        quit_act = QAction("Quit", menu)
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

    def _toggle_always_on_top(self, checked: bool) -> None:
        self.always_on_top = checked
        self._save_preferences()
        self._apply_window_flags()

    def quit_app(self) -> None:
        self.close()
        QApplication.instance().quit()

    def closeEvent(self, event) -> None:
        self.listener.stop()
        if self._tray:
            self._tray.hide()
        super().closeEvent(event)
