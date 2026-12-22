//! The page tree (ISO 32000-2 §7.7.3) with inherited attributes, boxes, /Rotate and /UserUnit. Content streams,
//! annotations and links join this module with the interpreter.
// Ported: $SRC packages/engine-ts/src/pdf/page.ts
// Engine: $PDFCRAFT model::pages / Page::{crop, rotation, user_unit, view_matrix} (MAX_USER_UNIT 75,000),
// hayro-syntax page.rs (MAX_PAGE_TREE_DEPTH 256)

use std::collections::HashSet;
use std::sync::Arc;

use vd_contracts::{EngineError, WarningCode};

use crate::document::PdfDocument;
use crate::geometry::Matrix;
use crate::objects::{PdfDict, PdfObj, PdfRef, entry};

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
