//! PDF text layer, find, bookmarks and links (F-PDF-17, F-PDF-18, F-PERF-16). Expected values are v1.0's: from its
//! tests, or recorded by running it on the same bytes (`data/text.json`).
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

// The module name puts every test under `test(text)`
mod text {
    use std::sync::Arc;

    use serde_json::{Value, json};
    use vd_contracts::{
        CancelToken, EngineError, FindHit, FindOptions, LinkTarget, PageRenderRequest, PdfHandle, PointPt, Pos, RectPt,
        TextRun, WarningCode,
    };
    use vd_engine_pdf::document::{PdfDocument, PdfLimits, pdf_limits};
    use vd_engine_pdf::text::{MAX_PAGE_TEXT_UNITS, PlacedGlyph, build_runs, page_text};
    use vd_engine_pdf::{PdfDeps, create_pdf_handle};
    use vd_test_support::oracle::differences;

    use crate::common::{desktop, flate, line, open, pack, pages, pdf, recorded, text, unhex};

    /// Pages showing `texts`, with nothing else.
    fn plain(texts: &[&str]) -> Box<dyn PdfHandle> {
        open(pages(texts, &[], "", |_| String::new()))
    }

    fn find(h: &dyn PdfHandle, query: &str, options: FindOptions) -> Vec<(u32, String, RectPt)> {
        // A PDF hit is always on a page
        let hits = h.find(query, &options, &CancelToken::default()).unwrap();
        hits.into_iter()
            .map(|hit| match hit {
                FindHit::Paged { index, rect, text } => (index, text, rect),
                other => panic!("{other:?}"),
            })
            // Page, text and rectangle of each hit
            .collect()
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.005
    }

    fn pos(page: u32, run: u32, offset: u32) -> Pos {
        Pos { page, run, offset }
    }

    fn render(h: &dyn PdfHandle, page: u32, scale: f64) {
        h.render(&PageRenderRequest { page, scale }, &CancelToken::default()).unwrap();
    }

    // ---- F-PDF-17 text layer, selection and find -----------------------------------------------------------

    // Ported: $SRC packages/engine-ts/test/pdf-text.test.ts "[F-PDF-17] gives each run a box and ascending character edges that span it"
    #[test]
    fn f_pdf_17_gives_each_run_a_box_and_ascending_character_edges_that_span_it() {
        let h = plain(&[&line(40.0, 120.0, "Hello World")]);
        let runs = h.text_runs(0);
        let r = &runs[0];
        // One edge per character boundary, spanning the box
        assert_eq!(r.text, "Hello World");
        assert_eq!(r.edges_pt.len(), r.text.len() + 1);
        assert!(close(r.edges_pt[0], r.rect.x));
        assert!(close(*r.edges_pt.last().unwrap(), r.rect.x + r.rect.w));
        assert!(r.edges_pt.is_sorted());
        assert!(close(r.rect.x, 40.0));
        // The box sits above the baseline at 200 − 120 = 80
        assert!(r.rect.y < 80.0 && r.rect.y + r.rect.h > 80.0);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-text.test.ts "[F-PDF-17] joins glyph pieces of one line and writes a space across a visible gap"
    #[test]
    fn f_pdf_17_joins_glyph_pieces_of_one_line_and_writes_a_space_across_a_visible_gap() {
        // "Hel" "lo" are one word; the gap before "World" becomes a space
        let content = line(10.0, 100.0, "Hel") + &line(42.6, 100.0, "lo") + &line(100.0, 100.0, "World");
        let h = plain(&[&content]);
        let texts: Vec<String> = h.text_runs(0).into_iter().map(|r| r.text).collect();
        assert_eq!(texts, ["Hello World"]);
        assert_eq!(h.text(None), "Hello World");
    }

    // Ported: $SRC packages/engine-ts/test/pdf-text.test.ts "[F-PDF-17] keeps separate lines apart and orders pages with a blank line between them"
    #[test]
    fn f_pdf_17_keeps_separate_lines_apart_and_orders_pages_with_a_blank_line_between_them() {
        let first = line(10.0, 150.0, "first") + &line(10.0, 120.0, "second");
        // A page without text adds no blank lines of its own
        let h = plain(&[&first, "", &line(10.0, 150.0, "third")]);
        let texts: Vec<String> = h.text_runs(0).into_iter().map(|r| r.text).collect();
        assert_eq!(texts, ["first", "second"]);
        assert_eq!(h.text(None), "first\nsecond\n\nthird");
    }

    // Ported: $SRC packages/engine-ts/test/pdf-text.test.ts "[F-PDF-17] hit tests text and selects ranges with rectangles and copied text"
    #[test]
    fn f_pdf_17_hit_tests_text_and_selects_ranges_with_rectangles_and_copied_text() {
        let h = plain(&[&line(40.0, 120.0, "Hello World")]);
        let run = h.text_runs(0).remove(0);
        let inside = PointPt { x: run.edges_pt[8] + 1.0, y: run.rect.y + run.rect.h / 2.0 };
        assert_eq!(h.hit_test(0, inside).unwrap().pos, Some(pos(0, 0, 8)));
        // A click beyond the text snaps to the end of the only run
        assert_eq!(h.hit_test(0, PointPt { x: 290.0, y: 190.0 }).unwrap().pos.unwrap().offset, 11);
        // The first word is selected
        let (from, to) = (pos(0, 0, 0), pos(0, 0, 5));
        assert_eq!(h.text(Some((from, to))), "Hello");
        let rects = h.selection_rects(from, to);
        assert_eq!(rects.len(), 1);
        assert!(close(rects[0].rect.x, run.edges_pt[0]));
        assert!(close(rects[0].rect.x + rects[0].rect.w, run.edges_pt[5]));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-text.test.ts "[F-PDF-17] keeps turned text in its own frame so selection and hit testing still work"
    #[test]
    fn f_pdf_17_keeps_turned_text_in_its_own_frame_so_selection_and_hit_testing_still_work() {
        let h = plain(&["BT /F1 20 Tf 0 1 -1 0 150 40 Tm (Rotated) Tj ET"]);
        let run = h.text_runs(0).remove(0);
        assert_eq!(run.text, "Rotated");
        // The run says how it is turned and can still be hit
        let turn = run.turn.unwrap();
        assert!((turn.deg.abs() - 90.0).abs() < 1.0);
        assert_eq!(h.hit_test(0, PointPt { x: turn.cx, y: turn.cy }).unwrap().pos.unwrap().run, 0);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-text.test.ts "[F-PDF-17] finds text across pages with case and whole-word options and exact rectangles"
    #[test]
    fn f_pdf_17_finds_text_across_pages_with_case_and_whole_word_options_and_exact_rectangles() {
        let h = plain(&[&line(10.0, 150.0, "Cat and catalog"), &line(10.0, 150.0, "a cat")]);
        let all = find(h.as_ref(), "cat", FindOptions::default());
        let found: Vec<(u32, &str)> = all.iter().map(|a| (a.0, a.1.as_str())).collect();
        assert_eq!(found, [(0, "Cat"), (0, "cat"), (1, "cat")]);
        // Whole words skip "catalog"; matching case skips "Cat"
        let count = |options| find(h.as_ref(), "cat", options).len();
        assert_eq!(count(FindOptions { whole_word: true, ..FindOptions::default() }), 2);
        assert_eq!(count(FindOptions { match_case: true, ..FindOptions::default() }), 2);
        assert_eq!(count(FindOptions { max_results: Some(1), ..FindOptions::default() }), 1);
        // The rectangle runs from the first to the fourth edge
        let run = h.text_runs(0).remove(0);
        assert!(close(all[0].2.x, run.edges_pt[0]));
        assert!(close(all[0].2.w, run.edges_pt[3] - run.edges_pt[0]));
        assert_eq!(find(h.as_ref(), "absent", FindOptions::default()), []);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-text.test.ts "[F-PDF-17] cancels a find through its signal"
    #[test]
    fn f_pdf_17_cancels_a_find_through_its_signal() {
        let h = plain(&[&line(10.0, 150.0, "cat"), &line(10.0, 150.0, "cat")]);
        let cancel = CancelToken::default();
        cancel.cancel();
        assert_eq!(h.find("cat", &FindOptions::default(), &cancel), Err(EngineError::Cancelled));
        // Nothing wanted: no page is read, so the token is not looked at (as v1.0)
        let none = FindOptions { max_results: Some(0), ..FindOptions::default() };
        assert_eq!(h.find("cat", &none, &cancel), Ok(Vec::new()));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-text.test.ts "[F-PDF-17] validates page indexes at the boundary"
    #[test]
    fn f_pdf_17_validates_page_indexes_at_the_boundary() {
        // An index is a u32 here, so negative and fractional ones cannot be asked
        let h = plain(&[&line(10.0, 150.0, "x")]);
        for bad in [1, u32::MAX] {
            assert_eq!(h.page_size(bad), Err(EngineError::Validation { field: "page".into() }));
            // The contract's lists have no error: a page that does not exist has nothing
            assert_eq!(h.text_runs(bad), []);
            assert_eq!(h.links(bad), []);
            assert_eq!(h.hit_test(bad, PointPt { x: 10.0, y: 50.0 }), None);
        }
        // A position far past the end ends the walk there
        let end = pos(u32::MAX, 0, 0);
        assert_eq!(h.text(Some((pos(0, 0, 0), end))), "x");
        assert_eq!(h.selection_rects(pos(0, 0, 0), end).len(), 1);
        assert_eq!(h.text(Some((end, end))), "");
    }

    // ---- F-PDF-18 outline, destinations and links ----------------------------------------------------------

    fn link(rect: &str, action: &str) -> String {
        format!("<< /Type /Annot /Subtype /Link /Rect {rect} {action} >>")
    }

    // Ported: $SRC packages/engine-ts/test/pdf-text.test.ts "[F-PDF-18] reads bookmarks as a tree with page targets, UTF-16 titles and GoTo actions"
    #[test]
    fn f_pdf_18_reads_bookmarks_as_a_tree_with_page_targets_utf_16_titles_and_goto_actions() {
        // Two chapters; the first has two sections, one through a GoTo action
        let extra = [
            (20, "<< /Type /Outlines /First 21 0 R /Last 24 0 R /Count 4 >>"),
            (21, "<< /Title (Chapter 1) /Parent 20 0 R /Next 24 0 R /First 22 0 R /Last 23 0 R /Dest [10 0 R /Fit] >>"),
            (22, "<< /Title (Section 1.1) /Parent 21 0 R /Next 23 0 R /Dest [11 0 R /XYZ 0 100 0] >>"),
            (23, "<< /Title (Section 1.2) /Parent 21 0 R /Prev 22 0 R /A << /S /GoTo /D [12 0 R /Fit] >> >>"),
            (24, "<< /Title <FEFF00C400E4> /Parent 20 0 R /Prev 21 0 R /Dest [12 0 R /Fit] >>"),
        ];
        let h = open(pages(&["a", "b", "c"], &extra, "/Outlines 20 0 R", |_| String::new()));
        let outline = h.outline();
        // The second title is UTF-16
        let titles: Vec<&str> = outline.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(titles, ["Chapter 1", "Ää"]);
        assert_eq!(outline[0].target.index, 0);
        // Chapter 1 keeps both sections
        let children: Vec<(&str, u32)> =
            outline[0].children.iter().map(|c| (c.title.as_str(), c.target.index)).collect();
        assert_eq!(children, [("Section 1.1", 1), ("Section 1.2", 2)]);
        assert_eq!(outline[1].target.index, 2);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-text.test.ts "[F-PDF-18] survives bookmark cycles and returns no outline for documents without one"
    #[test]
    fn f_pdf_18_survives_bookmark_cycles_and_returns_no_outline_for_documents_without_one() {
        // /Next of the second item names the first
        let extra = [
            (20, "<< /Type /Outlines /First 21 0 R >>"),
            (21, "<< /Title (A) /Next 22 0 R /Dest [10 0 R /Fit] >>"),
            (22, "<< /Title (B) /Next 21 0 R /Dest [10 0 R /Fit] >>"),
        ];
        let h = open(pages(&["a"], &extra, "/Outlines 20 0 R", |_| String::new()));
        let titles: Vec<String> = h.outline().into_iter().map(|i| i.title).collect();
        assert_eq!(titles, ["A", "B"]);
        // No /Outlines, no bookmarks
        assert_eq!(plain(&["a"]).outline(), []);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-text.test.ts "[F-PDF-18] reads URI links, explicit and named destinations and drops every other action"
    #[test]
    fn f_pdf_18_reads_uri_links_explicit_and_named_destinations_and_drops_every_other_action() {
        // URI, explicit, named, name tree, and two refused actions
        let annotations = [
            link("[10 150 110 170]", "/A << /S /URI /URI (https://example.org/x) >>"),
            link("[10 120 110 140]", "/A << /S /GoTo /D [11 0 R /Fit] >>"),
            link("[10 90 110 110]", "/A << /S /GoTo /D (second) >>"),
            link("[10 60 110 80]", "/Dest (tree)"),
            link("[10 30 110 50]", "/A << /S /GoToR /F (other.pdf) /D [0 /Fit] >>"),
            link("[150 30 250 50]", "/A << /S /Launch /F (cmd.exe) >>"),
        ];
        let mut extra: Vec<(u32, &str)> = (30..).zip(annotations.iter().map(String::as_str)).collect();
        extra.push((36, "<< /D [11 0 R /Fit] >>"));
        let root = "/Dests << /second 36 0 R >> /Names << /Dests << /Names [(tree) [11 0 R /Fit]] >> >>";
        // All six sit on the first page
        let entry = |i| {
            if i == 0 { "/Annots [30 0 R 31 0 R 32 0 R 33 0 R 34 0 R 35 0 R]".to_owned() } else { String::new() }
        };
        let h = open(pages(&["p1", "p2"], &extra, root, entry));
        let links = h.links(0);
        let targets: Vec<&LinkTarget> = links.iter().map(|l| &l.target).collect();
        let url = LinkTarget::Url { url: "https://example.org/x".into() };
        let second = LinkTarget::Page { page: 1 };
        assert_eq!(targets, [&url, &second, &second, &second]);
        // User (10,150)-(110,170) on a 200-high page is y = 30…50
        assert_eq!(links[0].rect, RectPt { x: 10.0, y: 30.0, w: 100.0, h: 20.0 });
        assert_eq!(h.hit_test(0, PointPt { x: 50.0, y: 40.0 }).unwrap().link.unwrap().target, url);
        assert_eq!(h.links(1), []);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-text.test.ts "[F-PDF-18] does not draw link borders, so links leave the page unchanged"
    #[test]
    fn f_pdf_18_does_not_draw_link_borders_so_links_leave_the_page_unchanged() {
        let border = link("[0 0 300 200]", "/A << /S /URI /URI (https://e.org) >> /Border [0 0 3]");
        let content = "BT /F1 20 Tf 10 100 Td (x) Tj ET";
        // The same page with and without a bordered link
        let with = open(pages(&[content], &[(30, &border)], "", |_| "/Annots [30 0 R]".to_owned()));
        let page = PageRenderRequest { page: 0, scale: 1.0 };
        let a = with.render(&page, &CancelToken::default()).unwrap();
        let b = plain(&[content]).render(&page, &CancelToken::default()).unwrap();
        // Pixel for pixel
        assert!(a.rgba == b.rgba);
    }

    // F-PDF-18 (the step's own case): script and launch actions give no link, wherever they sit
    #[test]
    fn f_pdf_18_javascript_and_launch_actions_give_no_link() {
        let actions = [
            "/A << /S /JavaScript /JS (app.alert(1)) >>",
            "/A << /S /Launch /F (cmd.exe) >>",
            "/A << /S /Launch /F << /F (http://evil.example/x.exe) /FS /URL >> >>",
            // A usable /Dest beside a refused action is not used either
            "/A << /S /JavaScript /JS (x) >> /Dest [10 0 R /Fit]",
        ];
        // The annotation covers the point that is hit
        for action in actions {
            let annotation = link("[0 0 100 100]", action);
            let h = open(pages(&["a"], &[(30, &annotation)], "", |_| "/Annots [30 0 R]".to_owned()));
            assert_eq!(h.links(0), [], "{action}");
            assert_eq!(h.hit_test(0, PointPt { x: 50.0, y: 150.0 }).and_then(|h| h.link), None, "{action}");
        }
    }

    // ---- F-PERF-16 reading text does not disturb the pages being viewed ------------------------------------

    /// `n` pages with a line each and more operators than the limit given, so each interpretation of a page adds one
    /// `object-not-drawn` warning: the count is the number of interpretations.
    fn book(n: u32) -> Box<dyn PdfHandle> {
        // Objects: page 10 + i, content 10 + n + i
        let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 10 + i)).collect();
        let mut objects = std::collections::BTreeMap::new();
        objects.insert(1, text("<< /Type /Catalog /Pages 2 0 R >>"));
        objects.insert(2, text(&format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" "))));
        objects.insert(5, text("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"));
        // Each content ends in padding past the limit
        for i in 0..n {
            let page = format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Contents {} 0 R /Resources << /Font << /F1 5 0 R >> >> >>",
                10 + n + i
            );
            objects.insert(10 + i, text(&page));
            let content = line(40.0, 120.0, &format!("Page {i} about apples")) + &"q Q ".repeat(10);
            objects.insert(10 + n + i, flate("", content.as_bytes()));
        }
        // The text line takes five operators, so the page stops inside the padding
        let limits = PdfLimits { max_operators: 12, ..pdf_limits(&desktop()) };
        let doc = PdfDocument::open(pdf(&objects).into(), None, limits).unwrap();
        create_pdf_handle(doc, PdfDeps { fonts: pack(), ..PdfDeps::default() }).unwrap()
    }

    fn interpreted(h: &dyn PdfHandle) -> u32 {
        h.warnings().iter().find(|w| w.code == WarningCode::ObjectNotDrawn).map_or(0, |w| w.count)
    }

    // Ported: $SRC packages/engine-ts/test/pdf-text.test.ts "[F-PERF-16] reading the text of 300 pages, and finding in them, leaves a viewed page in the page cache"
    #[test]
    fn f_perf_16_reading_the_text_of_300_pages_and_finding_in_them_leaves_a_viewed_page_in_the_page_cache() {
        let h = book(300);
        render(h.as_ref(), 0, 0.5);
        assert_eq!(interpreted(h.as_ref()), 1);
        // The indexer's work: the text of every other page, then a search through all of them
        for i in 1..300 {
            h.text_runs(i);
        }
        assert_eq!(interpreted(h.as_ref()), 300);
        let many = FindOptions { max_results: Some(1000), ..FindOptions::default() };
        assert_eq!(find(h.as_ref(), "apples", many).len(), 300);
        // Page 0 came from the page cache; the other 299 had left the 64-page text cache and were read once more
        assert_eq!(interpreted(h.as_ref()), 599);
        render(h.as_ref(), 0, 1.0);
        assert_eq!(interpreted(h.as_ref()), 599);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-text.test.ts "[F-PERF-16] the runs read for text equal the runs of a page that was viewed first"
    #[test]
    fn f_perf_16_the_runs_read_for_text_equal_the_runs_of_a_page_that_was_viewed_first() {
        let (cold, viewed) = (book(12), book(12));
        // One handle views the page first, the other reads it cold
        render(viewed.as_ref(), 7, 0.5);
        assert_eq!(cold.text_runs(7), viewed.text_runs(7));
        assert_eq!(cold.text_runs(7)[0].text, "Page 7 about apples");
    }

    // Ported: $SRC packages/engine-ts/test/pdf-text.test.ts "[F-PERF-16] a page whose text was just read is not interpreted again when it is shown next"
    #[test]
    fn f_perf_16_a_page_whose_text_was_just_read_is_not_interpreted_again_when_it_is_shown_next() {
        let h = book(5);
        // The text layer and the bitmap of a page are asked for together
        h.text_runs(3);
        render(h.as_ref(), 3, 0.5);
        assert_eq!(interpreted(h.as_ref()), 1);
        // Only the last page read is kept for showing
        h.text_runs(1);
        h.text_runs(2);
        render(h.as_ref(), 1, 0.5);
        assert_eq!(interpreted(h.as_ref()), 4);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-text.test.ts "[F-PERF-16] the text of pages is kept in a bounded cache: a page read long ago is read again, a recent one is not"
    #[test]
    fn f_perf_16_the_text_of_pages_is_kept_in_a_bounded_cache() {
        let h = book(100);
        // 100 pages in order: the last 64 are kept
        for i in 0..100 {
            h.text_runs(i);
        }
        h.text_runs(99);
        assert_eq!(interpreted(h.as_ref()), 100);
        // The first page is read from scratch
        h.text_runs(0);
        assert_eq!(interpreted(h.as_ref()), 101);
    }

    // F-PERF-16: the cache holds exactly 64 pages, and reading one again keeps it longer
    #[test]
    fn f_perf_16_the_text_cache_holds_64_pages_least_recently_read_first_out() {
        let h = book(66);
        // Exactly full: page 0 is still there
        for i in 0..64 {
            h.text_runs(i);
        }
        h.text_runs(0);
        assert_eq!(interpreted(h.as_ref()), 64);
        // The 65th page pushes out page 1, the one read longest ago
        h.text_runs(64);
        h.text_runs(0);
        assert_eq!(interpreted(h.as_ref()), 65);
        h.text_runs(1);
        assert_eq!(interpreted(h.as_ref()), 66);
    }

    // F-PERF-16: reading the text of a viewed page does not move it in the page cache
    #[test]
    fn f_perf_16_reading_text_does_not_keep_a_viewed_page_longer() {
        let h = book(12);
        // Ten pages fill the page cache
        for i in 0..10 {
            render(h.as_ref(), i, 0.2);
        }
        h.text_runs(0);
        // The eleventh page viewed pushes out page 0 all the same
        render(h.as_ref(), 10, 0.2);
        render(h.as_ref(), 0, 0.2);
        assert_eq!(interpreted(h.as_ref()), 12);
    }

    // A cancelled page is not kept: the next request reads it
    #[test]
    fn f_pdf_17_a_cancelled_search_keeps_nothing() {
        let h = book(3);
        // Cancelled before the first page
        let cancel = CancelToken::default();
        cancel.cancel();
        assert_eq!(h.find("apples", &FindOptions::default(), &cancel), Err(EngineError::Cancelled));
        assert_eq!(interpreted(h.as_ref()), 0);
        assert_eq!(find(h.as_ref(), "apples", FindOptions::default()).len(), 3);
        // Also when every page's text is already kept and nothing is left to interpret
        assert_eq!(h.find("apples", &FindOptions::default(), &cancel), Err(EngineError::Cancelled));
    }

    // ---- what v1.0 recorded ---------------------------------------------------------------------------------

    fn glyph(v: &Value) -> PlacedGlyph {
        // Every number of a recorded glyph
        let n = |key: &str| v[key].as_f64().unwrap();
        // Field by field, as v1.0 names them
        PlacedGlyph {
            unicode: Arc::from(v["unicode"].as_str().unwrap()),
            x: n("x"),
            y: n("y"),
            dx: n("dx"),
            dy: n("dy"),
            ux: n("ux"),
            uy: n("uy"),
            size: n("size"),
            ascent: n("ascent"),
            descent: n("descent"),
        }
    }

    fn same(what: &str, expected: &Value, got: &Value, found: &mut Vec<String>) {
        found.extend(differences(expected, got).iter().map(|d| format!("{what}: {d}")));
    }

    // F-PDF-17: every threshold of line grouping and line joining, on glyph lists
    #[test]
    fn f_pdf_17_groups_glyphs_into_runs_as_v1() {
        // Runs and page text of each recorded glyph list
        let recorded = recorded();
        let mut found = Vec::new();
        let cases = recorded["glyphCases"].as_array().unwrap();
        assert_eq!(cases.len(), 40);
        for case in cases {
            let name = case["name"].as_str().unwrap();
            let glyphs: Vec<PlacedGlyph> = case["glyphs"].as_array().unwrap().iter().map(glyph).collect();
            let runs = build_runs(&glyphs);
            same(name, &case["runs"], &json!(runs), &mut found);
            same(name, &case["text"], &json!(page_text(&runs)), &mut found);
        }
        // Line joining, on runs
        for case in recorded["textCases"].as_array().unwrap() {
            let runs: Vec<TextRun> = serde_json::from_value(case["runs"].clone()).unwrap();
            same(case["name"].as_str().unwrap(), &case["text"], &json!(page_text(&runs)), &mut found);
        }
        // All mismatches are shown together
        assert!(found.is_empty(), "{}", found.join("\n"));
    }

    // F-PDF-17, F-PDF-18: crafted files answer every question of the handle as v1.0 does
    #[test]
    fn f_pdf_18_answers_every_crafted_file_as_v1() {
        let recorded = recorded();
        let files = recorded["files"].as_array().unwrap();
        assert_eq!(files.len(), 23);
        let mut found = Vec::new();
        for file in files {
            let name = file["name"].as_str().unwrap();
            // Each file is asked everything that was recorded
            let h = open(unhex(&file["pdf"]));
            let pages = 0..h.page_count();
            same(&format!("{name} outline"), &file["outline"], &json!(h.outline()), &mut found);
            let links: Vec<_> = pages.clone().map(|i| h.links(i)).collect();
            same(&format!("{name} links"), &file["links"], &json!(links), &mut found);
            let runs: Vec<_> = pages.map(|i| h.text_runs(i)).collect();
            same(&format!("{name} runs"), &file["runs"], &json!(runs), &mut found);
            same(&format!("{name} text"), &file["text"], &json!(h.text(None)), &mut found);
            // Searches
            for wanted in file["finds"].as_array().unwrap() {
                let query = wanted["query"].as_str().unwrap();
                let options: FindOptions = serde_json::from_value(wanted["options"].clone()).unwrap();
                let hits = h.find(query, &options, &CancelToken::default()).unwrap();
                same(&format!("{name} find {query:?} {options:?}"), &wanted["hits"], &json!(hits), &mut found);
            }
            // Points
            for wanted in file["hits"].as_array().unwrap() {
                let n = |key: &str| wanted[key].as_f64().unwrap();
                let page = u32::try_from(wanted["page"].as_u64().unwrap()).unwrap();
                let hit = h.hit_test(page, PointPt { x: n("x"), y: n("y") });
                same(&format!("{name} hit {page} {} {}", n("x"), n("y")), &wanted["hit"], &json!(hit), &mut found);
            }
            // Selections
            for wanted in file["selections"].as_array().unwrap() {
                let at = |key: &str| serde_json::from_value::<Pos>(wanted[key].clone()).unwrap();
                let (from, to) = (at("from"), at("to"));
                let what = format!("{name} selection {from:?} {to:?}");
                same(&what, &wanted["text"], &json!(h.text(Some((from, to)))), &mut found);
                let rects = h.selection_rects(from, to);
                let rects: Vec<Value> = rects.iter().map(|r| json!({ "page": r.page, "rect": r.rect })).collect();
                same(&what, &wanted["rects"], &json!(rects), &mut found);
            }
        }
        // All mismatches are shown together
        assert!(found.is_empty(), "{} differences\n{}", found.len(), found.join("\n"));
    }

    // ---- limits v1.0 lacks ----------------------------------------------------------------------------------

    // Hostile input: the text of one page is capped, at the cap and one past it
    #[test]
    fn f_pdf_20_the_text_of_one_page_is_capped() {
        let glyph = |units: usize, x: f64| PlacedGlyph {
            unicode: "a".repeat(units).into(),
            x,
            y: 0.0,
            dx: 1.0,
            dy: 0.0,
            ux: 0.0,
            uy: -1.0,
            size: 10.0,
            ascent: 0.8,
            descent: -0.2,
        };
        // The last glyph fits exactly or not at all
        let held = |last: usize| {
            let runs = build_runs(&[glyph(MAX_PAGE_TEXT_UNITS - 1, 0.0), glyph(last, 1.0)]);
            (runs[0].text.len(), runs[0].edges_pt.len())
        };
        // A glyph that would pass the cap adds no text
        assert_eq!(held(1), (MAX_PAGE_TEXT_UNITS, MAX_PAGE_TEXT_UNITS + 1));
        assert_eq!(held(2), (MAX_PAGE_TEXT_UNITS - 1, MAX_PAGE_TEXT_UNITS));
        // The space across a gap counts too
        let full = build_runs(&[glyph(MAX_PAGE_TEXT_UNITS, 0.0), glyph(1, 5.0)]);
        assert_eq!(full[0].text.len(), MAX_PAGE_TEXT_UNITS);
    }

    /// One link on a one-page file whose /URI is `length` bytes long.
    fn url_links(length: usize) -> usize {
        let annotation = link("[0 0 10 10]", &format!("/A << /S /URI /URI ({}) >>", "u".repeat(length)));
        let h = open(pages(&["a"], &[(30, &annotation)], "", |_| "/Annots [30 0 R]".to_owned()));
        h.links(0).len()
    }

    // Hostile input: a huge /URI is no link, and only the start of a huge title is read
    #[test]
    fn f_pdf_20_caps_link_and_title_strings() {
        // At the limit and one past it
        assert_eq!((url_links(8192), url_links(8193)), (1, 0));
        let title = format!("<< /Title ({}) >>", "t".repeat(9000));
        let extra = [(20, "<< /First 21 0 R >>"), (21, title.as_str())];
        let h = open(pages(&["a"], &extra, "/Outlines 20 0 R", |_| String::new()));
        assert_eq!(h.outline()[0].title.len(), 8192);
    }

    // Hostile input: the outline stops at 20,000 items
    #[test]
    fn f_pdf_20_caps_the_bookmark_count() {
        // A chain of `n` items
        let count = |n: u32| {
            let items: Vec<String> = (0..n).map(|i| format!("<< /Title (x) /Next {} 0 R >>", 201 + i)).collect();
            let mut extra = vec![(20, "<< /First 200 0 R >>")];
            extra.extend((200..).zip(items.iter().map(String::as_str)));
            open(pages(&["a"], &extra, "/Outlines 20 0 R", |_| String::new())).outline().len()
        };
        // Exactly the cap, then one past it
        assert_eq!((count(20_000), count(20_001)), (20_000, 20_000));
    }

    // Hostile input: children count towards the same cap as their siblings
    #[test]
    fn f_pdf_20_caps_nested_bookmarks_with_their_siblings() {
        // Object 200 has one child, 21, and 19,999 siblings after it: one bookmark too many.
        // v1.0 keeps 19,999 at the top and the child
        let mut items = vec!["<< /Title (x) /First 21 0 R /Next 201 0 R >>".to_owned()];
        items.extend((1..20_000).map(|i| format!("<< /Title (x) /Next {} 0 R >>", 201 + i)));
        let mut extra = vec![(20, "<< /First 200 0 R >>"), (21, "<< /Title (child) >>")];
        extra.extend((200..).zip(items.iter().map(String::as_str)));
        let bytes = pages(&["a"], &extra, "/Outlines 20 0 R", |_| String::new());
        let outline = open(bytes).outline();
        assert_eq!((outline.len(), outline[0].children.len()), (19_999, 1));
    }

    // Hostile input: searching one huge name tree for many links stops at the step budget
    #[test]
    fn f_pdf_20_caps_the_work_of_name_tree_searches() {
        // 5,000 links, each looking past 10,000 names for the last one: 50 million steps, the budget is 20 million
        let names: String = (0..10_000).map(|i| format!("(n{i:05}) [10 0 R /Fit] ")).collect();
        let tree = format!("<< /Names [{names}] >>");
        let annotation = link("[0 0 10 10]", "/Dest (n09999)");
        let list = "30 0 R ".repeat(5_000);
        let extra = [(30, annotation.as_str()), (50, tree.as_str())];
        let h = open(pages(&["a"], &extra, "/Names << /Dests 50 0 R >>", |_| format!("/Annots [{list}]")));
        // Each search takes 10,001 steps: the node and every name
        assert_eq!(h.links(0).len(), 1999);
    }
}
