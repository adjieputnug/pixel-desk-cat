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
