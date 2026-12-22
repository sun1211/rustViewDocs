//! Word VML drawings (`w:pict`, `w:object`): pictures, text boxes, rectangles, ovals, lines, paths, groups,
//! horizontal rules, OLE previews and the text watermark (`$SRC` `word/vml.ts`).

use std::collections::HashMap;
use std::sync::Arc;

use vd_contracts::{EngineError, WarningCode};
use vd_engine_base::color::hex6;
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::image::{MetaPicture, metafile_items, parse_metafile};
use vd_engine_base::js;
use vd_engine_base::package::opc::mime_for_part;
use vd_engine_base::package::xml::{XNode, attr, kid};
use vd_engine_base::scene::{
    BoxPt, Crop, Gradient, GradientStop, ImageItem, ItemKind, LineItem, Paint, PathItem, RectItem, SceneItem,
};

use super::shapes::turned;
use super::vml_path::{parse_float, vml_path};
use super::{MAX_IMAGE_BYTES, Reader};
use crate::drawing::ellipse_path;
use crate::word::layout::{TextBody, VAnchor, layout_text_box, moved};
use crate::word::model::{
    AlignH, AlignV, Block, DrawAt, FloatPos, Inline, RelH, RelV, VectorObject, VectorResult, Watermark, Wrap,
};

/// Most shapes read from one `w:pict`, group members included.
const MAX_VML_SHAPES: u32 = 500;
/// Deepest nesting of `v:group` followed.
const MAX_GROUP_DEPTH: u32 = 8;
/// Largest length accepted, in points.
const MAX_LEN: f64 = 4000.0;
/// The elements that draw.
const SHAPES: [&str; 7] = ["shape", "rect", "roundrect", "oval", "line", "group", "image"];

/// CSS-like declarations of a VML style attribute, keys lower-cased.
struct Style(HashMap<String, String>);

impl Style {
    fn of(node: Option<&XNode>) -> Self {
        // "a:b;c:d": the key ends at the first colon; values keep their case (font names)
        let declarations = attr(node, "style").unwrap_or("").split(';').take(200);
        let one = |d: &str| d.split_once(':').map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_owned()));
        Self(declarations.filter_map(one).filter(|(k, _)| !k.is_empty()).collect())
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(String::as_str)
    }

    /// The value lower-cased, or `or`.
    fn lower(&self, key: &str, or: &str) -> String {
        self.get(key).unwrap_or(or).to_lowercase()
    }
}

/// A number and its unit, as `^(-?[\d.]+)\s*(unit)?$`.
fn number_and_unit(value: &str) -> Option<(f64, String)> {
    // Digits, then letters
    let text = value.trim();
    let split = text.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'));
    let (number, unit) = text.split_at(split.unwrap_or(text.len()));
    let n = number.parse::<f64>().ok().filter(|n| n.is_finite())?;
    Some((n, unit.trim_start().to_lowercase()))
}

/// Points per unit; a bare number in a shape's style is points.
fn unit_factor(unit: &str) -> Option<f64> {
    // CSS units to points
    Some(match unit {
        "" | "pt" => 1.0,
        "in" => 72.0,
        "cm" => 72.0 / 2.54,
        // Any other unit makes the length unusable
        "mm" => 72.0 / 25.4,
        "px" => 0.75,
        "pc" => 12.0,
        "emu" => 1.0 / 12_700.0,
        _ => return None,
    })
}

/// A VML length in points; negative allowed, bounded.
fn length(value: Option<&str>) -> Option<f64> {
    let (n, unit) = number_and_unit(value?)?;
    Some((n * unit_factor(&unit)?).clamp(-MAX_LEN, MAX_LEN))
}

/// A plain number in a group's coordinates, bounded.
fn coord(value: Option<&str>) -> Option<f64> {
    parse_float(value?).map(|n| n.clamp(-1e7, 1e7))
}

/// A VML fraction: "0.5", ".5", "50%" or "32768f" (65536ths).
fn fraction(value: Option<&str>) -> Option<f64> {
    // 65536ths, percentages or a decimal
    let t = value?.trim();
    let n = if let Some(f) = t.strip_suffix('f') {
        js::to_number(f) / 65_536.0
    } else if let Some(p) = t.strip_suffix('%') {
        // An empty string is not zero
        js::to_number(p) / 100.0
    } else {
        js::to_number(t)
    };
    Some(n).filter(|n| n.is_finite() && !t.is_empty())
}

/// Named colours VML documents use.
fn named_color(name: &str) -> Option<&'static str> {
    // The sixteen basic colours
    Some(match name {
        "black" | "windowtext" => "#000000",
        "white" | "window" => "#ffffff",
        "red" => "#ff0000",
        "green" => "#008000",
        // and the two window colours
        "blue" => "#0000ff",
        "yellow" => "#ffff00",
        "gray" | "grey" => "#808080",
        "silver" => "#c0c0c0",
        "maroon" => "#800000",
        "navy" => "#000080",
        // Other names are not colours
        "olive" => "#808000",
        "purple" => "#800080",
        "teal" => "#008080",
        "lime" => "#00ff00",
        "aqua" => "#00ffff",
        "fuchsia" => "#ff00ff",
        _ => return None,
    })
}

/// A VML colour ("#4f81bd [3204]", "#f00", "red") as #rrggbb.
fn color(value: Option<&str>) -> Option<String> {
    // The first word is the colour; a bracketed scheme number may follow
    let t = value?.split_whitespace().next()?.to_lowercase();
    // Short hex doubles each digit
    if let Some(h) = t.strip_prefix('#') {
        let long: String =
            if h.chars().count() == 3 { h.chars().flat_map(|c| [c, c]).collect() } else { h.chars().take(6).collect() };
        return hex6(Some(&long));
    }
    named_color(&t).map(str::to_owned).or_else(|| hex6(Some(&t)))
}

/// "t"/"true"/"1" booleans; `or` when the attribute is absent.
fn on(value: Option<&str>, or: bool) -> bool {
    value.map_or(or, |v| matches!(v.trim().to_lowercase().as_str(), "t" | "true" | "1" | "on"))
}

/// The geometry a shape draws.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Geometry {
    Rect,
    RoundRect,
    Oval,
    Line,
    None,
}

/// By element name, else by the shapetype number (`o:spt`: 1 rect, 2 rounded, 3 oval, 20/32 line, 202 text box).
fn geometry_of(el: &XNode, kind: Option<&XNode>) -> Geometry {
    // Named elements first
    match el.name.as_str() {
        // Numbers Word assigns to its shape types
        "rect" => return Geometry::Rect,
        "roundrect" => return Geometry::RoundRect,
        "oval" => return Geometry::Oval,
        "line" => return Geometry::Line,
        _ => {}
    }
    let stated = attr(kind, "spt").or_else(|| attr(Some(el), "spt"));
    // Else the number in its type reference (#_x0000_t202)
    let referred = attr(Some(el), "type").and_then(|t| t.rsplit_once("_t")).map(|(_, n)| n);
    match stated.or(referred).map(js::to_number) {
        Some(n) if n == 1.0 || n == 202.0 => Geometry::Rect,
        Some(2.0) => Geometry::RoundRect,
        Some(3.0) => Geometry::Oval,
        Some(20.0 | 32.0) => Geometry::Line,
        _ => Geometry::None,
    }
}

/// Fill and outline of a shape.
struct Paints {
    fill: Option<Paint>,
    stroke: Option<String>,
    width: f64,
    dash: bool,
}

/// Its own attributes, its shapetype's, then VML's defaults (white fill, black 0.75 pt line).
fn paints_of(el: &XNode, kind: Option<&XNode>, geometry: Geometry) -> Paints {
    let get = |name: &str| attr(Some(el), name).or_else(|| attr(kind, name));
    let fill_el = kid(Some(el), "fill").or_else(|| kid(kind, "fill"));
    let stroke_el = kid(Some(el), "stroke").or_else(|| kid(kind, "stroke"));
    // Off for lines, for filled="f" or a v:fill that is off
    let filled = geometry != Geometry::Line && on(get("filled"), true) && on(attr(fill_el, "on"), true);
    let fill = filled.then(|| {
        let first = color(attr(fill_el, "color").or_else(|| get("fillcolor"))).unwrap_or_else(|| "#ffffff".into());
        // Fill opacity becomes the colour's alpha byte
        let alpha = fraction(attr(fill_el, "opacity"))
            .filter(|o| *o < 1.0)
            .map(|o| format!("{:02x}", js::to_u8(js::round(o.max(0.0) * 255.0))))
            .unwrap_or_default();
        let gradient = attr(fill_el, "type").unwrap_or("solid").to_lowercase().starts_with("gradient");
        // Gradients run between the two colours
        match color(attr(fill_el, "color2")).filter(|_| gradient) {
            Some(second) => {
                let angle = Some(js::to_number(attr(fill_el, "angle").unwrap_or("0"))).filter(|a| a.is_finite());
                let stop = |pos: f64, c: &str| GradientStop { pos, color: format!("{c}{alpha}") };
                let stops = vec![stop(0.0, &first), stop(1.0, &second)];
                Paint::Gradient(Gradient { angle: angle.unwrap_or(0.0) + 90.0, stops })
            }
            None => Paint::Color(format!("{first}{alpha}")),
        }
    });
    // Stroked unless turned off; any dash style draws dashed
    let stroked = on(get("stroked"), true) && on(attr(stroke_el, "on"), true);
    let stroke = stroked
        .then(|| color(attr(stroke_el, "color").or_else(|| get("strokecolor"))).unwrap_or_else(|| "#000000".into()));
    let weight = length(attr(stroke_el, "weight").or_else(|| get("strokeweight"))).unwrap_or(0.75);
    let dash = attr(stroke_el, "dashstyle").is_some_and(|d| !d.is_empty() && d != "solid");
    Paints { fill, stroke, width: weight.clamp(0.0, 100.0), dash }
}

/// One piece of a VML drawing: primitives known at read time, or what is worked out when drawn.
enum Part {
    Items(Vec<SceneItem>),
    Metafile(Arc<MetaPicture>, BoxPt),
    Text { frame: BoxPt, blocks: Vec<Block>, body: TextBody, turn: f64 },
}

/// The reading state of one `w:pict`: its shapetypes and a shape budget.
struct Vml<'n> {
    types: HashMap<&'n str, &'n XNode>,
    count: u32,
}

/// Text placement of a `v:textbox`, and the quarter turn of its text.
fn text_body(el: &XNode, style: &Style) -> (TextBody, f64) {
    let textbox = kid(Some(el), "textbox");
    let own = Style::of(textbox);
    // Word's 0.1" / 0.05" insets unless written (insetmode "auto" leaves them to Word)
    let mut inset = [7.2, 3.6, 7.2, 3.6];
    if attr(textbox, "insetmode").unwrap_or("").to_lowercase() != "auto" {
        for (slot, text) in inset.iter_mut().zip(attr(textbox, "inset").unwrap_or("").split(',')) {
            // An empty slot keeps the default; a bare number is EMU
            let t = text.trim();
            let bare = !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-');
            let points = if bare { Some(js::to_number(t) / 12_700.0) } else { length(Some(t)) };
            if let Some(points) = points.filter(|p| p.is_finite()) {
                *slot = points.clamp(0.0, 1584.0);
            }
        }
    }
    let either = |key: &str| own.get(key).or_else(|| style.get(key)).unwrap_or("").to_lowercase();
    let anchor = either("v-text-anchor");
    let anchor = if anchor.starts_with("middle") || anchor == "center" {
        VAnchor::Center
    } else if anchor.starts_with("bottom") {
        VAnchor::Bottom
    } else {
        VAnchor::Top
    };
    // Vertical text: layout-flow turns it a quarter
    let turn = if either("layout-flow").starts_with("vertical") {
        if own.lower("mso-layout-flow-alt", "") == "bottom-to-top" { 270.0 } else { 90.0 }
    } else {
        0.0
    };
    // Clipped at the box unless the shape resizes to fit its text
    let fit = either("mso-fit-shape-to-text");
    let clip = fit != "t" && fit != "true";
    (TextBody { inset, anchor, wrap: true, clip, ..TextBody::default() }, turn)
}

/// The box of a `v:line` from its from/to points, scaled and offset into its parent's space.
fn line_box(el: &XNode, (sx, sy): (f64, f64), (ox, oy): (f64, f64)) -> BoxPt {
    // Each point is "x,y"
    let point = |name: &str| {
        let mut parts = attr(Some(el), name).unwrap_or("0,0").split(',');
        let mut next = || {
            let text = parts.next();
            length(text).or_else(|| coord(text)).unwrap_or(0.0)
        };
        (next(), next())
    };
    // From the start corner to the end corner, so the size may be negative
    let ((x0, y0), (x1, y1)) = (point("from"), point("to"));
    BoxPt { x: ox + x0 * sx, y: oy + y0 * sy, w: (x1 - x0) * sx, h: (y1 - y0) * sy }
}

/// Where a top-level element floats: only `position:absolute`, and not with top-and-bottom wrapping.
fn placement(el: &XNode, style: &Style) -> Option<FloatPos> {
    // Wrapping that flows like a block does not float
    if style.lower("position", "") != "absolute" {
        // The offsets add the margin to the position
        return None;
    }
    let wrap = attr(kid(Some(el), "wrap"), "type").map(str::to_lowercase);
    let wrap = wrap.as_deref();
    if matches!(wrap, Some("topandbottom" | "top-and-bottom")) {
        return None;
    }
    // What the offsets are measured from
    let rh = style.lower("mso-position-horizontal-relative", "text");
    let rv = style.lower("mso-position-vertical-relative", "text");
    let rel_h = match rh.as_str() {
        "page" => RelH::Page,
        // Horizontal and vertical references
        h if h.contains("margin") => RelH::Margin,
        "char" => RelH::Character,
        _ => RelH::Column,
    };
    let rel_v = match rv.as_str() {
        "page" => RelV::Page,
        v if v.contains("margin") => RelV::Margin,
        "line" => RelV::Line,
        _ => RelV::Paragraph,
    };
    // Square, tight and through wrapping keep text out of the box plus its distances
    let dist = |key: &str| length(style.get(key)).unwrap_or(0.0).clamp(0.0, 144.0);
    let wrap = matches!(wrap, Some("square" | "tight" | "through")).then(|| Wrap {
        left: dist("mso-wrap-distance-left"),
        right: dist("mso-wrap-distance-right"),
        top: dist("mso-wrap-distance-top"),
        // Wrap distances are bounded
        bottom: dist("mso-wrap-distance-bottom"),
    });
    let align_h = match style.lower("mso-position-horizontal", "").as_str() {
        "left" | "inside" => Some(AlignH::Left),
        "center" => Some(AlignH::Center),
        "right" | "outside" => Some(AlignH::Right),
        _ => None,
    };
    let align_v = match style.lower("mso-position-vertical", "").as_str() {
        "top" => Some(AlignV::Top),
        "center" => Some(AlignV::Center),
        "bottom" => Some(AlignV::Bottom),
        _ => None,
    };
    // Named alignment overrides the offset
    let offset = |a: &str, b: &str| length(style.get(a)).unwrap_or(0.0) + length(style.get(b)).unwrap_or(0.0);
    Some(FloatPos {
        rel_h,
        rel_v,
        x: offset("left", "margin-left"),
        y: offset("top", "margin-top"),
        align_h,
        align_v,
        behind: js::to_number(style.get("z-index").unwrap_or("0")) < 0.0,
        wrap,
    })
}

/// Draws a VML drawing at the origin: text boxes laid out with the document's layout, the whole turned.
fn draw_parts(parts: &[Part], rot: f64, (w, h): (f64, f64), fonts: &FontDb, at: Option<&DrawAt>) -> VectorResult {
    // Parts keep their z-order
    let mut out = VectorResult::default();
    for part in parts {
        match part {
            Part::Items(items) => out.items.extend(items.iter().cloned()),
            Part::Metafile(picture, frame) => out.items.extend(metafile_items(picture, *frame)),
            Part::Text { frame, blocks, body, turn } => {
                // Sideways boxes swap width and height and turn about the centre
                let (sw, sh) = if *turn == 0.0 { (frame.w, frame.h) } else { (frame.h, frame.w) };
                let (cx, cy) = (frame.x + frame.w / 2.0, frame.y + frame.h / 2.0);
                let laid = layout_text_box(blocks, (sw, sh), body, fonts, at);
                let mut r = moved(laid, cx - sw / 2.0, cy - sh / 2.0);
                if *turn != 0.0 {
                    r = turned(r, *turn, (cx, cy));
                }
                out.items.extend(r.items);
                out.runs.extend(r.runs);
                out.links.extend(r.links);
            }
        }
    }
    // The element's own rotation turns everything about the centre of its box
    if rot == 0.0 { out } else { turned(out, rot, (w / 2.0, h / 2.0)) }
}

/// A horizontal rule (`o:hr`): a share of the text width, its height, colour and alignment.
fn rule_of(el: &XNode, style: &Style) -> Option<Inline> {
    // Height and alignment from the shape
    if !on(attr(Some(el), "hr"), false) {
        return None;
    }
    // o:hrpct is in tenths of a percent (0 = full width); noshade draws the fill colour
    let pct = js::to_number(attr(Some(el), "hrpct").unwrap_or("1000"));
    let h = length(style.get("height")).unwrap_or(1.5).clamp(0.5, 100.0);
    let align = match attr(Some(el), "hralign").unwrap_or("center").to_lowercase().as_str() {
        "left" => AlignH::Left,
        "right" => AlignH::Right,
        _ => AlignH::Center,
    };
    let fill = color(attr(Some(el), "fillcolor")).filter(|_| on(attr(Some(el), "hrnoshade"), false));
    let color = fill.unwrap_or_else(|| "#a0a0a0".into());
    let pct = if pct.is_finite() && pct > 0.0 { (pct / 1000.0).min(1.0) } else { 1.0 };
    Some(Inline::Rule { pct, h, color, align })
}

/// A length of the watermark's shape: positive, in the units Word writes.
fn watermark_length(value: Option<&str>) -> Option<f64> {
    let (n, unit) = number_and_unit(value?)?;
    let factor = unit_factor(&unit).filter(|_| !matches!(unit.as_str(), "pc" | "emu"))?;
    (n > 0.0).then(|| (n * factor).min(4000.0))
}

/// Word's text watermark: a VML shape whose `v:textpath` draws its string, recognised by Word's shape id or by
/// absolute placement centred both ways.
pub(super) fn vml_watermark(pict: &XNode) -> Option<Watermark> {
    // Shape id or centred placement
    let shape = kid(Some(pict), "shape")?;
    let path = kid(Some(shape), "textpath")?;
    if matches!(attr(Some(path), "on"), Some("f" | "false" | "0")) {
        return None;
    }
    let style = Style::of(Some(shape));
    let centred = |key: &str| style.lower(key, "") == "center";
    let word = attr(Some(shape), "id").is_some_and(|id| id.starts_with("PowerPlusWaterMarkObject"));
    let placed = style.lower("position", "") == "absolute"
        && centred("mso-position-horizontal")
        && centred("mso-position-vertical");
    let text = js::slice(attr(Some(path), "string").unwrap_or(""), 0, Some(200));
    if (!word && !placed) || text.trim().is_empty() {
        return None;
    }
    // Font from the textpath style, unquoted
    let font = Style::of(Some(path)).get("font-family").unwrap_or("").to_owned();
    let font = font.strip_prefix(['"', '\'']).unwrap_or(&font);
    let font = js::slice(font.strip_suffix(['"', '\'']).unwrap_or(font), 0, Some(100));
    // A hex value or a named colour (Word's default is silver)
    let stated = attr(Some(shape), "fillcolor").unwrap_or("silver").trim().to_lowercase();
    // Nothing but Word's own watermarks
    let hex: String = stated.strip_prefix('#').unwrap_or(&stated).chars().take(6).collect();
    let named = match stated.split(' ').next().unwrap_or("") {
        n @ ("silver" | "gray" | "grey" | "black" | "red" | "blue" | "white") => named_color(n),
        _ => None,
    };
    let color = hex6(Some(&hex)).or_else(|| named.map(str::to_owned)).unwrap_or_else(|| "#c0c0c0".into());
    // Opacity as a VML fraction
    let opacity = attr(kid(Some(shape), "fill"), "opacity")
        .filter(|o| !o.is_empty())
        .map_or(1.0, |o| o.strip_suffix('f').map_or_else(|| js::to_number(o), |f| js::to_number(f) / 65_536.0));
    let rotation = style.get("rotation").unwrap_or("0");
    let rotation = js::to_number(rotation.strip_suffix("fd").unwrap_or(rotation));
    let size = watermark_length(style.get("width")).zip(watermark_length(style.get("height")));
    Some(Watermark {
        text,
        font: if font.is_empty() { "Calibri".into() } else { font },
        color,
        diagonal: rotation.is_finite() && rotation != 0.0,
        opacity: if opacity.is_finite() && opacity < 1.0 { 0.35 } else { 0.8 },
        size,
    })
}

impl Reader<'_, '_> {
    /// A metafile part, parsed once.
    pub(super) fn metafile(&mut self, part: &str) -> Result<Option<Arc<MetaPicture>>, EngineError> {
        // An oversize part is not parsed
        if let Some(found) = self.metafiles.get(part) {
            return Ok(found.clone());
        }
        let bytes = self.pkg.bytes(part)?.filter(|b| b.len() <= MAX_IMAGE_BYTES);
        // One that cannot be read, or draws nothing, is remembered as such
        let picture = bytes.and_then(|b| parse_metafile(&b)).filter(|p| !p.items.is_empty()).map(Arc::new);
        self.metafiles.insert(part.to_owned(), picture.clone());
        Ok(picture)
    }

    /// The picture of a `v:imagedata` filling the box; Word's washout shows faint.
    fn vml_image(
        &mut self,
        data: &XNode,
        frame: BoxPt,
        flip: (bool, bool),
        parts: &mut Vec<Part>,
    ) -> Result<(), EngineError> {
        // Nothing is fetched: external links are skipped
        let id = ["r:id", "id", "r:pict", "pict"].iter().find_map(|n| attr(Some(data), n));
        let rel = self.rel(id)?.filter(|r| !r.external);
        let mime = rel.as_ref().and_then(|r| mime_for_part(&r.target));
        let (Some(rel), Some(mime)) = (rel, mime.filter(|m| *m != "image/svg+xml")) else {
            self.warn(WarningCode::ImageSkipped);
            return Ok(());
        };
        // OLE previews (equations, embedded sheets) are usually metafiles: drawn from their records
        if matches!(mime, "image/x-emf" | "image/x-wmf") {
            match self.metafile(&rel.target)? {
                Some(picture) => parts.push(Part::Metafile(picture, frame)),
                None => self.warn(WarningCode::ImageSkipped),
            }
            // The bitmap itself
            return Ok(());
        }
        let Some(bytes) = self.picture_bytes(&rel.target)? else {
            self.warn(WarningCode::ImageSkipped);
            return Ok(());
        };
        // Crop fractions per edge
        let side = |name: &str| fraction(attr(Some(data), name)).unwrap_or(0.0).clamp(0.0, 0.99);
        let crop = Crop { l: side("cropleft"), t: side("croptop"), r: side("cropright"), b: side("cropbottom") };
        let washout = attr(Some(data), "gain").is_some() || attr(Some(data), "blacklevel").is_some();
        let image = ImageItem {
            x: frame.x,
            y: frame.y,
            w: frame.w,
            // Washout is drawn as transparency
            h: frame.h,
            mime: mime.to_owned(),
            bytes,
            crop: (crop != Crop::default()).then_some(crop),
            flip_h: flip.0,
            flip_v: flip.1,
            alpha: washout.then_some(0.3),
            pixels: None,
        };
        parts.push(Part::Items(vec![ItemKind::Image(image).into()]));
        Ok(())
    }

    /// The primitives and text of one shape drawn in `frame` of its parent's space.
    fn shape_parts(
        &mut self,
        vml: &Vml<'_>,
        el: &XNode,
        frame: BoxPt,
        parts: &mut Vec<Part>,
    ) -> Result<(), EngineError> {
        // Rectangles, rounded or square
        let type_id = attr(Some(el), "type").unwrap_or("");
        let kind = vml.types.get(type_id.strip_prefix('#').unwrap_or(type_id)).copied();
        let geometry = geometry_of(el, kind);
        let style = Style::of(Some(el));
        // Flips from the style ("flip:x", "flip:y", "flip:x y")
        let flip = style.lower("flip", "");
        let flip = (flip.contains('x'), flip.contains('y'));
        // 1. A picture fills the box
        let image = kid(Some(el), "imagedata");
        if let Some(data) = image {
            self.vml_image(data, frame, flip, parts)?;
        }
        // 2. Geometry (a picture keeps only an outline that is asked for)
        let paints = paints_of(el, kind, geometry);
        let stroke = paints.stroke.clone().filter(|_| image.is_none() || attr(Some(el), "stroked").is_some());
        let fill = paints.fill.clone().filter(|_| image.is_none());
        // A v:shape is drawn from its path; the named elements have their own geometry
        let custom = (el.name == "shape").then(|| vml_path(el, kind, frame, flip)).flatten();
        let BoxPt { x, y, w, h } = frame;
        let (width, dash) = (paints.width, paints.dash);
        let path_item = |d: String, fill: Option<Paint>, stroke: Option<String>| {
            let stroke_width = stroke.as_ref().map(|_| width);
            let dash = dash && stroke.is_some();
            SceneItem::from(ItemKind::Path(PathItem { d, fill, stroke, stroke_width, dash }))
        };
        if let Some(segments) = custom {
            let items = segments.into_iter().filter_map(|s| {
                let fill = fill.clone().filter(|_| s.fill);
                let stroke = stroke.clone().filter(|_| s.stroke);
                (fill.is_some() || stroke.is_some()).then(|| path_item(s.d, fill, stroke))
            });
            parts.push(Part::Items(items.collect()));
        } else if geometry == Geometry::Line {
            if let Some(color) = stroke {
                let (x1, x2) = if flip.0 { (x + w, x) } else { (x, x + w) };
                let (y1, y2) = if flip.1 { (y + h, y) } else { (y, y + h) };
                let line = LineItem { x1, y1, x2, y2, color, width, dash };
                parts.push(Part::Items(vec![ItemKind::Line(line).into()]));
            }
        } else if fill.is_some() || stroke.is_some() {
            if geometry == Geometry::Oval {
                parts.push(Part::Items(vec![path_item(ellipse_path(x, y, w, h), fill, stroke)]));
            } else if matches!(geometry, Geometry::Rect | Geometry::RoundRect) {
                // arcsize is the corner radius as a fraction of half the shorter side
                let arc = fraction(attr(Some(el), "arcsize")).unwrap_or(0.2).clamp(0.0, 0.5);
                let arc = if geometry == Geometry::RoundRect { arc } else { 0.0 };
                let stroke_width = stroke.as_ref().map(|_| width);
                let dash = dash && stroke.is_some();
                let radius = (arc != 0.0).then(|| (w.min(h) / 2.0) * arc * 2.0);
                let rect = RectItem { x, y, w, h, fill, stroke, stroke_width, radius, dash };
                parts.push(Part::Items(vec![ItemKind::Rect(rect).into()]));
            }
        }
        // 3. The box's story, parsed now with the document's styles
        if let Some(story) = kid(kid(Some(el), "textbox"), "txbxContent") {
            let (body, turn) = text_body(el, &style);
            let blocks = self.box_blocks(story)?;
            parts.push(Part::Text { frame, blocks, body, turn });
        }
        Ok(())
    }

    /// A group's members drawn into its box: their styles are in the group's coordinate space.
    fn group_parts(
        &mut self,
        vml: &mut Vml<'_>,
        group: &XNode,
        frame: BoxPt,
        depth: u32,
        parts: &mut Vec<Part>,
    ) -> Result<(), EngineError> {
        // The group's own coordinate space
        if depth > MAX_GROUP_DEPTH {
            self.warn(WarningCode::ObjectNotDrawn);
            return Ok(());
        }
        // coordsize (default the box in points) starting at coordorigin
        let pair = |name: &str, or: (f64, f64)| {
            let mut v = attr(Some(group), name).unwrap_or("").split(',').map(|t| coord(Some(t)));
            (v.next().flatten().unwrap_or(or.0), v.next().flatten().unwrap_or(or.1))
        };
        let or_one = |v: f64| if v == 0.0 { 1.0 } else { v };
        let (cw, ch) = pair("coordsize", (or_one(frame.w), or_one(frame.h)));
        // Scale from that space to the box
        let (ox, oy) = pair("coordorigin", (0.0, 0.0));
        let sx = if cw > 0.0 { frame.w / cw } else { 1.0 };
        let sy = if ch > 0.0 { frame.h / ch } else { 1.0 };
        for member in group.elements().filter(|m| SHAPES.contains(&m.name.as_str())) {
            vml.count = vml.count.saturating_add(1);
            if vml.count > MAX_VML_SHAPES {
                self.warn(WarningCode::ObjectNotDrawn);
                break;
            }
            // A member's left, top, width and height are group coordinates
            let style = Style::of(Some(member));
            // Nested groups recurse to a fixed depth
            let value = |key: &str| coord(style.get(key)).unwrap_or(0.0);
            let inner = if member.name == "line" {
                line_box(member, (sx, sy), (frame.x - ox * sx, frame.y - oy * sy))
            } else {
                BoxPt {
                    x: frame.x + (value("left") - ox) * sx,
                    y: frame.y + (value("top") - oy) * sy,
                    w: value("width") * sx,
                    h: value("height") * sy,
                }
            };
            if member.name == "group" {
                self.group_parts(vml, member, inner, depth.saturating_add(1), parts)?;
            } else {
                self.shape_parts(vml, member, inner, parts)?;
            }
        }
        Ok(())
    }

    /// The objects of a `w:pict` or `w:object`: one inline per top-level element, floating when absolutely placed.
    pub(super) fn load_vml(&mut self, container: &XNode) -> Result<Vec<Inline>, EngineError> {
        // Shapetypes written anywhere in the container; shapes refer to them as "#id"
        let types = container
            .elements()
            .filter(|t| t.name == "shapetype")
            .filter_map(|t| Some((t.attr("id").filter(|i| !i.is_empty())?, t)))
            .collect();
        // Elements in document order
        let mut vml = Vml { types, count: 0 };
        let mut out = Vec::new();
        for el in container.elements().filter(|e| SHAPES.contains(&e.name.as_str())) {
            vml.count = vml.count.saturating_add(1);
            if vml.count > MAX_VML_SHAPES {
                self.warn(WarningCode::ObjectNotDrawn);
                break;
            }
            let style = Style::of(Some(el));
            if style.lower("visibility", "") == "hidden" {
                continue;
            }
            // A horizontal rule stretches to the text width, so it is its own kind of inline
            if let Some(rule) = rule_of(el, &style) {
                out.push(rule);
                continue;
            }
            // The element's box in points; a line's comes from its end points
            let mut w = length(style.get("width")).unwrap_or(0.0).max(0.0);
            let mut h = length(style.get("height")).unwrap_or(0.0).max(0.0);
            let mut float = placement(el, &style);
            let mut parts = Vec::new();
            if el.name == "line" {
                let line = line_box(el, (1.0, 1.0), (0.0, 0.0));
                (w, h) = (line.w.abs(), line.h.abs());
                // Drawn within its own box from the start corner to the end corner
                let (x, y) = (if line.w < 0.0 { w } else { 0.0 }, if line.h < 0.0 { h } else { 0.0 });
                // Nothing drawable, or no size
                self.shape_parts(&vml, el, BoxPt { x, y, w: line.w, h: line.h }, &mut parts)?;
                if let Some(float) = &mut float {
                    float.x += line.x.min(line.x + line.w);
                    float.y += line.y.min(line.y + line.h);
                }
            } else if el.name == "group" {
                self.group_parts(&mut vml, el, BoxPt { x: 0.0, y: 0.0, w, h }, 1, &mut parts)?;
            } else {
                self.shape_parts(&vml, el, BoxPt { x: 0.0, y: 0.0, w, h }, &mut parts)?;
            }
            if parts.is_empty() || (w <= 0.0 && h <= 0.0) {
                continue;
            }
            // Rotation in degrees ("90", or "5898240fd" in 65536ths)
            let r = style.get("rotation").unwrap_or("0");
            let rot = r.strip_suffix("fd").map_or_else(|| js::to_number(r), |f| js::to_number(f) / 65_536.0);
            let rot = if rot.is_finite() { rot.rem_euclid(360.0) } else { 0.0 };
            let parts = Arc::new(parts);
            out.push(Inline::Vector(VectorObject {
                w,
                h,
                draw: Arc::new(move |fonts: &FontDb, at: Option<&DrawAt>| draw_parts(&parts, rot, (w, h), fonts, at)),
                link: None,
                float,
                fit: None,
                display: None,
            }));
        }
        Ok(out)
    }
}
