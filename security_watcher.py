"""Security event watcher for ClamAV EDR & firewalld with cat meow alerts."""

from __future__ import annotations

import math
import os
import re
import shutil
import struct
import subprocess
import threading
import time
import wave
from pathlib import Path

from PyQt5.QtCore import QObject, pyqtSignal

_CACHE_DIR = Path(os.environ.get("XDG_CACHE_HOME", Path.home() / ".cache")) / "pixel-desk-cat"
_MEOW_WAV = _CACHE_DIR / "meow.wav"

_ALERT_COOLDOWN_SEC = 3.0
_FOUND_RE = re.compile(r"(?:clamd|clamonacc)(?:\[\d+\])?:\s+.*:\s+([^:]+?)\s+FOUND\b")
_MALWARE_RE = re.compile(r"Malware \[([^\]]+)\]")
_FW_KEYWORDS = ("FINAL_REJECT", "REJECT", "DROP", "BLOCK", "DENIED")
_UNITS = (
    "clamd@scan.service",
    "clamav-clamonacc.service",
    "clam-watcher.service",
    "firewalld.service",
)


def _ensure_meow_wav() -> Path:
    """Generate and cache a soft synthesized cat meow WAV file."""
    if _MEOW_WAV.is_file() and _MEOW_WAV.stat().st_size > 1000:
        return _MEOW_WAV

    _CACHE_DIR.mkdir(parents=True, exist_ok=True)
    sample_rate = 22050
    duration = 0.55
    n_samples = int(sample_rate * duration)
    phase = 0.0

    frames = bytearray()
    for i in range(n_samples):
        t = i / sample_rate
        p = t / duration  # 0.0 -> 1.0

        # Pitch contour: rise gently 620Hz -> 900Hz, then fall -> 480Hz
        if p < 0.28:
            u = p / 0.28
            freq = 620.0 + 280.0 * math.sin(u * math.pi * 0.5)
        else:
            u = (p - 0.28) / 0.72
            freq = 900.0 - 420.0 * (u ** 1.15)

        # Gentle vibrato for cat-like inflection
        freq *= 1.0 + 0.015 * math.sin(2.0 * math.pi * 6.5 * t)

        phase += 2.0 * math.pi * freq / sample_rate
        # Harmonics for a bright "me-ow" tone
        sample = (
            0.55 * math.sin(phase)
            + 0.28 * math.sin(2.0 * phase)
            + 0.12 * math.sin(3.0 * phase)
            + 0.05 * math.sin(4.0 * phase)
        )

        # Smooth attack & decay envelope
        if p < 0.10:
            env = p / 0.10
        elif p > 0.65:
            env = max(0.0, (1.0 - p) / 0.35) ** 1.4
        else:
            env = 1.0

        val = int(max(-1.0, min(1.0, sample * env * 0.55)) * 32767)
        frames.extend(struct.pack("<h", val))

    with wave.open(str(_MEOW_WAV), "wb") as wf:
        wf.setnchannels(1)
        wf.setsampwidth(2)
        wf.setframerate(sample_rate)
        wf.writeframes(bytes(frames))

    return _MEOW_WAV


def play_meow() -> None:
    """Play the cat meow sound asynchronously using available Linux audio player."""
    try:
        wav_path = _ensure_meow_wav()
    except OSError:
        return

    for cmd in ("pw-play", "paplay", "aplay"):
        exe = shutil.which(cmd)
        if exe is not None:
            try:
                subprocess.Popen(
                    [exe, str(wav_path)],
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
            except OSError:
                pass
            return


class SecurityWatcher(QObject):
    """Background journalctl watcher for ClamAV EDR and firewalld threat events."""

    threat_detected = pyqtSignal(str, str)

    def __init__(self, parent: QObject | None = None) -> None:
        super().__init__(parent)
        self._stop_event = threading.Event()
        self._proc: subprocess.Popen[str] | None = None
        self._thread: threading.Thread | None = None
        self._last_alert_ts = 0.0

    def start(self) -> None:
        if self._thread is not None and self._thread.is_alive():
            return
        self._stop_event.clear()
        self._thread = threading.Thread(target=self._run, daemon=True)
        self._thread.start()

    def stop(self) -> None:
        self._stop_event.set()
        proc = self._proc
        if proc is not None and proc.poll() is None:
            try:
                proc.terminate()
                proc.wait(timeout=1.5)
            except (OSError, subprocess.TimeoutExpired):
                try:
                    proc.kill()
                except OSError:
                    pass

    def _emit_alert(self, source: str, detail: str) -> None:
        now = time.monotonic()
        if now - self._last_alert_ts < _ALERT_COOLDOWN_SEC:
            return
        self._last_alert_ts = now
        self.threat_detected.emit(source, detail)

    def _parse_line(self, line: str) -> None:
        if "FOUND" in line:
            match = _FOUND_RE.search(line)
            name = match.group(1).strip() if match else "threat"
            self._emit_alert("Antivirus", f"Isolating: {name}")
            return

        if "Malware [" in line or "Secured in" in line:
            match = _MALWARE_RE.search(line)
            detail = f"Isolating: {match.group(1).strip()}" if match else "Isolating threat!"
            self._emit_alert("Antivirus", detail)
            return

        if "firewalld" in line:
            upper = line.upper()
            if any(kw in upper for kw in _FW_KEYWORDS):
                self._emit_alert("Firewall", "Threat blocked!")

    def _run(self) -> None:
        journalctl = shutil.which("journalctl")
        if journalctl is None:
            return

        cmd = [journalctl]
        for unit in _UNITS:
            cmd.extend(["-u", unit])
        cmd.extend(["-f", "-n", "0", "--no-pager"])

        while not self._stop_event.is_set():
            try:
                self._proc = subprocess.Popen(
                    cmd,
                    stdout=subprocess.PIPE,
                    stderr=subprocess.DEVNULL,
                    text=True,
                    bufsize=1,
                )
                assert self._proc.stdout is not None
                for line in self._proc.stdout:
                    if self._stop_event.is_set():
                        break
                    self._parse_line(line)
            except OSError:
                break
            finally:
                if self._proc is not None and self._proc.poll() is None:
                    try:
                        self._proc.terminate()
                    except OSError:
                        pass
                self._proc = None

            if not self._stop_event.is_set():
                time.sleep(2.0)
