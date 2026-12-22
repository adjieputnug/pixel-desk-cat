"""Entry point for Pixel Desk Cat."""

from __future__ import annotations

import argparse
import fcntl
import os
import signal
import sys
from pathlib import Path

from PyQt5.QtCore import QTimer
from PyQt5.QtWidgets import QApplication

from cat_widget import CatManager, load_config
from sprites import CAT_MODEL_IDS


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Lightweight pixelated Desktop Pet & Keyboard Cat for Linux."
    )
    parser.add_argument(
        "--cat",
        choices=CAT_MODEL_IDS,
        default=None,
        help="Cat model (overrides saved preference).",
    )
    parser.add_argument(
        "--cats",
        default=None,
        help=(
            "Comma-separated list of cat models to launch at startup "
            f"(e.g. white_calico,black). Valid IDs: {', '.join(CAT_MODEL_IDS)}."
        ),
    )
    parser.add_argument(
        "--mode",
        choices=("keyboard", "pet"),
        default=None,
        help="Initial mode: keyboard or pet (overrides saved preference).",
    )
    parser.add_argument(
        "--scale",
        type=int,
        choices=(2, 3, 4, 5),
        default=None,
        help="Pixel scale multiplier: 2-5 (overrides saved preference).",
    )
    parser.add_argument(
        "--count",
        type=int,
        default=None,
        help="Number of cats to launch at startup (1-10, default: 1).",
    )
    return parser.parse_args()


def _acquire_single_instance_lock():
    """Hold an exclusive lock file so only one Pixel Desk Cat instance runs."""
    runtime_dir = Path(os.environ.get("XDG_RUNTIME_DIR", "/tmp"))
    lock_path = runtime_dir / "pixel-desk-cat.lock"
    lock_file = open(lock_path, "w", encoding="utf-8")
    try:
        fcntl.flock(lock_file.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        lock_file.close()
        return None
    lock_file.write(f"{os.getpid()}\n")
    lock_file.flush()
    return lock_file


def main() -> int:
    args = parse_args()

    _instance_lock = _acquire_single_instance_lock()
    if _instance_lock is None:
        return 0

    selected_cats: list[str] | None = None
    if args.cats is not None:
        raw_ids = [item.strip() for item in args.cats.split(",") if item.strip()]
        invalid = [cid for cid in raw_ids if cid not in CAT_MODEL_IDS]
        if invalid:
            raise SystemExit(
                f"Invalid cat model(s): {', '.join(invalid)}. "
                f"Valid IDs: {', '.join(CAT_MODEL_IDS)}"
            )
        if raw_ids:
            selected_cats = raw_ids[:10]
    elif args.cat is None and args.count is None:
        cfg_cats = load_config().get("cats")
        if isinstance(cfg_cats, list):
            valid_cfg_cats = [cid for cid in cfg_cats if cid in CAT_MODEL_IDS]
            if valid_cfg_cats:
                selected_cats = valid_cfg_cats[:10]

    app = QApplication(sys.argv)
    app.setQuitOnLastWindowClosed(True)

    manager = CatManager()

    # Allow Ctrl+C in terminal to quit cleanly while Qt event loop is running.
    signal.signal(signal.SIGINT, lambda *_: manager.quit_all())
    sig_timer = QTimer()
    sig_timer.start(200)
    sig_timer.timeout.connect(lambda: None)

    if selected_cats is not None:
        for cid in selected_cats:
            manager.spawn_cat(cat_id=cid, mode=args.mode, scale=args.scale)
    else:
        count = max(1, min(10, args.count if args.count is not None else 1))
        for i in range(count):
            # First cat uses CLI/saved preference; extra cats pick distinct models
            # unless the user explicitly passed --cat.
            cid = args.cat if (args.cat is not None or i == 0) else None
            manager.spawn_cat(cat_id=cid, mode=args.mode, scale=args.scale)

    return app.exec_()


if __name__ == "__main__":
    raise SystemExit(main())
