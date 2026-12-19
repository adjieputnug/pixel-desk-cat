"""Pixel-art sprite definitions for Pixel Desk Cat.

Supports 7 cat models rendered from character-grid sprites to crisp
nearest-neighbor QPixmaps using PyQt5.
"""

from __future__ import annotations

from PyQt5.QtCore import Qt
from PyQt5.QtGui import QColor, QIcon, QImage, QPainter, QPixmap

# Ordered display definitions: (cat_id, display_name)
CAT_MODELS: list[tuple[str, str]] = [
    ("orange_white", "Orange White Cat"),
    ("white_gray", "White Gray Cat"),
    ("black", "Black Cat"),
    ("orange", "Orange Cat"),
    ("white_calico", "White Calico Cat"),
    ("black_calico", "Black Calico Cat"),
    ("black_white", "Black White Cat"),
]

CAT_MODEL_IDS: tuple[str, ...] = tuple(cid for cid, _ in CAT_MODELS)
DEFAULT_CAT_ID = "orange_white"

# Shared non-fur colors (outline, eyes default, pink, desk, keyboard, overlays)
_BASE_PALETTE: dict[str, str] = {
    "K": "#2B211E",  # warm dark-brown outline / whiskers
    "E": "#2B211E",  # eye color (overridden per cat for dark cats)
    "W": "#FFFBF5",  # primary base fur
    "w": "#ECE2D6",  # shaded base fur
    "O": "#F28C38",  # primary patch fur
    "o": "#CF6620",  # dark primary patch stripe / shade
    "C": "#F28C38",  # secondary patch fur (calico accent)
    "c": "#CF6620",  # shaded secondary patch fur
    "P": "#F6A0B2",  # pink inner ear / nose / blush
    "p": "#DE7A90",  # deeper pink
    "D": "#8A624A",  # desk wood surface
    "d": "#634330",  # desk wood edge / shadow
    "B": "#DBD2C9",  # keyboard base
    "b": "#B2A69B",  # keyboard bevel
    "L": "#F8F4F0",  # keycaps
    "H": "#FF5C7A",  # heart main
    "h": "#FFA3B5",  # heart shine
    "Z": "#6F9EFF",  # zzz main
    "z": "#B9D0FF",  # zzz shine
    "G": "#FFE169",  # key press glow / sparkle
}

# Per-model palette overrides
_CAT_PALETTES: dict[str, dict[str, str]] = {
    "orange_white": {
        "W": "#FFFBF5",
        "w": "#ECE2D6",
        "O": "#F28C38",
        "o": "#CF6620",
        "C": "#F28C38",
        "c": "#CF6620",
        "E": "#2B211E",
    },
    "white_gray": {
        "W": "#FFFBF5",
        "w": "#E5E7EB",
        "O": "#8E96A0",
        "o": "#636B75",
        "C": "#8E96A0",
        "c": "#636B75",
        "E": "#2B211E",
    },
    "black": {
        "K": "#141418",
        "W": "#2C2E36",
        "w": "#22242B",
        "O": "#24262D",
        "o": "#1B1D24",
        "C": "#24262D",
        "c": "#1B1D24",
        "E": "#F5C542",
        "P": "#D98A9E",
    },
    "orange": {
        "W": "#F6A44A",
        "w": "#DF8630",
        "O": "#E87624",
        "o": "#BD5614",
        "C": "#E87624",
        "c": "#BD5614",
        "E": "#2B211E",
    },
    "white_calico": {
        "W": "#FFFBF5",
        "w": "#ECE2D6",
        "O": "#F28C38",
        "o": "#CF6620",
        "C": "#3E3835",
        "c": "#292422",
        "E": "#2B211E",
    },
    "black_calico": {
        "K": "#141418",
        "W": "#2F313A",
        "w": "#23252C",
        "O": "#F28C38",
        "o": "#CF6620",
        "C": "#FFFBF5",
        "c": "#E8DFD5",
        "E": "#F5C542",
        "P": "#E090A4",
    },
    "black_white": {
        "W": "#FFFBF5",
        "w": "#E8E6E3",
        "O": "#2F313A",
        "o": "#1D1F26",
        "C": "#2F313A",
        "c": "#1D1F26",
        "E": "#2B211E",
    },
}


def get_cat_palette(cat_id: str = DEFAULT_CAT_ID) -> dict[str, str]:
    """Return the resolved color palette dictionary for the given cat model."""
    palette = dict(_BASE_PALETTE)
    overrides = _CAT_PALETTES.get(cat_id, _CAT_PALETTES[DEFAULT_CAT_ID])
    palette.update(overrides)
    return palette


def _pad(rows: list[str], width: int, height: int) -> list[str]:
    """Ensure a grid has exact (width x height) dimensions."""
    out = [row.ljust(width, ".")[:width] for row in rows[:height]]
    while len(out) < height:
        out.append("." * width)
    return out


# ---------------------------------------------------------------------------
# Keyboard Cat base (40 x 32)
# Tokens:
#   W/w = base fur, O/o = primary patch, C/c = secondary calico patch,
#   E = eyes (distinct from outline K so black cats have visible golden eyes)
# ---------------------------------------------------------------------------
_KB_HEAD_OPEN = [
    "........................................",
    "........................................",
    "..........KKK..............KKK..........",
    ".........KOOoK............KCCcK.........",
    "........KOPPPoK..........KCPPPcK........",
    "........KOPPPoKKKKKKKKKKKKCPPPcK........",
    ".......KOOOWWOOOOOOOOOWWWCCCCcK.........",
    ".......KOOOWWWOOoOOOOoWWWCCCCcK.........",
    ".......KOWWWWWOOOOOOOOOWWWCCWWWK........",
    "......KOWWWWWWWOOOOOOOWWWWWWWWWWWK......",
    "......KWWWWWWWWWOOWWWOWWWWWWWWWWWK......",
    "......KWWWWEEWWWWWWWWWWWWEEWWWWWWK......",
    "......KWWWWEEWWWWWWWWWWWWEEWWWWWWK......",
    "......KWWPPWWWWWWKKWWWWWWWWPPWWWWK......",
    "......KWWWWWWWWWwPPwWWWWWWWWWWWWWK......",
    "......KwWWWWWWWWKwwKWWWWWWWWWWWWwK......",
    ".......KwWWWWWWWWWWWWWWWWWWWWWWwK.......",
    "........KKWWWWWWWWWWWWWWWWWWWWKK........",
]
# Fix row 6 & 7 widths cleanly (40 chars)
_KB_HEAD_OPEN[6] = ".......KOOOWWOOOOOOOOOWWWCCCCCCcK......."
_KB_HEAD_OPEN[7] = ".......KOOOWWWOOoOOOOoWWWCCcCCCcK......."
_KB_HEAD_OPEN[8] = ".......KOWWWWWOOOOOOOOOWWWCCWWWOK......."

_KB_HEAD_BLINK = list(_KB_HEAD_OPEN)
_KB_HEAD_BLINK[11] = "......KWWWWWWWWWWWWWWWWWWWWWWWWWWK......"
_KB_HEAD_BLINK[12] = "......KWWWEEEEWWWWWWWWWWEEEEWWWWWK......"

_KB_HEAD_HAPPY = list(_KB_HEAD_OPEN)
_KB_HEAD_HAPPY[11] = "......KWWWWEEWWWWWWWWWWWWEEWWWWWWK......"
_KB_HEAD_HAPPY[12] = "......KWWWE..EWWWWWWWWWWE..EWWWWWK......"
_KB_HEAD_HAPPY[13] = "......KWWPPWWPWWWKKWWWPWWWWPPWWWWK......"
_KB_HEAD_HAPPY[14] = "......KWWWWWWWWWwPPwWWWWWWWWWWWWWK......"
_KB_HEAD_HAPPY[15] = "......KwWWWWWWWKwwwwKWWWWWWWWWWWwK......"

_KB_HEAD_SLEEP = list(_KB_HEAD_OPEN)
_KB_HEAD_SLEEP[11] = "......KWWWWWWWWWWWWWWWWWWWWWWWWWWK......"
_KB_HEAD_SLEEP[12] = "......KWWWEEEEWWWWWWWWWWEEEEWWWWWK......"
_KB_HEAD_SLEEP[13] = "......KWWPPWWWWWWKKWWWWWWWWPPWWWWK......"
_KB_HEAD_SLEEP[14] = "......KWWWWWWWWWwPPwWWWWWWWWWWWWWK......"
_KB_HEAD_SLEEP[15] = "......KwWWWWWWWWwwwwWWWWWWWWWWWWwK......"

# Body + paws + desk + keyboard (rows 18..31 = 14 rows)
_KB_BODY_IDLE = [
    ".......KWWWWWWOOOOOWWWWWWWCCCCWWK.......",
    "......KWWWWWWOOoOOOWWWWWWWCCcCCWK.......",
    "......KWWWWWWOOOOOOWWWWWWWCCCCWWK.......",
    "..KKKKKWWWWWWWWWWWWWWWWWWWWWWWWWWKKKKK..",
    ".KWWWWKWWWWWWWWWWWWWWWWWWWWWWWWWWKWWWWK.",
    ".KWWPPKBBBBBBBBBBBBBBBBBBBBBBBBBBKPPWWK.",
    "..KKKKBLbLbLbLbLbLbLbLbLbLbLbLbLbBKKKK..",
    ".KDDDDKBBBBBBBBBBBBBBBBBBBBBBBBBBKDDDDK.",
    "KDDDDDdbLbLbLbLbLbLbLbLbLbLbLbLbLbDDDDDK",
    "KDDDDDDBBBBBBBBBBBBBBBBBBBBBBBBBBDDDDDDK",
    "KDDDDDDbbbbbbbbbbbbbbbbbbbbbbbbbbDDDDDDK",
    "KddddddddddddddddddddddddddddddddddddddK",
    ".KKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKK.",
    "........................................",
]

_KB_BODY_TAP_LEFT = [
    ".......KWWWWWWOOOOOWWWWWWWCCCCWWK.......",
    "......KWWWWWWOOoOOOWWWWWWWCCcCCWK.......",
    "......KWWWWWWOOOOOOWWWWWWWCCCCWWK.......",
    "......KWWWWWWWWWWWWWWWWWWWWWWWWWWKKKKK..",
    ".....KWWWWWWWWWWWWWWWWWWWWWWWWWWWKWWWWK.",
    "....KWWPPKBBBBBBBBBBBBBBBBBBBBBBBKPPWWK.",
    "....KWWPPKBLbLbLbLbLbLbLbLbLbLbLbBKKKK..",
    ".KDDDKKKKBKBBBBBBBBBBBBBBBBBBBBBBKDDDDK.",
    "KDDDDDdbLGbLbLbLbLbLbLbLbLbLbLbLbLDDDDDK",
    "KDDDDDDBBBBBBBBBBBBBBBBBBBBBBBBBBDDDDDDK",
    "KDDDDDDbbbbbbbbbbbbbbbbbbbbbbbbbbDDDDDDK",
    "KddddddddddddddddddddddddddddddddddddddK",
    ".KKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKK.",
    "........................................",
]

_KB_BODY_TAP_RIGHT = [
    ".......KWWWWWWOOOOOWWWWWWWCCCCWWK.......",
    "......KWWWWWWOOoOOOWWWWWWWCCcCCWK.......",
    "......KWWWWWWOOOOOOWWWWWWWCCCCWWK.......",
    "..KKKKKWWWWWWWWWWWWWWWWWWWWWWWWWWK......",
    ".KWWWWKWWWWWWWWWWWWWWWWWWWWWWWWWWWK.....",
    ".KWWPPKBBBBBBBBBBBBBBBBBBBBBBBKPPWWK....",
    "..KKKKBLbLbLbLbLbLbLbLbLbLbLbBKPPWWK....",
    ".KDDDDKBBBBBBBBBBBBBBBBBBBBBBBKKKKKDDDK.",
    "KDDDDDdbLbLbLbLbLbLbLbLbLbLbLbGLbDDDDDDK",
    "KDDDDDDBBBBBBBBBBBBBBBBBBBBBBBBBBDDDDDDK",
    "KDDDDDDbbbbbbbbbbbbbbbbbbbbbbbbbbDDDDDDK",
    "KddddddddddddddddddddddddddddddddddddddK",
    ".KKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKK.",
    "........................................",
]

_KB_BODY_TAP_BOTH = [
    ".......KWWWWWWOOOOOWWWWWWWCCCCWWK.......",
    "......KWWWWWWOOoOOOWWWWWWWCCcCCWK.......",
    "......KWWWWWWOOOOOOWWWWWWWCCCCWWK.......",
    "......KWWWWWWWWWWWWWWWWWWWWWWWWWWK......",
    ".....KWWWWWWWWWWWWWWWWWWWWWWWWWWWWK.....",
    "....KWWPPKBBBBBBBBBBBBBBBBBBBBKPPWWK....",
    "....KWWPPKBLbLbLbLbLbLbLbLbLbBKPPWWK....",
    ".KDDDKKKKBKBBBBBBBBBBBBBBBBBBBKKKKKDDDK.",
    "KDDDDDdbLGbLbLbLbLbGbLbLbLbLbLGLbDDDDDDK",
    "KDDDDDDBBBBBBBBBBBBBBBBBBBBBBBBBBDDDDDDK",
    "KDDDDDDbbbbbbbbbbbbbbbbbbbbbbbbbbDDDDDDK",
    "KddddddddddddddddddddddddddddddddddddddK",
    ".KKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKK.",
    "........................................",
]

_KB_BODY_SLEEP_2 = list(_KB_BODY_IDLE)
_KB_BODY_SLEEP_2[0] = "......KWWWWWWWOOOOOWWWWWWWCCCCWWKK......"
_KB_BODY_SLEEP_2[1] = "......KWWWWWOOoOOOWWWWWWWCCcCCWWK......."

_KB_RAW_FRAMES: dict[str, list[str]] = {
    "idle_open": _pad(_KB_HEAD_OPEN + _KB_BODY_IDLE, 40, 32),
    "idle_blink": _pad(_KB_HEAD_BLINK + _KB_BODY_IDLE, 40, 32),
    "tap_left": _pad(_KB_HEAD_OPEN + _KB_BODY_TAP_LEFT, 40, 32),
    "tap_right": _pad(_KB_HEAD_OPEN + _KB_BODY_TAP_RIGHT, 40, 32),
    "tap_both": _pad(_KB_HEAD_HAPPY + _KB_BODY_TAP_BOTH, 40, 32),
    "happy": _pad(_KB_HEAD_HAPPY + _KB_BODY_IDLE, 40, 32),
    "sleep_1": _pad(_KB_HEAD_SLEEP + _KB_BODY_IDLE, 40, 32),
    "sleep_2": _pad(_KB_HEAD_SLEEP + _KB_BODY_SLEEP_2, 40, 32),
}


# ---------------------------------------------------------------------------
# Desktop Pet roam frames (32 x 32) — facing right by default
# ---------------------------------------------------------------------------
_PET_SIT_1 = [
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "..........KKK........KKK........",
    ".........KOOoK......KCCcK.......",
    "........KOPPPoK....KCPPPcK......",
    "........KOPPPoKKKKKKCPPPcK......",
    ".......KOOOWWOOOOOOOWCCCCcK.....",
    ".......KOWWWWOOoOOoOWCCcCCK.....",
    ".......KWWWWWWOOOOOOWWWWWWK.....",
    "......KWWWWWWWWWWWWWWWWWWWWK....",
    "......KWWWWEEWWWWWWWWEEWWWWK....",
    "......KWWWWEEWWWWWWWWEEWWWWK....",
    "......KWWPPWWWWKKWWWWWWPPWWK....",
    "......KWWWWWWWwPPwWWWWWWWWWK....",
    ".......KwWWWWWKwwKWWWWWWWWK.....",
    "........KKWWWWWWWWWWWWWWKK......",
    ".......KWWWWOOOOOOWWWWWWK.......",
    "......KWWWWOOoOOOOWWWWWWK..KK...",
    "......KWWWWCCCCCCCWWWWWWK.KCcK..",
    "......KWWWWWWWWWWWWWWWWWK.KOOK..",
    "......KWWWWWWWWWWWWWWWWWK.KoOK..",
    ".....KWWWWWWWWWWWWWWWWWWK.KCCK..",
    ".....KWWwWWWWWWWWWWWWwWWKKCCK...",
    ".....KWWKwwWWWWWWWWwwKWWKKOK....",
    ".....KWWK..KWWKKWWK..KWWKKK.....",
    ".....KKKK..KKKKKKKK..KKKK.......",
    "................................",
    "................................",
]

_PET_SIT_2 = list(_PET_SIT_1)
_PET_SIT_2[14] = "......KWWWWWWWWWWWWWWWWWWWWK...."
_PET_SIT_2[15] = "......KWWWEEEEWWWWWWEEEEWWWK...."
_PET_SIT_2[21] = "......KWWWWOOoOOOOWWWWWWK...KK.."
_PET_SIT_2[22] = "......KWWWWCCCCCCCWWWWWWK..KCcK."
_PET_SIT_2[23] = "......KWWWWWWWWWWWWWWWWWK..KOOK."
_PET_SIT_2[24] = "......KWWWWWWWWWWWWWWWWWK.KoOK.."

_PET_HAPPY = list(_PET_SIT_1)
_PET_HAPPY[14] = "......KWWWWEEWWWWWWWWEEWWWWK...."
_PET_HAPPY[15] = "......KWWWE..EWWWWWWE..EWWWK...."
_PET_HAPPY[16] = "......KWWPPWWPWWKKWWPWWPPWWK...."
_PET_HAPPY[18] = ".......KwWWWWKwwwwKWWWWWWWK....."

_PET_WALK_1 = [
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................KKK......KKK....",
    "...............KOOoK....KCCcK...",
    "..............KOPPPoKKKKCPPPcK..",
    "..............KOOOWWOOOOWCCCCcK.",
    "..............KOWWWOOoOoWCCcCCK.",
    "..............KWWWWWOOOOWWWWWWK.",
    ".............KWWWWWWWWWWWWWWWWWK",
    ".............KWWWWWWEEWWWWWWEEWK",
    ".............KWWWWWWEEWWWWWWEEWK",
    ".............KWWWWWPPWWWWWWPPWWK",
    ".............KWWWWWWWWKwwKWWWWWK",
    "..KKK..KKKKKKKWWWWWWWWWWWWWWWWKK",
    ".KCCcKKWWWWOOOWWWCCCCOOWWWWWWK..",
    "KOOoK.KWWWOoOOWWWCCcCOOWWWWWWK..",
    "KOOK..KWWWOOOOWWWCCCCOOWWWWWWK..",
    ".KKK..KWWWWWWWWWWWWWWWWWWWWWWK..",
    "......KWWWWWWWWWWWWWWWWWWWWWWK..",
    "......KwWWWWWWWWWWWWWWWWWWWWwK..",
    "......KWWwWWWWWWWWWWWWWWWWwWWK..",
    ".....KWWK.KWWK....KWWK...KWWK...",
    ".....KWWK.KWWK....KWWK...KWWK...",
    "....KWWK...KWWK..KWWK...KWWK....",
    "....KKKK...KKKK..KKKK...KKKK....",
    "................................",
    "................................",
]

_PET_WALK_2 = [
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................KKK......KKK....",
    "...............KOOoK....KCCcK...",
    "..............KOPPPoKKKKCPPPcK..",
    "..............KOOOWWOOOOWCCCCcK.",
    "..............KOWWWOOoOoWCCcCCK.",
    "..............KWWWWWOOOOWWWWWWK.",
    ".............KWWWWWWWWWWWWWWWWWK",
    ".............KWWWWWWEEWWWWWWEEWK",
    ".............KWWWWWWEEWWWWWWEEWK",
    ".............KWWWWWPPWWWWWWPPWWK",
    ".............KWWWWWWWWKwwKWWWWWK",
    "....KKKK.KKKKKWWWWWWWWWWWWWWWWKK",
    "...KCCcKKWWOOOWWWCCCCOOWWWWWWK..",
    "..KOoK.KWWOOoOWWWCCcCOOWWWWWWK..",
    "..KOOK.KWWWOOOWWWCCCCOOWWWWWWK..",
    "...KKK.KWWWWWWWWWWWWWWWWWWWWWK..",
    ".......KWWWWWWWWWWWWWWWWWWWWWK..",
    ".......KwWWWWWWWWWWWWWWWWWWWwK..",
    ".......KWWwWWWWWWWWWWWWWWWWwWWK.",
    ".......KWWK..KWWK.KWWK..KWWK....",
    ".......KWWK..KWWK.KWWK..KWWK....",
    ".......KWWK..KWWK.KWWK..KWWK....",
    ".......KKKK..KKKK.KKKK..KKKK....",
    "................................",
    "................................",
]

_PET_SLEEP_1 = [
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    ".......KKK......KKK.............",
    "......KOOoK....KCCcK............",
    ".....KOPPPoKKKKCPPPcK...........",
    "....KOOOWWOOOOOWCCCCcKKKKKK.....",
    "....KOWWWOOoOOoWCCcCCOOoOOOK....",
    "...KWWWWWWOOOOOOWWWWWCCCCCCOK...",
    "...KWWWWWWWWWWWWWWWWWWWWWWCcOK..",
    "...KWWWEEEEWWWWEEEEWWWWWWOOoOK..",
    "...KWWPPWWWWKKWWWWPPWWWWWOOOOK..",
    "...KWWWWWWWwPPwWWWWWWWWWWWWWwK..",
    "...KwWWWWWWwwwwWWWWWWWWWWWWwOK..",
    "...KWWwWWWWWWWWWWWWWWWWWWwCCcK..",
    "....KKwwwwwwwwwwwwwwwwwwKKCCC...",
    ".....KKKKKKKKKKKKKKKKKKKKKKK....",
    "................................",
    "................................",
    "................................",
]

_PET_SLEEP_2 = list(_PET_SLEEP_1)
_PET_SLEEP_2[18] = "....KOOOWWOOOOOWCCCCcK.........."
_PET_SLEEP_2[19] = "...KOWWWWOOoOOoWCCcCCKKKKKKK...."
_PET_SLEEP_2[20] = "...KWWWWWWOOOOOOWWWWWOOoOOOK...."

_PET_JUMP = [
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "...................KKK....KKK...",
    "..................KOOoK..KCCcK..",
    ".................KOPPPoKKCPPPcK.",
    ".................KOOOWWOOWCCCcK.",
    "................KOWWWOOoOWCCcCK.",
    "................KWWWWWOOOWWWWWK.",
    "...............KWWWWWWWWWWWWWWWK",
    "...............KWWWWWEEWWWWWEEWK",
    "...............KWWWWWEEWWWWWEEWK",
    "..KKK..........KWWWWPPWWKKWWPPWK",
    ".KOOoK....KKKKKKWWWWWWWwPPwWWWWK",
    "KOOoK...KKWWWOOOWWWWWWWKwwKWWWKK",
    "KOOK..KKWWWOoOOWWWCCCCWWWWWWKK..",
    ".KK..KWWWWOOOOOWWWCCcCWWWWWWK...",
    "....KWWWWWWWWWWWWWCCCCWWWWWKK...",
    "...KWWWWWWWWWWWWWWWWWWWWWKKWWK..",
    "..KWWwWWWWWWWWWWWWWWWWWwK.KWWK..",
    ".KWWK..KKWWWWWWWWWWwKKKK...KK...",
    "KWWK.....KKKKKKKKKK.............",
    "KKKK............................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
]

_PET_RAW_FRAMES: dict[str, list[str]] = {
    "sit_1": _pad(_PET_SIT_1, 32, 32),
    "sit_2": _pad(_PET_SIT_2, 32, 32),
    "walk_1": _pad(_PET_WALK_1, 32, 32),
    "walk_2": _pad(_PET_WALK_2, 32, 32),
    "sleep_1": _pad(_PET_SLEEP_1, 32, 32),
    "sleep_2": _pad(_PET_SLEEP_2, 32, 32),
    "happy": _pad(_PET_HAPPY, 32, 32),
    "jump": _pad(_PET_JUMP, 32, 32),
}


# ---------------------------------------------------------------------------
# Small pixel overlays
# ---------------------------------------------------------------------------
_HEART_GRID = [
    ".KK...KK.",
    "KHHK.KHHK",
    "KHhHKHHHK",
    "KHHHHHHHK",
    ".KHHHHHK.",
    "..KHHHK..",
    "...KHK...",
    "....K....",
]

_ZZZ_GRID = [
    ".......ZZZZZ",
    "..........z.",
    ".........Z..",
    "........z...",
    "ZZZZ...ZZZZZ",
    "...z........",
    "..Z.........",
    ".z..........",
    "ZZZZ........",
    "............",
]

_TRAY_ICON_GRID = _pad(
    [
        "................................",
        "................................",
        ".....KKK................KKK.....",
        "....KOOoK..............KCCcK....",
        "...KOPPPoK............KCPPPcK...",
        "...KOPPPoKKKKKKKKKKKKKKCPPPcK...",
        "..KOOOWWOOOOOOOOOOOOOWWCCCCcK...",
        "..KOOOWWOOoOOOOOOOoOOWWCCcCCK...",
        "..KOWWWWWOOOOOOOOOOOOOWWWWWWOK..",
        ".KOWWWWWWWOOOOOOOOOOOWWWWWWWWWK.",
        ".KWWWWWWWWWOOWWWWWOWWWWWWWWWWWK.",
        ".KWWWWWWWWWWWWWWWWWWWWWWWWWWWWK.",
        ".KWWWWEEEWWWWWWWWWWWWWWEEEWWWWK.",
        ".KWWWWEEEWWWWWWWWWWWWWWEEEWWWWK.",
        ".KWWWWEEEWWWWWWWWWWWWWWEEEWWWWK.",
        ".KWWPPWWWWWWWWWKKWWWWWWWWPPWWWK.",
        ".KWWWWWWWWWWWWwPPwWWWWWWWWWWWWK.",
        ".KWWWWWWWWWWWWKwwKWWWWWWWWWWWWK.",
        ".KwWWWWWWWWWWWWWWWWWWWWWWWWWWwK.",
        "..KwWWWWWWWWWWWWWWWWWWWWWWWWwK..",
        "...KKWWWWWWWWWWWWWWWWWWWWWWKK...",
        ".....KKKKWWWWWWWWWWWWWWKKKK.....",
        ".........KKKKKKKKKKKKKK.........",
        "................................",
    ],
    32,
    24,
)


def grid_to_pixmap(
    grid: list[str],
    scale: int = 4,
    flip_x: bool = False,
    palette: dict[str, str] | None = None,
) -> QPixmap:
    """Convert a character grid into a crisp scaled QPixmap."""
    colors = palette if palette is not None else _BASE_PALETTE
    height = len(grid)
    width = max((len(row) for row in grid), default=1)
    image = QImage(width, height, QImage.Format_ARGB32)
    image.fill(Qt.transparent)

    for y, row in enumerate(grid):
        for x, ch in enumerate(row):
            hex_color = colors.get(ch)
            if hex_color is None:
                continue
            tx = (width - 1 - x) if flip_x else x
            image.setPixelColor(tx, y, QColor(hex_color))

    pixmap = QPixmap.fromImage(image)
    if scale > 1:
        pixmap = pixmap.scaled(
            width * scale,
            height * scale,
            Qt.IgnoreAspectRatio,
            Qt.FastTransformation,
        )
    return pixmap


def get_keyboard_frames(scale: int = 4, cat_id: str = DEFAULT_CAT_ID) -> dict[str, QPixmap]:
    """Return all Keyboard Cat frames (40x32 scaled by `scale`)."""
    palette = get_cat_palette(cat_id)
    return {
        name: grid_to_pixmap(grid, scale=scale, palette=palette)
        for name, grid in _KB_RAW_FRAMES.items()
    }


def get_pet_frames(
    scale: int = 4, flip_x: bool = False, cat_id: str = DEFAULT_CAT_ID
) -> dict[str, QPixmap]:
    """Return all Desktop Pet roam frames (32x32 scaled by `scale`)."""
    palette = get_cat_palette(cat_id)
    return {
        name: grid_to_pixmap(grid, scale=scale, flip_x=flip_x, palette=palette)
        for name, grid in _PET_RAW_FRAMES.items()
    }


def get_overlays(scale: int = 4) -> dict[str, QPixmap]:
    """Return small floating pixel overlays (heart, zzz)."""
    overlay_scale = max(1, scale - 1)
    return {
        "heart": grid_to_pixmap(_HEART_GRID, scale=overlay_scale, palette=_BASE_PALETTE),
        "zzz": grid_to_pixmap(_ZZZ_GRID, scale=overlay_scale, palette=_BASE_PALETTE),
    }


def create_tray_icon(cat_id: str = DEFAULT_CAT_ID) -> QIcon:
    """Create a crisp QIcon of the selected cat face."""
    palette = get_cat_palette(cat_id)
    pm = grid_to_pixmap(_TRAY_ICON_GRID, scale=2, palette=palette)
    canvas = QPixmap(64, 64)
    canvas.fill(Qt.transparent)
    painter = QPainter(canvas)
    painter.drawPixmap(0, 8, pm)
    painter.end()
    return QIcon(canvas)
