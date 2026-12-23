//! A small writer of Figma `.fig` files for tests: a kiwi schema with the definitions the viewer reads (a reduced copy
//! of Figma's own), a message encoder for it, and the container (header, deflate or zstd chunks, zip with `meta.json`
//! and images). The files are written from the format description, not exported by Figma.
// Ported: $SRC packages/engine-ts/test/fixtures/figma.ts

use serde_json::{Value, json};

use super::{with, zip};

/// One definition: its name, kind (0 enum, 1 struct, 2 message) and fields as `name:type` words; `[]` is an array and
/// enum members are bare names.
pub struct Def<'a> {
    pub name: &'a str,
    pub kind: u8,
    pub fields: &'a str,
}

const fn def<'a>(name: &'a str, kind: u8, fields: &'a str) -> Def<'a> {
    Def { name, kind, fields }
}

/// The definitions, in the order they are written.
pub const DEFS: &[Def<'static>] = &[
    def("MessageType", 0, "JOIN_START NODE_CHANGES"),
    def(
        "NodeType",
        0,
        "NONE DOCUMENT CANVAS FRAME ROUNDED_RECTANGLE TEXT INSTANCE SYMBOL VECTOR BOOLEAN_OPERATION SECTION VARIABLE",
    ),
    def("Phase", 0, "CREATED REMOVED"),
    def("BlendMode", 0, "PASS_THROUGH NORMAL MULTIPLY HUE"),
    def("PaintType", 0, "SOLID GRADIENT_LINEAR GRADIENT_RADIAL IMAGE"),
    def("EffectType", 0, "DROP_SHADOW INNER_SHADOW FOREGROUND_BLUR BACKGROUND_BLUR GRAIN"),
    def("Winding", 0, "NONZERO ODD"),
    def("PropField", 0, "VISIBLE TEXT_DATA OVERRIDDEN_SYMBOL_ID"),
    def("GUID", 1, "sessionID:uint localID:uint"),
    def("Vector", 1, "x:float y:float"),
    def("Matrix", 1, "m00:float m01:float m02:float m10:float m11:float m12:float"),
    def("Color", 1, "r:float g:float b:float a:float"),
    def("ParentIndex", 2, "guid:GUID position:string"),
    def("Stop", 1, "color:Color position:float"),
    def("ImageRef", 2, "hash:byte[] dataBlob:uint"),
    def(
        "Paint",
        2,
        "type:PaintType color:Color opacity:float visible:bool blendMode:BlendMode stops:Stop[] transform:Matrix \
         image:ImageRef imageScaleMode:string",
    ),
    def("Effect", 2, "type:EffectType color:Color offset:Vector radius:float spread:float visible:bool"),
    def("Path", 2, "windingRule:Winding commandsBlob:uint"),
    def("Blob", 2, "bytes:byte[]"),
    def("GUIDPath", 2, "guids:GUID[]"),
    def("TextData", 2, "characters:string characterStyleIDs:uint[]"),
    def("Glyph", 2, "commandsBlob:uint position:Vector fontSize:float firstCharacter:uint"),
    def(
        "Baseline",
        2,
        "position:Vector width:float lineY:float lineHeight:float firstCharacter:uint endCharacter:uint",
    ),
    def("DerivedTextData", 2, "glyphs:Glyph[] baselines:Baseline[] logicalIndexToCharacterOffsetMap:float[]"),
    def("FontName", 2, "family:string style:string"),
    def("PropRef", 2, "defID:GUID componentPropNodeField:PropField"),
    def("PropValue", 2, "boolValue:bool textValue:TextData guidValue:GUID"),
    def("PropAssignment", 2, "defID:GUID value:PropValue"),
    def("PropDef", 2, "id:GUID name:string parentPropDefId:GUID"),
    def("SymbolData", 2, "symbolID:GUID symbolOverrides:NodeChange[]"),
    def(
        "NodeChange",
        2,
        "guid:GUID phase:Phase parentIndex:ParentIndex type:NodeType name:string visible:bool opacity:float \
         blendMode:BlendMode mask:bool size:Vector transform:Matrix fillPaints:Paint[] strokePaints:Paint[] \
         strokeWeight:float effects:Effect[] cornerRadius:float fillGeometry:Path[] strokeGeometry:Path[] \
         symbolData:SymbolData derivedSymbolData:NodeChange[] overrideKey:GUID guidPath:GUIDPath overrideLevel:int \
         textData:TextData derivedTextData:DerivedTextData fontSize:float fontName:FontName \
         componentPropRefs:PropRef[] componentPropAssignments:PropAssignment[] componentPropDefs:PropDef[] \
         frameMaskDisabled:bool resizeToFit:bool internalOnly:bool backgroundColor:Color \
         dashPattern:float[] characterNames:string[]",
    ),
    def("Message", 2, "type:MessageType nodeChanges:NodeChange[] blobs:Blob[]"),
];

const BUILTIN: [&str; 6] = ["bool", "byte", "int", "uint", "float", "string"];

/// Seven bits a byte, low first.
pub fn var_uint(out: &mut Vec<u8>, mut v: u64) {
    // The high bit says another byte follows
    while v >= 128 {
        out.push((v % 128) as u8 | 128);
        v /= 128;
    }
    out.push(v as u8);
}

/// Zig-zag: the low bit is the sign.
fn var_int(out: &mut Vec<u8>, v: i64) {
    var_uint(out, if v < 0 { (-2 * v - 1) as u64 } else { 2 * v as u64 });
}

/// Zero is one byte; otherwise the float's bits rotated so that the exponent comes first.
fn var_float(out: &mut Vec<u8>, v: f64) {
    // As the reader rotates it back
    let rotated = (v as f32).to_bits().rotate_right(23);
    if rotated & 255 == 0 {
        out.push(0);
    } else {
        out.extend(rotated.to_le_bytes());
    }
}

/// A NUL-terminated string.
pub fn string(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(s.as_bytes());
    out.push(0);
}

fn members(d: &Def<'_>) -> Vec<(String, Option<String>, bool)> {
    // `name:type[]` words
    let one = |word: &str| match word.split_once(':') {
        Some((n, t)) => (n.to_owned(), Some(t.trim_end_matches("[]").to_owned()), t.ends_with("[]")),
        None => (word.to_owned(), None, false),
    };
    d.fields.split_whitespace().map(one).collect()
}

/// The binary schema of `defs`.
pub fn schema_bytes(defs: &[Def<'_>]) -> Vec<u8> {
    // The count of definitions, then each
    let mut out = Vec::new();
    var_uint(&mut out, defs.len() as u64);
    for d in defs {
        string(&mut out, d.name);
        out.push(d.kind);
        // Name, kind and field count
        let fields = members(d);
        var_uint(&mut out, fields.len() as u64);
        // Each field: name, type (a built-in is `!index`, a definition its index), array flag, id or value
        for (i, (name, ty, array)) in fields.iter().enumerate() {
            string(&mut out, name);
            let number = ty.as_ref().map_or(0, |t| match BUILTIN.iter().position(|b| b == t) {
                Some(at) => -(at as i64) - 1,
                None => defs.iter().position(|x| x.name == t).unwrap() as i64,
            });
            var_int(&mut out, number);
            out.push(u8::from(*array));
            var_uint(&mut out, i as u64 + u64::from(d.kind != 0));
        }
    }
    out
}

/// Writes one value of a type.
fn put(out: &mut Vec<u8>, ty: &str, v: &Value, array: bool) {
    if array {
        // A byte array is its bytes; any other array its count then its elements
        let list = v.as_array().unwrap();
        var_uint(out, list.len() as u64);
        for e in list {
            if ty == "byte" {
                out.push(e.as_u64().unwrap() as u8);
            } else {
                put(out, ty, e, false);
            }
        }
        return;
    }
    // Scalars write their own encoding
    // By the name of the type
    match ty {
        "bool" => out.push(u8::from(v.as_bool().unwrap())),
        "byte" => out.push(v.as_u64().unwrap() as u8),
        "int" => var_int(out, v.as_i64().unwrap()),
        "uint" => var_uint(out, v.as_u64().unwrap()),
        "float" => var_float(out, v.as_f64().unwrap()),
        "string" => string(out, v.as_str().unwrap()),
        _ => put_definition(out, ty, v),
    }
}

/// An enum by name, a struct by its fields in order, a message by tagged fields and a zero tag.
fn put_definition(out: &mut Vec<u8>, ty: &str, v: &Value) {
    // The definition names how it is written
    let d = DEFS.iter().find(|d| d.name == ty).unwrap();
    let fields = members(d);
    if d.kind == 0 {
        let name = v.as_str().unwrap();
        var_uint(out, fields.iter().position(|f| f.0 == name).unwrap() as u64);
        return;
    }
    // A misspelled field would silently test nothing
    let known = |k: &String| fields.iter().any(|f| &f.0 == k);
    assert!(v.as_object().unwrap().keys().all(known), "unknown field of {ty}: {v}");
    // In schema order
    for (i, (name, t, array)) in fields.iter().enumerate() {
        let t = t.as_deref().unwrap();
        match (v.get(name), d.kind) {
            (Some(value), 2) => {
                var_uint(out, i as u64 + 1);
                put(out, t, value, *array);
            }
            (value, 1) => put(out, t, value.unwrap(), *array),
            _ => {}
        }
    }
    if d.kind == 2 {
        out.push(0);
    }
}

/// The bytes of a message.
pub fn message_bytes(msg: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    put(&mut out, "Message", msg, false);
    out
}

/// One zstd block header: the last flag, the type (0 raw, 1 run of one byte) and the size.
pub fn zstd_block(out: &mut Vec<u8>, last: bool, kind: u32, size: u32) {
    let header = (size << 3) | (kind << 1) | u32::from(last);
    out.extend_from_slice(&header.to_le_bytes()[..3]);
}

/// A zstd frame holding the data in raw blocks.
pub fn zstd_raw(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x28, 0xb5, 0x2f, 0xfd];
    // Single segment with a 2-byte content size (the size less 256), or a 1-byte one below 256, or 4 bytes
    if data.len() < 256 {
        out.extend([0x20, data.len() as u8]);
    } else if data.len() < 65_792 {
        out.push(0x60);
        out.extend(((data.len() - 256) as u16).to_le_bytes());
    } else {
        out.push(0xa0);
        out.extend((data.len() as u32).to_le_bytes());
    }
    // Blocks of at most 128 KiB
    // Each block keeps its bytes as they are
    let blocks: Vec<&[u8]> = if data.is_empty() { vec![data] } else { data.chunks(131_072).collect() };
    for (i, block) in blocks.iter().enumerate() {
        zstd_block(&mut out, i + 1 == blocks.len(), 0, block.len() as u32);
        out.extend_from_slice(block);
    }
    out
}

/// A raw deflate stream.
pub fn deflate(data: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec(data, 6)
}

/// A canvas of the given magic and packed chunks.
pub fn canvas_of(magic: &str, chunks: &[&[u8]]) -> Vec<u8> {
    let mut out = [magic.as_bytes(), &[106, 0, 0, 0]].concat();
    // Each chunk behind its little-endian length
    for c in chunks {
        out.extend((c.len() as u32).to_le_bytes());
        out.extend_from_slice(c);
    }
    out
}

/// The canvas: `fig-kiwi`, the version and the deflated schema and message.
pub fn canvas_bytes(msg: &Value) -> Vec<u8> {
    canvas_of("fig-kiwi", &[&deflate(&schema_bytes(DEFS)), &deflate(&message_bytes(msg))])
}

/// A canvas with a raw schema and message of its own.
pub fn canvas_raw(schema: &[u8], message: &[u8]) -> Vec<u8> {
    canvas_of("fig-kiwi", &[&deflate(schema), &deflate(message)])
}

/// A `.fig` archive: `canvas.fig`, `meta.json`, a thumbnail and the images.
pub fn archive_of(canvas: &[u8], name: &str, images: &[(&str, &[u8])]) -> Vec<u8> {
    // The members a saved file has
    let meta = serde_json::to_vec(&json!({ "file_name": name })).unwrap();
    let names: Vec<String> = images.iter().map(|i| format!("images/{}", i.0)).collect();
    let mut parts: Vec<(&str, &[u8])> =
        vec![("canvas.fig", canvas), ("meta.json", &meta), ("thumbnail.png", &[137, 80, 78, 71])];
    parts.extend(names.iter().zip(images).map(|(n, i)| (n.as_str(), i.1)));
    zip(&parts, true)
}

/// The archive of a message, named "Test file".
pub fn fig_zip(msg: &Value) -> Vec<u8> {
    archive_of(&canvas_bytes(msg), "Test file", &[])
}

/// A guid in session 1.
pub fn g(id: u32) -> Value {
    json!({ "sessionID": 1, "localID": id })
}

/// A transform that moves a node to (x, y).
pub fn mat(x: f64, y: f64) -> Value {
    json!({ "m00": 1, "m01": 0, "m02": x, "m10": 0, "m11": 1, "m12": y })
}

/// A colour from 0..255 bytes.
pub fn col(r: u8, gr: u8, b: u8) -> Value {
    json!({ "r": f64::from(r) / 255.0, "g": f64::from(gr) / 255.0, "b": f64::from(b) / 255.0, "a": 1 })
}

/// A solid paint.
pub fn solid(r: u8, gr: u8, b: u8) -> Value {
    json!({ "type": "SOLID", "color": col(r, gr, b), "opacity": 1, "visible": true, "blendMode": "NORMAL" })
}

/// A node change: its id, parent (with the position among siblings), type and fields.
pub fn node(id: u32, parent: Option<u32>, kind: &str, position: &str, fields: Value) -> Value {
    let mut base = json!({ "guid": g(id), "phase": "CREATED", "type": kind, "name": format!("n{id}"),
        "visible": true, "opacity": 1, "transform": mat(0.0, 0.0) });
    // A node names its parent and its place among the siblings
    if let Some(p) = parent {
        base["parentIndex"] = json!({ "guid": g(p), "position": position });
    }
    with(base, fields)
}

/// A box node at (x, y).
pub fn boxed_at(id: u32, parent: u32, kind: &str, [x, y, w, h]: [f64; 4], position: &str, fields: Value) -> Value {
    let base = json!({ "transform": mat(x, y), "size": { "x": w, "y": h } });
    node(id, Some(parent), kind, position, with(base, fields))
}

/// A geometry blob of path commands: `[command, points...]`, 0 close, 1 move, 2 line, 3 quadratic, 4 cubic.
pub fn path_blob(commands: &[&[f32]]) -> Vec<u8> {
    let mut out = Vec::new();
    // Command bytes, each followed by its little-endian f32 points
    for c in commands {
        out.push(c[0] as u8);
        c[1..].iter().for_each(|v| out.extend(v.to_le_bytes()));
    }
    out
}

/// The blob of a rectangle path.
pub fn rect_path(w: f32, h: f32) -> Vec<u8> {
    path_blob(&[&[1.0, 0.0, 0.0], &[2.0, w, 0.0], &[2.0, w, h], &[2.0, 0.0, h], &[0.0]])
}

/// A message with node changes and blobs.
pub fn msg(nodes: &[Value], blobs: &[Vec<u8>]) -> Value {
    let blobs: Vec<Value> = blobs.iter().map(|b| json!({ "bytes": b })).collect();
    json!({ "type": "NODE_CHANGES", "nodeChanges": nodes, "blobs": blobs })
}

/// A document with one canvas ("Page 1", white) and the given nodes under it; node ids start at 10.
pub fn one_canvas(children: &[Value], blobs: &[Vec<u8>]) -> Value {
    // The document and its one canvas come first
    let mut nodes = vec![
        node(0, None, "DOCUMENT", "!", json!({ "name": "Document" })),
        node(1, Some(0), "CANVAS", "!", json!({ "name": "Page 1", "backgroundColor": col(255, 255, 255) })),
    ];
    nodes.extend_from_slice(children);
    msg(&nodes, blobs)
}

/// The bytes of one node change, for messages too large to build as values.
pub fn node_bytes(node: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    put(&mut out, "NodeChange", node, false);
    out
}

/// A message of node changes already written, and blobs.
pub fn assemble(nodes: &[Vec<u8>], blobs: &[Vec<u8>]) -> Vec<u8> {
    // Field 2 is the node changes, field 3 the blobs, then the zero tag
    let mut out = vec![2];
    var_uint(&mut out, nodes.len() as u64);
    nodes.iter().for_each(|n| out.extend_from_slice(n));
    out.push(3);
    var_uint(&mut out, blobs.len() as u64);
    // A blob is a message of one byte array
    for b in blobs {
        out.push(1);
        var_uint(&mut out, b.len() as u64);
        out.extend_from_slice(b);
        out.push(0);
    }
    out.push(0);
    out
}

/// The bare canvas of a message already written.
pub fn canvas_message(message: &[u8]) -> Vec<u8> {
    canvas_raw(&schema_bytes(DEFS), message)
}
