//! Rasterises a page display list on the engine canvas: fills and strokes (joins, caps, dashes), clips, images (with a
//! box pre-filter when shrunk a lot), shadings, meshes, tiling patterns, soft masks, blend modes and groups. Paper
//! themes recolour solid colours and gradients, images stay as they are.
// Ported: $SRC packages/engine-ts/src/pdf/raster.ts
// Engine: $PDFCRAFT hayro-interpret device.rs (what a Device paints); hayro src/{renderer,clip,mask}.rs

use std::cell::RefCell;
use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::Arc;

use vd_contracts::{Bitmap, CancelToken, PaperTheme, RectPt};
use vd_engine_base::image::reduction_of;
use vd_engine_base::js;
use vd_engine_base::raster::blur::{alpha_plane, blur_plane, blur_rgba, morph};
use vd_engine_base::raster::canvas::{BlendFn, Canvas, ClipBox, MAX_CANVAS_PIXELS, Mask, Rgba, parse_color};
use vd_engine_base::raster::path::Polyline;
use vd_engine_base::scene::{RenderError, map_color, paper_colors};

use crate::display::{
    BlendMode, BooleanOp, BoxArray, Clip, DisplayOp, GroupFilter, ImageData, ImageRef, ImageSource, MeshShading,
    OpKind, PageDisplay, Paint, PdfImage, Rgb, Shading, SoftMask, TilingPattern,
};
use crate::geometry::{IDENTITY, Matrix, apply_matrix, invert_matrix, mean_scale, multiply};

/// What to render.
#[derive(Clone, Copy)]
pub struct RasterOptions<'a> {
    pub scale: f64,
    /// The part of the page in points; the whole page by default.
    pub area: Option<RectPt>,
    pub paper: PaperTheme,
    pub cancel: Option<&'a CancelToken>,
}

/// Clips kept resolved, soft masks and pattern cells kept rendered: each can be as large as the canvas.
const MAX_CACHED_CLIPS: usize = 24;
const MAX_CACHED_MASKS: usize = 8;
const MAX_CACHED_CELLS: usize = 8;
/// Largest side of a rendered pattern cell.
const MAX_CELL: f64 = 2048.0;
/// Groups and boolean operands nest at most this deep as layers of their own.
const MAX_GROUP_DEPTH: u32 = 8;
/// Dashes cut from one subpath of a stroke.
const MAX_DASHES: u32 = 200_000;
/// Dashes cut from all the subpaths of one stroke.
// Why: each subpath may use its own limit, and a path may hold millions of them
const MAX_STROKE_DASHES: u32 = 2_000_000;

/// A clip resolved to device pixels: a box, and a coverage mask when it is not a rectangle.
#[derive(Clone)]
struct ResolvedClip {
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
    mask: Option<Arc<Mask>>,
}

/// A rendered pattern cell.
struct Cell {
    canvas: Canvas,
    sxk: f64,
    syk: f64,
}

/// A small first-in-first-out cache keyed by the address of an item of the display list.
struct Fifo<V> {
    entries: Vec<(usize, V)>,
    most: usize,
}

impl<V: Clone> Fifo<V> {
    fn new(most: usize) -> Self {
        Self { entries: Vec::new(), most }
    }

    fn get(&self, key: usize) -> Option<V> {
        self.entries.iter().find(|e| e.0 == key).map(|e| e.1.clone())
    }

    fn set(&mut self, key: usize, value: V) {
        // The oldest entry makes room
        if self.entries.len() >= self.most {
            self.entries.remove(0);
        }
        self.entries.push((key, value));
    }
}

/// What every layer of one render shares.
#[derive(Clone, Copy)]
struct Shared<'a> {
    images: &'a dyn ImageSource,
    cancel: Option<&'a CancelToken>,
}

impl Shared<'_> {
    fn check(&self) -> Result<(), RenderError> {
        if self.cancel.is_some_and(CancelToken::is_cancelled) { Err(RenderError::Cancelled) } else { Ok(()) }
    }
}

/// One canvas being painted and the map from page space to its pixels.
struct Target<'a> {
    canvas: Canvas,
    d: Matrix,
    shared: Shared<'a>,
    clips: Fifo<ResolvedClip>,
    masks: Fifo<Arc<Vec<u8>>>,
    cells: Fifo<Arc<Cell>>,
    colors: Colors,
    depth: u32,
    /// The clip mask now on the canvas, so ops under one clip share one copy of it.
    installed: Option<Arc<Mask>>,
}

/// Page colours mapped to the paper theme.
struct Colors {
    paper: PaperTheme,
    mapped: RefCell<HashMap<Rgb, Rgba>>,
}

impl Colors {
    /// A colour of the page as painted on the paper.
    fn solid(&self, rgb: Rgb, alpha: f64) -> Rgba {
        // Light paper shows colours as they are
        let plain = Rgba { r: f64::from(rgb[0]), g: f64::from(rgb[1]), b: f64::from(rgb[2]), a: alpha };
        if self.paper == PaperTheme::Light {
            return plain;
        }
        // Each colour is mapped once per layer
        let mapped = *self.mapped.borrow_mut().entry(rgb).or_insert_with(|| {
            let [r, g, b] = rgb;
            parse_color(&map_color(&format!("#{r:02x}{g:02x}{b:02x}"), self.paper), 1.0)
        });
        Rgba { a: alpha, ..mapped }
    }

    /// A shading's colour, which may lie between two levels; only light paper keeps the fraction.
    fn exact(&self, [r, g, b]: [f64; 3], alpha: f64) -> Rgba {
        if self.paper == PaperTheme::Light {
            return Rgba { r, g, b, a: alpha };
        }
        // Mapped colours are looked up by whole levels, the fraction cut off
        self.solid([r as u8, g as u8, b as u8], alpha)
    }
}

/// Nothing painted.
const CLEAR: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };

/// Renders a display list (or a region of it) to a new bitmap.
///
/// # Errors
/// [`RenderError`] when cancelled or when the bitmap would be larger than [`MAX_CANVAS_PIXELS`].
pub fn draw_display(
    page: &PageDisplay,
    options: &RasterOptions,
    images: &dyn ImageSource,
) -> Result<Bitmap, RenderError> {
    let area = options.area.unwrap_or(RectPt { x: 0.0, y: 0.0, w: page.width, h: page.height });
    let scale = options.scale;
    // Rounded up so nothing is cut; the size is checked before anything is allocated
    let w = (area.w * scale).ceil().max(1.0);
    let h = (area.h * scale).ceil().max(1.0);
    if (w * h).is_nan() || w * h > MAX_CANVAS_PIXELS as f64 {
        return Err(RenderError::TooLarge);
    }
    // The paper colour fills the page first
    let background = parse_color(paper_colors(options.paper).0, 1.0);
    let canvas = Canvas::new(w as usize, h as usize, Some(background));
    let d = [scale, 0.0, 0.0, scale, -area.x * scale, -area.y * scale];
    let shared = Shared { images, cancel: options.cancel };
    let mut target = Target::new(canvas, d, shared, options.paper, 0);
    shared.check()?;
    target.draw_ops(&page.ops)?;
    Ok(Bitmap { width: w as u32, height: h as u32, rgba: target.canvas.rgba.into() })
}

/// The blend function of a mode, none for Normal.
fn blend_function(mode: BlendMode) -> Option<BlendFn> {
    // Source over needs no function
    let f: BlendFn = match mode {
        BlendMode::Normal => return None,
        // The separable functions of ISO 32000-2 Table 134
        BlendMode::Multiply => |b, s| b * s,
        BlendMode::Screen => |b, s| b + s - b * s,
        BlendMode::Overlay => |b, s| hard_light(s, b),
        BlendMode::Darken => f64::min,
        BlendMode::Lighten => f64::max,
        // Dodge and burn guard their divisions
        BlendMode::ColorDodge => |b, s| match () {
            () if b == 0.0 => 0.0,
            () if s >= 1.0 => 1.0,
            () => (b / (1.0 - s)).min(1.0),
        },
        BlendMode::ColorBurn => |b, s| match () {
            () if b >= 1.0 => 1.0,
            () if s <= 0.0 => 0.0,
            () => 1.0 - ((1.0 - b) / s).min(1.0),
        },
        BlendMode::HardLight => hard_light,
        // The W3C form of soft light
        BlendMode::SoftLight => |b, s| {
            if s <= 0.5 {
                return b - (1.0 - 2.0 * s) * b * (1.0 - b);
            }
            let d = if b <= 0.25 { ((16.0 * b - 12.0) * b + 4.0) * b } else { b.sqrt() };
            b + (2.0 * s - 1.0) * (d - b)
        },
        BlendMode::Difference => |b, s| (b - s).abs(),
        BlendMode::Exclusion => |b, s| b + s - 2.0 * b * s,
    };
    Some(f)
}

fn hard_light(b: f64, s: f64) -> f64 {
    if s <= 0.5 { b * 2.0 * s } else { b + (2.0 * s - 1.0) - b * (2.0 * s - 1.0) }
}

/// The product of two coverages as bytes.
fn scaled(v: u8, by: u8) -> u8 {
    js::round(f64::from(v) * f64::from(by) / 255.0).clamp(0.0, 255.0) as u8
}

/// The value of a mask at a device pixel, `None` outside it.
fn mask_at(mask: &Mask, x: i64, y: i64) -> Option<u8> {
    // Relative to the mask's own origin
    let (px, py) = (x.checked_sub(mask.x0)?, y.checked_sub(mask.y0)?);
    let (px, py) = (usize::try_from(px).ok()?, usize::try_from(py).ok()?);
    if px >= mask.w || py >= mask.h {
        return None;
    }
    mask.data.get(py.checked_mul(mask.w)?.checked_add(px)?).copied()
}

/// The bytes of a box of device pixels, each computed from its position.
fn mask_of(x0: i64, y0: i64, x1: i64, y1: i64, value: impl Fn(i64, i64) -> u8) -> Mask {
    let w = usize::try_from(x1.saturating_sub(x0)).unwrap_or(0);
    let h = usize::try_from(y1.saturating_sub(y0)).unwrap_or(0);
    let mut data = Vec::with_capacity(w.saturating_mul(h));
    // Row by row
    for y in y0..y1 {
        for x in x0..x1 {
            data.push(value(x, y));
        }
    }
    // The box keeps its place on the canvas
    Mask { x0, y0, w, h, data }
}

/// A clip that lets nothing through.
const NOTHING: ResolvedClip = ResolvedClip { x0: 0, y0: 0, x1: 0, y1: 0, mask: None };

/// The device box of the four corners of a page box: (min x, min y, max x, max y).
fn device_bounds(d: &Matrix, b: BoxArray) -> (f64, f64, f64, f64) {
    // All four corners, as the matrix may rotate
    let points = [(b[0], b[1]), (b[2], b[1]), (b[2], b[3]), (b[0], b[3])].map(|(x, y)| apply_matrix(d, x, y));
    // Their smallest box
    let fold = |v: [f64; 4], f: fn(f64, f64) -> f64, from: f64| v.into_iter().fold(from, f);
    let (xs, ys) = (points.map(|p| p.0), points.map(|p| p.1));
    (
        fold(xs, f64::min, f64::INFINITY),
        fold(ys, f64::min, f64::INFINITY),
        fold(xs, f64::max, f64::NEG_INFINITY),
        fold(ys, f64::max, f64::NEG_INFINITY),
    )
}

/// How far the filters of a group reach outside its bounds, in page units.
fn filter_reach(filters: &[GroupFilter]) -> f64 {
    // Three sigmas hold a Gaussian; shadows also move and spread
    let reach = |f: &GroupFilter| match *f {
        GroupFilter::Shadow { dx, dy, sigma, spread, .. } | GroupFilter::InnerShadow { dx, dy, sigma, spread, .. } => {
            3.0 * sigma + dx.abs().max(dy.abs()) + spread.abs()
        }
        GroupFilter::Blur { sigma }
        | GroupFilter::BackdropBlur { sigma, .. }
        | GroupFilter::InnerGlow { sigma, .. }
        | GroupFilter::Feather { sigma } => 3.0 * sigma,
    };
    // The widest reach wins
    filters.iter().map(reach).fold(0.0, f64::max)
}

/// A layer of one colour with the plane as its alpha.
fn tinted(alpha: &[f32], color: Rgb, opacity: f64) -> Vec<u8> {
    let [r, g, b] = color;
    let pixel = |&a: &f32| [r, g, b, js::round((f64::from(a) * opacity).clamp(0.0, 1.0) * 255.0) as u8];
    alpha.iter().flat_map(pixel).collect()
}

/// Column and row of pixel `i` in rows of `width`.
fn position(i: usize, width: usize) -> (i64, i64) {
    let width = width.max(1);
    let signed = |v: Option<usize>| i64::try_from(v.unwrap_or(0)).unwrap_or(0);
    (signed(i.checked_rem(width)), signed(i.checked_div(width)))
}

/// A plane moved by whole pixels; what comes in from outside is `fill`.
fn shifted(plane: &[f32], w: usize, dx: f64, dy: f64, fill: f32) -> Vec<f32> {
    // Whole pixels only
    let (dx, dy) = (dx as i64, dy as i64);
    let w_signed = i64::try_from(w).unwrap_or(i64::MAX).max(1);
    // Each output pixel reads where it came from
    (0..plane.len())
        .map(|i| {
            let (x, y) = position(i, w);
            let (sx, sy) = (x.saturating_sub(dx), y.saturating_sub(dy));
            let at = (sx >= 0 && sx < w_signed && sy >= 0)
                .then(|| usize::try_from(sy.saturating_mul(w_signed).saturating_add(sx)).ok())
                .flatten();
            at.and_then(|at| plane.get(at)).copied().unwrap_or(fill)
        })
        .collect()
}

/// Multiplies the alpha of every pixel by the matching value of a plane.
fn scale_alpha(rgba: &mut [u8], by: impl Iterator<Item = f64>) {
    for (pixel, k) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(by) {
        pixel[3] = js::round(f64::from(pixel[3]) * k).clamp(0.0, 255.0) as u8;
    }
}

/// The content with a tinted plane blended over it.
fn painted_over(
    content: Vec<u8>,
    w: usize,
    h: usize,
    plane: &[f32],
    color: Rgb,
    blend: BlendMode,
    opacity: f64,
) -> Vec<u8> {
    // A temporary canvas does the blending
    let mut over = Canvas::new(w, h, None);
    over.rgba = content;
    over.blend_fn = blend_function(blend);
    over.draw_layer(&tinted(plane, color, 1.0), 0, 0, w, h, opacity);
    over.rgba
}

impl<'a> Target<'a> {
    // Every layer has its own caches, as they depend on its size and matrix
    fn new(canvas: Canvas, d: Matrix, shared: Shared<'a>, paper: PaperTheme, depth: u32) -> Self {
        Self {
            canvas,
            d,
            shared,
            clips: Fifo::new(MAX_CACHED_CLIPS),
            masks: Fifo::new(MAX_CACHED_MASKS),
            cells: Fifo::new(MAX_CACHED_CELLS),
            // Colours follow the paper of this layer
            colors: Colors { paper, mapped: RefCell::new(HashMap::new()) },
            depth,
            // No clip mask is installed
            installed: None,
        }
    }

    /// A transparent layer whose origin is the device pixel (x0, y0) of this one.
    fn layer(&self, x0: i64, y0: i64, w: usize, h: usize) -> Target<'a> {
        let [a, b, c, d, e, f] = self.d;
        let moved = [a, b, c, d, e - x0 as f64, f - y0 as f64];
        Target::new(Canvas::new(w, h, None), moved, self.shared, self.colors.paper, self.depth.saturating_add(1))
    }

    fn draw_ops(&mut self, ops: &[DisplayOp]) -> Result<(), RenderError> {
        for (index, op) in ops.iter().enumerate() {
            // Looked at every 100 ops: rendering does not yield
            if index % 100 == 99 {
                self.shared.check()?;
            }
            // Ops paint in the order they were recorded
            self.draw_op(op)?;
        }
        Ok(())
    }

    fn draw_op(&mut self, op: &DisplayOp) -> Result<(), RenderError> {
        let clip = self.resolve_clip(op.clip.as_ref())?;
        if clip.x1 <= clip.x0 || clip.y1 <= clip.y0 {
            return Ok(());
        }
        // The soft mask is rendered before this canvas is clipped
        match &op.mask {
            Some(soft) => {
                let plane = self.soft_mask(soft)?;
                self.canvas.clip_mask = Some(merge_masks(self.canvas.width, &clip, &plane));
                self.installed = None;
            }
            None => self.install(clip.mask.as_ref()),
        }
        // The canvas enforces the clip and blend for this op
        let [x0, y0, x1, y1] = [clip.x0, clip.y0, clip.x1, clip.y1].map(|v| v as f64);
        self.canvas.clip_box = Some(ClipBox { x0, y0, x1, y1 });
        self.canvas.blend_fn = blend_function(op.blend);
        let result = self.draw_kind(op);
        self.canvas.clip_box = None;
        self.canvas.blend_fn = None;
        // A soft mask applies to its own op only; a clip mask stays for the next op under the same clip
        if op.mask.is_some() {
            self.canvas.clip_mask = None;
        }
        result
    }

    /// Puts a clip mask (or none) on the canvas, copying it only when it changes.
    fn install(&mut self, mask: Option<&Arc<Mask>>) {
        // Comparing addresses is enough: resolved masks are never changed
        let same = match (&self.installed, mask) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        // The copy happens once per change of clip
        if !same {
            self.canvas.clip_mask = mask.map(|m| Mask { x0: m.x0, y0: m.y0, w: m.w, h: m.h, data: m.data.clone() });
            self.installed = mask.cloned();
        }
    }

    fn draw_kind(&mut self, op: &DisplayOp) -> Result<(), RenderError> {
        match &op.kind {
            // Fills flatten the path in device space
            OpKind::Fill { path, even_odd, paint } => {
                let polys = path.flatten(&self.d);
                if !polys.is_empty() {
                    self.fill(&polys, paint, op.alpha, *even_odd)?;
                }
                Ok(())
            }
            // Strokes become filled outlines
            OpKind::Stroke { path, width, cap, join, miter, dash, phase, paint } => {
                let k = mean_scale(&self.d);
                let device = width * k;
                // A line thinner than a pixel is drawn one pixel wide and faded
                let thin = if device < 1.0 && device > 0.0 { device } else { 1.0 };
                let dash: Vec<f64> = dash.iter().map(|x| x * k).collect();
                let pen = Pen { width: device.max(1.0), cap: *cap, join: *join, miter: *miter };
                let polys = path.flatten(&self.d);
                let outline =
                    if dash.is_empty() { pen.outline(&polys) } else { pen.outline(&dashed(&polys, &dash, phase * k)) };
                if outline.is_empty() {
                    return Ok(());
                }
                self.fill(&outline, paint, op.alpha * thin, false)
            }
            // Images and shadings cannot fail
            OpKind::Image { image, matrix, color, interpolate } => {
                self.image(image, matrix, *color, *interpolate, op.alpha);
                Ok(())
            }
            OpKind::Shade { shading, matrix } => {
                self.shade(shading, &multiply(matrix, &self.d), op.alpha);
                Ok(())
            }
            // Layers can be cancelled
            OpKind::Group { ops, filters, bounds } => self.group(ops, filters, *bounds, op.alpha),
            OpKind::Boolean { op: how, operands, content, bounds } => {
                self.boolean(*how, operands, content, *bounds, op.alpha)
            }
        }
    }

    /// The clip chain resolved from the outside in (in a loop: the chain can be very long).
    fn resolve_clip(&mut self, clip: Option<&Arc<Clip>>) -> Result<ResolvedClip, RenderError> {
        let side = |v: usize| i64::try_from(v).unwrap_or(i64::MAX);
        let mut current =
            ResolvedClip { x0: 0, y0: 0, x1: side(self.canvas.width), y1: side(self.canvas.height), mask: None };
        // The links not resolved yet, innermost first
        let mut pending = Vec::new();
        let mut next = clip;
        // Walk outwards to a resolved ancestor
        while let Some(link) = next {
            if let Some(hit) = self.clips.get(Arc::as_ptr(link) as usize) {
                current = hit;
                break;
            }
            pending.push(link);
            next = link.parent.as_ref();
        }
        // Then resolve inwards, as a recursion would
        for (index, link) in pending.into_iter().rev().enumerate() {
            if index % 100 == 99 {
                self.shared.check()?;
            }
            current = self.clip_within(link, &current);
            self.clips.set(Arc::as_ptr(link) as usize, current.clone());
        }
        Ok(current)
    }

    /// One clip path intersected with its resolved parent.
    fn clip_within(&mut self, clip: &Clip, parent: &ResolvedClip) -> ResolvedClip {
        let device = clip.path.transform(&self.d);
        // A rectangle needs no mask: its rounded box is exact enough
        if let Some(rect) = device.as_rect() {
            let [x0, y0, x1, y1] = rect.map(|v| js::round(v) as i64);
            let (x0, y0) = (parent.x0.max(x0), parent.y0.max(y0));
            let (x1, y1) = (parent.x1.min(x1), parent.y1.min(y1));
            return ResolvedClip { x0, y0, x1, y1, mask: parent.mask.clone() };
        }
        // Another shape is rasterised to coverage
        let Some(own) = self.canvas.coverage_mask(&device.flatten(&IDENTITY), clip.even_odd) else {
            return NOTHING;
        };
        let side = |v: usize| i64::try_from(v).unwrap_or(i64::MAX);
        // Cut to the parent's box
        let (x0, y0) = (parent.x0.max(own.x0), parent.y0.max(own.y0));
        let x1 = parent.x1.min(own.x0.saturating_add(side(own.w)));
        let y1 = parent.y1.min(own.y0.saturating_add(side(own.h)));
        if x1 <= x0 || y1 <= y0 {
            return NOTHING;
        }
        // Multiplied by the parent's mask where it has one
        let mask = mask_of(x0, y0, x1, y1, |x, y| {
            let v = mask_at(&own, x, y).unwrap_or(0);
            match &parent.mask {
                Some(pm) => mask_at(pm, x, y).map_or(0, |p| scaled(v, p)),
                None => v,
            }
        });
        ResolvedClip { x0, y0, x1, y1, mask: Some(Arc::new(mask)) }
    }

    /// The mask plane of a soft mask over the whole canvas.
    fn soft_mask(&mut self, soft: &Arc<SoftMask>) -> Result<Arc<Vec<u8>>, RenderError> {
        let key = Arc::as_ptr(soft) as usize;
        if let Some(plane) = self.masks.get(key) {
            return Ok(plane);
        }
        self.shared.check()?;
        let (w, h) = (self.canvas.width, self.canvas.height);
        let [r, g, b] = soft.backdrop.map(f64::from);
        let background = soft.luminosity.then_some(Rgba { r, g, b, a: 1.0 });
        // The mask group is painted in its own colours, whatever the paper
        let mut sub = Target::new(Canvas::new(w, h, background), self.d, self.shared, PaperTheme::Light, 0);
        sub.draw_ops(&soft.ops)?;
        // Luminosity or alpha of the painted group
        let value = |&[r, g, b, a]: &[u8; 4]| {
            let v = if soft.luminosity {
                js::round(0.3 * f64::from(r) + 0.59 * f64::from(g) + 0.11 * f64::from(b)).clamp(0.0, 255.0) as u8
            } else {
                a
            };
            if soft.invert { u8::MAX.saturating_sub(v) } else { v }
        };
        // Kept for the ops that share the mask
        let plane = Arc::new(sub.canvas.rgba.as_chunks::<4>().0.iter().map(value).collect::<Vec<u8>>());
        self.masks.set(key, plane.clone());
        Ok(plane)
    }

    /// Fills polygons with a paint.
    fn fill(&mut self, polys: &[Polyline], paint: &Paint, alpha: f64, even_odd: bool) -> Result<(), RenderError> {
        match paint {
            // One colour
            Paint::Rgb(rgb) => {
                let color = self.colors.solid(*rgb, alpha);
                self.canvas.fill_polylines(polys, &move |_, _| color, even_odd);
            }
            // A colour per pixel, through the inverse of the shading matrix
            Paint::Shader { shading, matrix } => {
                let Some(inv) = invert_matrix(&multiply(matrix, &self.d)) else { return Ok(()) };
                let colors = &self.colors;
                let paint = |x: f64, y: f64| {
                    let (sx, sy) = apply_matrix(&inv, x, y);
                    if shading.bbox.is_some_and(|b| sx < b[0] || sx > b[2] || sy < b[1] || sy > b[3]) {
                        return CLEAR;
                    }
                    let (rgb, cover) = (shading.color_at)(sx, sy);
                    if cover == 0.0 { CLEAR } else { colors.exact(rgb, alpha * cover) }
                };
                self.canvas.fill_polylines(polys, &paint, even_odd);
            }
            // A repeated cell
            Paint::Tiling { pattern, .. } => self.fill_tiled(polys, pattern, alpha, even_odd)?,
        }
        Ok(())
    }

    /// Fills polygons with a repeated pattern cell.
    fn fill_tiled(
        &mut self,
        polys: &[Polyline],
        p: &Arc<TilingPattern>,
        alpha: f64,
        even_odd: bool,
    ) -> Result<(), RenderError> {
        let full = multiply(&p.matrix, &self.d);
        let Some(inv) = invert_matrix(&full) else { return Ok(()) };
        // One render of the cell serves every repeat
        let cell = self.cell(p, &full)?;
        let [x0, y0, ..] = p.bbox;
        // Each pixel is wrapped into the cell and sampled without smoothing
        let paint = |x: f64, y: f64| {
            let (px, py) = apply_matrix(&inv, x, y);
            // The double remainder keeps negative coordinates in range
            let u = (((px - x0) % p.xstep) + p.xstep) % p.xstep;
            let v = (((py - y0) % p.ystep) + p.ystep) % p.ystep;
            let cx = ((u * cell.sxk).floor() as usize).min(cell.canvas.width.saturating_sub(1));
            let cy = ((v * cell.syk).floor() as usize).min(cell.canvas.height.saturating_sub(1));
            let at = cy.saturating_mul(cell.canvas.width).saturating_add(cx).saturating_mul(4);
            let pixel = cell.canvas.rgba.get(at..).and_then(|s| s.first_chunk::<4>());
            let [r, g, b, a] = pixel.copied().unwrap_or_default().map(f64::from);
            Rgba { r, g, b, a: (a / 255.0) * alpha }
        };
        self.canvas.fill_polylines(polys, &paint, even_odd);
        Ok(())
    }

    /// The cell of a pattern at the resolution it is painted.
    fn cell(&mut self, p: &Arc<TilingPattern>, full: &Matrix) -> Result<Arc<Cell>, RenderError> {
        let key = Arc::as_ptr(p) as usize;
        // Rendered already for this layer
        if let Some(cell) = self.cells.get(key) {
            return Ok(cell);
        }
        self.shared.check()?;
        // The cell is rendered once at the resolution it shows at, capped
        let s = mean_scale(full);
        let side = |step: f64| (step * s).ceil().clamp(1.0, MAX_CELL);
        let (cw, ch) = (side(p.xstep), side(p.ystep));
        let (sxk, syk) = (cw / p.xstep, ch / p.ystep);
        let m = [sxk, 0.0, 0.0, syk, -p.bbox[0] * sxk, -p.bbox[1] * syk];
        let canvas = Canvas::new(cw as usize, ch as usize, None);
        // Cells keep their own colours, whatever the paper
        let mut sub = Target::new(canvas, m, self.shared, PaperTheme::Light, 0);
        sub.draw_ops(&p.ops)?;
        let cell = Arc::new(Cell { canvas: sub.canvas, sxk, syk });
        self.cells.set(key, cell.clone());
        Ok(cell)
    }

    /// Paints an image through the inverse of its matrix.
    fn image(&mut self, image: &ImageRef, matrix: &Matrix, color: Rgb, interpolate: bool, alpha: f64) {
        let full = multiply(matrix, &self.d);
        let Some(inv) = invert_matrix(&full) else { return };
        let across = js::hypot(full[0], full[1]).max(1e-6);
        let down = js::hypot(full[2], full[3]).max(1e-6);
        let smallest = (image.width / across).min(image.height / down);
        // A JPEG painted much smaller than it is may be decoded smaller
        let want = if image.reducible { reduction_of(smallest, smallest) } else { Default::default() };
        let (img, id) = match &image.data {
            ImageData::Ready(img) => (Some((**img).clone()), None),
            ImageData::Deferred(id) => (self.shared.images.load(*id, want), Some(*id)),
        };
        let Some(img) = img else { return };
        // The unit square in device space
        let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(x, y)| apply_matrix(&full, x, y));
        let quad = oriented(corners.iter().flat_map(|&(x, y)| [x, y]).collect());
        let (sx, sy) = (f64::from(img.width) / across, f64::from(img.height) / down);
        let factor = sx.min(sy).floor();
        // Shrinking a lot averages the source pixels first
        let src = if factor >= 2.0 {
            let factor = factor.min(f64::from(u32::MAX)) as u32;
            match id {
                Some(id) => self.shared.images.shrunk(id, &img, factor),
                None => shrink_image(&img, factor),
            }
        } else {
            img.clone()
        };
        // A stencil takes the fill colour
        let stencil = img.stencil.then(|| self.colors.solid(color, 1.0));
        // Enlarged or nearly full size pictures are interpolated
        let smooth = interpolate || sx.max(sy) > 0.5;
        let sampler = Sampler { image: &src, smooth };
        let paint = |x: f64, y: f64| {
            let (u, v) = apply_matrix(&inv, x, y);
            let [r, g, b, a] = sampler.at(u, v);
            let a = (a / 255.0) * alpha;
            match stencil {
                Some(s) => Rgba { a: a * s.a, ..s },
                None => Rgba { r, g, b, a },
            }
        };
        self.canvas.fill_polylines(&[quad], &paint, false);
    }

    fn shade(&mut self, shading: &Shading, full: &Matrix, alpha: f64) {
        match shading {
            // Triangles paint themselves
            Shading::Mesh(mesh) => self.mesh(mesh, full, alpha),
            // A function shading fills the clip box
            Shading::Function(f) => {
                let (Some(inv), Some(area)) = (invert_matrix(full), self.canvas.clip_box) else { return };
                let (x0, y0, x1, y1) = (area.x0, area.y0, area.x1, area.y1);
                let colors = &self.colors;
                let paint = |x: f64, y: f64| {
                    let (sx, sy) = apply_matrix(&inv, x, y);
                    if f.bbox.is_some_and(|b| sx < b[0] || sx > b[2] || sy < b[1] || sy > b[3]) {
                        return CLEAR;
                    }
                    let (rgb, cover) = (f.color_at)(sx, sy);
                    // The background shows where the shading has no value
                    match f.background {
                        Some(background) if cover == 0.0 => colors.solid(background, alpha),
                        _ if cover == 0.0 => CLEAR,
                        _ => colors.exact(rgb, alpha * cover),
                    }
                };
                self.canvas.fill_rect(x0, y0, x1, y1, &paint);
            }
        }
    }

    fn mesh(&mut self, mesh: &MeshShading, full: &Matrix, alpha: f64) {
        // 15 numbers per triangle
        for triangle in mesh.triangles.as_chunks::<15>().0 {
            let [x0, y0, r0, g0, b0, x1, y1, r1, g1, b1, x2, y2, r2, g2, b2] = triangle.map(f64::from);
            let corners = [(x0, y0), (x1, y1), (x2, y2)].map(|(x, y)| apply_matrix(full, x, y));
            // Vertex colours are rounded, then mapped to the paper
            let colours = [[r0, g0, b0], [r1, g1, b1], [r2, g2, b2]].map(|c| {
                let rgb = c.map(|v| js::round(v).clamp(0.0, 255.0) as u8);
                let mapped = self.colors.solid(rgb, 1.0);
                [mapped.r, mapped.g, mapped.b]
            });
            self.canvas.fill_triangle(corners, colours, alpha);
        }
    }

    /// A group drawn on its own layer, filtered, then put on this canvas.
    fn group(
        &mut self,
        ops: &[DisplayOp],
        filters: &[GroupFilter],
        bounds: Option<BoxArray>,
        alpha: f64,
    ) -> Result<(), RenderError> {
        // Too deep: members are drawn straight onto this canvas
        if self.depth >= MAX_GROUP_DEPTH {
            return self.draw_ops(ops);
        }
        self.shared.check()?;
        // Filter distances scale with the page
        let k = mean_scale(&self.d);
        let reach = filter_reach(filters) * k;
        let (cw, ch) = (self.canvas.width as f64, self.canvas.height as f64);
        let (mut x0, mut y0, mut x1, mut y1) = (0.0, 0.0, cw, ch);
        // The layer covers the bounds plus what the filters reach
        if let Some(b) = bounds {
            let (lx, ly, hx, hy) = device_bounds(&self.d, b);
            (x0, y0) = ((lx - reach).floor() - 1.0, (ly - reach).floor() - 1.0);
            (x1, y1) = ((hx + reach).ceil() + 1.0, (hy + reach).ceil() + 1.0);
        }
        // Without filters nothing outside the clip can matter
        if let Some(c) = self.canvas.clip_box.filter(|_| filters.is_empty()) {
            (x0, y0, x1, y1) = (x0.max(c.x0), y0.max(c.y0), x1.min(c.x1), y1.min(c.y1));
        }
        // Never outside the canvas
        let (x0, y0, x1, y1) = (x0.max(0.0), y0.max(0.0), x1.min(cw), y1.min(ch));
        if !(x1 - x0 > 0.0 && y1 - y0 > 0.0) {
            return Ok(());
        }
        let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
        let (x0, y0) = (x0 as i64, y0 as i64);
        // Members are drawn on a transparent layer
        let mut sub = self.layer(x0, y0, w, h);
        sub.draw_ops(ops)?;
        let mut content = std::mem::take(&mut sub.canvas.rgba);
        let outer = self.canvas.blend_fn;
        // Filters apply in order; some change the content, some paint under it
        for filter in filters {
            self.shared.check()?;
            match filter {
                // The content itself is blurred
                GroupFilter::Blur { sigma } => content = blur_rgba(&content, w, h, sigma * k),
                // The edge of the blurred alpha fades the content inward
                GroupFilter::Feather { sigma } => {
                    let mut soft = alpha_plane(&content, w, h);
                    blur_plane(&mut soft, w, h, sigma * k);
                    scale_alpha(&mut content, soft.iter().map(|&s| ((f64::from(s) - 0.5) * 2.0).clamp(0.0, 1.0)));
                }
                // A shadow goes on this canvas before the content
                &GroupFilter::Shadow { dx, dy, sigma, color, opacity, blend, spread, knockout } => {
                    let plane = alpha_plane(&content, w, h);
                    let grown = if spread == 0.0 { plane.clone() } else { morph(plane.clone(), w, h, spread * k) };
                    let mut moved = shifted(&grown, w, js::round(dx * k), js::round(dy * k), 0.0);
                    blur_plane(&mut moved, w, h, sigma * k);
                    // The shadow is taken away where the content itself is opaque
                    if knockout {
                        for (m, &a) in moved.iter_mut().zip(&plane) {
                            *m = (f64::from(*m) * (1.0 - (f64::from(a) * 20.0).min(1.0))) as f32;
                        }
                    }
                    self.canvas.blend_fn = blend_function(blend);
                    self.canvas.draw_layer(&tinted(&moved, color, 1.0), x0, y0, w, h, opacity * alpha);
                    self.canvas.blend_fn = outer;
                }
                // An inner shadow is the outside, moved and kept inside the outline
                &GroupFilter::InnerShadow { dx, dy, sigma, spread, color, opacity, blend } => {
                    let plane = alpha_plane(&content, w, h);
                    let outside: Vec<f32> = plane.iter().map(|&a| (1.0 - f64::from(a)) as f32).collect();
                    let grown = if spread == 0.0 { outside } else { morph(outside, w, h, spread * k) };
                    let mut moved = shifted(&grown, w, js::round(dx * k), js::round(dy * k), 1.0);
                    blur_plane(&mut moved, w, h, sigma * k);
                    for (m, &a) in moved.iter_mut().zip(&plane) {
                        *m = (f64::from(*m) * f64::from(a)) as f32;
                    }
                    content = painted_over(content, w, h, &moved, color, blend, opacity);
                }
                // What lies under the shape is blurred and drawn back
                GroupFilter::BackdropBlur { sigma, shape, even_odd } => {
                    let back = self.copy_of(x0, y0, w, h);
                    let mut blurred = blur_rgba(&back, w, h, sigma * k);
                    let cover = sub.canvas.coverage_mask(&shape.flatten(&sub.d), *even_odd);
                    let at = |i: usize| {
                        cover
                            .as_ref()
                            .and_then(|c| {
                                let (x, y) = position(i, w);
                                mask_at(c, x, y)
                            })
                            .unwrap_or(0)
                    };
                    let shape_plane: Vec<f32> =
                        (0..w.saturating_mul(h)).map(|i| (f64::from(at(i)) / 255.0) as f32).collect();
                    scale_alpha(&mut blurred, shape_plane.iter().map(|&s| f64::from(s)));
                    self.canvas.blend_fn = outer;
                    self.canvas.draw_layer(&blurred, x0, y0, w, h, alpha);
                }
                // A glow from the edge, or from the centre
                &GroupFilter::InnerGlow { sigma, color, opacity, blend, center } => {
                    let plane = alpha_plane(&content, w, h);
                    let mut glow: Vec<f32> = if center {
                        plane.clone()
                    } else {
                        plane.iter().map(|&a| (1.0 - f64::from(a)) as f32).collect()
                    };
                    blur_plane(&mut glow, w, h, sigma * k);
                    for (g, &a) in glow.iter_mut().zip(&plane) {
                        *g = (f64::from(*g) * f64::from(a)) as f32;
                    }
                    content = painted_over(content, w, h, &glow, color, blend, opacity);
                }
            }
        }
        self.canvas.draw_layer(&content, x0, y0, w, h, alpha);
        Ok(())
    }

    /// The pixels of a box of this canvas.
    fn copy_of(&self, x0: i64, y0: i64, w: usize, h: usize) -> Vec<u8> {
        let (x0, y0) = (usize::try_from(x0).unwrap_or(0), usize::try_from(y0).unwrap_or(0));
        // Four bytes a pixel
        let row_bytes = w.saturating_mul(4);
        let mut out = vec![0; row_bytes.saturating_mul(h)];
        // Row by row
        for (y, to) in out.chunks_exact_mut(row_bytes.max(1)).enumerate() {
            let at = y.saturating_add(y0).saturating_mul(self.canvas.width).saturating_add(x0).saturating_mul(4);
            if let Some(from) = self.canvas.rgba.get(at..at.saturating_add(row_bytes)) {
                to.copy_from_slice(from);
            }
        }
        out
    }

    /// The alpha and pixels of ops drawn on a layer of their own.
    fn alpha_of(
        &self,
        ops: &[DisplayOp],
        x0: i64,
        y0: i64,
        w: usize,
        h: usize,
    ) -> Result<(Vec<f32>, Vec<u8>), RenderError> {
        self.shared.check()?;
        // Each operand has a layer of its own
        let mut sub = self.layer(x0, y0, w, h);
        sub.draw_ops(ops)?;
        Ok((alpha_plane(&sub.canvas.rgba, w, h), sub.canvas.rgba))
    }

    /// The combined alpha of the operands masks the content.
    fn boolean(
        &mut self,
        how: BooleanOp,
        operands: &[Vec<DisplayOp>],
        content: &[DisplayOp],
        bounds: Option<BoxArray>,
        alpha: f64,
    ) -> Result<(), RenderError> {
        // Too deep: the content is drawn unmasked
        if self.depth >= MAX_GROUP_DEPTH {
            return self.draw_ops(content);
        }
        let (cw, ch) = (self.canvas.width as f64, self.canvas.height as f64);
        let (mut x0, mut y0, mut x1, mut y1) = (0.0, 0.0, cw, ch);
        // Only the box of the bounds needs layers
        if let Some(b) = bounds {
            let (lx, ly, hx, hy) = device_bounds(&self.d, b);
            (x0, y0) = ((lx.floor() - 1.0).max(0.0), (ly.floor() - 1.0).max(0.0));
            (x1, y1) = ((hx.ceil() + 1.0).min(cw), (hy.ceil() + 1.0).min(ch));
        }
        let Some((first, rest)) = operands.split_first() else { return Ok(()) };
        if !(x1 - x0 > 0.0 && y1 - y0 > 0.0) {
            return Ok(());
        }
        let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
        let (x0, y0) = (x0 as i64, y0 as i64);
        // The first operand starts the result, each further one is combined into it
        let mut result = self.alpha_of(first, x0, y0, w, h)?.0;
        for operand in rest {
            let next = self.alpha_of(operand, x0, y0, w, h)?.0;
            for (to, &v) in result.iter_mut().zip(&next) {
                let (a, v) = (f64::from(*to), f64::from(v));
                *to = match how {
                    BooleanOp::Union => a + v - a * v,
                    BooleanOp::Subtract => a * (1.0 - v),
                    BooleanOp::Intersect => a * v,
                    BooleanOp::Exclude => a + v - 2.0 * a * v,
                } as f32;
            }
        }
        // The result becomes the content's alpha
        let mut pixels = self.alpha_of(content, x0, y0, w, h)?.1;
        scale_alpha(&mut pixels, result.iter().map(|&r| f64::from(r).clamp(0.0, 1.0)));
        self.canvas.draw_layer(&pixels, x0, y0, w, h, alpha);
        Ok(())
    }
}

/// The clip's box of a soft mask plane, multiplied by the clip's own mask.
fn merge_masks(width: usize, clip: &ResolvedClip, soft: &[u8]) -> Mask {
    let side = i64::try_from(width).unwrap_or(i64::MAX);
    // Outside the soft mask plane counts as hidden
    mask_of(clip.x0, clip.y0, clip.x1, clip.y1, |x, y| {
        let at = usize::try_from(y.saturating_mul(side).saturating_add(x)).ok();
        // The plane covers the whole canvas
        let v = at.and_then(|at| soft.get(at)).copied().unwrap_or(0);
        match &clip.mask {
            Some(cm) => mask_at(cm, x, y).map_or(0, |c| scaled(v, c)),
            None => v,
        }
    })
}

/// Reads an image at a point of its unit square.
struct Sampler<'a> {
    image: &'a PdfImage,
    smooth: bool,
}

impl Sampler<'_> {
    /// The pixel at column `x`, row `y`, clamped to the picture.
    fn pixel(&self, x: f64, y: f64) -> [f64; 4] {
        // Edge pixels repeat outside the picture
        let (w, h) = (self.image.width, self.image.height);
        let x = (x.max(0.0) as u64).min(u64::from(w.saturating_sub(1)));
        let y = (y.max(0.0) as u64).min(u64::from(h.saturating_sub(1)));
        let at = y.saturating_mul(u64::from(w)).saturating_add(x).saturating_mul(4) as usize;
        let pixel = self.image.rgba.get(at..).and_then(|s| s.first_chunk::<4>());
        pixel.copied().unwrap_or_default().map(f64::from)
    }

    /// Unit-square position to colour: nearest pixel, or a blend of the four around it.
    fn at(&self, u: f64, v: f64) -> [f64; 4] {
        // The picture's first row is at the top of the unit square
        let ix = u * f64::from(self.image.width);
        let iy = (1.0 - v) * f64::from(self.image.height);
        if !self.smooth {
            return self.pixel(ix.floor(), iy.floor());
        }
        // Pixel centres are at half positions
        let (fx, fy) = (ix - 0.5, iy - 0.5);
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let (p00, p10) = (self.pixel(x0, y0), self.pixel(x0 + 1.0, y0));
        let (p01, p11) = (self.pixel(x0, y0 + 1.0), self.pixel(x0 + 1.0, y0 + 1.0));
        // Bilinear blend of each channel, alpha included
        let mut out = [0.0; 4];
        for (i, to) in out.iter_mut().enumerate() {
            let of = |p: &[f64; 4]| p.get(i).copied().unwrap_or(0.0);
            *to = (of(&p00) * (1.0 - tx) + of(&p10) * tx) * (1.0 - ty) + (of(&p01) * (1.0 - tx) + of(&p11) * tx) * ty;
        }
        out
    }
}

/// The image shrunk by an integer factor, each output pixel the alpha-weighted average of its block.
#[must_use]
pub fn shrink_image(img: &PdfImage, factor: u32) -> PdfImage {
    // A factor of 0 would divide by nothing
    let factor = factor.max(1);
    let (iw, ih) = (u64::from(img.width), u64::from(img.height));
    let w = img.width.checked_div(factor).unwrap_or(0).max(1);
    let h = img.height.checked_div(factor).unwrap_or(0).max(1);
    let mut out = vec![0; u64::from(w).saturating_mul(u64::from(h)).saturating_mul(4) as usize];
    // One output pixel per block
    for (index, to) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = position(index, w as usize);
        let (x, y) = (x.unsigned_abs(), y.unsigned_abs());
        // Sums are doubles, as JavaScript's numbers are
        let (mut r, mut g, mut b, mut a, mut n) = (0.0_f64, 0.0, 0.0, 0.0, 0.0);
        let f = u64::from(factor);
        // A block wider than the picture repeats the last column or row: it is counted once, with that many repeats
        let repeats = |step: u64, side: u64| {
            let extra = if step.saturating_add(1) == side { f.saturating_sub(side) } else { 0 };
            extra.saturating_add(1) as f64
        };
        for j in 0..f.min(ih.max(1)) {
            let sy = y.saturating_mul(f).saturating_add(j).min(ih.saturating_sub(1));
            for i in 0..f.min(iw.max(1)) {
                // A block that fits lies inside the picture, so the clamp only matters for the repeated edge
                let sx = x.saturating_mul(f).saturating_add(i).min(iw.saturating_sub(1));
                let at = sy.saturating_mul(iw).saturating_add(sx).saturating_mul(4) as usize;
                let [pr, pg, pb, pa] =
                    img.rgba.get(at..).and_then(|s| s.first_chunk::<4>()).copied().unwrap_or_default();
                let count = repeats(i, iw) * repeats(j, ih);
                let weight = f64::from(pa) * count;
                r += f64::from(pr) * weight;
                g += f64::from(pg) * weight;
                b += f64::from(pb) * weight;
                a += weight;
                n += count;
            }
        }
        let mean = |sum: f64, count: f64| js::round(sum / count).clamp(0.0, 255.0) as u8;
        // Colour is weighted by alpha, so clear pixels add none
        if a > 0.0 {
            *to = [mean(r, a), mean(g, a), mean(b, a), 0];
        }
        to[3] = mean(a, n);
    }
    PdfImage { width: w, height: h, stencil: img.stencil, rgba: out.into() }
}

/// Signed area of a closed polygon given as x, y pairs.
fn signed_area(pts: &[f64]) -> f64 {
    let points = pts.as_chunks::<2>().0;
    let next = points.iter().cycle().skip(1);
    points.iter().zip(next).map(|(&[x, y], &[nx, ny])| x * ny - nx * y).sum::<f64>() / 2.0
}

/// A closed polygon with the winding every stroke piece must share.
fn oriented(pts: Vec<f64>) -> Polyline {
    // Reversed when the area is positive
    if signed_area(&pts) > 0.0 {
        let reversed = pts.as_chunks::<2>().0.iter().rev().flatten().copied().collect();
        return Polyline { pts: reversed, closed: true };
    }
    Polyline { pts, closed: true }
}

/// A disc as a polygon.
fn disc(cx: f64, cy: f64, r: f64) -> Polyline {
    // More sides for a larger disc
    let n = (r * 3.0).ceil().clamp(8.0, 48.0) as u32;
    let point = |i: u32| {
        let a = (2.0 * PI * f64::from(i)) / f64::from(n);
        [cx + r * js::cos(a), cy + r * js::sin(a)]
    };
    oriented((0..n).flat_map(point).collect())
}

/// The polylines cut into the "on" pieces of a dash pattern.
fn dashed(polys: &[Polyline], pattern: &[f64], phase: f64) -> Vec<Polyline> {
    // No positive length means a solid line
    let total: f64 = pattern.iter().sum();
    if !(total > 0.0 && total.is_finite()) {
        return polys.iter().map(|p| Polyline { pts: p.pts.clone(), closed: p.closed }).collect();
    }
    let length = |i: usize| pattern.get(i.checked_rem(pattern.len()).unwrap_or(0)).copied().unwrap_or(0.0);
    let mut out = Vec::new();
    // What the subpaths of one stroke have used together
    let mut used = 0u32;
    // Each subpath starts the pattern again at the phase
    for p in polys {
        // One long subpath does not take the dashes of the others
        let most = MAX_DASHES.min(MAX_STROKE_DASHES.saturating_sub(used));
        let mut guard = 0u32;
        let mut pts = p.pts.clone();
        // A closed path returns to its first point
        if p.closed {
            pts.extend(p.pts.iter().take(2));
        }
        let (mut index, mut left, mut on) = (0usize, length(0), true);
        let mut skip = ((phase % total) + total) % total;
        // Consume the phase
        while skip > 0.0 {
            if skip >= left {
                skip -= left;
                index = index.saturating_add(1).checked_rem(pattern.len()).unwrap_or(0);
                left = length(index);
                on = !on;
            } else {
                left -= skip;
                skip = 0.0;
            }
        }
        let points = pts.as_chunks::<2>().0;
        // The piece being built while the pattern is on
        let mut current: Vec<f64> = match points.first() {
            Some(first) if on => first.to_vec(),
            _ => Vec::new(),
        };
        for pair in points.windows(2) {
            let &[[mut x0, mut y0], [x1, y1]] = pair else { continue };
            if guard >= most {
                break;
            }
            let mut segment = js::hypot(x1 - x0, y1 - y0);
            // Cut the segment where the pattern switches
            while segment > left && guard < most {
                guard = guard.saturating_add(1);
                let f = left / segment;
                x0 += (x1 - x0) * f;
                y0 += (y1 - y0) * f;
                segment -= left;
                if on {
                    current.extend([x0, y0]);
                    out.push(Polyline { pts: std::mem::take(&mut current), closed: false });
                } else {
                    current = vec![x0, y0];
                }
                on = !on;
                index = index.saturating_add(1).checked_rem(pattern.len()).unwrap_or(0);
                left = length(index);
                // A zero entry still moves on, so the loop ends
                if left == 0.0 || left.is_nan() {
                    left = 0.01;
                }
            }
            left -= segment;
            if on {
                if current.is_empty() {
                    current.extend([x0, y0]);
                }
                current.extend([x1, y1]);
            }
        }
        used = used.saturating_add(guard);
        // The last piece, if it has a segment
        if on && current.len() >= 4 {
            out.push(Polyline { pts: current, closed: false });
        }
    }
    out
}

/// How a stroke is drawn: cap 0 butt, 1 round, 2 square; join 0 miter (with the limit), 1 round, 2 bevel.
struct Pen {
    width: f64,
    cap: f64,
    join: f64,
    miter: f64,
}

impl Pen {
    /// The outline of a stroke as polygons: a quad per segment, join pieces at interior vertices and caps at open ends.
    fn outline(&self, polys: &[Polyline]) -> Vec<Polyline> {
        let mut out = Vec::new();
        // Every subpath adds its own pieces
        for p in polys {
            self.subpath(p, &mut out);
        }
        out
    }

    fn subpath(&self, p: &Polyline, out: &mut Vec<Polyline>) {
        let hw = self.width / 2.0;
        // Repeated points have no direction
        let mut points: Vec<(f64, f64)> = Vec::new();
        for &[x, y] in p.pts.as_chunks::<2>().0 {
            if points.last().is_none_or(|&(px, py)| js::hypot(x - px, y - py) > 1e-6) {
                points.push((x, y));
            }
        }
        // A closed path does not repeat its first point
        if let (true, Some(&first), Some(&last)) = (p.closed && points.len() >= 2, points.first(), points.last())
            && js::hypot(first.0 - last.0, first.1 - last.1) < 1e-6
        {
            points.pop();
        }
        let n = points.len();
        if n < 2 {
            // A single point shows only as a round or square cap
            if let Some(&(x, y)) = points.first() {
                if self.cap == 1.0 {
                    out.push(disc(x, y, hw));
                } else if self.cap == 2.0 {
                    let square = [x - hw, y - hw, x + hw, y - hw, x + hw, y + hw, x - hw, y + hw];
                    out.push(oriented(square.to_vec()));
                }
            }
            return;
        }
        // A closed path has a segment back to its start
        let segments = if p.closed { n } else { n.saturating_sub(1) };
        let point = |i: usize| points.get(i.checked_rem(n).unwrap_or(0)).copied().unwrap_or_default();
        for s in 0..segments {
            let ((ax, ay), (bx, by)) = (point(s), point(s.saturating_add(1)));
            // Unit direction and normal of the segment
            let len = js::hypot(bx - ax, by - ay);
            let (ux, uy) = ((bx - ax) / len, (by - ay) / len);
            let (nx, ny) = (-uy * hw, ux * hw);
            // A square cap lengthens the end segments
            let ea = if !p.closed && s == 0 && self.cap == 2.0 { hw } else { 0.0 };
            let eb = if !p.closed && s.saturating_add(1) == segments && self.cap == 2.0 { hw } else { 0.0 };
            out.push(oriented(vec![
                ax - ux * ea + nx,
                ay - uy * ea + ny,
                bx + ux * eb + nx,
                by + uy * eb + ny,
                bx + ux * eb - nx,
                by + uy * eb - ny,
                ax - ux * ea - nx,
                ay - uy * ea - ny,
            ]));
            if (p.closed || s.saturating_add(1) < segments) && hw > 0.6 {
                self.join_at(point(s.saturating_add(1)), point(s.saturating_add(2)), (ux, uy), out);
            }
        }
        // Round caps at both ends of an open path
        if !p.closed && self.cap == 1.0 {
            let ((ax, ay), (bx, by)) = (point(0), point(n.saturating_sub(1)));
            out.push(disc(ax, ay, hw));
            out.push(disc(bx, by, hw));
        }
    }

    /// The piece that fills the gap at `corner` between a segment of direction `u` and the one to `next`.
    fn join_at(&self, corner: (f64, f64), next: (f64, f64), u: (f64, f64), out: &mut Vec<Polyline>) {
        let hw = self.width / 2.0;
        let ((cx, cy), (ux, uy)) = (corner, u);
        let l = js::hypot(next.0 - cx, next.1 - cy);
        if l <= 1e-9 || l.is_nan() {
            return;
        }
        let (vx, vy) = ((next.0 - cx) / l, (next.1 - cy) / l);
        // The sign of the cross product gives the turn
        let cross = ux * vy - uy * vx;
        let dot = ux * vx + uy * vy;
        // Straight on needs no join
        if !(cross.abs() > 1e-6 || dot < 0.0) {
            return;
        }
        // Round join
        if self.join == 1.0 {
            out.push(disc(cx, cy, hw));
            return;
        }
        // The gap is on the outer side of the turn
        let side = if cross > 0.0 { -1.0 } else { 1.0 };
        let (p1x, p1y) = (cx + side * -uy * hw, cy + side * ux * hw);
        let (p2x, p2y) = (cx + side * -vy * hw, cy + side * vx * hw);
        let mut corners = vec![cx, cy, p1x, p1y];
        let sin_half = ((1.0 - dot) / 2.0).max(0.0).sqrt();
        // A miter join adds the tip while it stays within the limit
        if self.join == 0.0 && sin_half > 1e-6 && 1.0 / sin_half <= self.miter {
            let (mx, my) = (p1x + p2x - 2.0 * cx, p1y + p2y - 2.0 * cy);
            let ml = js::hypot(mx, my);
            if ml > 1e-9 {
                let tip = hw / sin_half;
                corners.extend([cx + (mx / ml) * tip, cy + (my / ml) * tip]);
            }
        }
        corners.extend([p2x, p2y]);
        out.push(oriented(corners));
    }
}
