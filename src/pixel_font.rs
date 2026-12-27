//! Tiny built-in 5x7 pixel bitmap font & pill badge renderer for BGRA buffers.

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
    let len = text.chars().count() as i32;
    if len == 0 {
        return 0;
    }
    let s = scale.max(1);
    (len * 6 - 1) * s + 10 * s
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
    let max_len = lines
        .iter()
        .map(|l| l.chars().count() as i32)
        .max()
        .unwrap_or(0);
    if max_len == 0 {
        return 0;
    }
    let s = scale.max(1);
    (max_len * 6 - 1) * s + 10 * s
}

pub fn wrapped_badge_height(lines: &[String], scale: i32) -> i32 {
    if lines.is_empty() {
        return 0;
    }
    let s = scale.max(1);
    let line_count = lines.len() as i32;
    let line_gap = 2 * s;
    let pad_y = 3 * s;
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
}
