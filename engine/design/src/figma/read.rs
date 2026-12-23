//! Reading a Figma `.fig` file into the design model: the container and its message (decoded keeping only the node
//! fields the viewer uses), then a scene that makes design nodes when asked.
// Ported: $SRC packages/engine-ts/src/design/figma/read.ts
// Engine: $FIGCRAFT format (fig: import, decode_canvas, layer_budget)

use std::sync::{Arc, PoisonError};

use indexmap::IndexSet;
use vd_contracts::{CancelToken, EngineError, OpenLimits};

use super::container::{Source, read_fig_file};
use super::kiwi::Value;
use super::paints::Embedded;
use super::scene::Scene;
use super::values::list;
use crate::model::{DDocument, ImageBytes};

/// Most node changes one file may hold.
const MAX_CHANGES: usize = 2_000_000;

/// The fields of a node change the viewer reads; every other field is skipped while decoding.
const NODE_FIELDS: &[&str] = &[
    "guid",
    "phase",
    "parentIndex",
    "type",
    "name",
    "visible",
    "opacity",
    "blendMode",
    "mask",
    "size",
    "transform",
    "fillPaints",
    "strokePaints",
    "strokeWeight",
    "strokeAlign",
    "strokeCap",
    "strokeJoin",
    "dashPattern",
    "miterLimit",
    "borderStrokeWeightsIndependent",
    "borderTopWeight",
    "borderRightWeight",
    "borderBottomWeight",
    "borderLeftWeight",
    "effects",
    "cornerRadius",
    "rectangleTopLeftCornerRadius",
    "rectangleTopRightCornerRadius",
    "rectangleBottomRightCornerRadius",
    "rectangleBottomLeftCornerRadius",
    "rectangleCornerRadiiIndependent",
    "cornerSmoothing",
    "arcData",
    "count",
    "starInnerScale",
    "booleanOperation",
    "frameMaskDisabled",
    "resizeToFit",
    "fillGeometry",
    "strokeGeometry",
    "symbolData",
    "derivedSymbolData",
    "overriddenSymbolID",
    "overrideKey",
    "internalOnly",
    "backgroundColor",
    "backgroundOpacity",
    "backgroundEnabled",
    "fontSize",
    "fontName",
    "lineHeight",
    "letterSpacing",
    "textAlignHorizontal",
    "textAlignVertical",
    "textAutoResize",
    "textCase",
    "textDecoration",
    "textData",
    "derivedTextData",
    "componentPropDefs",
    "componentPropRefs",
    "componentPropAssignments",
    // Override and derived-layout rows are node changes themselves: they name their layer by its id path
    "guidPath",
    "overrideLevel",
];

/// Of the message its node changes and blobs, of each node change the fields above; everything below is kept whole.
fn keep(definition: &str, field: &str) -> bool {
    // By the name of the definition the schema gives
    match definition {
        "Message" => field == "nodeChanges" || field == "blobs",
        "NodeChange" => NODE_FIELDS.contains(&field),
        _ => true,
    }
}

/// Reads a Figma file into the document model.
pub(crate) fn read_fig_document(
    source: Source,
    limits: &OpenLimits,
    cancel: &CancelToken,
) -> Result<DDocument, EngineError> {
    // 1. The container and the decoded message
    let file = read_fig_file(source, limits, &keep, cancel)?;
    let changes = list(file.message.get("nodeChanges"));
    if changes.len() > MAX_CHANGES {
        return Err(EngineError::CorruptDocument { reason: "too many nodes".into() });
    }
    // 2. Blobs (outlines, glyphs, embedded images) by index
    let empty: Arc<[u8]> = Arc::from([]);
    let blob = |b: &Value| match b.get("bytes") {
        Some(Value::Bytes(bytes)) => bytes.clone(),
        _ => empty.clone(),
    };
    let blobs = list(file.message.get("blobs")).iter().map(blob).collect();
    // 3. The scene and its pages; screens are made when they are drawn
    let embedded = Embedded::default();
    let scene = Scene::new(blobs, changes, embedded.clone(), cancel)?;
    let name = file.name.clone().unwrap_or_default();
    let pages = scene.pages(&name, cancel)?;
    // The message is not needed any more: the scene holds its nodes
    let mut file = file;
    file.message = Value::Bool(false);
    let image: ImageBytes = Box::new(move |hash| {
        let kept = embedded.lock().unwrap_or_else(PoisonError::into_inner).get(hash).cloned();
        match kept {
            Some(bytes) => Ok(Some(bytes)),
            None => file.image(hash),
        }
    });
    Ok(DDocument { source: "fig", name, version: 0.0, pages, nodes: Box::new(scene), image, notes: IndexSet::new() })
}
