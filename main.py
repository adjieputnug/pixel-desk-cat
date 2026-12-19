"""Entry point for Pixel Desk Cat."""

from __future__ import annotations

import argparse
import signal
import sys

from PyQt5.QtCore import QTimer
from PyQt5.QtWidgets import QApplication

from cat_widget import CatWidget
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
    return parser.parse_args()


def main() -> int:
    args = parse_args()
    app = QApplication(sys.argv)
    app.setQuitOnLastWindowClosed(True)

    # Allow Ctrl+C in terminal to quit cleanly while Qt event loop is running.
    signal.signal(signal.SIGINT, lambda *_: app.quit())
    sig_timer = QTimer()
    sig_timer.start(200)
    sig_timer.timeout.connect(lambda: None)

    cat = CatWidget(mode=args.mode, scale=args.scale, cat_id=args.cat)
    cat.show()

    return app.exec_()


if __name__ == "__main__":
    raise SystemExit(main())
