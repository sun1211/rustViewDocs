//! Reading a `.figcraft` file: a zip holding `document.json` (and `images/<hash>`), or the bare JSON. Zip limits (entry
//! count, part and total size, compression ratio) come from the open limits through `OpcPackage`.
// Ported: $SRC packages/engine-ts/src/design/read.ts
// Engine: $FIGCRAFT format (read, Unpacked limits)

use std::cell::RefCell;

use vd_contracts::{CancelToken, EngineError, OpenLimits};
use vd_engine_base::js;
use vd_engine_base::package::opc::OpcPackage;
use vd_engine_vector::json;
use vd_engine_vector::model::num;

use crate::figma;
use crate::model::{DDocument, ImageBytes, read_document, str_of};

/// Newest file version this reader understands.
pub(crate) const MAX_VERSION: f64 = 1.0;

fn corrupt(reason: &str) -> EngineError {
    EngineError::CorruptDocument { reason: reason.to_owned() }
}

/// True when the bytes start a zip archive.
fn is_zip(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && bytes.starts_with(b"PK")
}

/// Only a plain hash names an image member.
fn is_hash(hash: &str) -> bool {
    (1..=128).contains(&hash.len()) && hash.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Reads a `FigCraft` or Figma file into the document model.
pub(crate) fn read_design_file(
    bytes: Vec<u8>,
    limits: &OpenLimits,
    cancel: &CancelToken,
) -> Result<DDocument, EngineError> {
    // A bare Figma canvas has its own reader
    if bytes.starts_with(figma::FIG_MAGIC) {
        return figma::read_fig_document(figma::Source::Bare(bytes), limits, cancel);
    }
    // 1. The JSON text: from the archive's `document.json`, or the bytes themselves
    let (json, package) = if is_zip(&bytes) {
        let length = bytes.len();
        let mut package = OpcPackage::open(bytes, *limits)?;
        // An archive with a canvas is a Figma file, whatever else it holds
        if package.has("canvas.fig") {
            return figma::read_fig_document(figma::Source::Zip(Box::new(package), length), limits, cancel);
        }
        let json = package.bytes("document.json")?.ok_or_else(|| corrupt("no document.json"))?;
        (json, Some(RefCell::new(package)))
    } else {
        (bytes.into(), None)
    };
    // 2. Anything that does not parse is not a FigCraft file; a leading byte-order mark is dropped
    let text = String::from_utf8_lossy(json.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&json));
    let root = json::parse(&text).map_err(|_| corrupt("not a FigCraft file"))?;
    drop(text);
    drop(json);
    // 3. The header: the format name and a version this reader knows
    if !root.is_object() || str_of(root.get("format"), "") != "figcraft" {
        return Err(corrupt("not a FigCraft file"));
    }
    let version = num(root.get("version"), 0.0);
    if version > MAX_VERSION {
        let format = format!("figcraft v{}", js::number_to_string(version));
        return Err(EngineError::UnsupportedFormat { format, legacy: false });
    }
    // 4. Images are read from the archive when asked, by their hash
    let image: ImageBytes = Box::new(move |hash| match &package {
        Some(p) if is_hash(hash) => p.borrow_mut().bytes(&format!("images/{hash}")),
        _ => Ok(None),
    });
    read_document(&root, image, cancel)
}
