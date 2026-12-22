//! Word shapes, text boxes and groups (`wps`, `wpg`, `wpc`): the shared DrawingML drawer draws them, the Word layout
//! places their text (`$SRC` `word/shapes.ts`).

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use vd_contracts::{EngineError, LinkRegion, RectPt, TextTurn, WarningCode};
use vd_engine_base::color::emu_to_pt;
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::package::opc::OpcPackage;
use vd_engine_base::package::xml::{Child, XNode, attr, kid, num_attr, path};
use vd_engine_base::scene::{ItemKind, RectItem, turn_item, turn_point};

use super::Reader;
use crate::drawing::{Fill, GroupMap, HostText, ShapeBox, Theme, color_of, draw_shape_tree, fill_of};
use crate::word::layout::{LinkedBox, TextBody, VAnchor, layout_linked_box, layout_text_box, moved};
use crate::word::model::{Block, DrawAt, VectorDraw, VectorResult};

/// Most text boxes read from one drawing.
const MAX_TEXT_BOXES: usize = 256;
/// Most nodes walked looking for text boxes in one drawing.
const MAX_SHAPE_NODES: u32 = 20_000;
/// Deepest text box inside a text box.
const MAX_BOX_DEPTH: u32 = 3;
/// Most boxes of one linked chain, and the highest place in it.
const MAX_CHAIN: usize = 64;
const MAX_SEQ: f64 = 1000.0;

/// A chain of linked text boxes: the story (from the first box) and every box by its place.
#[derive(Default)]
pub(super) struct Chain {
    blocks: Option<Arc<Vec<Block>>>,
    boxes: BTreeMap<u32, Arc<XNode>>,
}

/// The document's linked chains by id; boxes of one chain may sit on different pages.
pub(super) type Chains = Arc<Mutex<HashMap<String, Chain>>>;

/// Handles on the package for drawings. Each draw borrows its own, so a drawing inside a text box of another never
/// waits for the one around it.
#[derive(Default)]
pub(super) struct Source {
    package: OnceLock<Mutex<OpcPackage>>,
    idle: Mutex<Vec<OpcPackage>>,
}

impl Source {
    /// Hands the package over once reading is done.
    pub(super) fn keep(&self, package: OpcPackage) {
        // Set once; a second call would have nothing to add
        let _ = self.package.set(Mutex::new(package));
    }

    /// Runs `draw` with a package handle; `None` while the document is still being read.
    pub(super) fn with<T>(&self, draw: impl FnOnce(&mut OpcPackage) -> T) -> Option<T> {
        let template = self.package.get()?;
        let idle = self.idle.lock().unwrap_or_else(PoisonError::into_inner).pop();
        // A new handle shares the bytes and starts with empty caches
        let mut handle = idle.unwrap_or_else(|| template.lock().unwrap_or_else(PoisonError::into_inner).fork());
        let out = draw(&mut handle);
        self.idle.lock().unwrap_or_else(PoisonError::into_inner).push(handle);
        Some(out)
    }
}

/// What one drawing read for its text boxes, keyed by the address of the shape in the drawing's own tree.
#[derive(Default)]
struct Texts {
    blocks: HashMap<usize, Arc<Vec<Block>>>,
    links: HashMap<usize, (String, u32)>,
}

/// The identity of a shape inside the tree the drawing owns.
fn key_of(node: &XNode) -> usize {
    std::ptr::from_ref(node).addr()
}

/// Text placement of a text box shape: insets (Word's defaults), anchor, wrapping, style colour and autofit.
fn body_of(sp: &XNode, rect: (f64, f64), theme: &Theme) -> TextBody {
    let bp = kid(Some(sp), "bodyPr");
    // 0.1" left and right, 0.05" top and bottom unless stated; capped so absurd values cannot move text far away
    let inset = |name: &str, or: f64| emu_to_pt(num_attr(bp, name).unwrap_or(or)).clamp(0.0, 1584.0);
    let mut inset =
        [inset("lIns", 91_440.0), inset("tIns", 45_720.0), inset("rIns", 91_440.0), inset("bIns", 45_720.0)];
    // An ellipse's text rectangle is the inscribed one: 14.64 % in from each edge
    let preset = attr(path(Some(sp), &["spPr", "prstGeom"]), "prst");
    if matches!(preset, Some("ellipse" | "flowChartConnector")) {
        let [l, t, r, b] = &mut inset;
        (*l, *r) = (*l + rect.0 * 0.1464, *r + rect.0 * 0.1464);
        (*t, *b) = (*t + rect.1 * 0.1464, *b + rect.1 * 0.1464);
    }
    let anchor = match attr(bp, "anchor") {
        Some("ctr") => VAnchor::Center,
        Some("b") => VAnchor::Bottom,
        _ => VAnchor::Top,
    };
    // The scale Word stored after shrinking text to fit, in thousandths of a percent
    let fit = kid(bp, "normAutofit");
    let scale = num_attr(fit, "fontScale").unwrap_or(100_000.0) / 100_000.0;
    let reduction = num_attr(fit, "lnSpcReduction").unwrap_or(0.0) / 100_000.0;
    let shrink = (fit.is_some() && scale > 0.0 && scale < 1.0).then(|| (scale, reduction.clamp(0.0, 0.5)));
    TextBody {
        inset,
        anchor,
        wrap: attr(bp, "wrap") != Some("none"),
        // The style's font reference gives the text colour (white on a dark fill)
        color: color_of(path(Some(sp), &["style", "fontRef"]), theme, None),
        // Text is cut off at the shape's edges unless the shape grows to fit it
        clip: kid(bp, "spAutoFit").is_none(),
        shrink,
    }
}

/// Quarter turn of the text inside its box: `vert` runs down, `vert270` up; stacked scripts are approximated.
fn text_turn(sp: &XNode) -> f64 {
    // Stacked scripts are drawn turned
    match attr(kid(Some(sp), "bodyPr"), "vert").unwrap_or("horz") {
        "vert270" => 270.0,
        "horz" | "" => 0.0,
        _ => 90.0,
    }
}

/// A result turned `deg` degrees clockwise about (cx, cy): items turn, link boxes grow to the turned bounds, text runs
/// record the turn.
pub(super) fn turned(r: VectorResult, deg: f64, (cx, cy): (f64, f64)) -> VectorResult {
    let bounds = |link: LinkRegion| {
        let LinkRegion { rect, .. } = link;
        // The turned corners give the new axis-aligned box
        let corners = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)]
            .map(|(u, v)| turn_point(rect.x + u * rect.w, rect.y + v * rect.h, deg, cx, cy));
        let fold =
            |pick: fn(&(f64, f64)) -> f64, to: fn(f64, f64) -> f64, from: f64| corners.iter().map(pick).fold(from, to);
        let (x, y) = (fold(|c| c.0, f64::min, f64::INFINITY), fold(|c| c.1, f64::min, f64::INFINITY));
        let right = fold(|c| c.0, f64::max, f64::NEG_INFINITY);
        let bottom = fold(|c| c.1, f64::max, f64::NEG_INFINITY);
        LinkRegion { rect: RectPt { x, y, w: right - x, h: bottom - y }, ..link }
    };
    VectorResult {
        items: r.items.iter().map(|i| turn_item(i, deg, cx, cy)).collect(),
        // Runs keep their unturned geometry and say how they are turned; one turned twice about different centres
        // cannot be described that way and leaves the text layer
        runs: r
            .runs
            .into_iter()
            .filter(|run| run.turn.is_none())
            .map(|mut run| {
                run.turn = Some(TextTurn { deg, cx, cy });
                run
            })
            .collect(),
        links: r.links.into_iter().map(bounds).collect(),
    }
}

/// The size a shape states for itself.
fn own_size(sp: &XNode) -> (f64, f64) {
    let ext = path(Some(sp), &["spPr", "xfrm", "ext"]);
    (emu_to_pt(num_attr(ext, "cx").unwrap_or(0.0)), emu_to_pt(num_attr(ext, "cy").unwrap_or(0.0)))
}

/// The text of one shape of the drawing, laid out in the box the drawer gives it.
fn shape_text(
    sp: &XNode,
    at_box: ShapeBox,
    texts: &Texts,
    chains: Option<&Chains>,
    theme: &Theme,
    fonts: &FontDb,
    at: Option<&DrawAt>,
) -> Option<HostText> {
    let rect = at_box.rect;
    let host = |r: VectorResult| HostText { items: r.items, runs: r.runs, links: r.links };
    // A box of a chain with more than one box shows its share of the chain's story
    if let Some(((id, seq), chains)) = texts.links.get(&key_of(sp)).zip(chains) {
        let chains = chains.lock().unwrap_or_else(PoisonError::into_inner);
        let chain = chains.get(id).filter(|c| c.boxes.len() > 1);
        if let Some((chain, blocks)) = chain.and_then(|c| c.blocks.as_ref().map(|b| (c, b))) {
            // Every box of the chain in order; this one takes the size the drawer gave it
            let boxes: Vec<LinkedBox> = chain
                .boxes
                .iter()
                .map(|(place, node)| {
                    let (w, h) = if place == seq { (rect.w, rect.h) } else { own_size(node) };
                    LinkedBox { w, h, body: body_of(node, (w, h), theme) }
                })
                .collect();
            let index = chain.boxes.keys().position(|place| place == seq)?;
            return Some(host(moved(layout_linked_box(blocks, &boxes, index, fonts, at), rect.x, rect.y)));
        }
    }
    // Only shapes that had a story have text for us
    let blocks = texts.blocks.get(&key_of(sp))?;
    // Vertical text is laid out sideways: width and height swap, then it turns about the centre
    let quarter = text_turn(sp);
    let (w, h) = if quarter == 0.0 { (rect.w, rect.h) } else { (rect.h, rect.w) };
    let (cx, cy) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
    let body = body_of(sp, (w, h), theme);
    let placed = moved(layout_text_box(blocks, (w, h), &body, fonts, at), cx - w / 2.0, cy - h / 2.0);
    // The shape's own turn adds to the text's quarter turn (flips never mirror text)
    let deg = (at_box.rot + quarter).rem_euclid(360.0);
    Some(host(if deg == 0.0 { placed } else { turned(placed, deg, (cx, cy)) }))
}

/// The tree to draw and how its root maps into the `w` × `h` frame.
fn tree_of(drawing: &XNode, w: f64, h: f64) -> Option<(XNode, GroupMap, Option<&XNode>)> {
    let holder = kid(Some(drawing), "anchor").or_else(|| kid(Some(drawing), "inline"));
    let data = path(holder, &["graphic", "graphicData"]);
    let point = |node: Option<&XNode>, a: &str, b: &str| {
        (emu_to_pt(num_attr(node, a).unwrap_or(0.0)), emu_to_pt(num_attr(node, b).unwrap_or(0.0)))
    };
    // A group maps its child space onto the frame: scale = frame / child extent, origin at -offset × scale
    if let Some(group) = kid(data, "wgp") {
        let xfrm = path(Some(group), &["grpSpPr", "xfrm"]);
        let (cw, ch) = point(kid(xfrm, "chExt"), "cx", "cy");
        let (x, y) = point(kid(xfrm, "chOff"), "x", "y");
        let (sx, sy) = (if cw > 0.0 { w / cw } else { 1.0 }, if ch > 0.0 { h / ch } else { 1.0 });
        return Some((group.clone(), GroupMap { ox: -x * sx, oy: -y * sy, sx, sy }, None));
    }
    // A drawing canvas keeps its members' offsets from its own corner, and may paint a background
    if let Some(canvas) = kid(data, "wpc") {
        return Some((canvas.clone(), GroupMap::IDENTITY, kid(Some(canvas), "bg")));
    }
    // A lone shape lands on the frame's origin whatever offset its own transform states
    let lone = kid(data, "wsp")?;
    let (x, y) = point(path(Some(lone), &["spPr", "xfrm", "off"]), "x", "y");
    let tree = XNode { name: "spTree".into(), attrs: Vec::new(), children: vec![Child::Element(lone.clone())] };
    Some((tree, GroupMap { ox: -x, oy: -y, sx: 1.0, sy: 1.0 }, None))
}

impl Reader<'_, '_> {
    /// The content of a text box; the paragraph holding the shape may be mid drop cap or mid field, which stays
    /// outside the box.
    pub(super) fn box_blocks(&mut self, content: &XNode) -> Result<Vec<Block>, EngineError> {
        // Text boxes inside text boxes are followed to a fixed depth
        if self.shape_depth >= MAX_BOX_DEPTH {
            // The story starts with no open field or drop cap
            self.warn(WarningCode::ObjectNotDrawn);
            return Ok(Vec::new());
        }
        let (cap, fields) = (self.pending_cap.take(), std::mem::take(&mut self.fields));
        self.shape_depth = self.shape_depth.saturating_add(1);
        let mut out = Vec::new();
        let done = self.parse_blocks(content, &mut out, 0);
        self.shape_depth = self.shape_depth.saturating_sub(1);
        (self.pending_cap, self.fields) = (cap, fields);
        done.map(|()| out)
    }

    /// Parses the stories of a tree's text boxes in document order (list numbering follows reading order).
    fn collect_texts(&mut self, tree: &XNode) -> Result<Texts, EngineError> {
        // An explicit stack: deep groups cannot overflow
        let mut texts = Texts::default();
        // Children are pushed reversed so they pop in document order
        let mut stack: Vec<&XNode> = tree.elements().collect();
        stack.reverse();
        let mut visited = 0u32;
        while let Some(n) = stack.pop() {
            visited = visited.saturating_add(1);
            if visited > MAX_SHAPE_NODES {
                self.warn(WarningCode::ObjectNotDrawn);
                break;
            }
            match n.name.as_str() {
                "wsp" => self.read_box(n, &mut texts)?,
                // Groups, and the first Choice of alternate content, as the drawer does
                "grpSp" | "wgp" | "wpc" | "AlternateContent" => {
                    let inside = if n.name == "AlternateContent" { kid(Some(n), "Choice").unwrap_or(n) } else { n };
                    let at = stack.len();
                    stack.extend(inside.elements());
                    if let Some(added) = stack.get_mut(at..) {
                        added.reverse();
                    }
                }
                _ => {}
            }
        }
        Ok(texts)
    }

    /// The story of one shape, and its place in a linked chain.
    fn read_box(&mut self, n: &XNode, texts: &mut Texts) -> Result<(), EngineError> {
        let story = path(Some(n), &["txbx", "txbxContent"]);
        // Past the cap the text is dropped and reported
        if let Some(story) = story {
            if texts.blocks.len() < MAX_TEXT_BOXES {
                let blocks = self.box_blocks(story)?;
                texts.blocks.insert(key_of(n), Arc::new(blocks));
            } else {
                self.warn(WarningCode::ObjectNotDrawn);
            }
        }
        // The first box (txbx id) owns the story; the others (linkedTxbx id and seq) continue it
        let link = kid(Some(n), "linkedTxbx");
        let id = match link {
            Some(link) => attr(Some(link), "id"),
            None => attr(kid(Some(n), "txbx"), "id").filter(|_| story.is_some()),
        };
        // Chains are followed from the document only: a story that pointed back at its own chain would never be freed
        let Some(id) = id.filter(|_| self.shape_depth == 0) else { return Ok(()) };
        let seq = link.map_or(0.0, |l| num_attr(Some(l), "seq").unwrap_or(1.0).clamp(1.0, MAX_SEQ)) as u32;
        let mut chains = self.chains.lock().unwrap_or_else(PoisonError::into_inner);
        let chain = chains.entry(id.to_owned()).or_default();
        if let Some(own) = texts.blocks.get(&key_of(n)).filter(|_| link.is_none()) {
            chain.blocks = Some(own.clone());
        }
        if chain.boxes.len() < MAX_CHAIN {
            // Without its story, which the chain holds already
            let mut shape = n.clone();
            shape.children.retain(|c| !matches!(c, Child::Element(e) if e.name == "txbx"));
            chain.boxes.insert(seq, Arc::new(shape));
        }
        texts.links.insert(key_of(n), (id.to_owned(), seq));
        Ok(())
    }

    /// A shape, group or canvas drawing of `w` × `h` points; `None` when it holds nothing drawable.
    pub(super) fn load_shapes(&mut self, drawing: &XNode, w: f64, h: f64) -> Result<Option<VectorDraw>, EngineError> {
        let Some((tree, root, background)) = tree_of(drawing, w, h) else { return Ok(None) };
        // The closure owns the tree, so the addresses the texts are keyed by stay valid
        let tree = Arc::new(tree);
        // Text boxes are parsed now, while the document's styles and numbering are at hand
        let texts = self.collect_texts(&tree)?;
        let theme = self.theme()?;
        let back = match fill_of(background, &theme, None) {
            Some(Fill::Solid(color)) => Some(color),
            _ => None,
        };
        let chains = (!texts.links.is_empty()).then(|| self.chains.clone());
        let (source, part) = (self.source.clone(), self.part.clone());
        // Drawing waits for layout time, when the fonts and the page are known
        Ok(Some(Arc::new(move |fonts: &FontDb, at: Option<&DrawAt>| {
            let mut out = VectorResult::default();
            // A canvas paints its background under its members
            if let Some(color) = &back {
                let fill = Some(vd_engine_base::scene::Paint::Color(color.clone()));
                out.items.push(ItemKind::Rect(RectItem { w, h, fill, ..RectItem::default() }).into());
            }
            source.with(|package| {
                let chains = chains.as_ref();
                let mut hook = |sp: &XNode, at_box: ShapeBox| shape_text(sp, at_box, &texts, chains, &theme, fonts, at);
                // A part that turns out damaged leaves the drawing empty
                if let Ok(drawn) = draw_shape_tree(package, &part, &tree, root, &theme, fonts, &mut hook) {
                    out.items.extend(drawn.items);
                    (out.runs, out.links) = (drawn.runs, drawn.links);
                }
            });
            out
        })))
    }
}
