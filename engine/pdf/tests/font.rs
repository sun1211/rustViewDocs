//! PDF font programs (F-PDF-09…11): encodings and glyph names, the CFF and Type 1 readers, CMaps and the lookup from
//! a font dictionary to glyphs. Expected values are v1.0's: from its tests, or from running it on the same bytes.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

// The module name puts every test under `test(font)`, the step's test command
mod font {
    use std::collections::HashSet;
    use std::path::Path;
    use std::sync::Arc;

    use vd_contracts::{Bitmap, CancelToken, FontFile, PageRenderRequest, PdfHandle, Warning, WarningCode};
    use vd_engine_base::fonts::db::FontDb;
    use vd_engine_base::fonts::truetype::Font;
    use vd_engine_pdf::document::{PdfDocument, pdf_limits};
    use vd_engine_pdf::font::cff::{CffFormatError, MAX_PRIVATE_DICT_BYTES, parse_cff};
    use vd_engine_pdf::font::cmap::{MAX_CMAP_ENTRIES, MAX_DESTINATION_BYTES, parse_cmap, predefined_cmap};
    use vd_engine_pdf::font::encodings::{
        MAX_GLYPH_NAME_BYTES, base_encoding_by_name, cff_standard_string, dingbats_unicode, glyph_name_to_unicode,
        standard_encoding, symbol_unicode, unicode_to_glyph_name,
    };
    use vd_engine_pdf::font::type1::{Type1FormatError, parse_type1};
    use vd_engine_pdf::font::{PdfFont, PdfGlyph, VerticalMetrics, load_font};
    use vd_engine_pdf::geometry::{PdfPath, Verb};
    use vd_engine_pdf::interp::{FontStore, ImageOwners, InterpContext};
    use vd_engine_pdf::page::{collect_pages, interpret_page};
    use vd_engine_pdf::{PdfDeps, open_pdf_with};
    use vd_formats::{LimitsProfile, limits_for};

    // ---- fixtures ------------------------------------------------------------------------------------------

    fn assets() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts")
    }

    /// Liberation Sans Regular from the font pack.
    fn liberation() -> Vec<u8> {
        std::fs::read(assets().join("files/LiberationSans-Regular.ttf")).unwrap()
    }

    /// The bundled pack, as the app registers it.
    fn pack() -> Arc<FontDb> {
        // Every file of the manifest with its family and style
        // Each path is relative to the assets folder
        // The same bytes as v1.0's test pack
        let list: serde_json::Value =
            serde_json::from_slice(&std::fs::read(assets().join("manifest.json")).unwrap()).unwrap();
        let files: Vec<FontFile> = list["fonts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| {
                let name = entry["file"].as_str().unwrap().to_owned();
                let style = serde_json::from_value(entry["style"].clone()).unwrap();
                let bytes = std::fs::read(assets().join(&name)).unwrap().into();
                FontFile { id: name, family: entry["family"].as_str().unwrap().to_owned(), style, bytes }
            })
            .collect();
        let mut db = FontDb::new();
        db.add(&files);
        Arc::new(db)
    }

    /// An object body: a stream with `dict` entries and `data`.
    fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
        // /Length is written from the data
        let mut out = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
        out.extend_from_slice(data);
        out.extend_from_slice(b"\nendstream");
        out
    }

    fn text(body: &str) -> Vec<u8> {
        body.as_bytes().to_vec()
    }

    /// A document with a catalog, an empty page tree and `objects`.
    fn document(objects: Vec<(u32, Vec<u8>)>) -> PdfDocument {
        // Numbers 1 and 2 are taken; fixtures start at 3
        // A classic cross-reference table with exact offsets, so nothing needs repair
        let mut all = vec![(1, text("<< /Type /Catalog /Pages 2 0 R >>")), (2, text("<< /Type /Pages /Kids [] >>"))];
        all.extend(objects);
        let size = all.iter().map(|o| o.0).max().unwrap() + 1;
        let mut out = b"%PDF-1.7\n".to_vec();
        let mut offsets = vec![None; size as usize];
        for (num, body) in &all {
            offsets[*num as usize] = Some(out.len());
            out.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
            out.extend_from_slice(body);
            out.extend_from_slice(b"\nendobj\n");
        }
        // The table lists every number, free ones included
        let at = out.len();
        let mut table = format!("xref\n0 {size}\n0000000000 65535 f \n");
        for offset in offsets.iter().skip(1) {
            match offset {
                Some(o) => table.push_str(&format!("{o:010} 00000 n \n")),
                None => table.push_str("0000000000 00000 f \n"),
            }
        }
        table.push_str(&format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{at}\n%%EOF\n"));
        out.extend_from_slice(table.as_bytes());
        PdfDocument::open(out.into(), None, pdf_limits(&limits_for(LimitsProfile::Desktop))).unwrap()
    }

    /// Loads object 6 of a document holding `objects`.
    fn load_in(objects: Vec<(u32, Vec<u8>)>) -> (PdfDocument, Option<PdfFont>) {
        // The warnings of the load stay on the returned document
        let doc = document(objects);
        let dict = doc.get(6).unwrap().as_dict().unwrap().clone();
        let font = load_font(&doc, &pack(), &dict).unwrap();
        (doc, font)
    }

    fn load(objects: Vec<(u32, Vec<u8>)>) -> PdfFont {
        load_in(objects).1.unwrap()
    }

    fn outline_of(font: &PdfFont, code: u8) -> Option<Arc<PdfPath>> {
        font.outline(&font.decode(&[code])[0])
    }

    fn right_edge(font: &PdfFont, code: u8) -> Option<f64> {
        outline_of(font, code).and_then(|p| p.bounds()).map(|b| (b[2] * 1000.0).round())
    }

    fn unicode_of(glyphs: &[PdfGlyph]) -> Vec<&str> {
        glyphs.iter().map(|g| &*g.unicode).collect()
    }

    fn widths_of(glyphs: &[PdfGlyph]) -> Vec<f64> {
        glyphs.iter().map(|g| g.width).collect()
    }

    fn be16(out: &mut Vec<u8>, values: &[i64]) {
        for &v in values {
            out.extend_from_slice(&(v as u16).to_be_bytes());
        }
    }

    /// A format 0 subtable: code to glyph.
    fn format0(map: &[(u8, u8)]) -> Vec<u8> {
        // Format, length, language, then 256 glyph ids
        // Codes not listed map to glyph 0
        let mut table = vec![0; 256];
        for &(code, glyph) in map {
            table[usize::from(code)] = glyph;
        }
        let mut out = Vec::new();
        be16(&mut out, &[0, 262, 0]);
        out.extend(table);
        out
    }

    /// A format 4 subtable with one run of codes starting at `glyph`.
    fn format4(first: u16, last: u16, glyph: u16) -> Vec<u8> {
        // Two segments: the run and the closing 0xFFFF one
        let delta = i64::from(glyph) - i64::from(first);
        let mut out = Vec::new();
        be16(&mut out, &[4, 32, 0, 4, 4, 1, 0]);
        be16(&mut out, &[i64::from(last), 0xffff, 0, i64::from(first), 0xffff, delta, 1, 0, 0]);
        out
    }

    /// A TrueType program whose glyph `g` (1 to 5) is a box `100 * g` units wide, with the given cmap subtables.
    fn true_type(subtables: &[(u16, u16, Vec<u8>)]) -> Vec<u8> {
        // head, hhea, maxp and hmtx carry only what the reader takes
        // Glyph 0 has no outline; advances are 100 * g + 50
        // loca offsets are in words (short format)
        // cmap records point after the record list
        let mut glyf = Vec::new();
        let mut loca = Vec::new();
        be16(&mut loca, &[0, 0]);
        for g in 1..=5_i64 {
            let w = 100 * g;
            // One contour of four on-curve points with 16-bit deltas
            be16(&mut glyf, &[1, 0, 0, w, 700, 3, 0]);
            glyf.extend([1, 1, 1, 1]);
            be16(&mut glyf, &[0, w, 0, -w, 0, 0, 700, 0]);
            be16(&mut loca, &[glyf.len() as i64 / 2]);
        }
        let mut head = vec![0; 54];
        head[18..20].copy_from_slice(&1000_u16.to_be_bytes());
        let mut hhea = vec![0; 36];
        hhea[34..36].copy_from_slice(&6_u16.to_be_bytes());
        let mut maxp = vec![0, 1, 0, 0];
        be16(&mut maxp, &[6]);
        let mut hmtx = Vec::new();
        for g in 0..6 {
            be16(&mut hmtx, &[100 * g + 50, 0]);
        }
        let mut tables = vec![("head", head), ("hhea", hhea), ("maxp", maxp), ("hmtx", hmtx), ("loca", loca)];
        tables.push(("glyf", glyf));
        if !subtables.is_empty() {
            let mut cmap = Vec::new();
            be16(&mut cmap, &[0, subtables.len() as i64]);
            let mut offset = 4 + 8 * subtables.len();
            for (platform, encoding, data) in subtables {
                be16(&mut cmap, &[i64::from(*platform), i64::from(*encoding), 0, offset as i64]);
                offset += data.len();
            }
            subtables.iter().for_each(|s| cmap.extend(&s.2));
            tables.push(("cmap", cmap));
        }
        // The directory, then the tables in the same order
        let mut out = vec![0, 1, 0, 0];
        be16(&mut out, &[tables.len() as i64, 0, 0, 0]);
        let mut offset = 12 + 16 * tables.len();
        for (tag, data) in &tables {
            out.extend(tag.as_bytes());
            out.extend([0; 4]);
            out.extend((offset as u32).to_be_bytes());
            out.extend((data.len() as u32).to_be_bytes());
            offset += data.len();
        }
        tables.iter().for_each(|t| out.extend(&t.1));
        out
    }

    fn descriptor(flags: u32, extra: &str) -> Vec<u8> {
        text(&format!("<< /Type /FontDescriptor /FontName /T /Flags {flags} {extra} >>"))
    }

    /// A simple font (6) with a descriptor (7) and a program (8).
    fn embedded(subtype: &str, entries: &str, flags: u32, key: &str, program: &[u8]) -> Vec<(u32, Vec<u8>)> {
        // Object 6 is the font, 7 its descriptor, 8 the program
        // The subset prefix is stripped from the name
        vec![
            (
                6,
                text(&format!(
                    "<< /Type /Font /Subtype /{subtype} /BaseFont /ABCDEF+T {entries} /FontDescriptor 7 0 R >>"
                )),
            ),
            (7, descriptor(flags, &format!("/{key} 8 0 R"))),
            (8, stream("", program)),
        ]
    }

    /// A charstring number in the one and two byte forms shared by Type 1 and Type 2.
    fn number(v: i64) -> Vec<u8> {
        // One byte around zero, two bytes up to 1131 either side
        match v {
            -107..=107 => vec![(v + 139) as u8],
            108..=1131 => vec![(247 + (v - 108) / 256) as u8, ((v - 108) % 256) as u8],
            -1131..=-108 => vec![(251 + (-v - 108) / 256) as u8, ((-v - 108) % 256) as u8],
            _ => panic!("number out of range"),
        }
    }

    /// Numbers followed by an operator.
    fn op(numbers: &[i64], operator: &[u8]) -> Vec<u8> {
        let mut out: Vec<u8> = numbers.iter().flat_map(|&v| number(v)).collect();
        out.extend(operator);
        out
    }

    /// A CFF INDEX with two-byte offsets, four-byte ones when the data needs them.
    fn index(items: &[Vec<u8>]) -> Vec<u8> {
        // An empty INDEX is the count alone
        if items.is_empty() {
            return vec![0, 0];
        }
        let total: usize = items.iter().map(Vec::len).sum();
        let size: usize = if total < 65_535 { 2 } else { 4 };
        let mut out = Vec::new();
        be16(&mut out, &[items.len() as i64]);
        out.push(size as u8);
        let mut offset = 1;
        // count + 1 offsets from 1, then the data
        for length in std::iter::once(0).chain(items.iter().map(Vec::len)) {
            offset += length;
            out.extend_from_slice(&(offset as u32).to_be_bytes()[4 - size..]);
        }
        items.iter().for_each(|i| out.extend(i));
        out
    }

    fn integer(v: usize) -> Vec<u8> {
        let mut out = vec![29];
        out.extend((v as i32).to_be_bytes());
        out
    }

    /// A name-keyed CFF font: glyph 1 is `A` (SID 34), the others follow it; `local` are its subroutines.
    fn cff(glyphs: &[Vec<u8>], local: &[Vec<u8>]) -> Vec<u8> {
        // Header, Name, Top DICT, String and Global Subr INDEXes, then charset, CharStrings and Private
        // Offsets in the Top DICT are five-byte integers so its size is fixed
        let (names, strings, global) = (index(&[b"T".to_vec()]), index(&[]), index(&[]));
        let top_len = 6 + 6 + 11;
        let base = 4 + names.len() + (2 + 1 + 4 + top_len) + strings.len() + global.len();
        let mut charset = vec![0];
        (1..glyphs.len()).for_each(|g| be16(&mut charset, &[33 + g as i64]));
        let charstrings = index(glyphs);
        // defaultWidthX 500, nominalWidthX 40, Subrs right after the dictionary
        let mut private = [integer(500), vec![20], integer(40), vec![21]].concat();
        let private_len = private.len() + 6;
        private.extend([integer(private_len), vec![19]].concat());
        let (charset_at, strings_at) = (base, base + charset.len());
        let private_at = strings_at + charstrings.len();
        let top = [
            integer(charset_at),
            vec![15],
            integer(strings_at),
            vec![17],
            integer(private.len()),
            integer(private_at),
            vec![18],
        ]
        .concat();
        [vec![1, 0, 4, 1], names, index(&[top]), strings, global, charset, charstrings, private, index(local)].concat()
    }
    /// v1.0's test font (`cffFont`): `.notdef` and `A`, a 500 by 700 box starting at x 100.
    fn square_cff() -> Vec<u8> {
        let a = vec![239, 139, 21, 248, 136, 139, 139, 249, 80, 252, 136, 139, 5, 14];
        cff(&[vec![14], a], &[])
    }

    /// Type 1 encryption with four fixed lead bytes (none when `lead` is 0).
    fn encrypt(data: &[u8], mut key: u32, lead: usize) -> Vec<u8> {
        // The key follows the cipher byte
        // The same routine serves eexec (55665) and charstrings (4330)
        [vec![7; lead], data.to_vec()]
            .concat()
            .iter()
            .map(|&b| {
                let c = b ^ (key >> 8) as u8;
                key = ((u32::from(c) + key) * 52845 + 22719) & 0xffff;
                c
            })
            .collect()
    }

    /// A Type 1 program with the given subroutines and glyphs; code 65 is `A`.
    fn type1(subrs: &[Vec<u8>], glyphs: &[(&str, Vec<u8>)]) -> Vec<u8> {
        // Each subroutine and glyph is encrypted on its own
        // The private part, encrypted as a whole, follows eexec
        // The clear part holds the matrix and the encoding
        let mut private = format!("dup /Private 8 dict dup begin\n/Subrs {} array\n", subrs.len()).into_bytes();
        for (i, s) in subrs.iter().enumerate() {
            let body = encrypt(s, 4330, 4);
            private.extend(format!("dup {i} {} RD ", body.len()).bytes());
            private.extend(body);
            private.extend(b" NP\n");
        }
        private.extend(b"ND\n2 index /CharStrings 9 dict dup begin\n");
        for (name, s) in glyphs {
            let body = encrypt(s, 4330, 4);
            private.extend(format!("/{name} {} -| ", body.len()).bytes());
            private.extend(body);
            private.extend(b" ND\n");
        }
        private.extend(b"end end\n");
        let mut out =
            b"%!PS-AdobeFont-1.0\n/FontMatrix [0.001 0 0 0.001 0 0] readonly def\n/Encoding 256 array\n".to_vec();
        out.extend(b"dup 65 /A put\nreadonly def\ncurrentfile eexec\n");
        out.extend(encrypt(&private, 55665, 4));
        out.extend(b"\ncleartomark\n");
        out
    }

    /// hsbw 100 600, then a 500 by 700 box.
    fn square_charstring() -> Vec<u8> {
        [op(&[100, 600], &[13]), op(&[0, 0], &[21]), op(&[500], &[6]), op(&[700], &[7]), op(&[-500], &[6]), vec![9, 14]]
            .concat()
    }

    const SQUARE_VERBS: [Verb; 5] = [Verb::Move, Verb::Line, Verb::Line, Verb::Line, Verb::Close];
    const SQUARE_POINTS: [f64; 8] = [100.0, 0.0, 600.0, 0.0, 600.0, 700.0, 100.0, 700.0];

    // ---- ported cases --------------------------------------------------------------------------------------

    // Ported: packages/engine-ts/test/pdf-fonts.test.ts "[F-PDF-09] has consistent standard, WinAnsi and MacRoman encodings and glyph names"
    #[test]
    fn f_pdf_09_has_consistent_standard_winansi_and_macroman_encodings_and_glyph_names() {
        // Ligature, uni and suffix forms of glyph names
        let standard = standard_encoding();
        let win = base_encoding_by_name("WinAnsiEncoding").unwrap();
        let mac = base_encoding_by_name("MacRomanEncoding").unwrap();
        // The quote marks in Standard, the Euro in WinAnsi, accented letters in MacRoman
        assert_eq!(standard[0x27].as_deref(), Some("quoteright"));
        assert_eq!(win[0x80].as_deref(), Some("Euro"));
        assert_eq!(win[0xe9].as_deref(), Some("eacute"));
        assert_eq!(mac[0x8e].as_deref(), Some("eacute"));
        assert_eq!(mac[0xd2].as_deref(), Some("quotedblleft"));
        // The CFF standard strings 0 to 228 start with .notdef and follow the ISOAdobe order
        assert_eq!((0..400).filter(|&i| cff_standard_string(i).is_some()).count(), 229);
        assert_eq!(cff_standard_string(0), Some(".notdef"));
        assert_eq!(cff_standard_string(34), Some("A"));
        assert_eq!(cff_standard_string(228), Some("zcaron"));
        assert_eq!(cff_standard_string(229), None);
        assert_eq!(glyph_name_to_unicode("f_i").as_deref(), Some("fi"));
        assert_eq!(glyph_name_to_unicode("uni20AC").as_deref(), Some("€"));
        assert_eq!(glyph_name_to_unicode("a.sc").as_deref(), Some("a"));
        assert_eq!(glyph_name_to_unicode("nosuchglyph"), None);
    }

    // Ported: packages/engine-ts/test/pdf-fonts.test.ts "[F-PDF-10] reads TrueType glyphs through the symbolic (3,0) and (1,0) cmap rules and with no cmap at all"
    #[test]
    fn f_pdf_10_reads_truetype_glyphs_through_the_symbolic_30_and_10_cmap_rules_and_with_no_cmap_at_all() {
        // v1.0's lookups on the pack face: by platform, 0 for an absent table
        let face = Font::parse(liberation().into(), false).unwrap();
        let a = face.glyph_id(0x41);
        assert!(face.has_cmap(3, 1));
        assert_eq!(face.cmap_lookup(3, 1, 0x41), a);
        assert_eq!(face.cmap_lookup(3, 0, 0x41), 0);
        assert_eq!(face.cmap_lookup(1, 0, 0x41), if face.has_cmap(1, 0) { a } else { 0 });
        assert_eq!(Font::parse(liberation().into(), true).unwrap().num_glyphs, face.num_glyphs);
        // What the name says, through the font lookup: a box 100 units wide per glyph id shows which glyph was taken
        let glyph = |program: &[u8], flags: u32, entries: &str, code: u8| {
            right_edge(&load(embedded("TrueType", entries, flags, "FontFile2", program)), code)
        };
        // (3,0) with the private-use offset, for a symbolic font
        let symbol = true_type(&[(3, 0, format4(0xf041, 0xf042, 2))]);
        assert_eq!(glyph(&symbol, 4, "", 65), Some(200.0));
        assert_eq!(glyph(&symbol, 4, "", 66), Some(300.0));
        assert_eq!(glyph(&symbol, 4, "", 67), None);
        // (3,0) without an offset
        assert_eq!(glyph(&true_type(&[(3, 0, format4(0x41, 0x41, 3))]), 4, "", 65), Some(300.0));
        // (1,0) by code
        let roman = true_type(&[(1, 0, format0(&[(65, 4)]))]);
        assert_eq!(glyph(&roman, 4, "", 65), Some(400.0));
        assert_eq!(glyph(&roman, 4, "", 1), None);
        // (3,0) wins over (1,0) for a symbolic font; (3,1) by glyph name wins for one with an encoding
        let all =
            true_type(&[(1, 0, format0(&[(65, 4)])), (3, 0, format4(0xf041, 0xf041, 2)), (3, 1, format4(65, 65, 5))]);
        assert_eq!(glyph(&all, 4, "", 65), Some(200.0));
        assert_eq!(glyph(&all, 32, "", 65), Some(500.0));
        assert_eq!(glyph(&all, 4, "/Encoding /WinAnsiEncoding", 65), Some(500.0));
        // No cmap at all: the code is the glyph id, up to the glyph count
        let bare = true_type(&[]);
        assert_eq!(glyph(&bare, 4, "", 3), Some(300.0));
        assert_eq!(glyph(&bare, 4, "", 5), Some(500.0));
        assert_eq!(glyph(&bare, 4, "", 6), None);
    }

    // Ported: packages/engine-ts/test/pdf-fonts.test.ts "[F-PDF-11] parses CMap programs: codespaces, cidrange/cidchar, bfchar/bfrange (string and array forms)"
    #[test]
    fn f_pdf_11_parses_cmap_programs_codespaces_cidrange_cidchar_bfchar_bfrange_string_and_array_forms() {
        // The same program and answers as v1.0's case
        let m = parse_cmap(b"begincodespacerange <00> <7F> <8000> <FFFF> endcodespacerange 1 begincidrange <20> <7E> 1 endcidrange 1 begincidchar <8001> 500 endcidchar 2 beginbfchar <20> <0041> <21> <00420043> endbfchar 2 beginbfrange <30> <32> <0061> <40> <41> [<0078> <0079>] endbfrange /WMode 1 def").unwrap();
        // WMode 1 is vertical; one byte below <80>, two from <8000>
        assert!(m.vertical);
        assert_eq!(m.next(&[0x41, 0x80, 0x01], 0), (0x41, 1));
        assert_eq!(m.next(&[0x41, 0x80, 0x01], 1), (0x8001, 2));
        assert_eq!(m.cid(0x41, 1), 0x41 - 0x20 + 1);
        assert_eq!(m.cid(0x8001, 2), 500);
        assert_eq!(m.unicode(0x20).as_deref(), Some("A"));
        assert_eq!(m.unicode(0x21).as_deref(), Some("BC"));
        assert_eq!(m.unicode(0x31).as_deref(), Some("b"));
        assert_eq!(m.unicode(0x41).as_deref(), Some("y"));
    }

    // ---- damaged CFF index ---------------------------------------------------------------------------------

    fn cff_error(bytes: &[u8]) -> CffFormatError {
        // The fonts themselves are not comparable, so the error is taken out
        match parse_cff(bytes) {
            Ok(_) => panic!("a damaged font was accepted"),
            Err(e) => e,
        }
    }

    #[test]
    fn font_cff_with_a_damaged_index_is_refused() {
        // The Name INDEX starts at byte 4: count, offSize, offsets
        let good = square_cff();
        assert_eq!(&good[4..11], [0, 1, 2, 0, 1, 0, 2]);
        let with = |at: usize, bytes: &[u8]| {
            let mut out = good.clone();
            out[at..at + bytes.len()].copy_from_slice(bytes);
            out
        };
        assert_eq!(cff_error(&with(6, &[0])), CffFormatError("offSize"));
        assert_eq!(cff_error(&with(6, &[5])), CffFormatError("offSize"));
        // Offsets going backwards, and past the end of the font
        assert_eq!(cff_error(&with(7, &[0, 9])), CffFormatError("index offsets"));
        assert_eq!(cff_error(&with(9, &[0xff, 0xff])), CffFormatError("index offsets"));
        // 65,535 entries claimed in a small file
        assert_eq!(cff_error(&with(4, &[0xff, 0xff])), CffFormatError("index offsets"));
        // Empty, truncated, wrong major version
        assert_eq!(cff_error(&[]), CffFormatError("header"));
        assert_eq!(cff_error(&good[..3]), CffFormatError("header"));
        assert_eq!(cff_error(&good[..8]), CffFormatError("offset"));
        assert_eq!(cff_error(&with(0, &[2])), CffFormatError("header"));
        // No Top DICT, then one without CharStrings, then an empty CharStrings INDEX
        assert_eq!(cff_error(&[1, 0, 4, 1, 0, 0, 0, 0, 0, 0, 0, 0]), CffFormatError("no top dict"));
        assert_eq!(
            cff_error(&[[1, 0, 4, 1, 0, 0].to_vec(), index(&[vec![139, 15]]), vec![0, 0, 0, 0]].concat()),
            CffFormatError("no charstrings")
        );
        assert_eq!(cff_error(&cff(&[], &[])), CffFormatError("glyph count"));
    }

    #[test]
    fn font_with_a_damaged_cff_program_is_reported_and_substituted() {
        // One warning, and the font counts as missing
        let mut bad = square_cff();
        bad[6] = 9;
        let (doc, font) = load_in(embedded("Type1", "", 32, "FontFile3", &bad));
        let font = font.unwrap();
        assert_eq!(doc.warnings(), [Warning { code: WarningCode::FontNotLoaded, count: 1 }]);
        assert!(!font.embedded);
        assert_eq!(font.missing.as_deref(), Some("T"));
        // Drawn with the pack instead
        assert!(outline_of(&font, b'A').is_some());
    }

    #[test]
    fn font_cff_reads_glyphs_names_and_widths() {
        // Names, codes and the default matrix
        let font = parse_cff(&square_cff()).unwrap();
        assert_eq!(font.num_glyphs(), 2);
        assert_eq!(font.glyph_name(0).as_deref(), Some(".notdef"));
        assert_eq!(font.glyph_name(1).as_deref(), Some("A"));
        assert_eq!(font.glyph_name(2), None);
        assert_eq!(font.gid_by_name("A"), Some(1));
        assert_eq!(font.gid_by_name("B"), None);
        assert_eq!(font.encoding_gid(65), 1);
        assert_eq!(font.encoding_gid(256), 0);
        assert_eq!(font.font_matrix(), [0.001, 0.0, 0.0, 0.001, 0.0, 0.0]);
        let path = font.outline(1).unwrap();
        assert_eq!(path.verbs(), SQUARE_VERBS);
        assert_eq!(path.coords(), SQUARE_POINTS);
        // Outside the font and blank glyphs
        assert!(font.outline(0).is_none() && font.outline(2).is_none() && font.outline(-1).is_none());
        // No width operand: the default; with one: nominal plus the operand
        assert_eq!(font.width(1), Some(500.0));
        assert_eq!(font.width(2), None);
        let wide = cff(&[vec![14], op(&[60, 10, 20], &[21, 14])], &[]);
        assert_eq!(parse_cff(&wide).unwrap().width(1), Some(100.0));
    }

    /// The verbs as v1.0 numbers them: move 0, line 1, curve 2, close 3.
    fn verb_string(path: &PdfPath) -> String {
        path.verbs().iter().map(|&v| char::from(b'0' + v as u8)).collect()
    }

    fn lines(path: &PdfPath) -> usize {
        path.verbs().iter().filter(|&&v| v == Verb::Line).count()
    }

    #[test]
    fn font_cff_charstring_loops_end_with_a_bounded_path() {
        // Subroutine 0 (index -107) draws a line and calls itself: ten levels and no more
        let selfish = [op(&[1, 1], &[5]), op(&[-107], &[10])].concat();
        let glyph = [op(&[0, 0], &[21]), op(&[-107], &[10, 14])].concat();
        let font = parse_cff(&cff(&[vec![14], glyph], &[selfish])).unwrap();
        assert_eq!(lines(&font.outline(1).unwrap()), 10);
        // Two calls per level: the operation limit stops 2^10 runs of 100 lines each
        let call = op(&[-107], &[10]);
        let heavy = [op(&[1, 1], &[5]).repeat(100), call.clone(), call.clone()].concat();
        let font = parse_cff(&cff(&[vec![14], glyph_calling(&call)], &[heavy])).unwrap();
        assert_eq!(lines(&font.outline(1).unwrap()), 65_792);
    }

    fn glyph_calling(call: &[u8]) -> Vec<u8> {
        [op(&[0, 0], &[21]), call.to_vec(), vec![14]].concat()
    }

    #[test]
    fn font_cff_operation_limit_is_exact() {
        // Move (3 operations), then lines of 3 operations each: 66,665 of them fit in 200,000
        let glyph = |n: usize| [op(&[0, 0], &[21]), op(&[1, 1], &[5]).repeat(n), vec![14]].concat();
        let count = |n: usize| lines(&parse_cff(&cff(&[vec![14], glyph(n)], &[])).unwrap().outline(1).unwrap());
        assert_eq!(count(66_665), 66_665);
        assert_eq!(count(66_666), 66_665);
    }

    #[test]
    fn font_cff_accented_character_that_names_itself_ends() {
        // endchar with four operands: base and accent are code 65, the glyph itself. v1.0 recurses until it crashes
        let glyph = [op(&[0, 0], &[21]), op(&[100], &[6]), op(&[10, 20, 65, 65], &[14])].concat();
        let font = parse_cff(&cff(&[vec![14], glyph], &[])).unwrap();
        // Its own line, then two levels of base and accent: 1 + 2 + 4
        assert_eq!(lines(&font.outline(1).unwrap()), 7);
    }

    #[test]
    fn font_cff_private_dictionary_size_limit() {
        // Trailing zeros are operands that no operator takes
        // The Private DICT grows by trailing zeros; past the limit it and its width defaults are dropped
        let width = |size: usize| {
            let (names, strings) = (index(&[b"T".to_vec()]), index(&[]));
            let top_len = 6 + 11;
            let base = 4 + names.len() + (2 + 1 + 4 + top_len) + strings.len() * 2;
            let charstrings = index(&[vec![14]]);
            let mut private = [integer(500), vec![20]].concat();
            private.resize(size, 0);
            let top = [integer(base), vec![17], integer(size), integer(base + charstrings.len()), vec![18]].concat();
            let font =
                [vec![1, 0, 4, 1], names, index(&[top]), strings.clone(), strings, charstrings, private].concat();
            parse_cff(&font).unwrap().width(0)
        };
        assert_eq!(width(MAX_PRIVATE_DICT_BYTES), Some(500.0));
        assert_eq!(width(MAX_PRIVATE_DICT_BYTES + 1), Some(0.0));
    }

    #[test]
    fn font_cff_keeps_at_most_96_operands() {
        // One line per pair of numbers: 49 pairs draw as many lines as 48
        let count = |numbers: usize| {
            let glyph = [op(&[0, 0], &[21]), op(&vec![1; numbers], &[5]), vec![14]].concat();
            lines(&parse_cff(&cff(&[vec![14], glyph], &[])).unwrap().outline(1).unwrap())
        };
        assert_eq!((count(94), count(96), count(98)), (47, 48, 48));
    }

    /// A CID-keyed CFF: glyph `g` (from 1) has CID `99 + g`, `fd_select` as given, and `dicts` font dictionaries that all
    /// name one Private DICT whose local subroutines are 65,535 entries, the first of them a line.
    fn cid_cff(glyphs: usize, fd_select: &[u8], dicts: usize) -> Vec<u8> {
        // Every glyph calls subroutine number -32768 + bias, entry 0
        // A charset of format 2: one range of CIDs from 100
        // Offsets are computed front to back; all dictionaries share one Private DICT
        let call = [vec![139, 139, 21, 28, 0x80, 0x00], vec![10, 14]].concat();
        let charstrings = index(&vec![call; glyphs]);
        let mut charset = vec![2];
        be16(&mut charset, &[100, glyphs as i64 - 2]);
        // Entry 0 is "1 1 rlineto", the other 65,534 are empty
        let mut subrs = vec![0xff, 0xff, 1, 1];
        subrs.extend(vec![4; 65_535]);
        subrs.extend([140, 140, 5]);
        let private = [integer(6), vec![19]].concat();
        let (names, empty) = (index(&[b"T".to_vec()]), index(&[]));
        let top_len = 6 + 6 + 7 + 7 + 2;
        let base = 4 + names.len() + (2 + 1 + 4 + top_len) + empty.len() * 2;
        let charstrings_at = base + charset.len();
        let private_at = charstrings_at + charstrings.len();
        let fd_array_at = private_at + private.len() + subrs.len();
        let fd = [integer(private.len()), integer(private_at), vec![18]].concat();
        let fd_array = index(&vec![fd; dicts]);
        let top = [
            integer(base),
            vec![15],
            integer(charstrings_at),
            vec![17],
            integer(fd_array_at),
            vec![12, 36],
            integer(fd_array_at + fd_array.len()),
            vec![12, 37, 12, 30],
        ]
        .concat();
        let mut out = [vec![1, 0, 4, 1], names, index(&[top]), empty.clone(), empty].concat();
        out.extend([charset, charstrings, private, subrs, fd_array, fd_select.to_vec()].concat());
        out
    }

    /// Format 3: `ranges` ranges that each give every glyph to font dictionary `fd`, with an empty range between them.
    fn fd_ranges(ranges: usize, glyphs: u16, fd: u8) -> Vec<u8> {
        let mut out = vec![3];
        be16(&mut out, &[2 * ranges as i64 - 1]);
        // Firsts alternate between 0 and the glyph count: only every other range writes
        for i in 0..2 * ranges - 1 {
            be16(&mut out, &[if i % 2 == 0 { 0 } else { i64::from(glyphs) }]);
            out.push(fd);
        }
        // The sentinel closes the last range
        be16(&mut out, &[i64::from(glyphs)]);
        out
    }

    #[test]
    fn font_cff_cid_keyed_maps_cids_and_bounds_its_tables() {
        let font = parse_cff(&cid_cff(1000, &fd_ranges(1, 1000, 0), 1)).unwrap();
        assert!(font.is_cid());
        assert_eq!((font.gid_by_cid(100), font.gid_by_cid(0), font.gid_by_cid(5000)), (Some(1), Some(0), None));
        assert_eq!((font.glyph_name(1), font.encoding_gid(65)), (None, 0));
        assert_eq!(lines(&font.outline(1).unwrap()), 1);
        // FDSelect ranges may write 262,144 glyphs in all
        assert!(parse_cff(&cid_cff(1000, &fd_ranges(262, 1000, 0), 1)).is_ok());
        assert_eq!(cff_error(&cid_cff(1000, &fd_ranges(263, 1000, 0), 1)), CffFormatError("FDSelect ranges"));
        assert_eq!(cff_error(&cid_cff(2, &[1], 1)), CffFormatError("FDSelect format"));
        // Two glyphs with one CID (the charset as a plain list): the first of them answers
        let mut twice = cid_cff(3, &fd_ranges(1, 3, 0), 1);
        let at = twice.windows(5).position(|w| w == [2, 0, 100, 0, 1]).unwrap();
        twice[at..at + 5].copy_from_slice(&[0, 0, 100, 0, 100]);
        assert_eq!(parse_cff(&twice).unwrap().gid_by_cid(100), Some(1));
        // All dictionaries together keep 1,048,576 local subroutines: 16 sets of 65,535, not a 17th
        let drawn = |fd: u8| {
            let font = parse_cff(&cid_cff(2, &fd_ranges(1, 2, fd), 17)).unwrap();
            font.outline(1).map(|p| lines(&p))
        };
        assert_eq!(drawn(15), Some(1));
        assert_eq!(drawn(16), Some(0));
    }

    #[test]
    fn font_cff_every_path_operator() {
        // Stems and a mask first, then each drawing operator once, the four flex forms included
        // The expected verbs and points are v1.0's for the same charstring
        // Stem operators draw nothing but must be counted to skip the mask byte
        // Both vertical and horizontal flex1 are used: the longer axis decides the last point
        // The closing moves leave no verb: nothing is drawn after them
        let glyph = [
            op(&[50, 10, 20, 30, 40], &[1]),
            op(&[10, 20], &[19, 0xc0]),
            op(&[10, 20], &[21]),
            op(&[1, 2, 3, 4], &[5]),
            op(&[5, 6, 7], &[6]),
            op(&[8, 9], &[7]),
            op(&[1, 2, 3, 4, 5, 6], &[8]),
            op(&[2, 3, 4, 5, 6, 7, 8, 9], &[24]),
            op(&[3, 4, 1, 2, 3, 4, 5, 6], &[25]),
            op(&[7, 1, 2, 3, 4], &[26]),
            op(&[7, 1, 2, 3, 4], &[27]),
            op(&[1, 2, 3, 4, 5, 6, 7, 8, 9], &[30]),
            op(&[1, 2, 3, 4, 5], &[31]),
            op(&[1, 2, 3, 4, 5, 6, 7], &[12, 34]),
            op(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12], &[12, 35]),
            op(&[1, 2, 3, 4, 5, 6, 7, 8, 9], &[12, 36]),
            op(&[9, 1, 9, 1, 9, 1, 9, 1, 9, 1, 30], &[12, 37]),
            op(&[1, 9, 1, 9, 1, 9, 1, 9, 1, 9, 30], &[12, 37]),
            op(&[22], &[22]),
            op(&[23], &[4]),
            vec![14],
        ]
        .concat();
        let font = parse_cff(&cff(&[vec![14], glyph], &[])).unwrap();
        let path = font.outline(1).unwrap();
        assert_eq!(verb_string(&path), "011111112211222222222222222230303");
        assert_eq!(
            path.coords(),
            [
                10.0, 20.0, 11.0, 22.0, 14.0, 26.0, 19.0, 26.0, 19.0, 32.0, 26.0, 32.0, 26.0, 40.0, 35.0, 40.0, 36.0,
                42.0, 39.0, 46.0, 44.0, 52.0, 46.0, 55.0, 50.0, 60.0, 56.0, 67.0, 64.0, 76.0, 67.0, 80.0, 68.0, 82.0,
                71.0, 86.0, 76.0, 92.0, 83.0, 93.0, 85.0, 96.0, 85.0, 100.0, 86.0, 107.0, 88.0, 110.0, 92.0, 110.0,
                92.0, 111.0, 94.0, 114.0, 98.0, 114.0, 103.0, 114.0, 109.0, 121.0, 118.0, 129.0, 119.0, 129.0, 121.0,
                132.0, 126.0, 136.0, 127.0, 136.0, 129.0, 139.0, 133.0, 139.0, 138.0, 139.0, 144.0, 136.0, 151.0,
                136.0, 152.0, 138.0, 155.0, 142.0, 160.0, 148.0, 167.0, 156.0, 176.0, 166.0, 187.0, 178.0, 188.0,
                180.0, 191.0, 184.0, 196.0, 184.0, 202.0, 184.0, 209.0, 192.0, 218.0, 178.0, 227.0, 179.0, 236.0,
                180.0, 245.0, 181.0, 254.0, 182.0, 263.0, 183.0, 293.0, 178.0, 294.0, 187.0, 295.0, 196.0, 296.0,
                205.0, 297.0, 214.0, 298.0, 223.0, 293.0, 253.0, 315.0, 253.0, 315.0, 276.0
            ]
        );
        // The extra first operand of the first stem operator is the width
        assert_eq!(font.width(1), Some(90.0));
    }

    #[test]
    fn font_cff_accented_character_places_base_and_accent() {
        // Glyph 3 is endchar with offset 30,40 over base code 65 and accent code 66
        // The accent's points move by the offset, the base stays
        let accented = op(&[30, 40, 65, 66], &[14]);
        let accent = [op(&[1, 2], &[21]), op(&[3, 4], &[5]), vec![14]].concat();
        let square = vec![239, 139, 21, 248, 136, 139, 139, 249, 80, 252, 136, 139, 5, 14];
        let font = parse_cff(&cff(&[vec![14], square, accent, accented], &[])).unwrap();
        assert_eq!(
            font.outline(3).unwrap().coords(),
            [100.0, 0.0, 600.0, 0.0, 600.0, 700.0, 100.0, 700.0, 31.0, 42.0, 34.0, 46.0]
        );
    }

    // ---- Type 1 --------------------------------------------------------------------------------------------

    #[test]
    fn font_type1_reads_an_encrypted_glyph_with_its_encoding_and_width() {
        // Both layers (eexec and charstring) are decrypted on the way
        // The box starts at the side bearing of hsbw
        let program = type1(&[], &[(".notdef", op(&[0, 500], &[13, 14])), ("A", square_charstring())]);
        let font = parse_type1(&program).unwrap();
        assert!(font.has("A") && !font.has("B"));
        assert_eq!(font.encoding()[65].as_deref(), Some("A"));
        assert_eq!(font.encoding()[66], None);
        assert_eq!(font.width("A"), Some(600.0));
        assert_eq!(font.width(".notdef"), Some(500.0));
        assert_eq!(font.width("B"), None);
        let path = font.outline("A").unwrap();
        assert_eq!(path.verbs(), SQUARE_VERBS);
        assert_eq!(path.coords(), SQUARE_POINTS);
        assert!(font.outline(".notdef").is_none() && font.outline("B").is_none());
    }

    #[test]
    fn font_type1_with_damaged_input_is_refused() {
        // The error names what is missing: the eexec part, or the glyphs inside it
        let error = |bytes: &[u8]| parse_type1(bytes).err().unwrap();
        assert_eq!(error(&[]), Type1FormatError("no eexec"));
        assert_eq!(error(b"%!PS nothing here"), Type1FormatError("no eexec"));
        assert_eq!(error(b"currentfile eexec\n"), Type1FormatError("no CharStrings"));
        assert_eq!(error(&type1(&[], &[])), Type1FormatError("no CharStrings"));
        // A program cut inside its private part
        let program = type1(&[], &[("A", square_charstring())]);
        let cut = program.windows(5).position(|w| w == b"eexec").unwrap() + 90;
        assert_eq!(error(&program[..cut]), Type1FormatError("no CharStrings"));
    }

    #[test]
    fn font_type1_charstring_loops_end_with_a_bounded_path() {
        // A subroutine that calls itself: ten levels of one line each
        let selfish = [op(&[1, 1], &[5]), op(&[0], &[10])].concat();
        let glyph = [op(&[0, 600], &[13]), op(&[0], &[10]), vec![14]].concat();
        let font = parse_type1(&type1(&[selfish], &[("A", glyph.clone())])).unwrap();
        assert_eq!(lines(&font.outline("A").unwrap()), 10);
        // Two calls per level: the operation limit stops 2^10 runs of 100 lines each
        let call = op(&[0], &[10]);
        let heavy = [op(&[1, 1], &[5]).repeat(100), call.clone(), call].concat();
        let font = parse_type1(&type1(&[heavy], &[("A", glyph)])).unwrap();
        assert_eq!(lines(&font.outline("A").unwrap()), 32_898);
    }

    #[test]
    fn font_type1_operation_limit_is_exact() {
        // hsbw (3 operations), then lines of 3 operations each: 33,332 of them fit in 100,000
        let count = |n: usize| {
            let glyph = [op(&[0, 600], &[13]), op(&[1, 1], &[5]).repeat(n), vec![14]].concat();
            lines(&parse_type1(&type1(&[], &[("A", glyph)])).unwrap().outline("A").unwrap())
        };
        assert_eq!(count(33_332), 33_332);
        assert_eq!(count(33_333), 33_332);
    }

    #[test]
    fn font_type1_accented_character_that_names_itself_ends() {
        // seac with base and accent code 65: two levels of parts, then nothing more
        let glyph =
            [op(&[0, 600], &[13]), op(&[0, 0], &[21]), op(&[100], &[6]), op(&[0, 10, 20, 65, 65], &[12, 6])].concat();
        let font = parse_type1(&type1(&[], &[("A", glyph)])).unwrap();
        assert_eq!(lines(&font.outline("A").unwrap()), 7);
    }

    #[test]
    fn font_type1_callothersubr_takes_one_more_operand_when_the_count_is_too_large() {
        // v1.0 reads the stack length before popping the count, so "1 2 3 4 9 5" keeps one operand, not none
        let glyph = [op(&[0, 600], &[13]), op(&[30, 40, 3, 2], &[12, 16]), op(&[7], &[21, 14])].concat();
        let font = parse_type1(&type1(&[], &[("A", glyph)])).unwrap();
        assert_eq!(font.outline("A").unwrap().coords(), [30.0, 7.0]);
    }

    #[test]
    fn font_type1_flex_and_the_other_path_operators() {
        // sbw sets bearing 10,20 and advance 700; then flex, short curves, lines and a close
        // The moves between flex start and end only collect points
        // callothersubr 0 leaves the end point for two pops and setcurrentpoint
        // The expected verbs and points are v1.0's for the same charstring
        // Flex: othersubr 1 starts, seven moves collect points, othersubr 0 draws two curves and hands back the end
        let points: Vec<u8> = [(1, 2), (3, 4), (5, 6), (7, 8), (9, 10), (11, 12), (13, 14)]
            .iter()
            .flat_map(|&(x, y)| [op(&[x, y], &[21]), op(&[0, 2], &[12, 16])].concat())
            .collect();
        let glyph = [
            op(&[10, 20, 700, 0], &[12, 7]),
            op(&[0, 1], &[12, 16]),
            points,
            op(&[50, 100, 200, 3, 0], &[12, 16, 12, 17, 12, 17, 12, 33]),
            op(&[5], &[22]),
            op(&[6], &[4]),
            op(&[1, 2, 3, 4], &[30]),
            op(&[1, 2, 3, 4], &[31]),
            op(&[1, 2, 3, 4, 5, 6], &[8]),
            op(&[7], &[6]),
            op(&[8], &[7]),
            vec![9, 14],
        ]
        .concat();
        let font = parse_type1(&type1(&[], &[("A", glyph)])).unwrap();
        let path = font.outline("A").unwrap();
        assert_eq!(verb_string(&path), "0223030222113");
        assert_eq!(
            path.coords(),
            [
                11.0, 22.0, 14.0, 26.0, 19.0, 32.0, 26.0, 40.0, 35.0, 50.0, 46.0, 62.0, 59.0, 76.0, 105.0, 200.0,
                105.0, 206.0, 105.0, 207.0, 107.0, 210.0, 111.0, 210.0, 112.0, 210.0, 114.0, 213.0, 114.0, 217.0,
                115.0, 219.0, 118.0, 223.0, 123.0, 229.0, 130.0, 229.0, 130.0, 237.0
            ]
        );
        assert_eq!(font.width("A"), Some(700.0));
    }

    #[test]
    fn font_type1_accented_character_places_base_and_accent() {
        // The accent is shifted by adx - asb plus the bearing difference
        let base = [op(&[5, 600], &[13]), op(&[1, 2], &[21]), op(&[3, 4], &[5]), vec![14]].concat();
        let accented = [op(&[20, 600], &[13]), op(&[7, 30, 40, 65, 66], &[12, 6])].concat();
        let font = parse_type1(&type1(&[], &[("A", base.clone()), ("B", base), ("C", accented)])).unwrap();
        assert_eq!(font.outline("C").unwrap().coords(), [6.0, 2.0, 9.0, 6.0, 49.0, 42.0, 52.0, 46.0]);
    }

    // ---- CMaps ---------------------------------------------------------------------------------------------

    #[test]
    fn font_cmap_with_a_huge_range_answers_without_expanding_it() {
        // Four billion codes in one range: looked up by comparison, never listed
        let m = parse_cmap(b"begincodespacerange <00000000> <FFFFFFFF> endcodespacerange begincidrange <00000000> <FFFFFFFF> 7 endcidrange beginbfrange <00000000> <FFFFFFFF> <0041> endbfrange").unwrap();
        assert_eq!(m.next(&[255, 255, 255, 255], 0), (u32::MAX, 4));
        assert_eq!(m.cid(0, 4), 7);
        assert_eq!(m.cid(u32::MAX, 4), 4_294_967_302);
        assert_eq!(m.cid(5, 2), 0);
        assert_eq!(m.unicode(1).as_deref(), Some("B"));
        // The last unit wraps at 16 bits
        assert_eq!(m.unicode(u32::MAX).as_deref(), Some("@"));
    }

    #[test]
    fn font_cmap_keeps_no_more_entries_than_its_limit() {
        // One cidchar more than the limit: the last one is not kept
        // Codes are three bytes, so every entry is distinct
        let program = |n: usize| {
            let mut s = String::from("begincidchar ");
            for i in 0..n {
                s.push_str(&format!("<{i:06x}> 9 "));
            }
            s.push_str("endcidchar");
            parse_cmap(s.as_bytes()).unwrap()
        };
        let m = program(MAX_CMAP_ENTRIES + 1);
        assert_eq!(m.cid(MAX_CMAP_ENTRIES as u32 - 1, 3), 9);
        assert_eq!(m.cid(MAX_CMAP_ENTRIES as u32, 3), 0);
    }

    #[test]
    fn font_cmap_codespace_and_destination_limits() {
        // 512 UTF-16 units come from 1024 bytes of hex
        // 256 codespaces are kept: a two-byte one listed 257th is not
        let spaces =
            |n: usize| format!("begincodespacerange {} <0000> <FFFF> endcodespacerange", "<00> <00> ".repeat(n));
        assert_eq!(parse_cmap(spaces(255).as_bytes()).unwrap().next(&[1, 2], 0), (0x102, 2));
        assert_eq!(parse_cmap(spaces(256).as_bytes()).unwrap().next(&[1, 2], 0), (1, 1));
        let long = |bytes: usize| {
            let s = format!("beginbfchar <01> <{}> endbfchar", "41".repeat(bytes));
            parse_cmap(s.as_bytes()).unwrap().unicode(1).map(|t| t.chars().count())
        };
        assert_eq!(long(MAX_DESTINATION_BYTES), Some(512));
        assert_eq!(long(MAX_DESTINATION_BYTES + 1), None);
    }

    #[test]
    fn font_cmap_edge_cases_follow_the_first_mapping() {
        // Empty and truncated programs map nothing; codes are then two bytes
        for source in ["", "begincidrange <00", "beginbfrange <0000> <0001>"] {
            let m = parse_cmap(source.as_bytes()).unwrap();
            assert_eq!((m.cid(0, 2), m.unicode(0), m.vertical), (0, None, false), "{source}");
            assert_eq!(m.next(&[1, 2, 3], 0), (0x102, 2));
            assert_eq!(m.next(&[1, 2, 3], 2), (3, 1));
        }
        // Overlapping ToUnicode ranges: the first in the file wins; a short list and an empty base map nothing
        let m = parse_cmap(b"beginbfrange <10> <20> <0041> <00> <30> <0061> <40> <42> [<0031>] <50> <51> <> endbfrange beginbfchar <11> <005A> endbfchar").unwrap();
        let text = |code| m.unicode(code);
        assert_eq!(text(0x10).as_deref(), Some("A"));
        assert_eq!(text(0x20).as_deref(), Some("Q"));
        assert_eq!(text(0x21).as_deref(), Some("\u{82}"));
        assert_eq!(text(0x0f).as_deref(), Some("p"));
        assert_eq!(text(0x11).as_deref(), Some("Z"));
        assert_eq!(text(0x40).as_deref(), Some("1"));
        assert_eq!((text(0x41), text(0x50), text(0x31)), (None, None, None));
        // Nesting past the parser's limit is an error
        assert!(parse_cmap("[".repeat(200).as_bytes()).is_err());
        assert!(predefined_cmap("Identity-V").unwrap().vertical);
        assert!(predefined_cmap("90ms-RKSJ-H").is_none());
    }

    #[test]
    fn font_cmap_looks_back_over_nested_cid_ranges_and_reads_wmode_zero() {
        // One wide range from code 0, then `inner` single codes from 0x10 that start after it
        let nested = |inner: usize| {
            let single: String = (0..inner).map(|i| format!("<{:02X}> <{:02X}> 500 ", 0x10 + i, 0x10 + i)).collect();
            let source = format!("/WMode 0 def begincidrange <00> <FF> 100 {single}endcidrange");
            parse_cmap(source.as_bytes()).unwrap()
        };
        // An inner range wins on its own code; after it the wide one applies again
        assert_eq!((nested(2).cid(0x10, 1), nested(2).cid(0x30, 1), nested(2).vertical), (500, 148, false));
        // The search looks at eight ranges before the nearest one, as v1.0 does
        assert_eq!((nested(8).cid(0x30, 1), nested(9).cid(0x30, 1)), (148, 0));
    }

    // ---- encodings and glyph names -------------------------------------------------------------------------

    #[test]
    fn font_encoding_names_and_their_limits() {
        // Unknown forms and values outside Unicode give nothing
        // uni names hold several UTF-16 units; a pair of them is one character
        assert!(base_encoding_by_name("MacExpertEncoding").is_none() && base_encoding_by_name("").is_none());
        let text = |name: &str| glyph_name_to_unicode(name);
        assert_eq!(text(""), None);
        assert_eq!(text("uni00410042").as_deref(), Some("AB"));
        assert_eq!(text("uniD835DC00").as_deref(), Some("\u{1d400}"));
        assert_eq!(text("u1F600").as_deref(), Some("\u{1f600}"));
        assert_eq!((text("uni20ac"), text("u110000"), text("uD800"), text("f_nosuch")), (None, None, None, None));
        // The u form has four to six digits
        assert_eq!((text("u41"), text("u041"), text("u0041").as_deref()), (None, None, Some("A")));
        // A ligature of 512 parts is the longest name read
        let name = |len: usize| format!("{}ff", "f_".repeat((len - 2) / 2));
        assert_eq!(text(&name(MAX_GLYPH_NAME_BYTES)).map(|t| t.chars().count()), Some(512));
        assert_eq!(text(&format!("{}f", name(MAX_GLYPH_NAME_BYTES))), None);
        assert_eq!(unicode_to_glyph_name(0x41), "A");
        assert_eq!(unicode_to_glyph_name(0x3a9), "uni03A9");
        assert_eq!(symbol_unicode(0x61), Some('α'));
        assert_eq!(symbol_unicode(0x1f), None);
        assert_eq!(dingbats_unicode(0x21), Some('\u{2701}'));
        assert_eq!((dingbats_unicode(0x20), dingbats_unicode(0xf0)), (None, None));
    }

    // ---- font dictionaries ---------------------------------------------------------------------------------

    #[test]
    fn font_simple_reads_widths_differences_and_text() {
        // An empty string has no glyphs, and a substituted space draws nothing
        // Differences override the base encoding from code 65
        // Codes outside /Widths take /MissingWidth
        let font = load(vec![
            (
                6,
                text(
                    "<< /Subtype /Type1 /BaseFont /ABCDEF+Helvetica /Encoding << /BaseEncoding /WinAnsiEncoding /Differences [65 /B /uni20AC] >> /FirstChar 65 /Widths [111 222] /FontDescriptor 7 0 R >>",
                ),
            ),
            (7, descriptor(32, "/MissingWidth 50 /Ascent 900 /Descent -100")),
        ]);
        let glyphs = font.decode(b"ABC ");
        assert_eq!(unicode_of(&glyphs), ["B", "€", "C", " "]);
        assert_eq!(widths_of(&glyphs), [111.0, 222.0, 50.0, 50.0]);
        assert_eq!(glyphs.iter().map(|g| g.is_space).collect::<Vec<_>>(), [false, false, false, true]);
        assert_eq!((font.name.as_str(), font.embedded, font.missing.clone()), ("Helvetica", false, None));
        assert_eq!((font.ascent, font.descent, font.vertical), (900.0, -100.0, false));
        assert!(font.decode(&[]).is_empty());
        assert!(outline_of(&font, b' ').is_none());
    }

    #[test]
    fn font_name_without_a_plus_sign_keeps_its_capitals() {
        // Only six capitals and a plus sign are a subset prefix
        let font = load(vec![(6, text("<< /Subtype /TrueType /BaseFont /ABCDEFGHI >>"))]);
        assert_eq!((font.name.as_str(), font.missing.as_deref()), ("ABCDEFGHI", Some("ABCDEFGHI")));
    }

    #[test]
    fn font_substitute_is_stretched_to_the_pdf_width_within_bounds() {
        // The bounds' right edge shows the horizontal stretch
        let edge = |width: u32| {
            let dict = format!("<< /Subtype /TrueType /BaseFont /MadeUp /FirstChar 72 /Widths [{width}] >>");
            let font = load(vec![(6, text(&dict))]);
            assert_eq!(font.missing.as_deref(), Some("MadeUp"));
            outline_of(&font, 72).unwrap().bounds().unwrap()[2]
        };
        // H advances 1479 of 2048 units: a width of 722 leaves it nearly alone; ratios are held in 0.5 to 2
        let plain = edge(722);
        assert!((edge(1444) / plain - 2.0).abs() < 1e-9);
        assert!((edge(9000) - edge(1500)).abs() < 1e-9);
        assert!((edge(10) - edge(300)).abs() < 1e-9);
    }

    #[test]
    fn font_missing_program_reports_an_unnamed_font_and_unknown_subtypes_load_nothing() {
        // A CID font on its own and a Type0 font without a descendant cannot be drawn
        let font = load(vec![(6, text("<< /Subtype /Type1 >>"))]);
        assert_eq!(font.missing.as_deref(), Some("unnamed"));
        assert_eq!((font.ascent, font.descent), (800.0, -200.0));
        for dict in ["<< >>", "<< /Subtype /CIDFontType2 >>", "<< /Subtype /Type0 >>"] {
            assert!(load_in(vec![(6, text(dict))]).1.is_none(), "{dict}");
        }
    }

    #[test]
    fn font_embedded_programs_answer_by_code() {
        // CFF: by name through /Differences; Type 1: by its own encoding
        let cff = load(embedded("Type1", "/Encoding << /Differences [66 /A] >>", 4, "FontFile3", &square_cff()));
        assert_eq!((cff.embedded, cff.missing.clone()), (true, None));
        let glyphs = cff.decode(b"B");
        assert_eq!((unicode_of(&glyphs), widths_of(&glyphs)), (vec!["A"], vec![500.0]));
        assert_eq!(outline_of(&cff, b'B').unwrap().bounds(), Some([0.1, 0.0, 0.6, 0.7000000000000001]));
        let program = type1(&[], &[("A", square_charstring())]);
        let t1 = load(embedded("Type1", "", 4, "FontFile", &program));
        let glyphs = t1.decode(b"AB");
        assert_eq!((unicode_of(&glyphs), widths_of(&glyphs)), (vec!["A", "B"], vec![600.0, 0.0]));
        assert_eq!(outline_of(&t1, b'A').unwrap().bounds(), Some([0.1, 0.0, 0.6, 0.7000000000000001]));
        assert!(outline_of(&t1, b'B').is_none());
        // The same outline is handed out again without being built again
        assert!(Arc::ptr_eq(&outline_of(&t1, b'A').unwrap(), &outline_of(&t1, b'A').unwrap()));
    }

    #[test]
    fn font_outline_cache_stops_growing_at_its_budget() {
        // A shared pointer shows a cache hit; a new one shows the budget is spent
        // 33,334 verbs per glyph: 119 codes fit in 4,000,000, the 120th does not
        let glyph = [op(&[0, 600], &[13]), op(&[1, 1], &[5]).repeat(33_333), vec![14]].concat();
        let program = type1(&[], &[("A", glyph)]);
        let differences = format!("/Encoding << /Differences [0 {}] >>", "/A ".repeat(121));
        let font = load(embedded("Type1", &differences, 4, "FontFile", &program));
        let outlines: Vec<_> = (0..121).map(|c| outline_of(&font, c).unwrap()).collect();
        assert!(Arc::ptr_eq(&outlines[118], &outline_of(&font, 118).unwrap()));
        let again = outline_of(&font, 119).unwrap();
        assert!(!Arc::ptr_eq(&outlines[119], &again));
        assert_eq!(again.coords(), outlines[0].coords());
    }

    #[test]
    fn font_type3_scales_widths_by_its_matrix_and_hands_out_procedures() {
        // Widths are in glyph space: 600 times 0.002 gives 1.2 text units, 1200 thousandths
        // Code 97 has a procedure, 98 a name without one, 99 a name that is not a stream
        let (doc, font) = load_in(vec![
            (
                6,
                text(
                    "<< /Subtype /Type3 /FontMatrix [0.002 0 0 0.002 0 0] /Encoding << /Differences [97 /sq /A /gone] >> /FirstChar 97 /Widths [600 700] /CharProcs << /sq 7 0 R /gone 12 >> >>",
                ),
            ),
            (7, stream("", b"600 0 d0")),
        ]);
        let font = font.unwrap();
        let glyphs = font.decode(b"abz");
        assert_eq!(widths_of(&glyphs), [1200.0, 1400.0000000000002, 0.0]);
        assert_eq!(unicode_of(&glyphs), ["", "A", ""]);
        assert_eq!((font.embedded, font.missing.clone()), (true, None));
        let info = font.type3.as_ref().unwrap();
        assert_eq!(info.matrix, [0.002, 0.0, 0.0, 0.002, 0.0, 0.0]);
        assert!(info.resources.is_none());
        let procedure = info.proc(&doc, 97).unwrap().unwrap();
        assert_eq!(doc.bytes(&procedure).unwrap(), b"600 0 d0");
        // No procedure of that name, not a stream, and no name at all
        for code in [98, 99, 122, 300] {
            assert!(info.proc(&doc, code).unwrap().is_none(), "{code}");
        }
        assert!(font.outline(&glyphs[0]).is_none());
    }

    /// A Type 0 font (6) with its descendant (9).
    fn type0(encoding: &str, descendant: &str, extra: Vec<(u32, Vec<u8>)>) -> PdfFont {
        // The descendant is object 9 so that tests can add objects after it
        let dict = format!("<< /Subtype /Type0 /BaseFont /ABCDEF+X /Encoding {encoding} /DescendantFonts [9 0 R] >>");
        let mut objects = vec![(6, text(&dict)), (9, text(descendant))];
        objects.extend(extra);
        load(objects)
    }

    #[test]
    fn font_composite_reads_w_w2_and_the_cid_map() {
        let program = true_type(&[(3, 1, format4(65, 67, 1))]);
        let font = type0(
            "/Identity-V",
            "<< /Subtype /CIDFontType2 /FontDescriptor 7 0 R /DW 600 /W [1 [100 200] 40 42 555 /junk 3 [12 0 R]] /DW2 [800 -900] /W2 [1 [-500 100 200] 40 41 -700 120 220] /CIDToGIDMap 11 0 R >>",
            vec![
                (7, descriptor(4, "/FontFile2 8 0 R")),
                (8, stream("", &program)),
                (11, stream("", &[0, 0, 0, 3, 0, 4])),
                (12, text("444")),
            ],
        );
        let glyphs = font.decode(&[0, 1, 0, 2, 0, 3, 0, 40, 0, 43]);
        assert_eq!(widths_of(&glyphs), [100.0, 200.0, 444.0, 555.0, 600.0]);
        assert_eq!(glyphs.iter().map(|g| g.key).collect::<Vec<_>>(), [1, 2, 3, 40, 43]);
        // The map sends CID 1 to glyph 3 ('C') and CID 2 to glyph 4, which no character reaches
        assert_eq!(unicode_of(&glyphs), ["C", "", "", "", ""]);
        // ISO 32000-2 §9.7.4.3: w1, then the position vector vx vy. v1.0 swaps the last two (README §4, L2)
        assert_eq!(glyphs[0].vertical, Some(VerticalMetrics { vx: 100.0, vy: 200.0, w1: -500.0 }));
        assert_eq!(glyphs[1].vertical, Some(VerticalMetrics { vx: 100.0, vy: 800.0, w1: -900.0 }));
        assert_eq!(glyphs[3].vertical, Some(VerticalMetrics { vx: 120.0, vy: 220.0, w1: -700.0 }));
        assert!(font.vertical && font.embedded);
        assert_eq!((font.ascent, font.descent), (880.0, -120.0));
        assert_eq!(font.outline(&glyphs[0]).unwrap().bounds().unwrap()[2], 0.3);
        // Past the end of the map is glyph 0, which is blank
        assert!(font.outline(&glyphs[2]).is_none());
    }

    #[test]
    fn font_composite_vertical_defaults_and_ranges_that_follow_each_other() {
        // No /DW2: v1.0 takes 880 and -1000, and half the width across
        let font = type0("/Identity-V", "<< /DW 600 /W2 [40 41 -700 120 220 50 50 -1 2 3] >>", Vec::new());
        let glyphs = font.decode(&[0, 32, 0, 41, 0, 50]);
        let vertical: Vec<_> = glyphs.iter().filter_map(|g| g.vertical).collect();
        assert_eq!(
            vertical,
            [
                VerticalMetrics { vx: 300.0, vy: 880.0, w1: -1000.0 },
                VerticalMetrics { vx: 120.0, vy: 220.0, w1: -700.0 },
                VerticalMetrics { vx: 2.0, vy: 3.0, w1: -1.0 },
            ]
        );
        // Word spacing is for the one byte code 32 only
        assert!(!glyphs[0].is_space);
    }

    #[test]
    fn font_composite_without_a_program_uses_to_unicode_and_the_pack() {
        // The encoding CMap is embedded and vertical; codes are one byte
        // Only the code with a ToUnicode entry can be drawn from the pack
        // The space rule counts a one byte code 32
        let dict = "<< /Subtype /Type0 /Encoding 11 0 R /DescendantFonts [9 0 R] /ToUnicode 10 0 R >>";
        let font = load(vec![
            (6, text(dict)),
            (9, text("<< /Subtype /CIDFontType0 >>")),
            (10, stream("", b"beginbfchar <20> <0041> endbfchar")),
            (
                11,
                stream(
                    "/WMode 1",
                    b"begincodespacerange <00> <7F> endcodespacerange begincidrange <20> <7E> 1 endcidrange",
                ),
            ),
        ]);
        let glyphs = font.decode(b" !");
        assert_eq!((glyphs[0].code, glyphs[0].key, glyphs[0].is_space), (0x20, 1, true));
        assert_eq!(unicode_of(&glyphs), ["A", ""]);
        assert_eq!(widths_of(&glyphs), [1000.0, 1000.0]);
        assert_eq!(font.missing.as_deref(), Some("unnamed"));
        assert!(font.vertical);
        assert!(font.outline(&glyphs[0]).is_some());
        assert!(font.outline(&glyphs[1]).is_none());
    }

    #[test]
    fn font_composite_with_an_unshipped_cmap_warns_and_reads_two_bytes() {
        // The name's -V ending still sets vertical writing
        let dict = "<< /Subtype /Type0 /Encoding /90ms-RKSJ-V /DescendantFonts [9 0 R] >>";
        let (doc, font) = load_in(vec![(6, text(dict)), (9, text("<< >>"))]);
        let font = font.unwrap();
        assert_eq!(doc.warnings(), [Warning { code: WarningCode::FeatureNotSupported, count: 1 }]);
        assert!(font.vertical);
        assert_eq!(font.decode(&[1, 2, 3]).iter().map(|g| g.key).collect::<Vec<_>>(), [0x102, 3]);
    }

    #[test]
    fn font_width_ranges_are_bounded() {
        // One range stops after 70,000 CIDs
        let font = type0("/Identity-H", "<< /W [0 4000000000 500 ] /W2 [] >>", Vec::new());
        assert_eq!(widths_of(&font.decode(&[0, 0, 0xff, 0xff])), [500.0, 500.0]);
        // The same range again and again: all entries together write at most 1,048,576 widths
        let repeated = |n: usize| {
            let dict = format!("<< /W [{} 5 [999]] >>", "0 69999 500 ".repeat(n));
            widths_of(&type0("/Identity-H", &dict, Vec::new()).decode(&[0, 5]))
        };
        assert_eq!(repeated(14), [999.0]);
        assert_eq!(repeated(15), [500.0]);
        // A first CID so large that adding one changes nothing: v1.0 never returns
        let endless = type0("/Identity-H", "<< /W [1000000000000000000000 1000000000000000000001 7] >>", Vec::new());
        assert_eq!(widths_of(&endless.decode(&[0, 1])), [1000.0]);
    }

    // ---- rendered text (F-PDF-09…12) -----------------------------------------------------------------------

    /// One page of 300 × 150 points with `content`, the fonts named in `resources` and `objects`; object 5 is
    /// Helvetica unless `objects` replaces it.
    fn page_pdf(content: &str, resources: &str, objects: Vec<(u32, Vec<u8>)>) -> Vec<u8> {
        let page = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 150] /Contents 4 0 R /Resources << /Font << {resources} >> >> >>"
        );
        let mut all = vec![
            (1, text("<< /Type /Catalog /Pages 2 0 R >>")),
            (2, text("<< /Type /Pages /Kids [3 0 R] /Count 1 >>")),
            (3, text(&page)),
            (4, stream("", content.as_bytes())),
            (5, text("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>")),
        ];
        // A caller's object takes the place of the default with its number
        for (num, body) in objects {
            all.retain(|o| o.0 != num);
            all.push((num, body));
        }
        all.sort_by_key(|o| o.0);
        // A classic table with exact offsets; numbers not listed are free
        // Numbers 1 to 4 are the page; fonts start at 5
        let size = all.iter().map(|o| o.0).max().unwrap() + 1;
        let mut out = b"%PDF-1.7\n".to_vec();
        let mut offsets = vec![None; size as usize];
        // Each object in number order, its offset noted
        for (num, body) in &all {
            offsets[*num as usize] = Some(out.len());
            out.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
            out.extend_from_slice(body);
            out.extend_from_slice(b"\nendobj\n");
        }
        // The table follows the last object
        let at = out.len();
        let mut table = format!("xref\n0 {size}\n0000000000 65535 f \n");
        for offset in offsets.iter().skip(1) {
            match offset {
                Some(o) => table.push_str(&format!("{o:010} 00000 n \n")),
                None => table.push_str("0000000000 00000 f \n"),
            }
        }
        table.push_str(&format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{at}\n%%EOF\n"));
        out.extend_from_slice(table.as_bytes());
        out
    }

    /// The handle over a page, with the font pack.
    fn opened(content: &str, resources: &str, objects: Vec<(u32, Vec<u8>)>) -> Box<dyn PdfHandle> {
        let deps = PdfDeps { fonts: pack(), ..PdfDeps::default() };
        let limits = limits_for(LimitsProfile::Desktop);
        open_pdf_with(page_pdf(content, resources, objects).into(), None, &limits, deps).unwrap()
    }

    fn bitmap(h: &dyn PdfHandle, scale: f64) -> Bitmap {
        h.render(&PageRenderRequest { page: 0, scale }, &CancelToken::default()).unwrap()
    }

    fn drawn(content: &str, resources: &str, objects: Vec<(u32, Vec<u8>)>) -> Bitmap {
        bitmap(opened(content, resources, objects).as_ref(), 1.0)
    }

    /// Where each glyph of a page's content was placed: text, x, y (top left origin) and advance, to 4 places.
    fn placed(content: &str) -> Vec<(String, f64, f64, f64)> {
        // The interpreter's own placements, which the text step builds its runs from
        let bytes = page_pdf(content, "/F1 5 0 R", vec![]);
        let doc = PdfDocument::open(bytes.into(), None, pdf_limits(&limits_for(LimitsProfile::Desktop))).unwrap();
        let (pages, _) = collect_pages(&doc, 10).unwrap();
        // Fresh stores, as for the first page a handle reads
        let fonts = pack();
        let (mut store, mut owners, mut images) = (FontStore::default(), ImageOwners::default(), Vec::new());
        let mut context = InterpContext {
            doc: &doc,
            fonts: &fonts,
            font_store: &mut store,
            hidden_ocgs: &HashSet::new(),
            owners: &mut owners,
            images: &mut images,
            reduced_jpeg: true,
            cancel: None,
        };
        // Four places, as the values were recorded
        let round = |v: f64| (v * 10_000.0).round() / 10_000.0;
        let page = interpret_page(&mut context, &pages[0]).unwrap();
        page.glyphs.iter().map(|g| (g.unicode.to_string(), round(g.x), round(g.y), round(g.dx))).collect()
    }

    /// Placements from v1.0: one row for each glyph.
    fn rows(list: &[(&str, f64, f64, f64)]) -> Vec<(String, f64, f64, f64)> {
        list.iter().map(|&(t, x, y, dx)| (t.to_owned(), x, y, dx)).collect()
    }

    // Ported: $SRC packages/engine-ts/test/pdf-fonts.test.ts "[F-PDF-09] positions text with Td, TD, T*, ' and \" and the leading"
    #[test]
    fn f_pdf_09_positions_text_with_the_line_operators_and_leading() {
        // Lines 20 points apart: Td, TD (which sets the leading), T*, ' and "
        let got = placed("BT /F1 12 Tf 10 100 Td (one) Tj 0 -20 TD (two) Tj T* (three) Tj (four) ' 2 1 (five) \" ET");
        // One row for each glyph: text, x, baseline from the top, advance
        let want = rows(&[
            ("o", 10.0, 50.0, 6.6738),
            ("n", 16.6738, 50.0, 6.6738),
            ("e", 23.3477, 50.0, 6.6738),
            ("t", 10.0, 70.0, 3.334),
            ("w", 13.334, 70.0, 8.666),
            ("o", 22.0, 70.0, 6.6738),
            ("t", 10.0, 90.0, 3.334),
            ("h", 13.334, 90.0, 6.6738),
            ("r", 20.0078, 90.0, 3.9961),
            ("e", 24.0039, 90.0, 6.6738),
            ("e", 30.6777, 90.0, 6.6738),
            ("f", 10.0, 110.0, 3.334),
            ("o", 13.334, 110.0, 6.6738),
            ("u", 20.0078, 110.0, 6.6738),
            ("r", 26.6816, 110.0, 3.9961),
            ("f", 10.0, 130.0, 3.334),
            ("i", 14.334, 130.0, 2.666),
            ("v", 18.0, 130.0, 6.0),
            ("e", 25.0, 130.0, 6.6738),
        ]);
        assert_eq!(got, want);
        // Character spacing 1 of `"` puts one point between the glyphs of the same word shown plainly
        // The same word without spacing for comparison
        let plain = placed("BT /F1 12 Tf 10 100 Td (five) Tj ET");
        let want = rows(&[
            ("f", 10.0, 50.0, 3.334),
            ("i", 13.334, 50.0, 2.666),
            ("v", 16.0, 50.0, 6.0),
            ("e", 22.0, 50.0, 6.6738),
        ]);
        assert_eq!(plain, want);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-fonts.test.ts "[F-PDF-09] applies character spacing, word spacing, horizontal scaling and rise"
    #[test]
    fn f_pdf_09_applies_spacing_scaling_and_rise() {
        // "a b" at size 20, then with Tc, Tw, Tz and Ts in turn
        let line = |state: &str| placed(&format!("BT /F1 20 Tf {state} 0 0 Td (a b) Tj ET"));
        let want = |x: [f64; 3], y: f64, dx: [f64; 3]| {
            rows(&[("a", x[0], y, dx[0]), (" ", x[1], y, dx[1]), ("b", x[2], y, dx[2])])
        };
        // Advances of a, space and b at size 20
        let full = [11.123, 5.5566, 11.123];
        assert_eq!(line(""), want([0.0, 11.123, 16.6797], 150.0, full));
        assert_eq!(line("5 Tc"), want([0.0, 16.123, 26.6797], 150.0, full));
        assert_eq!(line("30 Tw"), want([0.0, 11.123, 46.6797], 150.0, full));
        assert_eq!(line("50 Tz"), want([0.0, 5.5615, 8.3398], 150.0, [5.5615, 2.7783, 5.5615]));
        assert_eq!(line("10 Ts"), want([0.0, 11.123, 16.6797], 140.0, full));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-fonts.test.ts "[F-PDF-09] moves with TJ adjustments and Tm"
    #[test]
    fn f_pdf_09_moves_with_tj_adjustments_and_tm() {
        // -1000 thousandths moves right by one em; Tm sets the position and scales the text
        let got = placed("BT /F1 20 Tf 0 0 Td [(A) -1000 (B)] TJ ET");
        assert_eq!(got, rows(&[("A", 0.0, 150.0, 13.3398), ("B", 33.3398, 150.0, 13.3398)]));
        let got = placed("BT /F1 20 Tf 0 0 Td (AB) Tj ET");
        assert_eq!(got, rows(&[("A", 0.0, 150.0, 13.3398), ("B", 13.3398, 150.0, 13.3398)]));
        let got = placed("BT /F1 10 Tf 2 0 0 2 50 70 Tm (AB) Tj ET");
        assert_eq!(got, rows(&[("A", 50.0, 80.0, 13.3398), ("B", 63.3398, 80.0, 13.3398)]));
    }

    /// One line of text in font /F1.
    fn show(size: u32, x: u32, y: u32, line: &str) -> String {
        format!("BT /F1 {size} Tf {x} {y} Td ({line}) Tj ET")
    }

    /// Whether the device pixel of user point (x, y) is dark.
    fn dark(b: &Bitmap, x: usize, y: usize) -> bool {
        let i = ((b.height as usize - y) * b.width as usize + x) * 4;
        b.rgba[i..i + 3].iter().all(|&v| v < 100)
    }

    /// Pixels with a channel below 200.
    fn inked(b: &Bitmap) -> usize {
        b.rgba.as_chunks::<4>().0.iter().filter(|p| p[..3].iter().any(|&v| v < 200)).count()
    }

    // Ported: $SRC packages/engine-ts/test/pdf-fonts.test.ts "[F-PDF-09] applies /Differences over a base encoding"
    #[test]
    fn f_pdf_09_applies_differences_over_a_base_encoding() {
        // Code 65 redefined as /B: drawing "A" gives the pixels of "B"
        let font = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding << /Type /Encoding /BaseEncoding /WinAnsiEncoding /Differences [65 /B] >> >>";
        let a = drawn(&show(60, 20, 40, "A").replace("/F1", "/F2"), "/F1 6 0 R /F2 6 0 R", vec![(6, text(font))]);
        let b = drawn(&show(60, 20, 40, "B"), "/F1 5 0 R", vec![]);
        assert!(inked(&b) > 100);
        assert!(a.rgba == b.rgba);
    }

    /// Glyph id and width in thousandths of a character of Liberation Sans.
    fn glyph(ch: char) -> (u16, u32) {
        // Read from the face itself, so the fixture matches the pack
        let face = Font::parse(liberation().into(), false).unwrap();
        let id = face.glyph_id(u32::from(ch));
        let width = (f64::from(face.advance(id)) * 1000.0 / f64::from(face.units_per_em)).round();
        (id, width as u32)
    }

    const DESCRIPTOR_END: &str = "/ItalicAngle 0 /Ascent 905 /Descent -212 /CapHeight 700 /StemV 80";

    /// Font (6), descriptor (7) and FontFile2 (8) of an embedded TrueType simple font, numbers moved by `by`.
    fn embedded_tt(by: u32) -> Vec<(u32, Vec<u8>)> {
        // Widths for the printable ASCII range
        let widths: Vec<String> = (32..127u8).map(|c| glyph(char::from(c)).1.to_string()).collect();
        let font = format!(
            "<< /Type /Font /Subtype /TrueType /BaseFont /ABCDEF+LiberationSans /FirstChar 32 /LastChar 126 /Widths [{}] /Encoding /WinAnsiEncoding /FontDescriptor {} 0 R >>",
            widths.join(" "),
            7 + by
        );
        let descriptor = format!(
            "<< /Type /FontDescriptor /FontName /ABCDEF+LiberationSans /Flags 32 /FontBBox [-200 -200 1200 1000] {DESCRIPTOR_END} /FontFile2 {} 0 R >>",
            8 + by
        );
        // The whole face is embedded as the program
        let program = liberation();
        let file = stream(&format!("/Length1 {}", program.len()), &program);
        vec![(6 + by, text(&font)), (7 + by, text(&descriptor)), (8 + by, file)]
    }

    // Ported: $SRC packages/engine-ts/test/pdf-fonts.test.ts "[F-PDF-10] draws an embedded TrueType exactly like the same face substituted"
    #[test]
    fn f_pdf_10_draws_an_embedded_truetype_like_the_substitute() {
        // Embedded Liberation Sans equals the substitute for Helvetica, but for the rounding of /Widths
        let line = show(36, 10, 60, "Hello, World! 0123");
        let embedded = bitmap(opened(&line, "/F1 6 0 R", embedded_tt(0)).as_ref(), 1.5);
        let substitute = bitmap(opened(&line, "/F1 5 0 R", vec![]).as_ref(), 1.5);
        assert!(inked(&embedded) > 1000);
        // Under 2 % of the inked pixels may differ noticeably
        let pairs = embedded.rgba.as_chunks::<4>().0.iter().zip(substitute.rgba.as_chunks::<4>().0);
        let differing = pairs.filter(|(a, b)| a[0].abs_diff(b[0]) > 48).count();
        assert!(differing * 50 < inked(&substitute), "{differing}");
    }

    /// Font (6), descriptor (7) and program (8) of a one-glyph font, "A" at code 65, 600 wide.
    fn square(encoding: &str, key: &str, dict: &str, program: &[u8]) -> Vec<(u32, Vec<u8>)> {
        // The descriptor names the stream the program is under
        let font = format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /ABCDEF+Test /FirstChar 65 /LastChar 65 /Widths [600] {encoding} /FontDescriptor 7 0 R >>"
        );
        let descriptor = format!(
            "<< /Type /FontDescriptor /FontName /ABCDEF+Test /Flags 4 /FontBBox [0 0 700 700] /ItalicAngle 0 /Ascent 700 /Descent 0 /CapHeight 700 /StemV 80 /{key} 8 0 R >>"
        );
        // The three objects in the order they refer to each other
        vec![(6, text(&font)), (7, text(&descriptor)), (8, stream(dict, program))]
    }

    // Ported: $SRC packages/engine-ts/test/pdf-fonts.test.ts "[F-PDF-10] draws an embedded CFF (Type1C) font through the charset and /Differences"
    #[test]
    fn f_pdf_10_draws_an_embedded_cff_font() {
        // The only glyph is a 500 × 700 square from x = 100 units: at size 100, 50 × 70 points, 10 right of the origin
        let program = include_bytes!("data/square.cff");
        let font = square("/Encoding << /Differences [65 /A] >>", "FontFile3", "/Subtype /Type1C", program);
        let b = drawn(&show(100, 50, 30, "A"), "/F1 6 0 R", font);
        assert!(dark(&b, 85, 60));
        assert!(!dark(&b, 55, 60));
        assert!(!dark(&b, 85, 105));
        // The parser alone: two glyphs, the name from the charset and the lookup by name
        let parsed = parse_cff(program).unwrap();
        assert_eq!(parsed.num_glyphs(), 2);
        assert_eq!(parsed.glyph_name(1).as_deref(), Some("A"));
        assert_eq!(parsed.gid_by_name("A"), Some(1));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-fonts.test.ts "[F-PDF-10] draws an embedded Type 1 font (eexec and charstring encryption)"
    #[test]
    fn f_pdf_10_draws_an_embedded_type_1_font() {
        // The same square as an encrypted Type 1 charstring
        let program = include_bytes!("data/square.pfb");
        let font = square("", "FontFile", "/Length1 100 /Length2 100 /Length3 0", program);
        let b = drawn(&show(100, 50, 30, "A"), "/F1 6 0 R", font);
        assert!(dark(&b, 85, 60));
        assert!(!dark(&b, 55, 60));
        // The parser alone: the glyph, the built-in encoding's name for it and the width from hsbw
        let parsed = parse_type1(program).unwrap();
        assert!(parsed.has("A"));
        assert_eq!(parsed.encoding()[65].as_deref(), Some("A"));
        assert_eq!(parsed.width("A"), Some(600.0));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-fonts.test.ts "[F-PDF-10] ignores a damaged font program and draws the substitute instead"
    #[test]
    fn f_pdf_10_draws_the_substitute_for_a_damaged_program() {
        // Noise as FontFile2: the text is still drawn
        let noise: Vec<u8> = (0..300u32).map(|i| ((i * 37) & 255) as u8).collect();
        let font = "<< /Type /Font /Subtype /TrueType /BaseFont /Arial /FirstChar 32 /LastChar 126 /Encoding /WinAnsiEncoding /FontDescriptor 7 0 R >>";
        let descriptor = "<< /Type /FontDescriptor /FontName /Arial /Flags 32 /FontFile2 8 0 R >>";
        let objects = vec![(6, text(font)), (7, text(descriptor)), (8, stream("", &noise))];
        let h = opened(&show(40, 10, 60, "Hi"), "/F1 6 0 R", objects);
        assert!(inked(&bitmap(h.as_ref(), 1.0)) > 300);
        // As v1.0: a program that does not parse is dropped without a warning
        assert_eq!(h.warnings(), Vec::new());
    }

    // Ported: $SRC packages/engine-ts/test/pdf-fonts.test.ts "[F-PDF-11] writes vertically with Identity-V (glyphs stack downwards)"
    #[test]
    fn f_pdf_11_writes_vertically_with_identity_v() {
        // A Type 0 font over the embedded face, glyph ids as character ids
        let used: Vec<(u16, u32)> = "HI".chars().map(glyph).collect();
        let widths: Vec<String> = used.iter().map(|(id, w)| format!("{id} [{w}]")).collect();
        let font = "<< /Type /Font /Subtype /Type0 /BaseFont /ABCDEF+LiberationSans /Encoding /Identity-V /DescendantFonts [9 0 R] >>";
        let descendant = format!(
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /ABCDEF+LiberationSans /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor 7 0 R /CIDToGIDMap /Identity /DW 600 /W [{}] >>",
            widths.join(" ")
        );
        let mut objects = embedded_tt(0);
        objects.retain(|o| o.0 != 6);
        objects.extend([(6, text(font)), (9, text(&descendant))]);
        // Two glyphs at 50 points advance 50 points down each
        let hex: String = used.iter().map(|(id, _)| format!("{id:04x}")).collect();
        let b = drawn(&format!("BT /F1 50 Tf 150 120 Td <{hex}> Tj ET"), "/F1 6 0 R", objects);
        // The box of the dark pixels
        let black: Vec<(usize, usize)> = (0..b.rgba.len() / 4)
            .filter(|&i| b.rgba[i * 4] < 128)
            .map(|i| (i % b.width as usize, i / b.width as usize))
            .collect();
        let span = |v: Vec<usize>| v.iter().max().unwrap() - v.iter().min().unwrap();
        assert!(span(black.iter().map(|p| p.1).collect()) > 60);
        assert!(span(black.iter().map(|p| p.0).collect()) < 45);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-fonts.test.ts "[F-PDF-12] reports fonts that are neither embedded nor standard, and only those"
    #[test]
    fn f_pdf_12_reports_only_fonts_neither_embedded_nor_standard() {
        // Garamond is substituted and reported; Helvetica is standard; the embedded subset is not reported
        let mut objects = embedded_tt(10);
        let garamond = "<< /Type /Font /Subtype /Type1 /BaseFont /Garamond-Bold /Encoding /WinAnsiEncoding >>";
        objects.push((6, text(garamond)));
        let content = "BT /F1 12 Tf 10 100 Td (a) Tj /F2 12 Tf (b) Tj /F3 12 Tf (c) Tj ET";
        let h = opened(content, "/F1 5 0 R /F2 6 0 R /F3 16 0 R", objects);
        // One name, counted once
        assert_eq!(h.missing_fonts(), vec!["Garamond-Bold".to_owned()]);
        assert_eq!(h.warnings(), vec![Warning { code: WarningCode::FontsSubstituted, count: 1 }]);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-fonts.test.ts "[F-PDF-12] stretches a substituted glyph to the PDF's /Widths so layout matches the document"
    #[test]
    fn f_pdf_12_stretches_a_substitute_to_the_widths() {
        // A width of twice the usual advance draws a wider glyph
        let extent = |width: u32| {
            let font = format!(
                "<< /Type /Font /Subtype /TrueType /BaseFont /MadeUpSans /FirstChar 72 /LastChar 72 /Widths [{width}] /Encoding /WinAnsiEncoding >>"
            );
            let b = drawn(&show(60, 10, 40, "H"), "/F1 6 0 R", vec![(6, text(&font))]);
            let columns: Vec<usize> =
                (0..b.rgba.len() / 4).filter(|&i| b.rgba[i * 4] < 128).map(|i| i % b.width as usize).collect();
            columns.iter().max().unwrap() - columns.iter().min().unwrap()
        };
        // More than one and a half times as wide
        assert!(extent(1400) * 2 > extent(700) * 3);
    }

    // ---- what needs the text layer -----------------------------------------------------------------------

    /// Font (6) and objects of a Type 0 font over the embedded face, glyph ids as character ids, for `used`.
    fn cid_font(to_unicode: bool, used: &str) -> Vec<(u32, Vec<u8>)> {
        let glyphs: Vec<(char, u16, u32)> = used.chars().map(|c| (c, glyph(c).0, glyph(c).1)).collect();
        let map = if to_unicode { "/ToUnicode 10 0 R" } else { "" };
        // Identity-H: two bytes per glyph
        let font = format!(
            "<< /Type /Font /Subtype /Type0 /BaseFont /ABCDEF+LiberationSans /Encoding /Identity-H /DescendantFonts [9 0 R] {map} >>"
        );
        let widths: Vec<String> = glyphs.iter().map(|(_, id, w)| format!("{id} [{w}]")).collect();
        let descendant = format!(
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /ABCDEF+LiberationSans /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor 7 0 R /CIDToGIDMap /Identity /DW 600 /W [{}] >>",
            widths.join(" ")
        );
        // The map back from glyph id to character
        let pairs: Vec<String> =
            glyphs.iter().map(|(c, id, _)| format!("<{id:04x}> <{:04x}>", u32::from(*c))).collect();
        let cmap = format!(
            "/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapName /Adobe-Identity-UCS def /CMapType 2 def 1 begincodespacerange <0000> <FFFF> endcodespacerange {} beginbfchar {} endbfchar endcmap",
            glyphs.len(),
            pairs.join(" ")
        );
        // The descriptor and program are the simple font's
        let mut objects = embedded_tt(0);
        objects.retain(|o| o.0 != 6);
        objects.extend([(6, text(&font)), (9, text(&descendant)), (10, stream("", cmap.as_bytes()))]);
        objects
    }

    /// `line` shown with two-byte glyph ids.
    fn show_ids(line: &str) -> String {
        let hex: String = line.chars().map(|c| format!("{:04x}", glyph(c).0)).collect();
        format!("BT /F1 36 Tf 10 60 Td <{hex}> Tj ET")
    }

    // Ported: $SRC packages/engine-ts/test/pdf-fonts.test.ts "[F-PDF-09] honours the text rendering modes: invisible, stroke, and clip"
    #[test]
    fn f_pdf_09_honours_the_text_rendering_modes() {
        // Mode 3 draws nothing but the text stays; mode 1 outlines; mode 7 clips a later fill to the glyphs
        let draw = |content: &str| drawn(content, "/F1 5 0 R", vec![]);
        let fill = inked(&draw("BT /F1 80 Tf 20 50 Td (HI) Tj ET"));
        assert_eq!(inked(&draw("BT /F1 80 Tf 3 Tr 20 50 Td (HI) Tj ET")), 0);
        let stroke = inked(&draw("BT /F1 80 Tf 1 Tr 1 w 20 50 Td (HI) Tj ET"));
        assert!(stroke > 200 && stroke < fill, "{stroke} {fill}");
        // A red fill over the clip shows the glyph shapes
        let clipped = draw("BT /F1 80 Tf 7 Tr 20 50 Td (HI) Tj ET 1 0 0 rg 0 0 300 150 re f");
        let red = clipped.rgba.as_chunks::<4>().0.iter().filter(|p| p[..3].iter().any(|&v| v < 250)).count();
        assert!(red > fill / 2 && red < 300 * 150 / 3, "{red} {fill}");
        let hidden = opened("BT /F1 80 Tf 3 Tr 20 50 Td (HI) Tj ET", "/F1 5 0 R", vec![]);
        assert_eq!(hidden.text(None), "HI");
    }

    // Ported: $SRC packages/engine-ts/test/pdf-fonts.test.ts "[F-PDF-11] draws Identity-H text like the simple font and maps it back with /ToUnicode"
    #[test]
    fn f_pdf_11_draws_identity_h_like_the_simple_font_and_maps_it_back() {
        // Glyph ids draw what the character codes draw
        let h = opened(&show_ids("Hello, World!"), "/F1 6 0 R", cid_font(true, "Helo, Wrd!"));
        let simple = drawn(&show(36, 10, 60, "Hello, World!"), "/F1 6 0 R", embedded_tt(0));
        assert!(bitmap(h.as_ref(), 1.0).rgba == simple.rgba);
        assert_eq!(h.text(None), "Hello, World!");
    }

    // Ported: $SRC packages/engine-ts/test/pdf-fonts.test.ts "[F-PDF-11] recovers text from an embedded TrueType's own cmap when there is no ToUnicode"
    #[test]
    fn f_pdf_11_recovers_text_from_the_fonts_own_cmap() {
        // Glyph ids are mapped back through the face's Unicode table
        let h = opened(&show_ids("Hello World"), "/F1 6 0 R", cid_font(false, "Helo Wrd"));
        assert_eq!(h.text(None), "Hello World");
    }

    // Ported: $SRC packages/engine-ts/test/pdf-fonts.test.ts "[F-PDF-11] runs Type 3 glyph procedures, coloured by the current fill colour for d1 glyphs"
    #[test]
    fn f_pdf_11_runs_type_3_glyph_procedures_in_the_fill_colour() {
        // A 500-unit square: at size 100 it is 50 points
        let font = "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 500 500] /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /sq 7 0 R >> /Encoding << /Type /Encoding /Differences [97 /sq] >> /FirstChar 97 /LastChar 97 /Widths [600] /Resources << >> >>";
        let procedure = stream("", b"600 0 0 0 500 500 d1 0 0 500 500 re f");
        let h =
            opened("1 0 0 rg BT /F1 100 Tf 50 40 Td (aa) Tj ET", "/F1 6 0 R", vec![(6, text(font)), (7, procedure)]);
        let b = bitmap(h.as_ref(), 1.0);
        let at = |x: usize, y: usize| {
            let i = ((b.height as usize - y) * b.width as usize + x) * 4;
            [b.rgba[i], b.rgba[i + 1], b.rgba[i + 2]]
        };
        // The second glyph starts one width (60 points) further right
        assert_eq!((at(75, 65), at(135, 65), at(105, 65)), ([255, 0, 0], [255, 0, 0], [255, 255, 255]));
        assert_eq!(h.text(None), "");
    }

    // Ported: $SRC packages/engine-ts/test/pdf-fonts.test.ts "[F-PDF-12] draws the standard 14 families and Symbol / ZapfDingbats through the font pack"
    #[test]
    fn f_pdf_12_draws_the_standard_families_through_the_font_pack() {
        let page = |base: &str, line: &str| {
            let font = format!("<< /Type /Font /Subtype /Type1 /BaseFont /{base} >>");
            opened(&show(40, 10, 50, line), "/F1 6 0 R", vec![(6, text(&font))])
        };
        // Every family leaves ink
        let families = ["Helvetica", "Helvetica-Bold", "Times-Roman", "Times-Italic", "Courier"];
        for base in families.into_iter().chain(["Courier-BoldOblique", "Symbol", "ZapfDingbats"]) {
            assert!(inked(&bitmap(page(base, "aKq").as_ref(), 1.0)) > 100, "{base}");
        }
        // Symbol's own encoding reads a and b as the Greek letters
        assert_eq!(page("Symbol", "ab").text(None), "\u{3b1}\u{3b2}");
    }

    #[test]
    fn f_pdf_10_a_font_that_cannot_be_read_warns_once_and_the_page_goes_on() {
        // The widths are an object nested past the parser's limit, so loading the font fails (opening does not read them)
        let nested = format!("{}{}", "[".repeat(5_000), "]".repeat(5_000));
        let font = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /FirstChar 97 /Widths 7 0 R >>";
        let content = "BT /F1 12 Tf (a) Tj /F1 12 Tf (b) Tj ET 1 0 0 rg 0 0 50 50 re f";
        let h = opened(content, "/F1 6 0 R", vec![(6, text(font)), (7, text(&nested))]);
        assert!(inked(&bitmap(h.as_ref(), 1.0)) > 2000);
        assert_eq!(h.warnings(), vec![Warning { code: WarningCode::FontNotLoaded, count: 1 }]);
    }
}
