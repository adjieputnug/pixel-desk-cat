//! Pixel Desk Cat (Rust)
//! Ultra-lightweight transparent X11 desktop pet & keyboard cat using x11rb + ksni.

mod sprites_data;

use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use ksni::blocking::TrayMethods;
use ksni::{Icon, MenuItem, ToolTip};
use serde::{Deserialize, Serialize};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use x11rb::wrapper::ConnectionExt as _;

use sprites_data::*;

#[derive(Serialize, Deserialize, Clone)]
struct CatConfig {
    #[serde(default = "default_cat")]
    cat_id: String,
    #[serde(default = "default_mode")]
    mode: String,
    #[serde(default = "default_scale")]
    scale: u16,
    #[serde(default = "default_true")]
    always_on_top: bool,
}

fn default_cat() -> String { DEFAULT_CAT_ID.into() }
fn default_mode() -> String { "keyboard".into() }
fn default_scale() -> u16 { 2 }
fn default_true() -> bool { true }

impl Default for CatConfig {
    fn default() -> Self {
        Self {
            cat_id: default_cat(),
            mode: default_mode(),
            scale: default_scale(),
            always_on_top: true,
        }
    }
}

fn config_path() -> PathBuf {
    let home = env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".config/pixel-desk-cat/config.json")
}

fn load_config() -> CatConfig {
    let Ok(txt) = fs::read_to_string(config_path()) else {
        return CatConfig::default();
    };
    let mut cfg: CatConfig = serde_json::from_str(&txt).unwrap_or_default();
    if !CAT_MODELS.iter().any(|(id, _)| *id == cfg.cat_id) {
        cfg.cat_id = DEFAULT_CAT_ID.into();
    }
    if cfg.mode != "keyboard" && cfg.mode != "pet" {
        cfg.mode = "keyboard".into();
    }
    cfg.scale = cfg.scale.clamp(2, 5);
    cfg
}

fn save_config(cfg: &CatConfig) {
    let path = config_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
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
    BASE_PALETTE.iter().find(|(k, _)| *k == ch).map(|(_, hex)| parse_hex(hex))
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
                if y >= buf_h { continue; }
                for sx in 0..scale {
                    let x = ox + px_x * scale + sx;
                    if x >= buf_w { continue; }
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
            let Some((r, g, b)) = lookup_color(cat_id, ch) else { continue; };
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
    Icon { width: w as i32, height: h as i32, data }
}

enum TrayCmd {
    SetCat(String),
    SetMode(String),
    SetScale(u16),
    Pet,
    Quit,
}

struct CatTray {
    cfg: CatConfig,
    tx: Sender<TrayCmd>,
    icon: Icon,
}

impl ksni::Tray for CatTray {
    fn id(&self) -> String { "pixel-desk-cat".into() }
    fn title(&self) -> String { "Pixel Desk Cat".into() }
    fn icon_pixmap(&self) -> Vec<Icon> { vec![self.icon.clone()] }
    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: "Pixel Desk Cat".into(),
            description: format!("Model: {} | Mode: {} | Scale: {}x", self.cfg.cat_id, self.cfg.mode, self.cfg.scale),
            ..Default::default()
        }
    }
    fn menu(&self) -> Vec<MenuItem<Self>> {
        use ksni::menu::*;
        let mut cat_items: Vec<MenuItem<Self>> = Vec::new();
        for &(cid, label) in CAT_MODELS {
            let cid_owned = cid.to_string();
            let checked = self.cfg.cat_id == cid;
            cat_items.push(CheckmarkItem {
                label: label.into(),
                checked,
                activate: Box::new(move |this: &mut Self, _| {
                    this.cfg.cat_id = cid_owned.clone();
                    this.icon = render_tray_icon(&this.cfg.cat_id);
                    let _ = this.tx.send(TrayCmd::SetCat(cid_owned.clone()));
                }),
                ..Default::default()
            }.into());
        }

        let scale_items: Vec<MenuItem<Self>> = [2u16, 3, 4, 5].into_iter().map(|s| {
            CheckmarkItem {
                label: format!("{}x", s),
                checked: self.cfg.scale == s,
                activate: Box::new(move |this: &mut Self, _| {
                    this.cfg.scale = s;
                    let _ = this.tx.send(TrayCmd::SetScale(s));
                }),
                ..Default::default()
            }.into()
        }).collect();

        vec![
            StandardItem {
                label: "Pet Cat".into(),
                activate: Box::new(|this: &mut Self, _| {
                    let _ = this.tx.send(TrayCmd::Pet);
                }),
                ..Default::default()
            }.into(),
            MenuItem::Separator,
            Submenu { label: "Cat Model".into(), submenu: cat_items, ..Default::default() }.into(),
            CheckmarkItem {
                label: "Mode: Keyboard Cat".into(),
                checked: self.cfg.mode == "keyboard",
                activate: Box::new(|this: &mut Self, _| {
                    this.cfg.mode = "keyboard".into();
                    let _ = this.tx.send(TrayCmd::SetMode("keyboard".into()));
                }),
                ..Default::default()
            }.into(),
            CheckmarkItem {
                label: "Mode: Desktop Pet".into(),
                checked: self.cfg.mode == "pet",
                activate: Box::new(|this: &mut Self, _| {
                    this.cfg.mode = "pet".into();
                    let _ = this.tx.send(TrayCmd::SetMode("pet".into()));
                }),
                ..Default::default()
            }.into(),
            Submenu { label: "Pixel Scale".into(), submenu: scale_items, ..Default::default() }.into(),
            MenuItem::Separator,
            StandardItem {
                label: "Quit".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|this: &mut Self, _| {
                    let _ = this.tx.send(TrayCmd::Quit);
                }),
                ..Default::default()
            }.into(),
        ]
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

fn win_dims(cfg: &CatConfig) -> (u16, u16) {
    let s = cfg.scale as u16;
    if cfg.mode == "keyboard" {
        (40 * s, 32 * s)
    } else {
        (32 * s, 32 * s)
    }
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
        for name in [b"_NET_WM_STATE_SKIP_TASKBAR".as_slice(), b"_NET_WM_STATE_SKIP_PAGER", b"_NET_WM_STATE_STICKY"] {
            if let Some(a) = atom(name) { states.push(a); }
        }
        if always_on_top {
            if let Some(a) = atom(b"_NET_WM_STATE_ABOVE") { states.push(a); }
        }
        let _ = conn.change_property32(PropMode::REPLACE, win, net_state, AtomEnum::ATOM, &states);
    }
}

fn run_app(rx: Receiver<TrayCmd>, mut cfg: CatConfig) {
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

    let (mut w, mut h) = win_dims(&cfg);
    let mut win_x = (screen.width_in_pixels as i32 - w as i32 - 36).max(0);
    let mut win_y = (screen.height_in_pixels as i32 - h as i32 - 64).max(0);

    let win = conn.generate_id().unwrap();
    let values = CreateWindowAux::new()
        .background_pixel(0)
        .border_pixel(0)
        .colormap(cmap)
        .event_mask(EventMask::EXPOSURE | EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION);

    let _ = conn.create_window(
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
    );

    set_window_hints(&conn, win, cfg.always_on_top);
    let _ = conn.map_window(win);
    let gc = conn.generate_id().unwrap();
    let _ = conn.create_gc(gc, win, &CreateGCAux::new());
    let _ = conn.flush();

    let mut prev_keymap = [0u8; 32];
    let mut last_activity = Instant::now();
    let mut happy_until: Option<Instant> = None;
    let mut tap_until: Option<Instant> = None;
    let mut tap_side: u8 = 0; // 0=left, 1=right, 2=both
    let mut walk_dir: i32 = -1;
    let mut pet_walking = false;
    let mut next_walk_toggle = Instant::now() + Duration::from_secs(6);
    let mut tick: u64 = 0;
    let mut dragging = false;
    let mut moved_during_drag = false;
    let mut drag_start_root = (0i32, 0i32);
    let mut drag_start_win = (0i32, 0i32);
    let mut bgra = vec![0u8; (w as usize) * (h as usize) * 4];

    loop {
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                TrayCmd::SetCat(id) => { cfg.cat_id = id; save_config(&cfg); }
                TrayCmd::SetMode(m) => {
                    cfg.mode = m;
                    save_config(&cfg);
                    let (nw, nh) = win_dims(&cfg);
                    w = nw; h = nh;
                    let _ = conn.configure_window(win, &ConfigureWindowAux::new().width(w as u32).height(h as u32));
                }
                TrayCmd::SetScale(s) => {
                    cfg.scale = s;
                    save_config(&cfg);
                    let (nw, nh) = win_dims(&cfg);
                    w = nw; h = nh;
                    let _ = conn.configure_window(win, &ConfigureWindowAux::new().width(w as u32).height(h as u32));
                }
                TrayCmd::Pet => {
                    last_activity = Instant::now();
                    happy_until = Some(Instant::now() + Duration::from_secs(2));
                }
                TrayCmd::Quit => return,
            }
        }

        while let Ok(Some(ev)) = conn.poll_for_event() {
            match ev {
                Event::ButtonPress(bp) if bp.detail == 1 => {
                    dragging = true;
                    moved_during_drag = false;
                    drag_start_root = (bp.root_x as i32, bp.root_y as i32);
                    drag_start_win = (win_x, win_y);
                }
                Event::MotionNotify(mn) if dragging => {
                    let dx = mn.root_x as i32 - drag_start_root.0;
                    let dy = mn.root_y as i32 - drag_start_root.1;
                    if dx.abs() > 3 || dy.abs() > 3 {
                        moved_during_drag = true;
                        win_x = drag_start_win.0 + dx;
                        win_y = drag_start_win.1 + dy;
                        let _ = conn.configure_window(win, &ConfigureWindowAux::new().x(win_x).y(win_y));
                    }
                }
                Event::ButtonRelease(br) if br.detail == 1 => {
                    if dragging && !moved_during_drag {
                        last_activity = Instant::now();
                        happy_until = Some(Instant::now() + Duration::from_secs(2));
                    }
                    dragging = false;
                }
                _ => {}
            }
        }

        // Poll X11 keymap to detect global typing without needing evdev/root permissions
        if cfg.mode == "keyboard" {
            if let Ok(cookie) = conn.query_keymap() {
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
                        last_activity = Instant::now();
                        tap_until = Some(Instant::now() + Duration::from_millis(140));
                        tap_side = (tick % 3) as u8;
                    }
                }
            }
        } else if !dragging {
            if Instant::now() >= next_walk_toggle {
                pet_walking = !pet_walking;
                if pet_walking && tick % 5 == 0 { walk_dir = -walk_dir; }
                next_walk_toggle = Instant::now() + Duration::from_secs(if pet_walking { 4 } else { 7 });
            }
            if pet_walking && happy_until.map(|t| Instant::now() >= t).unwrap_or(true) {
                win_x += walk_dir * 2;
                let max_x = (screen.width_in_pixels as i32 - w as i32 - 8).max(0);
                if win_x <= 8 { win_x = 8; walk_dir = 1; }
                else if win_x >= max_x { win_x = max_x; walk_dir = -1; }
                let _ = conn.configure_window(win, &ConfigureWindowAux::new().x(win_x));
            }
        }

        let now = Instant::now();
        let is_happy = happy_until.map(|t| now < t).unwrap_or(false);
        let is_sleep = !is_happy && now.duration_since(last_activity) > Duration::from_secs(30);
        let is_tapping = tap_until.map(|t| now < t).unwrap_or(false);
        let s = cfg.scale as usize;
        let bw = w as usize;
        let bh = h as usize;
        let need = bw * bh * 4;
        if bgra.len() != need { bgra.resize(need, 0); }
        bgra.fill(0);

        if cfg.mode == "keyboard" {
            let head = if is_happy { KB_HEAD_HAPPY }
                       else if is_sleep { KB_HEAD_SLEEP }
                       else if (tick % 40) == 0 { KB_HEAD_BLINK }
                       else { KB_HEAD_OPEN };
            let body = if is_sleep { KB_BODY_SLEEP_2 }
                       else if is_tapping {
                           match tap_side {
                               0 => KB_BODY_TAP_LEFT,
                               1 => KB_BODY_TAP_RIGHT,
                               _ => KB_BODY_TAP_BOTH,
                           }
                       } else { KB_BODY_IDLE };
            blit_grid_bgra(&mut bgra, bw, bh, head, &cfg.cat_id, 0, 0, s, false);
            blit_grid_bgra(&mut bgra, bw, bh, body, &cfg.cat_id, 0, 18 * s, s, false);
            if is_happy {
                blit_grid_bgra(&mut bgra, bw, bh, HEART_GRID, &cfg.cat_id, 29 * s, s, s, false);
            } else if is_sleep && (tick / 8) % 2 == 0 {
                blit_grid_bgra(&mut bgra, bw, bh, ZZZ_GRID, &cfg.cat_id, 27 * s, 0, s, false);
            }
        } else {
            let flip = walk_dir > 0;
            let sprite = if is_happy { PET_HAPPY }
                         else if is_sleep { if (tick / 10) % 2 == 0 { PET_SLEEP_1 } else { PET_SLEEP_2 } }
                         else if pet_walking { if (tick / 3) % 2 == 0 { PET_WALK_1 } else { PET_WALK_2 } }
                         else { if (tick / 16) % 2 == 0 { PET_SIT_1 } else { PET_SIT_2 } };
            blit_grid_bgra(&mut bgra, bw, bh, sprite, &cfg.cat_id, 0, 0, s, flip);
            if is_happy {
                blit_grid_bgra(&mut bgra, bw, bh, HEART_GRID, &cfg.cat_id, 21 * s, s, s, false);
            } else if is_sleep && (tick / 8) % 2 == 0 {
                blit_grid_bgra(&mut bgra, bw, bh, ZZZ_GRID, &cfg.cat_id, 19 * s, 0, s, false);
            }
        }

        let _ = conn.put_image(ImageFormat::Z_PIXMAP, win, gc, w, h, 0, 0, 0, depth, &bgra);
        let _ = conn.flush();

        tick = tick.wrapping_add(1);
        thread::sleep(Duration::from_millis(65));
    }
}

fn main() {
    let cfg = load_config();
    let (tx, rx) = mpsc::channel();
    let tray = CatTray {
        icon: render_tray_icon(&cfg.cat_id),
        cfg: cfg.clone(),
        tx,
    };
    let _tray_handle = tray.spawn();
    run_app(rx, cfg);
}
