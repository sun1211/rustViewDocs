//! Enhanced Metafile records ([MS-EMF]).

use super::bytes::Bytes;
use super::canvas::{
    BS_NULL, Brush, Canvas, Font, MAX_PATH_OPS, MM_TEXT, Object, PS_NULL, PS_STYLE_MASK, Pen, colorref,
};
use super::dib::{Blend, ROP_SRCCOPY, decode};
use super::picture::Frame;
use super::shapes::{ArcKind, Point, arc_shape, ellipse, rect, round_rect, subpaths};

/// An EMF header: record type 1 with the " EMF" signature at 40.
pub(super) fn is_emf(bytes: Bytes) -> bool {
    bytes.u32(0) == Some(1) && bytes.u32(40) == Some(0x464d_4520)
}

fn point(r: Bytes, at: usize) -> Option<Point> {
    // Two 32-bit coordinates
    Some((f64::from(r.i32(at)?), f64::from(r.i32(at.saturating_add(4))?)))
}

fn rect32(r: Bytes, at: usize) -> Option<[f64; 4]> {
    let value = |i: usize| r.i32(at.saturating_add(i)).map(f64::from);
    Some([value(0)?, value(4)?, value(8)?, value(12)?])
}

/// A 32-bit integer, 0 past the end.
fn int(r: Bytes, at: usize) -> i64 {
    i64::from(r.i32(at).unwrap_or(0))
}

fn ints(r: Bytes, at: [usize; 4]) -> [i64; 4] {
    // Four numbers that are not always next to each other
    at.map(|at| int(r, at))
}

/// Point count at 24, points at 28.
fn counted(r: Bytes, wide: bool) -> Option<Vec<Point>> {
    // The count is capped before anything is read
    let n = r.u32(24)? as usize;
    if n > MAX_PATH_OPS {
        return None;
    }
    r.points(28, n, wide)
}

/// Subpath count at 24, per-subpath counts at 32, then the points.
fn poly_groups(r: Bytes, wide: bool) -> Option<(Vec<usize>, Vec<Point>)> {
    // The total of the counts is capped too
    let n = r.u32(24)? as usize;
    // The record must hold the counts before anything is allocated for them
    let points_at = n.checked_mul(4)?.checked_add(32)?;
    if n > MAX_PATH_OPS || points_at > r.len() {
        return None;
    }
    let counts: Vec<usize> =
        (0..n).map(|i| r.u32(i.saturating_mul(4).saturating_add(32)).unwrap_or(0) as usize).collect();
    let total = counts.iter().fold(0usize, |sum, &c| sum.saturating_add(c));
    if total > MAX_PATH_OPS {
        return None;
    }
    Some((counts, r.points(points_at, total, wide)?))
}

/// Draws the bitmap named by offset and length pairs at `at`.
fn blit(canvas: &mut Canvas, r: Bytes, target: [i64; 4], source: [i64; 4], at: [usize; 2], blend: Blend) {
    // A record without bits draws nothing
    let [info_at, bits_at] = at;
    let pair = |at: usize| Some((r.u32(at)? as usize, r.u32(at.saturating_add(4))? as usize));
    let (Some((info_off, info_len)), Some((bits_off, bits_len))) = (pair(info_at), pair(bits_at)) else { return };
    if bits_len == 0 {
        return;
    }
    let (Some(info), Some(bits)) = (r.slice(info_off, info_len), r.slice(bits_off, bits_len)) else { return };
    let keep_alpha = matches!(blend, Blend::Alpha { per_pixel: true, .. });
    let target = target.map(|v| v as f64);
    // Only the requested part is decoded, then blended and placed
    if let Some((mut image, rect)) = decode(info, bits, keep_alpha, source, target) {
        image.prepare(blend);
        canvas.bitmap(rect, image);
    }
}

/// `EXTTEXTOUTW`: reference point at 36, count at 44, string offset at 48, options at 52.
fn text(canvas: &mut Canvas, r: Bytes) {
    // UTF-16 units; trailing zeros are not text
    let (Some(at), Some(n), Some(offset), Some(options)) = (point(r, 36), r.u32(44), r.u32(48), r.u32(52)) else {
        return;
    };
    // Glyph-index strings cannot be read back as text
    if n == 0 || n > 65_536 || options & 0x10 != 0 {
        return;
    }
    let units: Option<Vec<u16>> =
        (0..n as usize).map(|i| r.u16(i.saturating_mul(2).saturating_add(offset as usize))).collect();
    let Some(units) = units else { return };
    let text = String::from_utf16_lossy(&units);
    canvas.text(at, text.trim_end_matches('\0').to_owned());
}

/// Records that create, select or delete drawing objects.
fn object_record(canvas: &mut Canvas, kind: u32, r: Bytes) {
    // Select, pen and brush
    // Fonts and deletion
    // A record that is cut off makes no object
    match kind {
        37 => canvas.select(r.u32(8).unwrap_or(0)),
        38 => {
            if let (Some(slot), Some(style), Some(width), Some(color)) = (r.u32(8), r.u32(12), r.i32(16), r.u32(24)) {
                let pen = Pen { style, width: f64::from(width), color: colorref(color) };
                canvas.add_object(Some(slot), Object::Pen(pen));
            }
        }
        95 => {
            // EXTCREATEPEN: cosmetic pens are hairlines and a null brush draws no line
            let fields = (r.u32(8), r.u32(28), r.u32(32), r.u32(36), r.u32(40));
            if let (Some(slot), Some(style), Some(width), Some(brush), Some(color)) = fields {
                let pen = Pen {
                    style: if brush == BS_NULL { PS_NULL } else { style & PS_STYLE_MASK },
                    width: if style & 0x000f_0000 == 0 { 0.0 } else { f64::from(width) },
                    color: colorref(color),
                };
                canvas.add_object(Some(slot), Object::Pen(pen));
            }
        }
        39 => {
            if let (Some(slot), Some(style), Some(color)) = (r.u32(8), r.u32(12), r.u32(16)) {
                canvas.add_object(Some(slot), Object::Brush(Brush { style, color: colorref(color) }));
            }
        }
        82 => create_font(canvas, r),
        40 => {
            if let Some(slot) = r.u32(8) {
                canvas.delete_object(slot);
            }
        }
        _ => {}
    }
}

/// `EXTCREATEFONTINDIRECTW`: height, escapement, weight, italic and up to 32 UTF-16 units of the face name.
fn create_font(canvas: &mut Canvas, r: Bytes) {
    // The face ends at its first zero
    // Surrounding space is not part of the name
    let (Some(slot), Some(height)) = (r.u32(8), r.i32(12)) else { return };
    let units: Vec<u16> = (40..104usize).step_by(2).map(|at| r.u16(at).unwrap_or(0)).take_while(|&u| u != 0).collect();
    let face = String::from_utf16_lossy(&units);
    let font = Font {
        height,
        escapement: r.i32(20).unwrap_or(0),
        weight: r.i32(28).unwrap_or(400),
        italic: r.u8(32).unwrap_or(0) != 0,
        face: face.trim_matches(vd_doc_rules::find::is_js_space).to_owned(),
    };
    canvas.add_object(Some(slot), Object::Font(font));
}

/// Simple shapes, polylines, polygons and Béziers. The 16-bit forms have the higher record numbers.
fn shape_record(canvas: &mut Canvas, kind: u32, r: Bytes) {
    // Point lists are capped before they are read
    // Ellipse, rectangle, rounded rectangle
    // Arcs are open unless chord or pie
    // Polylines stroke only
    // Polygons fill and stroke
    // Lines and Béziers from the current point
    // Groups of polylines or polygons
    // Other records are skipped
    match kind {
        42 => {
            if let Some([l, t, rr, b]) = rect32(r, 8) {
                canvas.shape(ellipse(l, t, rr, b), true, true);
            }
        }
        43 => {
            if let Some([l, t, rr, b]) = rect32(r, 8) {
                canvas.shape(rect(l, t, rr, b), true, true);
            }
        }
        44 => {
            if let (Some(box_), Some(w), Some(h)) = (rect32(r, 8), r.i32(24), r.i32(28)) {
                canvas.shape(round_rect(box_, f64::from(w), f64::from(h)), true, true);
            }
        }
        45..=47 => {
            if let (Some(box_), Some(start), Some(end)) = (rect32(r, 8), point(r, 24), point(r, 32)) {
                let arc = match kind {
                    45 => ArcKind::Arc,
                    46 => ArcKind::Chord,
                    _ => ArcKind::Pie,
                };
                canvas.shape(arc_shape(box_, start, end, arc), arc != ArcKind::Arc, true);
            }
        }
        4 | 87 => {
            if let Some(points) = counted(r, kind == 4) {
                canvas.poly(&points, false, false, true);
            }
        }
        3 | 86 => {
            if let Some(points) = counted(r, kind == 3) {
                canvas.poly(&points, true, true, true);
            }
        }
        6 | 89 => {
            if let Some(points) = counted(r, kind == 6) {
                canvas.line_chain(&points, false, true);
            }
        }
        2 | 85 => {
            if let Some((&from, rest)) = counted(r, kind == 2).as_deref().and_then(<[Point]>::split_first) {
                canvas.bezier(from, rest);
            }
        }
        5 | 88 => {
            if let Some(points) = counted(r, kind == 5) {
                canvas.bezier_to(&points);
            }
        }
        7 | 90 => {
            if let Some((counts, points)) = poly_groups(r, kind == 7) {
                canvas.shape(subpaths(&points, &counts, false), false, true);
            }
        }
        8 | 91 => {
            if let Some((counts, points)) = poly_groups(r, kind == 8) {
                canvas.shape(subpaths(&points, &counts, true), true, true);
            }
        }
        _ => {}
    }
}

/// Records that draw a bitmap, or fill without one.
fn bitmap_record(canvas: &mut Canvas, kind: u32, r: Bytes) {
    // A source-less operation fills the target instead
    match kind {
        76 | 77 => {
            // BITBLT and STRETCHBLT
            let target = ints(r, [24, 28, 32, 36]);
            let rop = r.u32(40).unwrap_or(0);
            if Canvas::sourceless(rop) {
                canvas.fill_rop(target.map(|v| v as f64), rop);
                return;
            }
            let size = if kind == 77 { [int(r, 100), int(r, 104)] } else { [target[2], target[3]] };
            let source = [int(r, 44), int(r, 48), size[0], size[1]];
            blit(canvas, r, target, source, [84, 92], Blend::Rop(rop));
        }
        80 => {
            // SETDIBITSTODEVICE: the bits start at scan line iStartScan
            let (cx, cy) = (int(r, 40), int(r, 44));
            if cx > 0 && cy > 0 {
                let start = i64::from(r.u32(68).unwrap_or(0));
                let source = [int(r, 32), int(r, 36).saturating_sub(start), cx, cy];
                let target = [int(r, 24), int(r, 28), cx, cy];
                blit(canvas, r, target, source, [48, 56], Blend::Rop(ROP_SRCCOPY));
            }
        }
        81 => {
            let rop = r.u32(68).unwrap_or(ROP_SRCCOPY);
            let (target, source) = (ints(r, [24, 28, 72, 76]), ints(r, [32, 36, 40, 44]));
            blit(canvas, r, target, source, [48, 56], Blend::Rop(rop));
        }
        _ => {
            // ALPHABLEND
            let blend = Blend::Alpha { constant: r.u8(42).unwrap_or(255), per_pixel: r.u8(43).unwrap_or(0) & 1 != 0 };
            let (target, source) = (ints(r, [24, 28, 32, 36]), ints(r, [44, 48, 100, 104]));
            blit(canvas, r, target, source, [84, 92], blend);
        }
    }
}

/// One record.
fn record(canvas: &mut Canvas, kind: u32, r: Bytes) {
    // State, then paths, then drawing
    // Most records carry one point at offset 8
    let at = point(r, 8);
    match kind {
        // Window and viewport extents and origins
        9 => at.into_iter().for_each(|p| canvas.set_window_extent(p)),
        10 => at.into_iter().for_each(|p| canvas.set_window_origin(p)),
        11 => at.into_iter().for_each(|p| canvas.set_viewport_extent(p)),
        12 => at.into_iter().for_each(|p| canvas.set_viewport_origin(p)),
        17 => canvas.set_map_mode(r.u32(8).unwrap_or(MM_TEXT)),
        19 => canvas.set_polyfill(r.u32(8).unwrap_or(1)),
        20 => canvas.set_rop2(r.u32(8).unwrap_or(13)),
        22 => canvas.set_text_align(r.u32(8).unwrap_or(0)),
        24 => canvas.set_text_color(colorref(r.u32(8).unwrap_or(0))),
        27 => at.into_iter().for_each(|p| canvas.move_to(p)),
        54 => at.into_iter().for_each(|p| canvas.line_chain(&[p], false, true)),
        33 => canvas.save(),
        34 => canvas.restore(r.i32(8).unwrap_or(-1)),
        // SETWORLDTRANSFORM sets; MODIFYWORLDTRANSFORM has its mode at 32
        35 | 36 => {
            let x: Vec<f64> =
                (8..32usize).step_by(4).filter_map(|at| r.f32(at)).map(f64::from).filter(|v| v.is_finite()).collect();
            if let Ok(x) = <[f64; 6]>::try_from(x) {
                canvas.modify_world(x, if kind == 35 { 4 } else { r.u32(32).unwrap_or(0) });
            }
        }
        59 => canvas.begin_path(),
        60 => canvas.end_path(),
        61 => canvas.close_figure(),
        62 => canvas.paint_path(true, false),
        63 => canvas.paint_path(true, true),
        64 => canvas.paint_path(false, true),
        84 => text(canvas, r),
        37..=40 | 82 | 95 => object_record(canvas, kind, r),
        76 | 77 | 80 | 81 | 114 => bitmap_record(canvas, kind, r),
        _ => shape_record(canvas, kind, r),
    }
}

/// Device pixels per millimetre, from the device size at 72 and its millimetres at 80.
fn px_per_mm(bytes: Bytes) -> Option<Point> {
    let value = |at: usize| bytes.i32(at).filter(|&v| v > 0).map(f64::from);
    Some((value(72)? / value(80)?, value(76)? / value(84)?))
}

/// The frame from `rclFrame` (0.01 mm, through the device size) or the device bounds, then every record.
pub(super) fn parse(bytes: Bytes) -> Option<(Canvas, Option<Frame>)> {
    // Records that lie end the walk and keep what was drawn
    // Without a frame or bounds the drawing gives the size
    let header_len = bytes.u32(4)? as usize;
    let bounds = rect32(bytes, 8)?;
    let mut canvas = Canvas::new();
    let px = px_per_mm(bytes);
    if let Some(px) = px {
        canvas.set_device_mm(px);
    }
    let frame = match (rect32(bytes, 24), px) {
        // Device units, sized in points
        (Some([l, t, r, b]), Some((px, py))) if r > l && b > t => {
            let (sx, sy, k) = (px / 100.0, py / 100.0, 72.0 / 2540.0);
            Some(Frame { rect: [l * sx, t * sy, (r - l) * sx, (b - t) * sy], size: Some(((r - l) * k, (b - t) * k)) })
        }
        _ => {
            let [l, t, r, b] = bounds;
            (r > l && b > t).then_some(Frame { rect: [l, t, r - l, b - t], size: None })
        }
    };
    // Records follow the header: type, size (a multiple of 4), payload; EOF (14) ends the file
    let mut parsed = 0usize;
    let mut at = header_len.max(88);
    while !canvas.full {
        let (Some(kind), Some(size)) = (bytes.u32(at), bytes.u32(at.saturating_add(4))) else { break };
        let size = size as usize;
        if size < 8 || !size.is_multiple_of(4) {
            break;
        }
        // A record that lies about its size ends the parse
        let Some(rec) = bytes.slice(at, size) else { break };
        if kind == 14 {
            break;
        }
        record(&mut canvas, kind, rec);
        parsed = parsed.saturating_add(1);
        at = at.saturating_add(size);
    }
    (parsed > 0).then_some((canvas, frame))
}
