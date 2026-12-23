//! The content-stream interpreter (ISO 32000-2 §8–9): runs a page's operators and records a display list plus glyph
//! placements. Graphics state, paths and clipping, colour (with patterns and shadings), text, images, form XObjects,
//! transparency, soft masks and optional content. Everything is bounded: operator count, display-op count,
//! graphics-state depth, form, pattern and glyph nesting, and decoded bytes per page.
// Ported: $SRC packages/engine-ts/src/pdf/interp.ts
// Engine: hayro-interpret interpret/{mod,state,path,text}.rs, context.rs, x_object.rs, pattern.rs, soft_mask.rs, ocg.rs

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use vd_contracts::{CancelToken, EngineError, WarningCode};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::image::Owner;
use vd_engine_base::js;

use crate::colorspace::{ColorSpace, parse_color_space};
use crate::display::{
    BlendMode, Clip, DisplayOp, ImageData, ImageRef, OpKind, Paint, Rgb, Shading, SoftMask, TilingPattern,
};
use crate::document::PdfDocument;
use crate::font::{PdfFont, PdfGlyph, load_font};
use crate::geometry::{IDENTITY, Matrix, PdfPath, apply_matrix, mean_scale, multiply};
use crate::image::{expand_inline_dict, is_reducible_jpeg};
use crate::objects::{Bytes, PdfDict, PdfObj, PdfStream, entry};
use crate::parser::{Lexer, index_of_bytes};
use crate::shading::parse_shading;
use crate::text::{MAX_PLACED_GLYPHS, PlacedGlyph};

/// Saved graphics states, nesting of forms, operands kept and ops recorded.
pub const MAX_STATES: usize = 4096;
pub const MAX_FORM_DEPTH: u32 = 24;
const MAX_OPERANDS: usize = 256;
pub const MAX_DISPLAY_OPS: i64 = 1_500_000;
/// Type 3 glyph procedures start no deeper than this.
const MAX_TYPE3_DEPTH: u32 = 4;
/// Operators or glyphs between looks at the cancel token.
const CANCEL_STRIDE: u32 = 256;

/// A loaded font with the dictionary that holds its address; `None` for a font that could not be loaded.
type LoadedFont = (Arc<PdfDict>, Option<Arc<Mutex<PdfFont>>>);

/// Fonts loaded for one document, by their dictionary (one entry per font object).
#[derive(Default)]
pub struct FontStore {
    loaded: HashMap<usize, LoadedFont>,
}

/// An image a page draws; it is decoded when first painted.
pub struct ImageEntry {
    /// What the picture cache keys the decoded pixels on.
    pub owner: Owner,
    /// An inline image lives only as long as its page.
    pub inline: bool,
    pub stream: PdfStream,
    pub resources: Option<Arc<PdfDict>>,
    pub stencil: bool,
}

/// Cache keys of the image XObjects of a document: the same object is the same picture on every page.
pub type ImageOwners = HashMap<(i64, i64), Owner>;

/// Shared inputs of one page's interpreters.
pub struct InterpContext<'a> {
    pub doc: &'a PdfDocument,
    pub fonts: &'a Arc<FontDb>,
    pub font_store: &'a mut FontStore,
    /// Object numbers of optional-content groups that are off in the default configuration.
    pub hidden_ocgs: &'a HashSet<i64>,
    pub owners: &'a mut ImageOwners,
    pub images: &'a mut Vec<ImageEntry>,
    /// Whether JPEGs drawn small may be decoded at reduced size.
    pub reduced_jpeg: bool,
    pub cancel: Option<&'a CancelToken>,
}

/// Counters shared by one page's interpreters (forms, patterns and glyphs draw into the same budget).
#[derive(Clone, Copy, Debug)]
pub struct Budget {
    pub operators: i64,
    pub bytes: i64,
    pub ops: i64,
    pub stopped: bool,
}

impl Budget {
    /// A fresh page budget.
    #[must_use]
    pub fn new(max_operators: u64, max_bytes: usize) -> Self {
        let operators = i64::try_from(max_operators).unwrap_or(i64::MAX);
        let bytes = i64::try_from(max_bytes).unwrap_or(i64::MAX);
        Self { operators, bytes, ops: MAX_DISPLAY_OPS, stopped: false }
    }
}

/// A fill or stroke colour: its space, RGB and (for pattern spaces) the selected pattern.
#[derive(Clone)]
struct PaintState {
    space: Arc<ColorSpace>,
    rgb: Rgb,
    pattern: PdfObj,
}

impl PaintState {
    /// Black in DeviceGray, or a colour of the same kind for uncoloured patterns.
    fn plain(rgb: Rgb) -> Self {
        Self { space: ColorSpace::gray(), rgb, pattern: PdfObj::Null }
    }
}

/// The graphics state. Saved by value (`q`) and restored by assignment (`Q`).
#[derive(Clone)]
struct GState {
    ctm: Matrix,
    clip: Option<Arc<Clip>>,
    fill: PaintState,
    stroke: PaintState,
    line_width: f64,
    cap: f64,
    join: f64,
    miter: f64,
    dash: Vec<f64>,
    phase: f64,
    ca: f64,
    stroke_alpha: f64,
    blend: BlendMode,
    smask: Option<Arc<SoftMask>>,
    font: Option<Arc<Mutex<PdfFont>>>,
    font_size: f64,
    tc: f64,
    tw: f64,
    th: f64,
    tl: f64,
    rise: f64,
    tmode: u8,
}

/// The paint of a fill or stroke, or the fact that it is a shading pattern.
enum Chosen {
    Paint(Paint),
    ShadingPattern,
    Nothing,
}

/// The interpreter of one content stream hierarchy (a page, an annotation, a pattern cell or a soft-mask group).
pub struct Interpreter<'c, 'a> {
    ctx: &'c mut InterpContext<'a>,
    budget: &'c mut Budget,
    pub ops: Vec<DisplayOp>,
    pub glyphs: Vec<PlacedGlyph>,
    gs: GState,
    stack: Vec<Option<GState>>,
    resources: Option<Arc<PdfDict>>,
    path: PdfPath,
    current: (f64, f64),
    start: (f64, f64),
    /// `W` or `W*` seen: the even-odd flag of the clip to apply after painting.
    pending_clip: Option<bool>,
    tm: Matrix,
    tlm: Matrix,
    text_clip: PdfPath,
    /// Marked-content stack: true entries hide everything until their `EMC`.
    marks: Vec<bool>,
    hidden: usize,
    form_depth: u32,
    /// Set by `d1` in a Type 3 glyph procedure: colour operators are ignored (the glyph is a stencil).
    ignore_color: bool,
    /// The matrix patterns of this stream are relative to.
    pattern_base: Matrix,
}

/// Operand `i` as a finite number, else 0.
fn num(a: &[PdfObj], i: usize) -> f64 {
    a.get(i).and_then(PdfObj::number).filter(|v| v.is_finite()).unwrap_or(0.0)
}

/// Operand `i` as a name, else empty.
fn name_of(a: &[PdfObj], i: usize) -> &str {
    a.get(i).and_then(PdfObj::as_name).unwrap_or("")
}

/// Six operands or array items as a matrix.
fn six(a: &[PdfObj]) -> Matrix {
    [num(a, 0), num(a, 1), num(a, 2), num(a, 3), num(a, 4), num(a, 5)]
}

/// PDF white space.
fn is_white(c: u8) -> bool {
    matches!(c, 32 | 10 | 13 | 9 | 12 | 0)
}

/// The rectangle of four corners as a closed path.
fn quad_path(corners: [(f64, f64); 4]) -> PdfPath {
    // Corners in order round the rectangle
    let mut path = PdfPath::default();
    let [a, b, c, d] = corners;
    path.move_to(a.0, a.1);
    // The close returns to the first corner
    for p in [b, c, d] {
        path.line_to(p.0, p.1);
    }
    path.close();
    path
}

impl<'c, 'a> Interpreter<'c, 'a> {
    /// A fresh interpreter whose default space is `base`; `depth` carries the nesting into forms, patterns and masks.
    pub fn new(ctx: &'c mut InterpContext<'a>, base: Matrix, budget: &'c mut Budget, depth: u32) -> Self {
        // The PDF defaults: black, 1 pt lines, butt caps, miter joins, opaque, Normal blending
        let gs = GState {
            ctm: base,
            clip: None,
            fill: PaintState::plain([0; 3]),
            stroke: PaintState::plain([0; 3]),
            // Line defaults
            line_width: 1.0,
            cap: 0.0,
            join: 0.0,
            miter: 10.0,
            dash: Vec::new(),
            phase: 0.0,
            // Both constant alphas are opaque
            ca: 1.0,
            stroke_alpha: 1.0,
            blend: BlendMode::Normal,
            smask: None,
            // No font until Tf; horizontal scaling is 1
            font: None,
            font_size: 0.0,
            tc: 0.0,
            tw: 0.0,
            th: 1.0,
            tl: 0.0,
            rise: 0.0,
            tmode: 0,
        };
        // Nothing is painted or clipped yet
        Self {
            ctx,
            budget,
            ops: Vec::new(),
            glyphs: Vec::new(),
            gs,
            stack: Vec::new(),
            resources: None,
            path: PdfPath::default(),
            current: (0.0, 0.0),
            start: (0.0, 0.0),
            pending_clip: None,
            // Text state outside a text object
            tm: IDENTITY,
            tlm: IDENTITY,
            text_clip: PdfPath::default(),
            marks: Vec::new(),
            hidden: 0,
            form_depth: depth,
            ignore_color: false,
            pattern_base: base,
        }
    }

    /// Fails when the caller no longer wants the page.
    fn check_cancel(&self) -> Result<(), EngineError> {
        if self.ctx.cancel.is_some_and(CancelToken::is_cancelled) { Err(EngineError::Cancelled) } else { Ok(()) }
    }

    /// Interprets a content stream with the given resources.
    ///
    /// # Errors
    /// Cancellation, or a typed error from a broken object or content stream.
    pub fn run(&mut self, content: &[u8], resources: Option<Arc<PdfDict>>) -> Result<(), EngineError> {
        // The stream's resources apply while it runs; the caller's come back afterwards (forms nest)
        let saved = self.resources.clone();
        if resources.is_some() {
            self.resources = resources;
        }
        let mut lex = Lexer::new(content, 0);
        let mut args: Vec<PdfObj> = Vec::new();
        let mut seen = 0u32;
        // Operands accumulate until an operator; the budgets stop runaway pages
        while !self.budget.stopped && !lex.at_end() {
            // Looked at regularly, operands included, so a stream of operands can be cancelled too
            seen = seen.wrapping_add(1);
            if seen % CANCEL_STRIDE == 1 {
                self.check_cancel()?;
            }
            let token = lex.read_object(false)?;
            let PdfObj::Keyword(word) = token else {
                if args.len() < MAX_OPERANDS {
                    args.push(token);
                }
                continue;
            };
            // The operator and display-op budgets end the whole page
            self.budget.operators = self.budget.operators.saturating_sub(1);
            if self.budget.operators < 0 || self.budget.ops <= 0 {
                self.stop();
                break;
            }
            if &*word == "BI" {
                self.inline_image(content, &mut lex)?;
            } else {
                self.operator(&word, &args)?;
            }
            args.clear();
        }
        self.resources = saved;
        Ok(())
    }

    /// Stops interpretation for the whole page and records why.
    fn stop(&mut self) {
        // The warning is given once per page
        if !self.budget.stopped {
            self.budget.stopped = true;
            self.ctx.doc.warn(WarningCode::ObjectNotDrawn);
        }
    }

    /// Draws a form XObject (an annotation appearance, for example) with `ctm` in force before its own /Matrix.
    ///
    /// # Errors
    /// Cancellation, or a typed error from the form's dictionary.
    pub fn draw_form(
        &mut self,
        form: &PdfStream,
        ctm: Matrix,
        resources: Option<Arc<PdfDict>>,
    ) -> Result<(), EngineError> {
        self.gs.ctm = ctm;
        self.resources = resources;
        self.do_form(form)
    }

    /// The warning for a part that failed to draw; cancellation is passed on.
    fn skipped(&self, result: Result<(), EngineError>, code: WarningCode) -> Result<bool, EngineError> {
        // A part that fails leaves the rest of the page
        match result {
            Ok(()) => Ok(false),
            // Cancel is not a damaged part
            Err(EngineError::Cancelled) => Err(EngineError::Cancelled),
            Err(_) => {
                self.ctx.doc.warn(code);
                Ok(true)
            }
        }
    }

    /// The entry `name` of the resource category `kind`.
    fn lookup(&self, kind: &str, name: &str) -> Result<PdfObj, EngineError> {
        // Without resources every name is unknown
        let Some(resources) = &self.resources else { return Ok(PdfObj::Null) };
        let category = self.ctx.doc.dict(entry(resources, kind))?;
        Ok(match category.as_deref().and_then(|c| c.get(name)) {
            Some(o) => self.ctx.doc.resolve(o)?,
            None => PdfObj::Null,
        })
    }

    /// Records an op with the clip, alpha, blend mode and mask in force, unless the content is hidden.
    fn push(&mut self, stroke: bool, kind: OpKind) {
        // Strokes and fills have their own constant alpha
        let alpha = if stroke { self.gs.stroke_alpha } else { self.gs.ca };
        let op =
            DisplayOp { clip: self.gs.clip.clone(), alpha, blend: self.gs.blend, mask: self.gs.smask.clone(), kind };
        self.record(op);
    }

    /// Adds a ready op and counts it.
    pub(crate) fn record(&mut self, op: DisplayOp) {
        // Hidden optional content records nothing and costs no budget
        if self.hidden > 0 {
            return;
        }
        self.ops.push(op);
        self.budget.ops = self.budget.ops.saturating_sub(1);
    }

    /// Runs one operator with its operands.
    fn operator(&mut self, op: &str, a: &[PdfObj]) -> Result<(), EngineError> {
        // Each family of operators has its own handler; unknown operators are ignored
        if self.path_operator(op, a) || self.state_operator(op, a) {
            return Ok(());
        }
        match op {
            // Parameters from a resource dictionary
            "gs" => {
                let dict = self.lookup("ExtGState", name_of(a, 0))?;
                self.ext_g_state(&dict)?;
            }
            "sh" => self.shade_op(a)?,
            // Painting operators: even-odd flag of the fill, stroke, close first
            "S" => self.paint_path(None, true, false)?,
            "s" => self.paint_path(None, true, true)?,
            "f" | "F" => self.paint_path(Some(false), false, false)?,
            "f*" => self.paint_path(Some(true), false, false)?,
            "B" => self.paint_path(Some(false), true, false)?,
            "B*" => self.paint_path(Some(true), true, false)?,
            "b" => self.paint_path(Some(false), true, true)?,
            "b*" => self.paint_path(Some(true), true, true)?,
            "n" => self.paint_path(None, false, false)?,
            // Colour operators, lower case for fills
            "g" => self.set_device(false, &ColorSpace::gray(), a),
            "G" => self.set_device(true, &ColorSpace::gray(), a),
            "rg" => self.set_device(false, &ColorSpace::rgb(), a),
            "RG" => self.set_device(true, &ColorSpace::rgb(), a),
            "k" => self.set_device(false, &ColorSpace::cmyk(), a),
            "K" => self.set_device(true, &ColorSpace::cmyk(), a),
            "cs" | "CS" => self.set_space(op == "CS", a)?,
            "sc" | "scn" => self.set_color(false, a)?,
            "SC" | "SCN" => self.set_color(true, a)?,
            // Text showing operators
            "Tf" => self.set_font(a)?,
            "Tj" => self.show_text(a.first())?,
            "'" => {
                self.move_text(0.0, -self.gs.tl);
                self.show_text(a.first())?;
            }
            "\"" => {
                self.gs.tw = num(a, 0);
                self.gs.tc = num(a, 1);
                self.move_text(0.0, -self.gs.tl);
                self.show_text(a.get(2))?;
            }
            "TJ" => self.show_array(a.first())?,
            // XObjects and marked content
            "Do" => self.do_x_object(a)?,
            "BDC" => self.begin_marked(a)?,
            _ => {}
        }
        Ok(())
    }

    /// Path construction; false when `op` is another kind of operator.
    fn path_operator(&mut self, op: &str, a: &[PdfObj]) -> bool {
        let ctm = self.gs.ctm;
        // Operand pair `i` moved into page space
        let at = |i: usize| apply_matrix(&ctm, num(a, i), num(a, i.saturating_add(1)));
        match op {
            // A move starts a subpath
            "m" => {
                let p = at(0);
                self.path.move_to(p.0, p.1);
                self.current = p;
                self.start = p;
            }
            // A line from the current point
            "l" => {
                let p = at(0);
                self.ensure_start();
                self.path.line_to(p.0, p.1);
                self.current = p;
            }
            // `v` takes its first control point from the current point, `y` its second from the end point
            "c" | "v" | "y" => {
                let (p1, p2, p3) = match op {
                    "c" => (at(0), at(2), at(4)),
                    "v" => (self.current, at(0), at(2)),
                    _ => (at(0), at(2), at(2)),
                };
                self.ensure_start();
                self.path.curve_to(p1.0, p1.1, p2.0, p2.1, p3.0, p3.1);
                self.current = p3;
            }
            // Closing returns the current point to the subpath start
            "h" => {
                self.path.close();
                self.current = self.start;
            }
            // A rectangle is moved corner by corner, so a rotated one stays exact
            "re" => {
                let (x, y, w, h) = (num(a, 0), num(a, 1), num(a, 2), num(a, 3));
                let corners = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].map(|(x, y)| apply_matrix(&ctm, x, y));
                let [p0, p1, p2, p3] = corners;
                self.path.move_to(p0.0, p0.1);
                for p in [p1, p2, p3] {
                    self.path.line_to(p.0, p.1);
                }
                self.path.close();
                self.current = p0;
                self.start = p0;
            }
            "W" => self.pending_clip = Some(false),
            "W*" => self.pending_clip = Some(true),
            _ => return false,
        }
        true
    }

    /// Graphics and text state; false when `op` is another kind of operator.
    fn state_operator(&mut self, op: &str, a: &[PdfObj]) -> bool {
        let value = num(a, 0);
        match op {
            // Save and restore the whole state
            "q" => {
                if self.stack.len() < MAX_STATES {
                    self.stack.push(Some(self.gs.clone()));
                }
            }
            "Q" => {
                if let Some(Some(saved)) = self.stack.pop() {
                    self.gs = saved;
                }
            }
            // The new matrix applies before the current one
            "cm" => self.gs.ctm = multiply(&six(a), &self.gs.ctm),
            "w" => self.gs.line_width = value.abs(),
            "J" => self.gs.cap = value,
            "j" => self.gs.join = value,
            "M" => self.gs.miter = value.max(1.0),
            // At most 32 dash lengths are kept
            "d" => {
                let lengths: Vec<f64> = a
                    .first()
                    .and_then(PdfObj::as_array)
                    .map_or_else(Vec::new, |d| d.iter().take(32).map(|x| x.number().map_or(0.0, f64::abs)).collect());
                // All zeros is a solid line
                self.gs.dash = if lengths.iter().any(|&x| x > 0.0) { lengths } else { Vec::new() };
                self.gs.phase = num(a, 1);
            }
            // A text object starts at the origin
            "BT" => {
                self.tm = IDENTITY;
                self.tlm = IDENTITY;
            }
            "ET" => self.end_text(),
            // Text state parameters
            "Tc" => self.gs.tc = value,
            "Tw" => self.gs.tw = value,
            "Tz" => self.gs.th = value / 100.0,
            "TL" => self.gs.tl = value,
            "Tr" => self.gs.tmode = value.trunc().clamp(0.0, 7.0) as u8,
            "Ts" => self.gs.rise = value,
            // Text positioning
            "Td" => self.move_text(value, num(a, 1)),
            "TD" => {
                self.gs.tl = -num(a, 1);
                self.move_text(value, num(a, 1));
            }
            "Tm" => {
                self.tm = six(a);
                self.tlm = self.tm;
            }
            "T*" => self.move_text(0.0, -self.gs.tl),
            "d1" => self.ignore_color = true,
            "BMC" => self.marks.push(false),
            "EMC" => {
                if self.marks.pop() == Some(true) {
                    self.hidden = self.hidden.saturating_sub(1);
                }
            }
            _ => return false,
        }
        true
    }

    /// A line or curve with no current path starts at the current point.
    fn ensure_start(&mut self) {
        // Also after painting, when the path is empty again
        if self.path.is_empty() {
            self.path.move_to(self.current.0, self.current.1);
            self.start = self.current;
        }
    }

    /// Paints the path: `fill` is the even-odd flag when it is filled. A pending clip applies afterwards.
    fn paint_path(&mut self, fill: Option<bool>, stroke: bool, close: bool) -> Result<(), EngineError> {
        // The path is consumed whatever is done with it
        let mut path = std::mem::take(&mut self.path);
        if close {
            path.close();
        }
        if !path.is_empty() {
            // Fill and stroke ops and the clip share one copy
            let path = Arc::new(path);
            if let Some(even_odd) = fill {
                self.fill_with(&path, even_odd)?;
            }
            if stroke {
                self.stroke_with(&path)?;
            }
            // The clip starts after this paint
            if let Some(even_odd) = self.pending_clip {
                let parent = self.gs.clip.take();
                self.gs.clip = Some(Arc::new(Clip { path, even_odd, parent }));
            }
        }
        self.pending_clip = None;
        Ok(())
    }

    fn fill_with(&mut self, path: &Arc<PdfPath>, even_odd: bool) -> Result<(), EngineError> {
        match self.paint_of(false)? {
            // A shading pattern paints its shading through the path as a clip
            Chosen::ShadingPattern => {
                if let Some((shading, matrix)) = self.shading_pattern()? {
                    let parent = self.gs.clip.clone();
                    let clip = Some(Arc::new(Clip { path: path.clone(), even_odd, parent }));
                    let (alpha, blend, mask) = (self.gs.ca, self.gs.blend, self.gs.smask.clone());
                    self.record(DisplayOp { clip, alpha, blend, mask, kind: OpKind::Shade { shading, matrix } });
                }
            }
            // A colour or a tiling pattern fills the path itself
            Chosen::Paint(paint) => self.push(false, OpKind::Fill { path: path.clone(), even_odd, paint }),
            Chosen::Nothing => {}
        }
        Ok(())
    }

    fn stroke_with(&mut self, path: &Arc<PdfPath>) -> Result<(), EngineError> {
        match self.paint_of(true)? {
            // Strokes with a shading pattern are not drawn
            Chosen::ShadingPattern => self.ctx.doc.warn(WarningCode::ObjectNotDrawn),
            Chosen::Paint(paint) => {
                // Widths and dashes are in user space: scaled into page space
                let k = mean_scale(&self.gs.ctm);
                // The pen is scaled by the mean of the matrix
                let kind = OpKind::Stroke {
                    path: path.clone(),
                    width: self.gs.line_width * k,
                    cap: self.gs.cap,
                    join: self.gs.join,
                    miter: self.gs.miter,
                    dash: self.gs.dash.iter().map(|d| d * k).collect(),
                    phase: self.gs.phase * k,
                    paint,
                };
                self.push(true, kind);
            }
            Chosen::Nothing => {}
        }
        Ok(())
    }

    /// The paint the fill or stroke state stands for.
    fn paint_of(&mut self, stroke: bool) -> Result<Chosen, EngineError> {
        let state = if stroke { &self.gs.stroke } else { &self.gs.fill };
        let rgb = state.rgb;
        // Outside a pattern space the colour is already known
        if !state.space.is_pattern() {
            return Ok(Chosen::Paint(Paint::Rgb(rgb)));
        }
        let pattern = self.ctx.doc.resolve(&state.pattern)?;
        let Some(d) = pattern.as_dict() else { return Ok(Chosen::Nothing) };
        // Shading (2) and tiling (1) patterns; anything else paints nothing
        match (self.ctx.doc.num(d, "PatternType")?, &pattern) {
            (Some(2.0), _) => Ok(Chosen::ShadingPattern),
            (Some(1.0), PdfObj::Stream(s)) => Ok(self
                .tiling(s, rgb)?
                .map_or(Chosen::Nothing, |p| Chosen::Paint(Paint::Tiling { pattern: Arc::new(p), color: rgb }))),
            _ => Ok(Chosen::Nothing),
        }
    }

    /// The numbers of an array entry, anything else in it read as 0.
    fn numbers(&self, d: &PdfDict, key: &str) -> Result<Option<Vec<f64>>, EngineError> {
        let array = self.ctx.doc.array(d, key)?;
        Ok(array.map(|a| a.iter().take(64).map(|x| x.number().unwrap_or(0.0)).collect()))
    }

    /// A /Matrix entry, the identity unless it has six numbers.
    fn matrix_of(&self, d: &PdfDict) -> Result<Matrix, EngineError> {
        Ok(self.numbers(d, "Matrix")?.and_then(|m| <[f64; 6]>::try_from(m).ok()).unwrap_or(IDENTITY))
    }

    /// The cell of a tiling pattern as ops in pattern space.
    fn tiling(&mut self, s: &PdfStream, rgb: Rgb) -> Result<Option<TilingPattern>, EngineError> {
        let d = s.dict.clone();
        let bbox = self.numbers(&d, "BBox")?;
        let xstep = self.ctx.doc.num(&d, "XStep")?.unwrap_or(0.0);
        let ystep = self.ctx.doc.num(&d, "YStep")?.unwrap_or(0.0);
        let Some([x0, y0, x1, y1, ..]) = bbox.as_deref() else { return Ok(None) };
        // A cell needs a box, both steps and room for one more level
        let [x0, y0, x1, y1] = [*x0, *y0, *x1, *y1];
        if xstep == 0.0 || ystep == 0.0 || xstep.is_nan() || ystep.is_nan() || self.form_depth > MAX_FORM_DEPTH {
            return Ok(None);
        }
        let matrix = multiply(&self.matrix_of(&d)?, &self.pattern_base);
        let uncolored = self.ctx.doc.num(&d, "PaintType")? == Some(2.0);
        let resources = self.ctx.doc.dict(entry(&d, "Resources"))?.or_else(|| self.resources.clone());
        let depth = self.form_depth.saturating_add(1);
        let max_bytes = usize::try_from(self.budget.bytes).unwrap_or(0);
        let doc = self.ctx.doc;
        let mut sub = Interpreter::new(&mut *self.ctx, IDENTITY, &mut *self.budget, depth);
        // An uncoloured pattern is a stencil painted in the colour that selected it
        if uncolored {
            sub.gs.fill = PaintState::plain(rgb);
            sub.gs.stroke = PaintState::plain(rgb);
        }
        sub.ignore_color = uncolored;
        // A cell that fails to run paints nothing
        let result = doc.bytes_up_to(s, max_bytes).and_then(|bytes| sub.run(&bytes, resources));
        let ops = std::mem::take(&mut sub.ops);
        if self.skipped(result, WarningCode::ObjectNotDrawn)? {
            return Ok(None);
        }
        // The box corners may come in any order
        let bbox = [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)];
        Ok(Some(TilingPattern { bbox, xstep: xstep.abs(), ystep: ystep.abs(), matrix, ops, uncolored }))
    }

    /// The shading and matrix of the fill's shading pattern.
    fn shading_pattern(&mut self) -> Result<Option<(Shading, Matrix)>, EngineError> {
        // The pattern matrix is relative to the stream's default space
        let pattern = self.ctx.doc.resolve(&self.gs.fill.pattern)?;
        let Some(d) = pattern.as_dict() else { return Ok(None) };
        let shading = parse_shading(self.ctx.doc, entry(d, "Shading"), self.resources.as_deref(), true)?;
        let Some(shading) = shading else { return Ok(None) };
        Ok(Some((shading, multiply(&self.matrix_of(d)?, &self.pattern_base))))
    }

    /// The `sh` operator: a shading painted over the current clip.
    fn shade_op(&mut self, a: &[PdfObj]) -> Result<(), EngineError> {
        // An unknown or unusable shading draws nothing
        let object = self.lookup("Shading", name_of(a, 0))?;
        if let Some(shading) = parse_shading(self.ctx.doc, &object, self.resources.as_deref(), false)? {
            let matrix = self.gs.ctm;
            self.push(false, OpKind::Shade { shading, matrix });
        }
        Ok(())
    }

    fn set_paint(&mut self, stroke: bool, state: PaintState) {
        // Fill and stroke states are kept apart
        if stroke {
            self.gs.stroke = state;
        } else {
            self.gs.fill = state;
        }
    }

    /// `g`, `rg`, `k` and their stroke forms.
    fn set_device(&mut self, stroke: bool, space: &Arc<ColorSpace>, a: &[PdfObj]) {
        // An uncoloured glyph or pattern keeps the caller's colour
        if self.ignore_color {
            return;
        }
        let comps: Vec<f64> = (0..space.n).map(|i| num(a, i)).collect();
        let rgb = space.to_rgb(&comps);
        self.set_paint(stroke, PaintState { space: space.clone(), rgb, pattern: PdfObj::Null });
    }

    /// `cs` and `CS`: the space with its initial colour.
    fn set_space(&mut self, stroke: bool, a: &[PdfObj]) -> Result<(), EngineError> {
        // An uncoloured glyph or pattern keeps the caller's colour
        if self.ignore_color {
            return Ok(());
        }
        let object = a.first().unwrap_or(&PdfObj::Null);
        let Some(space) = parse_color_space(self.ctx.doc, object, self.resources.as_deref())? else {
            return Ok(());
        };
        // A pattern space has no colour until a pattern is chosen
        let rgb = if space.is_pattern() { [0; 3] } else { space.to_rgb(&space.initial) };
        self.set_paint(stroke, PaintState { space, rgb, pattern: PdfObj::Null });
        Ok(())
    }

    /// `sc`, `scn` and their stroke forms.
    fn set_color(&mut self, stroke: bool, a: &[PdfObj]) -> Result<(), EngineError> {
        if self.ignore_color {
            return Ok(());
        }
        let current = if stroke { &self.gs.stroke } else { &self.gs.fill };
        let space = current.space.clone();
        let next = if space.is_pattern() {
            // The last operand names the pattern; numbers before it colour an uncoloured one
            let comps: Vec<f64> = a.iter().filter_map(PdfObj::number).collect();
            let under = space.under().filter(|u| comps.len() >= u.n);
            // Too few numbers keep the colour there was
            let rgb = under.map_or(current.rgb, |u| u.to_rgb(&comps));
            let pattern = match a.last().and_then(PdfObj::as_name) {
                Some(name) => self.lookup("Pattern", name)?,
                None => PdfObj::Null,
            };
            PaintState { space, rgb, pattern }
        } else {
            // One number per component, missing ones are 0
            let comps: Vec<f64> = (0..space.n).map(|i| num(a, i)).collect();
            let rgb = space.to_rgb(&comps);
            PaintState { space, rgb, pattern: PdfObj::Null }
        };
        self.set_paint(stroke, next);
        Ok(())
    }

    /// The `gs` operator: the entries of an ExtGState dictionary, in their order.
    fn ext_g_state(&mut self, o: &PdfObj) -> Result<(), EngineError> {
        // Anything but a dictionary changes nothing
        let Some(d) = o.as_dict() else { return Ok(()) };
        // Later entries win, so the order is the dictionary's
        for (key, raw) in d.iter() {
            let v = self.ctx.doc.resolve(raw)?;
            let number = v.number();
            match (key.as_str(), number) {
                ("LW", Some(n)) => self.gs.line_width = n.abs(),
                ("LC", Some(n)) => self.gs.cap = n,
                ("LJ", Some(n)) => self.gs.join = n,
                ("ML", Some(n)) => self.gs.miter = n.max(1.0),
                ("CA", Some(n)) => self.gs.stroke_alpha = n.clamp(0.0, 1.0),
                ("ca", Some(n)) => self.gs.ca = n.clamp(0.0, 1.0),
                ("D", _) => self.ext_dash(&v)?,
                ("BM", _) => self.gs.blend = self.blend_mode(&v)?,
                ("Font", _) => self.ext_font(&v)?,
                // A name (/None) removes the mask
                ("SMask", _) => {
                    self.gs.smask = match v.as_dict() {
                        Some(mask) => self.soft_mask(mask)?,
                        None => None,
                    };
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// The /D entry: `[lengths phase]`.
    fn ext_dash(&mut self, v: &PdfObj) -> Result<(), EngineError> {
        // A malformed entry leaves the dash as it was
        let Some(pair) = v.as_array() else { return Ok(()) };
        let lengths = self.ctx.doc.resolve(pair.first().unwrap_or(&PdfObj::Null))?;
        let Some(lengths) = lengths.as_array() else { return Ok(()) };
        // At most 32 lengths, all zeros meaning solid
        let mut dash = Vec::new();
        for x in lengths.iter().take(32) {
            dash.push(self.ctx.doc.resolve(x)?.number().unwrap_or(0.0).abs());
        }
        self.gs.dash = if dash.iter().any(|&x| x > 0.0) { dash } else { Vec::new() };
        self.gs.phase = self.ctx.doc.resolve(pair.get(1).unwrap_or(&PdfObj::Null))?.number().unwrap_or(0.0);
        Ok(())
    }

    /// The first blend mode named that is drawn, else Normal.
    fn blend_mode(&self, v: &PdfObj) -> Result<BlendMode, EngineError> {
        // A single name or an array of choices
        let names = v.as_array().map_or_else(|| vec![v.clone()], |a| a.iter().take(32).cloned().collect());
        // The first mode that is drawn wins
        for name in &names {
            let mode = match self.ctx.doc.resolve(name)?.as_name() {
                Some("Multiply") => BlendMode::Multiply,
                Some("Screen") => BlendMode::Screen,
                Some("Overlay") => BlendMode::Overlay,
                Some("Darken") => BlendMode::Darken,
                Some("Lighten") => BlendMode::Lighten,
                Some("ColorDodge") => BlendMode::ColorDodge,
                Some("ColorBurn") => BlendMode::ColorBurn,
                Some("HardLight") => BlendMode::HardLight,
                Some("SoftLight") => BlendMode::SoftLight,
                Some("Difference") => BlendMode::Difference,
                Some("Exclusion") => BlendMode::Exclusion,
                _ => continue,
            };
            return Ok(mode);
        }
        // Unknown modes, Compatible and Normal alike
        Ok(BlendMode::Normal)
    }

    /// The /Font entry: `[font size]`.
    fn ext_font(&mut self, v: &PdfObj) -> Result<(), EngineError> {
        // The size stays when the entry gives none
        let Some(pair) = v.as_array() else { return Ok(()) };
        let Some(dict) = self.ctx.doc.dict(pair.first().unwrap_or(&PdfObj::Null))? else { return Ok(()) };
        self.gs.font = self.font_of(&dict);
        let size = self.ctx.doc.resolve(pair.get(1).unwrap_or(&PdfObj::Null))?.number();
        self.gs.font_size = size.unwrap_or(self.gs.font_size);
        Ok(())
    }

    /// A soft mask from an ExtGState /SMask dictionary.
    fn soft_mask(&mut self, d: &PdfDict) -> Result<Option<Arc<SoftMask>>, EngineError> {
        // A mask inside itself stops at the depth limit
        if self.form_depth > MAX_FORM_DEPTH {
            return Ok(None);
        }
        let PdfObj::Stream(group) = self.ctx.doc.resolve(entry(d, "G"))? else { return Ok(None) };
        let luminosity = self.ctx.doc.name(d, "S")?.as_deref() == Some("Luminosity");
        // The group runs in its own interpreter, sharing the budget
        let (ctm, resources, depth) = (self.gs.ctm, self.resources.clone(), self.form_depth.saturating_add(1));
        let mut sub = Interpreter::new(&mut *self.ctx, ctm, &mut *self.budget, depth);
        let result = sub.draw_form(&group, ctm, resources);
        let ops = std::mem::take(&mut sub.ops);
        if self.skipped(result, WarningCode::ObjectNotDrawn)? {
            return Ok(None);
        }
        // The backdrop colour is given in the group's colour space
        let bc = self.numbers(d, "BC")?;
        let group_dict = self.ctx.doc.dict(entry(&group.dict, "Group"))?;
        let cs_object = group_dict.as_deref().map_or(&PdfObj::Null, |g| entry(g, "CS"));
        let cs = parse_color_space(self.ctx.doc, cs_object, self.resources.as_deref())?;
        let backdrop = match (bc, cs) {
            (Some(bc), Some(cs)) if bc.len() >= cs.n => cs.to_rgb(&bc),
            _ => [0; 3],
        };
        Ok(Some(Arc::new(SoftMask { luminosity, ops, backdrop, invert: false, bounds: None })))
    }

    /// The font of a dictionary, loaded once; `None` (with a warning) when it cannot be loaded.
    fn font_of(&mut self, d: &Arc<PdfDict>) -> Option<Arc<Mutex<PdfFont>>> {
        let key = Arc::as_ptr(d) as usize;
        if let Some((_, font)) = self.ctx.font_store.loaded.get(&key) {
            return font.clone();
        }
        // A failure is remembered too, so it warns once
        let font = match load_font(self.ctx.doc, self.ctx.fonts, d) {
            Ok(font) => font.map(|f| Arc::new(Mutex::new(f))),
            Err(_) => {
                self.ctx.doc.warn(WarningCode::FontNotLoaded);
                None
            }
        };
        // The dictionary is held so its address cannot come to mean another one
        self.ctx.font_store.loaded.insert(key, (d.clone(), font.clone()));
        font
    }

    fn set_font(&mut self, a: &[PdfObj]) -> Result<(), EngineError> {
        // An unknown font name shows no text
        let object = self.lookup("Font", name_of(a, 0))?;
        // A font is a dictionary, rarely a stream's dictionary
        self.gs.font = match &object {
            PdfObj::Dict(d) => self.font_of(d),
            PdfObj::Stream(s) => self.font_of(&s.dict),
            _ => None,
        };
        self.gs.font_size = num(a, 1);
        Ok(())
    }

    fn move_text(&mut self, tx: f64, ty: f64) {
        self.tlm = multiply(&[1.0, 0.0, 0.0, 1.0, tx, ty], &self.tlm);
        self.tm = self.tlm;
    }

    /// `ET` applies the clip the text modes 4 to 7 collected.
    fn end_text(&mut self) {
        // The collected outlines become one more clip
        let path = std::mem::take(&mut self.text_clip);
        if !path.is_empty() {
            let parent = self.gs.clip.take();
            self.gs.clip = Some(Arc::new(Clip { path: Arc::new(path), even_odd: false, parent }));
        }
    }

    /// `TJ`: strings with position adjustments between them.
    fn show_array(&mut self, o: Option<&PdfObj>) -> Result<(), EngineError> {
        let Some(items) = o.and_then(PdfObj::as_array) else { return Ok(()) };
        // Strings are shown, numbers move the position
        for item in items.iter() {
            let Some(e) = item.number() else {
                self.show_text(Some(item))?;
                continue;
            };
            // In thousandths of the font size, against the writing direction
            let vertical =
                self.gs.font.as_ref().is_some_and(|f| f.lock().unwrap_or_else(PoisonError::into_inner).vertical);
            let shift = (-e / 1000.0) * self.gs.font_size;
            let (tx, ty) = if vertical { (0.0, shift) } else { (shift * self.gs.th, 0.0) };
            self.tm = multiply(&[1.0, 0.0, 0.0, 1.0, tx, ty], &self.tm);
        }
        Ok(())
    }

    /// Draws and places the glyphs of one string.
    fn show_text(&mut self, o: Option<&PdfObj>) -> Result<(), EngineError> {
        let (Some(font), Some(bytes)) = (self.gs.font.clone(), o.and_then(PdfObj::as_string)) else { return Ok(()) };
        // The lock is never held across drawing: a Type 3 procedure may show text in the same font
        let (glyphs, vertical, ascent, descent, type3) = {
            let f = font.lock().unwrap_or_else(PoisonError::into_inner);
            let ascent = (f.ascent / 1000.0).clamp(0.5, 1.2);
            let descent = (f.descent / 1000.0).clamp(-0.5, 0.0);
            (f.decode(bytes), f.vertical, ascent, descent, f.type3.is_some())
        };
        for (index, glyph) in glyphs.iter().enumerate() {
            // A long string is as much work as many operators: cancel and the op budget are looked at inside it
            if index.is_multiple_of(CANCEL_STRIDE as usize) {
                self.check_cancel()?;
            }
            if self.budget.stopped || self.budget.ops <= 0 {
                self.stop();
                break;
            }
            // Text space to page space for this glyph
            let g = &self.gs;
            let text = multiply(&self.tm, &g.ctm);
            let trm = multiply(&[g.font_size * g.th, 0.0, 0.0, g.font_size, 0.0, g.rise], &text);
            // Vertical writing hangs the glyph from its vertical origin
            let gm = match glyph.vertical.filter(|_| vertical) {
                Some(v) => multiply(&[1.0, 0.0, 0.0, 1.0, -v.vx / 1000.0, -v.vy / 1000.0], &trm),
                None => trm,
            };
            // Hidden text is neither drawn nor placed, but still advances
            if self.hidden == 0 {
                let mode = self.gs.tmode;
                if type3 {
                    self.draw_type3(&font, glyph.code, trm)?;
                } else if mode != 3 {
                    self.draw_glyph(&font, glyph, gm, mode)?;
                }
                let w = if vertical { 0.0 } else { glyph.width / 1000.0 };
                let [ma, mb, mc, md, x, y] = gm;
                let size = js::hypot(mc, md);
                let (ux, uy) = if size > 1e-9 { (mc / size, md / size) } else { (0.0, -1.0) };
                if self.glyphs.len() < MAX_PLACED_GLYPHS {
                    let unicode = glyph.unicode.clone();
                    let (dx, dy) = (ma * w, mb * w);
                    self.glyphs.push(PlacedGlyph { unicode, x, y, dx, dy, ux, uy, size, ascent, descent });
                }
            }
            let g = &self.gs;
            // Advance by width, character spacing and, for a space, word spacing
            let word = if glyph.is_space { g.tw } else { 0.0 };
            let (tx, ty) = if vertical {
                (0.0, (glyph.vertical.map_or(-1000.0, |v| v.w1) / 1000.0) * g.font_size + g.tc + word)
            } else {
                (((glyph.width / 1000.0) * g.font_size + g.tc + word) * g.th, 0.0)
            };
            self.tm = multiply(&[1.0, 0.0, 0.0, 1.0, tx, ty], &self.tm);
        }
        Ok(())
    }

    /// Fills and strokes a glyph outline as the text rendering mode says, and collects it for a text clip.
    fn draw_glyph(&mut self, font: &Mutex<PdfFont>, glyph: &PdfGlyph, gm: Matrix, mode: u8) -> Result<(), EngineError> {
        let outline = font.lock().unwrap_or_else(PoisonError::into_inner).outline(glyph);
        // Spaces and missing glyphs have no outline
        let Some(outline) = outline.filter(|o| !o.is_empty()) else { return Ok(()) };
        let path = Arc::new(outline.transform(&gm));
        // Modes 0 to 3 are fill, stroke, both, none; 4 to 7 also clip
        let m = mode % 4;
        if m == 0 || m == 2 {
            self.fill_with(&path, false)?;
        }
        if m == 1 || m == 2 {
            self.stroke_with(&path)?;
        }
        if mode >= 4 {
            self.text_clip.append(&path);
        }
        Ok(())
    }

    /// Runs the glyph procedure of a Type 3 font.
    fn draw_type3(&mut self, font: &Mutex<PdfFont>, code: u32, trm: Matrix) -> Result<(), EngineError> {
        if self.form_depth > MAX_TYPE3_DEPTH {
            return Ok(());
        }
        let found = {
            let f = font.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(t3) = &f.type3 else { return Ok(()) };
            t3.proc(self.ctx.doc, code)?.map(|p| (p, t3.matrix, t3.resources.clone()))
        };
        let Some((proc, matrix, resources)) = found else { return Ok(()) };
        // The procedure runs like a form and may not change the caller's state
        let (saved, depth, ignore) = (self.gs.clone(), self.stack.len(), self.ignore_color);
        let path = std::mem::take(&mut self.path);
        self.gs.ctm = multiply(&matrix, &trm);
        self.form_depth = self.form_depth.saturating_add(1);
        // The font's resources, else the page's
        let resources = resources.or_else(|| self.resources.clone());
        let max_bytes = usize::try_from(self.budget.bytes).unwrap_or(0);
        let result = self.ctx.doc.bytes_up_to(&proc, max_bytes).and_then(|bytes| self.run(&bytes, resources));
        // Whatever the procedure left behind is undone
        self.form_depth = self.form_depth.saturating_sub(1);
        self.stack.resize_with(depth, || None);
        self.gs = saved;
        self.ignore_color = ignore;
        self.path = path;
        self.skipped(result, WarningCode::ObjectNotDrawn).map(|_| ())
    }

    /// The `Do` operator.
    fn do_x_object(&mut self, a: &[PdfObj]) -> Result<(), EngineError> {
        // Only streams are XObjects
        let PdfObj::Stream(x) = self.lookup("XObject", name_of(a, 0))? else { return Ok(()) };
        if self.is_hidden_oc(entry(&x.dict, "OC"))? {
            return Ok(());
        }
        // Images and forms; PostScript XObjects are ignored
        match self.ctx.doc.name(&x.dict, "Subtype")?.as_deref() {
            Some("Image") => self.draw_image(&x, false),
            Some("Form") => self.do_form(&x),
            _ => Ok(()),
        }
    }

    fn do_form(&mut self, form: &PdfStream) -> Result<(), EngineError> {
        // A form that draws itself ends here, and so does the page
        if self.form_depth >= MAX_FORM_DEPTH {
            self.stop();
            return Ok(());
        }
        // Its own matrix applies first, then the one in force
        let d = form.dict.clone();
        let own = self.matrix_of(&d)?;
        let bbox = self.numbers(&d, "BBox")?;
        let (saved, depth, base) = (self.gs.clone(), self.stack.len(), self.pattern_base);
        let (saved_resources, path) = (self.resources.clone(), std::mem::take(&mut self.path));
        let ctm = multiply(&own, &self.gs.ctm);
        self.gs.ctm = ctm;
        self.pattern_base = ctm;
        // The bounding box clips the form
        if let Some(&[x0, y0, x1, y1, ..]) = bbox.as_deref() {
            let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| apply_matrix(&ctm, x, y));
            let parent = self.gs.clip.take();
            self.gs.clip = Some(Arc::new(Clip { path: Arc::new(quad_path(corners)), even_odd: false, parent }));
        }
        self.form_depth = self.form_depth.saturating_add(1);
        // The content runs one level deeper
        let result = self.run_form(form);
        self.form_depth = self.form_depth.saturating_sub(1);
        self.stack.resize_with(depth, || None);
        self.gs = saved;
        self.path = path;
        self.pattern_base = base;
        self.resources = saved_resources;
        self.skipped(result, WarningCode::ObjectNotDrawn).map(|_| ())
    }

    /// The content of a form within the page's byte budget.
    fn run_form(&mut self, form: &PdfStream) -> Result<(), EngineError> {
        // What is left of the page's byte budget caps the stream
        let max_bytes = usize::try_from(self.budget.bytes).unwrap_or(0);
        let bytes = self.ctx.doc.bytes_up_to(form, max_bytes)?;
        self.budget.bytes = self.budget.bytes.saturating_sub(i64::try_from(bytes.len()).unwrap_or(i64::MAX));
        let resources = self.ctx.doc.dict(entry(&form.dict, "Resources"))?.or_else(|| self.resources.clone());
        self.run(&bytes, resources)
    }

    /// Records an image; its pixels are decoded when first painted.
    fn draw_image(&mut self, s: &PdfStream, inline: bool) -> Result<(), EngineError> {
        // The dictionary is read now, the pixels when painted
        let doc = self.ctx.doc;
        let reducible = self.ctx.reduced_jpeg && is_reducible_jpeg(doc, &s.dict)?;
        let width = doc.num(&s.dict, "Width")?.unwrap_or(0.0).trunc();
        let height = doc.num(&s.dict, "Height")?.unwrap_or(0.0).trunc();
        let interpolate = matches!(doc.resolve(entry(&s.dict, "Interpolate"))?, PdfObj::Bool(true));
        // A hidden image is not even listed
        if self.hidden > 0 {
            return Ok(());
        }
        let stencil = matches!(doc.resolve(entry(&s.dict, "ImageMask"))?, PdfObj::Bool(true));
        // Every allocation has its own address, which is the cache key
        let fresh = || Owner::from(Vec::new());
        let owner = if inline {
            fresh()
        } else {
            let key = (s.num, s.gen_num);
            self.ctx.owners.entry(key).or_insert_with(fresh).clone()
        };
        let id = self.ctx.images.len();
        let resources = self.resources.clone();
        self.ctx.images.push(ImageEntry { owner, inline, stream: s.clone(), resources, stencil });
        let image = ImageRef { width, height, reducible, data: ImageData::Deferred(id) };
        let (matrix, color) = (self.gs.ctm, self.gs.fill.rgb);
        self.push(false, OpKind::Image { image, matrix, color, interpolate });
        Ok(())
    }

    /// `BI … ID … EI`: an image inside the content stream.
    fn inline_image(&mut self, data: &[u8], lex: &mut Lexer) -> Result<(), EngineError> {
        let mut dict = PdfDict::default();
        // At most 64 keys and values before ID
        for _ in 0..64 {
            if lex.at_end() {
                break;
            }
            match lex.read_object(false)? {
                PdfObj::Keyword(k) if &*k == "ID" => break,
                PdfObj::Name(name) => {
                    let value = lex.read_object(false)?;
                    dict.insert(name.to_string(), value);
                }
                _ => {}
            }
        }
        let dict = expand_inline_dict(dict);
        // One white-space character separates ID from the data
        // The data starts after ID
        let at = lex.pos;
        let start = match (data.get(at), data.get(at.saturating_add(1))) {
            (Some(13), Some(10)) => at.saturating_add(2),
            (Some(10 | 13 | 32), _) => at.saturating_add(1),
            _ => at,
        };
        // The lexer resumes after the EI
        let end = self.inline_end(data, start, &dict)?;
        lex.pos = end.saturating_add(2).min(data.len());
        let raw = data.get(start..end.min(data.len())).unwrap_or_default().to_vec();
        self.draw_image(&PdfStream::new(dict, Bytes::from(raw), 0, 0), true)
    }

    /// Where the data of an inline image ends.
    fn inline_end(&self, data: &[u8], start: usize, dict: &PdfDict) -> Result<usize, EngineError> {
        let doc = self.ctx.doc;
        let w = doc.num(dict, "Width")?.unwrap_or(0.0).trunc();
        let h = doc.num(dict, "Height")?.unwrap_or(0.0).trunc();
        // Unfiltered data has a known length
        if !dict.contains_key("Filter") && w > 0.0 && h > 0.0 {
            let mask = matches!(doc.resolve(entry(dict, "ImageMask"))?, PdfObj::Bool(true));
            let (n, bpc) = if mask {
                (1.0, 1.0)
            } else {
                let cs = parse_color_space(doc, entry(dict, "ColorSpace"), self.resources.as_deref())?;
                let bpc = doc.num(dict, "BitsPerComponent")?.unwrap_or(8.0).trunc();
                (cs.map_or(1.0, |c| c.n as f64), bpc)
            };
            let length = ((w * n * bpc) / 8.0).ceil() * h;
            let after = start.saturating_add(length.max(0.0) as usize);
            // Found where the length says it is
            if let Some(ei) = index_of_bytes(data, b"EI", after, after.saturating_add(16)) {
                return Ok(ei);
            }
        }
        // Else the first EI between white space that is followed by text
        let byte = |i: usize| data.get(i).copied().unwrap_or(0);
        let mut from = start;
        for _ in 0..256 {
            let Some(ei) = index_of_bytes(data, b"EI", from, data.len()) else { break };
            // White space before EI is not part of the data
            let white_before = ei > 0 && is_white(byte(ei.saturating_sub(1)));
            let after = ei.saturating_add(2);
            if (ei == start || white_before) && (after >= data.len() || is_white(byte(after))) {
                let text = data.iter().skip(after).take(10).all(|&c| c <= 127 && (c >= 32 || is_white(c)));
                if text {
                    return Ok(if ei > start && white_before { ei.saturating_sub(1) } else { ei });
                }
            }
            from = after;
        }
        Ok(data.len())
    }

    /// `BDC`: an optional-content section may be hidden.
    fn begin_marked(&mut self, a: &[PdfObj]) -> Result<(), EngineError> {
        // Only /OC sections can hide
        let mut hide = false;
        if name_of(a, 0) == "OC" {
            // The group is given inline or by a name in the resources
            let property = a.get(1).cloned().unwrap_or(PdfObj::Null);
            let reference = match property.as_name() {
                Some(name) => {
                    let list = match &self.resources {
                        Some(r) => self.ctx.doc.dict(entry(r, "Properties"))?,
                        None => None,
                    };
                    list.and_then(|l| l.get(name).cloned()).unwrap_or(PdfObj::Null)
                }
                None => property,
            };
            hide = self.is_hidden_oc(&reference)?;
        }
        // Every section is recorded so its EMC matches
        self.marks.push(hide);
        if hide {
            self.hidden = self.hidden.saturating_add(1);
        }
        Ok(())
    }

    /// Whether an optional-content group or membership dictionary is off.
    fn is_hidden_oc(&self, o: &PdfObj) -> Result<bool, EngineError> {
        // A group is off when the default configuration says so
        let off = |x: &PdfObj| matches!(x, PdfObj::Ref(r) if self.ctx.hidden_ocgs.contains(&r.num));
        if off(o) {
            return Ok(true);
        }
        let Some(d) = self.ctx.doc.dict(o)? else { return Ok(false) };
        // Only membership dictionaries combine groups
        if self.ctx.doc.name(&d, "Type")?.as_deref() != Some("OCMD") {
            return Ok(false);
        }
        let raw = entry(&d, "OCGs");
        let resolved = self.ctx.doc.resolve(raw)?;
        let list: Vec<PdfObj> = match resolved.as_array() {
            Some(a) => a.to_vec(),
            None if raw.is_null() => Vec::new(),
            None => vec![raw.clone()],
        };
        // A membership of no group is visible
        if list.is_empty() {
            return Ok(false);
        }
        let (any_off, all_off) = (list.iter().any(off), list.iter().all(off));
        // The visibility policy, AnyOn by default
        Ok(match self.ctx.doc.name(&d, "P")?.as_deref() {
            Some("AllOn") => any_off,
            Some("AnyOff") => !any_off,
            Some("AllOff") => !all_off,
            _ => all_off,
        })
    }
}
