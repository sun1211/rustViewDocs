//! Windows Metafile records ([MS-WMF]). Parameters start at byte 6, and y comes before x.

use super::bytes::Bytes;
use super::canvas::{Brush, Canvas, MAX_PATH_OPS, MM_ANISOTROPIC, MM_TEXT, Object, Pen, colorref};
use super::dib::{Blend, decode, info_len};
use super::picture::Frame;
use super::shapes::{ArcKind, Point, arc_shape, ellipse, rect, round_rect, subpaths};

const PLACEABLE_KEY: u32 = 0x9ac6_cdd7;

/// A placeable key or a standard header.
pub(super) fn is_wmf(bytes: Bytes) -> bool {
    // Else type 1 or 2 with a 9-word header
    if bytes.u32(0) == Some(PLACEABLE_KEY) {
        return true;
    }
    matches!(bytes.u16(0), Some(1 | 2)) && bytes.u16(2) == Some(9) && matches!(bytes.u16(4), Some(0x100 | 0x300))
}

fn point(r: Bytes, at: usize) -> Option<Point> {
    // Stored y first
    let y = f64::from(r.i16(at)?);
    Some((f64::from(r.i16(at.saturating_add(2))?), y))
}

/// A rectangle stored bottom, right, top, left, as `[left, top, right, bottom]`.
fn rect16(r: Bytes, at: usize) -> Option<[f64; 4]> {
    let value = |i: usize| r.i16(at.saturating_add(i)).map(f64::from);
    Some([value(6)?, value(4)?, value(2)?, value(0)?])
}

/// Four 16-bit integers at the given places, 0 past the end.
fn ints(r: Bytes, at: [usize; 4]) -> [i64; 4] {
    at.map(|at| i64::from(r.i16(at).unwrap_or(0)))
}

/// A bitmap at `at`: its header and palette, then its bits.
fn dib(canvas: &mut Canvas, r: Bytes, at: usize, rop: u32, target: [i64; 4], source: [i64; 4]) {
    // A bitmap that cannot be read draws nothing
    // Raster operations apply as over white paper
    let Some(dib) = r.tail(at) else { return };
    let Some(len) = info_len(dib) else { return };
    let (Some(info), Some(bits)) = (dib.slice(0, len), dib.tail(len)) else { return };
    let target = target.map(|v| v as f64);
    if let Some((mut image, rect)) = decode(info, bits, false, source, target) {
        image.prepare(Blend::Rop(rop));
        canvas.bitmap(rect, image);
    }
}

/// `STRETCHDIB`, `DIBSTRETCHBLT` and `DIBBITBLT`.
fn bitmap_record(canvas: &mut Canvas, function: u16, r: Bytes) {
    // Source-less raster operations need no bitmap
    // STRETCHDIB has its own layout
    // The two others differ by where the rectangles sit
    let rop = r.u32(6).unwrap_or(0);
    if function == 0x0f43 {
        let (target, source) = (ints(r, [26, 24, 22, 20]), ints(r, [18, 16, 14, 12]));
        dib(canvas, r, 28, rop, target, source);
        return;
    }
    let stretch = function == 0x0b41;
    let fill = |canvas: &mut Canvas, at: [usize; 4]| canvas.fill_rop(ints(r, at).map(|v| v as f64), rop);
    // The forms without a bitmap are no longer than their parameters
    if r.len() <= usize::from(function >> 8).saturating_add(3).saturating_mul(2) {
        fill(canvas, if stretch { [26, 24, 22, 20] } else { [22, 20, 18, 16] });
        return;
    }
    let target_at = if stretch { [24, 22, 20, 18] } else { [20, 18, 16, 14] };
    if Canvas::sourceless(rop) {
        fill(canvas, target_at);
        return;
    }
    let target = ints(r, target_at);
    let source = if stretch {
        ints(r, [16, 14, 12, 10])
    } else {
        let [x, y, ..] = ints(r, [12, 10, 12, 10]);
        [x, y, target[2], target[3]]
    };
    dib(canvas, r, if stretch { 26 } else { 22 }, rop, target, source);
}

/// Lines and shapes.
fn shape_record(canvas: &mut Canvas, function: u16, r: Bytes) {
    // Counts come before their points
    // Rectangles and rounded rectangles
    // Ellipses
    // Arcs, pies and chords
    // Unknown records are skipped
    match function {
        // Polyline and polygon: a point count, then 16-bit points
        0x0325 | 0x0324 => {
            if let Some(points) = r.u16(6).and_then(|n| r.points(8, usize::from(n), false)) {
                let closed = function == 0x0324;
                canvas.poly(&points, closed, closed, true);
            }
        }
        // POLYPOLYGON: a polygon count, one point count each, then all points
        0x0538 => {
            let Some(n) = r.u16(6).map(usize::from) else { return };
            let counts: Vec<usize> =
                (0..n).map(|i| usize::from(r.u16(i.saturating_mul(2).saturating_add(8)).unwrap_or(0))).collect();
            let total = counts.iter().fold(0usize, |sum, &c| sum.saturating_add(c));
            let points = (total <= MAX_PATH_OPS)
                .then(|| r.points(n.saturating_mul(2).saturating_add(8), total, false))
                .flatten();
            if let Some(points) = points {
                canvas.shape(subpaths(&points, &counts, true), true, true);
            }
        }
        0x041b => {
            if let Some([l, t, rr, b]) = rect16(r, 6) {
                canvas.shape(rect(l, t, rr, b), true, true);
            }
        }
        0x061c => {
            if let (Some(h), Some(w), Some(box_)) = (r.i16(6), r.i16(8), rect16(r, 10)) {
                canvas.shape(round_rect(box_, f64::from(w), f64::from(h)), true, true);
            }
        }
        0x0418 => {
            if let Some([l, t, rr, b]) = rect16(r, 6) {
                canvas.shape(ellipse(l, t, rr, b), true, true);
            }
        }
        0x0817 | 0x081a | 0x0830 => {
            if let (Some(end), Some(start), Some(box_)) = (point(r, 6), point(r, 10), rect16(r, 14)) {
                let arc = match function {
                    0x0817 => ArcKind::Arc,
                    0x081a => ArcKind::Pie,
                    _ => ArcKind::Chord,
                };
                canvas.shape(arc_shape(box_, start, end, arc), arc != ArcKind::Arc, true);
            }
        }
        _ => {}
    }
}

/// Pens, brushes and other objects take the lowest free handle.
fn object_record(canvas: &mut Canvas, function: u16, r: Bytes) {
    // A record that is cut off makes no object
    // The last kind handled is deletion
    match function {
        0x02fa => {
            if let (Some(style), Some(width), Some(color)) = (r.u16(6), r.i16(8), r.u32(12)) {
                let pen = Pen { style: u32::from(style), width: f64::from(width), color: colorref(color) };
                canvas.add_object(None, Object::Pen(pen));
            }
        }
        0x02fc => {
            if let (Some(style), Some(color)) = (r.u16(6), r.u32(8)) {
                let brush = Brush { style: u32::from(style), color: colorref(color) };
                canvas.add_object(None, Object::Brush(brush));
            }
        }
        // Fonts, palettes, pattern brushes and regions take a handle too
        0x02fb | 0x00f7 | 0x01f9 | 0x0142 | 0x06ff => canvas.add_object(None, Object::Other),
        // Stock objects have the high bit of the 16-bit handle set
        0x012d => {
            if let Some(h) = r.u16(6).map(u32::from) {
                canvas.select(if h & 0x8000 != 0 { (h & 0x7fff) | 0x8000_0000 } else { h });
            }
        }
        _ => {
            if let Some(h) = r.u16(6) {
                canvas.delete_object(u32::from(h));
            }
        }
    }
}

/// One record.
fn record(canvas: &mut Canvas, function: u16, r: Bytes) {
    // Objects and bitmaps have their own readers
    // Coordinates are y before x
    let at = point(r, 6);
    let word = r.u16(6).map(u32::from);
    match function {
        // Map mode, extents and state
        0x0103 => canvas.set_map_mode(word.unwrap_or(MM_TEXT)),
        0x0106 => canvas.set_polyfill(word.unwrap_or(1)),
        0x0104 => canvas.set_rop2(word.unwrap_or(13)),
        0x020b => at.into_iter().for_each(|p| canvas.set_window_origin(p)),
        0x020c => at.into_iter().for_each(|p| canvas.set_window_extent(p)),
        0x020d => at.into_iter().for_each(|p| canvas.set_viewport_origin(p)),
        0x020e => at.into_iter().for_each(|p| canvas.set_viewport_extent(p)),
        0x001e => canvas.save(),
        0x0127 => canvas.restore(i32::from(r.i16(6).unwrap_or(-1))),
        0x0214 => at.into_iter().for_each(|p| canvas.move_to(p)),
        0x0213 => at.into_iter().for_each(|p| canvas.line_chain(&[p], false, true)),
        0x02fa | 0x02fc | 0x02fb | 0x00f7 | 0x01f9 | 0x0142 | 0x06ff | 0x012d | 0x01f0 => {
            object_record(canvas, function, r);
        }
        0x0f43 | 0x0b41 | 0x0940 => bitmap_record(canvas, function, r),
        _ => shape_record(canvas, function, r),
    }
}

/// The placeable bounds (logical corners) and their size in points from the units per inch.
struct Bounds {
    corners: [f64; 4],
    size: Point,
}

fn placeable_bounds(bytes: Bytes) -> Option<Option<Bounds>> {
    // `None` outside: the header is cut off
    let value = |at: usize| bytes.i16(at).map(f64::from);
    let [l, t, r, b] = [value(6)?, value(8)?, value(10)?, value(12)?];
    let inch = f64::from(bytes.u16(14).filter(|&v| v != 0).unwrap_or(1440));
    let usable = r - l > 0.0 && b - t > 0.0;
    Some(usable.then(|| Bounds { corners: [l, t, r, b], size: (((r - l) * 72.0) / inch, ((b - t) * 72.0) / inch) }))
}

/// The target the file was played into, the bounds through the final mapping, or the window.
fn frame(canvas: &Canvas, bounds: Option<Bounds>, player_viewport: bool) -> Option<Frame> {
    // An empty box gives no frame
    // Extent modes map onto the viewport
    // Without bounds the window is the picture
    let map = canvas.map();
    let extents = !canvas.viewport_set && matches!(map.mode, 7 | MM_ANISOTROPIC);
    let spanned = |a: Point, c: Point| [a.0.min(c.0), a.1.min(c.1), (c.0 - a.0).abs(), (c.1 - a.1).abs()];
    match bounds {
        Some(b) if extents => Some(Frame { rect: [0.0, 0.0, b.size.0, b.size.1], size: Some(b.size) }),
        Some(b) => {
            let [l, t, r, bottom] = b.corners;
            let rect = spanned(map.device((l, t)), map.device((r, bottom)));
            (rect[2] > 0.0 && rect[3] > 0.0).then_some(Frame { rect, size: Some(b.size) })
        }
        None if player_viewport && extents => Some(Frame { rect: [0.0, 0.0, map.ve.0, map.ve.1], size: None }),
        None => canvas.window_set.then(|| {
            let far = (map.wo.0 + map.we.0, map.wo.1 + map.we.1);
            Frame { rect: spanned(map.device(map.wo), map.device(far)), size: None }
        }),
    }
}

/// Plays a placeable or plain file into its target, as Word does.
pub(super) fn parse(bytes: Bytes) -> Option<(Canvas, Option<Frame>)> {
    // Placeable bounds set the target size
    // The frame is worked out after the last record
    let placeable = bytes.u32(0) == Some(PLACEABLE_KEY);
    let bounds = if placeable { placeable_bounds(bytes)? } else { None };
    // The standard header of 9 words follows; records start after it
    let header_at: usize = if placeable { 22 } else { 0 };
    let header_words = usize::from(bytes.u16(header_at.saturating_add(2))?);
    if header_words < 9 {
        return None;
    }
    let mut canvas = Canvas::new();
    if let Some(b) = &bounds {
        let [l, t, r, bottom] = b.corners;
        canvas.play_into(Some([l, t, r - l, bottom - t]), b.size);
    }
    let mut player_viewport = bounds.is_some();
    let mut parsed = 0usize;
    // Records: size in words, function, parameters; function 0 ends the file
    let mut at = header_words.saturating_mul(2).saturating_add(header_at);
    while !canvas.full {
        let (Some(words), Some(function)) = (bytes.u32(at), bytes.u16(at.saturating_add(4))) else { break };
        let size = (words as usize).saturating_mul(2);
        if size < 6 {
            break;
        }
        let Some(rec) = bytes.slice(at, size) else { break };
        if function == 0 {
            break;
        }
        record(&mut canvas, function, rec);
        // A plain file plays into its first window
        if function == 0x020c && canvas.window_set && !player_viewport && !canvas.viewport_set {
            let we = canvas.map().we;
            canvas.play_into(None, (we.0.abs(), we.1.abs()));
            player_viewport = true;
        }
        parsed = parsed.saturating_add(1);
        at = at.saturating_add(size);
    }
    if parsed == 0 {
        return None;
    }
    let frame = frame(&canvas, bounds, player_viewport);
    Some((canvas, frame))
}
