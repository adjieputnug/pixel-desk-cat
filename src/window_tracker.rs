//! Window/dialog geometry tracker for X11 (`wmctrl`) and KDE Plasma 6 KWin Wayland.
//!
//! Returns top-edge `(x, y, width)` ledges so roaming cats can jump onto and
//! perch on open windows and dialogs across both XWayland/X11 and native Wayland.

use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Ledge {
    pub x: i32,
    pub y: i32,
    pub w: i32,
}

pub struct WindowTracker {
    kwin_cache_ts: Option<Instant>,
    kwin_cache: Vec<Ledge>,
}

impl WindowTracker {
    pub fn new() -> Self {
        Self {
            kwin_cache_ts: None,
            kwin_cache: Vec::new(),
        }
    }

    pub fn get_window_ledges(&mut self) -> Vec<Ledge> {
        let mut ledges = get_wmctrl_ledges();
        let kwin_ledges = self.get_kwin_wayland_ledges();
        let mut seen: HashSet<Ledge> = ledges.iter().copied().collect();
        for l in kwin_ledges {
            if seen.insert(l) {
                ledges.push(l);
            }
        }
        ledges
    }

    fn get_kwin_wayland_ledges(&mut self) -> Vec<Ledge> {
        let now = Instant::now();
        if let Some(ts) = self.kwin_cache_ts {
            if now.duration_since(ts) < Duration::from_secs(4) {
                return self.kwin_cache.clone();
            }
        }
        self.kwin_cache_ts = Some(now);

        let is_wayland = env::var("XDG_SESSION_TYPE").ok().as_deref() == Some("wayland");
        if !is_wayland {
            return Vec::new();
        }

        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| (d.as_millis() % 100_000_000) as u64)
            .unwrap_or(12345);
        let runtime_dir = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
        let script_path = PathBuf::from(runtime_dir).join("pdc_kwin_ledges.js");
        let plugin_name = "pdc_window_ledges";

        let js = format!(
            "const list = workspace.windowList();\n\
             for (let i = 0; i < list.length; i++) {{\n\
               const w = list[i];\n\
               if (!w || !w.normalWindow || w.minimized) continue;\n\
               const cap = (w.caption || '').toLowerCase();\n\
               if (cap.indexOf('pixel desk cat') !== -1) continue;\n\
               const g = w.frameGeometry;\n\
               if (!g) continue;\n\
               console.warn('PDC_LEDGE:{nonce}:' + Math.round(g.x) + ',' + Math.round(g.y) + ',' + Math.round(g.width));\n\
             }}\n"
        );

        if fs::write(&script_path, js).is_err() {
            return self.kwin_cache.clone();
        }

        let _ = Command::new("gdbus")
            .args([
                "call",
                "--session",
                "--dest",
                "org.kde.KWin",
                "--object-path",
                "/Scripting",
                "--method",
                "org.kde.kwin.Scripting.unloadScript",
                plugin_name,
            ])
            .output();

        let Ok(load) = Command::new("gdbus")
            .args([
                "call",
                "--session",
                "--dest",
                "org.kde.KWin",
                "--object-path",
                "/Scripting",
                "--method",
                "org.kde.kwin.Scripting.loadScript",
                &script_path.to_string_lossy(),
                plugin_name,
            ])
            .output()
        else {
            return self.kwin_cache.clone();
        };

        if !load.status.success() {
            return self.kwin_cache.clone();
        }

        let _ = Command::new("gdbus")
            .args([
                "call",
                "--session",
                "--dest",
                "org.kde.KWin",
                "--object-path",
                "/Scripting",
                "--method",
                "org.kde.kwin.Scripting.start",
            ])
            .output();

        thread::sleep(Duration::from_millis(80));

        let _ = Command::new("gdbus")
            .args([
                "call",
                "--session",
                "--dest",
                "org.kde.KWin",
                "--object-path",
                "/Scripting",
                "--method",
                "org.kde.kwin.Scripting.unloadScript",
                plugin_name,
            ])
            .output();

        let Ok(logs) = Command::new("journalctl")
            .args([
                "--user",
                "-u",
                "plasma-kwin_wayland.service",
                "-n",
                "60",
                "--no-pager",
            ])
            .output()
        else {
            return self.kwin_cache.clone();
        };

        let prefix = format!("PDC_LEDGE:{nonce}:");
        let stdout = String::from_utf8_lossy(&logs.stdout);
        let mut ledges = Vec::new();
        let mut seen = HashSet::new();

        for line in stdout.lines() {
            let Some(pos) = line.find(&prefix) else {
                continue;
            };
            let rest = line[pos + prefix.len()..].trim();
            let mut nums = rest.split(',');
            let (Some(xs), Some(ys), Some(ws)) = (nums.next(), nums.next(), nums.next()) else {
                continue;
            };
            let (Ok(x), Ok(y), Ok(w)) = (
                xs.trim().parse::<i32>(),
                ys.trim().parse::<i32>(),
                ws.trim().parse::<i32>(),
            ) else {
                continue;
            };
            if y < 40 || w < 120 {
                continue;
            }
            let entry = Ledge { x, y, w };
            if seen.insert(entry) {
                ledges.push(entry);
            }
        }

        self.kwin_cache = ledges.clone();
        ledges
    }
}

fn get_wmctrl_ledges() -> Vec<Ledge> {
    let Ok(out) = Command::new("wmctrl").arg("-lG").output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut ledges = Vec::new();
    for line in stdout.lines() {
        let mut parts = line.split_whitespace();
        let _wid = parts.next();
        let Some(desktop) = parts.next() else { continue };
        let Some(xs) = parts.next() else { continue };
        let Some(ys) = parts.next() else { continue };
        let Some(ws) = parts.next() else { continue };
        let _hs = parts.next();
        let _host = parts.next();
        let title: String = parts.collect::<Vec<_>>().join(" ");
        if desktop == "-1" {
            continue;
        }
        if title.to_ascii_lowercase().contains("pixel desk cat") {
            continue;
        }
        let (Ok(x), Ok(y), Ok(w)) = (xs.parse::<i32>(), ys.parse::<i32>(), ws.parse::<i32>())
        else {
            continue;
        };
        if y < 80 || w < 120 {
            continue;
        }
        ledges.push(Ledge { x, y, w });
    }
    ledges
}

/// Spawn a lightweight cursor watcher tailored to the active Linux desktop:
/// - Hyprland Wayland (`HYPRLAND_INSTANCE_SIGNATURE`): polls `hyprctl cursorpos`
/// - KDE Plasma Wayland (`XDG_CURRENT_DESKTOP` contains `KDE` + `WAYLAND_DISPLAY`):
///   uses KWin Scripting `workspace.cursorPosChanged`
/// - All other X11 / Wayland DEs (GNOME, XFCE, Sway, i3, etc.): exits immediately
///   and relies on `evdev` relative motion + X11 `QueryPointer`.
pub fn spawn_cursor_watcher(tx: std::sync::mpsc::Sender<(i32, i32)>) {
    use std::thread;
    use std::time::Duration;

    let has_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    let has_hyprland = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some();
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_ascii_uppercase();

    if has_hyprland {
        thread::spawn(move || {
            let mut last = None;
            while let Ok(out) = Command::new("hyprctl").arg("cursorpos").output() {
                if !out.status.success() {
                    break;
                }
                let txt = String::from_utf8_lossy(&out.stdout);
                let mut parts = txt.split(',');
                if let (Some(xs), Some(ys)) = (parts.next(), parts.next())
                    && let (Ok(x), Ok(y)) = (xs.trim().parse::<i32>(), ys.trim().parse::<i32>())
                {
                    let pos = (x, y);
                    if last != Some(pos) {
                        last = Some(pos);
                        if tx.send(pos).is_err() {
                            break;
                        }
                    }
                }
                thread::sleep(Duration::from_millis(70));
            }
        });
        return;
    }

    if has_wayland && desktop.contains("KDE") {
        spawn_kwin_cursor_watcher(tx);
    }
}

fn spawn_kwin_cursor_watcher(tx: std::sync::mpsc::Sender<(i32, i32)>) {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;
    use std::thread;

    thread::spawn(move || {
        let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("/tmp"));
        let script_path = runtime_dir.join("pdc_kwin_cursor.js");
        let plugin = "pdc_cursor_tracker";

        let js = r#"
let _pdcLast = 0;
let _pdcX = -1;
let _pdcY = -1;
function _pdcEmit() {
    const now = Date.now();
    if (now - _pdcLast < 60) return;
    const p = workspace.cursorPos;
    const x = Math.round(p.x);
    const y = Math.round(p.y);
    if (x === _pdcX && y === _pdcY) return;
    _pdcX = x;
    _pdcY = y;
    _pdcLast = now;
    console.warn("PDC_CUR:" + x + "," + y);
}
if (typeof workspace.cursorPosChanged === "function") {
    workspace.cursorPosChanged.connect(_pdcEmit);
}
_pdcEmit();
"#;
        if std::fs::write(&script_path, js).is_err() {
            return;
        }

        let _ = Command::new("gdbus")
            .args([
                "call", "--session",
                "--dest", "org.kde.KWin",
                "--object-path", "/Scripting",
                "--method", "org.kde.kwin.Scripting.unloadScript",
                plugin,
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();

        let loaded = Command::new("gdbus")
            .args([
                "call", "--session",
                "--dest", "org.kde.KWin",
                "--object-path", "/Scripting",
                "--method", "org.kde.kwin.Scripting.loadScript",
                &script_path.to_string_lossy(),
                plugin,
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();

        if !loaded.map(|s| s.success()).unwrap_or(false) {
            return;
        }

        let _ = Command::new("gdbus")
            .args([
                "call", "--session",
                "--dest", "org.kde.KWin",
                "--object-path", "/Scripting",
                "--method", "org.kde.kwin.Scripting.start",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();

        let Ok(mut child) = Command::new("journalctl")
            .args([
                "--user",
                "-u", "plasma-kwin_wayland.service",
                "-f", "-n", "0", "--no-pager",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        else {
            return;
        };

        if let Some(stdout) = child.stdout.take() {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                if let Some(idx) = line.find("PDC_CUR:") {
                    let coords = line[idx + "PDC_CUR:".len()..].trim();
                    let mut parts = coords.split(',');
                    if let (Some(xs), Some(ys)) = (parts.next(), parts.next())
                        && let (Ok(x), Ok(y)) = (xs.trim().parse::<i32>(), ys.trim().parse::<i32>())
                    {
                        if tx.send((x, y)).is_err() {
                            break;
                        }
                    }
                }
            }
        }
        let _ = child.kill();
        let _ = child.wait();
    });
}
