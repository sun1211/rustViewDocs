//! Transition frames from two slide bitmaps (`$SRC` `slides/anim.ts` `compositeTransition`). `option` is the
//! direction, orientation or spokes as read from the file. Unknown kinds cross-fade.

use vd_contracts::Bitmap;
use vd_engine_base::js;

use super::transition3d::{composite3d, pixel};

/// What a pixel of the frame is taken from.
#[derive(Clone, Copy)]
enum From {
    Old,
    New,
    Black,
    White,
}

/// The kinds drawn by position or colour; every other kind is a plain cross-fade.
const POSITIONAL: [&str; 27] = [
    "cut",
    "fade",
    "flash",
    "push",
    "pan",
    "cover",
    "pull",
    "uncover",
    "reveal",
    "wipe",
    "split",
    "circle",
    "diamond",
    "plus",
    "zoom",
    "newsflash",
    "wheel",
    "clock",
    "wedge",
    "blinds",
    "checker",
    "comb",
    "strips",
    "randomBar",
    "dissolve",
    "glitter",
    "shred",
];

/// Movement of a direction option ("l", "ru", …): where the content travels.
fn vector(option: &str, fallback: &str) -> (i64, i64) {
    // Letters of the option give the two axes
    let o = if option.is_empty() { fallback } else { option };
    let pick = |low: char, high: char| match () {
        () if o.contains(low) => -1,
        () if o.contains(high) => 1,
        () => 0,
    };
    // Each axis is -1, 0 or 1
    (pick('l', 'r'), pick('u', 'd'))
}

/// A stable 0..1 value per cell, so random bars and dissolve do not flicker between frames.
fn hash01(i: i32, j: i32) -> f64 {
    let mut value = (i.wrapping_mul(73_856_093) ^ j.wrapping_mul(19_349_663)).cast_unsigned();
    value = (value ^ (value >> 13)).wrapping_mul(0x5bd1_e995);
    f64::from(value ^ (value >> 15)) / 4_294_967_296.0
}

/// Channel-wise mix at weight `f`.
fn mix(a: [u8; 4], b: [u8; 4], f: f64) -> [u8; 4] {
    // Rounded as JavaScript rounds
    std::array::from_fn(|k| {
        let of = |p: &[u8; 4]| f64::from(p.get(k).copied().unwrap_or(0));
        js::round(of(&a) * (1.0 - f) + of(&b) * f) as u8
    })
}

struct Frame<'a> {
    old: &'a Bitmap,
    new: &'a Bitmap,
    w: i64,
    h: i64,
}

impl Frame<'_> {
    /// One pixel of a source; outside its bitmap is black.
    fn at(&self, from: From, x: i64, y: i64) -> [u8; 4] {
        // Fades through a colour use it for every pixel
        let bitmap = match from {
            From::Old => self.old,
            From::New => self.new,
            From::Black => return [0, 0, 0, 255],
            // Outside the source shows black
            From::White => return [255; 4],
        };
        let inside = |v: i64, size: u32| usize::try_from(v).ok().filter(|_| v < i64::from(size));
        match (inside(x, bitmap.width), inside(y, bitmap.height)) {
            (Some(x), Some(y)) => pixel(bitmap, x, y),
            _ => [0, 0, 0, 255],
        }
    }

    fn holds(&self, x: i64, y: i64) -> bool {
        x >= 0 && x < self.w && y >= 0 && y < self.h
    }
}

/// Offsets and switches that depend on the progress and size alone.
struct Move<'a> {
    option: &'a str,
    k: f64,
    vx: i64,
    vy: i64,
    move_x: i64,
    move_y: i64,
    cover_x: i64,
    cover_y: i64,
}

/// The source a pixel comes from by the transition's geometry: `true` = the new slide.
fn revealed(kind: &str, m: &Move<'_>, u: f64, v: f64, dx: f64, dy: f64) -> Option<bool> {
    // Kinds without a geometry answer nothing
    let (k, option) = (m.k, m.option);
    let has = |word: &str| option.contains(word);
    let shown = match kind {
        "wipe" => {
            // An edge sweeps in the movement direction; diagonals sweep along both axes
            let along = |way: i64, c: f64| match way.signum() {
                1 => c,
                -1 => 1.0 - c,
                _ => 0.0,
            };
            let axes = (m.vx.abs().saturating_add(m.vy.abs())).max(1) as f64;
            (along(m.vx, u) + along(m.vy, v)) / axes <= k
        }
        // Opening "out" from the centre or closing "in" from the edges
        "split" => {
            let r = if has("horz") { dy.abs() } else { dx.abs() };
            if has("in") { r >= 1.0 - k } else { r <= k }
        }
        "circle" => js::hypot(dx, dy) / std::f64::consts::SQRT_2 <= k,
        "diamond" => (dx.abs() + dy.abs()) / 2.0 <= k,
        "plus" => dx.abs().min(dy.abs()) <= k,
        "blinds" => (if has("horz") { v } else { u } * 6.0) % 1.0 <= k,
        "checker" => {
            // Alternate rows start half a square later
            let (along, across) = if has("vert") { (v, u) } else { (u, v) };
            ((along * 8.0 + ((across * 8.0).floor() % 2.0) * 0.5) % 1.0) / 1.5 <= k
        }
        "comb" => {
            // Alternate bands slide in from opposite sides
            let (band, along) = if has("vert") { (u, v) } else { (v, u) };
            let even = (band * 8.0).floor() % 2.0 == 0.0;
            (if even { along } else { 1.0 - along }) <= k
        }
        "strips" => {
            let (sx, sy) = vector(option, "rd");
            (if sx >= 0 { u } else { 1.0 - u } + if sy >= 0 { v } else { 1.0 - v }) / 2.0 <= k
        }
        "randomBar" => hash01(((if has("horz") { v } else { u }) * 240.0).floor() as i32, 0) <= k,
        "dissolve" | "glitter" | "shred" => hash01((u * 64.0).floor() as i32, (v * 48.0).floor() as i32) <= k,
        _ => return None,
    };
    Some(shown)
}

/// One pixel of the frame.
fn frame_pixel(f: &Frame<'_>, kind: &str, m: &Move<'_>, x: i64, y: i64) -> [u8; 4] {
    // Position as a fraction and about the centre
    let (k, option) = (m.k, m.option);
    let (w, h) = (f.w as f64, f.h as f64);
    let (cx, cy) = (w / 2.0, h / 2.0);
    let (u, v) = (x as f64 / w, y as f64 / h);
    let (dx, dy) = ((x as f64 - cx) / cx, (y as f64 - cy) / cy);
    let black = option.contains("throughBlack");
    // Through a colour: out to it in the first half, in from it in the second
    let through = |colour: From| {
        if k < 0.5 {
            mix(f.at(From::Old, x, y), f.at(colour, x, y), k * 2.0)
        } else {
            mix(f.at(colour, x, y), f.at(From::New, x, y), k * 2.0 - 1.0)
        }
    };
    let pick = |new: bool| f.at(if new { From::New } else { From::Old }, x, y);
    match kind {
        "cut" if black && k < 1.0 => f.at(if k < 0.5 { From::Old } else { From::Black }, x, y),
        "cut" => pick(k >= 1.0 || k.is_nan()),
        // With a progress that is no number, v1.0's offsets are none either: no comparison holds
        "push" | "pan" if k.is_nan() => [0; 4],
        "cover" if k.is_nan() => pick(false),
        "pull" | "uncover" | "reveal" if k.is_nan() => pick(true),
        "zoom" | "newsflash" if k.is_nan() => pick(option.contains("out")),
        "fade" if black => through(From::Black),
        "flash" => through(From::White),
        // Both slides travel together
        "push" | "pan" => {
            let (fx, fy) = (x.saturating_sub(m.move_x), y.saturating_sub(m.move_y));
            if f.holds(fx, fy) {
                f.at(From::Old, fx, fy)
            } else {
                f.at(
                    From::New,
                    fx.saturating_add(m.vx.saturating_mul(f.w)),
                    fy.saturating_add(m.vy.saturating_mul(f.h)),
                )
            }
        }
        // The new slide travels in over the old one
        "cover" => {
            let (tx, ty) = (x.saturating_sub(m.cover_x), y.saturating_sub(m.cover_y));
            if f.holds(tx, ty) { f.at(From::New, tx, ty) } else { pick(false) }
        }
        // The old slide travels away
        "pull" | "uncover" | "reveal" => {
            let (fx, fy) = (x.saturating_sub(m.move_x), y.saturating_sub(m.move_y));
            if f.holds(fx, fy) { f.at(From::Old, fx, fy) } else { pick(true) }
        }
        // "in": the new slide grows from the centre; "out": the old one shrinks away
        "zoom" | "newsflash" => {
            let out = option.contains("out");
            let s = if out { 1.0 - k } else { k }.max(0.001);
            let sx = js::round(cx + (x as f64 - cx) / s) as i64;
            let sy = js::round(cy + (y as f64 - cy) / s) as i64;
            let (inside, outside) = if out { (From::Old, From::New) } else { (From::New, From::Old) };
            if f.holds(sx, sy) { f.at(inside, sx, sy) } else { f.at(outside, x, y) }
        }
        "wheel" | "clock" | "wedge" => {
            // Angle clockwise from 12 o'clock; wedges open both ways
            let mut a = (js::atan2(x as f64 - cx, cy - y as f64) / (2.0 * std::f64::consts::PI) + 1.0) % 1.0;
            if option.contains("counterClockwise") {
                a = 1.0 - a;
            }
            if kind == "wedge" || option.contains("wedge") {
                return pick(a.min(1.0 - a) * 2.0 <= k);
            }
            let digits: String =
                option.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
            let spokes = digits.parse::<f64>().unwrap_or(1.0).clamp(1.0, 8.0);
            pick((a * spokes) % 1.0 <= k)
        }
        _ => match revealed(kind, m, u, v, dx, dy) {
            Some(new) => pick(new),
            // Fades, the 3-D transitions not drawn from layers and unknown kinds
            None => mix(f.at(From::Old, x, y), f.at(From::New, x, y), k),
        },
    }
}

/// The transition frame at progress `p` from `from` to `to`, the size of `to`.
#[must_use]
pub fn composite_transition(kind: &str, from: &Bitmap, to: &Bitmap, p: f64, option: Option<&str>) -> Bitmap {
    // 3-D kinds are drawn from layers
    let option = option.unwrap_or_default();
    if let Some(layered) = composite3d(kind, option, from, to, p) {
        return layered;
    }
    let (w, h) = (i64::from(to.width), i64::from(to.height));
    // A progress that is no number stays one, as v1.0's comparisons then decide
    let k = p.clamp(0.0, 1.0);
    let bytes = (to.width as usize).saturating_mul(to.height as usize).saturating_mul(4);
    let plain = if kind == "fade" { !option.contains("throughBlack") } else { !POSITIONAL.contains(&kind) };
    // A plain cross-fade mixes each byte of the two frames at one weight
    let same = from.width == to.width && from.height == to.height && from.rgba.len() >= bytes && to.rgba.len() >= bytes;
    if plain && same {
        let pairs = from.rgba.iter().zip(to.rgba.iter()).take(bytes);
        // Each pair of bytes is worked out once per frame and then looked up: a frame has millions of them
        let table: Vec<u8> = (0..=u16::MAX)
            .map(u16::to_be_bytes)
            .map(|[a, b]| js::round(f64::from(a) * (1.0 - k) + f64::from(b) * k) as u8)
            .collect();
        let out: Vec<u8> = pairs
            .map(|(a, b)| table.get(usize::from(u16::from_be_bytes([*a, *b]))).copied().unwrap_or_default())
            .collect();
        return Bitmap { width: to.width, height: to.height, rgba: out.into() };
    }
    let (vx, vy) = vector(option, "l");
    let step = |way: i64, by: f64, size: i64| js::round(way as f64 * by * size as f64) as i64;
    let m = Move {
        option,
        k,
        vx,
        vy,
        // Offsets for both travelling directions
        move_x: step(vx, k, w),
        move_y: step(vy, k, h),
        cover_x: step(vx, k - 1.0, w),
        cover_y: step(vy, k - 1.0, h),
    };
    let frame = Frame { old: from, new: to, w, h };
    let mut out = Vec::with_capacity(bytes);
    for y in 0..h {
        for x in 0..w {
            out.extend_from_slice(&frame_pixel(&frame, kind, &m, x, y));
        }
    }
    // The frame has the size of the new slide
    Bitmap { width: to.width, height: to.height, rgba: out.into() }
}
