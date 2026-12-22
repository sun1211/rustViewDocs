//! Shapes, connectors and pictures: placement, fills, outlines, effects, arrowheads, media
//! (`$SRC` `slides/render.ts`).

use std::sync::Arc;

use vd_contracts::{EngineError, MediaItem, MediaKind, RectPt, WarningCode};
use vd_engine_base::image::{metafile_items, parse_metafile};
use vd_engine_base::js;
use vd_engine_base::package::opc::mime_for_part;
use vd_engine_base::package::xml::{XNode, attr, kid, kids, num_attr, path, text_of};
use vd_engine_base::scene::{
    BoxPt, Crop, Glow, ImageItem, ItemKind, LineItem, Paint, PathItem, RectItem, Reflection, SceneItem, Shadow,
};

use super::query::{find_desc, ph_of};
use super::shapes::{Placement, coord, ellipse_path, is_ellipse, is_line, is_round, poly_path, polygon};
use super::text::{TextProps, draw_text, is_space, link_from, ph_match};
use super::theme::{EMU_PER_PT, Fill, FillCrop, Theme, color_of, fill_of, line_of};
use super::{DrawContext, GroupMap, PlacedShape, ShapeBox};

/// Encoded pictures from this size are shown as a placeholder.
const MAX_PICTURE_BYTES: usize = 32 * 1024 * 1024;
/// Effect-list children the renderer draws; others are reported.
const DRAWN_EFFECTS: [&str; 4] = ["outerShdw", "glow", "softEdge", "reflection"];

/// A transform in points, rotation in degrees; unusable without both offset and extent.
pub(crate) fn read_xfrm(x: Option<&XNode>) -> Option<Placement> {
    let (off, ext) = (kid(x, "off")?, kid(x, "ext")?);
    // Offsets and extents are EMU
    let emu = |n: &XNode, a: &str| num_attr(Some(n), a).unwrap_or(0.0) / EMU_PER_PT;
    Some(Placement {
        x: emu(off, "x"),
        y: emu(off, "y"),
        w: emu(ext, "cx"),
        h: emu(ext, "cy"),
        // Stored in 60000ths of a degree
        rot: num_attr(x, "rot").unwrap_or(0.0) / 60_000.0,
        flip_h: attr(x, "flipH") == Some("1"),
        flip_v: attr(x, "flipV") == Some("1"),
    })
}

/// A child transform seen through its group's.
// Position and size scale with the group; turn and flips do not
pub(crate) fn map_xf(at: Placement, map: GroupMap) -> Placement {
    Placement { x: map.ox + at.x * map.sx, y: map.oy + at.y * map.sy, w: at.w * map.sx, h: at.h * map.sy, ..at }
}

fn rect_of(at: &Placement) -> RectPt {
    RectPt { x: at.x, y: at.y, w: at.w, h: at.h }
}

fn box_of(rect: RectPt) -> BoxPt {
    BoxPt { x: rect.x, y: rect.y, w: rect.w, h: rect.h }
}

/// The shape id of a `cNvPr`.
pub(crate) fn shape_id(c_nv_pr: Option<&XNode>) -> u32 {
    js::to_u32(num_attr(c_nv_pr, "id").unwrap_or(0.0))
}

/// The effects the scene renderer draws.
#[derive(Clone, Default)]
struct Effects {
    shadow: Option<Shadow>,
    glow: Option<Glow>,
    soft_edge: Option<f64>,
    reflection: Option<Reflection>,
}

impl Effects {
    fn apply(self, item: &mut SceneItem) {
        // All four effects replace whatever the item had
        item.shadow = self.shadow;
        item.glow = self.glow;
        item.soft_edge = self.soft_edge;
        item.reflection = self.reflection;
    }
}

/// Outer shadow, glow, soft edges and reflection from `a:effectLst`; sizes are EMU, shares 1/1000 %.
fn effects_of(sp_pr: Option<&XNode>, theme: &Theme) -> Effects {
    let list = kid(sp_pr, "effectLst");
    let mut out = Effects::default();
    // Each distance is clamped so that a hostile size stays drawable
    let points = |node: Option<&XNode>, name: &str| num_attr(node, name).unwrap_or(0.0) / EMU_PER_PT;
    if let Some(sh) = kid(list, "outerShdw") {
        let dist = points(Some(sh), "dist").min(200.0);
        // 0 degrees points right, 90 down
        let dir = (num_attr(Some(sh), "dir").unwrap_or(0.0) / 60_000.0) * (std::f64::consts::PI / 180.0);
        out.shadow = Some(Shadow {
            dx: js::cos(dir) * dist,
            dy: js::sin(dir) * dist,
            blur: points(Some(sh), "blurRad").clamp(0.0, 100.0),
            color: color_of(Some(sh), theme, None).unwrap_or_else(|| "#00000066".to_owned()),
        });
    }
    // A glow without a radius is no glow
    let glow = kid(list, "glow");
    let radius = points(glow, "rad").clamp(0.0, 150.0);
    if glow.is_some() && radius > 0.0 {
        out.glow = Some(Glow { radius, color: color_of(glow, theme, None).unwrap_or_else(|| "#ffff00".to_owned()) });
    }
    let soft = points(kid(list, "softEdge"), "rad").clamp(0.0, 150.0);
    out.soft_edge = (soft > 0.0).then_some(soft);
    // Schema defaults: opaque at the start, gone at the end, over the whole height
    if let Some(rf) = kid(list, "reflection") {
        let share =
            |name: &str, fallback: f64| (num_attr(Some(rf), name).unwrap_or(fallback) / 100_000.0).clamp(0.0, 1.0);
        out.reflection = Some(Reflection {
            blur: points(Some(rf), "blurRad").clamp(0.0, 100.0),
            start_a: share("stA", 100_000.0),
            end_a: share("endA", 0.0),
            end_pos: share("endPos", 100_000.0).max(0.01),
            dist: points(Some(rf), "dist").clamp(0.0, 200.0),
            scale: (num_attr(Some(rf), "sy").unwrap_or(100_000.0).abs() / 100_000.0).clamp(0.01, 2.0),
        });
    }
    out
}

/// The paint of a fill; pictures and "no fill" have none.
pub(crate) fn paint_of(fill: Option<&Fill>) -> Option<Paint> {
    // The caller draws pictures itself
    match fill? {
        Fill::Solid(color) => Some(Paint::Color(color.clone())),
        Fill::Gradient(gradient) => Some(Paint::Gradient(gradient.clone())),
        Fill::Picture { .. } | Fill::None => None,
    }
}

fn crop_of(crop: FillCrop) -> Crop {
    Crop { l: crop.l, t: crop.t, r: crop.r, b: crop.b }
}

// Opaque, and decoded only when painted
fn image(rect: RectPt, mime: &str, bytes: Arc<[u8]>, crop: Option<FillCrop>, flip: (bool, bool)) -> ImageItem {
    ImageItem {
        x: rect.x,
        y: rect.y,
        w: rect.w,
        h: rect.h,
        mime: mime.to_owned(),
        bytes,
        // Flips are applied by the painter
        crop: crop.map(crop_of),
        flip_h: flip.0,
        flip_v: flip.1,
        // No transparency is read from shapes
        alpha: None,
        pixels: None,
    }
}

/// How a geometry is painted.
struct Look {
    fill: Option<Paint>,
    stroke: Option<String>,
    width: f64,
    dash: bool,
}

/// Custom geometry scaled into the box; arcs are skipped.
fn cust_path(geometry: Option<&XNode>, rect: RectPt) -> Option<String> {
    let mut d = String::new();
    for p in kids(kid(geometry, "pathLst"), Some("path")) {
        // Each path has its own coordinate space
        // A missing or zero path size counts as one
        let size = |name: &str| num_attr(Some(p), name).filter(|&v| v != 0.0).unwrap_or(1.0);
        let (pw, ph) = (size("w"), size("h"));
        let point = |q: Option<&XNode>| {
            let x = rect.x + (num_attr(q, "x").unwrap_or(0.0) / pw) * rect.w;
            let y = rect.y + (num_attr(q, "y").unwrap_or(0.0) / ph) * rect.h;
            format!("{} {}", coord(x), coord(y))
        };
        // Move, line, the two Béziers and close; other commands draw nothing
        for command in p.elements() {
            let points = || kids(Some(command), Some("pt")).into_iter().map(|q| point(Some(q))).collect::<Vec<_>>();
            match command.name.as_str() {
                "moveTo" => d.push_str(&format!("M{} ", point(kid(Some(command), "pt")))),
                "lnTo" => d.push_str(&format!("L{} ", point(kid(Some(command), "pt")))),
                "cubicBezTo" => d.push_str(&format!("C{} ", points().join(" "))),
                "quadBezTo" => d.push_str(&format!("Q{} ", points().join(" "))),
                "close" => d.push_str("Z "),
                _ => {}
            }
        }
    }
    Some(d.trim().to_owned()).filter(|d| !d.is_empty())
}

/// The first `val <digits>` of a shape guide formula.
fn guide_value(formula: &str) -> Option<f64> {
    formula.match_indices("val").find_map(|(at, _)| {
        let rest = formula.get(at..)?.strip_prefix("val")?;
        let digits = rest.trim_start_matches(is_space);
        // At least one blank must follow "val"
        if digits.len() == rest.len() {
            return None;
        }
        // The run of digits after the blanks
        let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
        digits.get(..end).filter(|d| !d.is_empty()).map(js::to_number)
    })
}

/// A geometry by preset family, with the shape's effects.
fn draw_geometry(c: &mut DrawContext<'_, '_>, preset: &str, sp_pr: Option<&XNode>, at: &Placement, look: Look) {
    let rect = rect_of(at);
    if look.fill.is_none() && look.stroke.as_ref().is_none_or(String::is_empty) {
        return;
    }
    // An empty stroke colour is no stroke, and then no width or dashes
    let effects = effects_of(sp_pr, c.theme);
    let stroke = look.stroke.filter(|s| !s.is_empty());
    let width = stroke.as_ref().map(|_| look.width);
    let dash = stroke.is_some() && look.dash;
    let fill = look.fill;
    // Both item shapes share the paint and outline
    let path_item = |d: String| {
        ItemKind::Path(PathItem { d, fill: fill.clone(), stroke: stroke.clone(), stroke_width: width, dash })
    };
    // A rectangle keeps its radius so that the painter rounds it
    let rect_item = |radius: Option<f64>| {
        ItemKind::Rect(RectItem {
            x: rect.x,
            y: rect.y,
            w: rect.w,
            h: rect.h,
            fill: fill.clone(),
            stroke: stroke.clone(),
            stroke_width: width,
            radius,
            dash,
        })
    };
    // Ellipses are arcs, known presets polygons, custom geometry its own paths
    let kind = if is_ellipse(preset) {
        path_item(ellipse_path(rect.x, rect.y, rect.w, rect.h))
    } else if let Some(points) = polygon(preset) {
        path_item(poly_path(points, at))
    } else if preset == "custGeom" {
        cust_path(kid(sp_pr, "custGeom"), rect).map_or_else(|| rect_item(None), path_item)
    } else if at.rot != 0.0 {
        // Scenes carry no transforms, so a turned rectangle is a polygon
        path_item(poly_path(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], at))
    } else {
        // The corner radius is the adjust value; a terminator is fully round
        let guide = attr(kid(kid(kid(sp_pr, "prstGeom"), "avLst"), "gd"), "fmla");
        let adjust = guide.and_then(guide_value).unwrap_or(16_667.0) / 100_000.0;
        let share = if preset == "flowChartTerminator" { 0.5 } else { adjust };
        let radius = if is_round(preset) { rect.w.min(rect.h) * share } else { 0.0 };
        rect_item(Some(radius).filter(|&r| r != 0.0 && !r.is_nan()))
    };
    let mut item = SceneItem::from(kind);
    effects.apply(&mut item);
    c.emit(item);
}

/// The arrowhead triangle of a line arriving at (x1, y1).
fn arrow_head(from: (f64, f64), to: (f64, f64), width: f64) -> String {
    let (x0, y0) = from;
    let (x1, y1) = to;
    // A zero-length line still gets a finite direction
    let len = js::hypot(x1 - x0, y1 - y0);
    let len = if len == 0.0 || len.is_nan() { 1.0 } else { len };
    let (ux, uy) = ((x1 - x0) / len, (y1 - y0) / len);
    // About three line widths
    let s = (width * 3.0).max(4.0);
    let (bx, by) = (x1 - ux * s, y1 - uy * s);
    // Unrounded, as the path data is written
    let n = js::number_to_string;
    format!(
        "M{} {} L{} {} L{} {} Z",
        n(x1),
        n(y1),
        n(bx - uy * s * 0.5),
        n(by + ux * s * 0.5),
        n(bx + uy * s * 0.5),
        n(by - ux * s * 0.5),
    )
}

/// A connector, corner to corner, with its arrowheads.
fn draw_line(c: &mut DrawContext<'_, '_>, at: &Placement, color: &str, width: f64, ln: Option<&super::LineSpec>) {
    // Flips choose which corner the line starts from
    let (x1, x2) = if at.flip_h { (at.x + at.w, at.x) } else { (at.x, at.x + at.w) };
    let (y1, y2) = if at.flip_v { (at.y + at.h, at.y) } else { (at.y, at.y + at.h) };
    let dash = ln.is_some_and(|l| l.dash);
    c.emit(ItemKind::Line(LineItem { x1, y1, x2, y2, color: color.to_owned(), width, dash }).into());
    // An arrowhead is a filled triangle in the line colour
    let head = |d: String| {
        let fill = Some(Paint::Color(color.to_owned()));
        ItemKind::Path(PathItem { d, fill, ..PathItem::default() }).into()
    };
    if ln.is_some_and(|l| l.tail.is_some()) {
        c.emit(head(arrow_head((x1, y1), (x2, y2), width)));
    }
    if ln.is_some_and(|l| l.head.is_some()) {
        c.emit(head(arrow_head((x2, y2), (x1, y1), width)));
    }
}

/// A shape (`sp`, `wsp` or `cxnSp`): position, fill, outline, text and link.
pub(crate) fn draw_shape(c: &mut DrawContext<'_, '_>, sp: &XNode, map: GroupMap) -> Result<(), EngineError> {
    let sp_pr = kid(Some(sp), "spPr");
    let ph = ph_of(sp);
    let layout = ph.and_then(|_| ph_match(&c.layout_ph, ph));
    let master = ph.and_then(|_| ph_match(&c.master_ph, ph));
    // Its own transform, else its placeholder's
    let own = read_xfrm(kid(sp_pr, "xfrm"));
    let inherited =
        || read_xfrm(path(layout, &["spPr", "xfrm"])).or_else(|| read_xfrm(path(master, &["spPr", "xfrm"])));
    let Some(at) = own.or_else(inherited) else { return Ok(()) };
    let at = map_xf(at, map);
    // PresentationML nests cNvPr; Word's wps:wsp carries it directly
    let c_nv_pr = path(Some(sp), &["nvSpPr", "cNvPr"])
        .or_else(|| path(Some(sp), &["nvCxnSpPr", "cNvPr"]))
        .or_else(|| kid(Some(sp), "cNvPr"));
    if attr(c_nv_pr, "hidden") == Some("1") {
        return Ok(());
    }
    // Every item from here carries the shape id
    let id = shape_id(c_nv_pr);
    c.shape = Some(id);
    let rect = rect_of(&at);
    let style = kid(Some(sp), "style");
    let theme = c.theme;
    let fill_ref = kid(style, "fillRef");
    let line_ref = kid(style, "lnRef");
    let fill_color = color_of(fill_ref, theme, None);
    let line_color = color_of(line_ref, theme, None);
    // A style reference counts only with an index above zero
    let styled = |node: Option<&XNode>| num_attr(node, "idx").unwrap_or(0.0) > 0.0;
    // Own fill, else the placeholder's, else the theme style reference
    let mut fill = fill_of(sp_pr, theme, None)
        .or_else(|| fill_of(path(layout, &["spPr"]), theme, None))
        .or_else(|| fill_of(path(master, &["spPr"]), theme, None));
    if fill.is_none() && styled(fill_ref) {
        fill = fill_color.map(Fill::Solid);
    }
    let ln = line_of(sp_pr, theme, line_color.as_deref());
    let stroke = match &ln {
        Some(ln) if ln.none => None,
        Some(ln) => ln.color.clone().or_else(|| line_color.clone()),
        None => line_color.clone().filter(|_| styled(line_ref)),
    };
    let width = ln.as_ref().map_or(1.0, |l| l.width);
    let preset = attr(kid(sp_pr, "prstGeom"), "prst").unwrap_or(if kid(sp_pr, "custGeom").is_some() {
        "custGeom"
    } else {
        "rect"
    });
    // Inner shadows, blur and 3-D are reported
    if kids(kid(sp_pr, "effectLst"), None).iter().any(|e| !DRAWN_EFFECTS.contains(&e.name.as_str())) {
        c.out.warn(WarningCode::EffectNotDrawn);
    }
    if is_line(preset) || sp.name == "cxnSp" {
        draw_line(c, &at, stroke.as_deref().unwrap_or("#000000"), width, ln.as_ref());
    } else {
        // A picture fill is stretched over the box, then the outline is drawn
        if let Some(Fill::Picture { rid, crop }) = &fill
            && let Some(rel) = c.rel(Some(rid))?.filter(|r| !r.external)
            && let Some(mime) = mime_for_part(&rel.target)
            && let Some(bytes) = c.pkg.bytes(&rel.target)?
        {
            c.emit(ItemKind::Image(image(rect, mime, bytes, *crop, (false, false))).into());
        }
        let dash = ln.as_ref().is_some_and(|l| l.dash);
        let look = Look { fill: paint_of(fill.as_ref()), stroke, width, dash };
        draw_geometry(c, preset, sp_pr, &at, look);
    }
    // Text goes on top of the geometry
    let tx = kid(Some(sp), "txBody");
    let has_text = |tx: &XNode| kids(Some(tx), Some("p")).iter().any(|p| !text_of(Some(p)).chars().all(is_space));
    if let Some(tx) = tx.filter(|tx| has_text(tx)) {
        draw_text(c, tx, ph, rect, false, TextProps::default())?;
    } else if let Some(host) = c.host_text.as_mut() {
        // Word text boxes: the host lays the paragraphs out and hands back primitives
        let at_box = ShapeBox { rect, rot: at.rot, flip_h: at.flip_h, flip_v: at.flip_v };
        if let Some(text) = host(sp, at_box) {
            for item in text.items {
                c.emit(item);
            }
            c.out.runs.extend(text.runs);
            c.out.links.extend(text.links);
        }
    }
    // The whole shape is a hit area for its link and its name
    let link = link_from(c, kid(c_nv_pr, "hlinkClick"), rect)?;
    c.out.links.extend(link.clone());
    let name = attr(c_nv_pr, "name").filter(|n| !n.is_empty()).map(str::to_owned);
    let text = tx.map(|tx| kids(Some(tx), Some("p")).iter().map(|p| text_of(Some(p))).collect::<Vec<_>>().join("\n"));
    c.place(PlacedShape { shape_id: id, rect, link, name, text: text.filter(|t| !t.is_empty()) });
    c.shape = None;
    Ok(())
}

/// The MIME type and kind of a media part, by extension.
fn media_type(name: &str) -> Option<(&'static str, MediaKind)> {
    // The extension alone decides, ignoring case
    let ext = name.rsplit('.').next().unwrap_or_default().to_lowercase();
    let video = |mime| Some((mime, MediaKind::Video));
    let audio = |mime| Some((mime, MediaKind::Audio));
    // Anything else is not playable media
    match ext.as_str() {
        "mp4" | "m4v" | "mov" => video("video/mp4"),
        "wmv" => video("video/x-ms-wmv"),
        "avi" => video("video/x-msvideo"),
        "mpg" | "mpeg" => video("video/mpeg"),
        "webm" => video("video/webm"),
        // Sound formats
        "mp3" => audio("audio/mpeg"),
        "m4a" => audio("audio/mp4"),
        "wav" => audio("audio/wav"),
        "wma" => audio("audio/x-ms-wma"),
        "aac" => audio("audio/aac"),
        "ogg" => audio("audio/ogg"),
        _ => None,
    }
}

/// Embedded video or audio: the bytes go to the UI's player, within the media limit.
fn draw_media(c: &mut DrawContext<'_, '_>, pic: &XNode, id: u32, rect: RectPt) -> Result<(), EngineError> {
    // A video or audio link, else the embedded media extension
    let nv_pr = path(Some(pic), &["nvPicPr", "nvPr"]);
    let reference = kid(nv_pr, "videoFile")
        .or_else(|| kid(nv_pr, "audioFile"))
        .or_else(|| find_desc(kid(nv_pr, "extLst"), |x| x.name == "media"));
    let rid = ["r:embed", "embed", "r:link", "link"].iter().find_map(|a| attr(reference, a));
    let Some(rel) = c.rel(rid)?.filter(|r| !r.external) else { return Ok(()) };
    let Some((mime, kind)) = media_type(&rel.target) else { return Ok(()) };
    // Over the media limit the poster is shown without a player
    if let Some(bytes) =
        c.pkg.bytes(&rel.target)?.filter(|b| u64::try_from(b.len()).is_ok_and(|n| n <= c.max_media_bytes))
    {
        let id = format!("{}:{id}", c.slide_index);
        c.out.media.push(MediaItem { id, kind, mime: mime.to_owned(), rect, bytes });
    }
    Ok(())
}

/// A picture: crop, placeholder box when it cannot be drawn, media and link.
pub(crate) fn draw_picture(c: &mut DrawContext<'_, '_>, pic: &XNode, map: GroupMap) -> Result<(), EngineError> {
    let ph = ph_of(pic);
    // Its own transform, or its layout placeholder's
    let own = read_xfrm(path(Some(pic), &["spPr", "xfrm"]));
    let inherited = || ph.and_then(|_| read_xfrm(path(ph_match(&c.layout_ph, ph), &["spPr", "xfrm"])));
    let Some(at) = own.or_else(inherited) else { return Ok(()) };
    let at = map_xf(at, map);
    // Items are tagged so that animations can target the picture
    let c_nv_pr = path(Some(pic), &["nvPicPr", "cNvPr"]);
    let id = shape_id(c_nv_pr);
    c.shape = Some(id);
    let rect = rect_of(&at);
    // Only internal parts of a known image type are loaded
    let embed = attr(path(Some(pic), &["blipFill", "blip"]), "embed");
    let target = c.rel(embed)?.filter(|r| !r.external).map(|r| r.target);
    let mime = target.as_deref().and_then(mime_for_part);
    let bytes = match (mime, &target) {
        (Some(_), Some(target)) => c.pkg.bytes(target)?,
        _ => None,
    };
    let crop = path(Some(pic), &["blipFill", "srcRect"]).map(FillCrop::read);
    // Effects apply to the picture as to a shape
    let effects = effects_of(kid(Some(pic), "spPr"), c.theme);
    // EMF and WMF are drawn from their records
    let meta =
        bytes.as_deref().filter(|_| matches!(mime, Some("image/x-emf" | "image/x-wmf"))).and_then(parse_metafile);
    // Records, else encoded pixels, else a labelled grey box
    match (meta, bytes, mime) {
        (Some(meta), ..) if !meta.items.is_empty() => {
            for item in metafile_items(&meta, box_of(rect)) {
                c.emit(item);
            }
        }
        (None, Some(bytes), Some(mime)) if bytes.len() < MAX_PICTURE_BYTES && mime != "image/svg+xml" => {
            let mut item = SceneItem::from(ItemKind::Image(image(rect, mime, bytes, crop, (at.flip_h, at.flip_v))));
            effects.apply(&mut item);
            c.emit(item);
        }
        _ => {
            let fill = Some(Paint::Color("#eeeeee".to_owned()));
            let stroke = Some("#bbbbbb".to_owned());
            let placeholder = RectItem {
                x: rect.x,
                y: rect.y,
                w: rect.w,
                h: rect.h,
                fill,
                stroke,
                stroke_width: Some(0.5),
                ..RectItem::default()
            };
            c.emit(ItemKind::Rect(placeholder).into());
            c.out.warn(WarningCode::ImageSkipped);
        }
    }
    draw_media(c, pic, id, rect)?;
    // Hit area, link and name as for a shape
    let link = link_from(c, kid(c_nv_pr, "hlinkClick"), rect)?;
    c.out.links.extend(link.clone());
    let name = attr(c_nv_pr, "name").filter(|n| !n.is_empty()).map(str::to_owned);
    c.place(PlacedShape { shape_id: id, rect, link, name, text: None });
    c.shape = None;
    Ok(())
}
