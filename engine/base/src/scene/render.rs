//! A scene rasterised to a bitmap (`$SRC` `scene/render-scene.ts`): scale and tiles, paper themes, per-shape
//! animation state, text from TrueType outlines and pictures through the shared cache.

// Pixel loops over sizes that are checked first: indexes stay inside the buffers they were computed from
// A negated comparison is how NaN is turned away, as the TypeScript does it
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing, clippy::neg_cmp_op_on_partial_ord)]

use std::f64::consts::{PI, SQRT_2};
use std::sync::{Arc, Mutex, PoisonError};

use vd_contracts::{Bitmap, CancelToken, PaperTheme};

use super::paper::{map_color, paper_colors};
use super::tint::tint_item;
use super::{
    Anchor, BoxPt, Glow, ImageItem, ItemKind, MaskKind, Paint, Reflection, Scene, SceneItem, Shadow, ShapeMask,
    ShapeState, TextItem, UnderlineStyle,
};
use crate::fonts::db::FontDb;
use crate::fonts::truetype::{Outline, Point};
use crate::image::{JpegScale, MAX_IMAGE_PIXELS, Owner, PictureCache, Scope, decode_image, reduction_for};
use crate::js;
use crate::raster::canvas::{Canvas, ClipBox, MAX_CANVAS_PIXELS, Paint as Painter, Placement, Rgba, parse_color};
use crate::raster::path::{Polyline, Transform, flatten_path, numbers};
use crate::raster::reduce::ReducedCopies;
use crate::raster::{jmax, jmin};

/// Byte budget of the picture cache when the host gives none.
pub const DEFAULT_PICTURE_BYTES: u64 = 256 * 1024 * 1024;
/// Largest shadow mask in pixels; a bigger shadow is drawn sharp.
const MAX_SHADOW_PIXELS: f64 = 8_000_000.0;
/// Largest blur radius in pixels. `$SRC` has none, and a huge radius from a document hangs it.
const MAX_BLUR_RADIUS: f64 = 4096.0;

/// Why a render gave no bitmap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RenderError {
    #[error("cancelled")]
    Cancelled,
    #[error("bitmap too large")]
    TooLarge,
}

/// What to render and how.
pub struct RenderOptions<'a> {
    /// Device pixels per point.
    pub scale: f64,
    /// The part of the scene (a tile); `None` is all of it.
    pub area: Option<BoxPt>,
    pub paper: PaperTheme,
    /// Animation state per shape; shapes without one are fully visible.
    pub state: Option<&'a dyn Fn(u32) -> Option<ShapeState>>,
    pub cancel: Option<&'a CancelToken>,
}

impl RenderOptions<'_> {
    /// The whole scene on light paper.
    #[must_use]
    pub fn at(scale: f64) -> Self {
        Self { scale, area: None, paper: PaperTheme::Light, state: None, cancel: None }
    }
}

type Decoder = dyn Fn(&[u8], JpegScale) -> Option<Bitmap> + Send + Sync;

/// One document's view of the engine's picture cache: what it stores is given back when it is released.
pub struct ImageCache {
    pictures: Arc<Mutex<PictureCache>>,
    scope: Mutex<Scope>,
    decode: Box<Decoder>,
    /// Whether a JPEG drawn small is decoded at reduced size.
    reduced_decode: bool,
}

impl Default for ImageCache {
    fn default() -> Self {
        Self::new(Arc::new(Mutex::new(PictureCache::new(DEFAULT_PICTURE_BYTES))), true)
    }
}

impl ImageCache {
    #[must_use]
    pub fn new(pictures: Arc<Mutex<PictureCache>>, reduced_decode: bool) -> Self {
        let decode = |bytes: &[u8], scale| decode_image(bytes, MAX_IMAGE_PIXELS, scale);
        Self::with_decoder(pictures, reduced_decode, Box::new(decode))
    }

    /// With a decoder of the caller's own (tests count its calls).
    #[must_use]
    pub fn with_decoder(pictures: Arc<Mutex<PictureCache>>, reduced_decode: bool, decode: Box<Decoder>) -> Self {
        Self { pictures, scope: Mutex::default(), decode, reduced_decode }
    }

    fn keep(&self, owner: &Owner, tag: &str, make: impl FnOnce() -> Option<Bitmap>) -> Option<Bitmap> {
        let mut scope = self.scope.lock().unwrap_or_else(PoisonError::into_inner);
        let mut pictures = self.pictures.lock().unwrap_or_else(PoisonError::into_inner);
        pictures.keep(owner, tag, Some(&mut scope), make)
    }

    /// Decodes once per picture and reduction while it is kept; `None` when it cannot be decoded.
    #[must_use]
    pub fn get(&self, bytes: &Owner, scale: JpegScale) -> Option<Bitmap> {
        if scale == JpegScale::Full {
            return self.keep(bytes, "decode", || (self.decode)(bytes, scale));
        }
        // A full picture already decoded serves every size
        // A reduced decode is kept under its own tag
        let full = self.pictures.lock().unwrap_or_else(PoisonError::into_inner).peek(bytes, "decode");
        full.or_else(|| {
            let tag = format!("decode/{}", scale.denominator());
            self.keep(bytes, &tag, || (self.decode)(bytes, scale))
        })
    }

    /// The reduction to decode a picture at when drawn into `w` × `h` device pixels.
    #[must_use]
    pub fn reduction_for(&self, bytes: &[u8], w: f64, h: f64, crop: [f64; 4]) -> JpegScale {
        if self.reduced_decode { reduction_for(bytes, w, h, crop) } else { JpegScale::Full }
    }

    /// Where the reduced copies of the picture made from `owner` under `tag` are kept.
    #[must_use]
    pub fn copies<'a>(&'a self, owner: &'a Owner, tag: String) -> Copies<'a> {
        Copies { images: self, owner, tag }
    }

    /// Drops what this document kept; the rest of the shared cache stays.
    pub fn release(&self) {
        let mut scope = self.scope.lock().unwrap_or_else(PoisonError::into_inner);
        self.pictures.lock().unwrap_or_else(PoisonError::into_inner).forget(&mut scope);
    }
}

/// A closed document gives its pictures back at once, whatever its kind: the shared cache outlives it.
impl Drop for ImageCache {
    fn drop(&mut self) {
        self.release();
    }
}

/// The reduced copies of one picture, inside the same budget.
pub struct Copies<'a> {
    images: &'a ImageCache,
    owner: &'a Owner,
    tag: String,
}

impl ReducedCopies for Copies<'_> {
    fn reduced(&self, bx: u32, by: u32, make: &dyn Fn() -> Bitmap) -> Bitmap {
        let tag = format!("{}|reduce:{bx},{by}", self.tag);
        self.images.keep(self.owner, &tag, || Some(make())).unwrap_or_else(make)
    }
}

/// What the items of one render share.
struct Context<'a> {
    paper: PaperTheme,
    fonts: &'a FontDb,
    images: &'a ImageCache,
}

/// Whether a device pixel shows: the clip rectangle and mask of an animated shape.
type Inside = dyn Fn(f64, f64) -> bool;

/// How an item is drawn: its transform, opacity and visibility.
#[derive(Clone)]
struct View {
    t: Transform,
    opacity: f64,
    inside: Option<std::rc::Rc<Inside>>,
}

/// Rasterises a scene.
///
/// # Errors
/// [`RenderError`] when cancelled or when the bitmap would be larger than [`MAX_CANVAS_PIXELS`].
pub fn rasterise_scene(
    scene: &Scene,
    options: &RenderOptions,
    fonts: &FontDb,
    images: &ImageCache,
) -> Result<Bitmap, RenderError> {
    let area = options.area.unwrap_or(BoxPt { x: 0.0, y: 0.0, w: scene.width, h: scene.height });
    let scale = options.scale;
    // Rounded up so nothing is cut
    let w = jmax(1.0, (area.w * scale).ceil());
    let h = jmax(1.0, (area.h * scale).ceil());
    if !(w * h <= MAX_CANVAS_PIXELS as f64) {
        return Err(RenderError::TooLarge);
    }
    let paper = options.paper;
    let background = scene.background.as_deref().filter(|b| !b.is_empty());
    let background = background.map_or_else(|| paper_colors(paper).0.to_owned(), |b| map_color(b, paper));
    let mut canvas = Canvas::new(w as usize, h as usize, Some(parse_color(&background, 1.0)));
    // Scene points to device pixels, shifted by the tile origin
    let base = Transform { a: scale, b: 0.0, c: 0.0, d: scale, e: -area.x * scale, f: -area.y * scale };
    let context = Context { paper, fonts, images };
    for (index, item) in scene.items.iter().enumerate() {
        // Looked at every 200 items: rendering does not yield
        if (index + 1) % 200 == 0 && options.cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(RenderError::Cancelled);
        }
        let state = item.shape.and_then(|shape| options.state.and_then(|state| state(shape)));
        if state.as_ref().is_some_and(|s| !s.visible || s.opacity <= 0.0) {
            continue;
        }
        draw_shape(&mut canvas, item, state.as_ref(), base, &context);
    }
    Ok(Bitmap { width: w as u32, height: h as u32, rgba: canvas.rgba.into() })
}

/// One item with its animation state: offset, scale and turn about the shape box, clip, mask and tints.
fn draw_shape(c: &mut Canvas, item: &SceneItem, state: Option<&ShapeState>, base: Transform, context: &Context) {
    let shape_box = state.and_then(|s| s.shape_box).unwrap_or_else(|| item_box(item));
    let t = state.map_or(base, |s| compose(base, shape_matrix(s, shape_box)));
    // A clipped item paints only inside the device box of the four corners of its clip
    if let Some(clip) = item.clip {
        let corners = [(0.0, 0.0), (0.0, 1.0), (1.0, 0.0), (1.0, 1.0)];
        let points = corners.map(|(i, j)| t.apply(clip.x + i * clip.w, clip.y + j * clip.h));
        let low = |of: [f64; 4]| of.into_iter().fold(f64::INFINITY, jmin);
        let high = |of: [f64; 4]| of.into_iter().fold(f64::NEG_INFINITY, jmax);
        let (xs, ys) = (points.map(|p| p.0), points.map(|p| p.1));
        c.clip_box =
            Some(ClipBox { x0: low(xs).floor(), y0: low(ys).floor(), x1: high(xs).ceil(), y1: high(ys).ceil() });
    }
    // The animation clip and mask test each pixel
    let inside = state.filter(|s| s.clip.is_some() || s.mask.is_some()).map(|s| visibility(s, shape_box, t));
    // The tints recolour a copy; the scene is untouched
    let view = View { t, opacity: state.map_or(1.0, |s| s.opacity), inside };
    let tinted = state.filter(|s| !s.tints.is_empty()).map(|s| tint_item(item, &s.tints));
    draw_with_effects(c, tinted.as_ref().unwrap_or(item), &view, context);
    c.clip_box = None;
}

/// The box of an item in scene points, for animation pivots and wipes.
fn item_box(item: &SceneItem) -> BoxPt {
    // Each primitive has its own box
    match &item.kind {
        ItemKind::Rect(r) => BoxPt { x: r.x, y: r.y, w: r.w, h: r.h },
        ItemKind::Image(i) => BoxPt { x: i.x, y: i.y, w: i.w, h: i.h },
        ItemKind::Line(l) => {
            BoxPt { x: jmin(l.x1, l.x2), y: jmin(l.y1, l.y2), w: (l.x2 - l.x1).abs(), h: (l.y2 - l.y1).abs() }
        }
        ItemKind::Text(t) => BoxPt { x: t.x, y: t.y - t.font.size, w: t.width, h: t.font.size * 1.2 },
        // Paths are measured from their points
        ItemKind::Path(p) => path_box(&p.d),
    }
}

/// The box of the coordinate pairs of path data (control points included).
fn path_box(d: &str) -> BoxPt {
    let numbers = numbers(d);
    let (mut x0, mut y0) = (f64::INFINITY, f64::INFINITY);
    let (mut x1, mut y1) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    // Plain comparisons skip a NaN
    for &[x, y] in numbers.as_chunks::<2>().0.iter().take(10_000) {
        x0 = if x < x0 { x } else { x0 };
        x1 = if x > x1 { x } else { x1 };
        y0 = if y < y0 { y } else { y0 };
        y1 = if y > y1 { y } else { y1 };
    }
    // No points: an empty box at the origin
    if x0.is_finite() { BoxPt { x: x0, y: y0, w: x1 - x0, h: y1 - y0 } } else { BoxPt::default() }
}

/// `m2` first, then `m1`.
// Columns of m2 mapped through m1
fn compose(m1: Transform, m2: Transform) -> Transform {
    Transform {
        a: m1.a * m2.a + m1.c * m2.b,
        b: m1.b * m2.a + m1.d * m2.b,
        c: m1.a * m2.c + m1.c * m2.d,
        // Both columns of the linear part
        d: m1.b * m2.c + m1.d * m2.d,
        // Translations are added
        e: m1.a * m2.e + m1.c * m2.f + m1.e,
        f: m1.b * m2.e + m1.d * m2.f + m1.f,
    }
}

/// The inverse; the identity when there is none (a zero scale).
fn invert(m: Transform) -> Transform {
    // Determinant of the 2 × 2 part
    let det = m.a * m.d - m.b * m.c;
    if det == 0.0 || det.is_nan() {
        return Transform { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };
    }
    Transform {
        // Adjugate over determinant, then the translation
        a: m.d / det,
        b: -m.b / det,
        c: -m.c / det,
        d: m.a / det,
        e: (m.c * m.f - m.d * m.e) / det,
        f: (m.b * m.e - m.a * m.f) / det,
    }
}

/// A turn of `degrees` about `centre`, then a move by `shift`, after scaling by `scale`.
fn turn(degrees: f64, scale: (f64, f64), centre: (f64, f64), shift: (f64, f64)) -> Transform {
    // Degrees to radians, clockwise in y-down space
    let r = (degrees * PI) / 180.0;
    let (cos, sin) = (js::cos(r), js::sin(r));
    let (a, b, c, d) = (cos * scale.0, sin * scale.0, -sin * scale.1, cos * scale.1);
    let (cx, cy) = centre;
    Transform { a, b, c, d, e: cx + shift.0 - (a * cx + c * cy), f: cy + shift.1 - (b * cx + d * cy) }
}

/// The animation matrix in scene points, about the centre of the box.
fn shape_matrix(state: &ShapeState, shape_box: BoxPt) -> Transform {
    let centre = (shape_box.x + shape_box.w / 2.0, shape_box.y + shape_box.h / 2.0);
    turn(state.rotate, (state.sx, state.sy), centre, (state.dx, state.dy))
}

/// A fixed hash of a cell index to 0..1, so dissolve and random bars do not flicker between frames.
fn hash01(i: f64, j: f64) -> f64 {
    let (i, j) = (js::to_i32(i), js::to_i32(j));
    // Two large primes mix the indexes
    let mut h = (i.wrapping_mul(73_856_093) ^ j.wrapping_mul(19_349_663)).cast_unsigned();
    h = (h ^ (h >> 13)).wrapping_mul(0x5bd1_e995);
    f64::from(h ^ (h >> 15)) / 4_294_967_296.0
}

/// Whether a point of shape space (0..1 across the box) is revealed by the mask.
fn mask_has(m: &ShapeMask, u: f64, v: f64) -> bool {
    let f = jmin(1.0, jmax(0.0, m.frac));
    let (dx, dy) = (u - 0.5, v - 0.5);
    // Shapes that open from the centre, or close towards it when inward
    let radial = |r: f64| if m.inward { r >= 1.0 - f } else { r <= f };
    match m.kind {
        MaskKind::Box => radial(jmax(dx.abs(), dy.abs()) * 2.0),
        MaskKind::Circle => radial(js::hypot(dx, dy) * SQRT_2),
        MaskKind::Diamond => radial(dx.abs() + dy.abs()),
        MaskKind::Plus => radial(jmin(dx.abs(), dy.abs()) * 2.0),
        MaskKind::Split => radial(if m.vertical { dx.abs() } else { dy.abs() } * 2.0),
        MaskKind::Wheel | MaskKind::Wedge => {
            // The angle clockwise from 12 o'clock, in turns
            let a = (js::atan2(dx, -dy) / (2.0 * PI) + 1.0) % 1.0;
            if m.kind == MaskKind::Wedge {
                return jmin(a, 1.0 - a) * 2.0 <= f;
            }
            let sector = 1.0 / f64::from(m.spokes.unwrap_or(1).max(1));
            (a % sector) / sector <= f
        }
        // Six slats
        MaskKind::Blinds => (if m.vertical { u } else { v } * 6.0) % 1.0 <= f,
        MaskKind::Checker => {
            // 8 × 8 squares, alternate rows half a square later
            let (along, across) = if m.vertical { (v, u) } else { (u, v) };
            let offset = ((across * 8.0).floor() % 2.0) * 0.5;
            (along * 8.0 + offset) % 1.0 <= f
        }
        MaskKind::Bars => hash01((if m.vertical { u } else { v } * 240.0).floor(), 0.0) <= f,
        MaskKind::Dissolve => hash01((u * 48.0).floor(), (v * 48.0).floor()) <= f,
    }
}

/// The device-space test of a shape's clip rectangle and mask; both move with the shape.
fn visibility(state: &ShapeState, shape_box: BoxPt, t: Transform) -> std::rc::Rc<Inside> {
    let inverse = invert(t);
    let or_one = |v: f64| if v == 0.0 || v.is_nan() { 1.0 } else { v };
    let (w, h) = (or_one(shape_box.w), or_one(shape_box.h));
    let (clip, mask) = (state.clip, state.mask);
    std::rc::Rc::new(move |x, y| {
        // Device pixel to shape space before the animation moved it
        let (sx, sy) = inverse.apply(x, y);
        let (u, v) = ((sx - shape_box.x) / w, (sy - shape_box.y) / h);
        // The clip rectangle first, then the patterned mask
        if clip.is_some_and(|[l, top, r, bottom]| u < l || v < top || u > r || v > bottom) {
            return false;
        }
        mask.is_none_or(|m| mask_has(&m, u, v))
    })
}

/// The scale of a transform along x (stroke widths, picture sizes) and along y.
fn x_scale(t: Transform) -> f64 {
    js::hypot(t.a, t.b)
}

fn y_scale(t: Transform) -> f64 {
    js::hypot(t.c, t.d)
}

/// The box of polylines in device pixels.
#[derive(Clone, Copy)]
struct Bounds {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

fn bounds(polys: &[Polyline]) -> Bounds {
    // An inverted box until a point arrives
    let mut b = Bounds { x0: f64::INFINITY, y0: f64::INFINITY, x1: f64::NEG_INFINITY, y1: f64::NEG_INFINITY };
    // A NaN coordinate makes the box NaN, as in Math.min
    for p in polys {
        for &[x, y] in p.pts.as_chunks::<2>().0 {
            b = Bounds { x0: jmin(b.x0, x), y0: jmin(b.y0, y), x1: jmax(b.x1, x), y1: jmax(b.y1, y) };
        }
    }
    b
}

/// The same polylines moved by (dx, dy).
fn moved(polys: &[Polyline], dx: f64, dy: f64) -> Vec<Polyline> {
    // Even positions are x, odd are y
    let shift = |p: &Polyline| {
        let pts = p.pts.iter().enumerate().map(|(i, v)| if i % 2 == 0 { v + dx } else { v + dy }).collect();
        Polyline { pts, closed: p.closed }
    };
    polys.iter().map(shift).collect()
}

fn closed(mut polys: Vec<Polyline>) -> Vec<Polyline> {
    polys.iter_mut().for_each(|p| p.closed = true);
    polys
}

/// A paint for a colour, honouring the visibility test.
fn solid(colour: Rgba, inside: Option<std::rc::Rc<Inside>>) -> Box<Painter<'static>> {
    // Outside the shape nothing is painted
    match inside {
        Some(inside) => Box::new(move |x, y| if inside(x, y) { colour } else { Rgba::default() }),
        None => Box::new(move |_, _| colour),
    }
}

/// The paint of a colour or a gradient over `b`, mapped for the paper.
fn paint_of(paint: &Paint, view: &View, paper: PaperTheme, b: Bounds) -> Box<Painter<'static>> {
    // Colours go through the paper theme and the opacity
    let parse = |c: &str| parse_color(&map_color(c, paper), view.opacity);
    let gradient = match paint {
        Paint::Color(c) => return solid(parse(c), view.inside.clone()),
        Paint::Gradient(g) => g,
    };
    // A linear gradient: the pixel is projected on the axis through the box centre
    let mut stops: Vec<(f64, Rgba)> = gradient.stops.iter().map(|s| (s.pos, parse(&s.color))).collect();
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Axis at the given angle
    let rad = (gradient.angle * PI) / 180.0;
    let (cos, sin) = (js::cos(rad), js::sin(rad));
    let (cx, cy) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
    let half = (((b.x1 - b.x0) * cos).abs() + ((b.y1 - b.y0) * sin).abs()) / 2.0;
    let half = if half == 0.0 || half.is_nan() { 1.0 } else { half };
    let inside = view.inside.clone();
    Box::new(move |x, y| {
        if inside.as_ref().is_some_and(|inside| !inside(x, y)) {
            return Rgba::default();
        }
        let t = jmin(1.0, jmax(0.0, ((x - cx) * cos + (y - cy) * sin) / (2.0 * half) + 0.5));
        let i = stops.iter().skip(1).take_while(|s| s.0 < t).count();
        let (Some(&(from, a)), Some(&(to, b))) = (stops.get(i), stops.get(i + 1).or_else(|| stops.last())) else {
            return Rgba::default();
        };
        // A linear mix of the two stops
        let f = if to > from { (t - from) / (to - from) } else { 0.0 };
        let k = jmin(1.0, jmax(0.0, f));
        let mix = |a: f64, b: f64| a + (b - a) * k;
        Rgba { r: mix(a.r, b.r), g: mix(a.g, b.g), b: mix(a.b, b.b), a: mix(a.a, b.a) }
    })
}

/// Three box passes over an alpha mask, edges clamped: about a Gaussian of σ ≈ `r`.
fn blur_alpha(a: &mut [f32], w: usize, h: usize, r: usize) {
    if r == 0 || w == 0 || h == 0 {
        return;
    }
    // One scratch line serves rows and columns
    let mut line = vec![0.0f32; w.max(h)];
    for _ in 0..3 {
        // Rows, then columns
        for row in a.chunks_mut(w) {
            box_line(row, &mut line, 1, w, r);
        }
        for x in 0..w {
            if let Some(column) = a.get_mut(x..) {
                box_line(column, &mut line, w, h, r);
            }
        }
    }
}

/// One running-sum pass over `length` values `stride` apart.
fn box_line(a: &mut [f32], tmp: &mut [f32], stride: usize, length: usize, r: usize) {
    let width = 2.0 * r as f64 + 1.0;
    // Indexes past the end repeat the last value
    let at = |a: &[f32], i: usize| f64::from(a.get(i.min(length - 1) * stride).copied().unwrap_or(0.0));
    let mut sum = 0.0;
    for k in 0..=2 * r {
        sum += at(a, k.saturating_sub(r));
    }
    for (x, out) in tmp.iter_mut().take(length).enumerate() {
        *out = (sum / width) as f32;
        sum += at(a, x + r + 1) - at(a, x.saturating_sub(r));
    }
    // Written back after the pass, so reads see old values
    for (x, value) in tmp.iter().take(length).enumerate() {
        if let Some(to) = a.get_mut(x * stride) {
            *to = *value;
        }
    }
}

const SOLID: Rgba = Rgba { r: 255.0, g: 255.0, b: 255.0, a: 1.0 };

/// A box of device pixels the size of a mask, and where it goes.
#[derive(Clone, Copy)]
struct MaskBox {
    x0: f64,
    y0: f64,
    w: usize,
    h: usize,
}

/// The bounds widened by `margin`, clipped to the canvas; `None` when nothing is left.
fn mask_box(c: &Canvas, b: Bounds, margin: f64) -> Option<MaskBox> {
    // NaN edges give no box
    let x0 = jmax(0.0, b.x0.floor() - margin);
    let y0 = jmax(0.0, b.y0.floor() - margin);
    let w = jmin(c.width as f64, b.x1.ceil() + margin) - x0;
    let h = jmin(c.height as f64, b.y1.ceil() + margin) - y0;
    (w > 0.0 && h > 0.0).then_some(MaskBox { x0, y0, w: w as usize, h: h as usize })
}

/// The alpha of a canvas, blurred and painted in one colour at the mask box.
fn draw_blurred(c: &mut Canvas, scratch: &Canvas, at: MaskBox, r: usize, colour: Rgba) {
    // Only the coverage of the scratch canvas matters
    let mut alpha: Vec<f32> = scratch.rgba.as_chunks::<4>().0.iter().map(|p| f32::from(p[3])).collect();
    blur_alpha(&mut alpha, at.w, at.h, r);
    let mask: Vec<u8> = alpha.iter().map(|&v| js::to_u8(jmin(255.0, js::round(f64::from(v))))).collect();
    c.draw_mask(&mask, at.w, at.h, at.x0 as i64, at.y0 as i64, colour);
}

/// A blur radius from a size in pixels; none when the mask is too large to blur.
fn radius(pixels: f64, at: MaskBox) -> usize {
    if at.w as f64 * at.h as f64 > MAX_SHADOW_PIXELS { 0 } else { pixels as usize }
}

/// An outer shadow: the shape's coverage, moved and blurred, under the shape.
fn draw_shadow(c: &mut Canvas, polys: &[Polyline], shadow: &Shadow, view: &View, paper: PaperTheme) {
    if polys.is_empty() {
        return;
    }
    // Offset and blur in device pixels
    let t = view.t;
    let (ox, oy) = (t.a * shadow.dx + t.c * shadow.dy, t.b * shadow.dx + t.d * shadow.dy);
    let r = jmin(MAX_BLUR_RADIUS, jmax(0.0, js::round((shadow.blur * x_scale(t)) / 3.0)));
    // The mask covers the shifted shape and the blur margin
    let b = bounds(polys);
    let shifted = Bounds { x0: b.x0 + ox, y0: b.y0 + oy, x1: b.x1 + ox, y1: b.y1 + oy };
    let Some(at) = mask_box(c, shifted, 3.0 * r + 1.0) else { return };
    let mut scratch = Canvas::new(at.w, at.h, None);
    // Offset, then the mask origin, in the order `$SRC` adds them
    let local = moved(&moved(polys, ox, oy), -at.x0, -at.y0);
    scratch.fill_polylines(&local, &|_, _| SOLID, false);
    let colour = parse_color(&map_color(&shadow.color, paper), view.opacity);
    draw_blurred(c, &scratch, at, radius(r, at), colour);
}

/// The path of a rectangle, with rounded corners when `r` is above 0.
fn rect_path(x: f64, y: f64, w: f64, h: f64, r: f64) -> String {
    // Numbers are written as JavaScript writes them
    let n = js::number_to_string;
    if r <= 0.0 {
        let (x2, y2) = (n(x + w), n(y + h));
        let (x, y) = (n(x), n(y));
        return format!("M{x} {y} L{x2} {y} L{x2} {y2} L{x} {y2} Z");
    }
    // The radius cannot pass half a side
    let k = jmin(jmin(r, w / 2.0), h / 2.0);
    let (left, right) = (n(x + k), n(x + w - k));
    let (top, bottom) = (n(y + k), n(y + h - k));
    let (x2, y2) = (n(x + w), n(y + h));
    let (x, y) = (n(x), n(y));
    format!(
        "M{left} {y} L{right} {y} Q{x2} {y} {x2} {top} L{x2} {bottom} Q{x2} {y2} {right} {y2} L{left} {y2} Q{x} {y2} {x} {bottom} L{x} {top} Q{x} {y} {left} {y} Z"
    )
}

/// The device outline of a shape or picture; empty for text and lines.
fn silhouette(item: &SceneItem, t: Transform) -> Vec<Polyline> {
    // Rectangles and pictures by their box, paths as written
    match &item.kind {
        ItemKind::Rect(r) => closed(flatten_path(&rect_path(r.x, r.y, r.w, r.h, r.radius.unwrap_or(0.0)), t)),
        ItemKind::Image(i) => closed(flatten_path(&rect_path(i.x, i.y, i.w, i.h, 0.0), t)),
        ItemKind::Path(p) => flatten_path(&p.d, t),
        ItemKind::Line(_) | ItemKind::Text(_) => Vec::new(),
    }
}

fn large(polys: &[Polyline]) -> Vec<Polyline> {
    polys.iter().filter(|p| p.pts.len() >= 6).cloned().collect()
}

/// Whether an item is filled, whether it is stroked, and its stroke width in points.
fn filled_and_stroked(item: &SceneItem) -> (bool, Option<f64>) {
    // A fill that is set, even empty, counts
    match &item.kind {
        ItemKind::Image(_) => (true, None),
        ItemKind::Rect(r) => (r.fill.is_some(), r.stroke.as_ref().map(|_| r.stroke_width.unwrap_or(1.0))),
        ItemKind::Path(p) => (p.fill.is_some(), p.stroke.as_ref().map(|_| p.stroke_width.unwrap_or(1.0))),
        ItemKind::Line(_) | ItemKind::Text(_) => (false, None),
    }
}

/// An item with its effects: shadow and glow under it, soft edges, and a reflection below.
fn draw_with_effects(c: &mut Canvas, item: &SceneItem, view: &View, context: &Context) {
    // A zero soft edge is none
    let soft = item.soft_edge.filter(|&s| s != 0.0 && !s.is_nan());
    let t = view.t;
    let polys = if item.glow.is_none() && soft.is_none() && item.reflection.is_none() {
        Vec::new()
    } else {
        silhouette(item, t)
    };
    let outline = large(&polys);
    // Without effects, or nothing to give them a shape
    if outline.is_empty() {
        draw_item(c, item, view, context, true);
        return;
    }
    // Shadow and glow need something painted
    let (filled, stroke) = filled_and_stroked(item);
    let painted = filled || stroke.is_some();
    if let Some(shadow) = item.shadow.as_ref().filter(|_| painted) {
        draw_shadow(c, &outline, shadow, view, context.paper);
    }
    if let Some(glow) = item.glow.as_ref().filter(|_| painted) {
        draw_glow(c, if filled { &outline } else { &polys }, glow, view, context.paper, filled);
    }
    // The item goes into a layer the size of its device box, with a margin for the stroke
    let b = bounds(&outline);
    let pad = (stroke.map_or(0.0, |w| w * x_scale(t)) / 2.0).ceil() + 2.0;
    let x0 = jmax(0.0, b.x0.floor() - pad);
    let y0 = b.y0.floor() - pad;
    let lw = jmin(c.width as f64, b.x1.ceil() + pad) - x0;
    let lh = b.y1.ceil() + pad - y0;
    if !(lw > 0.0 && lh > 0.0 && lw * lh <= MAX_SHADOW_PIXELS) {
        draw_item(c, item, view, context, false);
        return;
    }
    let mut layer = Canvas::new(lw as usize, lh as usize, None);
    // The layer has its own origin
    let shift = Transform { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: -x0, f: -y0 };
    let inside = view.inside.clone().map(|inside| {
        let moved: std::rc::Rc<Inside> = std::rc::Rc::new(move |x, y| inside(x + x0, y + y0));
        moved
    });
    let inner = View { t: compose(shift, t), opacity: 1.0, inside };
    draw_item(&mut layer, item, &inner, context, false);
    let local = moved(&outline, -x0, -y0);
    // Then soft edges, then the layer at the item opacity
    if let Some(soft) = soft {
        feather(&mut layer, &local, soft * x_scale(t));
    }
    let picture = Bitmap { width: lw as u32, height: lh as u32, rgba: layer.rgba.clone().into() };
    let to = Placement { opacity: view.opacity, ..Placement::new(x0, y0, lw, lh) };
    c.draw_image(&picture, to, None);
    if let Some(reflection) = &item.reflection {
        let edges = (b.y0, b.y1);
        draw_reflection(c, &layer, (x0, y0), edges, reflection, x_scale(t), view.opacity);
    }
}

/// A glow: the silhouette, stroked 0.95 × radius wide and blurred with σ ≈ 0.17 × radius.
fn draw_glow(c: &mut Canvas, polys: &[Polyline], glow: &Glow, view: &View, paper: PaperTheme, filled: bool) {
    // Glow size in device pixels
    let rad = glow.radius * x_scale(view.t);
    let r = jmin(MAX_BLUR_RADIUS, jmax(0.0, js::round(0.17 * rad)));
    if !(rad > 0.0) {
        return;
    }
    let margin = (rad * 0.5 + 3.0 * r + 2.0).ceil();
    let Some(at) = mask_box(c, bounds(polys), margin) else { return };
    // Coverage of the widened outline, plus the inside of a filled item
    let mut scratch = Canvas::new(at.w, at.h, None);
    let local = moved(polys, -at.x0, -at.y0);
    if filled {
        scratch.fill_polylines(&local, &|_, _| SOLID, false);
    }
    scratch.stroke_polylines(&local, rad * 0.95, &|_, _| SOLID, None);
    let colour = parse_color(&map_color(&glow.color, paper), view.opacity);
    draw_blurred(c, &scratch, at, radius(r, at), colour);
}

/// Soft edges: the layer's alpha times a ramp that is 0 on the outline and 1 about `rad` pixels inside it.
fn feather(layer: &mut Canvas, polys: &[Polyline], rad: f64) {
    let (w, h) = (layer.width, layer.height);
    let r = jmax(1.0, js::round(rad / 2.0));
    // A margin of three radii, so the blur's clamped edges stay empty
    let m = 3.0 * r + 1.0;
    let (cw, ch) = (w as f64 + 2.0 * m, h as f64 + 2.0 * m);
    if !(cw * ch <= MAX_SHADOW_PIXELS) {
        return;
    }
    let (cw, margin) = (cw as usize, m as usize);
    // The shape as a coverage plane
    let mut coverage = Canvas::new(cw, ch as usize, None);
    coverage.fill_polylines(&moved(polys, m, m), &|_, _| SOLID, false);
    let alpha = |p: &[u8; 4]| (f64::from(p[3]) / 255.0) as f32;
    let mut a: Vec<f32> = coverage.rgba.as_chunks::<4>().0.iter().map(alpha).collect();
    blur_alpha(&mut a, cw, ch as usize, r as usize);
    // Half coverage (the outline) becomes 0, two sigma inside becomes 1
    for (i, pixel) in layer.rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (i % w.max(1), i / w.max(1));
        let v = a.get((y + margin) * cw + x + margin).copied().unwrap_or(0.0);
        let f = jmin(1.0, jmax(0.0, (f64::from(v) - 0.5) / 0.477));
        pixel[3] = js::to_u8(js::round(f64::from(pixel[3]) * f));
    }
}

/// The layer flipped about the shape's bottom edge, `dist` below it, fading and blurred.
fn draw_reflection(
    c: &mut Canvas,
    layer: &Canvas,
    origin: (f64, f64),
    edges: (f64, f64),
    rf: &Reflection,
    k: f64,
    opacity: f64,
) {
    let (w, h) = (layer.width, layer.height);
    let ((x0, y0), (top, bottom)) = (origin, edges);
    let shape_h = jmax(1.0, bottom - top);
    // Blur radius (sigma is half the blur distance), with its margin
    let r = jmin(64.0, js::round(rf.blur * k * 0.5));
    let r = if r > 0.0 { r as usize } else { 0 };
    let m = if r > 0 { 3 * r + 1 } else { 0 };
    let (bw, bh) = (w + 2 * m, h + 2 * m);
    if bw as f64 * bh as f64 > MAX_SHADOW_PIXELS {
        return;
    }
    // The flipped rows, premultiplied so the blur does not darken the edges
    let n = bw * bh;
    let mut channels = [vec![0.0f32; n], vec![0.0; n], vec![0.0; n], vec![0.0; n]];
    for j in 0..h {
        let source = h - 1 - j;
        // The distance from the bottom edge sets the fade
        let v = jmax(0.0, (bottom - (y0 + source as f64 + 0.5)) / shape_h);
        let fade = if v <= rf.end_pos { rf.start_a + (rf.end_a - rf.start_a) * (v / rf.end_pos) } else { 0.0 };
        let row = layer.rgba.get(source * w * 4..(source + 1) * w * 4).unwrap_or_default();
        for (x, &[pr, pg, pb, pa]) in row.as_chunks::<4>().0.iter().enumerate() {
            let al = (f64::from(pa) / 255.0) * fade;
            let values = [f64::from(pr) * al, f64::from(pg) * al, f64::from(pb) * al, al * 255.0];
            for (channel, value) in channels.iter_mut().zip(values) {
                if let Some(to) = channel.get_mut((j + m) * bw + x + m) {
                    *to = value as f32;
                }
            }
        }
    }
    for channel in &mut channels {
        blur_alpha(channel, bw, bh, r);
    }
    // Back to straight alpha
    let mut rgba = vec![0u8; n * 4];
    for (i, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let [pr, pg, pb, al] =
            [0, 1, 2, 3].map(|c| channels.get(c).and_then(|p| p.get(i)).map_or(0.0, |&v| f64::from(v)));
        let n = if al > 0.0 { 255.0 / al } else { 0.0 };
        let byte = |v: f64| js::to_u8(js::round(v));
        *pixel = [byte(pr * n), byte(pg * n), byte(pb * n), byte(al)];
    }
    // A source row lands at bottom + dist + (bottom − y) × scale
    let dist = rf.dist * k;
    let top_y = bottom + dist + (bottom - (y0 + h as f64)) * rf.scale;
    // The margin extends the picture on every side
    let picture = Bitmap { width: bw as u32, height: bh as u32, rgba: rgba.into() };
    let margin = m as f64;
    let to = Placement::new(x0 - margin, top_y - margin * rf.scale, bw as f64, bh as f64 * rf.scale);
    c.draw_image(&picture, Placement { opacity, ..to }, None);
}

/// A transform that only scales and moves, where boxes stay upright.
fn is_upright(t: Transform) -> bool {
    t.b.abs() < 1e-9 && t.c.abs() < 1e-9 && t.a > 0.0 && t.d > 0.0
}

/// A plain box with its edges on whole pixels, so neighbours that share an edge leave no seam.
fn snapped_box(x: f64, y: f64, w: f64, h: f64, t: Transform) -> Polyline {
    // Both corners are rounded, not the size
    let (x0, y0) = (js::round(t.a * x + t.e), js::round(t.d * y + t.f));
    let mut x1 = js::round(t.a * (x + w) + t.e);
    let mut y1 = js::round(t.d * (y + h) + t.f);
    // A box that would vanish keeps one pixel
    if x1 == x0 && w > 0.0 {
        x1 = x0 + 1.0;
    }
    if y1 == y0 && h > 0.0 {
        y1 = y0 + 1.0;
    }
    Polyline { pts: vec![x0, y0, x1, y0, x1, y1, x0, y1], closed: true }
}

/// A horizontal or vertical line moved so its near edge falls on a whole pixel.
fn snapped_rule(polys: Vec<Polyline>, width: f64) -> Vec<Polyline> {
    // Only a single straight segment is moved
    let [p] = polys.as_slice() else { return polys };
    let &[x1, y1, x2, y2] = p.pts.as_slice() else { return polys };
    let snap = |v: f64| js::round(v - width / 2.0) + width / 2.0;
    // Horizontal moves in y, vertical in x, others stay
    let pts = if (y1 - y2).abs() < 1e-9 {
        vec![x1, snap(y1), x2, snap(y1)]
    } else if (x1 - x2).abs() < 1e-9 {
        vec![snap(x1), y1, snap(x1), y2]
    } else {
        return polys;
    };
    vec![Polyline { pts, closed: false }]
}

/// The device width of a stroke: it scales with the transform and never vanishes.
fn stroke_width(width: Option<f64>, t: Transform) -> f64 {
    jmax(0.5, width.unwrap_or(1.0) * x_scale(t))
}

/// Strokes with the dash pattern of a dashed item: four widths on, three off.
fn stroke(c: &mut Canvas, polys: &[Polyline], width: f64, paint: &Painter, dashed: bool) {
    let pattern = [width * 4.0, width * 3.0];
    c.stroke_polylines(polys, width, paint, dashed.then_some(&pattern[..]));
}

/// A fill or stroke that is set: an empty string is none, as in `$SRC`.
fn set(paint: Option<&Paint>) -> Option<&Paint> {
    paint.filter(|p| !matches!(p, Paint::Color(c) if c.is_empty()))
}

/// Draws one item; `shadows` is false inside an effect layer, where the shadow is already drawn.
fn draw_item(c: &mut Canvas, item: &SceneItem, view: &View, context: &Context, shadows: bool) {
    let (t, paper) = (view.t, context.paper);
    let shadow = item.shadow.as_ref().filter(|_| shadows);
    let paint = |p: &Paint, b: Bounds| paint_of(p, view, paper, b);
    // Each kind paints fill first, then outline
    match &item.kind {
        ItemKind::Rect(r) => {
            let polys = flatten_path(&rect_path(r.x, r.y, r.w, r.h, r.radius.unwrap_or(0.0)), t);
            let fill = set(r.fill.as_ref());
            let line = r.stroke.as_deref().filter(|s| !s.is_empty());
            if let Some(shadow) = shadow.filter(|_| fill.is_some() || line.is_some()) {
                draw_shadow(c, &polys, shadow, view, paper);
            }
            // A plain filled box is filled on whole pixels; anything else keeps its exact edges
            let plain = r.radius.is_none_or(|v| v == 0.0 || v.is_nan());
            // A shadow already drawn under an effect layer does not count: the box in the layer snaps as well
            let crisp = plain && line.is_none() && shadow.is_none() && is_upright(t);
            if let Some(fill) = fill {
                let area = if crisp { vec![snapped_box(r.x, r.y, r.w, r.h, t)] } else { polys.clone() };
                c.fill_polylines(&area, &paint(fill, bounds(&polys)), false);
            }
            if let Some(line) = line {
                let b = bounds(&polys);
                let paint = paint(&Paint::Color(line.to_owned()), b);
                stroke(c, &closed(polys), stroke_width(r.stroke_width, t), &paint, r.dash);
            }
        }
        // Lines are flattened in device space
        ItemKind::Line(l) => {
            let n = js::number_to_string;
            let polys = flatten_path(&format!("M{} {} L{} {}", n(l.x1), n(l.y1), n(l.x2), n(l.y2)), t);
            let width = stroke_width(Some(l.width), t);
            let paint = paint(&Paint::Color(l.color.clone()), bounds(&polys));
            // An upright rule is moved across its direction, so a 1 px rule is one crisp row or column
            let polys = if is_upright(t) { snapped_rule(polys, width) } else { polys };
            stroke(c, &polys, width, &paint, l.dash);
        }
        // Only subpaths with an area are filled; all are stroked
        ItemKind::Path(p) => {
            let polys = flatten_path(&p.d, t);
            let fill = set(p.fill.as_ref());
            if let Some(shadow) = shadow.filter(|_| fill.is_some()) {
                draw_shadow(c, &large(&polys), shadow, view, paper);
            }
            let b = bounds(&polys);
            if let Some(fill) = fill {
                c.fill_polylines(&large(&polys), &paint(fill, b), false);
            }
            if let Some(line) = p.stroke.as_deref().filter(|s| !s.is_empty()) {
                let paint = paint(&Paint::Color(line.to_owned()), b);
                stroke(c, &polys, stroke_width(p.stroke_width, t), &paint, p.dash);
            }
        }
        // Picture shadows follow the picture box
        ItemKind::Image(i) => {
            if let Some(shadow) = shadow {
                draw_shadow(c, &flatten_path(&rect_path(i.x, i.y, i.w, i.h, 0.0), t), shadow, view, paper);
            }
            // The placeholder grey is the same on every paper
            draw_picture(c, i, view, context, &parse_color("#e0e0e0", view.opacity));
        }
        // Text turns and stretches through the transform
        ItemKind::Text(text) => {
            let mut tt = t;
            // A turned text turns about its origin, a stretched one about its start
            if let Some(degrees) = text.rotate.filter(|&d| d != 0.0 && !d.is_nan()) {
                let origin = text.origin.unwrap_or((text.x, text.y));
                tt = compose(tt, turn(degrees, (1.0, 1.0), origin, (0.0, 0.0)));
            }
            if let Some(s) = text.stretch.filter(|&s| s != 0.0 && s != 1.0 && !s.is_nan()) {
                tt = compose(tt, Transform { a: s, b: 0.0, c: 0.0, d: 1.0, e: text.x - s * text.x, f: 0.0 });
            }
            draw_text(c, text, &View { t: tt, ..view.clone() }, context);
        }
    }
}

/// A picture, placed at its transformed centre with the transformed size (pictures stay upright).
fn draw_picture(c: &mut Canvas, i: &ImageItem, view: &View, context: &Context, missing: &Rgba) {
    let t = view.t;
    let (w, h) = (i.w * x_scale(t), i.h * y_scale(t));
    let crop = i.crop.map_or([0.0; 4], |c| [c.l, c.t, c.r, c.b]);
    let scale = context.images.reduction_for(&i.bytes, w, h, crop);
    let decoded = i.pixels.clone().or_else(|| context.images.get(&i.bytes, scale));
    let (cx, cy) = t.apply(i.x + i.w / 2.0, i.y + i.h / 2.0);
    let (x, y) = (cx - w / 2.0, cy - h / 2.0);
    // A picture that cannot be decoded leaves a grey box, so the layout stays visible
    let Some(decoded) = decoded else {
        let grey = *missing;
        c.fill_rect(x, y, x + w, y + h, &move |_, _| grey);
        return;
    };
    // The picture's own opacity multiplies the shape's
    let opacity = view.opacity * jmin(1.0, jmax(0.0, i.alpha.unwrap_or(1.0)));
    let to = Placement { x, y, w, h, crop, opacity, flip_h: i.flip_h, flip_v: i.flip_v };
    // Reduced copies are told apart by the size of what they were made from: a reduced decode or the full one
    let owner: &Owner = i.pixels.as_ref().map_or(&i.bytes, |pixels| &pixels.rgba);
    let tag = format!("{}x{}", decoded.width, decoded.height);
    c.draw_image(&decoded, to, Some(&context.images.copies(owner, tag)));
}

/// What JavaScript's `\s` matches.
fn is_space(c: char) -> bool {
    matches!(c, '\t'..='\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

/// Text glyph by glyph from TrueType outlines, with synthetic styles, underline and strikethrough.
fn draw_text(c: &mut Canvas, it: &TextItem, view: &View, context: &Context) {
    let (t, fonts) = (view.t, context.fonts);
    let colour = parse_color(&map_color(&it.color, context.paper), view.opacity);
    let paint = solid(colour, view.inside.clone());
    let face = fonts.resolve(&it.font.family, it.font.bold, it.font.italic);
    // Character spacing is part of the width the anchor works with
    let track = it.tracking.filter(|v| !v.is_nan()).unwrap_or(0.0);
    let spacing = if track == 0.0 { 0.0 } else { track * js::utf16_len(&it.text) as f64 };
    let width = fonts.measure(&it.text, &it.font) + spacing;
    let start = match it.anchor {
        Some(Anchor::Middle) => it.x - width / 2.0,
        Some(Anchor::End) => it.x - width,
        _ => it.x,
    };
    // Upright text has its baseline moved onto a whole pixel, so letter bottoms fall on pixel rows
    let upright = t.b.abs() < 1e-9 && t.c.abs() < 1e-9 && t.d > 0.0;
    let device = it.y * t.d + t.f;
    let baseline = if upright { it.y + (js::round(device) - device) / t.d } else { it.y };
    let mut inked = Vec::new();
    if let Some(face) = face {
        let k = it.font.size / f64::from(face.font.units_per_em);
        let shear = if face.synthetic_italic { 0.2 } else { 0.0 };
        let mut polys = Vec::new();
        let (mut x, mut previous) = (start, None);
        // Glyph by glyph, keeping the pen position
        for ch in it.text.chars() {
            let from = x;
            let mut glyph = face.font.glyph_id(u32::from(ch));
            let (mut font, mut unit) = (face.font.clone(), k);
            // A character the face lacks is drawn from the face that has it, as `measure` counted it
            let fallback = (glyph == 0)
                .then(|| fonts.glyph_fallback(u32::from(ch), &face.font, it.font.bold, it.font.italic))
                .flatten();
            let borrowed = fallback.is_some();
            if let Some(other) = fallback {
                unit = it.font.size / f64::from(other.font.units_per_em);
                (font, glyph) = (other.font, other.glyph);
            }
            if let Some(previous) = previous.filter(|_| !borrowed) {
                x += f64::from(face.font.kerning(previous, glyph)) * k;
            }
            // Glyph space (y up) to scene points (y down, italic shear) to device pixels
            let place = Transform { a: unit, b: 0.0, c: -unit * shear, d: -unit, e: x, f: baseline };
            if let Some(outline) = font.outline(glyph) {
                outline_polys(&outline, compose(t, place), &mut polys);
            }
            let extra = if face.synthetic_bold { it.font.size * 0.02 } else { 0.0 };
            x += f64::from(font.advance(glyph)) * unit + extra + track;
            previous = (!borrowed).then_some(glyph);
            if !is_space(ch) {
                inked.extend([from, x]);
            }
        }
        // All glyphs are filled in one pass
        if !polys.is_empty() {
            c.fill_polylines(&polys, &paint, false);
            // Synthetic bold: a thin stroke thickens the glyphs
            if face.synthetic_bold {
                let width = jmax(0.6, it.font.size * 0.035 * x_scale(t));
                c.stroke_polylines(&closed(polys), width, &paint, None);
            }
        }
    } else {
        // No font at all: a light bar keeps the position visible
        let bar = Rgba { a: colour.a * 0.3, ..colour };
        let top = (it.y - it.font.size * 0.6) * t.d + t.f;
        c.fill_rect(start * t.a + t.e, top, (start + width) * t.a + t.e, it.y * t.d + t.f, &move |_, _| bar);
    }
    // Underline and strikethrough are thin rectangles that follow a stretched run to its end
    let thick = jmax(1.0, it.font.size * 0.06 * t.d);
    let drawn = width * it.stretch.unwrap_or(1.0);
    if it.underline {
        let own = it
            .underline_color
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(|name| solid(parse_color(&map_color(name, context.paper), view.opacity), view.inside.clone()));
        let line = Underline { it, t, start, width: drawn, thick, inked: &inked };
        line.draw(c, own.as_deref().unwrap_or(&*paint));
    }
    if it.strike {
        let y = (it.y - it.font.size * 0.3) * t.d + t.f;
        c.fill_rect(start * t.a + t.e, y, (start + drawn) * t.a + t.e, y + thick, &paint);
    }
}

/// TrueType quadratic contours as polylines; two off-curve points imply one on the curve between them.
fn outline_polys(outline: &Outline, t: Transform, out: &mut Vec<Polyline>) {
    let middle = |a: Point, b: Point| Point { x: (a.x + b.x) / 2.0, y: (a.y + b.y) / 2.0, on: true };
    for contour in outline {
        let (Some(&c0), Some(&c1)) = (contour.first(), contour.get(1)) else { continue };
        // Start on the curve
        let on = contour.iter().position(|p| p.on);
        // Rotated so the contour begins on the curve
        let mut points = contour.clone();
        points.rotate_left(on.unwrap_or(0));
        let first = match on {
            Some(_) => points.first().copied().unwrap_or(c0),
            None => middle(c0, c1),
        };
        let mut poly = Vec::new();
        let mut put = |x: f64, y: f64| {
            let (x, y) = t.apply(x, y);
            poly.extend([x, y]);
        };
        put(first.x, first.y);
        let (mut cx, mut cy) = (first.x, first.y);
        let n = points.len();
        let mut i = usize::from(on.is_some());
        // Once round, back to the first point
        while i <= n {
            let p = if i == n { first } else { points.get(i).copied().unwrap_or(first) };
            i += 1;
            if p.on {
                put(p.x, p.y);
                (cx, cy) = (p.x, p.y);
                continue;
            }
            // Off the curve: it ends at the next point on the curve, or halfway to the next control point
            let next = if i >= n { first } else { points.get(i % n).copied().unwrap_or(first) };
            let end = if next.on { next } else { middle(p, next) };
            // Four steps are enough for glyphs
            for s in 1..=4 {
                let u = f64::from(s) / 4.0;
                let v = 1.0 - u;
                put(v * v * cx + 2.0 * v * u * p.x + u * u * end.x, v * v * cy + 2.0 * v * u * p.y + u * u * end.y);
            }
            (cx, cy) = (end.x, end.y);
            if next.on {
                i += 1;
            }
        }
        out.push(Polyline { pts: poly, closed: true });
    }
}

/// What an underline is drawn under.
struct Underline<'a> {
    it: &'a TextItem,
    t: Transform,
    start: f64,
    width: f64,
    thick: f64,
    /// Where each character that is not a space starts and ends.
    inked: &'a [f64],
}

impl Underline<'_> {
    /// Single and words-only bars, thick, double, dotted, dashed or wavy.
    fn draw(&self, c: &mut Canvas, paint: &Painter) {
        let (it, t, thick) = (self.it, self.t, self.thick);
        let y = (it.y + it.font.size * 0.12) * t.d + t.f;
        let style = it.underline_style.unwrap_or_default();
        // The whole run, or each run of characters that are not spaces
        let mut spans: Vec<(f64, f64)> = Vec::new();
        if style == UnderlineStyle::Words && !self.inked.is_empty() {
            for &[a, b] in self.inked.as_chunks::<2>().0 {
                match spans.last_mut() {
                    Some(last) if (last.1 - a).abs() < 0.01 => last.1 = b,
                    _ => spans.push((a, b)),
                }
            }
        } else {
            spans.push((self.start, self.start + self.width));
        }
        // Bars, patterns or a wave under each span
        for (a, b) in spans {
            let (xa, xb) = (a * t.a + t.e, b * t.a + t.e);
            // A line at a given height across the span
            let line = |y: f64| [Polyline { pts: vec![xa, y, xb, y], closed: false }];
            match style {
                UnderlineStyle::Single | UnderlineStyle::Words => c.fill_rect(xa, y, xb, y + thick, paint),
                UnderlineStyle::Thick => c.fill_rect(xa, y, xb, y + thick * 2.0, paint),
                // Two thinner bars a bar apart
                UnderlineStyle::Double => {
                    let h = jmax(1.0, thick * 0.7);
                    c.fill_rect(xa, y, xb, y + h, paint);
                    c.fill_rect(xa, y + h * 2.2, xb, y + h * 3.2, paint);
                }
                // Dots and dashes: a stroked line with a pattern in device pixels
                UnderlineStyle::Dotted => {
                    c.stroke_polylines(&line(y + thick / 2.0), thick, paint, Some(&[thick, thick * 1.5]));
                }
                UnderlineStyle::Dashed => {
                    c.stroke_polylines(&line(y + thick / 2.0), thick, paint, Some(&[thick * 4.0, thick * 2.0]));
                }
                UnderlineStyle::Wavy => self.wave(c, (xa, xb), y, paint),
            }
        }
    }

    /// A zigzag a little taller than the bar, one period every four bar widths.
    fn wave(&self, c: &mut Canvas, span: (f64, f64), y: f64, paint: &Painter) {
        // Sizes follow the bar thickness
        let (period, amplitude) = (jmax(3.0, self.thick * 4.0), jmax(1.0, self.thick));
        let mut pts = Vec::new();
        let (mut x, mut k) = (span.0, 0u32);
        // Bounded however wide the run is
        while x <= span.1 + 0.01 && k < 20_000 {
            pts.extend([jmin(x, span.1), y + if k % 2 == 1 { amplitude } else { 0.0 }]);
            x += period / 2.0;
            k += 1;
        }
        if pts.len() >= 4 {
            c.stroke_polylines(&[Polyline { pts, closed: false }], self.thick, paint, None);
        }
    }
}
