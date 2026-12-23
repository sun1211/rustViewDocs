//! Bookmarks (ISO 32000-2 §12.3.3): the /Outlines tree as outline items that point at pages.
// Ported: $SRC packages/engine-ts/src/pdf/outline.ts

use std::collections::HashSet;
use std::sync::Arc;

use vd_contracts::{EngineError, OutlineItem, OutlineKind, OutlineTarget};
use vd_doc_rules::find::is_js_space;
use vd_doc_rules::outline::{FlatHeading, build_outline_tree};

use crate::document::PdfDocument;
use crate::objects::{PdfDict, entry, text_of};
use crate::page::Destinations;

/// Bookmarks one document may list, and the nesting depth followed.
const MAX_ITEMS: usize = 20_000;
const MAX_DEPTH: u32 = 32;
/// Bytes of a title that are read: many items may name one huge string. A limit v1.0 lacks.
pub const MAX_TITLE_BYTES: usize = 8192;

/// The walk over /First (children) and /Next (siblings).
struct Walk<'a, 'd> {
    doc: &'a PdfDocument,
    dests: &'a Destinations<'d>,
    flat: Vec<FlatHeading>,
    /// Items met, by address; `kept` holds them so no address is reused.
    seen: HashSet<usize>,
    kept: Vec<Arc<PdfDict>>,
}

impl Walk<'_, '_> {
    /// Siblings are followed in a loop, children one level deeper.
    fn visit(&mut self, first: Option<Arc<PdfDict>>, level: u32) -> Result<(), EngineError> {
        // The count bound holds even when nothing is added
        let mut node = first;
        // Each turn takes one sibling
        for _ in 0..MAX_ITEMS {
            let Some(item) = node else { break };
            // An item reached twice (a /Next or /First cycle) ends the walk of this list
            if self.flat.len() >= MAX_ITEMS || !self.seen.insert(Arc::as_ptr(&item) as usize) {
                break;
            }
            self.kept.push(item.clone());
            let title = self.title(&item)?;
            let target = OutlineTarget { kind: OutlineKind::Page, index: self.page_of(&item)?.unwrap_or(0) };
            self.flat.push(FlatHeading { title, level, target });
            if level < MAX_DEPTH {
                self.visit(self.doc.dict(entry(&item, "First"))?, level.saturating_add(1))?;
            }
            node = self.doc.dict(entry(&item, "Next"))?;
        }
        Ok(())
    }

    /// The title with white space collapsed; an empty one shows as a dash.
    fn title(&self, item: &PdfDict) -> Result<String, EngineError> {
        let value = self.doc.resolve(entry(item, "Title"))?;
        let bytes = value.as_string().unwrap_or_default();
        let text = text_of(bytes.get(..MAX_TITLE_BYTES).unwrap_or(bytes));
        // Runs of white space become one space, none at either end
        let words: Vec<&str> = text.split(is_js_space).filter(|w| !w.is_empty()).collect();
        Ok(if words.is_empty() { "\u{2013}".to_owned() } else { words.join(" ") })
    }

    /// The page of a bookmark: /Dest, or the destination of a GoTo action.
    fn page_of(&self, item: &PdfDict) -> Result<Option<u32>, EngineError> {
        // /Dest wins over an action
        let dest = entry(item, "Dest");
        if !dest.is_null() {
            return self.dests.resolve(dest);
        }
        // No other action is followed
        match self.doc.dict(entry(item, "A"))? {
            Some(action) if self.doc.name(&action, "S")?.as_deref() == Some("GoTo") => {
                self.dests.resolve(entry(&action, "D"))
            }
            _ => Ok(None),
        }
    }
}

/// Reads the bookmark tree of the document.
///
/// # Errors
/// A typed error from loading an object of the tree.
pub fn read_outline(doc: &PdfDocument, dests: &Destinations) -> Result<Vec<OutlineItem>, EngineError> {
    // No /Outlines in the catalog means no bookmarks
    let trailer = doc.trailer();
    let Some(catalog) = doc.dict(entry(&trailer, "Root"))? else { return Ok(Vec::new()) };
    let Some(root) = doc.dict(entry(&catalog, "Outlines"))? else { return Ok(Vec::new()) };
    let mut walk = Walk { doc, dests, flat: Vec::new(), seen: HashSet::new(), kept: Vec::new() };
    walk.visit(doc.dict(entry(&root, "First"))?, 1)?;
    Ok(build_outline_tree(&walk.flat))
}
