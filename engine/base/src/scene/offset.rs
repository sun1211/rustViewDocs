//! Moving and turning display-list items (`$SRC` `scene/offset.ts`). Path data is rewritten command by command, so
//! arc radii and flags are left alone.

use super::{ItemKind, PathItem, SceneItem};
use crate::js;

/// Above this many tokens path data is returned unchanged.
const MAX_PATH_TOKENS: usize = 200_000;

/// The role of each argument of a path command: 1 = x, 2 = y, 3 = a length, 0 = not a coordinate.
fn roles(command: char) -> &'static [u8] {
    // Lowercase commands take the same arguments as uppercase ones
    // An arc is rx ry rotation large-arc sweep x y; Z and unknown letters take none
    match command.to_ascii_uppercase() {
        'M' | 'L' | 'T' => &[1, 2],
        'H' => &[1],
        'V' => &[2],
        'C' | 'S' | 'Q' => &[1, 2, 1, 2, 1, 2],
        'A' => &[3, 3, 0, 0, 0, 1, 2],
        _ => &[],
    }
}

/// The length of the number at the start of `text`: `-?(\d+\.?\d*|\.\d+)([eE][-+]?\d+)?`, 0 when there is none.
pub(crate) fn number_len(text: &[u8]) -> usize {
    // Written by hand instead of a regex crate: the pattern is this small
    let digits = |from: usize| text.get(from..).map_or(0, |t| t.iter().take_while(|b| b.is_ascii_digit()).count());
    let at = |i: usize| text.get(i).copied();
    let mut end = usize::from(at(0) == Some(b'-'));
    // Either digits with an optional point, or a point that digits follow
    let whole = digits(end);
    if whole > 0 {
        end = end.saturating_add(whole);
        if at(end) == Some(b'.') {
            end = end.saturating_add(1).saturating_add(digits(end.saturating_add(1)));
        }
    } else if at(end) == Some(b'.') && digits(end.saturating_add(1)) > 0 {
        end = end.saturating_add(1).saturating_add(digits(end.saturating_add(1)));
    } else {
        return 0;
    }
    // An exponent counts only when digits follow it
    if matches!(at(end), Some(b'e' | b'E')) {
        let from = end.saturating_add(1);
        let from = from.saturating_add(usize::from(matches!(at(from), Some(b'-' | b'+'))));
        if digits(from) > 0 {
            end = from.saturating_add(digits(from));
        }
    }
    end
}

/// Command letters and numbers, in order; everything else separates them.
pub(crate) fn tokens(d: &str) -> Vec<&str> {
    // Numbers may touch ("1-2", ".5.5"), so they are matched, not split on spaces
    // A byte that starts no token is a separator and is skipped
    let bytes = d.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0usize);
    while let Some(&b) = bytes.get(i) {
        let len = if b"MLHVCSQTAZmlhvcsqtaz".contains(&b) { 1 } else { number_len(bytes.get(i..).unwrap_or_default()) };
        if len == 0 {
            i = i.saturating_add(1);
            continue;
        }
        let end = i.saturating_add(len);
        out.extend(d.get(i..end));
        i = end;
    }
    out
}

/// Rewrites every number of path data by its role; `relative` is set after a lowercase command.
fn map_path(d: &str, f: impl Fn(f64, u8, bool) -> f64) -> String {
    let tokens = tokens(d);
    // Absurdly long data is not worth rewriting
    if tokens.len() > MAX_PATH_TOKENS {
        return d.to_owned();
    }
    let (mut command, mut argument) = (' ', 0usize);
    let mut out = Vec::with_capacity(tokens.len());
    for token in tokens {
        // A letter switches the command; numbers cycle through its argument roles (implicit repeats)
        // `$SRC` tests for a letter anywhere in the token, so a number with an exponent ("1e+2") is taken for an
        // unknown command: it stays as written, and the numbers after it are left alone
        if token.bytes().any(|b| b.is_ascii_alphabetic()) {
            let letter = token.chars().next().filter(|_| token.len() == 1).unwrap_or(' ');
            (command, argument) = (letter, 0);
            out.push(token.to_owned());
            continue;
        }
        let list = roles(command);
        let role = argument.checked_rem(list.len()).and_then(|i| list.get(i)).copied().unwrap_or(0);
        argument = argument.saturating_add(1);
        // Three decimals, as `$SRC` writes them
        let value = f(token.parse().unwrap_or(f64::NAN), role, command.is_ascii_lowercase());
        out.push(js::number_to_string(js::round(value * 1000.0) / 1000.0));
    }
    out.join(" ")
}

/// Scales coordinates and arc radii about the origin.
#[must_use]
pub fn scale_path(d: &str, s: f64) -> String {
    map_path(d, |v, role, _| if role == 0 { v } else { v * s })
}

/// Translates absolute path data; relative commands and arc radii are unchanged.
#[must_use]
pub fn translate_path(d: &str, dx: f64, dy: f64) -> String {
    // Lengths (role 3) do not move when a shape moves
    map_path(d, |v, role, relative| match role {
        1 if !relative => v + dx,
        2 if !relative => v + dy,
        _ => v,
    })
}

/// Moves one item by (dx, dy), with its clip box.
#[must_use]
pub fn offset_item(item: &SceneItem, dx: f64, dy: f64) -> SceneItem {
    let mut out = item.clone();
    // Boxes and text move by their origin, lines by both ends, paths command by command
    match &mut out.kind {
        ItemKind::Rect(r) => (r.x, r.y) = (r.x + dx, r.y + dy),
        ItemKind::Image(i) => (i.x, i.y) = (i.x + dx, i.y + dy),
        ItemKind::Text(t) => {
            (t.x, t.y) = (t.x + dx, t.y + dy);
            // Turned text rotates about a point in the same space, which moves with it
            t.origin = t.origin.map(|(x, y)| (x + dx, y + dy));
        }
        ItemKind::Line(l) => (l.x1, l.y1, l.x2, l.y2) = (l.x1 + dx, l.y1 + dy, l.x2 + dx, l.y2 + dy),
        ItemKind::Path(p) => p.d = translate_path(&p.d, dx, dy),
    }
    if let Some(clip) = &mut out.clip {
        (clip.x, clip.y) = (clip.x + dx, clip.y + dy);
    }
    out
}

/// A point turned `deg` degrees clockwise (y points down) about (cx, cy).
#[must_use]
pub fn turn_point(x: f64, y: f64, deg: f64, cx: f64, cy: f64) -> (f64, f64) {
    let radians = (deg * std::f64::consts::PI) / 180.0;
    let (cos, sin) = (js::cos(radians), js::sin(radians));
    (cx + (x - cx) * cos - (y - cy) * sin, cy + (x - cx) * sin + (y - cy) * cos)
}

/// Turns one item about (cx, cy): text gets a rotation, lines turn at both ends, boxes become polygons. Pictures
/// and free paths keep their geometry, because the scene has no transform for them.
#[must_use]
pub fn turn_item(item: &SceneItem, deg: f64, cx: f64, cy: f64) -> SceneItem {
    let turn = |x: f64, y: f64| turn_point(x, y, deg, cx, cy);
    let mut out = item.clone();
    // Each kind carries its rotation differently
    match &mut out.kind {
        // Text already turned about its own origin (a watermark) is left alone
        ItemKind::Text(t) => {
            if t.rotate.is_none_or(|r| r == 0.0 || r.is_nan()) {
                (t.rotate, t.origin) = (Some(deg), Some((cx, cy)));
            }
        }
        ItemKind::Line(l) => {
            (l.x1, l.y1) = turn(l.x1, l.y1);
            (l.x2, l.y2) = turn(l.x2, l.y2);
        }
        ItemKind::Rect(r) => {
            // The four corners in order, as a closed polygon with the same paint; the corner radius is lost
            let corners = [(r.x, r.y), (r.x + r.w, r.y), (r.x + r.w, r.y + r.h), (r.x, r.y + r.h)];
            let number = |v: f64| js::number_to_string(js::round(v * 1000.0) / 1000.0);
            let points: Vec<String> = corners
                .iter()
                .enumerate()
                .map(|(i, &(x, y))| {
                    let (x, y) = turn(x, y);
                    format!("{}{} {}", if i == 0 { "M" } else { "L" }, number(x), number(y))
                })
                .collect();
            out.kind = ItemKind::Path(PathItem {
                d: format!("{} Z", points.join(" ")),
                fill: r.fill.take(),
                stroke: r.stroke.take(),
                stroke_width: r.stroke_width,
                dash: r.dash,
            });
        }
        ItemKind::Image(_) | ItemKind::Path(_) => {}
    }
    // Clips stay axis-aligned: the box around the turned corners
    if let Some(c) = item.clip {
        let points = [(c.x, c.y), (c.x + c.w, c.y), (c.x, c.y + c.h), (c.x + c.w, c.y + c.h)].map(|(x, y)| turn(x, y));
        // Smallest and largest of the four turned corners give the new box
        let xs = points.map(|p| p.0);
        let ys = points.map(|p| p.1);
        let low = |v: [f64; 4]| v.into_iter().fold(f64::INFINITY, f64::min);
        let high = |v: [f64; 4]| v.into_iter().fold(f64::NEG_INFINITY, f64::max);
        out.clip = Some(super::BoxPt { x: low(xs), y: low(ys), w: high(xs) - low(xs), h: high(ys) - low(ys) });
    }
    out
}
