//! The game's own typeface: chamfered strokes on a 4x6 grid, baked into two
//! smooth atlases (one for small text, one for headlines). The same strokes
//! are the outline of the 3D title logo.

use macroquad::prelude::*;
use std::cell::RefCell;

/// Strokes as "xy" point pairs, one polyline per word.
fn strokes(c: char) -> &'static str {
    match c.to_ascii_uppercase() {
        'A' => "060110304146 0343",
        'B' => "00063645443303 3342413000",
        'C' => "4130100105163645",
        'D' => "00063645413000",
        'E' => "40000646 0333",
        'F' => "400006 0333",
        'G' => "41301001051636454323",
        'H' => "0006 4046 0343",
        'I' => "2026",
        'J' => "404536160504",
        'K' => "0006 400346",
        'L' => "000646",
        'M' => "0600234046",
        'N' => "06004640",
        'O' => "100105163645413010",
        'P' => "06003041423303",
        'Q' => "100105163645413010 2446",
        'R' => "06003041423303 2346",
        'S' => "413010010213334445361605",
        'T' => "0040 2026",
        'U' => "000516364540",
        'V' => "0003264340",
        'W' => "0006234640",
        'X' => "0046 4006",
        'Y' => "002340 2326",
        'Z' => "00400646",
        '0' => "100105163645413010 1531",
        '1' => "112026 1636",
        '2' => "0110304142050646",
        '3' => "0110304142334445361605 1333",
        '4' => "36300444",
        '5' => "400002324345361605",
        '6' => "413010010516364544331304",
        '7' => "0040412426",
        '8' => "100102133342413010 130405163645443313",
        '9' => "4313020110304145361605",
        '.' => "2626",
        ',' => "2516",
        ':' => "2222 2525",
        '-' => "0343",
        '+' => "0343 2125",
        '/' => "0640",
        '!' => "2024 2626",
        '?' => "01103041422324 2626",
        '%' => "0640 0111 3545",
        '(' => "30212536",
        ')' => "10212516",
        '[' => "30101636",
        ']' => "10303616",
        '<' => "400346",
        '>' => "004306",
        '\'' => "2021",
        '"' => "1011 3031",
        '=' => "0242 0444",
        '_' => "0646",
        '*' => "1135 3115 0343",
        '&' => "460211202231130405162644",
        '#' => "1016 3036 0242 0444",
        '|' => "2026",
        '·' => "2323",
        _ => "",
    }
}

const CHARS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.,:-+/!?%()[]<>'\"=_*&#|·";

/// Distance in grid units from `p` to the centre line of a glyph.
pub fn dist(c: char, p: Vec2) -> f32 {
    let mut best = 99.0f32;
    for s in strokes(c).split(' ') {
        let b = s.as_bytes();
        if b.len() < 4 {
            continue;
        }
        let pt = |i: usize| vec2((b[i * 2] - b'0') as f32, (b[i * 2 + 1] - b'0') as f32);
        for i in 0..b.len() / 2 - 1 {
            let (a, q) = (pt(i), pt(i + 1));
            let ab = q - a;
            let t = if ab.length_squared() > 0.0 { ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
            best = best.min(p.distance(a + ab * t));
        }
    }
    best
}

const COLS: usize = 8;
const CW: f32 = 6.0; // cell size in grid units (one unit of margin all round)
const CH: f32 = 8.0;

struct Atlas {
    small: Texture2D,
    big: Texture2D,
}

thread_local! {
    static ATLAS: RefCell<Option<Atlas>> = const { RefCell::new(None) };
}

fn bake(px: usize, r: f32) -> Texture2D {
    let n = CHARS.chars().count();
    let (cw, ch) = (CW as usize * px, CH as usize * px);
    let (w, h) = (cw * COLS, ch * n.div_ceil(COLS));
    let mut img = Image::gen_image_color(w as u16, h as u16, Color::new(1.0, 1.0, 1.0, 0.0));
    for (i, c) in CHARS.chars().enumerate() {
        let (ox, oy) = ((i % COLS) * cw, (i / COLS) * ch);
        for y in 0..ch {
            for x in 0..cw {
                let p = vec2((x as f32 + 0.5) / px as f32 - 1.0, (y as f32 + 0.5) / px as f32 - 1.0);
                let a = ((r - dist(c, p)) * px as f32 + 0.5).clamp(0.0, 1.0);
                if a > 0.0 {
                    img.set_pixel((ox + x) as u32, (oy + y) as u32, Color::new(1.0, 1.0, 1.0, a));
                }
            }
        }
    }
    let t = Texture2D::from_image(&img);
    t.set_filter(FilterMode::Linear);
    t
}

/// Call once the window exists; text drawn before that is skipped.
pub fn init() {
    let a = Atlas { small: bake(7, 0.42), big: bake(18, 0.46) };
    ATLAS.with(|s| *s.borrow_mut() = Some(a));
}

fn narrow(c: char) -> bool {
    matches!(c, 'I' | 'i' | '!' | '.' | ',' | ':' | '\'' | '(' | ')' | '[' | ']' | '|' | '·')
}

pub fn advance(c: char) -> f32 {
    if narrow(c) {
        3.6
    } else if c == ' ' {
        4.4
    } else {
        6.0
    }
}

pub fn width(s: &str, scale: f32) -> f32 {
    (s.chars().map(advance).sum::<f32>() - 1.0).max(0.0) * scale
}

pub fn text(s: &str, x: f32, y: f32, scale: f32, color: Color) {
    ATLAS.with(|at| {
        let at = at.borrow();
        let Some(at) = at.as_ref() else { return };
        let (tex, px) = if scale <= 2.7 { (&at.small, 7.0) } else { (&at.big, 18.0) };
        let mut cx = x;
        for c in s.chars() {
            let up = c.to_ascii_uppercase();
            if let Some(i) = CHARS.chars().position(|k| k == up) {
                let src = Rect::new((i % COLS) as f32 * CW * px, (i / COLS) as f32 * CH * px, CW * px, CH * px);
                let off = if narrow(c) { 2.2 } else { 1.0 };
                draw_texture_ex(
                    tex,
                    cx - off * scale,
                    y - 0.5 * scale,
                    color,
                    DrawTextureParams { source: Some(src), dest_size: Some(vec2(CW * scale, CH * scale)), ..Default::default() },
                );
            }
            cx += advance(c) * scale;
        }
    });
}

pub fn center(s: &str, x: f32, y: f32, scale: f32, color: Color) {
    text(s, x - width(s, scale) / 2.0, y, scale, color);
}

pub fn right(s: &str, x: f32, y: f32, scale: f32, color: Color) {
    text(s, x - width(s, scale), y, scale, color);
}
