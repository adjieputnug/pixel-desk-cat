//! Tiny built-in 5x7 pixel bitmap font & pill badge renderer for BGRA buffers,
//! with automatic system-font Unicode fallback (Japanese, Korean, Chinese, etc.)
//! powered by `fontdue`.

use std::collections::HashSet;
use std::fs;
use std::process::Command;
use std::sync::OnceLock;

use fontdue::{Font, FontSettings};

static FALLBACK_FONTS: OnceLock<Vec<Font>> = OnceLock::new();

fn has_non_ascii(text: &str) -> bool {
    text.chars().any(|c| !c.is_ascii())
}

fn load_fallback_fonts() -> &'static [Font] {
    FALLBACK_FONTS.get_or_init(|| {
        let mut paths: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        for pattern in [
            "sans-serif",
            "sans-serif:lang=ja",
            "sans-serif:lang=ko",
            "sans-serif:lang=zh",
            "sans-serif:lang=ar",
            "sans-serif:lang=th",
        ] {
            if let Ok(out) = Command::new("fc-match")
                .args(["-f", "%{file}\n", pattern])
                .output()
            {
                if out.status.success() {
                    let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if !p.is_empty() && seen.insert(p.clone()) {
                        paths.push(p);
                    }
                }
            }
        }

        for extra in [
            "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/google-noto-sans-cjk-fonts/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ] {
            let s = extra.to_string();
            if seen.insert(s.clone()) {
                paths.push(s);
            }
        }

        let mut fonts = Vec::new();
        for p in paths {
            if let Ok(bytes) = fs::read(&p) {
                let settings = FontSettings {
                    collection_index: 0,
                    scale: 16.0,
                    ..FontSettings::default()
                };
                if let Ok(font) = Font::from_bytes(bytes, settings) {
                    fonts.push(font);
                }
            }
        }
        fonts
    })
}

fn find_font_for_char(ch: char) -> Option<&'static Font> {
    let fonts = load_fallback_fonts();
    fonts.iter().find(|f| f.lookup_glyph_index(ch) != 0).or_else(|| fonts.first())
}

fn unicode_px(scale: i32) -> f32 {
    9.5 * scale.max(1) as f32
}

fn unicode_line_width(line: &str, px: f32) -> i32 {
    let mut w: f32 = 0.0;
    for ch in line.chars() {
        if let Some(font) = find_font_for_char(ch) {
            let metrics = font.metrics(ch, px);
            w += metrics.advance_width;
        } else {
            w += px * 0.55;
        }
    }
    w.ceil() as i32
}

#[inline]
fn blend_px(buf: &mut [u8], bw: usize, bh: usize, x: i32, y: i32, fg: (u8, u8, u8), cov: u8) {
    if cov == 0 || x < 0 || y < 0 {
        return;
    }
    let (ux, uy) = (x as usize, y as usize);
    if ux >= bw || uy >= bh {
        return;
    }
    let idx = (uy * bw + ux) * 4;
    let alpha = cov as u32;
    let inv = 255 - alpha;
    // Premultiplied BGRA blend
    let dst_b = buf[idx] as u32;
    let dst_g = buf[idx + 1] as u32;
    let dst_r = buf[idx + 2] as u32;
    let dst_a = buf[idx + 3] as u32;

    buf[idx] = ((fg.2 as u32 * alpha + dst_b * inv) / 255) as u8;
    buf[idx + 1] = ((fg.1 as u32 * alpha + dst_g * inv) / 255) as u8;
    buf[idx + 2] = ((fg.0 as u32 * alpha + dst_r * inv) / 255) as u8;
    buf[idx + 3] = (alpha + (dst_a * inv) / 255).min(255) as u8;
}

fn draw_unicode_line(
    buf: &mut [u8],
    bw: usize,
    bh: usize,
    start_x: i32,
    baseline_y: i32,
    line: &str,
    fg: (u8, u8, u8),
    px: f32,
) {
    let mut pen_x = start_x as f32;
    for ch in line.chars() {
        let Some(font) = find_font_for_char(ch) else {
            pen_x += px * 0.55;
            continue;
        };
        let (metrics, bitmap) = font.rasterize(ch, px);
        let gx = pen_x.round() as i32 + metrics.xmin;
        let gy = baseline_y - metrics.ymin - metrics.height as i32;
        for row in 0..metrics.height {
            for col in 0..metrics.width {
                let cov = bitmap[row * metrics.width + col];
                if cov > 0 {
                    blend_px(buf, bw, bh, gx + col as i32, gy + row as i32, fg, cov);
                }
            }
        }
        pen_x += metrics.advance_width;
    }
}

fn glyph(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100],
        '?' => [0b01110, 0b10001, 0b00001, 0b00110, 0b00100, 0b00000, 0b00100],
        ':' => [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100],
        ',' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000],
        '\'' => [0b00100, 0b00100, 0b01000, 0b00000, 0b00000, 0b00000, 0b00000],
        '(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        ')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        '[' => [0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110],
        ']' => [0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        '&' => [0b01100, 0b10010, 0b10100, 0b01000, 0b10101, 0b10010, 0b01101],
        '+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
        '_' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111],
        '|' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        _ => [0; 7],
    }
}

#[inline]
fn put_px(buf: &mut [u8], bw: usize, bh: usize, x: i32, y: i32, rgba: (u8, u8, u8, u8)) {
    if x < 0 || y < 0 {
        return;
    }
    let (ux, uy) = (x as usize, y as usize);
    if ux >= bw || uy >= bh {
        return;
    }
    let idx = (uy * bw + ux) * 4;
    // Premultiplied alpha for ARGB32 X11 compositing
    let a = rgba.3 as u16;
    buf[idx] = ((rgba.2 as u16 * a) / 255) as u8;
    buf[idx + 1] = ((rgba.1 as u16 * a) / 255) as u8;
    buf[idx + 2] = ((rgba.0 as u16 * a) / 255) as u8;
    buf[idx + 3] = rgba.3;
}

/// Draw a compact rounded-corner pill badge with crisp pixel text.
pub fn draw_badge(
    buf: &mut [u8],
    bw: usize,
    bh: usize,
    x: i32,
    y: i32,
    text: &str,
    bg: (u8, u8, u8, u8),
    border: (u8, u8, u8, u8),
    fg: (u8, u8, u8),
    scale: i32,
) {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return;
    }
    let s = scale.max(1);
    if has_non_ascii(text) {
        draw_wrapped_badge(buf, bw, bh, x, y, &[text.to_string()], bg, border, fg, s);
        return;
    }
    let text_w = (chars.len() as i32 * 6 - 1) * s;
    let text_h = 7 * s;
    let pad_x = 5 * s;
    let pad_y = 3 * s;
    let w = text_w + pad_x * 2;
    let h = text_h + pad_y * 2;

    for dy in 0..h {
        for dx in 0..w {
            let corner = (dx == 0 || dx == w - 1) && (dy == 0 || dy == h - 1);
            if corner {
                continue;
            }
            let is_border = dx == 0 || dx == w - 1 || dy == 0 || dy == h - 1;
            let color = if is_border { border } else { bg };
            put_px(buf, bw, bh, x + dx, y + dy, color);
        }
    }

    let mut cx = x + pad_x;
    let cy = y + pad_y;
    for ch in chars {
        let g = glyph(ch);
        for (row_idx, &bits) in g.iter().enumerate() {
            for col in 0..5 {
                if (bits & (1 << (4 - col))) != 0 {
                    for sy in 0..s {
                        for sx in 0..s {
                            put_px(
                                buf,
                                bw,
                                bh,
                                cx + col * s + sx,
                                cy + (row_idx as i32) * s + sy,
                                (fg.0, fg.1, fg.2, 255),
                            );
                        }
                    }
                }
            }
        }
        cx += 6 * s;
    }
}

pub fn badge_width(text: &str, scale: i32) -> i32 {
    if text.is_empty() {
        return 0;
    }
    let s = scale.max(1);
    if has_non_ascii(text) {
        let px = unicode_px(s);
        return unicode_line_width(text, px) + 8 * s;
    }
    let len = text.chars().count() as i32;
    (len * 6 - 1) * s + 10 * s
}

/// Word/character-wrap `text` using actual rendered pixel width so Unicode/CJK
/// text (Japanese, Korean, Chinese, etc.) never clips in narrow roam windows.
pub fn wrap_text_for_width(
    text: &str,
    max_badge_px: i32,
    max_lines: usize,
    scale: i32,
) -> Vec<String> {
    if max_lines == 0 || max_badge_px <= 0 {
        return Vec::new();
    }
    let s = scale.max(1);
    if !has_non_ascii(text) {
        let max_chars = ((max_badge_px - 10 * s) / (6 * s)).max(4) as usize;
        return wrap_text(text, max_chars, max_lines);
    }

    let px = unicode_px(s);
    let max_content_px = (max_badge_px - 8 * s).max(16);
    let cap_lines = max_lines.min(4);

    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut overflow = false;

    let push_token = |tok: &str,
                      lines: &mut Vec<String>,
                      current: &mut String,
                      overflow: &mut bool| {
        if *overflow {
            return;
        }
        let candidate = if current.is_empty() {
            tok.to_string()
        } else {
            format!("{current} {tok}")
        };
        if unicode_line_width(&candidate, px) <= max_content_px {
            *current = candidate;
            return;
        }
        if !current.is_empty() {
            lines.push(std::mem::take(current));
            if lines.len() >= cap_lines {
                *overflow = true;
                return;
            }
        }
        // Place token, splitting character-by-character if wider than one line
        let mut chunk = String::new();
        for ch in tok.chars() {
            chunk.push(ch);
            if unicode_line_width(&chunk, px) > max_content_px {
                if chunk.chars().count() > 1 {
                    chunk.pop();
                    lines.push(std::mem::take(&mut chunk));
                    if lines.len() >= cap_lines {
                        *overflow = true;
                        return;
                    }
                    chunk.push(ch);
                } else {
                    lines.push(std::mem::take(&mut chunk));
                    if lines.len() >= cap_lines {
                        *overflow = true;
                        return;
                    }
                }
            }
        }
        *current = chunk;
    };

    for word in text.split_whitespace() {
        push_token(word, &mut lines, &mut current, &mut overflow);
        if overflow {
            break;
        }
    }

    if !current.is_empty() && lines.len() < cap_lines {
        lines.push(current);
    }

    if overflow {
        if let Some(last) = lines.last_mut() {
            while !last.is_empty()
                && unicode_line_width(&format!("{last}..."), px) > max_content_px
            {
                last.pop();
            }
            while last.ends_with(' ') {
                last.pop();
            }
            last.push_str("...");
        }
    }

    lines
}

/// Word-wrap `text` into at most `max_lines` lines of `max_chars` each,
/// adding `...` if truncated.
pub fn wrap_text(text: &str, max_chars: usize, max_lines: usize) -> Vec<String> {
    if max_chars == 0 || max_lines == 0 {
        return Vec::new();
    }

    let mut tokens: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        let count = word.chars().count();
        if count <= max_chars {
            tokens.push(word.to_string());
        } else {
            let mut chunk = String::new();
            for ch in word.chars() {
                chunk.push(ch);
                if chunk.chars().count() == max_chars {
                    tokens.push(std::mem::take(&mut chunk));
                }
            }
            if !chunk.is_empty() {
                tokens.push(chunk);
            }
        }
    }

    if tokens.is_empty() {
        return Vec::new();
    }

    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut overflow = false;

    for tok in tokens {
        let tok_len = tok.chars().count();
        if current.is_empty() {
            current = tok;
        } else {
            let cur_len = current.chars().count();
            if cur_len + 1 + tok_len <= max_chars {
                current.push(' ');
                current.push_str(&tok);
            } else {
                lines.push(current);
                if lines.len() == max_lines {
                    overflow = true;
                    current = String::new();
                    break;
                }
                current = tok;
            }
        }
    }

    if !current.is_empty() && lines.len() < max_lines {
        lines.push(current);
    }

    if overflow {
        if let Some(last) = lines.last_mut() {
            if max_chars >= 4 {
                let keep = last.chars().count().min(max_chars - 3);
                let mut truncated: String = last.chars().take(keep).collect();
                while truncated.ends_with(' ') {
                    truncated.pop();
                }
                truncated.push_str("...");
                *last = truncated;
            } else {
                *last = ".".repeat(max_chars);
            }
        }
    }

    lines
}

pub fn wrapped_badge_width(lines: &[String], scale: i32) -> i32 {
    let s = scale.max(1);
    if lines.iter().any(|l| has_non_ascii(l)) {
        let px = unicode_px(s);
        let max_w = lines
            .iter()
            .map(|l| unicode_line_width(l, px))
            .max()
            .unwrap_or(0);
        if max_w == 0 {
            return 0;
        }
        return max_w + 8 * s;
    }
    let max_len = lines
        .iter()
        .map(|l| l.chars().count() as i32)
        .max()
        .unwrap_or(0);
    if max_len == 0 {
        return 0;
    }
    (max_len * 6 - 1) * s + 10 * s
}

pub fn wrapped_badge_height(lines: &[String], scale: i32) -> i32 {
    if lines.is_empty() {
        return 0;
    }
    let s = scale.max(1);
    let line_count = lines.len() as i32;
    if lines.iter().any(|l| has_non_ascii(l)) {
        let pad_y = 2 * s;
        let line_h = 11 * s;
        let line_gap = 1 * s;
        return line_count * line_h + (line_count - 1) * line_gap + pad_y * 2;
    }
    let pad_y = 3 * s;
    let line_gap = 2 * s;
    line_count * 7 * s + (line_count - 1) * line_gap + pad_y * 2
}

/// Draw a compact multi-line rounded-corner pill badge with centered pixel text.
pub fn draw_wrapped_badge(
    buf: &mut [u8],
    bw: usize,
    bh: usize,
    x: i32,
    y: i32,
    lines: &[String],
    bg: (u8, u8, u8, u8),
    border: (u8, u8, u8, u8),
    fg: (u8, u8, u8),
    scale: i32,
) {
    if lines.is_empty() {
        return;
    }
    let s = scale.max(1);
    let w = wrapped_badge_width(lines, s);
    let h = wrapped_badge_height(lines, s);
    if w == 0 || h == 0 {
        return;
    }

    for dy in 0..h {
        for dx in 0..w {
            let corner = (dx == 0 || dx == w - 1) && (dy == 0 || dy == h - 1);
            if corner {
                continue;
            }
            let is_border = dx == 0 || dx == w - 1 || dy == 0 || dy == h - 1;
            let color = if is_border { border } else { bg };
            put_px(buf, bw, bh, x + dx, y + dy, color);
        }
    }

    if lines.iter().any(|l| has_non_ascii(l)) {
        let pad_y = 2 * s;
        let line_gap = 1 * s;
        let px = unicode_px(s);
        let line_h = 11 * s;
        let baseline_offset = 9 * s;
        let mut cy = y + pad_y;
        for line in lines {
            let line_w = unicode_line_width(line, px);
            let start_x = x + (w - line_w) / 2;
            draw_unicode_line(buf, bw, bh, start_x, cy + baseline_offset, line, fg, px);
            cy += line_h + line_gap;
        }
        return;
    }
    let pad_y = 3 * s;
    let line_gap = 2 * s;
    let mut cy = y + pad_y;
    for line in lines {
        let chars: Vec<char> = line.chars().collect();
        let line_w = if chars.is_empty() {
            0
        } else {
            (chars.len() as i32 * 6 - 1) * s
        };
        let mut cx = x + (w - line_w) / 2;
        for ch in chars {
            let g = glyph(ch);
            for (row_idx, &bits) in g.iter().enumerate() {
                for col in 0..5 {
                    if (bits & (1 << (4 - col))) != 0 {
                        for sy in 0..s {
                            for sx in 0..s {
                                put_px(
                                    buf,
                                    bw,
                                    bh,
                                    cx + col * s + sx,
                                    cy + (row_idx as i32) * s + sy,
                                    (fg.0, fg.1, fg.2, 255),
                                );
                            }
                        }
                    }
                }
            }
            cx += 6 * s;
        }
        cy += 7 * s + line_gap;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_long_title_with_ellipsis() {
        let lines = wrap_text(
            "Listening Chic - I Want Your Love (Shane D Special Edit - Tony Mendes Video Re-Edit) Extended",
            19,
            5,
        );
        assert_eq!(lines.len(), 5);
        assert!(lines.iter().all(|l| l.chars().count() <= 19));
        assert!(lines[4].ends_with("..."));
    }

    #[test]
    fn wraps_single_long_token() {
        let lines = wrap_text("Supercalifragilistic", 8, 3);
        assert_eq!(lines, vec!["Supercal", "ifragili", "stic"]);
    }

    #[test]
    fn renders_japanese_unicode_badge() {
        let lines = vec!["Listening 夜に駆ける - YOASOBI".to_string()];
        let bw = 300usize;
        let bh = 40usize;
        let mut buf = vec![0u8; bw * bh * 4];
        draw_wrapped_badge(
            &mut buf,
            bw,
            bh,
            4,
            4,
            &lines,
            (48, 36, 28, 225),
            (255, 133, 161, 255),
            (255, 251, 240),
            1,
        );
        // Verify bright foreground pixels were rendered for Japanese glyphs
        let bright_pixels = buf
            .chunks_exact(4)
            .filter(|px| px[2] > 160 && px[1] > 160 && px[0] > 160)
            .count();
        assert!(bright_pixels > 50, "expected rendered glyph pixels, got {bright_pixels}");
    }

    #[test]
    fn wraps_japanese_to_fit_narrow_pet_window() {
        let lines = wrap_text_for_width("Listening 君の前なら (With You)", 92, 5, 1);
        assert!(!lines.is_empty());
        assert!(
            wrapped_badge_width(&lines, 1) <= 92,
            "width too wide: {} for {:?}",
            wrapped_badge_width(&lines, 1),
            lines
        );
        assert!(
            wrapped_badge_height(&lines, 1) <= 54,
            "height too tall: {} for {:?}",
            wrapped_badge_height(&lines, 1),
            lines
        );
    }
}
