//! Pure-Rust Linux evdev global keyboard & mouse listener.
//!
//! Reads `/dev/input/event*` devices when the user has read permission (e.g.
//! via the `input` group). Also emits relative mouse movement (`EV_REL`) for
//! Wayland cursor tracking. Degrades gracefully when permission is denied.

use std::fs::{self, File};
use std::io::Read;
use std::sync::mpsc::Sender;
use std::thread;

#[derive(Clone, Copy, Debug)]
pub enum InputKind {
    Left,
    Right,
    Both,
    Mouse,
    MouseMove(i32, i32),
}

const EV_KEY: u16 = 1;
const EV_REL: u16 = 2;
const REL_X: u16 = 0;
const REL_Y: u16 = 1;

const KEY_ESC: u16 = 1;
const KEY_1: u16 = 2;
const KEY_5: u16 = 6;
const KEY_TAB: u16 = 15;
const KEY_Q: u16 = 16;
const KEY_T: u16 = 20;
const KEY_ENTER: u16 = 28;
const KEY_LEFTCTRL: u16 = 29;
const KEY_A: u16 = 30;
const KEY_G: u16 = 34;
const KEY_GRAVE: u16 = 41;
const KEY_LEFTSHIFT: u16 = 42;
const KEY_Z: u16 = 44;
const KEY_B: u16 = 48;
const KEY_LEFTALT: u16 = 56;
const KEY_SPACE: u16 = 57;
const KEY_CAPSLOCK: u16 = 58;
const KEY_KPENTER: u16 = 96;
const KEY_LEFTMETA: u16 = 125;
const BTN_LEFT: u16 = 0x110;
const BTN_RIGHT: u16 = 0x111;
const BTN_MIDDLE: u16 = 0x112;

fn classify_key(code: u16) -> InputKind {
    if code == KEY_SPACE || code == KEY_ENTER || code == KEY_KPENTER {
        return InputKind::Both;
    }
    if (KEY_1..=KEY_5).contains(&code)
        || (KEY_Q..=KEY_T).contains(&code)
        || (KEY_A..=KEY_G).contains(&code)
        || (KEY_Z..=KEY_B).contains(&code)
        || matches!(
            code,
            KEY_ESC
                | KEY_TAB
                | KEY_LEFTCTRL
                | KEY_GRAVE
                | KEY_LEFTSHIFT
                | KEY_LEFTALT
                | KEY_CAPSLOCK
                | KEY_LEFTMETA
        )
    {
        return InputKind::Left;
    }
    InputKind::Right
}

fn has_key_bit(words: &[u64], bit: u16) -> bool {
    let idx = (bit / 64) as usize;
    let off = bit % 64;
    if idx >= words.len() {
        return false;
    }
    let word = words[words.len() - 1 - idx];
    (word & (1u64 << off)) != 0
}

fn is_keyboard_or_mouse(event_name: &str) -> bool {
    let path = format!("/sys/class/input/{event_name}/device/capabilities/key");
    let Ok(txt) = fs::read_to_string(path) else {
        return false;
    };
    let words: Vec<u64> = txt
        .split_whitespace()
        .filter_map(|w| u64::from_str_radix(w, 16).ok())
        .collect();
    has_key_bit(&words, KEY_A) || has_key_bit(&words, KEY_SPACE) || has_key_bit(&words, BTN_LEFT)
}

/// Spawn background reader threads for all readable keyboard/mouse `/dev/input/event*`
/// devices. Returns `true` if at least one device is being monitored.
pub fn start_evdev_listener(tx: Sender<InputKind>) -> bool {
    let Ok(entries) = fs::read_dir("/dev/input") else {
        return false;
    };

    let mut opened = 0usize;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("event") || !is_keyboard_or_mouse(&name) {
            continue;
        }
        let Ok(mut file) = File::open(entry.path()) else {
            continue;
        };
        opened += 1;
        let tx_clone = tx.clone();
        thread::spawn(move || {
            // 64-bit Linux struct input_event = 24 bytes:
            // [0..16] timeval, [16..18] type, [18..20] code, [20..24] value
            let mut buf = [0u8; 24];
            let mut rel_x = 0i32;
            let mut rel_y = 0i32;
            while file.read_exact(&mut buf).is_ok() {
                let ev_type = u16::from_ne_bytes([buf[16], buf[17]]);
                let code = u16::from_ne_bytes([buf[18], buf[19]]);
                let value = i32::from_ne_bytes([buf[20], buf[21], buf[22], buf[23]]);

                if ev_type == EV_REL {
                    if code == REL_X {
                        rel_x += value;
                    } else if code == REL_Y {
                        rel_y += value;
                    }
                    continue;
                }

                // Flush accumulated relative delta whenever a sync/non-rel event arrives
                if rel_x != 0 || rel_y != 0 {
                    let _ = tx_clone.send(InputKind::MouseMove(rel_x, rel_y));
                    rel_x = 0;
                    rel_y = 0;
                }

                if ev_type != EV_KEY || value != 1 {
                    continue;
                }
                let kind = if code == BTN_LEFT || code == BTN_RIGHT || code == BTN_MIDDLE {
                    InputKind::Mouse
                } else {
                    classify_key(code)
                };
                if tx_clone.send(kind).is_err() {
                    break;
                }
            }
        });
    }

    opened > 0
}
