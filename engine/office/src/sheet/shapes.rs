//! Shapes of a worksheet drawing (`$SRC` `sheet/shapes.ts`): text boxes, arrows, callouts, connectors, groups and
//! transformed pictures. They are read into plain specs with the sheet, and become drawing primitives when the
//! objects are asked for.

use std::sync::Arc;

use vd_contracts::{DrawCrop, DrawFont, DrawItem, DrawXform, Drawing, TextAnchor};
use vd_doc_rules::find::is_js_space;
use vd_engine_base::fonts::db::heuristic_advance;
use vd_engine_base::js;
use vd_engine_base::package::xml::{XNode, attr, kid, kids, num_attr, path, text_of};

use super::geometry::{Adjusts, Point, Rect, connector_geo, preset_parts};
use super::metafile_draw::{is_metafile_mime, metafile_primitives};
use crate::drawing::{LineSpec, Theme, color_of, line_of};
use crate::drawing::{Placement, coord as n, ellipse_path, is_ellipse, is_line, is_round, poly_path, polygon};

/// Most shapes read from one sheet: a hostile drawing could hold millions.
pub const MAX_SHAPES_PER_SHEET: usize = 2000;
/// Deepest nesting of groups that is followed.
const MAX_GROUP_DEPTH: u32 = 8;
/// Most text kept per shape, in UTF-16 units: no further run is read once it is reached.
const MAX_SHAPE_TEXT: usize = 20_000;
pub const EMU_PER_PX: f64 = 9525.0;
const PX_PER_PT: f64 = 96.0 / 72.0;
/// Margin around a shape's drawing, so that strokes and arrowheads on its edge are not cut off.
pub const SHAPE_PAD: f64 = 4.0;
/// Excel's text size, 11 pt, where a run gives none.
const DEFAULT_TEXT_PX: f64 = 11.0 * PX_PER_PT;
/// Line height as a multiple of the font size.
const LINE_HEIGHT: f64 = 1.2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShapeRun {
    pub text: String,
    pub font: DrawFont,
    pub color: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShapePara {
    pub align: Align,
    pub runs: Vec<ShapeRun>,
    /// Height of a line without text.
    pub size: f64,
    /// Before which runs a line break stands, in order.
    pub breaks: Vec<usize>,
}

/// The text of a shape and how it is placed.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeText {
    pub paras: Vec<ShapePara>,
    pub anchor: Align,
    pub wrap: bool,
    /// Text past the bottom edge is cut off.
    pub clip: bool,
    /// Left, top, right and bottom.
    pub insets: [f64; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShapePicture {
    pub mime: &'static str,
    pub bytes: Arc<[u8]>,
    pub crop: DrawCrop,
}

/// A shape as read, still independent of the size of its anchor in pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeSpec {
    pub preset: String,
    /// Fractions of the anchor.
    pub frame: Rect,
    /// Its own size in EMU, for a turn that is no multiple of 90°.
    pub size: Option<Point>,
    pub rot: f64,
    pub flip_h: bool,
    pub flip_v: bool,
    pub adjusts: Adjusts,
    pub picture: Option<ShapePicture>,
    pub fill: Option<String>,
    pub stroke: Option<String>,
    pub stroke_width: f64,
    pub dash: bool,
    pub head: bool,
    pub tail: bool,
    /// Connectors and lines run from corner to corner.
    pub line: bool,
    pub text: Option<ShapeText>,
}

/// The theme of a workbook as the drawing code wants it.
#[must_use]
pub fn theme_from_colors(colors: &[String]) -> Theme {
    // The slots in the order the workbook's theme lists them; the names, fonts and aliases are Office's
    let slots = [
        "dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink",
        "folHlink",
    ];
    // A slot that is missing is black
    let mut theme = Theme::parse(None, None);
    for (i, slot) in slots.into_iter().enumerate() {
        let color = colors.get(i).cloned().unwrap_or_else(|| "#000000".to_owned());
        theme.colors.insert(slot.to_owned(), color);
    }
    theme
}

/// A transform: turn in degrees, flips, position and size. Everything is optional in the file.
struct Xfrm {
    rot: f64,
    flip_h: bool,
    flip_v: bool,
    off: Option<Point>,
    ext: Option<Point>,
}

fn point_of(node: Option<&XNode>, x: &str, y: &str) -> Point {
    [num_attr(node, x).unwrap_or(0.0), num_attr(node, y).unwrap_or(0.0)]
}

fn xfrm(node: Option<&XNode>) -> Xfrm {
    // A child that is missing stays missing, so that callers can tell
    let part = |name, x, y| kid(node, name).map(|p| point_of(Some(p), x, y));
    Xfrm {
        // In 60000ths of a degree
        rot: num_attr(node, "rot").unwrap_or(0.0) / 60_000.0,
        flip_h: attr(node, "flipH") == Some("1"),
        flip_v: attr(node, "flipV") == Some("1"),
        off: part("off", "x", "y"),
        ext: part("ext", "cx", "cy"),
    }
}

/// The space a group gives its children: offset and size.
#[derive(Clone, Copy)]
struct Space {
    off: Point,
    ext: Point,
}

/// A shape's box within its parent.
fn child_frame(at: &Xfrm, frame: Rect, space: Option<Space>) -> Rect {
    // Without a group the shape fills its anchor, which already says where it is
    let (Some(space), Some([x, y]), Some([w, h])) = (space, at.off, at.ext) else { return frame };
    // A space without a size would divide by zero
    let [sx, sy] = space.ext.map(|v| if v == 0.0 { 1.0 } else { v });
    Rect {
        x: frame.x + frame.w * ((x - space.off[0]) / sx),
        y: frame.y + frame.h * ((y - space.off[1]) / sy),
        w: frame.w * (w / sx),
        h: frame.h * (h / sy),
    }
}

/// A text size in hundredths of a point as px; none or 0 is the default.
fn text_px(node: Option<&XNode>) -> f64 {
    num_attr(node, "sz").filter(|s| *s != 0.0).map_or(DEFAULT_TEXT_PX, |s| s / 100.0 * PX_PER_PT)
}

/// One run or field.
fn read_run(node: &XNode, text: String, theme: &Theme, color: &str) -> ShapeRun {
    let props = kid(Some(node), "rPr");
    // "+mn-lt" and the like name theme fonts; those and missing ones are the workbook's default
    let face = attr(kid(props, "latin"), "typeface").filter(|f| !f.is_empty() && !f.starts_with('+'));
    let on = |name| attr(props, name) == Some("1");
    ShapeRun {
        text,
        font: DrawFont {
            family: face.unwrap_or(&theme.minor).to_owned(),
            size: text_px(props),
            bold: on("b"),
            italic: on("i"),
        },
        // Without a colour of its own the run has the one of the shape
        color: color_of(kid(props, "solidFill"), theme, None).unwrap_or_else(|| color.to_owned()),
    }
}

fn read_text(body: &XNode, theme: &Theme, color: &str) -> ShapeText {
    let props = kid(Some(body), "bodyPr");
    // 0.1 inch at the sides and 0.05 above and below
    let inset = |name, default: f64| num_attr(props, name).unwrap_or(default) / EMU_PER_PX;
    let mut kept = 0_usize;
    let mut paras = Vec::new();
    for p in kids(Some(body), Some("p")) {
        // A paragraph is a list of runs with the places of its line breaks
        let (mut runs, mut breaks) = (Vec::new(), Vec::new());
        for node in p.elements() {
            match node.name.as_str() {
                "br" => breaks.push(runs.len()),
                // Fields (dates, page numbers) carry their text like runs
                "r" | "fld" if kept < MAX_SHAPE_TEXT => {
                    let text = text_of(kid(Some(node), "t"));
                    if !text.is_empty() {
                        kept = kept.saturating_add(js::utf16_len(&text));
                        runs.push(read_run(node, text, theme, color));
                    }
                }
                _ => {}
            }
        }
        // Justified text is set like text on the left
        let align = match attr(kid(Some(p), "pPr"), "algn") {
            Some("ctr") => Align::Center,
            Some("r") => Align::End,
            _ => Align::Start,
        };
        paras.push(ShapePara { align, runs, breaks, size: text_px(kid(Some(p), "endParaRPr")) });
    }
    // The text sits at the top, in the middle or at the bottom
    let anchor = match attr(props, "anchor") {
        Some("ctr") => Align::Center,
        Some("b") => Align::End,
        _ => Align::Start,
    };
    ShapeText {
        paras,
        anchor,
        wrap: attr(props, "wrap") != Some("none"),
        clip: attr(props, "vertOverflow") == Some("clip"),
        insets: [inset("lIns", 91_440.0), inset("tIns", 45_720.0), inset("rIns", 91_440.0), inset("bIns", 45_720.0)],
    }
}

/// The number of a guide formula "val 25000".
fn guide_value(formula: &str) -> Option<f64> {
    // "val", white space and a whole number, wherever they stand
    formula.match_indices("val").find_map(|(at, word)| {
        let rest = formula.get(at.saturating_add(word.len())..)?;
        let number = rest.trim_start_matches(is_js_space);
        let digits = number.strip_prefix('-').unwrap_or(number);
        let count = digits.bytes().take_while(u8::is_ascii_digit).count();
        // At least one space and one digit
        let length = number.len().saturating_sub(digits.len()).saturating_add(count);
        (number.len() < rest.len() && count > 0).then(|| js::to_number(number.get(..length).unwrap_or("")))
    })
}

fn adjusts_of(sp_pr: Option<&XNode>) -> Adjusts {
    let guides = kids(path(sp_pr, &["prstGeom", "avLst"]), Some("gd"));
    // A guide without a name or a plain value is left out
    let read = |gd: &XNode| {
        let name = gd.attr("name").filter(|n| !n.is_empty())?;
        Some((name.to_owned(), guide_value(gd.attr("fmla")?)?))
    };
    guides.into_iter().filter_map(read).collect()
}

/// Elbow and curved connectors by name: "bentConnector3".
fn is_connector(preset: &str) -> bool {
    let digit = preset.strip_prefix("bentConnector").or_else(|| preset.strip_prefix("curvedConnector"));
    digit.is_some_and(|d| d.len() == 1 && d.bytes().all(|b| b.is_ascii_digit()))
}

/// The fill: the first fill element decides, else the style's reference where it is used.
fn fill_of(sp_pr: Option<&XNode>, style: Option<&XNode>, theme: &Theme) -> Option<String> {
    // Whichever of these comes first
    let names = ["noFill", "solidFill", "gradFill", "pattFill", "blipFill"];
    let Some(element) = kids(sp_pr, None).into_iter().find(|k| names.contains(&k.name.as_str())) else {
        let reference = kid(style, "fillRef").filter(|r| num_attr(Some(r), "idx").unwrap_or(0.0) > 0.0);
        return color_of(reference, theme, None);
    };
    // Gradients and patterns are one flat colour; a picture fill draws none
    match element.name.as_str() {
        "solidFill" => color_of(Some(element), theme, None),
        "gradFill" => color_of(kids(kid(Some(element), "gsLst"), Some("gs")).first().copied(), theme, None),
        "pattFill" => color_of(kid(Some(element), "fgClr"), theme, None),
        _ => None,
    }
}

/// Width in px and dash of an outline; 1 pt and solid without one, no width when it is switched off.
fn stroke_of(line: Option<&LineSpec>) -> (f64, bool) {
    line.map_or((PX_PER_PT, false), |l| (l.width * PX_PER_PT, l.dash))
}

fn is_hidden(node: &XNode, props: &str) -> bool {
    attr(path(Some(node), &[props, "cNvPr"]), "hidden") == Some("1")
}

/// One `sp` or `cxnSp`; `None` when it is hidden.
fn read_shape(sp: &XNode, at: &Xfrm, frame: Rect, theme: &Theme) -> Option<ShapeSpec> {
    let properties = if path(Some(sp), &["nvSpPr", "cNvPr"]).is_some() { "nvSpPr" } else { "nvCxnSpPr" };
    if is_hidden(sp, properties) {
        return None;
    }
    // A free form is known by its geometry, anything unnamed is a rectangle
    let sp_pr = kid(Some(sp), "spPr");
    let free = if kid(sp_pr, "custGeom").is_some() { "custGeom" } else { "rect" };
    let preset = attr(kid(sp_pr, "prstGeom"), "prst").unwrap_or(free).to_owned();
    // The style gives the colours the shape does not state itself
    let style = kid(Some(sp), "style");
    let reference = |name| color_of(kid(style, name), theme, None);
    let line_color = reference("lnRef");
    let line = line_of(sp_pr, theme, line_color.as_deref());
    // A line may be off, stated here, or come from the style
    let stroke = match &line {
        Some(line) if line.none => None,
        Some(line) => line.color.clone().or(line_color),
        // Without an outline of its own, the style's where it is used
        None => line_color.filter(|_| num_attr(kid(style, "lnRef"), "idx").unwrap_or(0.0) > 0.0),
    };
    let (stroke_width, dash) = stroke_of(line.as_ref());
    // Text without a colour is black
    let text_color = reference("fontRef").unwrap_or_else(|| "#000000".to_owned());
    Some(ShapeSpec {
        frame,
        size: at.ext,
        rot: at.rot,
        flip_h: at.flip_h,
        flip_v: at.flip_v,
        adjusts: adjusts_of(sp_pr),
        picture: None,
        fill: fill_of(sp_pr, style, theme),
        stroke,
        stroke_width,
        dash,
        head: line.as_ref().is_some_and(|l| l.head.is_some()),
        tail: line.as_ref().is_some_and(|l| l.tail.is_some()),
        line: sp.name == "cxnSp" || is_line(&preset) || is_connector(&preset),
        text: kid(Some(sp), "txBody").map(|body| read_text(body, theme, &text_color)),
        preset,
    })
}

/// Whether a picture is turned, flipped or cropped. Plain ones take the shorter way.
#[must_use]
pub fn picture_needs_drawing(pic: &XNode) -> bool {
    let at = xfrm(path(Some(pic), &["spPr", "xfrm"]));
    let crop = crop_of(pic);
    at.rot != 0.0 || at.flip_h || at.flip_v || crop != DrawCrop::default()
}

/// The crop, in 100000ths of the width and height in the file.
fn crop_of(pic: &XNode) -> DrawCrop {
    let source = path(Some(pic), &["blipFill", "srcRect"]);
    let edge = |name| num_attr(source, name).unwrap_or(0.0) / 100_000.0;
    DrawCrop { l: edge("l"), t: edge("t"), r: edge("r"), b: edge("b") }
}

/// The relationship of a picture's image.
#[must_use]
pub fn picture_relation(pic: &XNode) -> Option<&str> {
    attr(path(Some(pic), &["blipFill", "blip"]), "embed")
}

/// Loads an image part by its relationship; `None` when it is missing, external or no image.
pub type LoadPicture<'a> = dyn FnMut(&str) -> Option<(&'static str, Arc<[u8]>)> + 'a;

/// One `pic`; `None` when it is hidden or its image cannot be loaded.
fn read_picture(pic: &XNode, at: &Xfrm, frame: Rect, theme: &Theme, load: &mut LoadPicture<'_>) -> Option<ShapeSpec> {
    if is_hidden(pic, "nvPicPr") {
        return None;
    }
    // The bytes stay encoded
    let (mime, bytes) = load(picture_relation(pic)?)?;
    // It has an outline only when the file states one
    let line = line_of(kid(Some(pic), "spPr"), theme, None);
    let (stroke_width, dash) = stroke_of(line.as_ref());
    // Drawn like a rectangle without fill or text
    Some(ShapeSpec {
        preset: "rect".to_owned(),
        frame,
        size: at.ext,
        rot: at.rot,
        flip_h: at.flip_h,
        flip_v: at.flip_v,
        adjusts: Adjusts::new(),
        picture: Some(ShapePicture { mime, bytes, crop: crop_of(pic) }),
        fill: None,
        stroke: line.and_then(|l| l.color),
        stroke_width,
        dash,
        head: false,
        tail: false,
        line: false,
        text: None,
    })
}

/// Every shape in one anchor, groups flattened, until `budget` is used up.
pub fn read_shapes(anchor: &XNode, theme: &Theme, budget: &mut usize, load: &mut LoadPicture<'_>) -> Vec<ShapeSpec> {
    let mut out = Vec::new();
    // Depth first with a stack of its own; pushed in reverse, so that shapes come off in drawing order
    let whole = Rect { x: 0.0, y: 0.0, w: 1.0, h: 1.0 };
    let children = |node| kids(Some(node), None).into_iter().rev();
    let mut stack: Vec<_> = children(anchor).map(|node| (node, whole, None, 0_u32)).collect();
    while let Some((node, frame, space, depth)) = stack.pop() {
        if *budget == 0 {
            break;
        }
        // Where the node says it is
        let of = |name| xfrm(path(Some(node), &[name, "xfrm"]));
        // Anything else in an anchor draws nothing
        let shape = match node.name.as_str() {
            "sp" | "cxnSp" => {
                let at = of("spPr");
                read_shape(node, &at, child_frame(&at, frame, space), theme)
            }
            "pic" => {
                let at = of("spPr");
                read_picture(node, &at, child_frame(&at, frame, space), theme, load)
            }
            // A group maps its children's space onto its own box
            "grpSp" if depth < MAX_GROUP_DEPTH => {
                let own = child_frame(&of("grpSpPr"), frame, space);
                let group = path(Some(node), &["grpSpPr", "xfrm"]);
                let (off, ext) = (kid(group, "chOff"), kid(group, "chExt"));
                let inner = Space { off: point_of(off, "x", "y"), ext: point_of(ext, "cx", "cy") };
                stack.extend(children(node).map(|c| (c, own, Some(inner), depth.saturating_add(1))));
                None
            }
            _ => None,
        };
        // Only what is drawn counts
        if let Some(shape) = shape {
            out.push(shape);
            *budget = budget.saturating_sub(1);
        }
    }
    out
}

/// A filled triangle at the end of a line that comes from `from`.
fn arrow_head([x0, y0]: Point, [x1, y1]: Point, width: f64) -> String {
    let length = js::hypot(x1 - x0, y1 - y0);
    let length = if length == 0.0 || length.is_nan() { 1.0 } else { length };
    // The direction of the line, for the two corners at its back
    let (ux, uy) = ((x1 - x0) / length, (y1 - y0) / length);
    // Three times the line's width, at least 5 px
    let s = (width * 3.0).max(5.0);
    let (bx, by) = (x1 - ux * s, y1 - uy * s);
    let half = s * 0.5;
    let (left, right) = ([bx - uy * half, by + ux * half], [bx + uy * half, by - ux * half]);
    format!("M{} {} L{} {} L{} {} Z", n(x1), n(y1), n(left[0]), n(left[1]), n(right[0]), n(right[1]))
}

/// A piece of a line, all of one run.
struct Segment<'a> {
    run: &'a ShapeRun,
    text: String,
    width: f64,
}

#[derive(Default)]
struct Line<'a> {
    segments: Vec<Segment<'a>>,
    width: f64,
    size: f64,
}

/// Characters a line may break at anywhere: CJK punctuation, kana, ideographs and full-width forms.
fn is_cjk(c: char) -> bool {
    matches!(u32::from(c), 0x3000..=0x30ff | 0x3400..=0x9fff | 0xff00..=0xffef)
}

/// Splits text into what a line break may not divide: a CJK character, a word, or a run of white space.
fn tokens(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut start, mut before) = (0_usize, None);
    // A token ends where the kind changes
    for (at, c) in text.char_indices() {
        // The kind of token; a CJK character never continues one
        let kind = (is_cjk(c), is_js_space(c));
        if before.is_some_and(|b| b != kind || is_cjk(c)) {
            out.extend(text.get(start..at));
            start = at;
        }
        before = Some(kind);
    }
    out.extend(text.get(start..).filter(|t| !t.is_empty()));
    out
}

/// The width of a text without its font, as `$SRC` estimates it.
fn width_of(text: &str, font: &DrawFont) -> f64 {
    text.chars().fold(0.0, |w, c| w + heuristic_advance(c)) * font.size
}

/// The lines of a paragraph, at most `avail` px wide when it wraps.
fn layout(p: &ShapePara, avail: f64, wrap: bool) -> Vec<Line<'_>> {
    let mut lines = Vec::new();
    let mut line = Line::default();
    let mut breaks = p.breaks.iter().peekable();
    for (i, run) in p.runs.iter().enumerate() {
        // The breaks before this run come first
        while breaks.next_if(|b| **b == i).is_some() {
            lines.push(std::mem::take(&mut line));
        }
        for token in tokens(&run.text) {
            let space = token.starts_with(is_js_space);
            let text = if space { " " } else { token };
            let width = width_of(text, &run.font);
            // No line stays empty, and none starts with the space it broke at
            if wrap && line.width + width > avail && !line.segments.is_empty() {
                lines.push(std::mem::take(&mut line));
                if space {
                    continue;
                }
            }
            // Pieces of one run are one item
            match line.segments.last_mut() {
                Some(last) if std::ptr::eq(last.run, run) => {
                    last.text.push_str(text);
                    last.width += width;
                }
                _ => line.segments.push(Segment { run, text: text.to_owned(), width }),
            }
            line.width += width;
            line.size = line.size.max(run.font.size);
        }
    }
    // Each break after the last run is one more line
    lines.extend(breaks.map(|_| std::mem::take(&mut line)));
    lines.push(line);
    // A line without text is as high as the paragraph says
    for line in lines.iter_mut().filter(|l| l.size == 0.0) {
        line.size = p.size;
    }
    lines
}

/// The text of a shape within a rectangle.
fn text_items(text: &ShapeText, r: Rect) -> Vec<DrawItem> {
    let [left, above, right, below] = text.insets;
    // Never narrower than a few pixels
    let avail = (r.w - left - right).max(4.0);
    let lines: Vec<_> =
        text.paras.iter().flat_map(|p| layout(p, avail, text.wrap).into_iter().map(|l| (l, p.align))).collect();
    let total = lines.iter().fold(0.0, |sum, (l, _)| sum + l.size * LINE_HEIGHT);
    let mut top = match text.anchor {
        Align::Start => above,
        Align::Center => above + (r.h - above - below - total) / 2.0,
        Align::End => r.h - below - total,
    };
    // Line by line from the top
    let mut items = Vec::new();
    for (line, align) in lines {
        let height = line.size * LINE_HEIGHT;
        // Clipped text loses the lines that start below the edge
        if !(text.clip && top >= r.h) {
            let mut x = r.x
                + left
                + match align {
                    Align::Start => 0.0,
                    Align::Center => (avail - line.width) / 2.0,
                    Align::End => avail - line.width,
                };
            // The baseline is at four fifths of the line height
            for Segment { run, text, width } in line.segments {
                // White space only moves on
                if !text.trim_matches(is_js_space).is_empty() {
                    items.push(DrawItem::Text {
                        x,
                        y: r.y + top + height * 0.8,
                        text,
                        font: run.font.clone(),
                        color: run.color.clone(),
                        width,
                        anchor: TextAnchor::Start,
                    });
                }
                x += width;
            }
        }
        top += height;
    }
    items
}

/// How the parts of one shape are drawn: its outline, dash and transform.
struct Pen<'a> {
    shape: &'a ShapeSpec,
    xf: Option<DrawXform>,
}

impl Pen<'_> {
    /// A path with the shape's fill or outline; nothing when it would have neither.
    fn path(&self, d: String, fill: bool, stroke: bool) -> Option<DrawItem> {
        // What the part does not want is left out
        let fill = self.shape.fill.clone().filter(|_| fill);
        let stroke = self.shape.stroke.clone().filter(|_| stroke);
        // An outline brings its width and dash
        let (stroke_width, dash) =
            (stroke.is_some().then_some(self.shape.stroke_width), stroke.is_some() && self.shape.dash);
        (fill.is_some() || stroke.is_some()).then_some(DrawItem::Path {
            d,
            fill,
            stroke,
            stroke_width,
            dash,
            xf: self.xf,
        })
    }

    /// The box itself.
    fn rect(&self, r: Rect, fill: bool, radius: Option<f64>) -> DrawItem {
        // A picture has only the outline of its box
        let s = self.shape;
        DrawItem::Rect {
            x: r.x,
            y: r.y,
            w: r.w,
            h: r.h,
            fill: s.fill.clone().filter(|_| fill),
            stroke: s.stroke.clone(),
            // Width and dash belong to the outline
            stroke_width: s.stroke.is_some().then_some(s.stroke_width),
            radius,
            dash: s.stroke.is_some() && s.dash,
            xf: self.xf,
        }
    }

    /// A line or connector with its arrowheads. `vis` is its box as seen, `inner` before it is turned.
    fn line(&self, vis: Rect, inner: Rect) -> Vec<DrawItem> {
        let s = self.shape;
        // A line without a colour is black
        let color = s.stroke.clone().unwrap_or_else(|| "#000000".to_owned());
        // From the top left corner to the bottom right one
        let (first, last) = ([inner.x, inner.y], [inner.x + inner.w, inner.y + inner.h]);
        let stroke = |d| DrawItem::Path {
            d,
            fill: None,
            stroke: Some(color.clone()),
            stroke_width: Some(s.stroke_width),
            dash: s.dash,
            xf: self.xf,
        };
        // The arrowheads follow the ends of a connector, or the diagonal
        let (body, start, end) = if let Some(geo) = connector_geo(&s.preset, inner, &s.adjusts) {
            (stroke(geo.d), geo.start, geo.end)
        } else if self.xf.is_some() {
            let number = js::number_to_string;
            let [[x1, y1], [x2, y2]] = [first, last].map(|p| p.map(number));
            (stroke(format!("M{x1} {y1} L{x2} {y2}")), [first, last], [first, last])
        } else {
            let (x2, y2) = (vis.x + vis.w, vis.y + vis.h);
            let (color, width) = (color.clone(), s.stroke_width);
            (DrawItem::Line { x1: vis.x, y1: vis.y, x2, y2, color, width, dash: s.dash }, [first, last], [first, last])
        };
        // The triangle takes the colour of the line
        let head = |from, to| DrawItem::Path {
            d: arrow_head(from, to, s.stroke_width),
            fill: Some(color.clone()),
            stroke: None,
            stroke_width: None,
            dash: false,
            xf: self.xf,
        };
        // `tailEnd` is at the end of the line and `headEnd` at its start
        let mut items = vec![body];
        items.extend(s.tail.then(|| head(end[0], end[1])));
        items.extend(s.head.then(|| head(start[1], start[0])));
        items
    }

    /// The outline of a preset shape.
    fn body(&self, r: Rect) -> Vec<DrawItem> {
        let s = self.shape;
        if s.fill.is_none() && s.stroke.is_none() {
            return Vec::new();
        }
        if let Some(parts) = preset_parts(&s.preset, r, &s.adjusts) {
            return parts.into_iter().filter_map(|p| self.path(p.d, p.fill, p.stroke)).collect();
        }
        let whole = |d| self.path(d, true, true).into_iter().collect();
        // Ellipses, then polygons with fixed corners
        if is_ellipse(&s.preset) {
            return whole(ellipse_path(r.x, r.y, r.w, r.h));
        }
        if let Some(points) = polygon(&s.preset) {
            // Turned by the transform, not here
            return whole(poly_path(points, &Placement { x: r.x, y: r.y, w: r.w, h: r.h, ..Placement::default() }));
        }
        // Unknown presets and free forms show their box
        let share = match s.preset.as_str() {
            "flowChartTerminator" => 0.5,
            _ => (s.adjusts.get("adj").copied().unwrap_or(16_667.0) / 100_000.0).min(0.5),
        };
        let radius = is_round(&s.preset).then(|| r.w.min(r.h) * share).filter(|r| *r != 0.0);
        vec![self.rect(r, true, radius)]
    }
}

/// The primitives of one shape in an anchor of `w` × `h` px.
fn shape_items(s: &ShapeSpec, w: f64, h: f64) -> Vec<DrawItem> {
    // As seen, moved by the margin
    let vis = Rect { x: SHAPE_PAD + s.frame.x * w, y: SHAPE_PAD + s.frame.y * h, w: s.frame.w * w, h: s.frame.h * h };
    let (cx, cy) = (vis.x + vis.w / 2.0, vis.y + vis.h / 2.0);
    let around = |w: f64, h: f64| Rect { x: cx - w / 2.0, y: cy - h / 2.0, w, h };
    // The anchor holds the turned outline: a quarter turn swaps its sides, any other takes the shape's own size
    let quarter = s.rot % 90.0 == 0.0 && js::round(s.rot / 90.0) % 2.0 != 0.0;
    let inner = match s.size {
        _ if quarter => around(vis.h, vis.w),
        Some([ew, eh]) if s.rot != 0.0 => around(vis.w.min(ew / EMU_PER_PX), vis.h.min(eh / EMU_PER_PX)),
        _ => vis,
    };
    let turned = s.rot != 0.0 || s.flip_h || s.flip_v;
    let xf = turned.then_some(DrawXform { rot: s.rot, cx, cy, flip_h: s.flip_h, flip_v: s.flip_v });
    let pen = Pen { shape: s, xf };
    if let Some(picture) = &s.picture {
        // A metafile is drawn as vectors, without its turn and crop
        if is_metafile_mime(picture.mime) {
            return metafile_primitives(&picture.bytes, inner).unwrap_or_default();
        }
        let Rect { x, y, w, h } = inner;
        let (mime, bytes) = (picture.mime.to_owned(), picture.bytes.clone());
        let mut items = vec![DrawItem::Image { x, y, w, h, mime, bytes, crop: Some(picture.crop), xf }];
        items.extend(s.stroke.is_some().then(|| pen.rect(inner, false, None)));
        return items;
    }
    if s.line {
        return pen.line(vis, inner);
    }
    let mut items = pen.body(inner);
    // Text stays upright, in the box as seen
    items.extend(s.text.iter().flat_map(|text| text_items(text, vis)));
    items
}

/// The shapes of one anchor as a drawing, with the margin on every side.
#[must_use]
pub fn shapes_drawing(shapes: &[ShapeSpec], w: f64, h: f64) -> Drawing {
    let pad = SHAPE_PAD * 2.0;
    Drawing { width: w + pad, height: h + pad, items: shapes.iter().flat_map(|s| shape_items(s, w, h)).collect() }
}
