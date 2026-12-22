//! What a paragraph holds: runs, fields, links, tracked changes, comment ranges and pictures.

use std::sync::Arc;

use vd_contracts::{EngineError, WarningCode};
use vd_engine_base::color::emu_to_pt;
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::image::metafile_items;
use vd_engine_base::package::opc::mime_for_part;
use vd_engine_base::package::xml::{XNode, attr, kid, kids, num_attr, path, text_of};
use vd_engine_base::scene::{BoxPt, Crop, SceneItem};

use super::math::equation_inline;
use super::vml::vml_watermark;
use super::{MAX_IMAGE_BYTES, OpenField, Reader};
use crate::chart::chart_drawing;
use crate::drawing::{diagram_tree, draw_diagram};
use crate::word::model::{
    AlignH, AlignV, BreakKind, DrawAt, FloatPos, Inline, LiveField, NoteKind, Picture, RelH, RelV, Revision, RunStyle,
    VectorDraw, VectorObject, VectorResult, VertAlign, Wrap,
};
use crate::word::symbol_fonts::{is_symbol_font, map_symbol_text, symbol_char};

/// Most complex fields open inside each other.
const MAX_OPEN_FIELDS: usize = 32;
/// Deepest chain of alternate-content wrappers followed.
const MAX_ALTERNATE_DEPTH: u32 = 4;
/// Namespace prefixes a Choice may require and still be understood. Not listed: `wpi` (ink) and `w14` (ink, checkbox),
/// whose Fallback is a picture or glyph we can draw.
const KNOWN_REQUIRES: [&str; 13] =
    ["wps", "wpg", "wpc", "a14", "wp14", "w15", "w16se", "w16cid", "w16", "w16cex", "w16sdtdh", "v", "m"];

/// The branch of an `mc:AlternateContent` to read: the first Choice whose requirements are all known, else the
/// Fallback, else any Choice.
pub(super) fn choose_alternate(ac: &XNode) -> Option<&XNode> {
    // A requirement is a namespace prefix of the branch
    let choices = kids(Some(ac), Some("Choice"));
    let known =
        |c: &&&XNode| attr(Some(c), "Requires").unwrap_or("").split_whitespace().all(|r| KNOWN_REQUIRES.contains(&r));
    choices.iter().find(known).copied().or_else(|| kid(Some(ac), "Fallback")).or_else(|| choices.first().copied())
}

/// The children of a run, with every alternate content replaced by the children of its chosen branch.
fn expand_alternates<'n>(node: &'n XNode, depth: u32, out: &mut Vec<&'n XNode>) {
    // Every other child stays where it was
    for n in node.elements() {
        if n.name != "AlternateContent" {
            out.push(n);
        } else if let Some(branch) = choose_alternate(n).filter(|_| depth < MAX_ALTERNATE_DEPTH) {
            // Wrappers are followed to a bounded depth
            expand_alternates(branch, depth.saturating_add(1), out);
        }
    }
}

/// The first descendant with this name (iterative, so deep XML cannot overflow the stack).
fn descendant<'n>(node: &'n XNode, name: &str) -> Option<&'n XNode> {
    let mut stack = vec![node];
    // Depth first, in document order
    while let Some(n) = stack.pop() {
        if n.name == name {
            return Some(n);
        }
        // Reversed, so the first child is looked at first
        let at = stack.len();
        stack.extend(n.elements());
        if let Some(added) = stack.get_mut(at..) {
            added.reverse();
        }
    }
    None
}

/// `text` without the leading white space and then a quoted or bare argument.
fn argument(rest: &str) -> Option<String> {
    // A quoted argument may hold spaces
    let rest = rest.trim_start();
    if let Some((value, _)) = rest.strip_prefix('"').and_then(|quoted| quoted.split_once('"')) {
        return Some(value.to_owned());
    }
    let end = rest.find(|c: char| c.is_whitespace() || c == '\\' || c == '"').unwrap_or(rest.len());
    rest.get(..end).filter(|v| !v.is_empty()).map(str::to_owned)
}

/// The bookmark a `\l` switch names: quoted, else a bare word.
fn local_switch(rest: &str) -> Option<String> {
    rest.match_indices("\\l").find_map(|(i, _)| {
        let after = rest.get(i.saturating_add(2)..)?;
        let value = after.trim_start();
        // The switch needs white space before its argument
        if value.len() == after.len() {
            return None;
        }
        // The name is quoted or a bare word
        if let Some((quoted, _)) = value.strip_prefix('"').and_then(|q| q.split_once('"')) {
            return Some(quoted.to_owned());
        }
        let end = value.find(|c: char| c.is_whitespace() || c == '\\').unwrap_or(value.len());
        value.get(..end).filter(|v| !v.is_empty()).map(str::to_owned)
    })
}

/// The link a HYPERLINK field (`HYPERLINK "url"`, `HYPERLINK \l "bookmark"`) or a REF/PAGEREF field with `\h` points
/// at: "#name" for bookmarks, the address otherwise.
#[must_use]
pub fn field_link(instr: &str) -> Option<String> {
    let text = instr.trim_start();
    // The keyword, in any case, and what follows it
    let after = |word: &str| {
        let head = text.get(..word.len()).filter(|h| h.eq_ignore_ascii_case(word))?;
        text.get(head.len()..)
    };
    if let Some(rest) = after("HYPERLINK") {
        // HYPERLINKX is another word
        if rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
            return None;
        }
        let url = argument(rest).filter(|u| !u.is_empty());
        return url.or_else(|| local_switch(rest).filter(|l| !l.is_empty()).map(|l| format!("#{l}")));
    }
    // REF/PAGEREF with \h link to their bookmark (the page numbers of a table of contents)
    let rest = after("PAGEREF").or_else(|| after("REF"))?;
    let name = rest.trim_start();
    if name.len() == rest.len() {
        return None;
    }
    let end = name.find(|c: char| c.is_whitespace() || c == '\\').unwrap_or(name.len());
    let (name, tail) = (name.get(..end)?, name.get(end..)?);
    (!name.is_empty() && tail.to_ascii_lowercase().contains("\\h")).then(|| format!("#{name}"))
}

/// The kind of a field instruction that has a live value.
fn live_field(instr: &str) -> Option<LiveField> {
    // The first word of the instruction is the field name
    let word = instr.split_whitespace().next()?.to_ascii_uppercase();
    match word.as_str() {
        "PAGE" => Some(LiveField::Page),
        "NUMPAGES" | "SECTIONPAGES" => Some(LiveField::Pages),
        _ => None,
    }
}

/// The character a `w:sym` shows: symbol fonts through their tables, others by their code (private-use codes shifted).
fn sym_char(sym: &XNode) -> String {
    // The code is hexadecimal
    let digits: String =
        attr(Some(sym), "char").unwrap_or("").trim_start().chars().take_while(char::is_ascii_hexdigit).collect();
    let code = u32::from_str_radix(&digits, 16).ok().filter(|c| *c > 0 && *c <= 0x10_ffff);
    let bullet = || "•".to_owned();
    let Some(code) = code else { return bullet() };
    // Symbol fonts have their own code tables
    let font = attr(Some(sym), "font").unwrap_or("");
    if is_symbol_font(font) {
        return symbol_char(font, code).map_or_else(bullet, String::from);
    }
    let code = if (0xf020..=0xf0ff).contains(&code) { code.saturating_sub(0xf000) } else { code };
    char::from_u32(code).map_or_else(bullet, String::from)
}

/// Position of an anchored picture (`wp:positionH` / `wp:positionV`).
fn float_pos(anchor: &XNode) -> FloatPos {
    let ph = kid(Some(anchor), "positionH");
    let pv = kid(Some(anchor), "positionV");
    // What the horizontal position is measured from
    let rel_h = match attr(ph, "relativeFrom").unwrap_or("column") {
        "page" => RelH::Page,
        "margin" | "leftMargin" => RelH::Margin,
        "character" => RelH::Character,
        "paragraph" => RelH::Paragraph,
        _ => RelH::Column,
    };
    // What the vertical position is measured from
    let rel_v = match attr(pv, "relativeFrom").unwrap_or("paragraph") {
        "page" => RelV::Page,
        "margin" | "topMargin" => RelV::Margin,
        "line" => RelV::Line,
        _ => RelV::Paragraph,
    };
    // Absolute offsets are in EMU; named alignment overrides the offset when present
    let offset = |p: Option<&XNode>| {
        let v = vd_engine_base::js::to_number(&text_of(kid(p, "posOffset")));
        emu_to_pt(if v.is_finite() { v } else { 0.0 })
    };
    // A named alignment, when stated
    let align_h = match text_of(kid(ph, "align")).as_str() {
        "left" => Some(AlignH::Left),
        "center" => Some(AlignH::Center),
        "right" => Some(AlignH::Right),
        _ => None,
    };
    let align_v = match text_of(kid(pv, "align")).as_str() {
        "top" => Some(AlignV::Top),
        "center" => Some(AlignV::Center),
        "bottom" => Some(AlignV::Bottom),
        _ => None,
    };
    // Square, tight and through wrapping all keep text out of the box plus its distances (Word's default 1/8")
    let wraps = ["wrapSquare", "wrapTight", "wrapThrough"].iter().any(|w| kid(Some(anchor), w).is_some());
    let dist = |name: &str, or: f64| emu_to_pt(num_attr(Some(anchor), name).unwrap_or(or)).clamp(0.0, 144.0);
    let wrap = wraps.then(|| Wrap {
        left: dist("distL", 114_300.0),
        right: dist("distR", 114_300.0),
        top: dist("distT", 0.0),
        bottom: dist("distB", 0.0),
    });
    // Behind the text or in front of it
    let behind = attr(Some(anchor), "behindDoc") == Some("1");
    FloatPos { rel_h, rel_v, x: offset(ph), y: offset(pv), align_h, align_v, behind, wrap }
}

/// True when the drawing's graphic is a Word shape, group or canvas.
fn is_shape_drawing(drawing: &XNode) -> bool {
    let holder = kid(Some(drawing), "anchor").or_else(|| kid(Some(drawing), "inline"));
    let uri = attr(path(holder, &["graphic", "graphicData"]), "uri").unwrap_or("");
    ["/wordprocessingShape", "/wordprocessingGroup", "/wordprocessingCanvas"].iter().any(|s| uri.ends_with(s))
}

/// The crop of a picture (`a:srcRect`), stated in 1/1000 of a percent.
fn crop_of(drawing: &XNode) -> Option<Crop> {
    let rect = descendant(drawing, "srcRect")?;
    let side = |name: &str| num_attr(Some(rect), name).unwrap_or(0.0) / 100_000.0;
    Some(Crop { l: side("l"), t: side("t"), r: side("r"), b: side("b") })
}

/// A drawing placed like a picture.
fn vector(w: f64, h: f64, draw: VectorDraw, float: Option<FloatPos>) -> Inline {
    Inline::Vector(VectorObject { w, h, draw, link: None, float, fit: None, display: None })
}

/// A picture or drawing with the link around it.
fn linked(mut object: Inline, link: Option<Arc<str>>) -> Inline {
    // Only objects can carry a link
    match &mut object {
        Inline::Image(picture) => picture.link = link,
        Inline::Vector(drawing) => drawing.link = link,
        _ => {}
    }
    object
}

/// What every inline of one paragraph shares.
#[derive(Clone)]
pub(super) struct Context {
    /// The paragraph's own run style.
    pub style: Arc<RunStyle>,
    pub link: Option<Arc<str>>,
    pub revision: Option<Revision>,
}

/// A paragraph's inlines and bookmarks as they are collected.
#[derive(Default)]
pub(super) struct Collected {
    pub inlines: Vec<Inline>,
    pub bookmarks: Vec<String>,
}

impl Reader<'_, '_> {
    /// A picture from a `w:drawing` (inline or anchored). External links are never fetched.
    fn load_image(&mut self, drawing: &XNode) -> Result<Option<Inline>, EngineError> {
        let extent = descendant(drawing, "extent");
        let (w, h) =
            (emu_to_pt(num_attr(extent, "cx").unwrap_or(0.0)), emu_to_pt(num_attr(extent, "cy").unwrap_or(0.0)));
        let sized = w < 5000.0 && h < 5000.0;
        // Like pictures, anchored objects are placed by position unless they wrap top-and-bottom
        let anchor = kid(Some(drawing), "anchor").filter(|a| kid(Some(a), "wrapTopAndBottom").is_none());
        let float = anchor.map(float_pos);
        // Shapes, text boxes and groups: their pictures are members of the drawing. A line has no height.
        if is_shape_drawing(drawing) {
            let drawable = sized && w >= 0.0 && h >= 0.0 && (w > 0.0 || h > 0.0);
            let draw = if drawable { self.load_shapes(drawing, w, h)? } else { None };
            if draw.is_none() {
                self.warn(WarningCode::ObjectNotDrawn);
            }
            return Ok(draw.map(|draw| vector(w, h, draw, float)));
        }
        // Charts and SmartArt have no picture of their own
        if sized
            && w > 0.0
            && h > 0.0
            && let Some(draw) = self.load_vector(drawing, w, h)?
        {
            return Ok(Some(vector(w, h, draw, float)));
        }
        // Without a picture reference or a size there is nothing to show
        let rid = attr(descendant(drawing, "blip"), "embed").filter(|r| !r.is_empty());
        let (Some(rid), Some(_)) = (rid, extent) else { return Ok(None) };
        let rel = self.rel(Some(rid))?.filter(|r| !r.external && w > 0.0 && h > 0.0);
        let Some(rel) = rel else {
            self.warn(WarningCode::ImageSkipped);
            return Ok(None);
        };
        // SVG is never read
        let mime = mime_for_part(&rel.target).filter(|m| *m != "image/svg+xml");
        // EMF and WMF pictures are drawn from their records
        if matches!(mime, Some("image/x-emf" | "image/x-wmf")) {
            let Some(picture) = self.metafile(&rel.target)? else {
                self.warn(WarningCode::ImageSkipped);
                return Ok(None);
            };
            let frame = BoxPt { x: 0.0, y: 0.0, w, h };
            let draw: VectorDraw = Arc::new(move |_: &FontDb, _: Option<&DrawAt>| VectorResult {
                items: metafile_items(&picture, frame),
                ..VectorResult::default()
            });
            return Ok(Some(vector(w, h, draw, float)));
        }
        let bytes = if mime.is_some() { self.picture_bytes(&rel.target)? } else { None };
        // Missing parts, unknown types and oversize pictures are skipped and reported once
        let (Some(mime), Some(bytes)) = (mime, bytes) else {
            self.warn(WarningCode::ImageSkipped);
            return Ok(None);
        };
        let flips = descendant(drawing, "xfrm");
        Ok(Some(Inline::Image(Picture {
            w,
            h,
            mime: mime.to_owned(),
            bytes,
            link: None,
            float,
            crop: crop_of(drawing),
            flip_h: attr(flips, "flipH") == Some("1"),
            flip_v: attr(flips, "flipV") == Some("1"),
        })))
    }

    /// The bytes of a picture part within the size limit, one allocation however often it is shown.
    pub(super) fn picture_bytes(&mut self, part: &str) -> Result<Option<Arc<[u8]>>, EngineError> {
        // Read before: the same allocation
        if let Some(found) = self.pictures.get(part) {
            return Ok(Some(found.clone()));
        }
        let bytes = self.pkg.bytes(part)?.filter(|b| b.len() <= MAX_IMAGE_BYTES);
        // An oversize part is not kept
        if let Some(bytes) = &bytes {
            self.pictures.insert(part.to_owned(), bytes.clone());
        }
        Ok(bytes)
    }

    /// A chart or SmartArt drawing of `w` × `h` points.
    fn load_vector(&mut self, drawing: &XNode, w: f64, h: f64) -> Result<Option<VectorDraw>, EngineError> {
        // A chart names its part by relationship
        if let Some(reference) = descendant(drawing, "chart") {
            let id = attr(Some(reference), "r:id").or_else(|| attr(Some(reference), "id"));
            let Some((_, chart)) = self.related_xml(id)? else { return Ok(None) };
            // Drawn when shown: many frames can name one large chart
            return Ok(Some(Arc::new(move |_: &FontDb, _: Option<&DrawAt>| VectorResult {
                items: chart_drawing(&chart, w, h).drawing.items.iter().map(SceneItem::from).collect(),
                ..VectorResult::default()
            })));
        }
        // SmartArt: the data part names its drawing; else this part's only diagram drawing
        let Some(ids) = descendant(drawing, "relIds") else { return Ok(None) };
        let data = self.related_xml(attr(Some(ids), "r:dm").or_else(|| attr(Some(ids), "dm")))?;
        let named = data.as_ref().and_then(|(_, x)| descendant(x, "dataModelExt")?.attr("relId"));
        let mut rel = self.rel(named)?;
        if rel.is_none() {
            let all = self.pkg.rels(&self.part)?;
            rel = all.into_iter().find(|r| r.kind.ends_with("diagramDrawing") && !r.external);
        }
        let Some(part) = rel.filter(|r| !r.external).map(|r| r.target) else { return Ok(None) };
        // The drawing part is named by relationship id
        let tree = match self.diagrams.get(&part) {
            Some(tree) => tree.clone(),
            None => {
                let tree = diagram_tree(self.pkg, &part)?;
                self.diagrams.insert(part.clone(), tree.clone());
                tree
            }
        };
        let Some(tree) = tree else { return Ok(None) };
        let (theme, source) = (self.theme()?, self.source.clone());
        Ok(Some(Arc::new(move |fonts: &FontDb, _: Option<&DrawAt>| {
            let drawn = source.with(|package| draw_diagram(package, &part, &tree, &theme, fonts));
            // A part that turns out damaged leaves the drawing empty
            drawn.and_then(Result::ok).map_or_else(VectorResult::default, |d| VectorResult {
                items: d.items,
                runs: d.runs,
                ..VectorResult::default()
            })
        })))
    }

    /// The link of the innermost open field whose result is being read.
    fn field_target(&self) -> Option<Arc<str>> {
        self.fields.iter().rev().filter(|f| f.result).find_map(|f| f.link.clone())
    }

    /// The run style with the open comment and a revision mark applied.
    fn marked(&self, style: &RunStyle, revision: Option<Revision>) -> Arc<RunStyle> {
        // The innermost open comment wins
        let mut st = style.clone();
        st.revision = revision.or(st.revision);
        st.comment = self.open_comments.last().copied().or(st.comment);
        Arc::new(st)
    }

    /// A complex field's begin, separate or end.
    fn field_char(&mut self, kind: Option<&str>, style: &Arc<RunStyle>, out: &mut Vec<Inline>) {
        match kind {
            // Fields nest, so they are a bounded stack
            Some("begin") if self.fields.len() < MAX_OPEN_FIELDS => {
                let field =
                    OpenField { instr: String::new(), result: false, live: None, style: style.clone(), link: None };
                self.fields.push(field);
            }
            Some("separate") => {
                let in_body = self.part == self.main;
                let Some(top) = self.fields.last_mut().filter(|f| !f.result) else { return };
                top.result = true;
                top.live = live_field(&top.instr);
                top.link = field_link(&top.instr).map(Arc::from);
                let instr = top.instr.trim().to_owned();
                out.push(Inline::FieldBegin { instr, live: top.live, style: top.style.clone() });
                // A page count in the body itself needs a second pagination pass
                self.body_page_count |= top.live == Some(LiveField::Pages) && in_body;
            }
            // The innermost field closes
            Some("end") => {
                let Some(top) = self.fields.pop() else { return };
                // A field without "separate" still shows its code in field-code mode
                if !top.result {
                    out.push(Inline::FieldBegin { instr: top.instr.trim().to_owned(), live: None, style: top.style });
                }
                out.push(Inline::FieldEnd);
            }
            _ => {}
        }
    }

    /// A footnote or endnote reference, numbered by order of reference, separately for each kind.
    fn note_ref(&mut self, node: &XNode, foot: bool, style: &RunStyle) -> Inline {
        let id = attr(Some(node), "id").unwrap_or("").to_owned();
        let refs = if foot { &mut self.fn_refs } else { &mut self.en_refs };
        // The first reference of an id gives its number
        let next = u32::try_from(refs.len()).unwrap_or(u32::MAX).saturating_add(1);
        let num = *refs.entry(id).or_insert(next);
        let style = Arc::new(RunStyle { vert: Some(VertAlign::Sup), ..style.clone() });
        Inline::NoteRef { num, kind: if foot { NoteKind::Foot } else { NoteKind::End }, style }
    }

    /// One child of a run.
    fn run_child(
        &mut self,
        k: &XNode,
        run: &Arc<RunStyle>,
        ctx: &Context,
        out: &mut Vec<Inline>,
    ) -> Result<(), EngineError> {
        match k.name.as_str() {
            "fldChar" => {
                self.field_char(attr(Some(k), "fldCharType"), run, out);
                return Ok(());
            }
            // Instruction text belongs to the innermost field whose result has not started
            "instrText" => {
                if let Some(top) = self.fields.last_mut().filter(|f| !f.result) {
                    top.instr.push_str(&text_of(Some(k)));
                }
                return Ok(());
            }
            _ => {}
        }
        // Live fields drop their stored result: the layout fills in the value
        if self.fields.iter().any(|f| f.live.is_some()) {
            return Ok(());
        }
        let style = self.marked(run, ctx.revision);
        // The result of a HYPERLINK field is a link, unless a w:hyperlink already gives one
        let link = ctx.link.clone().or_else(|| self.field_target());
        let text = |text: String, style: Arc<RunStyle>, link| Inline::Text { text, style, link };
        match k.name.as_str() {
            // Text set in a symbol font shows the characters its codes stand for
            "t" | "delText" => {
                let shown = map_symbol_text(&style.font, &text_of(Some(k)));
                out.push(text(shown, style, link));
            }
            "tab" => out.push(Inline::Tab { style }),
            // A break is a line, a column or a page break
            "br" | "cr" => {
                let kind = match attr(Some(k), "type") {
                    Some("page") => BreakKind::Page,
                    Some("column") => BreakKind::Column,
                    _ => BreakKind::Line,
                };
                out.push(Inline::Br { kind, style });
            }
            "noBreakHyphen" => out.push(text("\u{2011}".to_owned(), style, None)),
            // A soft hyphen is an invisible break point
            "softHyphen" => out.push(text("\u{ad}".to_owned(), style, link)),
            "sym" => out.push(text(sym_char(k), style, link)),
            "footnoteReference" => out.push(self.note_ref(k, true, &style)),
            "endnoteReference" => out.push(self.note_ref(k, false, &style)),
            "drawing" => {
                if let Some(object) = self.load_image(k)? {
                    out.push(linked(object, link));
                }
            }
            "pict" | "object" => {
                // Word's text watermark is drawn behind every page; the first one wins
                if let Some(mark) = vml_watermark(k).filter(|_| k.name == "pict") {
                    self.watermark.get_or_insert(mark);
                    return Ok(());
                }
                // VML pictures, text boxes, shapes and rules; an OLE object without VML shows its DrawingML preview
                let mut objects = self.load_vml(k)?;
                if objects.is_empty()
                    && let Some(drawing) = kid(Some(k), "drawing").filter(|_| k.name == "object")
                {
                    objects.extend(self.load_image(drawing)?);
                }
                if objects.is_empty() {
                    self.warn(WarningCode::ObjectNotDrawn);
                }
                out.extend(objects.into_iter().map(|o| linked(o, link.clone())));
            }
            _ => {}
        }
        Ok(())
    }

    /// A run: paragraph style, then run style, then direct formatting.
    fn run(&mut self, c: &XNode, ctx: &Context, out: &mut Vec<Inline>) -> Result<(), EngineError> {
        // The character style named by the run
        let mut style = (*ctx.style).clone();
        if let Some(named) = attr(path(Some(c), &["rPr", "rStyle"]), "val") {
            for definition in self.chain(Some(named)) {
                self.apply_rpr(&mut style, definition.rpr())?;
            }
        }
        self.apply_rpr(&mut style, kid(Some(c), "rPr"))?;
        let style = Arc::new(style);
        // Alternate content inside a run is replaced by the branch read
        let mut children = Vec::new();
        expand_alternates(c, 0, &mut children);
        for k in children {
            self.run_child(k, &style, ctx, out)?;
        }
        Ok(())
    }

    /// The equations of an `m:oMathPara`, one per line.
    fn display_math(&mut self, para: &XNode, ctx: &Context, out: &mut Vec<Inline>) {
        // Centred unless stated
        let align = match attr(path(Some(para), &["oMathParaPr", "jc"]), "val") {
            Some("left") => AlignH::Left,
            Some("right") => AlignH::Right,
            _ => AlignH::Center,
        };
        let style = self.marked(&ctx.style, ctx.revision);
        for (i, equation) in kids(Some(para), Some("oMath")).into_iter().enumerate() {
            // Empty equations are skipped; the second and later ones start a new line
            let Some(inline) = equation_inline(equation, &style, Some(align)) else { continue };
            if i > 0 {
                out.push(Inline::Br { kind: BreakKind::Line, style: ctx.style.clone() });
            }
            out.push(inline);
        }
    }

    /// A simple field: the instruction is an attribute and the children hold the result.
    fn simple_field(&mut self, c: &XNode, ctx: &Context, out: &mut Collected) -> Result<(), EngineError> {
        let instr = attr(Some(c), "instr").unwrap_or("").to_owned();
        let live = live_field(&instr);
        self.body_page_count |= live == Some(LiveField::Pages) && self.part == self.main;
        // The result takes the formatting of its first run
        let mut style = (*ctx.style).clone();
        self.apply_rpr(&mut style, path(Some(c), &["r", "rPr"]))?;
        out.inlines.push(Inline::FieldBegin { instr: instr.trim().to_owned(), live, style: Arc::new(style) });
        // A simple HYPERLINK field links its result like a complex one
        if live.is_none() {
            let link = ctx.link.clone().or_else(|| field_link(&instr).map(Arc::from));
            self.runs_of(c, &Context { link, ..ctx.clone() }, out)?;
        }
        out.inlines.push(Inline::FieldEnd);
        Ok(())
    }

    /// Converts the children of a paragraph-level container into inlines.
    pub(super) fn runs_of(&mut self, n: &XNode, ctx: &Context, out: &mut Collected) -> Result<(), EngineError> {
        // Text runs and everything that wraps them
        for c in n.elements() {
            match c.name.as_str() {
                "r" => self.run(c, ctx, &mut out.inlines)?,
                // External links by relationship id, internal links by bookmark anchor
                "hyperlink" => {
                    let id = attr(Some(c), "r:id").or_else(|| attr(Some(c), "id"));
                    let external = self.rel(id)?.filter(|r| r.external).map(|r| r.target);
                    let anchor = || attr(Some(c), "anchor").filter(|a| !a.is_empty()).map(|a| format!("#{a}"));
                    let link = external.or_else(anchor).map(Arc::from).or_else(|| ctx.link.clone());
                    self.runs_of(c, &Context { link, ..ctx.clone() }, out)?;
                }
                "fldSimple" => self.simple_field(c, ctx, out)?,
                // Markup compatibility around whole runs: the chosen branch is read in place
                "AlternateContent" => {
                    if let Some(branch) = choose_alternate(c) {
                        self.runs_of(branch, ctx, out)?;
                    }
                }
                // Tracked changes keep their content, marked for the markup view
                "ins" | "moveTo" => self.runs_of(c, &Context { revision: Some(Revision::Ins), ..ctx.clone() }, out)?,
                "del" | "moveFrom" => {
                    self.runs_of(c, &Context { revision: Some(Revision::Del), ..ctx.clone() }, out)?
                }
                "commentRangeStart" => {
                    if let Some(&id) = self.comment_ids.get(attr(Some(c), "id").unwrap_or("")) {
                        self.open_comments.push(id);
                    }
                }
                "commentRangeEnd" => {
                    let id = self.comment_ids.get(attr(Some(c), "id").unwrap_or(""));
                    if let Some(at) = id.and_then(|id| self.open_comments.iter().rposition(|o| o == id)) {
                        self.open_comments.remove(at);
                    }
                }
                "smartTag" | "sdt" | "sdtContent" | "customXml" => self.runs_of(c, ctx, out)?,
                "bookmarkStart" => {
                    if let Some(name) = attr(Some(c), "name").filter(|n| !n.is_empty()) {
                        out.bookmarks.push(name.to_owned());
                    }
                }
                // Equations: inline in the run's flow, or each on its own line with the paragraph's justification
                "oMath" => {
                    let style = self.marked(&ctx.style, ctx.revision);
                    out.inlines.extend(equation_inline(c, &style, None));
                }
                "oMathPara" => self.display_math(c, ctx, &mut out.inlines),
                // Proofing marks, permissions and other markers carry no visible content
                _ => {}
            }
        }
        Ok(())
    }
}
