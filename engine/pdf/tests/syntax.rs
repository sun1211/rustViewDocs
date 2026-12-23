//! PDF reader (F-PDF-01…06): detection, syntax, repair, filters, encryption and the page tree. The test writer is the
//! part of v1.0's `test/fixtures/pdf.ts` these cases use; encrypted files come from v1.0 itself (`data/crypt.json`).
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

// The module name puts every test under `test(syntax)`, the step's test command
mod syntax {
    use std::sync::Arc;

    use miniz_oxide::deflate::compress_to_vec_zlib;
    use serde_json::Value;
    use vd_contracts::{
        CancelToken, CivilDateTime, DocumentEngine, DocumentKind, EngineDocument, EngineError, EngineOpenRequest,
        OpenLimits, PageRenderRequest, PdfHandle, Secret, SizePt, Warning, WarningCode,
    };
    use vd_engine::RustEngine;
    use vd_engine_pdf::document::{PdfDocument, pdf_limits};
    use vd_engine_pdf::filters::{decode_stream, inflate, lzw_decode};
    use vd_engine_pdf::objects::{PdfDict, PdfObj, PdfRef, PdfStream, entry, text_of};
    use vd_engine_pdf::parser::Lexer;
    use vd_engine_pdf::{PdfDeps, open_pdf, open_pdf_with};
    use vd_formats::{LimitsProfile, detect_kind, format_for_extension, limits_for};

    use crate::common::{pack, variant};

    fn desktop() -> OpenLimits {
        limits_for(LimitsProfile::Desktop)
    }

    fn open(bytes: &[u8]) -> Result<Box<dyn PdfHandle>, EngineError> {
        open_pdf(bytes.into(), None, &desktop())
    }

    fn size(h: &dyn PdfHandle, page: u32) -> SizePt {
        h.page_size(page).unwrap()
    }

    fn request(name: &str, bytes: &[u8], limits: OpenLimits) -> EngineOpenRequest {
        let today = CivilDateTime { year: 2026, month: 1, day: 15, hour: 12, minute: 0, second: 0 };
        EngineOpenRequest { name: name.to_owned(), bytes: Arc::from(bytes), password: None, limits, today }
    }

    /// Objects written in number order with a classic cross-reference table, after `junk` bytes.
    fn build(objects: &[(u32, Vec<u8>)], info: Option<u32>, junk: usize) -> Vec<u8> {
        let mut out = Vec::new();
        if junk > 0 {
            out.extend(std::iter::repeat_n(b'x', junk));
            out.push(b'\n');
        }
        // Offsets are relative to the header, so files with junk before it still have correct tables
        let header = out.len();
        out.extend_from_slice(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n");
        // One table entry per number up to the highest; gaps are free
        let size = objects.iter().map(|o| o.0).max().unwrap() + 1;
        let mut offsets = vec![None; size as usize];
        for (num, body) in objects {
            offsets[*num as usize] = Some(out.len() - header);
            out.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
            out.extend_from_slice(body);
            out.extend_from_slice(b"\nendobj\n");
        }
        // startxref is the table itself, counted from the header
        let at = out.len() - header;
        let mut table = format!("xref\n0 {size}\n0000000000 65535 f \n");
        for offset in offsets.iter().skip(1) {
            match offset {
                Some(o) => table.push_str(&format!("{o:010} 00000 n \n")),
                None => table.push_str("0000000000 00000 f \n"),
            }
        }
        // The trailer names the catalog, always object 1, and /Info when there is one
        let info = info.map(|n| format!("/Info {n} 0 R")).unwrap_or_default();
        table.push_str(&format!("trailer\n<< /Size {size} /Root 1 0 R {info} >>\nstartxref\n{at}\n%%EOF\n"));
        out.extend_from_slice(table.as_bytes());
        out
    }

    /// A file of text objects numbered as given.
    fn file(objects: &[(u32, &str)]) -> Vec<u8> {
        let objects: Vec<_> = objects.iter().map(|(n, b)| (*n, b.as_bytes().to_vec())).collect();
        build(&objects, None, 0)
    }

    /// A one-page Letter file with a Helvetica text line, a red rectangle and /Info.
    fn simple(junk: usize) -> Vec<u8> {
        // The content stream is Flate-compressed, as in v1.0’s writer
        let content =
            compress_to_vec_zlib(b"BT /F1 24 Tf 72 700 Td (Hello PDF world) Tj ET\n1 0 0 rg 72 500 100 50 re f\n", 6);
        let mut stream = format!("<<  /Filter /FlateDecode /Length {} >>\nstream\n", content.len()).into_bytes();
        stream.extend_from_slice(&content);
        stream.extend_from_slice(b"\nendstream");
        // Every other object is plain text
        let text = |s: &str| s.as_bytes().to_vec();
        // One page tree node, one page, its content, one font and /Info
        build(
            &[
                (1, text("<< /Type /Catalog /Pages 2 0 R >>")),
                (2, text("<< /Type /Pages /Kids [3 0 R] /Count 1 >>")),
                (
                    3,
                    text(
                        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>",
                    ),
                ),
                (4, stream),
                (5, text("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>")),
                (6, text("<< /Title (Test Title) /Author (Test Author) >>")),
            ],
            Some(6),
            junk,
        )
    }

    /// A one-page file with extra page entries over a media box.
    fn page_with(entries: &str, media_box: &str) -> Vec<u8> {
        // The caller’s entries are spliced into the page dictionary
        let page =
            format!("<< /Type /Page /Parent 2 0 R /MediaBox {media_box} /Contents 4 0 R /Resources << >> {entries} >>");
        // An empty content stream: only the page box matters here
        file(&[
            (1, "<< /Type /Catalog /Pages 2 0 R >>"),
            (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>"),
            (3, &page),
            (4, "<<  /Length 0 >>\nstream\n\nendstream"),
        ])
    }

    /// A stream object over raw bytes for filter tests.
    fn stream(filters: &[&str], data: &[u8], parms: Option<&[(&str, f64)]>) -> PdfStream {
        // The filters are listed by name, in the order they apply
        let mut dict = PdfDict::new();
        let names: Vec<PdfObj> = filters.iter().map(|f| PdfObj::name_of(f)).collect();
        dict.insert("Filter".into(), PdfObj::Array(names.into()));
        // The parameters line up with the first filter
        if let Some(parms) = parms {
            let map: PdfDict = parms.iter().map(|&(k, v)| (k.to_owned(), PdfObj::Num(v))).collect();
            dict.insert("DecodeParms".into(), PdfObj::Array(vec![PdfObj::Dict(Arc::new(map))].into()));
        }
        PdfStream::new(dict, data.to_vec(), 1, 0)
    }

    fn run(s: &PdfStream) -> Vec<u8> {
        decode_stream(s, &|o| Ok(o.clone()), 1 << 20).unwrap().data
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-01] detects PDFs by content, whatever the extension says"
    #[test]
    fn f_pdf_01_detects_pdfs_by_content_whatever_the_extension_says() {
        // A renamed file is still a PDF: the %PDF- header decides
        let bytes = simple(0);
        let d = detect_kind(&bytes, "report.bin");
        assert_eq!((d.kind, d.format, d.container), (Some(DocumentKind::Pdf), Some("pdf"), vd_formats::Container::Pdf));
        // The engine's own sniff agrees and reports an unencrypted PDF
        let det = RustEngine::new().detect(&bytes, "report.bin").unwrap();
        assert_eq!((det.kind, det.format.as_str(), det.encrypted), (DocumentKind::Pdf, "pdf", false));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-01] accepts junk before the header only when the extension says pdf"
    #[test]
    fn f_pdf_01_accepts_junk_before_the_header_only_when_the_extension_says_pdf() {
        // Acrobat tolerates up to a KiB of junk before %PDF-; without the extension that is too weak a signal
        let junky = simple(100);
        assert_eq!(detect_kind(&junky, "a.pdf").kind, Some(DocumentKind::Pdf));
        assert_eq!(detect_kind(&junky, "a.dat").kind, None);
        // The format matrix lists the extension as openable with password support
        let row = format_for_extension("x.PDF").unwrap();
        assert_eq!((row.kind, row.openable, row.password), (DocumentKind::Pdf, true, true));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-01] opens as the pdf kind with title, author and counts"
    #[test]
    fn f_pdf_01_opens_as_the_pdf_kind_with_title_author_and_counts() {
        // Info strings are PDF text strings; the counts come from the page tree
        let doc = RustEngine::new().open(request("a.pdf", &simple(0), desktop()), &CancelToken::default());
        let Ok(EngineDocument::Pdf(h)) = doc else { panic!("not a PDF") };
        assert_eq!(h.kind(), DocumentKind::Pdf);
        assert_eq!(h.page_count(), 1);
        let info = h.info();
        assert_eq!((info.kind, info.source_format.as_str(), info.encrypted), (DocumentKind::Pdf, "pdf", false));
        assert_eq!((info.title.as_deref(), info.author.as_deref()), (Some("Test Title"), Some("Test Author")));
        // A healthy file reports nothing
        assert_eq!(h.warnings(), Vec::new());
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-02] parses names, strings, numbers and nested containers leniently"
    #[test]
    fn f_pdf_02_parses_names_strings_numbers_and_nested_containers_leniently() {
        // A name with a #xx escape, a string with parentheses, octal and \n escapes, an odd-length hex string, odd
        // numbers and a reference
        let source = br"<< /A#42C (a\(b\)\101\n) /H <48 65 6C6C6F7> /N [ -.5 +3 --2 4. 1 0 R ] /T true /Z null >>";
        let PdfObj::Dict(d) = Lexer::new(source, 0).read_object(true).unwrap() else { panic!("not a dictionary") };
        assert_eq!(d.keys().collect::<Vec<_>>(), ["ABC", "H", "N", "T", "Z"]);
        // The name decoded #42 to B; the strings decoded their escapes
        assert_eq!(entry(&d, "ABC").as_string().unwrap(), b"a(b)A\n");
        assert_eq!(entry(&d, "H").as_string().unwrap(), b"Hellop");
        let n = entry(&d, "N").as_array().unwrap();
        let numbers: Vec<_> = n[..4].iter().map(|x| x.number().unwrap()).collect();
        assert_eq!(numbers, [-0.5, 3.0, -2.0, 4.0]);
        assert!(matches!(n[4], PdfObj::Ref(PdfRef { num: 1, gen_num: 0 })));
        assert!(matches!(entry(&d, "T"), PdfObj::Bool(true)));
        assert!(entry(&d, "Z").is_null());
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-03] fails with CorruptDocumentError when there is no catalog at all"
    #[test]
    fn f_pdf_03_fails_with_corrupt_document_error_when_there_is_no_catalog_at_all() {
        // Nothing to show: a typed error, not a crash
        let got = open(b"%PDF-1.4\n1 0 obj\n<< /Foo /Bar >>\nendobj\n%%EOF").map(|_| ());
        assert_eq!(got, Err(EngineError::CorruptDocument { reason: "no document catalog".into() }));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-04] decodes LZW (the ISO 32000 example), ASCII85, ASCIIHex and RunLength"
    #[test]
    fn f_pdf_04_decodes_lzw_ascii85_ascii_hex_and_run_length() {
        // Known vectors: LZW example of §7.4.4.2; "Man " in ASCII85; "Hello" in hex; a literal run and a repeat run
        let lzw = lzw_decode(&[0x80, 0x0b, 0x60, 0x50, 0x22, 0x0c, 0x0c, 0x85, 0x01], true, 100).unwrap();
        assert_eq!(lzw.data, [45, 45, 45, 45, 45, 65, 45, 45, 45, 66]);
        assert_eq!(run(&stream(&["ASCII85Decode"], b"<~9jqo^~>", None)), b"Man ");
        assert_eq!(run(&stream(&["AHx"], b"48 65 6C6c 6F>", None)), b"Hello");
        assert_eq!(run(&stream(&["RunLengthDecode"], &[2, 1, 2, 3, 254, 9, 128], None)), [1, 2, 3, 9, 9, 9]);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-04] undoes PNG and TIFF predictors after Flate"
    #[test]
    fn f_pdf_04_undoes_png_and_tiff_predictors_after_flate() {
        // PNG "Up" rows (type 2) and TIFF predictor 2 with four columns of one byte each
        let png = compress_to_vec_zlib(&[2, 1, 2, 3, 4, 2, 1, 1, 1, 1], 6);
        let parms: &[(&str, f64)] = &[("Predictor", 12.0), ("Columns", 4.0)];
        assert_eq!(run(&stream(&["FlateDecode"], &png, Some(parms))), [1, 2, 3, 4, 2, 3, 4, 5]);
        let tiff = compress_to_vec_zlib(&[10, 1, 1, 1], 6);
        let parms: &[(&str, f64)] = &[("Predictor", 2.0), ("Columns", 4.0)];
        assert_eq!(run(&stream(&["Fl"], &tiff, Some(parms))), [10, 11, 12, 13]);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-04] keeps what a damaged Flate stream decoded and flags it partial"
    #[test]
    fn f_pdf_04_keeps_what_a_damaged_flate_stream_decoded_and_flags_it_partial() {
        // Poorly compressible text (a pseudo-random letter sequence) so a 60 % cut still leaves hundreds of bytes
        let text: Vec<u8> =
            (0..4000_u32).map(|i| 97 + ((i * 7919 + (i >> 3) * 31 + (i % 13) * 5) % 26) as u8).collect();
        let z = compress_to_vec_zlib(&text, 6);
        let cut = &z[..z.len() * 6 / 10];
        let r = decode_stream(&stream(&["FlateDecode"], cut, None), &|o| Ok(o.clone()), 1 << 20).unwrap();
        assert!(r.partial);
        assert!(r.data.len() > 100, "{}", r.data.len());
        // Every byte kept is a byte of the text, in place
        assert_eq!(r.data, text[..r.data.len()]);
        // A stream with a bad zlib header is tried as raw deflate
        let raw = compress_to_vec_zlib(b"raw", 6);
        assert_eq!(inflate(&raw[2..], 100).unwrap().data, b"raw");
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-04] refuses a decompression bomb before it fills memory"
    #[test]
    fn f_pdf_04_refuses_a_decompression_bomb_before_it_fills_memory() {
        // 20 MB of zeros compresses to ~20 KB; the 1 MB cap stops the decoder with a typed error
        let bomb = compress_to_vec_zlib(&vec![0; 20 * 1024 * 1024], 6);
        let got = decode_stream(&stream(&["FlateDecode"], &bomb, None), &|o| Ok(o.clone()), 1 << 20);
        let Err(EngineError::Limit { limit, max, .. }) = got else { panic!("no limit error") };
        assert_eq!((limit.as_str(), max), ("maxStreamBytes", Some(1 << 20)));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-04] decodes ASCII85 then Flate chains"
    #[test]
    fn f_pdf_04_decodes_ascii85_then_flate_chains() {
        // A tiny ASCII85 encoder: five characters per four bytes, a final partial group shortened
        let z = compress_to_vec_zlib(b"chained", 6);
        let mut a85 = Vec::new();
        for chunk in z.chunks(4) {
            let mut v = (0..4).fold(0_u64, |v, k| v * 256 + u64::from(chunk.get(k).copied().unwrap_or(0)));
            let mut s = [0_u8; 5];
            for slot in s.iter_mut().rev() {
                *slot = 33 + (v % 85) as u8;
                v /= 85;
            }
            a85.extend_from_slice(&s[..chunk.len() + 1]);
        }
        a85.extend_from_slice(b"~>");
        // The two filters are applied in order: ASCII85 text → Flate bytes
        assert_eq!(run(&stream(&["ASCII85Decode", "FlateDecode"], &a85, None)), b"chained");
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-06] applies /Rotate to the displayed size"
    #[test]
    fn f_pdf_06_applies_rotate_to_the_displayed_size() {
        // A 200x100 page turned 90° is shown 100 wide and 200 high; 180° keeps the size
        for (rot, w, h) in
            [(0, 200.0, 100.0), (90, 100.0, 200.0), (180, 200.0, 100.0), (270, 100.0, 200.0), (45, 200.0, 100.0)]
        {
            let pdf = open(&page_with(&format!("/Rotate {rot}"), "[0 0 200 100]")).unwrap();
            assert_eq!(size(&*pdf, 0), SizePt { w, h }, "{rot}");
        }
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-06] uses the crop box, clipped to the media box, and /UserUnit"
    #[test]
    fn f_pdf_06_uses_the_crop_box_clipped_to_the_media_box_and_user_unit() {
        // CropBox shows 100x50; UserUnit 2 doubles the point size; units below 1 are ignored; a crop box outside the
        // media box falls back to the media box
        let cases = [
            ("/CropBox [10 10 110 60]", 100.0, 50.0),
            ("/UserUnit 2", 400.0, 200.0),
            ("/UserUnit 0.5", 200.0, 100.0),
            ("/CropBox [500 500 600 600]", 200.0, 100.0),
        ];
        for (entries, w, h) in cases {
            let pdf = open(&page_with(entries, "[0 0 200 100]")).unwrap();
            assert_eq!(size(&*pdf, 0), SizePt { w, h }, "{entries}");
        }
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-06] inherits resources and boxes through nested page tree nodes"
    #[test]
    fn f_pdf_06_inherits_resources_and_boxes_through_nested_page_tree_nodes() {
        // Pages → Pages → two leaves; MediaBox and Rotate live on the root node only
        let bytes = file(&[
            (1, "<< /Type /Catalog /Pages 2 0 R >>"),
            (2, "<< /Type /Pages /Kids [3 0 R 6 0 R] /Count 3 /MediaBox [0 0 300 150] /Rotate 90 >>"),
            (3, "<< /Type /Pages /Parent 2 0 R /Kids [4 0 R 5 0 R] /Count 2 >>"),
            (4, "<< /Type /Page /Parent 3 0 R >>"),
            (5, "<< /Type /Page /Parent 3 0 R /MediaBox [0 0 100 100] /Rotate 0 >>"),
            (6, "<< /Type /Page /Parent 2 0 R >>"),
        ]);
        let h = open(&bytes).unwrap();
        // Leaves 4 and 6 inherit from the root node (shown 150 × 300); leaf 5 overrides both
        assert_eq!(h.page_count(), 3);
        let sizes: Vec<_> = (0..3).map(|i| size(&*h, i)).collect();
        let turned = SizePt { w: 150.0, h: 300.0 };
        assert_eq!(sizes, [turned, SizePt { w: 100.0, h: 100.0 }, turned]);
    }

    /// Twenty leaf pages under one node.
    fn twenty_pages() -> Vec<u8> {
        let kids: Vec<_> = (3..23).map(|n| format!("{n} 0 R")).collect();
        let node = format!("<< /Type /Pages /Kids [{}] /Count 20 >>", kids.join(" "));
        let mut objects = vec![(1, "<< /Type /Catalog /Pages 2 0 R >>"), (2, node.as_str())];
        objects.extend((3..23).map(|n| (n, "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 50 50] >>")));
        // Objects 3 to 22 are the leaves
        file(&objects)
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-06] survives a page tree that points at itself and caps the page count"
    #[test]
    fn f_pdf_06_survives_a_page_tree_that_points_at_itself_and_caps_the_page_count() {
        // Node 2 lists itself and page 3 twice among its kids: each is visited once
        let looped = file(&[
            (1, "<< /Type /Catalog /Pages 2 0 R >>"),
            (2, "<< /Type /Pages /Kids [2 0 R 3 0 R 3 0 R] /Count 1 >>"),
            (3, "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 50 50] >>"),
        ]);
        assert_eq!(open(&looped).unwrap().page_count(), 1);
        // Twenty pages with a limit of five: the walk stops at the cap and says so
        let limits = OpenLimits { max_pages: 5, ..desktop() };
        let h = open_pdf(twenty_pages().into(), None, &limits).unwrap();
        assert_eq!(h.page_count(), 5);
        assert_eq!(h.warnings(), [Warning { code: WarningCode::PagesTruncated, count: 1 }]);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-06] falls back to scanning for page objects when the page tree is missing"
    #[test]
    fn f_pdf_06_falls_back_to_scanning_for_page_objects_when_the_page_tree_is_missing() {
        // The catalog's /Pages points nowhere; pages are found by their /Type /Page
        let bytes = file(&[(1, "<< /Type /Catalog /Pages 99 0 R >>"), (3, "<< /Type /Page /MediaBox [0 0 120 80] >>")]);
        assert_eq!(size(&*open(&bytes).unwrap(), 0), SizePt { w: 120.0, h: 80.0 });
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-06] reads the reader limits from the open limits"
    #[test]
    fn f_pdf_06_reads_the_reader_limits_from_the_open_limits() {
        // pdf_limits derives named caps from OpenLimits (the page cap follows max_pages)
        let l = pdf_limits(&limits_for(LimitsProfile::Mobile));
        assert_eq!(l.max_pages, limits_for(LimitsProfile::Mobile).max_pages);
        assert!(l.max_stream_bytes <= 256 * 1024 * 1024);
        assert!(PdfDocument::open(simple(0).into(), None, l).unwrap().object_count() > 3);
    }

    // ---- structure, repair and encryption, read as text ----------------------------------------------------

    /// What a test reads of a file of v1.0's: its text, its `repaired` count and its title.
    fn read(bytes: Vec<u8>, password: Option<&str>) -> Result<(String, u32, Option<String>), EngineError> {
        // With the font pack, so glyph widths are the real ones
        let deps = PdfDeps { fonts: pack(), ..PdfDeps::default() };
        let h = open_pdf_with(bytes.into(), password, &desktop(), deps)?;
        let repaired = h.warnings().iter().find(|w| w.code == WarningCode::Repaired).map_or(0, |w| w.count);
        Ok((h.text(None), repaired, h.info().title.clone()))
    }

    /// The text of v1.0's simple file, opened with nothing to repair.
    fn whole() -> (String, u32, Option<String>) {
        ("Hello PDF world".to_owned(), 0, Some("Test Title".to_owned()))
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-02] opens a file with classic table"
    #[test]
    fn f_pdf_02_opens_a_file_with_classic_table() {
        // This structural form gives the same page text and no repair warning
        assert_eq!(read(variant("table"), None), Ok(whole()));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-02] opens a file with xref stream"
    #[test]
    fn f_pdf_02_opens_a_file_with_xref_stream() {
        // This structural form gives the same page text and no repair warning
        assert_eq!(read(variant("stream"), None), Ok(whole()));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-02] opens a file with xref stream with object streams"
    #[test]
    fn f_pdf_02_opens_a_file_with_xref_stream_with_object_streams() {
        // This structural form gives the same page text and no repair warning
        assert_eq!(read(variant("objstm"), None), Ok(whole()));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-02] opens a file with junk before the header"
    #[test]
    fn f_pdf_02_opens_a_file_with_junk_before_the_header() {
        // This structural form gives the same page text and no repair warning
        assert_eq!(read(variant("junk"), None), Ok(whole()));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-02] follows /Prev through an incremental update"
    #[test]
    fn f_pdf_02_follows_prev_through_an_incremental_update() {
        // The update replaces the content stream; the newest definition of object 4 wins
        let mut bytes = variant("table");
        let file = String::from_utf8_lossy(&bytes).into_owned();
        let old: usize = file[file.rfind("startxref").unwrap() + 10..].lines().next().unwrap().parse().unwrap();
        let at = bytes.len();
        bytes.extend_from_slice(
            b"4 0 obj\n<< /Length 46 >>\nstream\nBT /F1 24 Tf 72 700 Td (Updated text) Tj ET\nendstream\nendobj\n",
        );
        // The appended table lists only object 4 and chains to the old one
        let table = bytes.len();
        let update = format!(
            "xref\n4 1\n{at:010} 00000 n \ntrailer\n<< /Size 7 /Root 1 0 R /Prev {old} >>\nstartxref\n{table}\n%%EOF\n"
        );
        bytes.extend_from_slice(update.as_bytes());
        assert_eq!(read(bytes, None).map(|r| (r.0, r.1)), Ok(("Updated text".to_owned(), 0)));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-02] reads a hybrid file: a classic table plus /XRefStm for objects in an object stream"
    #[test]
    fn f_pdf_02_reads_a_hybrid_file() {
        // Objects 1 and 2 (catalog, page tree) live in an object stream listed only by the XRefStm
        let mut out = b"%PDF-1.5\n".to_vec();
        let mut offsets = [0; 8];
        let content = "BT /F1 20 Tf 10 100 Td (Hybrid ok) Tj ET";
        // The page, its content and the font are plain objects
        let body = [
            (3, "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_owned()),
            (4, format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len())),
            (5, "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned()),
        ];
        for (num, body) in body {
            offsets[num] = out.len();
            out.extend_from_slice(format!("{num} 0 obj\n{body}\nendobj\n").as_bytes());
        }
        // Object stream 6: the header pairs, then the two dictionaries
        let inner = ["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R] /Count 1 >>"];
        let head = format!("1 0 2 {} ", inner[0].len() + 1);
        let packed = compress_to_vec_zlib(format!("{head}{} {} ", inner[0], inner[1]).as_bytes(), 6);
        let mut object = |num: usize, dict: String, data: &[u8], out: &mut Vec<u8>| {
            offsets[num] = out.len();
            out.extend_from_slice(format!("{num} 0 obj\n<< {dict} /Length {} >>\nstream\n", data.len()).as_bytes());
            out.extend_from_slice(data);
            out.extend_from_slice(b"\nendstream\nendobj\n");
        };
        object(6, format!("/Type /ObjStm /N 2 /First {} /Filter /FlateDecode", head.len()), &packed, &mut out);
        // The XRefStm: rows of type, offset and index for objects 1 and 2
        let rows = [2u8, 0, 0, 6, 0, 2, 0, 0, 6, 1];
        let stream_at = out.len();
        object(7, "/Type /XRef /Size 8 /W [1 3 1] /Index [1 2]".to_owned(), &rows, &mut out);
        // The classic table covers the others
        let at = out.len();
        let mut table = "xref\n0 8\n0000000000 65535 f \n".to_owned();
        for &offset in offsets.iter().skip(1) {
            match offset {
                0 => table.push_str("0000000000 00000 f \n"),
                o => table.push_str(&format!("{o:010} 00000 n \n")),
            }
        }
        table.push_str(&format!("trailer\n<< /Size 8 /Root 1 0 R /XRefStm {stream_at} >>\nstartxref\n{at}\n%%EOF\n"));
        out.extend_from_slice(table.as_bytes());
        assert_eq!(read(out, None).map(|r| (r.0, r.1)), Ok(("Hybrid ok".to_owned(), 0)));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-03] rebuilds the table for offsets that point at the wrong bytes and records a repair"
    #[test]
    fn f_pdf_03_rebuilds_the_table_for_offsets_that_point_at_the_wrong_bytes() {
        // The page still gives its text; the warning tells the file was damaged
        let title: Option<&str> = Some("Test Title");
        assert_eq!(read(variant("badoffsets"), None), Ok(("Hello PDF world".to_owned(), 1, title.map(str::to_owned))));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-03] rebuilds the table for no cross-reference data at all and records a repair"
    #[test]
    fn f_pdf_03_rebuilds_the_table_for_no_cross_reference_data_at_all() {
        // The page still gives its text; the warning tells the file was damaged
        let title: Option<&str> = Some("Test Title");
        assert_eq!(read(variant("none"), None), Ok(("Hello PDF world".to_owned(), 1, title.map(str::to_owned))));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-03] rebuilds the table for no trailer and records a repair"
    #[test]
    fn f_pdf_03_rebuilds_the_table_for_no_trailer() {
        // The page still gives its text; the warning tells the file was damaged
        let title: Option<&str> = None;
        assert_eq!(read(variant("notrailer"), None), Ok(("Hello PDF world".to_owned(), 1, title.map(str::to_owned))));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-03] repairs a file cut off before its xref and trailer"
    #[test]
    fn f_pdf_03_repairs_a_file_cut_off_before_its_xref_and_trailer() {
        // A truncated download: everything after the objects is gone
        let mut bytes = variant("table");
        bytes.truncate(bytes.windows(7).position(|w| w == b"xref\n0 ").unwrap());
        assert_eq!(read(bytes, None), Ok(("Hello PDF world".to_owned(), 1, None)));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-03] repairs object-stream files whose whole tail (xref stream and trailer) is lost"
    #[test]
    fn f_pdf_03_repairs_object_stream_files_whose_whole_tail_is_lost() {
        // The catalog sits in an object stream and nothing names it any more
        let mut bytes = variant("objstm");
        let marker = b"obj\n<< /Type /XRef";
        let xref = bytes.windows(marker.len()).rposition(|w| w == marker).unwrap();
        let cut = bytes[..xref - 1].iter().rposition(|&b| b == b'\n').unwrap() + 1;
        bytes.truncate(cut);
        assert_eq!(read(bytes, None), Ok(("Hello PDF world".to_owned(), 1, None)));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-05] opens RC4 40-bit (R2) with the empty user password and decrypts text and metadata"
    #[test]
    fn f_pdf_05_opens_rc4_40_bit_r2_with_the_empty_user_password() {
        // Strings (the /Info entries) and streams (the page content) are decrypted with their per-object keys
        assert_eq!(read(variant("rc4-40-open"), None), Ok(whole()));
        assert!(open(&variant("rc4-40-open")).unwrap().info().encrypted);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-05] opens RC4 128-bit (R3) with the empty user password and decrypts text and metadata"
    #[test]
    fn f_pdf_05_opens_rc4_128_bit_r3_with_the_empty_user_password() {
        // Strings (the /Info entries) and streams (the page content) are decrypted with their per-object keys
        assert_eq!(read(variant("rc4-128-open"), None), Ok(whole()));
        assert!(open(&variant("rc4-128-open")).unwrap().info().encrypted);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-05] opens AES-128 (R4) with the empty user password and decrypts text and metadata"
    #[test]
    fn f_pdf_05_opens_aes_128_r4_with_the_empty_user_password() {
        // Strings (the /Info entries) and streams (the page content) are decrypted with their per-object keys
        assert_eq!(read(variant("aes-128-open"), None), Ok(whole()));
        assert!(open(&variant("aes-128-open")).unwrap().info().encrypted);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-05] opens AES-256 (R5) with the empty user password and decrypts text and metadata"
    #[test]
    fn f_pdf_05_opens_aes_256_r5_with_the_empty_user_password() {
        // Strings (the /Info entries) and streams (the page content) are decrypted with their per-object keys
        assert_eq!(read(variant("aes-256-r5-open"), None), Ok(whole()));
        assert!(open(&variant("aes-256-r5-open")).unwrap().info().encrypted);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-05] opens AES-256 (R6) with the empty user password and decrypts text and metadata"
    #[test]
    fn f_pdf_05_opens_aes_256_r6_with_the_empty_user_password() {
        // Strings (the /Info entries) and streams (the page content) are decrypted with their per-object keys
        assert_eq!(read(variant("aes-256-r6-open"), None), Ok(whole()));
        assert!(open(&variant("aes-256-r6-open")).unwrap().info().encrypted);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-05] asks for the password of RC4 40-bit (R2), rejects a wrong one, accepts the user and the owner password"
    #[test]
    fn f_pdf_05_asks_for_the_password_of_rc4_40_bit_r2() {
        // The same file with a user password: asked for, rejected when wrong, then either password opens it
        let bytes = variant("rc4-40-locked");
        assert_eq!(read(bytes.clone(), None), Err(EngineError::NeedsPassword));
        assert_eq!(read(bytes.clone(), Some("nope")), Err(EngineError::WrongPassword));
        for password in ["secret", "owner"] {
            assert_eq!(read(bytes.clone(), Some(password)), Ok(whole()));
        }
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-05] asks for the password of RC4 128-bit (R3), rejects a wrong one, accepts the user and the owner password"
    #[test]
    fn f_pdf_05_asks_for_the_password_of_rc4_128_bit_r3() {
        // The same file with a user password: asked for, rejected when wrong, then either password opens it
        let bytes = variant("rc4-128-locked");
        assert_eq!(read(bytes.clone(), None), Err(EngineError::NeedsPassword));
        assert_eq!(read(bytes.clone(), Some("nope")), Err(EngineError::WrongPassword));
        for password in ["secret", "owner"] {
            assert_eq!(read(bytes.clone(), Some(password)), Ok(whole()));
        }
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-05] asks for the password of AES-128 (R4), rejects a wrong one, accepts the user and the owner password"
    #[test]
    fn f_pdf_05_asks_for_the_password_of_aes_128_r4() {
        // The same file with a user password: asked for, rejected when wrong, then either password opens it
        let bytes = variant("aes-128-locked");
        assert_eq!(read(bytes.clone(), None), Err(EngineError::NeedsPassword));
        assert_eq!(read(bytes.clone(), Some("nope")), Err(EngineError::WrongPassword));
        for password in ["secret", "owner"] {
            assert_eq!(read(bytes.clone(), Some(password)), Ok(whole()));
        }
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-05] asks for the password of AES-256 (R5), rejects a wrong one, accepts the user and the owner password"
    #[test]
    fn f_pdf_05_asks_for_the_password_of_aes_256_r5() {
        // The same file with a user password: asked for, rejected when wrong, then either password opens it
        let bytes = variant("aes-256-r5-locked");
        assert_eq!(read(bytes.clone(), None), Err(EngineError::NeedsPassword));
        assert_eq!(read(bytes.clone(), Some("nope")), Err(EngineError::WrongPassword));
        for password in ["secret", "owner"] {
            assert_eq!(read(bytes.clone(), Some(password)), Ok(whole()));
        }
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-05] asks for the password of AES-256 (R6), rejects a wrong one, accepts the user and the owner password"
    #[test]
    fn f_pdf_05_asks_for_the_password_of_aes_256_r6() {
        // The same file with a user password: asked for, rejected when wrong, then either password opens it
        let bytes = variant("aes-256-r6-locked");
        assert_eq!(read(bytes.clone(), None), Err(EngineError::NeedsPassword));
        assert_eq!(read(bytes.clone(), Some("nope")), Err(EngineError::WrongPassword));
        for password in ["secret", "owner"] {
            assert_eq!(read(bytes.clone(), Some(password)), Ok(whole()));
        }
    }

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-05] decrypts a cross-reference-stream file with AES (strings in object streams are not double-decrypted)"
    #[test]
    fn f_pdf_05_decrypts_a_cross_reference_stream_file_with_aes() {
        // Object streams are encrypted as a whole; what is inside them is not decrypted again
        assert_eq!(read(variant("aes-128-stream"), None), Ok(whole()));
    }

    // ---- the card's own cases ------------------------------------------------------------------------------

    fn unhex(v: &Value) -> Vec<u8> {
        let s = v.as_str().unwrap();
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    /// The five schemes as v1.0 wrote them and read them.
    fn encrypted() -> Vec<Value> {
        let records: Vec<Value> = serde_json::from_str(include_str!("data/crypt.json")).unwrap();
        assert_eq!(records.len(), 5);
        records
    }

    // F-PDF-05: every scheme's strings and streams come out as v1.0's plain bytes
    #[test]
    fn f_pdf_05_strings_and_streams_of_every_scheme_decrypt_to_the_oracle_plain_bytes() {
        for record in encrypted() {
            let name = record["name"].as_str().unwrap();
            // The user and the owner password open the same plain bytes
            for password in ["secret", "owner"] {
                let limits = pdf_limits(&desktop());
                let doc = PdfDocument::open(unhex(&record["pdf"]).into(), Some(password), limits).unwrap();
                assert!(doc.encrypted(), "{name}");
                // Object 6 holds a normal, an empty and a multi-block string
                let info = doc.dict(&doc.get(6).unwrap()).unwrap().unwrap();
                let list = entry(&info, "List").as_array().unwrap();
                let strings = [entry(&info, "Title"), entry(&info, "Empty"), &list[0]];
                for (got, want) in strings.into_iter().zip(record["strings"].as_array().unwrap()) {
                    assert_eq!(got.as_string().unwrap(), unhex(want), "{name} {password}");
                }
                // Objects 4 and 5: a compressed and a binary stream
                for want in record["streams"].as_array().unwrap() {
                    let PdfObj::Stream(s) = doc.get(want["num"].as_i64().unwrap()).unwrap() else { panic!("{name}") };
                    assert_eq!(&*s.raw, unhex(&want["raw"]), "{name} {password}");
                    assert_eq!(doc.decode(&s).unwrap().data, unhex(&want["decoded"]), "{name} {password}");
                }
                assert_eq!(doc.warnings(), Vec::new(), "{name}");
            }
        }
    }

    // F-PDF-05: the typed password errors of every scheme, and the engine passing the password on
    #[test]
    fn f_pdf_05_asks_for_the_password_and_rejects_a_wrong_one() {
        let engine = RustEngine::new();
        for record in encrypted() {
            let bytes = unhex(&record["pdf"]);
            let open = |password: Option<&str>| {
                let mut wanted = request("a.pdf", &bytes, desktop());
                wanted.password = password.map(Secret::new);
                engine.open(wanted, &CancelToken::default())
            };
            // No password and an empty one both ask; a wrong one is named as wrong
            assert_eq!(open(None).map(|_| ()), Err(EngineError::NeedsPassword));
            assert_eq!(open(Some("")).map(|_| ()), Err(EngineError::NeedsPassword));
            assert_eq!(open(Some("nope")).map(|_| ()), Err(EngineError::WrongPassword));
            // The right one opens and decrypts the metadata
            let Ok(EngineDocument::Pdf(h)) = open(Some("secret")) else { panic!("did not open") };
            assert_eq!((h.info().encrypted, h.info().title.as_deref()), (true, Some("Test Title")));
        }
    }

    // F-PDF-05: the R6 hash stops at "last byte ≤ rounds − 32", not one round earlier or later (vectors from the standard)
    #[test]
    fn f_pdf_05_the_r6_hash_stops_exactly_at_its_bound() {
        let vectors: Vec<Value> = serde_json::from_str(include_str!("data/r6-stop.json")).unwrap();
        assert_eq!(vectors.len(), 2);
        let r6 = encrypted().pop().unwrap();
        let file = String::from_utf8_lossy(&unhex(&r6["pdf"])).into_owned();
        for v in vectors {
            // The same file with another user password: only /U and /UE change, and keep their length
            let mut bytes = unhex(&r6["pdf"]);
            for (key, value) in [("/U <", &v["u"]), ("/UE <", &v["ue"])] {
                // Both keys are in the plain ASCII /Encrypt dictionary at the end of the file
                let hex = value.as_str().unwrap();
                let tail = file.len() - file.rfind(key).unwrap() - key.len();
                let at = bytes.len() - tail;
                bytes.splice(at..at + hex.len(), hex.bytes());
            }
            // The right key is found, so the metadata decrypts
            let h = open_pdf(bytes.into(), v["password"].as_str(), &desktop());
            assert_eq!(h.unwrap().info().title.as_deref(), Some("Test Title"), "{}", v["name"]);
        }
    }

    // F-PDF-04: codes grow to 10 and 11 bits one code early, or on time with /EarlyChange 0 (ISO 32000 §7.4.4.3)
    #[test]
    fn f_pdf_04_lzw_code_widths_follow_early_change() {
        // 1500 codes pass both growth points (512 and 1024 entries) and no byte repeats its neighbour
        let plain: Vec<u8> = (0..1500_u32).map(|i| (i * 7 % 251) as u8).collect();
        for early in [1, 0] {
            // Literal codes only: the decoder's table still grows by one entry after every code but the first
            let (mut packed, mut bits, mut count) = (Vec::new(), 0_u64, 0);
            for (i, code) in plain.iter().map(|&b| u64::from(b)).chain([257]).enumerate() {
                let next_free = 258 + i.saturating_sub(1) + early;
                let width = if next_free >= 1024 {
                    11
                } else if next_free >= 512 {
                    10
                } else {
                    9
                };
                (bits, count) = ((bits << width) | code, count + width);
                // Whole bytes leave from the top
                while count >= 8 {
                    count -= 8;
                    packed.push((bits >> count) as u8);
                    bits &= (1 << count) - 1;
                }
            }
            packed.push((bits << (8 - count)) as u8);
            // One early is the default, so it is also what a missing entry means
            let parms = [("EarlyChange", early as f64)];
            assert_eq!(run(&stream(&["LZWDecode"], &packed, Some(&parms))), plain, "EarlyChange {early}");
            if early == 1 {
                assert_eq!(run(&stream(&["LZWDecode"], &packed, None)), plain);
            }
        }
    }

    // F-PDF-03: without a table, the last definition of a number wins, as after an incremental update
    #[test]
    fn f_pdf_03_repair_keeps_the_newest_definition_of_an_object() {
        // Object 3 is defined twice and nothing says where either is
        let bytes = b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
            2 0 obj\n<< /Type /Pages /Kids [3 0 R] >>\nendobj\n\
            3 0 obj\n<< /Type /Page /MediaBox [0 0 10 20] >>\nendobj\n\
            3 0 obj\n<< /Type /Page /MediaBox [0 0 50 60] >>\nendobj\ntrailer\n<< /Root 1 0 R >>\n";
        let h = open(bytes).unwrap();
        // The second page box, and the user is told the file was repaired
        assert_eq!(size(&*h, 0), SizePt { w: 50.0, h: 60.0 });
        assert_eq!(h.warnings(), [Warning { code: WarningCode::Repaired, count: 1 }]);
    }

    // F-PDF-03: an incremental update lists only what changed; the rest comes from the table /Prev names
    #[test]
    fn f_pdf_03_an_incremental_update_is_read_over_the_older_table() {
        let mut bytes = simple(0);
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let old: usize = text[text.rfind("startxref").unwrap() + 10..].lines().next().unwrap().parse().unwrap();
        // Page 3 again with another box, in a table of its own
        let page = bytes.len();
        bytes.extend_from_slice(b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 50 60] >>\nendobj\n");
        let table = bytes.len();
        let update = format!(
            "xref\n3 1\n{page:010} 00000 n \ntrailer\n<< /Size 7 /Root 1 0 R /Info 6 0 R /Prev {old} >>\nstartxref\n{table}\n%%EOF\n"
        );
        bytes.extend_from_slice(update.as_bytes());
        // The new page over the old catalog and metadata, with nothing to repair
        let h = open(&bytes).unwrap();
        assert_eq!(size(&*h, 0), SizePt { w: 50.0, h: 60.0 });
        assert_eq!(h.info().title.as_deref(), Some("Test Title"));
        assert_eq!(h.warnings(), Vec::new());
    }

    // F-PDF-03: a cross-reference chain that comes back to itself ends
    #[test]
    fn f_pdf_03_an_xref_loop_is_cut() {
        let mut bytes = simple(0);
        // /Prev names the table that holds it
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let at: usize = text[text.rfind("startxref").unwrap() + 10..].lines().next().unwrap().parse().unwrap();
        let trailer = bytes.windows(8).rposition(|w| w == b"/Root 1 ").unwrap();
        bytes.splice(trailer..trailer, format!("/Prev {at} ").into_bytes());
        // The file opens from that one table, with no repair
        let h = open(&bytes).unwrap();
        assert_eq!((h.page_count(), h.warnings()), (1, Vec::new()));
    }

    // F-PDF-06: two nodes that list each other
    #[test]
    fn f_pdf_06_a_page_tree_cycle_is_walked_once() {
        // Node 3 points back at node 2 and at itself
        let bytes = file(&[
            (1, "<< /Type /Catalog /Pages 2 0 R >>"),
            (2, "<< /Type /Pages /Kids [3 0 R] >>"),
            (3, "<< /Type /Pages /Kids [2 0 R 4 0 R 3 0 R] >>"),
            (4, "<< /Type /Page /MediaBox [0 0 50 60] >>"),
        ]);
        // The only leaf is found once
        let h = open(&bytes).unwrap();
        assert_eq!(h.page_count(), 1);
        assert_eq!(size(&*h, 0), SizePt { w: 50.0, h: 60.0 });
    }

    // F-PDF-02: a /Length that runs past the end of the file is not believed
    #[test]
    fn f_pdf_02_a_length_past_the_end_is_found_by_scanning() {
        // Too long, negative and fractional lengths
        for length in ["999999999", "-1", "2.5"] {
            let content = format!("<< /Length {length} >>\nstream\nabcde\nendstream");
            let bytes = file(&[
                (1, "<< /Type /Catalog /Pages 2 0 R >>"),
                (2, "<< /Type /Pages /Kids [3 0 R] >>"),
                (3, "<< /Type /Page >>"),
                (4, &content),
            ]);
            let doc = PdfDocument::open(bytes.into(), None, pdf_limits(&desktop())).unwrap();
            // The bytes up to endstream, without the end of line
            let PdfObj::Stream(s) = doc.get(4).unwrap() else { panic!("not a stream") };
            assert_eq!(&*s.raw, b"abcde", "{length}");
        }
    }

    // RULES §4.4: empty, truncated and not-a-PDF input, the page cap at its boundary, a bad index, cancellation
    #[test]
    fn f_pdf_03_refuses_empty_and_cut_input() {
        // No header at all
        for bytes in [&b""[..], b"%PD", b"hello"] {
            assert_eq!(open(bytes).map(|_| ()), Err(EngineError::CorruptDocument { reason: "no PDF header".into() }));
        }
        assert!(matches!(open(b"%PDF-1.7\n"), Err(EngineError::CorruptDocument { .. })));
        // A container nested past the limit is damage, not a stack overflow
        let deep = "[".repeat(100_000);
        let got = Lexer::new(deep.as_bytes(), 0).read_object(true).map(|_| ());
        assert_eq!(got, Err(EngineError::CorruptDocument { reason: "nesting too deep".into() }));
    }

    #[test]
    fn f_pdf_06_keeps_exactly_max_pages_without_a_warning_and_checks_the_index() {
        // At the cap nothing is cut; one under it, one page is
        let at = open_pdf(twenty_pages().into(), None, &OpenLimits { max_pages: 20, ..desktop() }).unwrap();
        assert_eq!((at.page_count(), at.warnings()), (20, Vec::new()));
        let over = open_pdf(twenty_pages().into(), None, &OpenLimits { max_pages: 19, ..desktop() }).unwrap();
        assert_eq!((over.page_count(), over.warnings().len()), (19, 1));
        // The index past the last page is a typed error
        assert_eq!(at.page_size(19), Ok(SizePt { w: 50.0, h: 50.0 }));
        assert_eq!(at.page_size(20), Err(EngineError::Validation { field: "page".into() }));
    }

    #[test]
    fn f_pdf_01_rendering_is_a_typed_error_and_cancel_comes_first() {
        // A page of the file renders at its size; a page past the end is a typed error
        let h = open(&simple(0)).unwrap();
        let page = |page| PageRenderRequest { page, scale: 1.0 };
        let cancel = CancelToken::default();
        let size = h.page_size(0).unwrap();
        let bitmap = h.render(&page(0), &cancel).unwrap();
        assert_eq!((f64::from(bitmap.width), f64::from(bitmap.height)), (size.w, size.h));
        assert_eq!(h.render(&page(1), &cancel), Err(EngineError::Validation { field: "page".into() }));
        // A cancelled request is answered before the index
        cancel.cancel();
        assert_eq!(h.render(&page(0), &cancel), Err(EngineError::Cancelled));
    }

    // F-PDF-02: text strings by byte-order mark, else PDFDocEncoding (ISO 32000-2 §7.9.2, Annex D.2)
    #[test]
    fn f_pdf_02_reads_text_strings_in_every_encoding() {
        // UTF-16 both ways (a lone last byte is dropped), UTF-8, PDFDocEncoding
        assert_eq!(text_of(&[0xfe, 0xff, 0x00, 0x41, 0x26, 0x3a, 0x00]), "A\u{263a}");
        assert_eq!(text_of(&[0xff, 0xfe, 0x41, 0x00]), "A");
        assert_eq!(text_of(&[0xef, 0xbb, 0xbf, 0xc3, 0xa9]), "é");
        assert_eq!(text_of(&[0x18, 0x41, 0x80, 0x9e, 0xa0, 0xe9]), "\u{2d8}A\u{2022}\u{17e}\u{20ac}é");
    }
}
