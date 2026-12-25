//! Pixel Desk Cat (Rust)
//! Ultra-lightweight unified Keyboard Cat & Free-Roam Desktop Pet using x11rb + ksni.

mod input_evdev;
mod pixel_font;
mod sprites_data;

use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ksni::blocking::TrayMethods;
use ksni::{Icon, MenuItem, ToolTip};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use x11rb::wrapper::ConnectionExt as _;

use input_evdev::{start_evdev_listener, InputKind};
use pixel_font::{badge_width, draw_badge};
use sprites_data::*;

const OVERLAY_RESERVE_PX: usize = 36;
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
            .and_then(|p| p.parent().and_then(|t| t.parent()).and_then(|r| r.parent()).map(|p| p.to_path_buf()))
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

    if let Ok(json) = serde_json::to_string_pretty(&map) {
        let _ = fs::write(path, json + "\n");
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Ledge {
    x: i32,
    y: i32,
    w: i32,
}

fn get_window_ledges() -> Vec<Ledge> {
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
        let (Ok(x), Ok(y), Ok(w)) = (xs.parse::<i32>(), ys.parse::<i32>(), ws.parse::<i32>()) else {
            continue;
        };
        if y < 80 || w < 120 {
            continue;
        }
        ledges.push(Ledge { x, y, w });
    }
    ledges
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

enum TrayCmd {
    PetAll,
    SetCat(String),
    AddCat(Option<String>),
    RemoveLastCat,
    SetScale(u16),
    ToggleCounter(bool),
    ResetCounter,
    ToggleAlwaysOnTop(bool),
    ToggleJumpOnWindows(bool),
    QuitAll,
}

struct CatTray {
    cfg: CatConfig,
    cat_count: usize,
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

        items.extend([
            Submenu {
                label: "Scale".into(),
                submenu: scale_items,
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
                label: "Jump on Windows".into(),
                checked: self.cfg.jump_on_windows,
                activate: Box::new(|this: &mut Self, _| {
                    this.cfg.jump_on_windows = !this.cfg.jump_on_windows;
                    let _ = this.tx.send(TrayCmd::ToggleJumpOnWindows(this.cfg.jump_on_windows));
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum PetState {
    Sit,
    Walk,
    Sleep,
    Jump,
    Fall,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PlayMode {
    None,
    Zoomies,
    Chase,
    Flee,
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
    tap_side: u8, // 0=left, 1=right, 2=both
    last_paw: u8,

    idle_roaming: bool,
    returning_to_desk: bool,
    desk_pos: Option<(i32, i32)>,
    is_sleeping: bool,

    pet_state: PetState,
    pet_dir: i32, // 1=right, -1=left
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
    chaos_cooldown_until: Instant,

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
        scale: u16,
        always_on_top: bool,
        offset_x: i32,
        rng: &mut Rng,
    ) -> Option<Self> {
        let (w, h) = win_dims(scale, false);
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
        set_window_hints(conn, win, always_on_top);
        let _ = conn.map_window(win);
        let gc = conn.generate_id().ok()?;
        let _ = conn.create_gc(gc, win, &CreateGCAux::new());

        let now = Instant::now();
        Some(Self {
            win,
            gc,
            cat_id,
            scale,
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
            idle_roaming: false,
            returning_to_desk: false,
            desk_pos: None,
            is_sleeping: false,
            pet_state: PetState::Sit,
            pet_dir: 1,
            state_until: now + Duration::from_secs_f64(rng.range_f64(2.5, 5.0)),
            current_ledge: None,
            jump_start: (win_x, win_y),
            jump_target: (win_x, win_y),
            jump_target_ledge: None,
            jump_step: 0,
            jump_total_steps: 16,
            fall_vy: 0.0,
            play_mode: PlayMode::None,
            play_target_idx: None,
            play_bubble_text: "",
            play_bubble_ticks: 0,
            chaos_cooldown_until: now,
            dragging: false,
            moved_during_drag: false,
            drag_start_root: (0, 0),
            drag_start_win: (win_x, win_y),
            bgra: vec![0u8; (w as usize) * (h as usize) * 4],
        })
    }

    fn resize_if_needed(&mut self, conn: &impl Connection) {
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
        }
    }

    fn move_to(&mut self, conn: &impl Connection, x: i32, y: i32) {
        if x != self.win_x || y != self.win_y {
            self.win_x = x;
            self.win_y = y;
            let _ = conn.configure_window(self.win, &ConfigureWindowAux::new().x(x).y(y));
        }
    }

    fn wake_up(&mut self, conn: &impl Connection) {
        self.last_activity = Instant::now();
        self.is_sleeping = false;
        self.play_mode = PlayMode::None;
        self.play_target_idx = None;
        self.play_bubble_ticks = 0;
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
                self.resize_if_needed(conn);
            }
        }
    }

    fn trigger_tap(&mut self, conn: &impl Connection, kind: InputKind) {
        self.wake_up(conn);
        self.tap_count += 1;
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
        }
        self.tap_until = Some(Instant::now() + Duration::from_millis(TAP_RESET_MS));
    }

    fn pet(&mut self, conn: &impl Connection) {
        self.wake_up(conn);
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
            floor_y
        };
        self.start_jump_to((tx, ty), self.current_ledge, 10);
    }

    fn start_random_jump(
        &mut self,
        ledges: &[Ledge],
        screen_w: i32,
        floor_y: i32,
        rng: &mut Rng,
    ) -> bool {
        if self.current_ledge.is_none() {
            if ledges.is_empty() {
                return false;
            }
            let idx = (rng.next_u64() as usize) % ledges.len();
            let ledge = ledges[idx];
            let max_tx = ledge.x.max(ledge.x + ledge.w - self.w as i32);
            let tx = rng.range_i32(ledge.x, max_tx);
            let ty = ledge.y - self.h as i32 + 8;
            self.start_jump_to((tx, ty), Some(ledge), 16);
            true
        } else {
            let others: Vec<Ledge> = ledges
                .iter()
                .copied()
                .filter(|l| Some(*l) != self.current_ledge)
                .collect();
            if !others.is_empty() && rng.f64() < 0.5 {
                let idx = (rng.next_u64() as usize) % others.len();
                let ledge = others[idx];
                let max_tx = ledge.x.max(ledge.x + ledge.w - self.w as i32);
                let tx = rng.range_i32(ledge.x, max_tx);
                let ty = ledge.y - self.h as i32 + 8;
                self.start_jump_to((tx, ty), Some(ledge), 16);
            } else {
                let max_tx = (screen_w - self.w as i32).max(0);
                let tx = rng.range_i32(0, max_tx);
                self.start_jump_to((tx, floor_y), None, 16);
            }
            true
        }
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

fn run_app(rx: Receiver<TrayCmd>, mut cfg: CatConfig, startup_cats: Vec<String>) {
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
        if let Some(cat) = CatEntity::spawn(
            &conn,
            screen,
            depth,
            visual,
            cmap,
            cid,
            cfg.scale,
            cfg.always_on_top,
            offset_x,
            &mut rng,
        ) {
            cats.push(cat);
        }
    }
    let _ = conn.flush();

    let mut prev_keymap = [0u8; 32];
    let mut cached_ledges: Vec<Ledge> = Vec::new();
    let mut tick: u64 = 0;

    loop {
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                TrayCmd::PetAll => {
                    for c in &mut cats {
                        c.pet(&conn);
                    }
                }
                TrayCmd::SetCat(id) => {
                    cfg.cat_id = id.clone();
                    if let Some(first) = cats.first_mut() {
                        first.cat_id = id;
                    }
                    save_config(&cfg);
                }
                TrayCmd::AddCat(opt_id) => {
                    if cats.len() < 10 {
                        let cid = opt_id.unwrap_or_else(|| pick_distinct_cat(&cats, &mut rng));
                        let offset_x = ((cats.len() as i32) * 150) % 900;
                        if let Some(cat) = CatEntity::spawn(
                            &conn,
                            screen,
                            depth,
                            visual,
                            cmap,
                            cid,
                            cfg.scale,
                            cfg.always_on_top,
                            offset_x,
                            &mut rng,
                        ) {
                            cats.push(cat);
                        }
                    }
                }
                TrayCmd::RemoveLastCat => {
                    if cats.len() > 1 {
                        if let Some(removed) = cats.pop() {
                            let _ = conn.destroy_window(removed.win);
                            let _ = conn.free_gc(removed.gc);
                        }
                    }
                }
                TrayCmd::SetScale(s) => {
                    cfg.scale = s;
                    for c in &mut cats {
                        c.scale = s;
                        c.resize_if_needed(&conn);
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
                TrayCmd::QuitAll => return,
            }
        }

        // Handle X11 mouse drag & click-to-pet events per cat window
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
                    let screen_h = screen.height_in_pixels as i32;
                    if let Some(c) = cats.iter_mut().find(|c| c.win == br.event && c.dragging) {
                        c.dragging = false;
                        if !c.moved_during_drag {
                            c.pet(&conn);
                        } else if c.idle_roaming {
                            c.current_ledge = None;
                            let floor_y = (screen_h - c.h as i32 - 56).max(0);
                            if c.win_y < floor_y {
                                if cfg.jump_on_windows {
                                    cached_ledges = get_window_ledges();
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

        // Global keyboard/mouse input (evdev if readable, else X11 query_keymap fallback)
        if use_evdev {
            while let Ok(kind) = ev_rx.try_recv() {
                for c in &mut cats {
                    c.trigger_tap(&conn, kind);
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
                        c.trigger_tap(&conn, InputKind::Mouse);
                    }
                }
            }
        }

        if cfg.jump_on_windows && tick % 30 == 0 && cats.iter().any(|c| c.idle_roaming) {
            cached_ledges = get_window_ledges();
        }

        let now = Instant::now();
        let screen_w = screen.width_in_pixels as i32;
        let screen_h = screen.height_in_pixels as i32;

        // Snapshot roaming sibling positions for multi-cat chaos interaction
        let snap: Vec<(usize, i32, i32, bool, bool, Instant)> = cats
            .iter()
            .enumerate()
            .map(|(i, c)| {
                (
                    i,
                    c.win_x,
                    c.win_y,
                    c.idle_roaming && !c.is_sleeping && !c.returning_to_desk && !c.dragging,
                    c.pet_state != PetState::Jump && c.pet_state != PetState::Fall,
                    c.chaos_cooldown_until,
                )
            })
            .collect();

        // Update each cat's state machine
        let mut pending_bounces: Vec<(usize, i32, &'static str, PlayMode, usize)> = Vec::new();
        for i in 0..cats.len() {
            let idle_dur = now.duration_since(cats[i].last_activity);
            let is_happy = cats[i].happy_until.map(|t| now < t).unwrap_or(false);

            if cats[i].play_bubble_ticks > 0 {
                cats[i].play_bubble_ticks -= 1;
            }

            // Transition from Keyboard Cat to Free Roam after 30s idle
            if !cats[i].idle_roaming
                && !is_happy
                && !cats[i].dragging
                && idle_dur >= Duration::from_secs(IDLE_ROAM_TIMEOUT_SEC)
            {
                cats[i].desk_pos = Some((cats[i].win_x, cats[i].win_y));
                cats[i].idle_roaming = true;
                cats[i].is_sleeping = false;
                cats[i].current_ledge = None;
                cats[i].resize_if_needed(&conn);
                cats[i].pet_state = PetState::Walk;
                cats[i].pet_dir = if rng.f64() < 0.5 { -1 } else { 1 };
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
                        cats[i].resize_if_needed(&conn);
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
                    cats[i].resize_if_needed(&conn);
                }
                continue;
            }

            if !cats[i].idle_roaming || cats[i].dragging {
                continue;
            }

            let floor_y = (screen_h - cats[i].h as i32 - 56).max(0);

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
                            if cx >= l.x && cx <= l.x + l.w && cats[i].win_y <= ledge_top && ledge_top <= new_y {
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
                    // Check multi-cat collision for chaos bounce
                    if !cats[i].is_sleeping && now >= cats[i].chaos_cooldown_until {
                        for &(j, ox, oy, o_roam, o_ground, o_cd) in &snap {
                            if j <= i || !o_roam || !o_ground || now < o_cd {
                                continue;
                            }
                            if (ox - cats[i].win_x).abs() < 95 && (oy - cats[i].win_y).abs() < 65 {
                                let dir_i = if cats[i].win_x <= ox { -1 } else { 1 };
                                let bounce = rng.range_i32(80, 140);
                                let words_a = ["RUSUH!", "POUNCE!", "BAP!", "TAG!", "MEOW!"];
                                let words_b = ["WAA!", "KABUR!", "BAP!", "NOPE!", "HISS!"];
                                let wa = words_a[(rng.next_u64() as usize) % words_a.len()];
                                let wb = words_b[(rng.next_u64() as usize) % words_b.len()];
                                pending_bounces.push((i, dir_i * bounce, wa, PlayMode::Chase, j));
                                pending_bounces.push((j, -dir_i * bounce, wb, PlayMode::Flee, i));
                                break;
                            }
                        }
                    }

                    if idle_dur >= Duration::from_secs(IDLE_SLEEP_TIMEOUT_SEC) {
                        if !cats[i].is_sleeping {
                            cats[i].is_sleeping = true;
                            cats[i].play_mode = PlayMode::None;
                            cats[i].play_target_idx = None;
                            cats[i].pet_state = PetState::Sleep;
                        }
                    } else if now >= cats[i].state_until {
                        cats[i].play_mode = PlayMode::None;
                        cats[i].play_target_idx = None;
                        let roaming_others: Vec<usize> = snap
                            .iter()
                            .filter(|&&(j, _, _, o_roam, _, _)| j != i && o_roam)
                            .map(|&(j, _, _, _, _, _)| j)
                            .collect();
                        let roll = rng.f64();

                        if !roaming_others.is_empty() && roll < 0.30 {
                            let target_idx =
                                roaming_others[(rng.next_u64() as usize) % roaming_others.len()];
                            let tx = snap[target_idx].1;
                            cats[i].play_mode = PlayMode::Chase;
                            cats[i].play_target_idx = Some(target_idx);
                            cats[i].pet_state = PetState::Walk;
                            cats[i].pet_dir = if tx >= cats[i].win_x { 1 } else { -1 };
                            cats[i].state_until =
                                now + Duration::from_secs_f64(rng.range_f64(2.8, 4.8));
                            let w = if rng.f64() < 0.5 { "KEJAR!" } else { "TAG!" };
                            cats[i].play_bubble_text = w;
                            cats[i].play_bubble_ticks = 28;
                        } else if cfg.jump_on_windows && roll < 0.55 {
                            cached_ledges = get_window_ledges();
                            if !cats[i].start_random_jump(&cached_ledges, screen_w, floor_y, &mut rng)
                            {
                                cats[i].pet_state = PetState::Walk;
                                cats[i].pet_dir = if rng.f64() < 0.5 { -1 } else { 1 };
                                cats[i].state_until =
                                    now + Duration::from_secs_f64(rng.range_f64(2.0, 4.0));
                            }
                        } else if roll < 0.72 {
                            cats[i].play_mode = PlayMode::Zoomies;
                            cats[i].pet_state = PetState::Walk;
                            cats[i].pet_dir = if rng.f64() < 0.5 { -1 } else { 1 };
                            cats[i].state_until =
                                now + Duration::from_secs_f64(rng.range_f64(2.0, 3.8));
                            let w = if rng.f64() < 0.5 { "ZOOMIES!" } else { "NYOOM!" };
                            cats[i].play_bubble_text = w;
                            cats[i].play_bubble_ticks = 26;
                        } else if roll < 0.85 {
                            let hop_dx =
                                (if rng.f64() < 0.5 { -1 } else { 1 }) * rng.range_i32(60, 120);
                            cats[i].start_mini_hop(hop_dx, screen_w, floor_y);
                            let w = if rng.f64() < 0.5 { "HOP!" } else { "POUNCE!" };
                            cats[i].play_bubble_text = w;
                            cats[i].play_bubble_ticks = 22;
                        } else if roll < 0.93 {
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

                        if let Some(t_idx) = cats[i].play_target_idx {
                            if t_idx < snap.len() && snap[t_idx].3 {
                                let tx = snap[t_idx].1;
                                match cats[i].play_mode {
                                    PlayMode::Chase => {
                                        if tx > cats[i].win_x + 10 {
                                            cats[i].pet_dir = 1;
                                        } else if tx < cats[i].win_x - 10 {
                                            cats[i].pet_dir = -1;
                                        }
                                    }
                                    PlayMode::Flee => {
                                        cats[i].pet_dir = if tx >= cats[i].win_x { -1 } else { 1 };
                                    }
                                    _ => {}
                                }
                            } else {
                                cats[i].play_mode = PlayMode::None;
                                cats[i].play_target_idx = None;
                            }
                        }

                        let step = match cats[i].play_mode {
                            PlayMode::Zoomies | PlayMode::Flee => (cats[i].scale as i32 * 2).max(6),
                            PlayMode::Chase => (cats[i].scale as i32 + 2).max(5),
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
                        let wy = cats[i].win_y;
                        cats[i].move_to(&conn, new_x, wy);
                    }
                }
                _ => {}
            }
        }

        // Apply any multi-cat chaos bounces
        for (idx, dx, word, pmode, target_idx) in pending_bounces {
            if idx < cats.len() {
                let floor_y = (screen_h - cats[idx].h as i32 - 56).max(0);
                cats[idx].start_mini_hop(dx, screen_w, floor_y);
                cats[idx].play_bubble_text = word;
                cats[idx].play_bubble_ticks = 34;
                cats[idx].play_mode = pmode;
                cats[idx].play_target_idx = Some(target_idx);
                let dur = rng.range_f64(3.0, 5.0);
                cats[idx].state_until = now + Duration::from_secs_f64(dur);
                cats[idx].chaos_cooldown_until = now + Duration::from_secs_f64(3.5);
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

            if !c.idle_roaming {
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
                // PET_* sprites face right by default; flip horizontally when moving left
                let flip = c.pet_dir < 0;
                let sprite = match c.pet_state {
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
                        let walk_div = if c.returning_to_desk { 2 } else { 3 };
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
            }

            // Floating heart when petted
            if let Some(until) = c.happy_until {
                if now < until {
                    let rem_ms = until.saturating_duration_since(now).as_millis() as i32;
                    let elapsed_ratio = (HAPPY_DURATION_MS as i32 - rem_ms).max(0) as f64
                        / HAPPY_DURATION_MS as f64;
                    let hy = (OVERLAY_RESERVE_PX as f64 - elapsed_ratio * 20.0).max(2.0) as usize;
                    let hx = (bw / 2).saturating_add(8);
                    let os = s.saturating_sub(1).max(1);
                    blit_grid_bgra(&mut c.bgra, bw, bh, HEART_GRID, &c.cat_id, hx, hy, os, false);
                }
            }

            // Floating zZz when sleeping
            if c.is_sleeping {
                let os = s.saturating_sub(1).max(1);
                let zy = if (tick / 10) % 2 == 0 { 6 } else { 12 };
                let zx = bw.saturating_sub(12 * os + 8);
                blit_grid_bgra(&mut c.bgra, bw, bh, ZZZ_GRID, &c.cat_id, zx, zy, os, false);
            }

            // Tap counter badge while at desk
            if cfg.show_counter && !c.idle_roaming {
                let txt = c.tap_count.to_string();
                draw_badge(
                    &mut c.bgra,
                    bw,
                    bh,
                    6,
                    6,
                    &txt,
                    (43, 33, 30, 210),
                    (242, 140, 56, 255),
                    (255, 251, 245),
                    1,
                );
            }

            // Comic play bubble ("ZOOMIES!", "KEJAR!", "RUSUH!", etc.)
            if c.play_bubble_ticks > 0 && !c.play_bubble_text.is_empty() {
                let tw = badge_width(c.play_bubble_text, 1);
                let bx = ((bw as i32 - tw) / 2).max(2);
                draw_badge(
                    &mut c.bgra,
                    bw,
                    bh,
                    bx,
                    4,
                    c.play_bubble_text,
                    (48, 36, 28, 225),
                    (255, 200, 87, 255),
                    (255, 251, 240),
                    1,
                );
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
           --cat <MODEL>     Cat model ({})\n\
           --cats <M1,M2>    Comma-separated list of cat models (1-10)\n\
           --scale <2-5>     Pixel scale multiplier (default: 4)\n\
           --count <1-10>    Number of cats to launch at startup (default: 1)\n\
           -h, --help        Show this help message",
        env!("CARGO_PKG_VERSION"),
        CAT_MODELS
            .iter()
            .map(|(id, _)| *id)
            .collect::<Vec<_>>()
            .join(", ")
    );
}

fn main() {
    let (mut cfg, cfg_cats, _) = load_config_raw();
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
                        cli_cats = Some(parsed.into_iter().take(10).collect());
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
                        cli_count = Some(n.clamp(1, 10));
                    }
                }
            }
            _ => {}
        }
    }

    let mut rng = Rng::new();
    let startup_cats: Vec<String> = if let Some(list) = cli_cats {
        list
    } else if cli_cat.is_none() && cli_count.is_none() && !cfg_cats.is_empty() {
        cfg_cats.into_iter().take(10).collect()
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
    let tray = CatTray {
        icon: render_tray_icon(&cfg.cat_id),
        cfg: cfg.clone(),
        cat_count: startup_cats.len(),
        tx,
        autostart: is_autostart_enabled(),
    };
    let _tray_handle = tray.spawn();
    run_app(rx, cfg, startup_cats);
}
