//! Nodes that carry stored outlines and stored text, as only the Figma reader makes them (P3-07): the model is built
//! here by hand and drawn against what v1.0 drew for the same one (`data/generate-stored.ts`).
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use common::*;
use serde_json::{Value, json};
use vd_contracts::CancelToken;
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::image::PictureCache;
use vd_engine_design::model::{
    DDocument, DNode, DPath, DStoredLine, DStoredPart, DStoredText, NodeSource, NodeTable, id_key, read_document,
};
use vd_engine_design::{DesignDeps, create_design_handle};
use vd_engine_pdf::geometry::PdfPath;
use vd_engine_vector::json::parse;
use vd_engine_vector::read::base64_decode;
use vd_test_support::images::{D5_LEVELS, compare_images};
use vd_test_support::oracle::differences;

/// Rectangles [x0, y0, x1, y1] as one path.
fn rings(list: &[[f64; 4]]) -> PdfPath {
    // Each rectangle is a subpath
    let mut p = PdfPath::default();
    // Clockwise from the first corner
    for &[x0, y0, x1, y1] in list {
        p.move_to(x0, y0);
        p.line_to(x1, y0);
        p.line_to(x1, y1);
        p.line_to(x0, y1);
        p.close();
    }
    p
}

fn stored_path(list: &[[f64; 4]], even_odd: bool) -> DPath {
    DPath { path: Arc::new(rings(list)), even_odd }
}

/// The document of `data/stored.json` with the stored members added.
fn model(doc: &Value) -> DDocument {
    // The nodes as the reader makes them
    let root = parse(&doc.to_string()).unwrap();
    let read = read_document(&root, Box::new(|_| Ok(None)), &CancelToken::default()).unwrap();
    let ids = doc["nodes"].as_object().unwrap().keys().map(|k| k.parse::<f64>().unwrap());
    let mut nodes: HashMap<u64, DNode> = ids.map(|id| (id_key(id), read.nodes.get(id).unwrap().clone())).collect();
    // Text parts: one in the node fills, one in its own
    let blue = nodes.values().find(|n| n.name == "stroked").unwrap().strokes.clone();
    let lines = vec![
        DStoredLine { text: "abc".into(), x: 0.0, y: 0.0, w: 30.0, h: 12.0, edges: vec![0.0, 10.0, 20.0, 30.0] },
        DStoredLine { text: "de".into(), x: 5.0, y: 14.0, w: 20.0, h: 12.0, edges: vec![] },
    ];
    let parts = vec![
        DStoredPart { path: rings(&[[0.0, 0.0, 40.0, 10.0]]), fills: None },
        DStoredPart { path: rings(&[[0.0, 15.0, 40.0, 25.0]]), fills: Some(blue) },
    ];
    let stored = DStoredText { parts, lines };
    // The same members as in the generator
    let hole = vec![stored_path(&[[0.0, 0.0, 60.0, 60.0], [15.0, 15.0, 45.0, 45.0]], true)];
    for n in nodes.values_mut() {
        match n.name.as_str() {
            "filled" | "boolean" | "inner" => n.fill_paths = Some(hole.clone()),
            "stroked" => {
                n.fill_paths = Some(hole.clone());
                let bars = [[-4.0, -4.0, 64.0, 4.0], [-4.0, 40.0, 30.0, 50.0]];
                n.stroke_paths = Some(bars.iter().map(|b| stored_path(&[*b], false)).collect());
            }
            "text" | "turned" => n.text.as_mut().unwrap().stored = Some(Box::new(stored.clone())),
            _ => {}
        }
    }
    // The same document over the changed nodes
    let table: Box<dyn NodeSource> = Box::new(NodeTable(nodes));
    DDocument { nodes: table, ..read }
}

// Written for P3-06: stored fill, stroke and glyph outlines are drawn as they are, with their runs
#[test]
fn f_fig_draws_stored_outlines_and_text_as_v1() {
    // What v1.0 drew
    let file: Value = serde_json::from_str(include_str!("data/stored.json")).unwrap();
    let deps =
        DesignDeps { fonts: Arc::new(FontDb::new()), pictures: Arc::new(Mutex::new(PictureCache::new(1 << 20))) };
    let h = create_design_handle(model(&file["doc"]), &limits(), deps);
    let b = render(h.as_ref(), 0, 1.0);
    let rgba = base64_decode(file["rgba"].as_str().unwrap(), 1 << 24).unwrap();
    let expected = vd_contracts::Bitmap { width: 200, height: 200, rgba: rgba.into() };
    assert_eq!(compare_images(&expected, &b, D5_LEVELS).percent(), 0.0);
    // Runs and warnings too
    let got = json!({ "runs": h.text_runs(0), "warnings": h.warnings() });
    assert_eq!(differences(&file["runs"], &got["runs"]), Vec::<String>::new());
    assert_eq!(differences(&file["warnings"], &got["warnings"]), Vec::<String>::new());
}
