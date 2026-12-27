//! Pixel Desk Cat (Rust)
//! Ultra-lightweight unified Keyboard Cat & Free-Roam Desktop Pet using x11rb + ksni.

mod input_evdev;
mod pixel_font;
mod png_icon;
mod sprites_data;
mod media_watcher;
mod window_tracker;

use std::collections::HashSet;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ksni::blocking::TrayMethods;
use ksni::{Icon, MenuItem, ToolTip};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use x11rb::connection::Connection;
use x11rb::protocol::shape::{self, ConnectionExt as ShapeExt};
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use x11rb::wrapper::ConnectionExt as _;

use input_evdev::{start_evdev_listener, InputKind};
use media_watcher::{MediaActivity, MediaState};
use pixel_font::{
    badge_width, draw_badge, draw_wrapped_badge, wrap_text_for_width, wrapped_badge_height,
    wrapped_badge_width,
};
use png_icon::write_rgba_png;
use sprites_data::*;
use window_tracker::{Ledge, WindowTracker};

const OVERLAY_RESERVE_PX: usize = 54;
const MAX_CATS: usize = 20;
const IDLE_ROAM_TIMEOUT_SEC: u64 = 30;
const IDLE_SLEEP_TIMEOUT_SEC: u64 = 600;
const TAP_RESET_MS: u64 = 140;
const HAPPY_DURATION_MS: u64 = 900;

struct Rng(u64);

impl Rng {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        Self(nanos ^ 0xA076_1D64_78BD_642F)
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) / ((1u64 << 53) as f64)
    }

    fn range_i32(&mut self, lo: i32, hi_inclusive: i32) -> i32 {
        if hi_inclusive <= lo {
            return lo;
        }
        let span = (hi_inclusive - lo + 1) as u64;
        lo + (self.next_u64() % span) as i32
    }

    fn range_f64(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.f64()
    }
}

#[derive(Serialize, Deserialize, Clone)]
struct CatConfig {
    #[serde(default = "default_cat")]
    cat_id: String,
    #[serde(default = "default_scale")]
    scale: u16,
    #[serde(default = "default_true")]
    show_counter: bool,
    #[serde(default = "default_true")]
    always_on_top: bool,
    #[serde(default = "default_true")]
    jump_on_windows: bool,
    #[serde(default = "default_true")]
    click_through: bool,
    #[serde(default)]
    cursor_play: bool,
    #[serde(default)]
    always_roam: bool,
    #[serde(default = "default_true")]
    watch_video: bool,
    #[serde(default = "default_true")]
    listen_music: bool,
}

fn default_cat() -> String {
    DEFAULT_CAT_ID.into()
}
fn default_scale() -> u16 {
    4
}
fn default_true() -> bool {
    true
}

impl Default for CatConfig {
    fn default() -> Self {
        Self {
            cat_id: default_cat(),
            scale: default_scale(),
            show_counter: true,
            always_on_top: true,
            jump_on_windows: true,
            click_through: true,
            cursor_play: false,
            always_roam: false,
            watch_video: true,
            listen_music: true,
        }
    }
}

fn xdg_config_home() -> PathBuf {
    if let Ok(v) = env::var("XDG_CONFIG_HOME") {
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    let home = env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".config")
}

fn xdg_data_home() -> PathBuf {
    if let Ok(v) = env::var("XDG_DATA_HOME") {
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    let home = env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".local/share")
}

fn config_path() -> PathBuf {
    xdg_config_home().join("pixel-desk-cat/config.json")
}

fn autostart_path() -> PathBuf {
    xdg_config_home().join("autostart/pixel-desk-cat.desktop")
}

fn is_autostart_enabled() -> bool {
    autostart_path().is_file()
}

fn set_autostart_enabled(enabled: bool) {
    let path = autostart_path();
    if enabled {
        let exe_dir = env::current_exe()
            .ok()
            .and_then(|p| {
                p.parent()
                    .and_then(|t| t.parent())
                    .and_then(|r| r.parent())
                    .map(|p| p.to_path_buf())
            })
            .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        let run_sh = exe_dir.join("run.sh");
        let exec_target = if run_sh.is_file() {
            run_sh
        } else {
            env::current_exe().unwrap_or(run_sh)
        };
        let icon_file = xdg_data_home().join("icons/hicolor/64x64/apps/pixel-desk-cat.png");
        let entry = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=Pixel Desk Cat\n\
             Comment=Lightweight pixelated Desktop Pet and Keyboard Cat\n\
             Exec=\"{}\"\n\
             Icon={}\n\
             Terminal=false\n\
             Categories=Utility;Amusement;\n\
             StartupNotify=false\n\
             X-GNOME-Autostart-enabled=true\n",
            exec_target.display(),
            icon_file.display()
        );
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, entry);
    } else if path.exists() {
        let _ = fs::remove_file(path);
    }
}

fn acquire_single_instance_lock() -> Option<File> {
    let runtime_dir = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    let lock_path = PathBuf::from(runtime_dir).join("pixel-desk-cat.lock");
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(lock_path)
        .ok()?;
    if file.try_lock().is_err() {
        return None;
    }
    Some(file)
}

fn load_config_raw() -> (CatConfig, Vec<String>, Map<String, Value>) {
    let Ok(txt) = fs::read_to_string(config_path()) else {
        return (CatConfig::default(), Vec::new(), Map::new());
    };
    let raw_map: Map<String, Value> = serde_json::from_str(&txt).unwrap_or_default();
    let mut cfg: CatConfig = serde_json::from_str(&txt).unwrap_or_default();
    if !CAT_MODELS.iter().any(|(id, _)| *id == cfg.cat_id) {
        cfg.cat_id = DEFAULT_CAT_ID.into();
    }
    cfg.scale = cfg.scale.clamp(2, 5);

    let mut cfg_cats = Vec::new();
    if let Some(Value::Array(arr)) = raw_map.get("cats") {
        for item in arr {
            if let Some(s) = item.as_str() {
                if CAT_MODELS.iter().any(|(id, _)| *id == s) {
                    cfg_cats.push(s.to_string());
                }
            }
        }
    }
    (cfg, cfg_cats, raw_map)
}

fn save_active_cats(cats: &[CatEntity]) {
    let path = config_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut map = fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str::<Map<String, Value>>(&t).ok())
        .unwrap_or_default();

    let ids: Vec<Value> = cats.iter().map(|c| Value::String(c.cat_id.clone())).collect();
    let roam: Vec<Value> = cats.iter().map(|c| Value::Bool(c.always_roam)).collect();
    map.insert("cats".into(), Value::Array(ids));
    map.insert("cat_roam".into(), Value::Array(roam));

    if let Ok(json) = serde_json::to_string_pretty(&Value::Object(map)) {
        let _ = fs::write(&path, format!("{json}\n"));
    }
}

fn save_config(cfg: &CatConfig) {
    let path = config_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut map = fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str::<Map<String, Value>>(&t).ok())
        .unwrap_or_default();

    map.remove("mode");
    map.insert("cat_id".into(), Value::String(cfg.cat_id.clone()));
    map.insert("scale".into(), Value::Number(cfg.scale.into()));
    map.insert("show_counter".into(), Value::Bool(cfg.show_counter));
    map.insert("always_on_top".into(), Value::Bool(cfg.always_on_top));
    map.insert("jump_on_windows".into(), Value::Bool(cfg.jump_on_windows));
    map.insert("watch_video".into(), Value::Bool(cfg.watch_video));
    map.insert("listen_music".into(), Value::Bool(cfg.listen_music));
    map.insert("click_through".into(), Value::Bool(cfg.click_through));
    map.insert("cursor_play".into(), Value::Bool(cfg.cursor_play));
    map.insert("always_roam".into(), Value::Bool(cfg.always_roam));

    if let Ok(json) = serde_json::to_string_pretty(&map) {
        let _ = fs::write(path, json + "\n");
    }
}

fn parse_hex(s: &str) -> (u8, u8, u8) {
    let h = s.trim_start_matches('#');
    if h.len() != 6 {
        return (255, 255, 255);
    }
    let r = u8::from_str_radix(&h[0..2], 16).unwrap_or(255);
    let g = u8::from_str_radix(&h[2..4], 16).unwrap_or(255);
    let b = u8::from_str_radix(&h[4..6], 16).unwrap_or(255);
    (r, g, b)
}

fn lookup_color(cat_id: &str, ch: u8) -> Option<(u8, u8, u8)> {
    if ch == b'.' || ch == b' ' {
        return None;
    }
    if let Some((_, ovr)) = CAT_PALETTES.iter().find(|(id, _)| *id == cat_id) {
        if let Some((_, hex)) = ovr.iter().find(|(k, _)| *k == ch) {
            return Some(parse_hex(hex));
        }
    }
    BASE_PALETTE
        .iter()
        .find(|(k, _)| *k == ch)
        .map(|(_, hex)| parse_hex(hex))
}

fn blit_grid_bgra(
    buf: &mut [u8],
    buf_w: usize,
    buf_h: usize,
    grid: &[&str],
    cat_id: &str,
    ox: usize,
    oy: usize,
    scale: usize,
    flip_x: bool,
) {
    for (gy, row) in grid.iter().enumerate() {
        let bytes = row.as_bytes();
        let rw = bytes.len();
        for (gx, &ch) in bytes.iter().enumerate() {
            let Some((r, g, b)) = lookup_color(cat_id, ch) else {
                continue;
            };
            let px_x = if flip_x { rw - 1 - gx } else { gx };
            for sy in 0..scale {
                let y = oy + gy * scale + sy;
                if y >= buf_h {
                    continue;
                }
                for sx in 0..scale {
                    let x = ox + px_x * scale + sx;
                    if x >= buf_w {
                        continue;
                    }
                    let idx = (y * buf_w + x) * 4;
                    buf[idx] = b;
                    buf[idx + 1] = g;
                    buf[idx + 2] = r;
                    buf[idx + 3] = 255;
                }
            }
        }
    }
}

#[inline]
fn put_premul(buf: &mut [u8], bw: usize, bh: usize, x: i32, y: i32, rgba: (u8, u8, u8, u8)) {
    if x < 0 || y < 0 {
        return;
    }
    let (ux, uy) = (x as usize, y as usize);
    if ux >= bw || uy >= bh {
        return;
    }
    let idx = (uy * bw + ux) * 4;
    let a = rgba.3 as u16;
    buf[idx] = ((rgba.2 as u16 * a) / 255) as u8;
    buf[idx + 1] = ((rgba.1 as u16 * a) / 255) as u8;
    buf[idx + 2] = ((rgba.0 as u16 * a) / 255) as u8;
    buf[idx + 3] = rgba.3;
}

fn fill_circle(
    buf: &mut [u8],
    bw: usize,
    bh: usize,
    cx: i32,
    cy: i32,
    radius: i32,
    rgba: (u8, u8, u8, u8),
) {
    let r2 = radius * radius;
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            if dx * dx + dy * dy <= r2 {
                put_premul(buf, bw, bh, cx + dx, cy + dy, rgba);
            }
        }
    }
}

/// Draw a classic Tom & Jerry cartoon fight dust cloud with swirling puffs & comic word.
fn draw_fight_cloud(
    buf: &mut [u8],
    bw: usize,
    bh: usize,
    tick: u64,
    word: &str,
) {
    let cx = (bw as i32) / 2;
    let cy = OVERLAY_RESERVE_PX as i32 + ((bh as i32 - OVERLAY_RESERVE_PX as i32) / 2);
    let base_r = ((bw.min(bh) as i32) / 4).max(16);

    // Outer puff ring rotating slightly with tick
    let puffs: [(i32, i32, i32); 7] = [
        (0, 0, base_r + 6),
        (-base_r, -4, base_r - 2),
        (base_r, -4, base_r - 2),
        (-base_r / 2, -base_r + 2, base_r - 3),
        (base_r / 2, -base_r + 2, base_r - 3),
        (-base_r / 2, base_r - 2, base_r - 3),
        (base_r / 2, base_r - 2, base_r - 3),
    ];
    let wobble = if tick % 4 < 2 { 2 } else { -2 };

    // Dark outline behind puffs
    for &(ox, oy, r) in &puffs {
        fill_circle(buf, bw, bh, cx + ox + wobble, cy + oy, r + 2, (43, 33, 30, 245));
    }
    // Warm cream cloud fill
    for &(ox, oy, r) in &puffs {
        fill_circle(buf, bw, bh, cx + ox + wobble, cy + oy, r, (255, 246, 224, 245));
    }
    // Inner light puff highlights
    fill_circle(buf, bw, bh, cx - 4 + wobble, cy - 4, base_r / 2, (255, 255, 255, 255));
    // Flying cartoon stars/dots
    let sx = if tick % 6 < 3 { -base_r - 8 } else { base_r + 8 };
    let sy = if tick % 8 < 4 { -base_r / 2 } else { base_r / 2 };
    fill_circle(buf, bw, bh, cx + sx, cy + sy, 4, (255, 200, 60, 255));
    fill_circle(buf, bw, bh, cx - sx, cy - sy, 3, (255, 95, 95, 255));

    // Comic impact word badge centered on the fight cloud
    let tw = badge_width(word, 1);
    let bx = (cx - tw / 2).max(2);
    let by = (cy - 7).max(4);
    draw_badge(
        buf,
        bw,
        bh,
        bx,
        by,
        word,
        (210, 46, 46, 245),
        (255, 214, 70, 255),
        (255, 252, 240),
        1,
    );
}

fn render_tray_icon(cat_id: &str) -> Icon {
    let grid = TRAY_ICON_GRID;
    let gh = grid.len();
    let gw = grid.iter().map(|r| r.len()).max().unwrap_or(32);
    let scale = 2usize;
    let w = gw * scale;
    let h = gh * scale;
    let mut data = vec![0u8; w * h * 4];
    for (gy, row) in grid.iter().enumerate() {
        for (gx, &ch) in row.as_bytes().iter().enumerate() {
            let Some((r, g, b)) = lookup_color(cat_id, ch) else {
                continue;
            };
            for sy in 0..scale {
                for sx in 0..scale {
                    let idx = ((gy * scale + sy) * w + (gx * scale + sx)) * 4;
                    data[idx] = 255;
                    data[idx + 1] = r;
                    data[idx + 2] = g;
                    data[idx + 3] = b;
                }
            }
        }
    }
    Icon {
        width: w as i32,
        height: h as i32,
        data,
    }
}

fn export_icon_png(path: &Path, cat_id: &str) -> std::io::Result<()> {
    let grid = TRAY_ICON_GRID;
    let scale = 2usize;
    let w = 64usize;
    let h = 64usize;
    let y_off = 8usize;
    let mut rgba = vec![0u8; w * h * 4];
    for (gy, row) in grid.iter().enumerate() {
        for (gx, &ch) in row.as_bytes().iter().enumerate() {
            let Some((r, g, b)) = lookup_color(cat_id, ch) else {
                continue;
            };
            for sy in 0..scale {
                let y = y_off + gy * scale + sy;
                if y >= h {
                    continue;
                }
                for sx in 0..scale {
                    let x = gx * scale + sx;
                    if x >= w {
                        continue;
                    }
                    let idx = (y * w + x) * 4;
                    rgba[idx] = r;
                    rgba[idx + 1] = g;
                    rgba[idx + 2] = b;
                    rgba[idx + 3] = 255;
                }
            }
        }
    }
    write_rgba_png(path, w as u32, h as u32, &rgba)
}

enum TrayCmd {
    PetAll,
    SetCat(String),
    AddCat(Option<String>),
    RemoveLastCat,
    SetScale(u16),
    ToggleAlwaysRoam(bool),
    ToggleCatRoam(usize, bool),
    ToggleCursorPlay(bool),
    ToggleClickThrough(bool),
    ToggleCounter(bool),
    ResetCounter,
    ToggleAlwaysOnTop(bool),
    ToggleJumpOnWindows(bool),
    ToggleWatchVideo(bool),
    ToggleListenMusic(bool),
    QuitAll,
}

struct CatTray {
    cfg: CatConfig,
    cat_count: usize,
    cat_modes: Vec<(String, bool)>,
    tx: Sender<TrayCmd>,
    icon: Icon,
    autostart: bool,
}

impl ksni::Tray for CatTray {
    fn id(&self) -> String {
        "pixel-desk-cat".into()
    }
    fn title(&self) -> String {
        "Pixel Desk Cat".into()
    }
    fn icon_pixmap(&self) -> Vec<Icon> {
        vec![self.icon.clone()]
    }
    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: "Pixel Desk Cat".into(),
            description: format!(
                "Cats: {} | Model: {} | Scale: {}x",
                self.cat_count, self.cfg.cat_id, self.cfg.scale
            ),
            ..Default::default()
        }
    }
    fn menu(&self) -> Vec<MenuItem<Self>> {
        use ksni::menu::*;

        let cat_items: Vec<MenuItem<Self>> = CAT_MODELS
            .iter()
            .map(|&(cid, label)| {
                let cid_owned = cid.to_string();
                let checked = self.cfg.cat_id == cid;
                CheckmarkItem {
                    label: label.into(),
                    checked,
                    activate: Box::new(move |this: &mut Self, _| {
                        this.cfg.cat_id = cid_owned.clone();
                        this.icon = render_tray_icon(&this.cfg.cat_id);
                        let _ = this.tx.send(TrayCmd::SetCat(cid_owned.clone()));
                    }),
                    ..Default::default()
                }
                .into()
            })
            .collect();

        let mut add_items: Vec<MenuItem<Self>> = vec![
            StandardItem {
                label: "Random Cat".into(),
                activate: Box::new(|this: &mut Self, _| {
                    this.cat_count = (this.cat_count + 1).min(10);
                    let _ = this.tx.send(TrayCmd::AddCat(None));
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
        ];
        for &(cid, label) in CAT_MODELS {
            let cid_owned = cid.to_string();
            add_items.push(
                StandardItem {
                    label: label.into(),
                    activate: Box::new(move |this: &mut Self, _| {
                        this.cat_count = (this.cat_count + 1).min(10);
                        let _ = this.tx.send(TrayCmd::AddCat(Some(cid_owned.clone())));
                    }),
                    ..Default::default()
                }
                .into(),
            );
        }

        let scale_items: Vec<MenuItem<Self>> = [2u16, 3, 4, 5]
            .into_iter()
            .map(|s| {
                CheckmarkItem {
                    label: format!("{s}x"),
                    checked: self.cfg.scale == s,
                    activate: Box::new(move |this: &mut Self, _| {
                        this.cfg.scale = s;
                        let _ = this.tx.send(TrayCmd::SetScale(s));
                    }),
                    ..Default::default()
                }
                .into()
            })
            .collect();

        let mut items: Vec<MenuItem<Self>> = vec![
            StandardItem {
                label: "Pet All Cats".into(),
                activate: Box::new(|this: &mut Self, _| {
                    let _ = this.tx.send(TrayCmd::PetAll);
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            Submenu {
                label: "Cat Model".into(),
                submenu: cat_items,
                ..Default::default()
            }
            .into(),
            Submenu {
                label: "Add Cat".into(),
                submenu: add_items,
                ..Default::default()
            }
            .into(),
        ];

        if self.cat_count > 1 {
            items.push(
                StandardItem {
                    label: "Remove Last Cat".into(),
                    activate: Box::new(|this: &mut Self, _| {
                        if this.cat_count > 1 {
                            this.cat_count -= 1;
                            let _ = this.tx.send(TrayCmd::RemoveLastCat);
                        }
                    }),
                    ..Default::default()
                }
                .into(),
            );
        }

        let mode_items: Vec<MenuItem<Self>> = self
            .cat_modes
            .iter()
            .enumerate()
            .map(|(idx, (cid, is_roam))| {
                let model_name = CAT_MODELS
                    .iter()
                    .find(|(id, _)| *id == cid.as_str())
                    .map(|(_, label)| *label)
                    .unwrap_or(cid.as_str());
                let checked = *is_roam;
                CheckmarkItem {
                    label: format!("Cat #{} ({model_name})", idx + 1),
                    checked,
                    activate: Box::new(move |this: &mut Self, _| {
                        let new_val = if let Some(entry) = this.cat_modes.get_mut(idx) {
                            entry.1 = !entry.1;
                            entry.1
                        } else {
                            !checked
                        };
                        let _ = this.tx.send(TrayCmd::ToggleCatRoam(idx, new_val));
                    }),
                    ..Default::default()
                }
                .into()
            })
            .collect();

        items.extend([
            Submenu {
                label: "Cat Modes (Free Roam)".into(),
                submenu: mode_items,
                ..Default::default()
            }
            .into(),
            Submenu {
                label: "Scale".into(),
                submenu: scale_items,
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "Always Free Roam".into(),
                checked: self.cfg.always_roam,
                activate: Box::new(|this: &mut Self, _| {
                    this.cfg.always_roam = !this.cfg.always_roam;
                    let _ = this.tx.send(TrayCmd::ToggleAlwaysRoam(this.cfg.always_roam));
                }),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "Cursor Play".into(),
                checked: self.cfg.cursor_play,
                activate: Box::new(|this: &mut Self, _| {
                    this.cfg.cursor_play = !this.cfg.cursor_play;
                    let _ = this.tx.send(TrayCmd::ToggleCursorPlay(this.cfg.cursor_play));
                }),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "Click-Through (Pass Clicks)".into(),
                checked: self.cfg.click_through,
                activate: Box::new(|this: &mut Self, _| {
                    this.cfg.click_through = !this.cfg.click_through;
                    let _ = this
                        .tx
                        .send(TrayCmd::ToggleClickThrough(this.cfg.click_through));
                }),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "Jump on Windows".into(),
                checked: self.cfg.jump_on_windows,
                activate: Box::new(|this: &mut Self, _| {
                    this.cfg.jump_on_windows = !this.cfg.jump_on_windows;
                    let _ = this
                        .tx
                        .send(TrayCmd::ToggleJumpOnWindows(this.cfg.jump_on_windows));
                }),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "Watch Video Mode".into(),
                checked: self.cfg.watch_video,
                activate: Box::new(|this: &mut Self, _| {
                    this.cfg.watch_video = !this.cfg.watch_video;
                    let _ = this.tx.send(TrayCmd::ToggleWatchVideo(this.cfg.watch_video));
                }),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "Listen Music Mode".into(),
                checked: self.cfg.listen_music,
                activate: Box::new(|this: &mut Self, _| {
                    this.cfg.listen_music = !this.cfg.listen_music;
                    let _ = this.tx.send(TrayCmd::ToggleListenMusic(this.cfg.listen_music));
                }),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "Show Tap Counter".into(),
                checked: self.cfg.show_counter,
                activate: Box::new(|this: &mut Self, _| {
                    this.cfg.show_counter = !this.cfg.show_counter;
                    let _ = this.tx.send(TrayCmd::ToggleCounter(this.cfg.show_counter));
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Reset Tap Counter".into(),
                activate: Box::new(|this: &mut Self, _| {
                    let _ = this.tx.send(TrayCmd::ResetCounter);
                }),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "Always on Top".into(),
                checked: self.cfg.always_on_top,
                activate: Box::new(|this: &mut Self, _| {
                    this.cfg.always_on_top = !this.cfg.always_on_top;
                    let _ = this.tx.send(TrayCmd::ToggleAlwaysOnTop(this.cfg.always_on_top));
                }),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "Run on Startup".into(),
                checked: self.autostart,
                activate: Box::new(|this: &mut Self, _| {
                    this.autostart = !this.autostart;
                    set_autostart_enabled(this.autostart);
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "About".into(),
                icon_name: "help-about".into(),
                activate: Box::new(|this: &mut Self, _| {
                    show_about_dialog(&this.cfg.cat_id);
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Quit All".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|this: &mut Self, _| {
                    let _ = this.tx.send(TrayCmd::QuitAll);
                }),
                ..Default::default()
            }
            .into(),
        ]);

        items
    }
}

fn show_about_dialog(cat_id: &str) {
    let cat_id_owned = cat_id.to_string();
    let msg = format!(
        "Pixel Desk Cat v{}\n\n\
         Authors: Adjie Putra Nugraha & Patricia Hamdoyo\n\
         License: MIT License\n\
         Reference: Inspired by Desk Pet: Desktop Pets & Keyboard Cat\n\
         (https://apps.microsoft.com/detail/9p3c1p749nz1)\n\n\
         GitHub: https://github.com/adjieputnug/pixel-desk-cat",
        env!("CARGO_PKG_VERSION")
    );
    thread::spawn(move || {
        let runtime_dir = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
        let icon_path = PathBuf::from(runtime_dir).join("pixel-desk-cat-about.png");
        let icon_str = if export_icon_png(&icon_path, &cat_id_owned).is_ok() {
            icon_path.to_string_lossy().into_owned()
        } else {
            "pixel-desk-cat".to_string()
        };

        if let Ok(status) = std::process::Command::new("kdialog")
            .args([
                "--icon",
                &icon_str,
                "--desktopfile",
                "pixel-desk-cat",
                "--title",
                "About Pixel Desk Cat",
                "--msgbox",
                &msg,
            ])
            .status()
        {
            if status.success() {
                return;
            }
        }
        if let Ok(status) = std::process::Command::new("zenity")
            .args([
                "--info",
                "--title=About Pixel Desk Cat",
                &format!("--window-icon={icon_str}"),
                "--no-markup",
                &format!("--text={msg}"),
            ])
            .status()
        {
            if status.success() {
                return;
            }
        }
        let _ = std::process::Command::new("notify-send")
            .args(["-i", &icon_str, "About Pixel Desk Cat", &msg])
            .status();
    });
}

fn find_argb_visual(screen: &Screen) -> Option<(u8, Visualid)> {
    for d in &screen.allowed_depths {
        if d.depth == 32 {
            for v in &d.visuals {
                if v.class == VisualClass::TRUE_COLOR {
                    return Some((32, v.visual_id));
                }
            }
        }
    }
    None
}

fn win_dims(scale: u16, idle_roaming: bool) -> (u16, u16) {
    let s = scale as u16;
    let w = if idle_roaming { 32 * s } else { 40 * s };
    let h = 32 * s + OVERLAY_RESERVE_PX as u16;
    (w, h)
}

fn set_window_hints(conn: &impl Connection, win: Window, always_on_top: bool) {
    let atom = |name: &[u8]| -> Option<Atom> {
        conn.intern_atom(false, name).ok()?.reply().ok().map(|r| r.atom)
    };
    if let Some(motif) = atom(b"_MOTIF_WM_HINTS") {
        let hints: [u32; 5] = [2, 0, 0, 0, 0];
        let _ = conn.change_property32(PropMode::REPLACE, win, motif, motif, &hints);
    }
    if let Some(net_state) = atom(b"_NET_WM_STATE") {
        let mut states = Vec::new();
        for name in [
            b"_NET_WM_STATE_SKIP_TASKBAR".as_slice(),
            b"_NET_WM_STATE_SKIP_PAGER".as_slice(),
            b"_NET_WM_STATE_STICKY".as_slice(),
        ] {
            if let Some(a) = atom(name) {
                states.push(a);
            }
        }
        if always_on_top {
            if let Some(a) = atom(b"_NET_WM_STATE_ABOVE") {
                states.push(a);
            }
        }
        let _ = conn.change_property32(PropMode::REPLACE, win, net_state, AtomEnum::ATOM, &states);
    }
}

fn apply_click_through(conn: &impl Connection, win: Window, w: u16, h: u16, click_through: bool) {
    if click_through {
        let _ = conn.shape_rectangles(shape::SO::SET, shape::SK::INPUT, ClipOrdering::UNSORTED, win, 0, 0, &[]);
    } else {
        let rect = Rectangle {
            x: 0,
            y: 0,
            width: w,
            height: h,
        };
        let _ = conn.shape_rectangles(shape::SO::SET, shape::SK::INPUT, ClipOrdering::UNSORTED, win, 0, 0, &[rect]);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PetState {
    Sit,
    Walk,
    Sleep,
    Jump,
    Fall,
}

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum PlayMode {
    None,
    Run,
    Zoomies,
    Chase,
    Flee,
    Cursor,
}

struct CatEntity {
    win: Window,
    gc: Gcontext,
    cat_id: String,
    scale: u16,
    win_x: i32,
    win_y: i32,
    w: u16,
    h: u16,
    tap_count: u64,

    last_activity: Instant,
    happy_until: Option<Instant>,
    tap_until: Option<Instant>,
    tap_side: u8,
    last_paw: u8,

    idle_roaming: bool,
    returning_to_desk: bool,
    desk_pos: Option<(i32, i32)>,
    is_sleeping: bool,

    pet_state: PetState,
    pet_dir: i32,
    roam_vy: i32,
    state_until: Instant,

    current_ledge: Option<Ledge>,
    jump_start: (i32, i32),
    jump_target: (i32, i32),
    jump_target_ledge: Option<Ledge>,
    jump_step: u32,
    jump_total_steps: u32,
    fall_vy: f64,

    play_mode: PlayMode,
    play_target_idx: Option<usize>,
    play_bubble_text: &'static str,
    play_bubble_ticks: u32,
    hover_alpha: u16,
    chaos_cooldown_until: Instant,
    cursor_catch_until: Instant,

    // Tom & Jerry cartoon fight cloud state
    fight_ticks: u32,
    fight_center: (i32, i32),
    fight_word: &'static str,
    fight_opponent: Option<usize>,
    fight_loser: bool,

    // Injury & bed-rest care state
    fight_count: u32,
    injured_ticks: u32,
    bed_ticks: u32,
    caring_for: Option<usize>,
    watching: bool,
    singing: bool,
    always_roam: bool,
    music_instrument: Option<u8>,
    music_bag: Vec<u8>,
    music_last_cat: Option<u8>,
    music_last_guitar: Option<u8>,
    music_pose_until: Instant,
    music_typing_until: Option<Instant>,
    media_bubble_text: String,

    dragging: bool,
    moved_during_drag: bool,
    drag_start_root: (i32, i32),
    drag_start_win: (i32, i32),
    bgra: Vec<u8>,
}

impl CatEntity {
    fn spawn(
        conn: &impl Connection,
        screen: &Screen,
        depth: u8,
        visual: Visualid,
        cmap: Colormap,
        cat_id: String,
        cfg: &CatConfig,
        offset_x: i32,
        rng: &mut Rng,
    ) -> Option<Self> {
        let start_roam = cfg.always_roam || cfg.cursor_play;
        let (w, h) = win_dims(cfg.scale, start_roam);
        let max_x = (screen.width_in_pixels as i32 - w as i32).max(0);
        let win_x = (screen.width_in_pixels as i32 - w as i32 - 32 - offset_x).clamp(0, max_x);
        let win_y = (screen.height_in_pixels as i32 - h as i32 - 56).max(0);

        let win = conn.generate_id().ok()?;
        let values = CreateWindowAux::new()
            .background_pixel(0)
            .border_pixel(0)
            .colormap(cmap)
            .event_mask(
                EventMask::EXPOSURE
                    | EventMask::BUTTON_PRESS
                    | EventMask::BUTTON_RELEASE
                    | EventMask::POINTER_MOTION,
            );
        conn.create_window(
            depth,
            win,
            screen.root,
            win_x as i16,
            win_y as i16,
            w,
            h,
            0,
            WindowClass::INPUT_OUTPUT,
            visual,
            &values,
        )
        .ok()?;
        let _ = conn.change_property8(
            PropMode::REPLACE,
            win,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            b"Pixel Desk Cat",
        );
        set_window_hints(conn, win, cfg.always_on_top);
        apply_click_through(conn, win, w, h, cfg.click_through);
        let _ = conn.map_window(win);
        let gc = conn.generate_id().ok()?;
        let _ = conn.create_gc(gc, win, &CreateGCAux::new());

        let now = Instant::now();
        Some(Self {
            win,
            gc,
            cat_id,
            scale: cfg.scale,
            win_x,
            win_y,
            w,
            h,
            tap_count: 0,
            last_activity: now,
            happy_until: None,
            tap_until: None,
            tap_side: 0,
            last_paw: 1,
            idle_roaming: start_roam,
            returning_to_desk: false,
            desk_pos: Some((win_x, win_y)),
            is_sleeping: false,
            pet_state: if start_roam { PetState::Walk } else { PetState::Sit },
            pet_dir: 1,
            roam_vy: 0,
            state_until: now + Duration::from_secs_f64(rng.range_f64(2.5, 5.0)),
            current_ledge: None,
            jump_start: (win_x, win_y),
            jump_target: (win_x, win_y),
            jump_target_ledge: None,
            jump_step: 0,
            jump_total_steps: 16,
            fall_vy: 0.0,
            play_mode: if cfg.cursor_play { PlayMode::Cursor } else { PlayMode::None },
            play_target_idx: None,
            play_bubble_text: "",
            play_bubble_ticks: 0,
            hover_alpha: 255,
            chaos_cooldown_until: now,
            cursor_catch_until: now,
            fight_ticks: 0,
            fight_center: (win_x, win_y),
            fight_word: "POW!",
            fight_opponent: None,
            fight_loser: false,
            fight_count: 0,
            injured_ticks: 0,
            bed_ticks: 0,
            caring_for: None,
            watching: false,
            singing: false,
            always_roam: cfg.always_roam,
            music_instrument: None,
            music_bag: Vec::new(),
            music_last_cat: None,
            music_last_guitar: None,
            music_pose_until: now,
            music_typing_until: None,
            media_bubble_text: String::new(),
            dragging: false,
            moved_during_drag: false,
            drag_start_root: (0, 0),
            drag_start_win: (win_x, win_y),
            bgra: vec![0u8; (w as usize) * (h as usize) * 4],
        })
    }

    fn resize_if_needed(&mut self, conn: &impl Connection, click_through: bool) {
        let (nw, nh) = win_dims(self.scale, self.idle_roaming);
        if nw != self.w || nh != self.h {
            self.w = nw;
            self.h = nh;
            let _ = conn.configure_window(
                self.win,
                &ConfigureWindowAux::new()
                    .width(nw as u32)
                    .height(nh as u32),
            );
            apply_click_through(conn, self.win, nw, nh, click_through);
        }
    }

    fn move_to(&mut self, conn: &impl Connection, x: i32, y: i32) {
        if x != self.win_x || y != self.win_y {
            self.win_x = x;
            self.win_y = y;
            let _ = conn.configure_window(self.win, &ConfigureWindowAux::new().x(x).y(y));
        }
    }

    fn wake_up(&mut self, conn: &impl Connection, cfg: &CatConfig) {
        self.last_activity = Instant::now();
        if self.watching || self.singing {
            // Stay seated and keep watching/singing; typing/clicking must not interrupt
            self.is_sleeping = false;
            return;
        }
        self.is_sleeping = false;
        self.play_mode = if cfg.cursor_play { PlayMode::Cursor } else { PlayMode::None };
        self.play_target_idx = None;
        self.play_bubble_ticks = 0;
        self.fight_ticks = 0;
        self.fight_opponent = None;
        self.fight_loser = false;
        self.injured_ticks = 0;
        self.bed_ticks = 0;
        self.caring_for = None;

        if self.always_roam || cfg.cursor_play {
            return;
        }
        if self.idle_roaming && !self.returning_to_desk {
            if let Some((dx, _)) = self.desk_pos {
                self.returning_to_desk = true;
                self.happy_until = None;
                self.current_ledge = None;
                self.pet_state = PetState::Walk;
                self.pet_dir = if dx >= self.win_x { 1 } else { -1 };
            } else {
                self.idle_roaming = false;
                self.current_ledge = None;
                self.pet_state = PetState::Sit;
                self.resize_if_needed(conn, cfg.click_through);
            }
        }
    }

    fn trigger_tap(&mut self, conn: &impl Connection, kind: InputKind, cfg: &CatConfig) {
        self.wake_up(conn, cfg);
        self.tap_count += 1;
        if self.singing && matches!(kind, InputKind::Left | InputKind::Right | InputKind::Both) {
            self.music_typing_until = Some(Instant::now() + Duration::from_secs(6));
        }
        match kind {
            InputKind::Both => self.tap_side = 2,
            InputKind::Left => {
                self.tap_side = 0;
                self.last_paw = 0;
            }
            InputKind::Right => {
                self.tap_side = 1;
                self.last_paw = 1;
            }
            InputKind::Mouse => {
                self.last_paw = 1 - self.last_paw;
                self.tap_side = self.last_paw;
            }
            InputKind::MouseMove(_, _) => return,
        }
        self.tap_until = Some(Instant::now() + Duration::from_millis(TAP_RESET_MS));
    }

    fn pet(&mut self, conn: &impl Connection, cfg: &CatConfig) {
        self.wake_up(conn, cfg);
        let now = Instant::now();
        self.happy_until = Some(now + Duration::from_millis(HAPPY_DURATION_MS));
        if self.idle_roaming {
            self.pet_state = PetState::Sit;
            self.state_until = now + Duration::from_millis(2500);
        }
    }

    fn start_jump_to(&mut self, target: (i32, i32), target_ledge: Option<Ledge>, steps: u32) {
        self.jump_start = (self.win_x, self.win_y);
        self.jump_target = target;
        self.jump_target_ledge = target_ledge;
        self.jump_step = 0;
        self.jump_total_steps = steps.max(1);
        self.pet_dir = if target.0 >= self.win_x { 1 } else { -1 };
        self.pet_state = PetState::Jump;
    }

    fn start_mini_hop(&mut self, dx: i32, screen_w: i32, floor_y: i32) {
        let mut tx = self.win_x + dx;
        let ty = if let Some(ledge) = self.current_ledge {
            let max_tx = ledge.x.max(ledge.x + ledge.w - self.w as i32);
            tx = tx.clamp(ledge.x, max_tx);
            self.win_y
        } else {
            let max_tx = (screen_w - self.w as i32).max(0);
            tx = tx.clamp(0, max_tx);
            self.win_y.min(floor_y)
        };
        self.start_jump_to((tx, ty), self.current_ledge, 10);
    }

    fn start_roam_jump(
        &mut self,
        ledges: &[Ledge],
        screen_w: i32,
        screen_h: i32,
        floor_y: i32,
        jump_on_windows: bool,
        rng: &mut Rng,
    ) -> bool {
        let max_tx = (screen_w - self.w as i32).max(0);
        let min_y = 60.min(floor_y);

        // 55% chance to jump onto/between open windows & dialogs when enabled
        if jump_on_windows && !ledges.is_empty() && rng.f64() < 0.55 {
            let pool: Vec<Ledge> = if self.current_ledge.is_some() {
                ledges
                    .iter()
                    .copied()
                    .filter(|l| Some(*l) != self.current_ledge)
                    .collect()
            } else {
                ledges.to_vec()
            };
            if let Some(&ledge) = if pool.is_empty() {
                ledges.first()
            } else {
                Some(&pool[(rng.next_u64() as usize) % pool.len()])
            } {
                let l_max_x = ledge.x.max(ledge.x + ledge.w - self.w as i32);
                let tx = rng.range_i32(ledge.x, l_max_x);
                let ty = (ledge.y - self.h as i32 + 8).max(0);
                self.start_jump_to((tx, ty), Some(ledge), 16);
                return true;
            }
        }

        // Otherwise jump to a 2D spot across the screen (or back down to floor)
        let _ = screen_h;
        let tx = rng.range_i32(0, max_tx);
        let ty = if rng.f64() < 0.45 {
            floor_y
        } else {
            rng.range_i32(min_y, floor_y)
        };
        self.start_jump_to((tx, ty), None, 16);
        true
    }
}

fn pick_next_music_pose(
    bag: &mut Vec<u8>,
    last_cat: &mut Option<u8>,
    last_guitar: &mut Option<u8>,
    rng: &mut Rng,
) -> Option<u8> {
    if bag.is_empty() {
        *bag = vec![0, 1, 2, 3, 4];
        for i in (1..bag.len()).rev() {
            let j = (rng.next_u64() as usize) % (i + 1);
            bag.swap(i, j);
        }
        if let Some(prev) = *last_cat {
            if bag.last() == Some(&prev) {
                let swap_idx = (rng.next_u64() as usize) % (bag.len() - 1);
                let last_idx = bag.len() - 1;
                bag.swap(swap_idx, last_idx);
            }
        }
    }

    let cat = bag.pop().unwrap_or(4);
    *last_cat = Some(cat);
    match cat {
        0 => {
            let g = match *last_guitar {
                Some(prev_g) if prev_g <= 2 => {
                    let choices = [(prev_g + 1) % 3, (prev_g + 2) % 3];
                    choices[(rng.next_u64() as usize) % 2]
                }
                _ => rng.range_i32(0, 2) as u8,
            };
            *last_guitar = Some(g);
            Some(g)
        }
        1 => Some(3),
        2 => Some(4),
        3 => Some(5),
        _ => None,
    }
}

fn pick_distinct_cat(cats: &[CatEntity], rng: &mut Rng) -> String {
    let used: HashSet<&str> = cats.iter().map(|c| c.cat_id.as_str()).collect();
    let avail: Vec<&str> = CAT_MODELS
        .iter()
        .map(|(id, _)| *id)
        .filter(|id| !used.contains(id))
        .collect();
    let pool: Vec<&str> = if avail.is_empty() {
        CAT_MODELS.iter().map(|(id, _)| *id).collect()
    } else {
        avail
    };
    pool[(rng.next_u64() as usize) % pool.len()].to_string()
}

fn compute_row_slot_x(idx: usize, count: usize, cat_w: i32, screen_w: i32) -> i32 {
    let margin = 16;
    let right_x = (screen_w - cat_w - margin).max(0);
    if count <= 1 {
        return right_x;
    }
    let left_x = margin.min(right_x);
    let span = right_x - left_x;
    let cozy_step = cat_w + 10;
    if ((count - 1) as i32) * cozy_step <= span {
        right_x - (idx as i32) * cozy_step
    } else {
        right_x - ((idx as i32) * span) / ((count - 1) as i32)
    }
}

fn max_keyboard_slots(screen_w: i32, scale: u16) -> usize {
    let kb_w = win_dims(scale, false).0 as i32;
    let usable = (screen_w - 32).max(kb_w);
    let slot_step = kb_w + 10;
    ((usable + 10) / slot_step).max(1) as usize
}

fn enforce_keyboard_capacity(
    cats: &mut [CatEntity],
    conn: &impl Connection,
    cfg: &CatConfig,
    screen_w: i32,
) {
    let limit = max_keyboard_slots(screen_w, cfg.scale);
    let mut kb_count = 0usize;
    for c in cats.iter_mut() {
        if !c.always_roam {
            if kb_count < limit {
                kb_count += 1;
            } else {
                c.always_roam = true;
                c.returning_to_desk = false;
                if !c.idle_roaming {
                    c.idle_roaming = true;
                    c.resize_if_needed(conn, cfg.click_through);
                }
                c.pet_state = PetState::Walk;
            }
        }
    }
}

fn relayout_desk_positions(
    cats: &mut [CatEntity],
    conn: &impl Connection,
    screen_w: i32,
    screen_h: i32,
    scale: u16,
) {
    let n = cats.len();
    if n == 0 {
        return;
    }
    let (kb_w, kb_h) = win_dims(scale, false);
    let desk_y = (screen_h - kb_h as i32 - 56).max(0);
    let kb_total = cats.iter().filter(|c| !c.always_roam).count();
    let mut kb_idx = 0usize;

    for c in cats.iter_mut() {
        if !c.always_roam {
            let slot_x = compute_row_slot_x(kb_idx, kb_total.max(1), kb_w as i32, screen_w);
            kb_idx += 1;
            c.desk_pos = Some((slot_x, desk_y));
            if !c.idle_roaming && !c.dragging && !c.watching && !c.singing {
                c.move_to(conn, slot_x, desk_y);
            }
        }
    }
}

fn sync_tray_modes(tray_handle: Option<&ksni::blocking::Handle<CatTray>>, cats: &[CatEntity]) {
    if let Some(handle) = tray_handle {
        let snapshot: Vec<(String, bool)> = cats
            .iter()
            .map(|c| (c.cat_id.clone(), c.always_roam))
            .collect();
        let count = cats.len();
        handle.update(|t| {
            t.cat_count = count;
            t.cat_modes = snapshot;
        });
    }
}

fn run_app(
    rx: Receiver<TrayCmd>,
    mut cfg: CatConfig,
    startup_cats: Vec<String>,
    startup_roam: Vec<bool>,
    tray_handle: Option<ksni::blocking::Handle<CatTray>>,
) {
    let Ok((conn, screen_num)) = x11rb::connect(None) else {
        eprintln!("pixel-desk-cat: cannot connect to X11 display");
        return;
    };
    let screen = &conn.setup().roots[screen_num];
    let Some((depth, visual)) = find_argb_visual(screen) else {
        eprintln!("pixel-desk-cat: 32-bit ARGB TrueColor visual not available");
        return;
    };
    let cmap = conn.generate_id().unwrap();
    let _ = conn.create_colormap(ColormapAlloc::NONE, cmap, screen.root, visual);

    let (ev_tx, ev_rx) = mpsc::channel::<InputKind>();
    let use_evdev = start_evdev_listener(ev_tx);

    let mut rng = Rng::new();
    let mut cats: Vec<CatEntity> = Vec::new();
    for (idx, cid) in startup_cats.into_iter().enumerate() {
        let offset_x = ((idx as i32) * 150) % 900;
        if let Some(mut cat) = CatEntity::spawn(
            &conn, screen, depth, visual, cmap, cid, &cfg, offset_x, &mut rng,
        ) {
            if let Some(&is_roam) = startup_roam.get(idx) {
                cat.always_roam = is_roam;
                if is_roam && !cat.idle_roaming {
                    cat.idle_roaming = true;
                    cat.pet_state = PetState::Walk;
                    cat.resize_if_needed(&conn, cfg.click_through);
                }
            }
            cats.push(cat);
        }
    }
    let _ = conn.flush();

    let mut tracker = WindowTracker::new();
    let media_state = media_watcher::start_media_watcher();
    let (kwin_cur_tx, kwin_cur_rx) = mpsc::channel::<(i32, i32)>();
    window_tracker::spawn_kwin_cursor_watcher(kwin_cur_tx);
    let mut cached_media = MediaState::default();
    let mut cached_ledges: Vec<Ledge> = Vec::new();
    let mut prev_keymap = [0u8; 32];
    let screen_w = screen.width_in_pixels as i32;
    let screen_h = screen.height_in_pixels as i32;
    enforce_keyboard_capacity(&mut cats, &conn, &cfg, screen_w);
    relayout_desk_positions(&mut cats, &conn, screen_w, screen_h, cfg.scale);
    sync_tray_modes(tray_handle.as_ref(), &cats);
    let initial_cursor = conn
        .query_pointer(screen.root)
        .ok()
        .and_then(|c| c.reply().ok())
        .map(|p| (p.root_x as i32, p.root_y as i32))
        .unwrap_or((screen_w / 2, screen_h / 2));
    let mut tracked_cursor = initial_cursor;
    let mut last_x11_cursor = initial_cursor;
    let mut tick: u64 = 0;

    loop {
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                TrayCmd::PetAll => {
                    for c in &mut cats {
                        c.pet(&conn, &cfg);
                    }
                }
                TrayCmd::SetCat(id) => {
                    cfg.cat_id = id.clone();
                    if let Some(first) = cats.first_mut() {
                        first.cat_id = id;
                    }
                    sync_tray_modes(tray_handle.as_ref(), &cats);
                    save_config(&cfg);
                    save_active_cats(&cats);
                }
                TrayCmd::AddCat(opt_id) => {
                    if cats.len() < MAX_CATS {
                        let cid = opt_id.unwrap_or_else(|| pick_distinct_cat(&cats, &mut rng));
                        let offset_x = ((cats.len() as i32) * 150) % 900;
                        if let Some(cat) = CatEntity::spawn(
                            &conn, screen, depth, visual, cmap, cid, &cfg, offset_x, &mut rng,
                        ) {
                            cats.push(cat);
                            enforce_keyboard_capacity(&mut cats, &conn, &cfg, screen_w);
                            relayout_desk_positions(&mut cats, &conn, screen_w, screen_h, cfg.scale);
                            sync_tray_modes(tray_handle.as_ref(), &cats);
                            save_active_cats(&cats);
                        }
                    }
                }
                TrayCmd::RemoveLastCat => {
                    if cats.len() > 1 {
                        if let Some(removed) = cats.pop() {
                            let _ = conn.destroy_window(removed.win);
                            let _ = conn.free_gc(removed.gc);
                            relayout_desk_positions(&mut cats, &conn, screen_w, screen_h, cfg.scale);
                            sync_tray_modes(tray_handle.as_ref(), &cats);
                            save_active_cats(&cats);
                        }
                    }
                }
                TrayCmd::SetScale(s) => {
                    cfg.scale = s;
                    for c in &mut cats {
                        c.scale = s;
                        c.resize_if_needed(&conn, cfg.click_through);
                    }
                    enforce_keyboard_capacity(&mut cats, &conn, &cfg, screen_w);
                    relayout_desk_positions(&mut cats, &conn, screen_w, screen_h, cfg.scale);
                    sync_tray_modes(tray_handle.as_ref(), &cats);
                    save_config(&cfg);
                }
                TrayCmd::ToggleAlwaysRoam(val) => {
                    cfg.always_roam = val;
                    let now = Instant::now();
                    for c in &mut cats {
                        c.always_roam = val;
                        c.last_activity = now;
                        c.is_sleeping = false;
                        if val {
                            if !c.idle_roaming {
                                c.idle_roaming = true;
                                c.resize_if_needed(&conn, cfg.click_through);
                            }
                            c.returning_to_desk = false;
                            c.pet_state = PetState::Walk;
                        } else if !cfg.cursor_play {
                            c.wake_up(&conn, &cfg);
                        }
                    }
                    if !val {
                        enforce_keyboard_capacity(&mut cats, &conn, &cfg, screen_w);
                    }
                    relayout_desk_positions(&mut cats, &conn, screen_w, screen_h, cfg.scale);
                    sync_tray_modes(tray_handle.as_ref(), &cats);
                    save_config(&cfg);
                    save_active_cats(&cats);
                }
                TrayCmd::ToggleCatRoam(idx, val) => {
                    let kb_limit = max_keyboard_slots(screen_w, cfg.scale);
                    let kb_used = cats
                        .iter()
                        .enumerate()
                        .filter(|(i, c)| *i != idx && !c.always_roam)
                        .count();
                    let effective_val = if !val && kb_used >= kb_limit {
                        true // Keyboard row is full; keep in Free Roam to avoid overlap
                    } else {
                        val
                    };
                    if let Some(c) = cats.get_mut(idx) {
                        let now = Instant::now();
                        c.always_roam = effective_val;
                        c.last_activity = now;
                        c.is_sleeping = false;
                        if effective_val {
                            if !c.idle_roaming {
                                c.idle_roaming = true;
                                c.resize_if_needed(&conn, cfg.click_through);
                            }
                            c.returning_to_desk = false;
                            c.pet_state = PetState::Walk;
                        } else if !cfg.cursor_play {
                            c.wake_up(&conn, &cfg);
                        }
                    }
                    relayout_desk_positions(&mut cats, &conn, screen_w, screen_h, cfg.scale);
                    sync_tray_modes(tray_handle.as_ref(), &cats);
                    save_active_cats(&cats);
                }
                TrayCmd::ToggleCursorPlay(val) => {
                    cfg.cursor_play = val;
                    let now = Instant::now();
                    for c in &mut cats {
                        c.last_activity = now;
                        c.is_sleeping = false;
                        if val {
                            if !c.idle_roaming {
                                c.desk_pos = Some((c.win_x, c.win_y));
                                c.idle_roaming = true;
                                c.resize_if_needed(&conn, cfg.click_through);
                            }
                            c.returning_to_desk = false;
                            c.current_ledge = None;
                            c.play_mode = PlayMode::Cursor;
                            c.pet_state = PetState::Walk;
                            c.play_bubble_text = "CURSOR!";
                            c.play_bubble_ticks = 24;
                        } else {
                            c.play_mode = PlayMode::None;
                            if !c.always_roam {
                                c.wake_up(&conn, &cfg);
                            }
                        }
                    }
                    save_config(&cfg);
                }
                TrayCmd::ToggleClickThrough(val) => {
                    cfg.click_through = val;
                    for c in &cats {
                        apply_click_through(&conn, c.win, c.w, c.h, val);
                    }
                    save_config(&cfg);
                }
                TrayCmd::ToggleCounter(val) => {
                    cfg.show_counter = val;
                    save_config(&cfg);
                }
                TrayCmd::ResetCounter => {
                    for c in &mut cats {
                        c.tap_count = 0;
                    }
                }
                TrayCmd::ToggleAlwaysOnTop(val) => {
                    cfg.always_on_top = val;
                    for c in &cats {
                        set_window_hints(&conn, c.win, val);
                    }
                    save_config(&cfg);
                }
                TrayCmd::ToggleJumpOnWindows(val) => {
                    cfg.jump_on_windows = val;
                    if !val {
                        for c in &mut cats {
                            if c.current_ledge.is_some() {
                                c.current_ledge = None;
                                c.pet_state = PetState::Fall;
                                c.fall_vy = 1.0;
                            }
                        }
                    }
                    save_config(&cfg);
                }
                TrayCmd::ToggleWatchVideo(val) => {
                    cfg.watch_video = val;
                    save_config(&cfg);
                }
                TrayCmd::ToggleListenMusic(val) => {
                    cfg.listen_music = val;
                    save_config(&cfg);
                }
                TrayCmd::QuitAll => return,
            }
        }

        // Exact compositor cursor position from KWin Wayland (touchpad + mouse, zero drift)
        while let Ok(pos) = kwin_cur_rx.try_recv() {
            tracked_cursor = pos;
        }

        // Handle X11 mouse drag & click-to-pet events (when click_through is off)
        while let Ok(Some(ev)) = conn.poll_for_event() {
            match ev {
                Event::ButtonPress(bp) if bp.detail == 1 => {
                    if let Some(c) = cats.iter_mut().find(|c| c.win == bp.event) {
                        c.dragging = true;
                        c.moved_during_drag = false;
                        c.drag_start_root = (bp.root_x as i32, bp.root_y as i32);
                        c.drag_start_win = (c.win_x, c.win_y);
                    }
                }
                Event::MotionNotify(mn) => {
                    if let Some(c) = cats.iter_mut().find(|c| c.win == mn.event && c.dragging) {
                        let dx = mn.root_x as i32 - c.drag_start_root.0;
                        let dy = mn.root_y as i32 - c.drag_start_root.1;
                        if dx.abs() > 4 || dy.abs() > 4 {
                            c.moved_during_drag = true;
                            c.move_to(&conn, c.drag_start_win.0 + dx, c.drag_start_win.1 + dy);
                        }
                    }
                }
                Event::ButtonRelease(br) if br.detail == 1 => {
                    if let Some(c) = cats.iter_mut().find(|c| c.win == br.event && c.dragging) {
                        c.dragging = false;
                        if !c.moved_during_drag {
                            c.pet(&conn, &cfg);
                        } else if c.idle_roaming {
                            c.current_ledge = None;
                            let floor_y = (screen_h - c.h as i32 - 56).max(0);
                            if c.win_y < floor_y {
                                if cfg.jump_on_windows {
                                    cached_ledges = tracker.get_window_ledges();
                                }
                                c.pet_state = PetState::Fall;
                                c.fall_vy = 1.0;
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        // Global keyboard/mouse/relative-cursor input
        if use_evdev {
            while let Ok(kind) = ev_rx.try_recv() {
                match kind {
                    InputKind::MouseMove(dx, dy) => {
                        tracked_cursor.0 = (tracked_cursor.0 + dx).clamp(0, screen_w - 1);
                        tracked_cursor.1 = (tracked_cursor.1 + dy).clamp(0, screen_h - 1);
                    }
                    other => {
                        for c in &mut cats {
                            c.trigger_tap(&conn, other, &cfg);
                        }
                    }
                }
            }
        } else if let Ok(cookie) = conn.query_keymap() {
            if let Ok(reply) = cookie.reply() {
                let mut newly_pressed = false;
                for i in 0..32 {
                    if (reply.keys[i] & !prev_keymap[i]) != 0 {
                        newly_pressed = true;
                        break;
                    }
                }
                prev_keymap = reply.keys;
                if newly_pressed {
                    for c in &mut cats {
                        c.trigger_tap(&conn, InputKind::Mouse, &cfg);
                    }
                }
            }
        }

        // Also sync cursor via X11 QueryPointer when cursor_play or click_through is enabled
        if (cfg.cursor_play || cfg.click_through) && tick % 2 == 0 {
            if let Ok(cookie) = conn.query_pointer(screen.root) {
                if let Ok(ptr) = cookie.reply() {
                    let qpos = (ptr.root_x as i32, ptr.root_y as i32);
                    if qpos != last_x11_cursor {
                        tracked_cursor = qpos;
                        last_x11_cursor = qpos;
                    }
                }
            }
        }

        if cfg.jump_on_windows && tick % 30 == 0 && cats.iter().any(|c| c.idle_roaming) {
            cached_ledges = tracker.get_window_ledges();
        }

        let now = Instant::now();
        if let Ok(guard) = media_state.try_lock() {
            cached_media = guard.clone();
        }
        let media_activity = cached_media.activity;
        let desired_sing = cfg.listen_music && media_activity == MediaActivity::Music;
        let desired_watch = !desired_sing && cfg.watch_video && media_activity == MediaActivity::Video;

        let snap: Vec<(usize, i32, i32, bool, bool, Instant, u32)> = cats
            .iter()
            .enumerate()
            .map(|(i, c)| {
                (
                    i,
                    c.win_x,
                    c.win_y,
                    c.idle_roaming
                        && !c.is_sleeping
                        && !c.returning_to_desk
                        && !c.dragging
                        && c.injured_ticks == 0
                        && c.bed_ticks == 0
                        && c.caring_for.is_none()
                        && !c.watching
                        && !c.singing,
                    c.pet_state != PetState::Jump && c.pet_state != PetState::Fall,
                    c.chaos_cooldown_until,
                    c.fight_ticks,
                )
            })
            .collect();

        let mut pending_fights: Vec<(usize, usize, (i32, i32))> = Vec::new();
        let mut pending_fight_ends: Vec<(usize, Option<usize>, bool)> = Vec::new();
        let mut pending_pass_cooldowns: Vec<(usize, usize)> = Vec::new();

        for i in 0..cats.len() {
            let idle_dur = now.duration_since(cats[i].last_activity);
            let is_happy = cats[i].happy_until.map(|t| now < t).unwrap_or(false);

            if cats[i].play_bubble_ticks > 0 {
                cats[i].play_bubble_ticks -= 1;
            }

            // Media Mode: sit in bottom-right corner to watch video or sing with headphones
            let can_media = (desired_sing || desired_watch)
                && !cfg.cursor_play
                && !cats[i].dragging
                && cats[i].bed_ticks == 0
                && cats[i].injured_ticks == 0
                && cats[i].caring_for.is_none()
                && cats[i].fight_ticks == 0;
            if can_media {
                if !cats[i].watching && !cats[i].singing {
                    cats[i].is_sleeping = false;
                    cats[i].returning_to_desk = false;
                    cats[i].play_mode = PlayMode::None;
                    cats[i].play_target_idx = None;
                    cats[i].roam_vy = 0;
                    cats[i].current_ledge = None;
                    if !cats[i].idle_roaming {
                        cats[i].desk_pos = Some((cats[i].win_x, cats[i].win_y));
                        cats[i].idle_roaming = true;
                        cats[i].resize_if_needed(&conn, cfg.click_through);
                    }
                }
                if desired_sing && !cats[i].singing {
                    let c = &mut cats[i];
                    c.music_instrument = pick_next_music_pose(
                        &mut c.music_bag,
                        &mut c.music_last_cat,
                        &mut c.music_last_guitar,
                        &mut rng,
                    );
                    c.music_pose_until =
                        now + Duration::from_secs_f64(rng.range_f64(6.0, 10.0));
                } else if !desired_sing {
                    cats[i].music_instrument = None;
                }
                cats[i].singing = desired_sing;
                cats[i].watching = desired_watch;
                cats[i].last_activity = now;
                cats[i].is_sleeping = false;
                cats[i].current_ledge = None;
                cats[i].play_bubble_text = "";
                cats[i].play_bubble_ticks = 0;
                cats[i].media_bubble_text = if cached_media.title.is_empty() {
                    if desired_sing {
                        "LISTENING!".to_string()
                    } else {
                        "WATCHING!".to_string()
                    }
                } else if desired_sing {
                    format!("Listening {}", cached_media.title)
                } else {
                    format!("Watching {}", cached_media.title)
                };

                let music_typing = desired_sing
                    && cats[i]
                        .music_typing_until
                        .map(|t| now < t)
                        .unwrap_or(false);

                if music_typing {
                    if cats[i].idle_roaming {
                        cats[i].idle_roaming = false;
                        cats[i].resize_if_needed(&conn, cfg.click_through);
                    }
                    let spot_x = compute_row_slot_x(i, cats.len(), cats[i].w as i32, screen_w);
                    let spot_y = (screen_h - cats[i].h as i32 - 56).max(0);
                    cats[i].move_to(&conn, spot_x, spot_y);
                    cats[i].pet_state = PetState::Sit;
                    continue;
                } else if !cats[i].idle_roaming {
                    cats[i].desk_pos = Some((cats[i].win_x, cats[i].win_y));
                    cats[i].idle_roaming = true;
                    cats[i].resize_if_needed(&conn, cfg.click_through);
                }

                let spot_x = compute_row_slot_x(i, cats.len(), cats[i].w as i32, screen_w);
                let spot_y = (screen_h - cats[i].h as i32 - 56).max(0);
                let dx = spot_x - cats[i].win_x;
                let dy = spot_y - cats[i].win_y;
                let step = (cats[i].scale as i32 * 3).max(8);
                if dx.abs() <= step && dy.abs() <= step {
                    cats[i].move_to(&conn, spot_x, spot_y);
                    cats[i].pet_state = PetState::Sit;
                    if desired_sing && now >= cats[i].music_pose_until {
                        let c = &mut cats[i];
                        c.music_instrument = pick_next_music_pose(
                            &mut c.music_bag,
                            &mut c.music_last_cat,
                            &mut c.music_last_guitar,
                            &mut rng,
                        );
                        let dur = if c.music_instrument.is_none() {
                            rng.range_f64(5.0, 8.0)
                        } else {
                            rng.range_f64(6.5, 10.5)
                        };
                        c.music_pose_until = now + Duration::from_secs_f64(dur);
                    }
                } else {
                    if dx != 0 {
                        cats[i].pet_dir = if dx > 0 { 1 } else { -1 };
                    }
                    let nx = cats[i].win_x + dx.clamp(-step, step);
                    let ny = cats[i].win_y + dy.clamp(-step, step);
                    cats[i].move_to(&conn, nx, ny);
                    cats[i].pet_state = PetState::Walk;
                }
                continue;
            } else if cats[i].watching || cats[i].singing {
                cats[i].watching = false;
                cats[i].singing = false;
                cats[i].music_instrument = None;
                cats[i].music_typing_until = None;
                cats[i].play_bubble_ticks = 0;
                cats[i].media_bubble_text.clear();
                cats[i].last_activity = now;
                if !cats[i].always_roam && !cfg.cursor_play && cats[i].desk_pos.is_some() {
                    let desk_x = cats[i].desk_pos.map(|p| p.0).unwrap_or(cats[i].win_x);
                    cats[i].returning_to_desk = true;
                    cats[i].current_ledge = None;
                    cats[i].pet_state = PetState::Walk;
                    cats[i].pet_dir = if desk_x >= cats[i].win_x { 1 } else { -1 };
                } else {
                    cats[i].state_until = now;
                }
            }

            // Transition from Keyboard Cat to Free Roam after 30s idle
            if !cats[i].idle_roaming
                && !is_happy
                && !cats[i].dragging
                && (cats[i].always_roam
                    || cfg.cursor_play
                    || idle_dur >= Duration::from_secs(IDLE_ROAM_TIMEOUT_SEC))
            {
                cats[i].desk_pos = Some((cats[i].win_x, cats[i].win_y));
                cats[i].idle_roaming = true;
                cats[i].is_sleeping = false;
                cats[i].current_ledge = None;
                cats[i].resize_if_needed(&conn, cfg.click_through);
                cats[i].pet_state = PetState::Walk;
                cats[i].pet_dir = if rng.f64() < 0.5 { -1 } else { 1 };
                cats[i].roam_vy = 0;
                cats[i].state_until = now + Duration::from_secs_f64(rng.range_f64(2.5, 5.0));
                continue;
            }

            // Fast run-back animation to desk when typing/clicking resumes
            if cats[i].returning_to_desk && !cats[i].dragging {
                if let Some((tx, ty)) = cats[i].desk_pos {
                    let dx = tx - cats[i].win_x;
                    let dy = ty - cats[i].win_y;
                    let step = (cats[i].scale as i32 * 3).max(8);
                    if dx.abs() <= step && dy.abs() <= step {
                        cats[i].returning_to_desk = false;
                        cats[i].idle_roaming = false;
                        cats[i].pet_state = PetState::Sit;
                        cats[i].resize_if_needed(&conn, cfg.click_through);
                        cats[i].move_to(&conn, tx, ty);
                    } else {
                        if dx != 0 {
                            cats[i].pet_dir = if dx > 0 { 1 } else { -1 };
                        }
                        let nx = cats[i].win_x + dx.clamp(-step, step);
                        let ny = cats[i].win_y + dy.clamp(-step, step);
                        cats[i].move_to(&conn, nx, ny);
                        cats[i].pet_state = PetState::Walk;
                    }
                } else {
                    cats[i].returning_to_desk = false;
                    cats[i].idle_roaming = false;
                    cats[i].pet_state = PetState::Sit;
                    cats[i].resize_if_needed(&conn, cfg.click_through);
                }
                continue;
            }

            if !cats[i].idle_roaming || cats[i].dragging {
                continue;
            }

            let floor_y = (screen_h - cats[i].h as i32 - 56).max(0);

            // Tom & Jerry cartoon fight cloud jitter
            if cats[i].fight_ticks > 0 {
                cats[i].fight_ticks -= 1;
                if cats[i].fight_ticks % 6 == 0 {
                    let words = ["POW!", "BAM!", "BONK!", "WHACK!", "RUSUH!", "MEOW!"];
                    cats[i].fight_word = words[(rng.next_u64() as usize) % words.len()];
                }
                let jx = rng.range_i32(-6, 6);
                let jy = rng.range_i32(-4, 4);
                let fx = (cats[i].fight_center.0 + jx).clamp(0, (screen_w - cats[i].w as i32).max(0));
                let fy = (cats[i].fight_center.1 + jy).clamp(0, floor_y);
                cats[i].move_to(&conn, fx, fy);
                if cats[i].fight_ticks == 0 {
                    let opp = cats[i].fight_opponent.take();
                    let was_loser = cats[i].fight_loser;
                    cats[i].fight_loser = false;
                    pending_fight_ends.push((i, opp, was_loser));
                }
                continue;
            }

            // Bed-rest care state (triggered when a cat fights too often)
            if cats[i].bed_ticks > 0 {
                cats[i].bed_ticks -= 1;
                cats[i].pet_state = PetState::Sit;
                if cats[i].win_y < floor_y && cats[i].current_ledge.is_none() {
                    let nx = cats[i].win_x;
                    let ny = (cats[i].win_y + 8).min(floor_y);
                    cats[i].move_to(&conn, nx, ny);
                }
                if cats[i].bed_ticks == 0 {
                    cats[i].happy_until = Some(now + Duration::from_millis(1200));
                    cats[i].play_bubble_text = if rng.f64() < 0.5 { "SEHAT!" } else { "HEALED!" };
                    cats[i].play_bubble_ticks = 28;
                    cats[i].state_until = now + Duration::from_secs(2);
                }
                continue;
            }

            // Injured state after a fight (wincing with bandage & dizzy stars)
            if cats[i].injured_ticks > 0 {
                cats[i].injured_ticks -= 1;
                if cats[i].pet_state == PetState::Jump {
                    cats[i].jump_step += 1;
                    let t = (cats[i].jump_step as f64 / cats[i].jump_total_steps as f64).min(1.0);
                    let dx = (cats[i].jump_target.0 - cats[i].jump_start.0) as f64;
                    let dy = (cats[i].jump_target.1 - cats[i].jump_start.1) as f64;
                    let nx = cats[i].jump_start.0 + (dx * t) as i32;
                    let ny = cats[i].jump_start.1 + (dy * t - 28.0 * 4.0 * t * (1.0 - t)) as i32;
                    cats[i].move_to(&conn, nx, ny);
                    if t >= 1.0 {
                        let tgt = cats[i].jump_target;
                        cats[i].move_to(&conn, tgt.0, tgt.1);
                        cats[i].pet_state = PetState::Sit;
                    }
                } else {
                    cats[i].pet_state = PetState::Sit;
                }
                if cats[i].injured_ticks == 0 {
                    cats[i].state_until = now + Duration::from_secs(2);
                }
                continue;
            }

            // Caretaker state: walk beside the bed & comfort the injured cat
            if let Some(patient_idx) = cats[i].caring_for {
                if patient_idx >= cats.len() || cats[patient_idx].bed_ticks == 0 {
                    cats[i].caring_for = None;
                    cats[i].happy_until = Some(now + Duration::from_millis(1000));
                    cats[i].play_bubble_text = "YAY!";
                    cats[i].play_bubble_ticks = 22;
                    cats[i].state_until = now + Duration::from_secs(2);
                } else {
                    let px = cats[patient_idx].win_x;
                    let py = cats[patient_idx].win_y;
                    let pw = cats[patient_idx].w as i32;
                    let side_x = if px + pw + 16 + cats[i].w as i32 <= screen_w {
                        px + pw - 8
                    } else {
                        (px - cats[i].w as i32 + 8).max(0)
                    };
                    let dx = side_x - cats[i].win_x;
                    let dy = py - cats[i].win_y;
                    let step = (cats[i].scale as i32 + 2).max(5);
                    if dx.abs() <= step && dy.abs() <= step {
                        cats[i].move_to(&conn, side_x, py);
                        cats[i].pet_state = PetState::Sit;
                        cats[i].pet_dir = if px >= cats[i].win_x { 1 } else { -1 };
                        if tick % 35 == 0 {
                            let words = ["GET WELL!", "SORRY!", "CARE!", "OBAT!"];
                            cats[i].play_bubble_text =
                                words[(rng.next_u64() as usize) % words.len()];
                            cats[i].play_bubble_ticks = 26;
                            cats[i].happy_until = Some(now + Duration::from_millis(900));
                        }
                    } else {
                        cats[i].pet_state = PetState::Walk;
                        if dx != 0 {
                            cats[i].pet_dir = if dx > 0 { 1 } else { -1 };
                        }
                        let nx = cats[i].win_x + dx.clamp(-step, step);
                        let ny = cats[i].win_y + dy.clamp(-step, step);
                        cats[i].move_to(&conn, nx, ny);
                    }
                    continue;
                }
            }

            // Cursor Play mode: chase pointer in 2D across the screen
            if cfg.cursor_play && cats[i].pet_state != PetState::Jump && cats[i].pet_state != PetState::Fall {
                cats[i].is_sleeping = false;
                cats[i].current_ledge = None;
                cats[i].play_mode = PlayMode::Cursor;
                let target_x = (tracked_cursor.0 - (cats[i].w as i32) / 2)
                    .clamp(0, (screen_w - cats[i].w as i32).max(0));
                let target_y = (tracked_cursor.1 - (cats[i].h as i32) / 2).clamp(0, floor_y);
                let dx = target_x - cats[i].win_x;
                let dy = target_y - cats[i].win_y;
                let dist2 = dx * dx + dy * dy;
                if dist2 <= 22 * 22 {
                    cats[i].pet_state = PetState::Sit;
                    if now >= cats[i].cursor_catch_until {
                        cats[i].cursor_catch_until = now + Duration::from_millis(1200);
                        let words = ["GOTCHA!", "POUNCE!", "BAP!", "TAG!"];
                        cats[i].play_bubble_text = words[(rng.next_u64() as usize) % words.len()];
                        cats[i].play_bubble_ticks = 20;
                    }
                } else {
                    cats[i].pet_state = PetState::Walk;
                    if dx != 0 {
                        cats[i].pet_dir = if dx > 0 { 1 } else { -1 };
                    }
                    let dist = (dist2 as f64).sqrt();
                    let speed = ((cats[i].scale as f64) * 2.2).max(6.0);
                    let step_x = ((dx as f64 / dist) * speed).round() as i32;
                    let step_y = ((dy as f64 / dist) * speed).round() as i32;
                    let nx = (cats[i].win_x + step_x).clamp(0, (screen_w - cats[i].w as i32).max(0));
                    let ny = (cats[i].win_y + step_y).clamp(0, floor_y);
                    cats[i].move_to(&conn, nx, ny);
                }
                continue;
            }

            // Verify current ledge still exists (within tolerance)
            if let Some(ledge) = cats[i].current_ledge {
                if cats[i].pet_state != PetState::Jump && cats[i].pet_state != PetState::Fall {
                    let matched = cached_ledges.iter().copied().find(|l| {
                        (l.x - ledge.x).abs() <= 20
                            && (l.y - ledge.y).abs() <= 20
                            && (l.w - ledge.w).abs() <= 20
                    });
                    if !cfg.jump_on_windows || (!cached_ledges.is_empty() && matched.is_none()) {
                        cats[i].current_ledge = None;
                        cats[i].pet_state = PetState::Fall;
                        cats[i].fall_vy = 1.0;
                    } else if let Some(m) = matched {
                        cats[i].current_ledge = Some(m);
                    }
                }
            }

            match cats[i].pet_state {
                PetState::Jump => {
                    cats[i].jump_step += 1;
                    let t = (cats[i].jump_step as f64 / cats[i].jump_total_steps as f64).min(1.0);
                    let dx = (cats[i].jump_target.0 - cats[i].jump_start.0) as f64;
                    let dy = (cats[i].jump_target.1 - cats[i].jump_start.1) as f64;
                    let arc = ((dy.abs() as i32) / 2 + 48).clamp(48, 140) as f64;
                    let nx = cats[i].jump_start.0 + (dx * t) as i32;
                    let ny = cats[i].jump_start.1 + (dy * t - arc * 4.0 * t * (1.0 - t)) as i32;
                    cats[i].move_to(&conn, nx, ny);
                    if t >= 1.0 {
                        let target = cats[i].jump_target;
                        let target_ledge = cats[i].jump_target_ledge;
                        cats[i].move_to(&conn, target.0, target.1);
                        cats[i].current_ledge = target_ledge;
                        cats[i].pet_state = PetState::Sit;
                        cats[i].state_until = now + Duration::from_secs_f64(rng.range_f64(2.0, 4.0));
                    }
                }
                PetState::Fall => {
                    cats[i].fall_vy = (cats[i].fall_vy + 1.4).min(18.0);
                    let new_y = cats[i].win_y + cats[i].fall_vy as i32;
                    let mut landed = false;
                    if cfg.jump_on_windows {
                        let cx = cats[i].win_x + (cats[i].w as i32) / 2;
                        let mut sorted = cached_ledges.clone();
                        sorted.sort_by_key(|l| l.y);
                        for l in sorted {
                            let ledge_top = l.y - cats[i].h as i32 + 8;
                            if cx >= l.x
                                && cx <= l.x + l.w
                                && cats[i].win_y <= ledge_top
                                && ledge_top <= new_y
                            {
                                let wx = cats[i].win_x;
                                cats[i].move_to(&conn, wx, ledge_top);
                                cats[i].current_ledge = Some(l);
                                landed = true;
                                break;
                            }
                        }
                    }
                    if !landed && new_y >= floor_y {
                        let wx = cats[i].win_x;
                        cats[i].move_to(&conn, wx, floor_y);
                        cats[i].current_ledge = None;
                        landed = true;
                    }
                    if landed {
                        cats[i].fall_vy = 0.0;
                        cats[i].pet_state = PetState::Sit;
                        cats[i].state_until = now + Duration::from_secs_f64(rng.range_f64(2.0, 4.0));
                    } else {
                        let wx = cats[i].win_x;
                        cats[i].move_to(&conn, wx, new_y);
                    }
                }
                _ if !is_happy => {
                    // Multi-cat Tom & Jerry fight cloud collision (occasional, not every pass)
                    if !cats[i].is_sleeping
                        && cats[i].injured_ticks == 0
                        && cats[i].bed_ticks == 0
                        && cats[i].caring_for.is_none()
                        && now >= cats[i].chaos_cooldown_until
                    {
                        for &(j, ox, oy, o_roam, o_ground, o_cd, o_fight) in &snap {
                            if j <= i || !o_roam || !o_ground || o_fight > 0 || now < o_cd {
                                continue;
                            }
                            if (ox - cats[i].win_x).abs() < 85 && (oy - cats[i].win_y).abs() < 60 {
                                if rng.f64() < 0.22 {
                                    let mid = ((cats[i].win_x + ox) / 2, (cats[i].win_y + oy) / 2);
                                    pending_fights.push((i, j, mid));
                                } else {
                                    pending_pass_cooldowns.push((i, j));
                                }
                                break;
                            }
                        }
                    }

                    if !cats[i].always_roam && idle_dur >= Duration::from_secs(IDLE_SLEEP_TIMEOUT_SEC) {
                        if !cats[i].is_sleeping {
                            cats[i].is_sleeping = true;
                            cats[i].play_mode = PlayMode::None;
                            cats[i].play_target_idx = None;
                            cats[i].pet_state = PetState::Sleep;
                        }
                    } else if now >= cats[i].state_until {
                        cats[i].play_mode = PlayMode::None;
                        cats[i].play_target_idx = None;
                        cats[i].roam_vy = 0;

                        let roaming_others: Vec<usize> = snap
                            .iter()
                            .filter(|&&(j, _, _, o_roam, _, _, o_fight)| {
                                j != i && o_roam && o_fight == 0
                            })
                            .map(|&(j, _, _, _, _, _, _)| j)
                            .collect();
                        let roll = rng.f64();

                        if !roaming_others.is_empty() && roll < 0.28 {
                            let target_idx =
                                roaming_others[(rng.next_u64() as usize) % roaming_others.len()];
                            let tx = snap[target_idx].1;
                            cats[i].play_mode = PlayMode::Chase;
                            cats[i].play_target_idx = Some(target_idx);
                            cats[i].pet_state = PetState::Walk;
                            cats[i].pet_dir = if tx >= cats[i].win_x { 1 } else { -1 };
                            cats[i].state_until =
                                now + Duration::from_secs_f64(rng.range_f64(2.8, 4.8));
                            cats[i].play_bubble_text = if rng.f64() < 0.5 { "KEJAR!" } else { "TAG!" };
                            cats[i].play_bubble_ticks = 28;
                        } else if roll < 0.54 {
                            cached_ledges = tracker.get_window_ledges();
                            if !cats[i].start_roam_jump(
                                &cached_ledges,
                                screen_w,
                                screen_h,
                                floor_y,
                                cfg.jump_on_windows,
                                &mut rng,
                            ) {
                                cats[i].pet_state = PetState::Walk;
                                cats[i].pet_dir = if rng.f64() < 0.5 { -1 } else { 1 };
                                cats[i].state_until =
                                    now + Duration::from_secs_f64(rng.range_f64(2.0, 4.0));
                            }
                        } else if roll < 0.68 {
                            cats[i].play_mode = PlayMode::Run;
                            cats[i].pet_state = PetState::Walk;
                            cats[i].pet_dir = if rng.f64() < 0.5 { -1 } else { 1 };
                            if cats[i].current_ledge.is_none() {
                                cats[i].roam_vy = [-2, 0, 2][(rng.next_u64() as usize) % 3];
                            }
                            cats[i].state_until =
                                now + Duration::from_secs_f64(rng.range_f64(2.2, 4.0));
                            cats[i].play_bubble_text = if rng.f64() < 0.5 { "RUN!" } else { "DASH!" };
                            cats[i].play_bubble_ticks = 20;
                        } else if roll < 0.80 {
                            cats[i].play_mode = PlayMode::Zoomies;
                            cats[i].pet_state = PetState::Walk;
                            cats[i].pet_dir = if rng.f64() < 0.5 { -1 } else { 1 };
                            if cats[i].current_ledge.is_none() {
                                cats[i].roam_vy = [-3, 0, 3][(rng.next_u64() as usize) % 3];
                            }
                            cats[i].state_until =
                                now + Duration::from_secs_f64(rng.range_f64(1.8, 3.2));
                            cats[i].play_bubble_text =
                                if rng.f64() < 0.5 { "ZOOMIES!" } else { "NYOOM!" };
                            cats[i].play_bubble_ticks = 26;
                        } else if roll < 0.89 {
                            let hop_dx =
                                (if rng.f64() < 0.5 { -1 } else { 1 }) * rng.range_i32(60, 120);
                            cats[i].start_mini_hop(hop_dx, screen_w, floor_y);
                            cats[i].play_bubble_text = if rng.f64() < 0.5 { "HOP!" } else { "POUNCE!" };
                            cats[i].play_bubble_ticks = 22;
                        } else if roll < 0.95 {
                            cats[i].happy_until =
                                Some(now + Duration::from_millis(HAPPY_DURATION_MS));
                            cats[i].pet_state = PetState::Sit;
                            cats[i].state_until =
                                now + Duration::from_secs_f64(rng.range_f64(1.5, 2.5));
                        } else {
                            cats[i].pet_state = if cats[i].pet_state == PetState::Walk {
                                PetState::Sit
                            } else {
                                PetState::Walk
                            };
                            cats[i].pet_dir = if rng.f64() < 0.5 { -1 } else { 1 };
                            cats[i].state_until =
                                now + Duration::from_secs_f64(rng.range_f64(2.0, 4.5));
                        }
                    }

                    if cats[i].pet_state == PetState::Walk {
                        let (min_x, max_x) = if let Some(ledge) = cats[i].current_ledge {
                            (ledge.x, ledge.x.max(ledge.x + ledge.w - cats[i].w as i32))
                        } else {
                            (0, (screen_w - cats[i].w as i32).max(0))
                        };

                        let mut dy_step = if cats[i].current_ledge.is_none() {
                            cats[i].roam_vy
                        } else {
                            0
                        };

                        if let Some(t_idx) = cats[i].play_target_idx {
                            if t_idx < snap.len() && snap[t_idx].3 {
                                let tx = snap[t_idx].1;
                                let ty = snap[t_idx].2;
                                match cats[i].play_mode {
                                    PlayMode::Chase => {
                                        if tx > cats[i].win_x + 10 {
                                            cats[i].pet_dir = 1;
                                        } else if tx < cats[i].win_x - 10 {
                                            cats[i].pet_dir = -1;
                                        }
                                        if cats[i].current_ledge.is_none() {
                                            if ty > cats[i].win_y + 10 {
                                                dy_step = 3;
                                            } else if ty < cats[i].win_y - 10 {
                                                dy_step = -3;
                                            }
                                        }
                                    }
                                    PlayMode::Flee => {
                                        cats[i].pet_dir = if tx >= cats[i].win_x { -1 } else { 1 };
                                        if cats[i].current_ledge.is_none() {
                                            dy_step = if ty >= cats[i].win_y { -3 } else { 3 };
                                        }
                                    }
                                    _ => {}
                                }
                            } else {
                                cats[i].play_mode = PlayMode::None;
                                cats[i].play_target_idx = None;
                            }
                        }

                        let step = match cats[i].play_mode {
                            PlayMode::Zoomies | PlayMode::Flee | PlayMode::Cursor => {
                                (cats[i].scale as i32 * 2).max(7)
                            }
                            PlayMode::Run | PlayMode::Chase => (cats[i].scale as i32 + 2).max(5),
                            PlayMode::None => (cats[i].scale as i32).max(2),
                        };
                        let mut new_x = cats[i].win_x + cats[i].pet_dir * step;
                        if new_x <= min_x {
                            new_x = min_x;
                            cats[i].pet_dir = 1;
                        } else if new_x >= max_x {
                            new_x = max_x;
                            cats[i].pet_dir = -1;
                        }

                        let new_y = if cats[i].current_ledge.is_none() && dy_step != 0 {
                            let min_y = 60.min(floor_y);
                            let mut ny = cats[i].win_y + dy_step;
                            if ny <= min_y {
                                ny = min_y;
                                cats[i].roam_vy = cats[i].roam_vy.abs();
                            } else if ny >= floor_y {
                                ny = floor_y;
                                cats[i].roam_vy = -cats[i].roam_vy.abs();
                            }
                            ny
                        } else {
                            cats[i].win_y
                        };
                        cats[i].move_to(&conn, new_x, new_y);
                    }
                }
                _ => {}
            }
        }

        // Peaceful pass cooldown when collision did not trigger a fight
        for (a, b) in pending_pass_cooldowns {
            let cd = now + Duration::from_secs(6);
            if a < cats.len() {
                cats[a].chaos_cooldown_until = cd;
            }
            if b < cats.len() {
                cats[b].chaos_cooldown_until = cd;
            }
        }

        // Start Tom & Jerry cartoon fight clouds for collided pairs
        for (a, b, mid) in pending_fights {
            if a < cats.len()
                && b < cats.len()
                && cats[a].fight_ticks == 0
                && cats[b].fight_ticks == 0
            {
                let floor_y = (screen_h - cats[a].h as i32 - 56).max(0);
                let cx = mid.0.clamp(0, (screen_w - cats[a].w as i32).max(0));
                let cy = mid.1.clamp(0, floor_y);
                let words = ["POW!", "BAM!", "BONK!", "WHACK!", "RUSUH!"];
                let w = words[(rng.next_u64() as usize) % words.len()];
                let a_loses = rng.f64() < 0.5;

                cats[a].fight_ticks = 32;
                cats[a].fight_center = (cx, cy);
                cats[a].fight_word = w;
                cats[a].fight_opponent = Some(b);
                cats[a].fight_loser = a_loses;
                cats[a].current_ledge = None;
                cats[a].play_bubble_ticks = 0;

                cats[b].fight_ticks = 32;
                cats[b].fight_center = (cx, cy);
                cats[b].fight_word = w;
                cats[b].fight_opponent = Some(a);
                cats[b].fight_loser = !a_loses;
                cats[b].current_ledge = None;
                cats[b].play_bubble_ticks = 0;
            }
        }

        // Handle fight aftermath: loser gets injured (or bed-rest care if fought too often)
        for (idx, opp_opt, was_loser) in pending_fight_ends {
            if idx >= cats.len() {
                continue;
            }
            let floor_y = (screen_h - cats[idx].h as i32 - 56).max(0);
            let cd = now + Duration::from_secs_f64(rng.range_f64(35.0, 55.0));
            cats[idx].chaos_cooldown_until = cd;

            if was_loser {
                cats[idx].fight_count += 1;
                if cats[idx].fight_count >= 3 {
                    // Too many fights -> rest in bed while the other cat takes care of them
                    cats[idx].fight_count = 0;
                    cats[idx].bed_ticks = 180;
                    cats[idx].injured_ticks = 0;
                    cats[idx].play_mode = PlayMode::None;
                    cats[idx].play_target_idx = None;
                    cats[idx].pet_state = PetState::Sit;
                    cats[idx].pet_dir = 1;
                    cats[idx].play_bubble_text = if rng.f64() < 0.5 { "REST..." } else { "SICK..." };
                    cats[idx].play_bubble_ticks = 42;
                    let wx = cats[idx].win_x;
                    cats[idx].move_to(&conn, wx, floor_y);

                    if let Some(caretaker) = opp_opt {
                        if caretaker < cats.len() && caretaker != idx {
                            cats[caretaker].caring_for = Some(idx);
                            cats[caretaker].play_mode = PlayMode::None;
                            cats[caretaker].play_bubble_text = "CARE!";
                            cats[caretaker].play_bubble_ticks = 30;
                            cats[caretaker].chaos_cooldown_until = cd;
                        }
                    }
                } else {
                    // Injured after fight: hop back slightly & wince with bandage + dizzy stars
                    let dir = if let Some(o) = opp_opt {
                        if o < cats.len() && idx < o { -1 } else { 1 }
                    } else {
                        -1
                    };
                    cats[idx].start_mini_hop(dir * 55, screen_w, floor_y);
                    cats[idx].injured_ticks = 95;
                    cats[idx].play_mode = PlayMode::None;
                    cats[idx].play_target_idx = None;
                    let hurt_words = ["OUCH!", "ADUH!", "OWW!"];
                    cats[idx].play_bubble_text =
                        hurt_words[(rng.next_u64() as usize) % hurt_words.len()];
                    cats[idx].play_bubble_ticks = 40;
                }
            } else if cats[idx].caring_for.is_none() {
                let dir = if let Some(o) = opp_opt {
                    if o < cats.len() && idx < o { -1 } else { 1 }
                } else {
                    1
                };
                let bounce = rng.range_i32(85, 145);
                cats[idx].start_mini_hop(dir * bounce, screen_w, floor_y);
                cats[idx].play_bubble_text = if rng.f64() < 0.5 { "HEH!" } else { "POUNCE!" };
                cats[idx].play_bubble_ticks = 26;
                cats[idx].play_mode = PlayMode::Zoomies;
                cats[idx].play_target_idx = None;
                cats[idx].state_until = now + Duration::from_secs_f64(rng.range_f64(2.5, 4.5));
            }
        }

        // Keep roaming cats from sitting on top of stationary Keyboard-mode cats
        let kb_boxes: Vec<(usize, i32, i32, i32, i32)> = cats
            .iter()
            .enumerate()
            .filter(|(_, c)| !c.idle_roaming && !c.watching && !c.singing)
            .map(|(idx, c)| (idx, c.win_x, c.win_y, c.win_x + c.w as i32, c.win_y + c.h as i32))
            .collect();
        if !kb_boxes.is_empty() {
            for i in 0..cats.len() {
                if cats[i].idle_roaming
                    && !cats[i].dragging
                    && cats[i].fight_ticks == 0
                    && cats[i].bed_ticks == 0
                    && cats[i].caring_for.is_none()
                    && !cats[i].watching
                    && !cats[i].singing
                    && !cats[i].returning_to_desk
                    && cats[i].pet_state != PetState::Jump
                    && cats[i].pet_state != PetState::Fall
                {
                    let (cx0, cy0) = (cats[i].win_x, cats[i].win_y);
                    let (cx1, cy1) = (cx0 + cats[i].w as i32, cy0 + cats[i].h as i32);
                    for &(kidx, kx0, ky0, kx1, ky1) in &kb_boxes {
                        if kidx != i && cx0 < kx1 && cx1 > kx0 && cy0 < ky1 && cy1 > ky0 {
                            let lift_y = (ky0 - cats[i].h as i32 - 6).max(16);
                            let x = cats[i].win_x;
                            cats[i].move_to(&conn, x, lift_y);
                            cats[i].roam_vy = -1;
                            break;
                        }
                    }
                }
            }
        }

        // Render each cat window
        for c in &mut cats {
            let is_happy = c.happy_until.map(|t| now < t).unwrap_or(false);
            let is_tapping = c.tap_until.map(|t| now < t).unwrap_or(false);
            let s = c.scale as usize;
            let bw = c.w as usize;
            let bh = c.h as usize;
            let need = bw * bh * 4;
            if c.bgra.len() != need {
                c.bgra.resize(need, 0);
            }
            c.bgra.fill(0);

            if c.fight_ticks > 0 {
                draw_fight_cloud(&mut c.bgra, bw, bh, tick, c.fight_word);
            } else if c.bed_ticks > 0 {
                let bed_sprite = if (tick / 12) % 2 == 0 {
                    PET_BED_1
                } else {
                    PET_BED_2
                };
                blit_grid_bgra(
                    &mut c.bgra,
                    bw,
                    bh,
                    bed_sprite,
                    &c.cat_id,
                    0,
                    OVERLAY_RESERVE_PX,
                    s,
                    false,
                );
                let bs = (s / 2).max(1);
                blit_grid_bgra(
                    &mut c.bgra,
                    bw,
                    bh,
                    BANDAGE_GRID,
                    &c.cat_id,
                    11 * s,
                    OVERLAY_RESERVE_PX + 17 * s,
                    bs,
                    false,
                );
                let cross_y = if (tick / 8) % 2 == 0 { 6 } else { 11 };
                let cross_s = s.saturating_sub(1).max(1);
                blit_grid_bgra(
                    &mut c.bgra,
                    bw,
                    bh,
                    MED_CROSS_GRID,
                    &c.cat_id,
                    20 * s,
                    cross_y,
                    cross_s,
                    false,
                );
            } else if c.injured_ticks > 0 {
                let flip = c.pet_dir < 0;
                let sprite = if c.pet_state == PetState::Jump {
                    PET_JUMP
                } else {
                    PET_SIT_2
                };
                blit_grid_bgra(
                    &mut c.bgra,
                    bw,
                    bh,
                    sprite,
                    &c.cat_id,
                    0,
                    OVERLAY_RESERVE_PX,
                    s,
                    flip,
                );
                let bs = (s / 2).max(1);
                let bx = if flip { 15 * s } else { 12 * s };
                blit_grid_bgra(
                    &mut c.bgra,
                    bw,
                    bh,
                    BANDAGE_GRID,
                    &c.cat_id,
                    bx,
                    OVERLAY_RESERVE_PX + 11 * s,
                    bs,
                    false,
                );
                // Orbiting dizzy stars above injured cat's head
                let star_s = (s / 2).max(1);
                let phase = (tick / 4) % 4;
                let star1_x = match phase {
                    0 => 8 * s,
                    1 => 14 * s,
                    2 => 20 * s,
                    _ => 14 * s,
                };
                let star2_x = match phase {
                    0 => 20 * s,
                    1 => 14 * s,
                    2 => 8 * s,
                    _ => 14 * s,
                };
                let star1_y = OVERLAY_RESERVE_PX.saturating_sub(10) + if phase % 2 == 0 { 0 } else { 4 };
                let star2_y = OVERLAY_RESERVE_PX.saturating_sub(6) + if phase % 2 == 0 { 4 } else { 0 };
                blit_grid_bgra(&mut c.bgra, bw, bh, DIZZY_STAR_GRID, &c.cat_id, star1_x, star1_y, star_s, false);
                blit_grid_bgra(&mut c.bgra, bw, bh, DIZZY_STAR_GRID, &c.cat_id, star2_x, star2_y, star_s, false);
            } else if !c.idle_roaming {
                let head = if is_happy {
                    KB_HEAD_HAPPY
                } else if c.is_sleeping {
                    KB_HEAD_SLEEP
                } else if (tick % 48) == 0 {
                    KB_HEAD_BLINK
                } else {
                    KB_HEAD_OPEN
                };
                let body = if c.is_sleeping {
                    if (tick / 10) % 2 == 0 {
                        KB_BODY_IDLE
                    } else {
                        KB_BODY_SLEEP_2
                    }
                } else if is_tapping {
                    match c.tap_side {
                        0 => KB_BODY_TAP_LEFT,
                        1 => KB_BODY_TAP_RIGHT,
                        _ => KB_BODY_TAP_BOTH,
                    }
                } else {
                    KB_BODY_IDLE
                };
                blit_grid_bgra(
                    &mut c.bgra,
                    bw,
                    bh,
                    head,
                    &c.cat_id,
                    0,
                    OVERLAY_RESERVE_PX,
                    s,
                    false,
                );
                if c.singing {
                    blit_grid_bgra(
                        &mut c.bgra,
                        bw,
                        bh,
                        KB_HEADPHONES,
                        &c.cat_id,
                        0,
                        OVERLAY_RESERVE_PX,
                        s,
                        false,
                    );
                }
                blit_grid_bgra(
                    &mut c.bgra,
                    bw,
                    bh,
                    body,
                    &c.cat_id,
                    0,
                    OVERLAY_RESERVE_PX + 18 * s,
                    s,
                    false,
                );
            } else {
                let flip = c.pet_dir < 0 && !((c.watching || c.singing) && c.pet_state == PetState::Sit);
                let sprite = match c.pet_state {
                    _ if (c.watching || c.singing) && c.pet_state == PetState::Walk => {
                        if (tick / 2) % 2 == 0 {
                            PET_WALK_1
                        } else {
                            PET_WALK_2
                        }
                    }
                    _ if c.singing => {
                        if (tick / 5) % 2 == 0 {
                            PET_SING_1
                        } else {
                            PET_SING_2
                        }
                    }
                    _ if c.watching => {
                        let phase = tick % 20;
                        if phase < 4 {
                            PET_WATCH_GRAB
                        } else if phase < 9 {
                            PET_WATCH_MUNCH
                        } else if (tick / 6) % 2 == 0 {
                            PET_WATCH_1
                        } else {
                            PET_WATCH_2
                        }
                    }
                    PetState::Jump | PetState::Fall => PET_JUMP,
                    _ if is_happy => PET_HAPPY,
                    PetState::Sleep => {
                        if (tick / 10) % 2 == 0 {
                            PET_SLEEP_1
                        } else {
                            PET_SLEEP_2
                        }
                    }
                    PetState::Walk => {
                        let walk_div = if c.returning_to_desk
                            || c.play_mode == PlayMode::Zoomies
                            || c.play_mode == PlayMode::Cursor
                        {
                            2
                        } else {
                            3
                        };
                        if (tick / walk_div) % 2 == 0 {
                            PET_WALK_1
                        } else {
                            PET_WALK_2
                        }
                    }
                    PetState::Sit => {
                        if (tick % 48) == 0 {
                            PET_SIT_2
                        } else {
                            PET_SIT_1
                        }
                    }
                };
                if c.watching && c.pet_state == PetState::Sit && c.idle_roaming && c.fight_ticks == 0 {
                    // Large cinema popcorn bucket beside the cat (drawn underneath reaching paw)
                    blit_grid_bgra(
                        &mut c.bgra,
                        bw,
                        bh,
                        POPCORN_GRID,
                        &c.cat_id,
                        0,
                        OVERLAY_RESERVE_PX + 21 * s,
                        s,
                        false,
                    );
                }
                blit_grid_bgra(
                    &mut c.bgra,
                    bw,
                    bh,
                    sprite,
                    &c.cat_id,
                    0,
                    OVERLAY_RESERVE_PX,
                    s,
                    flip,
                );
                if c.singing && c.pet_state == PetState::Sit && c.idle_roaming && c.fight_ticks == 0 {
                    if let Some(inst_idx) = c.music_instrument {
                        let phase = (tick / 5) % 2 == 0;
                        let inst_grid = match inst_idx {
                            0 => if phase { GUITAR_LES_PAUL_1 } else { GUITAR_LES_PAUL_2 },
                            1 => if phase { GUITAR_TELE_1 } else { GUITAR_TELE_2 },
                            2 => if phase { GUITAR_STRAT_1 } else { GUITAR_STRAT_2 },
                            3 => if phase { INSTR_DJ_1 } else { INSTR_DJ_2 },
                            4 => if phase { INSTR_SYNTH_1 } else { INSTR_SYNTH_2 },
                            _ => if phase { INSTR_DRUM_1 } else { INSTR_DRUM_2 },
                        };
                        blit_grid_bgra(
                            &mut c.bgra,
                            bw,
                            bh,
                            inst_grid,
                            &c.cat_id,
                            0,
                            OVERLAY_RESERVE_PX + 15 * s,
                            s,
                            false,
                        );
                    }
                }
            }

            if c.singing && c.fight_ticks == 0 && (!c.idle_roaming || c.pet_state == PetState::Sit) {
                // Larger floating pixel music notes rising beside the head (below wrapped title badge)
                let ns = s + 1;
                let max_rise = 6 * s;
                let p1 = ((tick % 16) as usize * max_rise) / 15;
                let p2 = (((tick + 8) % 16) as usize * max_rise) / 15;
                let y1 = (OVERLAY_RESERVE_PX + max_rise).saturating_sub(p1);
                let y2 = (OVERLAY_RESERVE_PX + max_rise).saturating_sub(p2);
                blit_grid_bgra(&mut c.bgra, bw, bh, MUSIC_NOTE_1, &c.cat_id, s, y1, ns, false);
                blit_grid_bgra(
                    &mut c.bgra,
                    bw,
                    bh,
                    MUSIC_NOTE_2,
                    &c.cat_id,
                    bw.saturating_sub(8 * ns + s),
                    y2,
                    ns,
                    false,
                );
            }

            if c.fight_ticks == 0 {
                if let Some(until) = c.happy_until {
                    if now < until {
                        let rem_ms = until.saturating_duration_since(now).as_millis() as i32;
                        let elapsed_ratio = (HAPPY_DURATION_MS as i32 - rem_ms).max(0) as f64
                            / HAPPY_DURATION_MS as f64;
                        let hy =
                            (OVERLAY_RESERVE_PX as f64 - elapsed_ratio * 20.0).max(2.0) as usize;
                        let hx = (bw / 2).saturating_add(8);
                        let os = s.saturating_sub(1).max(1);
                        blit_grid_bgra(&mut c.bgra, bw, bh, HEART_GRID, &c.cat_id, hx, hy, os, false);
                    }
                }

                if c.is_sleeping {
                    let os = s.saturating_sub(1).max(1);
                    let z_base = OVERLAY_RESERVE_PX.saturating_sub(30);
                    let zy = z_base + if (tick / 10) % 2 == 0 { 0 } else { 6 };
                    let zx = bw.saturating_sub(12 * os + 8);
                    blit_grid_bgra(&mut c.bgra, bw, bh, ZZZ_GRID, &c.cat_id, zx, zy, os, false);
                }

                if cfg.show_counter
                    && !c.idle_roaming
                    && !(!c.media_bubble_text.is_empty() && (c.watching || c.singing))
                {
                    let txt = c.tap_count.to_string();
                    draw_badge(
                        &mut c.bgra,
                        bw,
                        bh,
                        6,
                        (OVERLAY_RESERVE_PX as i32 - 18).max(4),
                        &txt,
                        (43, 33, 30, 210),
                        (242, 140, 56, 255),
                        (255, 251, 245),
                        1,
                    );
                }

                if !c.media_bubble_text.is_empty() && (c.watching || c.singing) {
                    let lines = wrap_text_for_width(&c.media_bubble_text, bw as i32 - 4, 5, 1);
                    let tw = wrapped_badge_width(&lines, 1);
                    let th = wrapped_badge_height(&lines, 1);
                    let bx = ((bw as i32 - tw) / 2).max(2);
                    let by = (OVERLAY_RESERVE_PX as i32 - th - 2)
                        .clamp(2, (OVERLAY_RESERVE_PX as i32 - 15).max(2));
                    let border = if c.singing {
                        (255, 133, 161, 255)
                    } else {
                        (255, 200, 87, 255)
                    };
                    draw_wrapped_badge(
                        &mut c.bgra,
                        bw,
                        bh,
                        bx,
                        by,
                        &lines,
                        (48, 36, 28, 225),
                        border,
                        (255, 251, 240),
                        1,
                    );
                } else if c.play_bubble_ticks > 0 && !c.play_bubble_text.is_empty() {
                    let tw = badge_width(c.play_bubble_text, 1);
                    let bx = ((bw as i32 - tw) / 2).max(2);
                    draw_badge(
                        &mut c.bgra,
                        bw,
                        bh,
                        bx,
                        (OVERLAY_RESERVE_PX as i32 - 18).max(4),
                        c.play_bubble_text,
                        (48, 36, 28, 225),
                        (255, 200, 87, 255),
                        (255, 251, 240),
                        1,
                    );
                }
            }

            // Smooth hover see-through fade when Click-Through mode is ON
            let hovered = cfg.click_through
                && tracked_cursor.0 >= c.win_x - 20
                && tracked_cursor.0 <= c.win_x + c.w as i32 + 20
                && tracked_cursor.1 >= c.win_y - 12
                && tracked_cursor.1 <= c.win_y + c.h as i32 + 48;
            let target_alpha: u16 = if hovered { 80 } else { 255 };
            if c.hover_alpha > target_alpha {
                c.hover_alpha = c.hover_alpha.saturating_sub(35).max(target_alpha);
            } else if c.hover_alpha < target_alpha {
                c.hover_alpha = (c.hover_alpha + 35).min(target_alpha);
            }
            if c.hover_alpha < 255 {
                let alpha = c.hover_alpha;
                for px in c.bgra.chunks_exact_mut(4) {
                    px[0] = ((px[0] as u16 * alpha) / 255) as u8;
                    px[1] = ((px[1] as u16 * alpha) / 255) as u8;
                    px[2] = ((px[2] as u16 * alpha) / 255) as u8;
                    px[3] = ((px[3] as u16 * alpha) / 255) as u8;
                }
            }

            let _ = conn.put_image(
                ImageFormat::Z_PIXMAP,
                c.win,
                c.gc,
                c.w,
                c.h,
                0,
                0,
                0,
                depth,
                &c.bgra,
            );
        }
        let _ = conn.flush();

        tick = tick.wrapping_add(1);
        thread::sleep(Duration::from_millis(60));
    }
}

fn print_help() {
    println!(
        "Pixel Desk Cat v{}\n\
         Usage: pixel-desk-cat [OPTIONS]\n\n\
         Options:\n\
           --cat <MODEL>         Cat model ({})\n\
           --cats <M1,M2>        Comma-separated list of cat models (1-20)\n\
           --scale <2-5>         Pixel scale multiplier (default: 4)\n\
           --count <1-20>        Number of cats to launch at startup (default: 1)\n\
           --export-icon <PATH>  Export 64x64 pixel-cat PNG icon and exit\n\
           -h, --help            Show this help message",
        env!("CARGO_PKG_VERSION"),
        CAT_MODELS
            .iter()
            .map(|(id, _)| *id)
            .collect::<Vec<_>>()
            .join(", ")
    );
}

fn main() {
    let (mut cfg, cfg_cats, raw_map) = load_config_raw();
    let mut cli_cat: Option<String> = None;
    let mut cli_cats: Option<Vec<String>> = None;
    let mut cli_count: Option<usize> = None;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print_help();
                return;
            }
            "--export-icon" => {
                let Some(out_path) = args.next() else {
                    eprintln!("--export-icon requires a file path");
                    std::process::exit(2);
                };
                if let Err(err) = export_icon_png(Path::new(&out_path), &cfg.cat_id) {
                    eprintln!("Failed to export icon: {err}");
                    std::process::exit(1);
                }
                return;
            }
            "--cat" => {
                if let Some(val) = args.next() {
                    if CAT_MODELS.iter().any(|(id, _)| *id == val) {
                        cli_cat = Some(val);
                    } else {
                        eprintln!("Unknown cat model: {val}");
                        std::process::exit(2);
                    }
                }
            }
            "--cats" => {
                if let Some(val) = args.next() {
                    let parsed: Vec<String> = val
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    for id in &parsed {
                        if !CAT_MODELS.iter().any(|(m, _)| *m == id) {
                            eprintln!("Unknown cat model in --cats: {id}");
                            std::process::exit(2);
                        }
                    }
                    if !parsed.is_empty() {
                        cli_cats = Some(parsed.into_iter().take(MAX_CATS).collect());
                    }
                }
            }
            "--scale" => {
                if let Some(val) = args.next() {
                    if let Ok(s) = val.parse::<u16>() {
                        cfg.scale = s.clamp(2, 5);
                    }
                }
            }
            "--count" => {
                if let Some(val) = args.next() {
                    if let Ok(n) = val.parse::<usize>() {
                        cli_count = Some(n.clamp(1, MAX_CATS));
                    }
                }
            }
            _ => {}
        }
    }

    let Some(_lock_file) = acquire_single_instance_lock() else {
        eprintln!("Pixel Desk Cat is already running.");
        return;
    };

    let mut rng = Rng::new();
    let startup_cats: Vec<String> = if let Some(list) = cli_cats {
        list
    } else if cli_cat.is_none() && cli_count.is_none() && !cfg_cats.is_empty() {
        cfg_cats.into_iter().take(MAX_CATS).collect()
    } else {
        let count = cli_count.unwrap_or(1);
        let first = cli_cat.clone().unwrap_or_else(|| cfg.cat_id.clone());
        let mut out = vec![first.clone()];
        for _ in 1..count {
            if let Some(ref forced) = cli_cat {
                out.push(forced.clone());
            } else {
                let used: HashSet<&str> = out.iter().map(|s| s.as_str()).collect();
                let avail: Vec<&str> = CAT_MODELS
                    .iter()
                    .map(|(id, _)| *id)
                    .filter(|id| !used.contains(id))
                    .collect();
                let pool: Vec<&str> = if avail.is_empty() {
                    CAT_MODELS.iter().map(|(id, _)| *id).collect()
                } else {
                    avail
                };
                out.push(pool[(rng.next_u64() as usize) % pool.len()].to_string());
            }
        }
        out
    };

    if let Some(first) = startup_cats.first() {
        cfg.cat_id = first.clone();
    }

    let (tx, rx) = mpsc::channel();
    let startup_roam: Vec<bool> = raw_map
        .get("cat_roam")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().map(|x| x.as_bool().unwrap_or(cfg.always_roam)).collect())
        .unwrap_or_default();
    let initial_modes: Vec<(String, bool)> = startup_cats
        .iter()
        .enumerate()
        .map(|(i, cid)| (cid.clone(), startup_roam.get(i).copied().unwrap_or(cfg.always_roam)))
        .collect();
    let tray = CatTray {
        icon: render_tray_icon(&cfg.cat_id),
        cfg: cfg.clone(),
        cat_count: startup_cats.len(),
        cat_modes: initial_modes,
        tx,
        autostart: is_autostart_enabled(),
    };
    let tray_handle = tray.spawn().ok();
    run_app(rx, cfg, startup_cats, startup_roam, tray_handle);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn category_of(pose: Option<u8>) -> u8 {
        match pose {
            Some(0..=2) => 0,
            Some(3) => 1,
            Some(4) => 2,
            Some(5) => 3,
            _ => 4,
        }
    }

    #[test]
    fn music_bag_covers_all_categories_without_consecutive_repeats() {
        let mut rng = Rng(0x1234_5678_9ABC_DEF0);
        let mut bag = Vec::new();
        let mut last_cat = None;
        let mut last_guitar = None;
        let mut prev_cat = None;

        for _cycle in 0..10 {
            let mut seen = [false; 5];
            for _ in 0..5 {
                let pose = pick_next_music_pose(&mut bag, &mut last_cat, &mut last_guitar, &mut rng);
                let cat = category_of(pose);
                assert_ne!(Some(cat), prev_cat, "consecutive pose repeated category {cat}");
                prev_cat = Some(cat);
                seen[cat as usize] = true;
            }
            assert_eq!(seen, [true; 5], "each 5-pose bag must cover all 5 categories");
        }
    }
}
