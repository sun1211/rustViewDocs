//! The drawing state shared by the WMF and EMF readers: mapping, objects, path bracket and the items drawn.

use std::f64::consts::PI;

use super::dib::Rgba;
use super::shapes::{Op, Point, cubics, rect};
use crate::js;

/// Items kept from one file; past the cap the parse stops and keeps what it has.
const MAX_ITEMS: usize = 200_000;
/// Object table slots (WMF handles, EMF object indices).
const MAX_OBJECTS: usize = 4096;
/// DC save-stack depth.
const MAX_STACK: usize = 1024;
/// Points in one record or one open path bracket.
pub(super) const MAX_PATH_OPS: usize = 2_000_000;
/// Bytes of path operations and pixels kept from one file.
const MAX_BYTES: usize = 256 * 1024 * 1024;

pub(super) const MM_TEXT: u32 = 1;
const MM_ISOTROPIC: u32 = 7;
pub(super) const MM_ANISOTROPIC: u32 = 8;
pub(super) const PS_NULL: u32 = 5;
pub(super) const PS_STYLE_MASK: u32 = 0x0f;
pub(super) const BS_SOLID: u32 = 0;
pub(super) const BS_NULL: u32 = 1;
const WINDING: u32 = 2;
const R2_NOP: u32 = 11;
pub(super) const PATCOPY: u32 = 0x00f0_0021;
const BLACKNESS: u32 = 0x0000_0042;
const WHITENESS: u32 = 0x00ff_0062;
const TA_UPDATECP: u32 = 1;

pub(super) type Color = [u8; 4];

const BLACK: Color = [0, 0, 0, 255];
const WHITE: Color = [255, 255, 255, 255];

/// `COLORREF` `0x00BBGGRR` as opaque RGBA.
pub(super) fn colorref(value: u32) -> Color {
    let [r, g, b, _] = value.to_le_bytes();
    [r, g, b, 255]
}

/// Affine transform in EMF `XFORM` order: `x' = x·m11 + y·m21 + dx`.
pub(super) type Xform = [f64; 6];
const IDENTITY: Xform = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// `a` then `b` in the row-vector convention.
fn multiply(a: Xform, b: Xform) -> Xform {
    // Two 2×2 parts and their offsets
    // The offset of `a` goes through `b`
    let [a11, a12, a21, a22, ax, ay] = a;
    let [b11, b12, b21, b22, bx, by] = b;
    [
        a11 * b11 + a12 * b21,
        a11 * b12 + a12 * b22,
        a21 * b11 + a22 * b21,
        a21 * b12 + a22 * b22,
        ax * b11 + ay * b21 + bx,
        ax * b12 + ay * b22 + by,
    ]
}

/// Window to viewport mapping plus the EMF world transform.
#[derive(Clone, Copy)]
pub(super) struct Mapping {
    pub(super) wo: Point,
    pub(super) we: Point,
    pub(super) vo: Point,
    pub(super) ve: Point,
    pub(super) mode: u32,
    world: Xform,
    px_mm: Point,
}

impl Mapping {
    /// The window to viewport scale of each axis.
    fn ratios(&self) -> Point {
        // Metric modes are fixed sizes
        // The others scale by window and viewport extents
        // Millimetres per logical unit of the metric modes, which have y up
        let millimetres = match self.mode {
            MM_TEXT => return (1.0, 1.0),
            2 => Some(0.1),
            3 => Some(0.01),
            4 => Some(0.254),
            5 => Some(0.0254),
            6 => Some(25.4 / 1440.0),
            _ => None,
        };
        if let Some(mm) = millimetres {
            return (mm * self.px_mm.0, -mm * self.px_mm.1);
        }
        let ratio = |n: f64, d: f64| if d == 0.0 { 1.0 } else { n / d };
        let (rx, ry) = (ratio(self.ve.0, self.we.0), ratio(self.ve.1, self.we.1));
        // Isotropic: one scale for both, keeping the direction of each
        if self.mode == MM_ISOTROPIC {
            let s = rx.abs().min(ry.abs());
            return (if rx < 0.0 { -s } else { s }, if ry < 0.0 { -s } else { s });
        }
        (rx, ry)
    }

    /// A logical point in device space: world transform, then window to viewport.
    pub(super) fn device(&self, p: Point) -> Point {
        // Row vector times matrix, plus the offsets
        // Then relative to the window origin
        let w = self.world;
        let (x, y) = (p.0 * w[0] + p.1 * w[2] + w[4], p.0 * w[1] + p.1 * w[3] + w[5]);
        let (sx, sy) = self.ratios();
        ((x - self.wo.0) * sx + self.vo.0, (y - self.wo.1) * sy + self.vo.1)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Pen {
    pub(super) style: u32,
    pub(super) width: f64,
    pub(super) color: Color,
}

#[derive(Clone, Copy)]
pub(super) struct Brush {
    pub(super) style: u32,
    pub(super) color: Color,
}

#[derive(Clone)]
pub(super) struct Font {
    pub(super) height: i32,
    pub(super) escapement: i32,
    pub(super) weight: i32,
    pub(super) italic: bool,
    pub(super) face: String,
}

pub(super) enum Object {
    Pen(Pen),
    Brush(Brush),
    Font(Font),
    /// Takes a slot and does nothing when selected.
    Other,
}

#[derive(Clone, Copy)]
pub(super) struct Stroke {
    pub(super) color: Color,
    pub(super) width: f64,
}

/// An item in device space, before it is put into the picture frame.
pub(super) enum Raw {
    Path { ops: Vec<Op>, fill: Option<Color>, stroke: Option<Stroke>, even_odd: bool },
    Bitmap { rect: [f64; 4], image: Rgba },
    Text { run: super::picture::TextRun, align: u32 },
}

/// What `SAVEDC` keeps.
#[derive(Clone)]
struct State {
    map: Mapping,
    pen: Pen,
    brush: Brush,
    even_odd: bool,
    nop: bool,
    font: Option<Font>,
    text_color: Color,
    text_align: u32,
}

pub(super) struct Canvas {
    pub(super) items: Vec<Raw>,
    state: State,
    pub(super) window_set: bool,
    pub(super) viewport_set: bool,
    /// A budget is used up: the parse stops.
    pub(super) full: bool,
    used: usize,
    saved: Vec<State>,
    objects: Vec<Option<Object>>,
    position: Point,
    in_path: bool,
    path: Vec<Op>,
}

impl Canvas {
    pub(super) fn new() -> Self {
        // Nothing is saved, selected or drawn yet
        // The mapping starts as the identity
        // A black pen, a white brush, text mode
        // 96 dots per inch until a file says otherwise
        let px_mm = 96.0 / 25.4;
        let map = Mapping {
            wo: (0.0, 0.0),
            we: (1.0, 1.0),
            vo: (0.0, 0.0),
            ve: (1.0, 1.0),
            mode: MM_TEXT,
            world: IDENTITY,
            px_mm: (px_mm, px_mm),
        };
        let state = State {
            map,
            pen: Pen { style: 0, width: 0.0, color: BLACK },
            brush: Brush { style: BS_SOLID, color: WHITE },
            even_odd: true,
            nop: false,
            font: None,
            text_color: BLACK,
            text_align: 0,
        };
        Self {
            items: Vec::new(),
            state,
            window_set: false,
            viewport_set: false,
            full: false,
            used: 0,
            saved: Vec::new(),
            objects: Vec::new(),
            position: (0.0, 0.0),
            in_path: false,
            path: Vec::new(),
        }
    }

    pub(super) fn map(&self) -> &Mapping {
        &self.state.map
    }

    /// Keeps an item unless the item or byte budget is used up.
    fn push(&mut self, raw: Raw) {
        // Past a budget nothing more is kept
        // Roughly the bytes held, so the budget follows paths and pixels
        let cost = match &raw {
            Raw::Path { ops, .. } => ops.len().saturating_mul(48),
            Raw::Bitmap { image, .. } => image.px.len(),
            Raw::Text { run, .. } => js::utf16_len(&run.text).saturating_mul(2).saturating_add(64),
        };
        if self.items.len() >= MAX_ITEMS || self.used.saturating_add(cost) > MAX_BYTES {
            self.full = true;
            return;
        }
        self.used = self.used.saturating_add(cost);
        self.items.push(raw);
    }

    pub(super) fn set_window_origin(&mut self, p: Point) {
        self.state.map.wo = p;
    }

    pub(super) fn set_window_extent(&mut self, e: Point) {
        self.state.map.we = e;
        self.window_set = true;
    }

    pub(super) fn set_viewport_origin(&mut self, p: Point) {
        self.state.map.vo = p;
    }

    pub(super) fn set_viewport_extent(&mut self, e: Point) {
        self.state.map.ve = e;
        self.viewport_set = true;
    }

    pub(super) fn set_map_mode(&mut self, mode: u32) {
        self.state.map.mode = mode;
    }

    /// Device pixels per millimetre for the metric modes; ignored unless both are positive.
    pub(super) fn set_device_mm(&mut self, px: Point) {
        if px.0 > 0.0 && px.1 > 0.0 && (px.0 + px.1).is_finite() {
            self.state.map.px_mm = px;
        }
    }

    /// The mapping a player sets up before it plays a WMF into a target.
    pub(super) fn play_into(&mut self, window: Option<[f64; 4]>, size: Point) {
        // With bounds, the window maps onto the target
        if let Some([x, y, w, h]) = window {
            let map = &mut self.state.map;
            (map.mode, map.wo, map.we, map.vo) = (MM_ANISOTROPIC, (x, y), (w, h), (0.0, 0.0));
        }
        self.state.map.ve = size;
    }

    pub(super) fn set_polyfill(&mut self, mode: u32) {
        self.state.even_odd = mode != WINDING;
    }

    pub(super) fn set_rop2(&mut self, mode: u32) {
        self.state.nop = mode == R2_NOP;
    }

    /// `SETWORLDTRANSFORM` and `MODIFYWORLDTRANSFORM`: 1 identity, 2 left, 3 right, 4 set.
    pub(super) fn modify_world(&mut self, x: Xform, mode: u32) {
        // An unknown mode changes nothing
        // Left and right name the side the new matrix is on
        let world = &mut self.state.map.world;
        match mode {
            1 => *world = IDENTITY,
            2 => *world = multiply(x, *world),
            3 => *world = multiply(*world, x),
            4 => *world = x,
            _ => {}
        }
    }

    /// Past the stack cap the parse stops: later restores could not match.
    pub(super) fn save(&mut self) {
        // The whole state is one value
        // The cap keeps a hostile file from growing the stack
        if self.saved.len() >= MAX_STACK {
            self.full = true;
            return;
        }
        self.saved.push(self.state.clone());
    }

    /// A negative `n` pops that many levels; a positive one restores that level.
    pub(super) fn restore(&mut self, n: i32) {
        // Levels above the restored one are dropped
        let n = i64::from(n);
        let level = if n < 0 { n.saturating_add(self.saved.len() as i64) } else { n.saturating_sub(1) };
        let Ok(level) = usize::try_from(level) else { return };
        // A level that was never saved changes nothing
        if let Some(state) = self.saved.get(level).cloned() {
            self.saved.truncate(level);
            self.state = state;
        }
    }

    /// Stores an object in an EMF slot, or in the lowest free WMF handle.
    pub(super) fn add_object(&mut self, slot: Option<u32>, object: Object) {
        // Freed handles are used again
        let index = match slot {
            Some(slot) => slot as usize,
            None => self.objects.iter().position(Option::is_none).unwrap_or(self.objects.len()),
        };
        // The table is capped
        if index >= MAX_OBJECTS {
            return;
        }
        if self.objects.len() <= index {
            self.objects.resize_with(index.saturating_add(1), || None);
        }
        if let Some(to) = self.objects.get_mut(index) {
            *to = Some(object);
        }
    }

    pub(super) fn delete_object(&mut self, index: u32) {
        if let Some(object) = self.objects.get_mut(index as usize) {
            *object = None;
        }
    }

    /// Selects an object; an index with the high bit set is a stock object.
    pub(super) fn select(&mut self, index: u32) {
        // Selecting an empty slot changes nothing
        // Each kind replaces its own current object
        if index & 0x8000_0000 != 0 {
            self.select_stock(index & 0x7fff_ffff);
            return;
        }
        match self.objects.get(index as usize).and_then(Option::as_ref) {
            Some(Object::Pen(pen)) => self.state.pen = *pen,
            Some(Object::Brush(brush)) => self.state.brush = *brush,
            Some(Object::Font(font)) => self.state.font = Some(font.clone()),
            _ => {}
        }
    }

    /// The stock brushes, pens and fonts.
    fn select_stock(&mut self, index: u32) {
        // An unknown stock number changes nothing
        // The stock fonts fall back to the default font
        let grey = |v: u8| Brush { style: BS_SOLID, color: [v, v, v, 255] };
        let pen = |style: u32, color: Color| Pen { style, width: 0.0, color };
        let state = &mut self.state;
        // White, light grey, grey, dark grey, black and null brushes; white, black and null pens
        match index {
            0 | 18 => state.brush = grey(255),
            1 => state.brush = grey(192),
            2 => state.brush = grey(128),
            3 => state.brush = grey(64),
            4 => state.brush = grey(0),
            5 => state.brush = Brush { style: BS_NULL, color: BLACK },
            6 => state.pen = pen(0, WHITE),
            7 | 19 => state.pen = pen(0, BLACK),
            8 => state.pen = pen(PS_NULL, BLACK),
            10..=17 => state.font = None,
            _ => {}
        }
    }

    fn map_op(&self, op: Op) -> Op {
        // Closing needs no point
        // Every point of the operation through the mapping
        let at = |p: Point| self.state.map.device(p);
        match op {
            Op::Move(p) => Op::Move(at(p)),
            Op::Line(p) => Op::Line(at(p)),
            Op::Cubic(a, b, c) => Op::Cubic(at(a), at(b), at(c)),
            Op::Close => Op::Close,
        }
    }

    fn fill_color(&self) -> Option<Color> {
        (self.state.brush.style == BS_SOLID).then_some(self.state.brush.color)
    }

    /// The pen as a stroke; a cosmetic pen (width 0) stays a hairline.
    fn stroke_pen(&self) -> Option<Stroke> {
        // A null pen draws nothing
        let pen = self.state.pen;
        if pen.style & PS_STYLE_MASK == PS_NULL {
            return None;
        }
        // The width grows with the world transform and the mapping
        let w = self.state.map.world;
        let determinant = (w[0] * w[3] - w[1] * w[2]).abs().sqrt();
        let (sx, sy) = self.state.map.ratios();
        let width = if pen.width == 0.0 { 0.0 } else { pen.width.abs() * determinant * (sx.abs() + sy.abs()) / 2.0 };
        Some(Stroke { color: pen.color, width })
    }

    fn push_path(&mut self, ops: impl IntoIterator<Item = Op>) {
        let room = MAX_PATH_OPS.saturating_sub(self.path.len());
        self.path.extend(ops.into_iter().take(room));
    }

    /// Draws logical-space operations with the current pen and brush, or appends them to the open path bracket.
    pub(super) fn shape(&mut self, ops: Vec<Op>, fill: bool, stroke: bool) {
        // Map first: a bracket keeps device space
        let ops: Vec<Op> = ops.into_iter().map(|op| self.map_op(op)).collect();
        // Inside a bracket the operations wait for FILLPATH or STROKEPATH
        if self.in_path {
            self.push_path(ops);
            return;
        }
        if self.state.nop {
            return;
        }
        let fill = if fill { self.fill_color() } else { None };
        let stroke = if stroke { self.stroke_pen() } else { None };
        if (fill.is_none() && stroke.is_none()) || ops.len() < 2 {
            return;
        }
        let even_odd = self.state.even_odd;
        self.push(Raw::Path { ops, fill, stroke, even_odd });
    }

    pub(super) fn move_to(&mut self, p: Point) {
        // A bracket records the move
        // The current point stays logical
        if self.in_path {
            let at = self.state.map.device(p);
            self.push_path([Op::Move(at)]);
        }
        self.position = p;
    }

    /// The start of a figure that continues from the current point: inside an open bracket it is already there.
    fn continuation(&self) -> Vec<Op> {
        if self.in_path && !self.path.is_empty() { Vec::new() } else { vec![Op::Move(self.position)] }
    }

    /// Lines from the current point through `points`.
    pub(super) fn line_chain(&mut self, points: &[Point], fill: bool, stroke: bool) {
        let mut ops = self.continuation();
        ops.extend(points.iter().map(|&p| Op::Line(p)));
        // The current point moves to the last one
        if let Some(&last) = points.last() {
            self.position = last;
        }
        self.shape(ops, fill, stroke);
    }

    /// `POLYBEZIER`: its own figure; the current point is unchanged.
    pub(super) fn bezier(&mut self, from: Point, points: &[Point]) {
        let mut ops = vec![Op::Move(from)];
        ops.extend(cubics(points));
        self.shape(ops, false, true);
    }

    /// `POLYBEZIERTO`: cubics from the current point, which moves to the last point.
    pub(super) fn bezier_to(&mut self, points: &[Point]) {
        // The same continuation rule as lines
        // The last point becomes current
        let mut ops = self.continuation();
        ops.extend(cubics(points));
        if let Some(&last) = points.last() {
            self.position = last;
        }
        self.shape(ops, false, true);
    }

    pub(super) fn poly(&mut self, points: &[Point], close: bool, fill: bool, stroke: bool) {
        // Polygons close, polylines do not
        // A move to the first point, lines to the rest
        let Some((&first, rest)) = points.split_first() else { return };
        let mut ops = vec![Op::Move(first)];
        ops.extend(rest.iter().map(|&p| Op::Line(p)));
        if close {
            ops.push(Op::Close);
        }
        self.shape(ops, fill, stroke);
    }

    pub(super) fn begin_path(&mut self) {
        self.in_path = true;
        self.path.clear();
    }

    pub(super) fn end_path(&mut self) {
        self.in_path = false;
    }

    pub(super) fn close_figure(&mut self) {
        if self.in_path {
            self.push_path([Op::Close]);
        }
    }

    /// Paints the bracketed path and empties it.
    pub(super) fn paint_path(&mut self, fill: bool, stroke: bool) {
        // A path needs at least two operations
        // The bracket is used up whether or not anything is painted
        let ops = std::mem::take(&mut self.path);
        if self.state.nop {
            return;
        }
        let fill = if fill { self.fill_color() } else { None };
        let stroke = if stroke { self.stroke_pen() } else { None };
        if ops.len() < 2 || (fill.is_none() && stroke.is_none()) {
            return;
        }
        let even_odd = self.state.even_odd;
        self.push(Raw::Path { ops, fill, stroke, even_odd });
    }

    /// Fills a logical rectangle with a colour.
    fn fill_rect(&mut self, x: f64, y: f64, w: f64, h: f64, color: Color) {
        let ops = rect(x, y, x + w, y + h).into_iter().map(|op| self.map_op(op)).collect();
        self.push(Raw::Path { ops, fill: Some(color), stroke: None, even_odd: true });
    }

    /// Raster operations without a source: `PATCOPY` uses the brush, the others fill black or white.
    pub(super) fn sourceless(rop: u32) -> bool {
        matches!(rop, PATCOPY | BLACKNESS | WHITENESS)
    }

    pub(super) fn fill_rop(&mut self, [x, y, w, h]: [f64; 4], rop: u32) {
        // The brush fill may be absent
        // Only the source-less operations fill; the rest need a bitmap
        let color = match rop {
            PATCOPY => self.fill_color(),
            BLACKNESS => Some(BLACK),
            WHITENESS => Some(WHITE),
            _ => None,
        };
        if let Some(color) = color {
            self.fill_rect(x, y, w, h, color);
        }
    }

    pub(super) fn set_text_color(&mut self, color: Color) {
        self.state.text_color = color;
    }

    pub(super) fn set_text_align(&mut self, align: u32) {
        self.state.text_align = align;
    }

    /// Text at a logical point with the selected font, colour and alignment.
    pub(super) fn text(&mut self, at: Point, text: String) {
        // `TA_UPDATECP` starts at the current point
        // Without a font the defaults apply
        // Bad numbers from a hostile mapping drop the run
        // Text inside a path bracket (as outlines) is not supported
        if text.is_empty() || self.in_path {
            return;
        }
        let at = if self.state.text_align & TA_UPDATECP != 0 { self.position } else { at };
        let font = self.state.font.as_ref();
        let (height, escapement, weight) = font.map_or((0, 0, 400), |f| (f.height, f.escapement, f.weight));
        // Height 0 is the default font of 16 logical units
        let height = if height == 0 { 16.0 } else { f64::from(height) };
        let map = &self.state.map;
        let origin = map.device(at);
        // The direction of the baseline and the size come through the mapping, rotation and scale included
        let base = map.device((at.0 + 1.0, at.1));
        let angle = js::atan2(base.1 - origin.1, base.0 - origin.0) - ((f64::from(escapement) / 10.0) * PI) / 180.0;
        let top = map.device((at.0, at.1 + height.abs()));
        let size = js::hypot(top.0 - origin.0, top.1 - origin.1);
        if !(origin.0 + origin.1 + size).is_finite() || size <= 0.0 {
            return;
        }
        let face = font.map_or("", |f| f.face.as_str());
        let run = super::picture::TextRun {
            text,
            x: origin.0,
            y: origin.1,
            size,
            cell: height > 0.0,
            font: if face.is_empty() { "Arial".to_owned() } else { face.to_owned() },
            bold: weight >= 600,
            italic: font.is_some_and(|f| f.italic),
            color: self.state.text_color,
            angle: if angle.is_finite() { angle } else { 0.0 },
            halign: super::picture::TextAlign::Left,
            valign: super::picture::VerticalAlign::Top,
        };
        let align = self.state.text_align;
        self.push(Raw::Text { run, align });
    }

    /// A bitmap stretched into a logical rectangle; negative extents mirror it.
    pub(super) fn bitmap(&mut self, [x, y, w, h]: [f64; 4], mut image: Rgba) {
        // Both corners through the mapping
        // A flipped corner order mirrors the pixels
        let a = self.state.map.device((x, y));
        let b = self.state.map.device((x + w, y + h));
        image.flip(a.0 > b.0, a.1 > b.1);
        let rect = [a.0.min(b.0), a.1.min(b.1), (b.0 - a.0).abs(), (b.1 - a.1).abs()];
        self.push(Raw::Bitmap { rect, image });
    }
}
