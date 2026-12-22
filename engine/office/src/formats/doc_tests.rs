//! Parts of the `.doc` reader the files of the corpus do not reach: tables, link fields, cropped and bitmap pictures.
// Test code: a broken expectation should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

use std::collections::{BTreeMap, HashSet};

use super::doc::{Builder, Props, Run};
use super::doc_pictures::doc_picture;
use crate::word::model::{Block, Inline};

/// A builder over the given paragraph runs, with no styles or fonts.
fn builder<'a>(paragraphs: Vec<Run<'a>>) -> Builder<'a> {
    // Everything else starts empty
    Builder {
        characters: Vec::new(),
        // No formatting tables beyond the paragraphs given
        paragraphs,
        styles: Vec::new(),
        fonts: Vec::new(),
        data: None,
        blocks: Vec::new(),
        inlines: Vec::new(),
        cell: Vec::new(),
        row: Vec::new(),
        rows: Vec::new(),
        fields: Vec::new(),
        // Counters and flags at rest
        deeper: 0,
        style: None,
        used: Vec::new(),
        named: HashSet::new(),
        skipped: 0,
        high: None,
    }
}

fn feed(builder: &mut Builder<'_>, text: &str) {
    for (at, unit) in text.encode_utf16().enumerate() {
        builder.unit(unit, u32::try_from(at).unwrap());
    }
}

#[test]
fn formats_doc_cell_and_row_marks_build_a_table() {
    // Characters 0 to 4 are cells; character 4 ends the row
    let cell = BTreeMap::from([(0x2416_u16, [1_u8].as_slice())]);
    let row_end = BTreeMap::from([(0x2416_u16, [1_u8].as_slice()), (0x2417, [1].as_slice())]);
    let mut b = builder(vec![
        Run { from: 0, to: 4, props: Props { istd: 0, sprms: cell } },
        Run { from: 4, to: 5, props: Props { istd: 0, sprms: row_end } },
    ]);
    feed(&mut b, "a\u{7}b\u{7}\u{7}");
    b.flush_table();
    // One row of two cells over an equal grid
    let [Block::Table(table)] = b.blocks.as_slice() else { panic!("no table") };
    assert_eq!((table.rows.len(), table.rows[0].cells.len(), table.grid.len()), (1, 2, 2));
}

#[test]
fn formats_doc_hyperlink_fields_link_their_result() {
    // Begin, instruction, separator, result, end
    let mut b = builder(Vec::new());
    feed(&mut b, "\u{13}HYPERLINK \"https://example.net/\"\u{14}there\u{15} after");
    // Without formatting runs each character is its own piece, so the pieces are joined by their link
    let mut linked = String::new();
    let mut plain = String::new();
    for inline in &b.inlines {
        if let Inline::Text { text, link, .. } = inline {
            match link.as_deref() {
                Some("https://example.net/") => linked.push_str(text),
                _ => plain.push_str(text),
            }
        }
    }
    // The instruction itself is not text
    assert_eq!((linked.as_str(), plain.as_str()), ("there", " after"));
}

/// A `PICF` of one inch square holding an inline shape and its BLIP store entry.
fn picture(crop_left: i32, blip_type: u16, blip_data: &[u8]) -> Vec<u8> {
    let rec = |verinst: u16, kind: u16, body: &[u8]| {
        let length = u32::try_from(body.len()).unwrap();
        [&verinst.to_le_bytes()[..], &kind.to_le_bytes(), &length.to_le_bytes(), body].concat()
    };
    // Two properties: BLIP number 1 and the crop from the left
    let table = [&0x4104_u16.to_le_bytes()[..], &1_u32.to_le_bytes(), &0x0102_u16.to_le_bytes()].concat();
    let shape = rec(0x000f, 0xf004, &rec(0x0023, 0xf00b, &[table, crop_left.to_le_bytes().to_vec()].concat()));
    // The entry's header is 36 bytes with no name; one identifier and a tag byte precede the image
    let blip = rec(0x0000, blip_type, &[&[0_u8; 17][..], blip_data].concat());
    let store = rec(0x0002, 0xf007, &[&[0_u8; 36][..], &blip].concat());
    let records = [shape, store].concat();
    let mut out = vec![0_u8; 0x44];
    out[..4].copy_from_slice(&u32::try_from(0x44 + records.len()).unwrap().to_le_bytes());
    out[4..8].copy_from_slice(&[0x44, 0, 0x64, 0]);
    // Goal 1440 twips each way, scale 1000 thousandths
    out[28..36].copy_from_slice(&[0xa0, 0x05, 0xa0, 0x05, 0xe8, 0x03, 0xe8, 0x03]);
    out.extend(records);
    out
}

#[test]
fn formats_doc_cropped_pictures_lose_the_cut_share() {
    // A quarter cut from the left, as 16.16 fixed point
    let found = doc_picture(&picture(0x4000, 0xf01e, b"\x89PNG"), 0).unwrap();
    assert!((found.w - 54.0).abs() < 1e-9 && (found.h - 72.0).abs() < 1e-9);
    assert!((found.crop.unwrap().l - 0.25).abs() < 1e-9);
}

#[test]
fn formats_doc_bitmap_pictures_get_their_file_header() {
    // A 40-byte header, 8 bits a pixel, so 256 palette entries precede the pixels
    let mut dib = vec![0_u8; 40];
    dib[0] = 40;
    dib[14] = 8;
    let found = doc_picture(&picture(0, 0xf01f, &dib), 0).unwrap();
    assert_eq!(found.mime, "image/bmp");
    assert_eq!((&found.bytes[..2], found.bytes.len()), (&b"BM"[..], 54));
    // The pixels start after both headers and the palette
    assert_eq!(found.bytes[10..14], (14_u32 + 40 + 1024).to_le_bytes());
}
