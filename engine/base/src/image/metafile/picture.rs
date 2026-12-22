//! The parsed picture and its scene items.

use std::sync::Arc;

use vd_contracts::Bitmap;

use super::bytes::Bytes;
use super::canvas::{Canvas, Color, Raw, Stroke};
use super::shapes::{Op, Point};
use super::{emf, wmf};
use crate::js;
use crate::scene::{
    Anchor, BoxPt, FontSpec, ImageItem, ItemKind, Paint, PathItem, SceneItem, TextItem, translate_path,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerticalAlign {
    Top,
    Baseline,
    Bottom,
}

/// A run of text.
#[derive(Clone, Debug, PartialEq)]
pub struct TextRun {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub size: f64,
    /// The size is a cell height, which includes the internal leading.
    pub cell: bool,
    pub font: String,
    pub bold: bool,
    pub italic: bool,
    pub color: [u8; 4],
    /// Radians.
    pub angle: f64,
    pub halign: TextAlign,
    pub valign: VerticalAlign,
}

/// A path, bitmap or text run in picture units.
#[derive(Clone, Debug, PartialEq)]
pub enum MetaItem {
    Path { d: String, fill: Option<[u8; 4]>, stroke: Option<([u8; 4], f64)>, even_odd: bool },
    Bitmap { rect: [f64; 4], image: Bitmap },
    Text(TextRun),
}

/// A parsed metafile: its size in its own units (points for placeable WMF and EMF frames) and its items.
#[derive(Clone, Debug, PartialEq)]
pub struct MetaPicture {
    pub width: f64,
    pub height: f64,
    pub items: Vec<MetaItem>,
}

/// The picture frame in device units and, when the file states one, its size in picture units.
pub(super) struct Frame {
    pub(super) rect: [f64; 4],
    pub(super) size: Option<Point>,
}

/// Whether the bytes start like a WMF or an EMF.
#[must_use]
pub fn is_metafile(bytes: &[u8]) -> bool {
    emf::is_emf(Bytes(bytes)) || wmf::is_wmf(Bytes(bytes))
}

/// Parses a WMF or EMF; `None` when it is not one or has no readable record.
#[must_use]
pub fn parse_metafile(bytes: &[u8]) -> Option<MetaPicture> {
    // A file with no readable record gives nothing
    // EMF is told apart first: its signature is unambiguous
    let data = Bytes(bytes);
    let parsed: Option<(Canvas, Option<Frame>)> = match () {
        () if emf::is_emf(data) => emf::parse(data),
        () if wmf::is_wmf(data) => wmf::parse(data),
        () => None,
    };
    parsed.map(|(canvas, frame)| build(canvas.items, frame))
}

/// Bounding box `[x0, y0, x1, y1]` over the finite points of the output.
fn bounding_box(raw: &[Raw]) -> Option<[f64; 4]> {
    // Points that are not finite are left out
    // Every kind of item counts
    let mut found: Option<[f64; 4]> = None;
    let mut grow = |p: Point| {
        if (p.0 + p.1).is_finite() {
            let [x0, y0, x1, y1] = found.unwrap_or([p.0, p.1, p.0, p.1]);
            found = Some([x0.min(p.0), y0.min(p.1), x1.max(p.0), y1.max(p.1)]);
        }
    };
    for item in raw {
        match item {
            Raw::Path { ops, .. } => {
                for op in ops {
                    match *op {
                        Op::Move(p) | Op::Line(p) => grow(p),
                        Op::Cubic(a, b, c) => [a, b, c].into_iter().for_each(&mut grow),
                        Op::Close => {}
                    }
                }
            }
            // Bitmaps count both corners, text its reference point
            Raw::Bitmap { rect: [x, y, w, h], .. } => [(*x, *y), (x + w, y + h)].into_iter().for_each(&mut grow),
            Raw::Text { run, .. } => grow((run.x, run.y)),
        }
    }
    found
}

/// The map from device units to picture units.
struct Placement {
    origin: Point,
    sx: f64,
    sy: f64,
}

impl Placement {
    fn point(&self, p: Point) -> Point {
        // Into the frame, then to picture units
        ((p.0 - self.origin.0) * self.sx, (p.1 - self.origin.1) * self.sy)
    }

    /// Path data in picture units, three decimals.
    fn path_data(&self, ops: &[Op]) -> String {
        // `M`, `L` and `C` with their numbers, `Z` alone
        // Operations are separated by one space
        let number = |v: f64| js::number_to_string(js::round(v * 1000.0) / 1000.0);
        let pair = |p: Point| {
            let (x, y) = self.point(p);
            format!("{} {}", number(x), number(y))
        };
        let parts: Vec<String> = ops
            .iter()
            .map(|op| match *op {
                Op::Close => "Z".to_owned(),
                Op::Move(p) => format!("M{}", pair(p)),
                Op::Line(p) => format!("L{}", pair(p)),
                Op::Cubic(a, b, c) => format!("C{} {} {}", pair(a), pair(b), pair(c)),
            })
            .collect();
        parts.join(" ")
    }
}

/// `Math.min` and `Math.max`: not a number wins.
fn pick(a: f64, b: f64, choose: fn(f64, f64) -> f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { choose(a, b) }
}

/// Maps device-space output into the frame, or into the drawing's bounding box when there is no usable frame.
fn build(raw: Vec<Raw>, frame: Option<Frame>) -> MetaPicture {
    // Without a frame the output is measured
    // A frame only counts with a finite, positive size
    let frame = frame.filter(|f| f.rect.iter().all(|v| v.is_finite()) && f.rect[2] > 0.0 && f.rect[3] > 0.0);
    let (rect, size) = match frame {
        Some(f) => (f.rect, f.size.unwrap_or((f.rect[2], f.rect[3]))),
        None => {
            let Some([x0, y0, x1, y1]) = bounding_box(&raw) else {
                return MetaPicture { width: 0.0, height: 0.0, items: Vec::new() };
            };
            ([x0, y0, x1 - x0, y1 - y0], (x1 - x0, y1 - y0))
        }
    };
    let placement = Placement {
        origin: (rect[0], rect[1]),
        sx: if rect[2] > 0.0 { size.0 / rect[2] } else { 1.0 },
        sy: if rect[3] > 0.0 { size.1 / rect[3] } else { 1.0 },
    };
    // No stroke is wider than the diagonal of the picture: that would be a mapping artefact
    let diagonal = js::hypot(size.0, size.1);
    let items = raw.into_iter().filter_map(|item| place(item, &placement, diagonal)).collect();
    let finite = |v: f64| if v.is_finite() { v } else { 0.0 };
    MetaPicture { width: finite(size.0), height: finite(size.1), items }
}

/// One device-space item in picture units; `None` when it cannot be drawn.
fn place(item: Raw, placement: &Placement, diagonal: f64) -> Option<MetaItem> {
    // A path with bad numbers is left out
    // Bitmaps keep their pixels
    // Text is sized by the vertical scale
    // Then the alignment of the run
    match item {
        Raw::Path { ops, fill, stroke, even_odd } => {
            let d = placement.path_data(&ops);
            if ops.len() < 2 || d.contains("NaN") || d.contains("Infinity") {
                return None;
            }
            let scale = |s: Stroke| {
                let width = pick(diagonal, (s.width * (placement.sx + placement.sy)) / 2.0, f64::min);
                (s.color, width)
            };
            Some(MetaItem::Path { d, fill, stroke: stroke.map(scale), even_odd })
        }
        Raw::Bitmap { rect: [x, y, w, h], image } => {
            let (x, y) = placement.point((x, y));
            let image = Bitmap { width: image.width, height: image.height, rgba: Arc::from(image.px) };
            Some(MetaItem::Bitmap { rect: [x, y, w * placement.sx, h * placement.sy], image })
        }
        Raw::Text { mut run, align } => {
            (run.x, run.y) = placement.point((run.x, run.y));
            run.size *= placement.sy.abs();
            // The TA_* flags
            run.halign = match align & 6 {
                2 => TextAlign::Right,
                6 => TextAlign::Center,
                _ => TextAlign::Left,
            };
            run.valign = match align & 24 {
                8 => VerticalAlign::Bottom,
                24 => VerticalAlign::Baseline,
                _ => VerticalAlign::Top,
            };
            (run.size > 0.0 && (run.x + run.y).is_finite()).then_some(MetaItem::Text(run))
        }
    }
}

/// `#rrggbb`, with the alpha appended when not opaque.
fn hex(color: Color) -> String {
    let [r, g, b, a] = color;
    let alpha = if a < 255 { format!("{a:02x}") } else { String::new() };
    format!("#{r:02x}{g:02x}{b:02x}{alpha}")
}

/// Scales path data about the origin. It holds only absolute M, L, C and Z, so numbers alternate x, y.
fn scale_xy(d: &str, kx: f64, ky: f64) -> String {
    // The factor alternates with every number
    // Everything that is not a number is copied
    let mut out = String::with_capacity(d.len());
    let mut x_next = true;
    let mut rest = d;
    // A number runs until a space or a command letter; "e" belongs to it
    let starts = |c: char| c.is_ascii_digit() || c == '-' || c == '.';
    while let Some(from) = rest.find(starts) {
        let (before, number) = rest.split_at(from);
        out.push_str(before);
        let len = number.find(|c: char| !(starts(c) || c == 'e' || c == '+')).unwrap_or(number.len());
        let (token, tail) = number.split_at(len);
        let factor = if x_next { kx } else { ky };
        x_next = !x_next;
        out.push_str(&js::number_to_string(js::round(js::to_number(token) * factor * 1000.0) / 1000.0));
        rest = tail;
    }
    out.push_str(rest);
    out
}

fn text_item(run: &TextRun, frame: BoxPt, kx: f64, ky: f64) -> ItemKind {
    // The baseline depends on where the point sits
    // Alignment becomes the anchor
    // A turned run turns about its reference point
    // A cell height includes the internal leading: the em is about 80 % of it
    let size = if run.cell { run.size * 0.8 } else { run.size } * ky;
    let (x, top) = (frame.x + run.x * kx, frame.y + run.y * ky);
    let y = match run.valign {
        VerticalAlign::Top => top + size * 0.9,
        VerticalAlign::Bottom => top - size * 0.2,
        VerticalAlign::Baseline => top,
    };
    let turned = run.angle != 0.0;
    ItemKind::Text(TextItem {
        x,
        y,
        text: run.text.clone(),
        font: FontSpec { family: run.font.clone(), size, bold: run.bold, italic: run.italic },
        color: hex(run.color),
        width: size * 0.5 * js::utf16_len(&run.text) as f64,
        underline: false,
        strike: false,
        anchor: match run.halign {
            TextAlign::Right => Some(Anchor::End),
            TextAlign::Center => Some(Anchor::Middle),
            TextAlign::Left => None,
        },
        stretch: None,
        tracking: None,
        underline_style: None,
        underline_color: None,
        rotate: turned.then(|| (run.angle * 180.0) / std::f64::consts::PI),
        origin: turned.then_some((x, top)),
    })
}

/// Scene items that draw a picture stretched into `frame` (points).
#[must_use]
pub fn metafile_items(picture: &MetaPicture, frame: BoxPt) -> Vec<SceneItem> {
    // Each item through the same box mapping
    // Bitmaps are drawn from their decoded pixels
    // An empty picture draws nothing
    if !(picture.width > 0.0 && picture.height > 0.0) {
        return Vec::new();
    }
    let (kx, ky) = (frame.w / picture.width, frame.h / picture.height);
    let k = (kx + ky) / 2.0;
    let item = |it: &MetaItem| -> ItemKind {
        match it {
            // Stroke widths use the mean scale, and hairlines stay visible
            MetaItem::Path { d, fill, stroke, .. } => ItemKind::Path(PathItem {
                d: translate_path(&scale_xy(d, kx, ky), frame.x, frame.y),
                fill: fill.map(|c| Paint::Color(hex(c))),
                stroke: stroke.map(|(c, _)| hex(c)),
                stroke_width: stroke.map(|(_, width)| pick(0.25, width * k, f64::max)),
                dash: false,
            }),
            MetaItem::Bitmap { rect: [x, y, w, h], image } => ItemKind::Image(ImageItem {
                x: frame.x + x * kx,
                y: frame.y + y * ky,
                w: w * kx,
                h: h * ky,
                mime: "image/x-rgba".to_owned(),
                bytes: Arc::from(Vec::new()),
                crop: None,
                flip_h: false,
                flip_v: false,
                alpha: None,
                pixels: Some(image.clone()),
            }),
            MetaItem::Text(run) => text_item(run, frame, kx, ky),
        }
    };
    picture.items.iter().map(|it| item(it).into()).collect()
}
