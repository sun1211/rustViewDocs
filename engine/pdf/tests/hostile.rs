//! Hostile PDF input (F-PDF-20): crafted and damaged files end quickly with a typed error or a best-effort result,
//! and nothing in a document is executed or fetched. Outcomes are v1.0's, recorded in `data/text.json`.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

// The module name puts every test under `test(hostile)`
mod hostile {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use serde_json::Value;
    use vd_contracts::{
        CancelToken, CivilDateTime, DocumentEngine, EngineDocument, EngineError, EngineOpenRequest, FindOptions,
        PageRenderRequest, PdfHandle, WarningCode,
    };
    use vd_engine_base::js;
    use vd_engine_pdf::document::{PdfDocument, PdfLimits, pdf_limits};
    use vd_engine_pdf::{PdfDeps, create_pdf_handle};

    use crate::common::{desktop, engine, open, pack, page_with, pdf, recorded, stream, text, variant};

    fn render(h: &dyn PdfHandle) -> u32 {
        let page = PageRenderRequest { page: 0, scale: 1.0 };
        h.render(&page, &CancelToken::default()).unwrap().width
    }

    fn warned(h: &dyn PdfHandle, code: WarningCode) -> bool {
        h.warnings().iter().any(|w| w.code == code)
    }

    /// Opens, renders and reads up to three pages, then asks for the bookmarks and a search: "ok " with the text read,
    /// or the kind of the typed error.
    fn outcome(bytes: Vec<u8>) -> String {
        let run = || -> Result<String, EngineError> {
            let today = CivilDateTime { year: 2026, month: 1, day: 15, hour: 12, minute: 0, second: 0 };
            let (name, bytes) = ("a.pdf".to_owned(), Arc::from(bytes));
            // Through the engine, which detects the format first
            let request = EngineOpenRequest { name, bytes, password: None, limits: desktop(), today };
            let EngineDocument::Pdf(h) = engine().open(request, &CancelToken::default())? else {
                return Ok("not a PDF".to_owned());
            };
            // Text of each page, runs joined
            let mut read = String::new();
            // The same calls, in the same order, as the recorder made
            for page in 0..h.page_count().min(3) {
                h.render(&PageRenderRequest { page, scale: 0.5 }, &CancelToken::default())?;
                let runs: Vec<String> = h.text_runs(page).into_iter().map(|r| r.text).collect();
                read.push_str(&runs.join("|"));
                h.links(page);
            }
            h.outline();
            h.find("a", &FindOptions::default(), &CancelToken::default())?;
            Ok(format!("ok {read}"))
        };
        run().unwrap_or_else(|e| e.kind().to_owned())
    }

    fn crafted(name: &str) -> String {
        recorded()["crafted"][name].as_str().unwrap().to_owned()
    }

    /// The simple file with the first `from` replaced by `to`, byte for byte.
    fn edited(from: &str, to: &str) -> Vec<u8> {
        // Only the bytes named change
        let mut bytes = variant("table");
        let at = bytes.windows(from.len()).position(|w| w == from.as_bytes()).unwrap();
        bytes.splice(at..at + from.len(), to.bytes());
        bytes
    }

    /// A catalog, a one-page tree and `page`, with `extra` objects.
    fn one_page(catalog: &str, page: &str, extra: Vec<(u32, Vec<u8>)>) -> Vec<u8> {
        // Object 3 is the page
        let mut objects = BTreeMap::new();
        objects.insert(1, text(&format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>")));
        objects.insert(2, text("<< /Type /Pages /Kids [3 0 R] /Count 1 >>"));
        objects.insert(3, text(page));
        objects.extend(extra);
        pdf(&objects)
    }

    // Ported: $SRC packages/engine-ts/test/pdf-hostile.test.ts "[F-PDF-20] bounds nesting depth in content streams and in objects (no stack overflow)"
    #[test]
    fn f_pdf_20_bounds_nesting_depth_in_content_streams_and_in_objects() {
        // Inside a content stream the page is blank and the document stays usable
        let content = "[".repeat(100_000) + " 0 g 0 0 10 10 re f";
        let h = open(page_with(content.as_bytes(), "", vec![], ""));
        assert_eq!(render(h.as_ref()), 200);
        assert!(warned(h.as_ref(), WarningCode::ObjectNotDrawn));
        // Deep nesting in a file object makes that object unreadable
        let catalog = format!("<< /Type /Catalog /Pages 2 0 R /X {} >>", "[".repeat(100_000));
        let mut objects = BTreeMap::new();
        objects.insert(1, text(&catalog));
        objects.insert(2, text("<< /Type /Pages /Kids [] /Count 0 >>"));
        assert_eq!(outcome(pdf(&objects)), crafted("deep object"));
        assert_eq!(crafted("deep object"), "corrupt");
    }

    // Ported: $SRC packages/engine-ts/test/pdf-hostile.test.ts "[F-PDF-20] survives cross-reference loops, absurd subsection counts and bad /Length values"
    #[test]
    fn f_pdf_20_survives_cross_reference_loops_absurd_subsection_counts_and_bad_length_values() {
        let base = variant("table");
        let table = base.windows(7).rposition(|w| w == b"xref\n0 ").unwrap();
        // The trailer's /Prev points back at its own section
        let looped = edited("trailer\n<< ", &format!("trailer\n<< /Prev {table} "));
        assert_eq!(outcome(looped), "ok Hello PDF world");
        assert_eq!(outcome(edited("xref\n0 7", "xref\n0 2000000000")), "ok Hello PDF world");
        // The first /Length of the file
        let at = base.windows(8).position(|w| w == b"/Length ").unwrap() + 8;
        let digits = base[at..].iter().take_while(|b| b.is_ascii_digit()).count();
        let mut long = base.clone();
        long.splice(at..at + digits, *b"999999999999");
        assert_eq!(outcome(long), "ok Hello PDF world");
        for name in ["prev loop", "huge count", "bad length"] {
            assert_eq!(crafted(name), "ok Hello PDF world");
        }
    }

    // Ported: $SRC packages/engine-ts/test/pdf-hostile.test.ts "[F-PDF-20] caps graphics-state depth, operator count and path size"
    #[test]
    fn f_pdf_20_caps_graphics_state_depth_operator_count_and_path_size() {
        let deep = "q ".repeat(20_000) + "0 0 10 10 re f";
        assert_eq!(outcome(page_with(deep.as_bytes(), "", vec![], "")), "ok ");
        // With the operator budget lowered to 1,000 a longer page is stopped and says so
        let many = page_with("0 0 10 10 re f ".repeat(5_000).as_bytes(), "", vec![], "");
        let limits = PdfLimits { max_operators: 1_000, ..pdf_limits(&desktop()) };
        let doc = PdfDocument::open(many.into(), None, limits).unwrap();
        let h = create_pdf_handle(doc, PdfDeps { fonts: pack(), ..PdfDeps::default() }).unwrap();
        render(h.as_ref());
        assert!(warned(h.as_ref(), WarningCode::ObjectNotDrawn));
        // Three million path segments
        let path = "0 0 m ".to_owned() + &"1 1 l ".repeat(3_000_000) + "S";
        assert_eq!(outcome(page_with(path.as_bytes(), "", vec![], "")), "ok ");
    }

    // Ported: $SRC packages/engine-ts/test/pdf-hostile.test.ts "[F-PDF-20] stops recursive forms and patterns"
    #[test]
    fn f_pdf_20_stops_recursive_forms_and_patterns() {
        // A form that draws itself
        let form = stream(
            "/Type /XObject /Subtype /Form /BBox [0 0 100 100] /Resources << /XObject << /Fm 6 0 R >> >>",
            b"/Fm Do 0 0 5 5 re f",
        );
        let content = b"/Fm Do 1 0 0 rg 0 0 10 10 re f";
        assert_eq!(outcome(page_with(content, "/XObject << /Fm 6 0 R >>", vec![(6, form)], "")), "ok ");
        // A tiling pattern whose cell selects the pattern itself
        let pattern = stream(
            "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 10 10] /XStep 10 /YStep 10 /Resources << /Pattern << /P 6 0 R >> >>",
            b"/Pattern cs /P scn 0 0 10 10 re f",
        );
        let content = b"/Pattern cs /P scn 0 0 100 100 re f";
        assert_eq!(outcome(page_with(content, "/Pattern << /P 6 0 R >>", vec![(6, pattern)], "")), "ok ");
    }

    // Ported: $SRC packages/engine-ts/test/pdf-hostile.test.ts "[F-PDF-20] rejects unsupported and malformed encryption with typed errors"
    #[test]
    fn f_pdf_20_rejects_unsupported_and_malformed_encryption_with_typed_errors() {
        // An /Encrypt entry added to a valid trailer
        let locked = |dict: &str| edited("/Root 1 0 R", &format!("/Root 1 0 R /Encrypt << {dict} >> /ID [<00> <00>]"));
        // A public-key handler is not supported
        let public_key = locked("/Filter /Adobe.PubSec /V 4 /SubFilter /adbe.pkcs7.s5");
        assert_eq!(outcome(public_key), "unsupported-format");
        assert_eq!(crafted("public key"), "unsupported-format");
        let keyless = outcome(locked("/Filter /Standard /V 2 /R 3 /Length 128 /P -4"));
        assert_eq!(keyless, crafted("no keys"));
        assert!(["corrupt", "needs-password", "wrong-password"].contains(&keyless.as_str()), "{keyless}");
    }

    // Ported: $SRC packages/engine-ts/test/pdf-hostile.test.ts "[F-PDF-20] executes and fetches nothing: JavaScript, launch actions, external file specs and XFA are ignored"
    #[test]
    fn f_pdf_20_executes_and_fetches_nothing() {
        // Scripts, launches and a form in every place one can sit
        let catalog = "/OpenAction << /S /JavaScript /JS (app.alert(1)) >> /AA << /WC << /S /Launch /F (cmd.exe) >> >> /AcroForm << /XFA [(template) 6 0 R] >>";
        let page = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Contents 4 0 R /Annots [7 0 R] /AA << /O << /S /JavaScript /JS (x) >> >> >>";
        let link = "<< /Type /Annot /Subtype /Link /Rect [0 0 100 100] /A << /S /Launch /F << /F (http://evil.example/x.exe) /FS /URL >> >> >>";
        let extra = vec![(4, stream("", b"1 0 0 rg 0 0 50 50 re f")), (6, stream("", b"<xdp:xdp/>")), (7, text(link))];
        let h = open(one_page(catalog, page, extra));
        assert_eq!(render(h.as_ref()), 100);
        // Nothing is offered that could open the launch
        assert_eq!(h.links(0), []);
    }

    /// The outcomes of `files` against the recorded list.
    fn as_recorded(key: &str, files: Vec<Vec<u8>>) {
        // One recorded end per file, in order
        let recorded = recorded();
        let wanted: Vec<&str> = recorded[key].as_array().unwrap().iter().map(|v: &Value| v.as_str().unwrap()).collect();
        assert_eq!(files.len(), wanted.len());
        // Every difference is listed
        let mut found = Vec::new();
        for (i, (file, want)) in files.into_iter().zip(wanted).enumerate() {
            let got = outcome(file);
            if got != want {
                found.push(format!("{i}: v1.0 {want:?}, here {got:?}"));
            }
        }
        assert!(found.is_empty(), "{} differences\n{}", found.len(), found.join("\n"));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-hostile.test.ts "[F-PDF-20] ends every truncation of a valid file with a result or a typed error"
    #[test]
    fn f_pdf_20_ends_every_truncation_of_a_valid_file_with_a_result_or_a_typed_error() {
        // Plain, object-stream and encrypted files, each cut at 40 evenly spaced lengths: the same ends as v1.0
        let mut cuts = Vec::new();
        for name in ["table", "objstm", "aes-128-owner-o"] {
            let bytes = variant(name);
            cuts.extend((1..=40).map(|k| bytes[..bytes.len() * k / 41].to_vec()));
        }
        as_recorded("truncations", cuts);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-hostile.test.ts "[F-PDF-20] survives 300 seeded byte mutations of valid files"
    #[test]
    fn f_pdf_20_survives_300_seeded_byte_mutations_of_valid_files() {
        // v1.0's generator: the product is rounded to a double before its low bits are taken
        let mut seed = 12345.0_f64;
        let mut random = move || {
            seed = f64::from(js::to_i32(seed * 1_103_515_245.0 + 12345.0) & 0x7fff_ffff);
            seed / f64::from(0x7fff_ffff)
        };
        let bases = [variant("table"), variant("objstm"), variant("rc4-128-owner-o")];
        // The same 300 files as v1.0 made
        let mut files = Vec::new();
        for i in 0..300 {
            let mut b = bases[i % bases.len()].clone();
            // Three edits: change, delete or repeat a byte
            for _ in 0..3 {
                let at = (random() * b.len() as f64).floor() as usize;
                match (random() * 3.0).floor() as u32 {
                    0 => b[at] = (random() * 256.0).floor() as u8,
                    1 => {
                        b.remove(at);
                    }
                    _ => b.insert(at, b[at]),
                }
            }
            // One file in five is also cut short
            if random() < 0.2 {
                let cut = (random() * b.len() as f64).floor() as usize;
                b.truncate(cut);
            }
            files.push(b);
        }
        as_recorded("mutations", files);
    }

    // Written for P3-04: a name tree of 100,000 empty nodes, searched by links whose names are absent
    #[test]
    fn f_pdf_20_searches_a_huge_name_tree_in_linear_time() {
        const GROUPS: u32 = 25;
        const KIDS: u32 = 4000;
        let kids = |from: u32, count: u32| -> Vec<u8> {
            let refs: String = (from..from + count).map(|i| format!("{i} 0 R ")).collect();
            text(&format!("<< /Kids [{refs}] >>"))
        };
        // Object 6 is the root; its groups start at 100 and their nodes at 1000
        let mut objects = vec![(6, kids(100, GROUPS))];
        for g in 0..GROUPS {
            let first = 1000 + g * KIDS;
            objects.push((100 + g, kids(first, KIDS)));
            objects.extend((first..first + KIDS).map(|i| (i, text("<< >>"))));
        }
        // Ten links, each a search of the whole tree
        let links: String =
            (0..10).map(|i| format!("<< /Subtype /Link /Rect [0 0 9 9] /Dest (absent{i}) >> ")).collect();
        let page = format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 99 99] /Annots [{links}] >>");
        let handle = open(one_page("/Names << /Dests 6 0 R >>", &page, objects));
        // Comparing each node with every earlier one takes minutes here; one probe per node takes a few seconds
        let started = std::time::Instant::now();
        assert_eq!(handle.links(0), Vec::new());
        assert!(started.elapsed().as_secs() < 30, "{:?}", started.elapsed());
    }
}
