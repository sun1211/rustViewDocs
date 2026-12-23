//! The page tree (ISO 32000-2 §7.7.3) with inherited attributes, boxes, /Rotate and /UserUnit. Content streams,
//! annotation appearances, link regions and destinations.
// Ported: $SRC packages/engine-ts/src/pdf/page.ts
// Engine: $PDFCRAFT model::pages / Page::{crop, rotation, user_unit, view_matrix} (MAX_USER_UNIT 75,000),
// hayro-syntax page.rs (MAX_PAGE_TREE_DEPTH 256)

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use vd_contracts::{EngineError, LinkRegion, LinkTarget, RectPt, WarningCode};

use crate::display::{BlendMode, DisplayOp, OpKind, PageDisplay, Paint};
use crate::document::PdfDocument;
use crate::geometry::{IDENTITY, Matrix, PdfPath, apply_matrix, multiply};
use crate::interp::{Budget, InterpContext, Interpreter};
use crate::objects::{PdfDict, PdfObj, PdfRef, PdfStream, entry, text_of};
use crate::text::PlacedGlyph;

/// A page with its inherited attributes resolved.
#[derive(Clone, Debug)]
pub struct PdfPageInfo {
    pub dict: Arc<PdfDict>,
    /// Object number of the page (links and bookmarks name pages by it); -1 when the page is a direct object.
    pub num: i64,
    pub resources: Option<Arc<PdfDict>>,
    /// Crop box in user space [x0, y0, x1, y1].
    pub crop_box: [f64; 4],
    /// 0, 90, 180 or 270.
    pub rotate: u16,
    pub user_unit: f64,
    /// Displayed size in points.
    pub width: f64,
    pub height: f64,
    /// User space → page space (points, y down, after rotation).
    pub matrix: Matrix,
}

/// Depth limit of the page tree.
const MAX_TREE_DEPTH: u32 = 256;
/// Largest /UserUnit honoured (anything above, or below 1, is ignored).
const MAX_USER_UNIT: f64 = 75_000.0;
/// Default page: US Letter.
const LETTER: [f64; 4] = [0.0, 0.0, 612.0, 792.0];

/// A normalised rectangle from an array of four numbers.
fn rect_of(doc: &PdfDocument, o: &PdfObj) -> Result<Option<[f64; 4]>, EngineError> {
    let a = doc.resolve(o)?;
    let Some([a, b, c, d, ..]) = a.as_array() else { return Ok(None) };
    // All four entries must be numbers; the corners may come in any order
    let mut n = [0.0; 4];
    for (to, from) in n.iter_mut().zip([a, b, c, d]) {
        let Some(v) = doc.resolve(from)?.number() else { return Ok(None) };
        *to = v;
    }
    // Normalised to lower-left and upper-right
    let [x0, y0, x1, y1] = n;
    Ok(Some([x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)]))
}

/// Attributes passed down the tree.
#[derive(Clone, Default)]
struct Inherited {
    resources: PdfObj,
    media: PdfObj,
    crop: PdfObj,
    rotate: PdfObj,
}

impl Inherited {
    /// Attributes defined on this node override what its ancestors passed down.
    fn under(&self, node: &PdfDict) -> Self {
        // An entry that is null or absent is inherited
        let pick = |key: &str, above: &PdfObj| {
            let own = entry(node, key);
            if own.is_null() { above.clone() } else { own.clone() }
        };
        // Only these four attributes are inheritable
        Self {
            resources: pick("Resources", &self.resources),
            media: pick("MediaBox", &self.media),
            crop: pick("CropBox", &self.crop),
            rotate: pick("Rotate", &self.rotate),
        }
    }
}

/// The walk over the tree.
struct Walk<'a> {
    doc: &'a PdfDocument,
    max_pages: usize,
    pages: Vec<PdfPageInfo>,
    seen: HashSet<i64>,
    truncated: bool,
}

impl Walk<'_> {
    fn visit(&mut self, node: &Arc<PdfDict>, num: i64, above: &Inherited, depth: u32) -> Result<(), EngineError> {
        if depth > MAX_TREE_DEPTH || self.truncated {
            return Ok(());
        }
        let here = above.under(node);
        // A node with /Kids is intermediate; anything else is a page (damaged trees omit /Type)
        let kids = self.doc.resolve(entry(node, "Kids"))?;
        let Some(kids) = kids.as_array() else {
            // The leaf cap bounds how many pages are built (the caller reports truncation)
            if self.pages.len() >= self.max_pages {
                self.truncated = true;
            } else {
                self.pages.push(make_page(self.doc, node.clone(), num, &here)?);
            }
            return Ok(());
        };
        // Kids are walked in order, which is the page order
        for kid in kids {
            let kid_num = match kid {
                PdfObj::Ref(r) => r.num,
                _ => -1,
            };
            // A node reached twice (a cycle or a shared subtree) is visited once
            if kid_num >= 0 && !self.seen.insert(kid_num) {
                continue;
            }
            if let Some(dict) = self.doc.dict(kid)? {
                self.visit(&dict, kid_num, &here, depth.saturating_add(1))?;
            }
            if self.truncated {
                break;
            }
        }
        Ok(())
    }
}

/// The pages in order, and whether the cap cut the walk short.
pub fn collect_pages(doc: &PdfDocument, max_pages: u32) -> Result<(Vec<PdfPageInfo>, bool), EngineError> {
    // Catalog → /Pages is the root of the tree
    let trailer = doc.trailer();
    let root = match doc.dict(entry(&trailer, "Root"))? {
        Some(catalog) => doc.dict(entry(&catalog, "Pages"))?,
        None => None,
    };
    // Both walks below stop at the same cap
    let max_pages = usize::try_from(max_pages).unwrap_or(usize::MAX);
    let mut walk = Walk { doc, max_pages, pages: Vec::new(), seen: HashSet::new(), truncated: false };
    if let Some(root) = root {
        walk.visit(&root, -1, &Inherited::default(), 0)?;
    }
    let Walk { mut pages, truncated, .. } = walk;
    // A broken page tree: fall back to every object that says it is a page, in object-number order
    if pages.is_empty() {
        for num in doc.object_numbers() {
            if pages.len() >= max_pages {
                break;
            }
            let Some(d) = doc.dict(&PdfObj::Ref(PdfRef { num, gen_num: 0 }))? else { continue };
            if doc.name(&d, "Type")?.as_deref() == Some("Page") {
                // Without a tree a page only has its own attributes
                let own = Inherited::default().under(&d);
                pages.push(make_page(doc, d, num, &own)?);
            }
        }
        if !pages.is_empty() {
            doc.warn(WarningCode::Repaired);
        }
    }
    Ok((pages, truncated))
}

/// Builds the page record: boxes, rotation, user unit, size and the base matrix.
fn make_page(doc: &PdfDocument, dict: Arc<PdfDict>, num: i64, inh: &Inherited) -> Result<PdfPageInfo, EngineError> {
    // The media box defaults to Letter; the crop box to the media box, and is clipped to it
    let mut media = rect_of(doc, &inh.media)?.unwrap_or(LETTER);
    if media[2] - media[0] < 1.0 || media[3] - media[1] < 1.0 {
        media = LETTER;
    }
    let mut crop_box = media;
    if let Some(crop) = rect_of(doc, &inh.crop)? {
        let c = [media[0].max(crop[0]), media[1].max(crop[1]), media[2].min(crop[2]), media[3].min(crop[3])];
        if c[2] - c[0] >= 1.0 && c[3] - c[1] >= 1.0 {
            crop_box = c;
        }
    }
    // /Rotate: only multiples of 90 count; others read as 0
    let turns = doc.resolve(&inh.rotate)?.number().unwrap_or(0.0);
    let degrees = ((turns.trunc() % 360.0) + 360.0) % 360.0;
    let rotate: u16 = if degrees % 90.0 == 0.0 { degrees as u16 } else { 0 };
    // /UserUnit: the page's own entry from 1 up to 75,000; anything else is 1
    let unit = doc.num(&dict, "UserUnit")?;
    let u = unit.filter(|v| (1.0..=MAX_USER_UNIT).contains(v)).unwrap_or(1.0);
    let [x0, y0, x1, y1] = crop_box;
    let (bw, bh) = ((x1 - x0) * u, (y1 - y0) * u);
    // User space → points with the origin at the top left of the displayed page
    let matrix = match rotate {
        90 => [0.0, u, u, 0.0, -y0 * u, -x0 * u],
        180 => [-u, 0.0, 0.0, u, x1 * u, -y0 * u],
        270 => [0.0, -u, -u, 0.0, y1 * u, x1 * u],
        _ => [u, 0.0, 0.0, -u, -x0 * u, y1 * u],
    };
    let swap = rotate == 90 || rotate == 270;
    let (width, height) = if swap { (bh, bw) } else { (bw, bh) };
    let resources = doc.dict(&inh.resources)?;
    Ok(PdfPageInfo { dict, num, resources, crop_box, rotate, user_unit: u, width, height, matrix })
}

/// Most content streams of one page, annotations looked at and highlight quadrilaterals drawn.
const MAX_CONTENT_STREAMS: usize = 4096;
const MAX_ANNOTATIONS: usize = 20_000;
const MAX_QUADS: usize = 2000;

/// The object numbers of the optional-content groups that are off when the file opens.
///
/// # Errors
/// A typed error from loading the properties.
pub fn hidden_groups(doc: &PdfDocument) -> Result<HashSet<i64>, EngineError> {
    let mut out = HashSet::new();
    let trailer = doc.trailer();
    // The default configuration /D of the optional-content properties decides
    let Some(root) = doc.dict(entry(&trailer, "Root"))? else { return Ok(out) };
    let Some(properties) = doc.dict(entry(&root, "OCProperties"))? else { return Ok(out) };
    let Some(config) = doc.dict(entry(&properties, "D"))? else { return Ok(out) };
    // Groups are named by reference: only the object numbers are kept
    let refs = |key: &str, d: &PdfDict| -> Result<Vec<i64>, EngineError> {
        let value = doc.resolve(entry(d, key))?;
        let numbers = value.as_array().into_iter().flatten().filter_map(|x| match x {
            PdfObj::Ref(r) => Some(r.num),
            _ => None,
        });
        Ok(numbers.collect())
    };
    // BaseState OFF turns every group off except those in /ON; otherwise only /OFF groups are off
    if doc.name(&config, "BaseState")?.as_deref() == Some("OFF") {
        let on: HashSet<i64> = refs("ON", &config)?.into_iter().collect();
        out.extend(refs("OCGs", &properties)?.into_iter().filter(|n| !on.contains(n)));
    }
    out.extend(refs("OFF", &config)?);
    Ok(out)
}

/// The decoded content streams of a page, joined with line feeds; a damaged one is skipped.
fn page_content(doc: &PdfDocument, page: &PdfPageInfo, max_bytes: usize) -> Result<Vec<u8>, EngineError> {
    let contents = doc.resolve(entry(&page.dict, "Contents"))?;
    let mut streams = Vec::new();
    // One stream or an array of streams
    match &contents {
        PdfObj::Stream(s) => streams.push(s.clone()),
        PdfObj::Array(items) => {
            // A bounded number of parts is looked at
            for item in items.iter().take(MAX_CONTENT_STREAMS) {
                if let PdfObj::Stream(s) = doc.resolve(item)? {
                    streams.push(s);
                }
            }
        }
        _ => {}
    }
    let mut out = Vec::new();
    for stream in streams {
        // The total is bounded: what is left of it caps the next stream
        let Ok(bytes) = doc.bytes_up_to(&stream, max_bytes.saturating_sub(out.len())) else {
            doc.warn(WarningCode::PartMissing);
            continue;
        };
        if out.len().saturating_add(bytes.len()).saturating_add(1) > max_bytes {
            break;
        }
        out.extend(bytes);
        // A token may not span two streams
        out.push(b'\n');
    }
    Ok(out)
}

/// A page after interpretation: what to paint and where its glyphs are.
pub struct InterpretedPage {
    pub display: PageDisplay,
    pub glyphs: Vec<PlacedGlyph>,
}

/// Interprets a page: its content, then its annotation appearances.
///
/// # Errors
/// Cancellation, or a typed error from a broken page.
pub fn interpret_page(ctx: &mut InterpContext, page: &PdfPageInfo) -> Result<InterpretedPage, EngineError> {
    let doc = ctx.doc;
    let limits = doc.limits();
    let mut budget = Budget::new(limits.max_operators, limits.max_page_bytes);
    let content = page_content(doc, page, limits.max_page_bytes)?;
    // The page content runs first; its ops and glyphs are the base of the result
    let mut main = Interpreter::new(ctx, page.matrix, &mut budget, 0);
    main.run(&content, page.resources.clone())?;
    let (mut ops, mut glyphs) = (std::mem::take(&mut main.ops), std::mem::take(&mut main.glyphs));
    // Annotations draw after the page content, each from its normal appearance stream
    // Each annotation gets a fresh interpreter but the same budget
    for annotation in annotations(doc, page)? {
        if budget.stopped {
            break;
        }
        let mut sub = Interpreter::new(ctx, page.matrix, &mut budget, 0);
        let result = draw_annotation(doc, &mut sub, page, &annotation);
        ops.append(&mut sub.ops);
        glyphs.append(&mut sub.glyphs);
        match result {
            Ok(()) => {}
            Err(EngineError::Cancelled) => return Err(EngineError::Cancelled),
            Err(_) => doc.warn(WarningCode::ObjectNotDrawn),
        }
    }
    Ok(InterpretedPage { display: PageDisplay { width: page.width, height: page.height, ops }, glyphs })
}

/// The annotations that are shown: not hidden, not popups.
fn annotations(doc: &PdfDocument, page: &PdfPageInfo) -> Result<Vec<Arc<PdfDict>>, EngineError> {
    let list = doc.resolve(entry(&page.dict, "Annots"))?;
    let mut out = Vec::new();
    // The list is bounded
    for item in list.as_array().into_iter().flatten().take(MAX_ANNOTATIONS) {
        let Some(d) = doc.dict(item)? else { continue };
        let flags = vd_engine_base::js::to_i32(doc.num(&d, "F")?.unwrap_or(0.0));
        // Hidden (bit 2) and NoView (bit 6) are not shown; popups have no appearance of their own
        if flags & (2 | 32) != 0 || doc.name(&d, "Subtype")?.as_deref() == Some("Popup") {
            continue;
        }
        out.push(d);
    }
    Ok(out)
}

/// The normal appearance stream: /AP /N, or the state of /N chosen by /AS.
fn appearance_of(doc: &PdfDocument, annotation: &PdfDict) -> Result<Option<Arc<PdfStream>>, EngineError> {
    let Some(ap) = doc.dict(entry(annotation, "AP"))? else { return Ok(None) };
    Ok(match doc.resolve(entry(&ap, "N"))? {
        // A stream is the appearance itself
        PdfObj::Stream(s) => Some(s),
        // Checkboxes and radio buttons keep one appearance per state
        PdfObj::Dict(states) => match doc.name(annotation, "AS")? {
            Some(state) => match doc.resolve(entry(&states, &state))? {
                PdfObj::Stream(s) => Some(s),
                _ => None,
            },
            None => None,
        },
        _ => None,
    })
}

/// Draws one annotation: its appearance fitted into /Rect (ISO 32000-2 §12.5.5), or a Highlight from its quads.
fn draw_annotation(
    doc: &PdfDocument,
    it: &mut Interpreter,
    page: &PdfPageInfo,
    annotation: &PdfDict,
) -> Result<(), EngineError> {
    let Some(rect) = rect_of(doc, entry(annotation, "Rect"))? else { return Ok(()) };
    let [left, bottom, right, top] = rect;
    let Some(appearance) = appearance_of(doc, annotation)? else {
        if doc.name(annotation, "Subtype")?.as_deref() == Some("Highlight") {
            draw_highlight(doc, it, page, annotation)?;
        }
        return Ok(());
    };
    // Algorithm 8.1: the appearance's /BBox through its /Matrix, then that box onto /Rect
    let [x0, y0, x1, y1] =
        rect_of(doc, entry(&appearance.dict, "BBox"))?.unwrap_or([0.0, 0.0, right - left, top - bottom]);
    // The appearance matrix, identity unless six numbers
    let matrix: Option<Vec<f64>> =
        doc.array(&appearance.dict, "Matrix")?.map(|a| a.iter().take(7).map(|x| x.number().unwrap_or(0.0)).collect());
    let matrix: Matrix = matrix.and_then(|m| <[f64; 6]>::try_from(m).ok()).unwrap_or(IDENTITY);
    let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| apply_matrix(&matrix, x, y));
    let (xs, ys) = (corners.map(|c| c.0), corners.map(|c| c.1));
    let low = |v: [f64; 4]| v.into_iter().fold(f64::INFINITY, f64::min);
    let high = |v: [f64; 4]| v.into_iter().fold(f64::NEG_INFINITY, f64::max);
    let (tx0, tx1, ty0, ty1) = (low(xs), high(xs), low(ys), high(ys));
    // Scale from the transformed box to the rectangle
    let sx = if tx1 - tx0 > 1e-9 { (right - left) / (tx1 - tx0) } else { 1.0 };
    let sy = if ty1 - ty0 > 1e-9 { (top - bottom) / (ty1 - ty0) } else { 1.0 };
    // A box collapsed to a line shows nothing
    if !(right - left > 0.0 && top - bottom > 0.0) {
        return Ok(());
    }
    let fit: Matrix = [sx, 0.0, 0.0, sy, left - tx0 * sx, bottom - ty0 * sy];
    it.draw_form(&appearance, multiply(&fit, &page.matrix), page.resources.clone())
}

/// A Highlight without an appearance: its quadrilaterals filled with the annotation colour, multiplied onto the page.
fn draw_highlight(
    doc: &PdfDocument,
    it: &mut Interpreter,
    page: &PdfPageInfo,
    annotation: &PdfDict,
) -> Result<(), EngineError> {
    let numbers = |key: &str, most: usize| -> Result<Option<Vec<f64>>, EngineError> {
        let array = doc.array(annotation, key)?;
        Ok(array.map(|a| a.iter().take(most).map(|x| x.number().unwrap_or(0.0)).collect()))
    };
    let quads = numbers("QuadPoints", MAX_QUADS * 8)?.unwrap_or_default();
    // The colour is /C, default yellow
    let byte = |v: f64| vd_engine_base::js::round(v * 255.0).clamp(0.0, 255.0) as u8;
    let rgb = match numbers("C", 3)?.as_deref() {
        Some(&[r, g, b]) => [byte(r), byte(g), byte(b)],
        _ => [255, 255, 0],
    };
    // Eight numbers per quadrilateral in a Z shape: points 1, 2, 4, 3 walk the outline
    for &[x1, y1, x2, y2, x3, y3, x4, y4] in quads.as_chunks::<8>().0 {
        let points = [(x1, y1), (x2, y2), (x4, y4), (x3, y3)].map(|(x, y)| apply_matrix(&page.matrix, x, y));
        let [p0, p1, p2, p3] = points;
        let mut path = PdfPath::default();
        path.move_to(p0.0, p0.1);
        // The outline walks the four points and closes
        for p in [p1, p2, p3] {
            path.line_to(p.0, p.1);
        }
        path.close();
        let kind = OpKind::Fill { path: Arc::new(path), even_odd: false, paint: Paint::Rgb(rgb) };
        it.ops.push(DisplayOp { clip: None, alpha: 1.0, blend: BlendMode::Multiply, mask: None, kind });
    }
    Ok(())
}

// ---- links and destinations ------------------------------------------------------------------------------------

/// Named destinations chain at most this deep; name trees are followed this deep and this wide.
const MAX_DEST_CHAIN: u32 = 4;
const MAX_NAME_DEPTH: u32 = 32;
const MAX_NAME_KIDS: usize = 4096;
/// Name-tree entries looked at by one resolver (one outline, or one page's links). A limit v1.0 lacks: without it
/// thousands of links each search a huge tree again.
pub const MAX_NAME_STEPS: usize = 20_000_000;
/// Longest /URI kept, in bytes; a longer link is dropped. A limit v1.0 lacks: many links may name one huge string.
pub const MAX_URL_BYTES: usize = 8192;

/// Name-tree nodes met by one lookup. By address, so a tree of many thousand nodes costs one probe per node; `kept`
/// holds the nodes so no address is reused.
#[derive(Default)]
struct SeenNodes {
    addresses: HashSet<usize>,
    kept: Vec<Arc<PdfDict>>,
}

impl SeenNodes {
    /// Notes the node; `false` when it was met before.
    fn insert(&mut self, node: &Arc<PdfDict>) -> bool {
        // A shared node has one address, whichever parent names it
        let new = self.addresses.insert(Arc::as_ptr(node) as usize);
        if new {
            self.kept.push(node.clone());
        }
        new
    }
}

/// Resolves destinations to page indexes.
pub struct Destinations<'a> {
    doc: &'a PdfDocument,
    /// Page object number → page index.
    pages: &'a HashMap<i64, u32>,
    /// Name-tree entries that may still be looked at.
    steps: Cell<usize>,
}

impl<'a> Destinations<'a> {
    #[must_use]
    pub fn new(doc: &'a PdfDocument, pages: &'a HashMap<i64, u32>) -> Self {
        Self { doc, pages, steps: Cell::new(MAX_NAME_STEPS) }
    }

    /// The page of a destination given as an array, a name, a string, or a dictionary with /D.
    ///
    /// # Errors
    /// A typed error from loading a named destination.
    pub fn resolve(&self, o: &PdfObj) -> Result<Option<u32>, EngineError> {
        self.resolve_at(o, 0)
    }

    /// The depth bound stops names that chain back to themselves.
    fn resolve_at(&self, o: &PdfObj, depth: u32) -> Result<Option<u32>, EngineError> {
        if depth > MAX_DEST_CHAIN {
            return Ok(None);
        }
        let deeper = depth.saturating_add(1);
        match self.doc.resolve(o)? {
            // `[page /Fit …]`: only a reference to a page object of this document counts
            PdfObj::Array(a) => Ok(match a.first() {
                Some(PdfObj::Ref(r)) => self.pages.get(&r.num).copied(),
                _ => None,
            }),
            PdfObj::Dict(d) => self.resolve_at(entry(&d, "D"), deeper),
            PdfObj::Name(name) => self.named(&name, depth),
            // One character per byte, as names are kept
            PdfObj::String(bytes) => self.named(&latin1(&bytes), depth),
            _ => Ok(None),
        }
    }

    /// A named destination: the catalog's /Dests dictionary, then the /Names /Dests name tree.
    fn named(&self, name: &str, depth: u32) -> Result<Option<u32>, EngineError> {
        let trailer = self.doc.trailer();
        let Some(catalog) = self.doc.dict(entry(&trailer, "Root"))? else { return Ok(None) };
        let deeper = depth.saturating_add(1);
        // The old-style dictionary maps names straight to destinations
        if let Some(dests) = self.doc.dict(entry(&catalog, "Dests"))? {
            let direct = entry(&dests, name);
            if !direct.is_null() {
                return self.resolve_at(direct, deeper);
            }
        }
        let Some(names) = self.doc.dict(entry(&catalog, "Names"))? else { return Ok(None) };
        let Some(tree) = self.doc.dict(entry(&names, "Dests"))? else { return Ok(None) };
        // Names are one byte per character, so comparing bytes orders them as v1.0 does
        let key: Vec<u8> = name.chars().map(|c| u8::try_from(c).unwrap_or(u8::MAX)).collect();
        let found = self.search_tree(&tree, &key, 0, &mut SeenNodes::default())?;
        if found.is_null() { Ok(None) } else { self.resolve_at(&found, deeper) }
    }

    /// Takes one step of the budget; `false` when it is spent.
    fn step(&self) -> bool {
        let left = self.steps.get();
        self.steps.set(left.saturating_sub(1));
        left > 0
    }

    /// Searches a name tree: /Names pairs at the leaves, /Kids with /Limits inside. `Null` when absent.
    fn search_tree(
        &self,
        node: &Arc<PdfDict>,
        key: &[u8],
        depth: u32,
        seen: &mut SeenNodes,
    ) -> Result<PdfObj, EngineError> {
        // Depth and the nodes already met bound the walk over a tree that points back at itself
        if depth > MAX_NAME_DEPTH || !self.step() || !seen.insert(node) {
            return Ok(PdfObj::Null);
        }
        // A leaf holds (key, destination) pairs
        if let Some(pairs) = self.doc.resolve(entry(node, "Names"))?.as_array() {
            for [name, value] in pairs.as_chunks::<2>().0 {
                if !self.step() {
                    break;
                }
                if self.doc.resolve(name)?.as_string() == Some(key) {
                    return Ok(value.clone());
                }
            }
        }
        // An inner node holds children, each limited to a key range
        let kids = self.doc.resolve(entry(node, "Kids"))?;
        for kid in kids.as_array().into_iter().flatten().take(MAX_NAME_KIDS) {
            let Some(kid) = self.doc.dict(kid)? else { continue };
            // /Limits [lo hi] prune subtrees that cannot hold the key
            if let Some([low, high, ..]) = self.doc.resolve(entry(&kid, "Limits"))?.as_array() {
                let (low, high) = (self.doc.resolve(low)?, self.doc.resolve(high)?);
                if let (Some(low), Some(high)) = (low.as_string(), high.as_string())
                    && (key < low || key > high)
                {
                    continue;
                }
            }
            let found = self.search_tree(&kid, key, depth.saturating_add(1), seen)?;
            if !found.is_null() {
                return Ok(found);
            }
        }
        Ok(PdfObj::Null)
    }
}

/// One character per byte.
fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

/// The link regions of a page: /Link annotations with a URI or a destination in this document.
///
/// # Errors
/// A typed error from loading an annotation.
pub fn page_links(doc: &PdfDocument, page: &PdfPageInfo, dests: &Destinations) -> Result<Vec<LinkRegion>, EngineError> {
    let mut out = Vec::new();
    for annotation in annotations(doc, page)? {
        if doc.name(&annotation, "Subtype")?.as_deref() != Some("Link") {
            continue;
        }
        let Some([x0, y0, x1, y1]) = rect_of(doc, entry(&annotation, "Rect"))? else { continue };
        // Links with no usable target (remote files, launches, scripts) are not offered at all
        let Some(target) = link_target(doc, &annotation, dests)? else { continue };
        // User space → the bounding box in page space
        let (p0, p1) = (apply_matrix(&page.matrix, x0, y0), apply_matrix(&page.matrix, x1, y1));
        let (x, y) = (p0.0.min(p1.0), p0.1.min(p1.1));
        let rect = RectPt { x, y, w: (p1.0 - p0.0).abs(), h: (p1.1 - p0.1).abs() };
        out.push(LinkRegion { rect, target });
    }
    Ok(out)
}

/// Only URI and GoTo actions (and /Dest) are honoured; every other action is dropped. The target is data only.
fn link_target(
    doc: &PdfDocument,
    annotation: &PdfDict,
    dests: &Destinations,
) -> Result<Option<LinkTarget>, EngineError> {
    let page = |found: Option<u32>| found.map(|page| LinkTarget::Page { page });
    // An /A action wins over /Dest
    if let Some(action) = doc.dict(entry(annotation, "A"))? {
        return Ok(match doc.name(&action, "S")?.as_deref() {
            Some("URI") => {
                let uri = doc.resolve(entry(&action, "URI"))?;
                let uri = uri.as_string().filter(|u| u.len() <= MAX_URL_BYTES);
                uri.map(|u| LinkTarget::Url { url: text_of(u) })
            }
            Some("GoTo") => page(dests.resolve(entry(&action, "D"))?),
            _ => None,
        });
    }
    // Without an action, /Dest is a direct destination; an absent one resolves to nothing
    Ok(page(dests.resolve(entry(annotation, "Dest"))?))
}
