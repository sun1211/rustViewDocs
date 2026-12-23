//! PDF page rendering (F-PDF-07, 08, 13, 14, 15, 16, 19): paths, colour, images, shadings and patterns, transparency,
//! annotations, paper themes and tiles. Pages are 200 × 200 points, so user (x, y) is device (x, 200 − y) at scale 1.
//! Expected values are v1.0's: from its tests, or from running it on the same bytes.
// Test code: a broken fixture should stop the test at once; small fixed sizes are indexed and counted directly
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing, clippy::arithmetic_side_effects)]

// The module name puts every test under `test(render)`, the step's test command
mod render {
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    use vd_contracts::OpenLimits;
    use vd_contracts::{
        AreaRenderRequest, Bitmap, CancelToken, EngineError, PageRenderRequest, PaperTheme, PdfHandle, PdfView, RectPt,
        WarningCode,
    };
    use vd_engine_base::image::{JpegScale, PictureCache};
    use vd_engine_base::raster::canvas::{Canvas, ClipBox, Rgba, parse_color};
    use vd_engine_base::raster::path::Polyline;
    use vd_engine_base::scene::RenderError;
    use vd_engine_pdf::ccitt::run_codes;
    use vd_engine_pdf::display::{
        BlendMode, BooleanOp, Clip, DisplayOp, GroupFilter, ImageData, ImageRef, ImageSource, OpKind, PageDisplay,
        Paint, PdfImage, Rgb, SoftMask,
    };
    use vd_engine_pdf::document::{PdfDocument, PdfLimits, pdf_limits};
    use vd_engine_pdf::geometry::{Matrix, PdfPath, apply_matrix, invert_matrix, multiply};
    use vd_engine_pdf::raster::{RasterOptions, draw_display, shrink_image};
    use vd_engine_pdf::{PdfDeps, create_pdf_handle, open_pdf, open_pdf_with};
    use vd_formats::{LimitsProfile, limits_for};

    const WHITE: Rgb = [255, 255, 255];
    const RED: Rgb = [255, 0, 0];
    const BLUE: Rgb = [0, 0, 255];
    const BLACK: Rgb = [0, 0, 0];
    const MIB: u64 = 1024 * 1024;

    // ---- fixtures ------------------------------------------------------------------------------------------

    /// An object body from text.
    fn text(body: &str) -> Vec<u8> {
        body.as_bytes().to_vec()
    }

    /// A stream object: `dict` entries and `data`, with its /Length.
    fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
        // /Length is written from the data
        let mut out = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
        out.extend_from_slice(data);
        out.extend_from_slice(b"\nendstream");
        out
    }

    /// An image XObject.
    fn image(dict: &str, data: &[u8]) -> Vec<u8> {
        stream(&format!("/Type /XObject /Subtype /Image {dict}"), data)
    }

    /// A PDF of the numbered objects with a classic cross-reference table; object 1 is the catalog.
    fn pdf(objects: &[(u32, Vec<u8>)]) -> Vec<u8> {
        // Numbers not listed are free entries of the table
        let size = objects.iter().map(|o| o.0).max().unwrap() + 1;
        let mut out = b"%PDF-1.7\n".to_vec();
        let mut offsets = vec![None; size as usize];
        for (num, body) in objects {
            offsets[*num as usize] = Some(out.len());
            out.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
            out.extend_from_slice(body);
            out.extend_from_slice(b"\nendobj\n");
        }
        // Exact offsets, so nothing needs repair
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

    /// One 200 × 200 page: content, resources, extra objects (from 6) and page entries. An extra object 1 replaces
    /// the catalog.
    fn page_with(content: &[u8], resources: &str, extra: Vec<(u32, Vec<u8>)>, entries: &str) -> Vec<u8> {
        let page = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << {resources} >> {entries} >>"
        );
        // The page dictionary takes the caller's resources and entries
        let mut objects = vec![
            (1, text("<< /Type /Catalog /Pages 2 0 R >>")),
            (2, text("<< /Type /Pages /Kids [3 0 R] /Count 1 >>")),
            (3, text(&page)),
            (4, stream("", content)),
        ];
        // A caller's object takes the place of the default with its number
        for (num, body) in extra {
            objects.retain(|o| o.0 != num);
            objects.push((num, body));
        }
        objects.sort_by_key(|o| o.0);
        pdf(&objects)
    }

    fn desktop() -> OpenLimits {
        limits_for(LimitsProfile::Desktop)
    }

    fn open(bytes: Vec<u8>) -> Box<dyn PdfHandle> {
        open_pdf(bytes.into(), None, &desktop()).unwrap()
    }

    /// Opens with reader limits of the test's own.
    fn open_limited(bytes: Vec<u8>, change: impl FnOnce(&mut PdfLimits)) -> Box<dyn PdfHandle> {
        // Desktop limits, then the one the test lowers
        let mut limits = pdf_limits(&desktop());
        change(&mut limits);
        create_pdf_handle(PdfDocument::open(bytes.into(), None, limits).unwrap(), PdfDeps::default()).unwrap()
    }

    /// Dependencies with a picture budget the test can read.
    fn deps(budget: u64, reduced_jpeg: bool) -> (PdfDeps, Arc<Mutex<PictureCache>>) {
        let pictures = Arc::new(Mutex::new(PictureCache::new(budget)));
        (PdfDeps { pictures: pictures.clone(), reduced_jpeg, ..PdfDeps::default() }, pictures)
    }

    fn page(h: &dyn PdfHandle, page: u32, scale: f64) -> Bitmap {
        h.render(&PageRenderRequest { page, scale }, &CancelToken::default()).unwrap()
    }

    fn area(h: &dyn PdfHandle, page: u32, scale: f64, area: RectPt) -> Bitmap {
        h.render_area(&AreaRenderRequest { page, scale, area }, &CancelToken::default()).unwrap()
    }

    /// The first page of a one-page PDF built from content, resources and extra objects, at scale 1.
    fn draw(content: &str, resources: &str, extra: Vec<(u32, Vec<u8>)>) -> Bitmap {
        page(open(page_with(content.as_bytes(), resources, extra, "")).as_ref(), 0, 1.0)
    }

    /// RGB of the device pixel for user-space point (x, y).
    fn at(b: &Bitmap, x: f64, y: f64) -> Rgb {
        let i = ((f64::from(b.height) - y).floor() as usize * b.width as usize + x.floor() as usize) * 4;
        [b.rgba[i], b.rgba[i + 1], b.rgba[i + 2]]
    }

    /// Whether each channel is within `tol` of the expectation.
    fn near(a: Rgb, e: Rgb, tol: u8) -> bool {
        a.iter().zip(e).all(|(&a, e)| a.abs_diff(e) <= tol)
    }

    /// Number of pixels with a channel below `threshold`.
    fn inked(b: &Bitmap, threshold: u8) -> usize {
        b.rgba.as_chunks::<4>().0.iter().filter(|p| p[..3].iter().any(|&v| v < threshold)).count()
    }

    fn warned(h: &dyn PdfHandle, code: WarningCode) -> u32 {
        h.warnings().iter().find(|w| w.code == code).map_or(0, |w| w.count)
    }

    const PLACE: &str = "q 100 0 0 100 50 50 cm /Im Do Q";
    const IM: &str = "/XObject << /Im 6 0 R >>";

    // ---- F-PDF-07 paths, strokes and clips -----------------------------------------------------------------

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-07] fills with the non-zero and the even-odd rule"
    #[test]
    fn f_pdf_07_fills_with_the_non_zero_and_the_even_odd_rule() {
        // Two same-direction squares: non-zero fills the inner one, even-odd leaves a hole
        let nz = draw("1 0 0 rg 20 20 160 160 re 60 60 80 80 re f", "", vec![]);
        let eo = draw("1 0 0 rg 20 20 160 160 re 60 60 80 80 re f*", "", vec![]);
        assert_eq!(at(&nz, 100.0, 100.0), RED);
        assert_eq!(at(&eo, 100.0, 100.0), WHITE);
        assert_eq!(at(&eo, 30.0, 30.0), RED);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-07] strokes with butt, round and square caps"
    #[test]
    fn f_pdf_07_strokes_with_butt_round_and_square_caps() {
        // The line ends at x = 60 and 140; the probe at 55 is only inked by a cap that reaches out
        let probe = |cap: u32| {
            let b = draw(&format!("20 w {cap} J 60 100 m 140 100 l S"), "", vec![]);
            (!near(at(&b, 55.0, 100.0), WHITE, 20), !near(at(&b, 100.0, 100.0), WHITE, 20))
        };
        // Butt stops at the end; round and square reach past it
        assert_eq!(probe(0), (false, true));
        assert_eq!(probe(1), (true, true));
        assert_eq!(probe(2), (true, true));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-07] dashes a line"
    #[test]
    fn f_pdf_07_dashes_a_line() {
        // [20 20] on a 160-point line: on at 30, off at 50, on at 70
        let b = draw("8 w [20 20] 0 d 20 100 m 180 100 l S", "", vec![]);
        assert!(near(at(&b, 30.0, 100.0), BLACK, 30));
        assert!(near(at(&b, 50.0, 100.0), WHITE, 30));
        assert!(near(at(&b, 70.0, 100.0), BLACK, 30));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-07] joins corners with miter or bevel"
    #[test]
    fn f_pdf_07_joins_corners_with_miter_or_bevel() {
        // The outer corner pixel of a thick right angle is inked with a miter join and empty with a bevel
        let corner = |join: u32| {
            let b = draw(&format!("30 w {join} j 60 60 m 60 140 l 140 140 l S"), "", vec![]);
            !near(at(&b, 48.0, 152.0), WHITE, 20)
        };
        assert!(corner(0));
        assert!(!corner(2));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-07] clips with rectangles and with arbitrary paths, and restores the clip with Q"
    #[test]
    fn f_pdf_07_clips_with_rectangles_and_paths_and_restores_with_q() {
        // A rectangle clip
        let rect = draw("q 50 50 100 100 re W n 1 0 0 rg 0 0 200 200 re f Q", "", vec![]);
        assert_eq!(at(&rect, 100.0, 100.0), RED);
        assert_eq!(at(&rect, 20.0, 20.0), WHITE);
        // A triangular clip
        let tri = draw("q 20 20 m 180 20 l 20 180 l h W n 0 0 1 rg 0 0 200 200 re f Q", "", vec![]);
        assert_eq!(at(&tri, 40.0, 40.0), BLUE);
        assert_eq!(at(&tri, 160.0, 160.0), WHITE);
        // After Q the small clip is gone, so a fill far outside it shows
        let restored = draw("q 0 0 10 10 re W n Q 1 0 0 rg 100 100 20 20 re f", "", vec![]);
        assert_eq!(at(&restored, 110.0, 110.0), RED);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-07] applies cm, curves and the graphics state stack"
    #[test]
    fn f_pdf_07_applies_cm_curves_and_the_state_stack() {
        // A scaled square, a filled circle from four Béziers, and a colour restored by Q
        let b = draw(
            "q 2 0 0 2 0 0 cm 0 0 1 rg 10 10 20 20 re f Q 1 0 0 rg 100 100 m 100 128 78 150 50 150 c \
             22 150 0 128 0 100 c 0 72 22 50 50 50 c 78 50 100 72 100 100 c f",
            "",
            vec![],
        );
        // The square and the disc, then points just outside the disc
        assert_eq!(at(&b, 40.0, 40.0), BLUE);
        assert_eq!(at(&b, 50.0, 100.0), RED);
        assert_eq!(at(&b, 95.0, 60.0), WHITE);
        assert_eq!(at(&b, 4.0, 52.0), WHITE);
    }

    // ---- F-PDF-08 colour -----------------------------------------------------------------------------------

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-08] converts gray, RGB and CMYK"
    #[test]
    fn f_pdf_08_converts_gray_rgb_and_cmyk() {
        // Four swatches: mid gray, process cyan, process black and no ink (white paper)
        let b = draw(
            "0.5 g 0 0 50 50 re f 1 0 0 0 k 50 0 50 50 re f 0 0 0 1 k 100 0 50 50 re f 0 0 0 0 k 150 0 50 50 re f",
            "",
            vec![],
        );
        // Cyan and black ink have known sRGB values
        assert!(near(at(&b, 25.0, 25.0), [128, 128, 128], 1));
        assert!(near(at(&b, 75.0, 25.0), [0, 174, 239], 2));
        assert!(near(at(&b, 125.0, 25.0), [35, 31, 32], 2));
        assert_eq!(at(&b, 175.0, 25.0), WHITE);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-08] converts Separation through an exponential tint function, and Lab, ICCBased and Indexed"
    #[test]
    fn f_pdf_08_converts_separation_lab_icc_and_indexed() {
        // A spot colour with an exponential tint, Lab, an ICC profile (component count only) and a two-colour palette
        let resources = "/ColorSpace << /Sp [/Separation /Spot /DeviceRGB << /FunctionType 2 /Domain [0 1] /C0 [1 1 1] \
             /C1 [1 0 0] /N 1 >>] /Lab [/Lab << /WhitePoint [0.9642 1 0.8249] /Range [-128 127 -128 127] >>] \
             /Icc [/ICCBased 6 0 R] /Idx [/Indexed /DeviceRGB 1 <FF0000 0000FF>] >>";
        let b = draw(
            "/Sp cs 1 scn 0 0 40 40 re f /Sp cs 0.5 scn 40 0 40 40 re f /Lab cs 50 0 0 sc 80 0 40 40 re f \
             /Icc cs 0 1 0 sc 120 0 40 40 re f /Idx cs 1 sc 160 0 40 40 re f",
            resources,
            vec![(6, stream("/N 3", b""))],
        );
        // Full tint, half tint, Lab L=50, ICC green, palette entry 1
        assert!(near(at(&b, 20.0, 20.0), RED, 1));
        assert!(near(at(&b, 60.0, 20.0), [255, 128, 128], 2));
        assert!(near(at(&b, 100.0, 20.0), [119, 119, 119], 8));
        assert!(near(at(&b, 140.0, 20.0), [0, 255, 0], 1));
        assert!(near(at(&b, 180.0, 20.0), BLUE, 1));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-08] evaluates sampled, stitching and PostScript calculator functions"
    #[test]
    fn f_pdf_08_evaluates_sampled_stitching_and_calculator_functions() {
        // Three tint transforms into DeviceGray: a two-sample table, a stitching of two ramps, a calculator program
        let stitch = "<< /FunctionType 3 /Domain [0 1] /Functions [<< /FunctionType 2 /Domain [0 1] /C0 [0] /C1 [1] \
             /N 1 >> << /FunctionType 2 /Domain [0 1] /C0 [1] /C1 [0] /N 1 >>] /Bounds [0.5] /Encode [0 1 0 1] >>";
        let resources = format!(
            "/ColorSpace << /sampled [/Separation /S /DeviceGray 6 0 R] /stitch [/Separation /S /DeviceGray {stitch}] \
             /calc [/Separation /S /DeviceGray 7 0 R] >>"
        );
        let b = draw(
            "/sampled cs 0.5 scn 0 0 40 40 re f /stitch cs 0.25 scn 40 0 40 40 re f /stitch cs 0.75 scn 80 0 40 40 re f \
             /calc cs 1 scn 120 0 40 40 re f /calc cs 0 scn 160 0 40 40 re f",
            &resources,
            vec![
                (6, stream("/FunctionType 0 /Domain [0 1] /Range [0 1] /Size [2] /BitsPerSample 8", &[0, 255])),
                (7, stream("/FunctionType 4 /Domain [0 1] /Range [0 1]", b"{ 1 exch sub }")),
            ],
        );
        // Each of the three functions gives mid gray at the probed tint
        assert!(near(at(&b, 20.0, 20.0), [128, 128, 128], 2));
        assert!(near(at(&b, 60.0, 20.0), [128, 128, 128], 2));
        assert!(near(at(&b, 100.0, 20.0), [128, 128, 128], 2));
        // The calculator program inverts the tint: 1 gives black, 0 gives white
        assert!(near(at(&b, 140.0, 20.0), BLACK, 1));
        assert!(near(at(&b, 180.0, 20.0), WHITE, 1));
    }

    // ---- F-PDF-13 images -----------------------------------------------------------------------------------

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-13] draws raw RGB samples with the first row on top"
    #[test]
    fn f_pdf_13_draws_raw_rgb_samples_first_row_on_top() {
        // A 2×2 image: red, green / blue, white, each quadrant of the 100-point square showing its pixel
        let data = [255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255];
        let b =
            draw(PLACE, IM, vec![(6, image("/Width 2 /Height 2 /BitsPerComponent 8 /ColorSpace /DeviceRGB", &data))]);
        // One probe in each quadrant, one outside the picture
        assert!(near(at(&b, 75.0, 125.0), RED, 1));
        assert!(near(at(&b, 125.0, 125.0), [0, 255, 0], 1));
        assert!(near(at(&b, 75.0, 75.0), BLUE, 1));
        assert_eq!(at(&b, 20.0, 20.0), WHITE);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-13] reads Indexed palettes at 2 bits, /Decode and 16-bit gray"
    #[test]
    fn f_pdf_13_reads_two_bit_palettes_decode_and_16_bit_gray() {
        // Four palette indexes packed two bits each
        let palette =
            "/Width 4 /Height 1 /BitsPerComponent 2 /ColorSpace [/Indexed /DeviceRGB 3 <FF0000 00FF00 0000FF FFFF00>]";
        let idx = draw(PLACE, IM, vec![(6, image(palette, &[0b0001_1011]))]);
        let got = [62.0, 87.0, 112.0, 137.0].map(|x| at(&idx, x, 100.0));
        assert_eq!(got, [RED, [0, 255, 0], BLUE, [255, 255, 0]]);
        // An inverted gray image
        let inverted = "/Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray /Decode [1 0]";
        let inv = draw(PLACE, IM, vec![(6, image(inverted, &[0]))]);
        assert!(near(at(&inv, 100.0, 100.0), WHITE, 1));
        // A 16-bit gray sample
        let wide = "/Width 1 /Height 1 /BitsPerComponent 16 /ColorSpace /DeviceGray";
        let wide = draw(PLACE, IM, vec![(6, image(wide, &[0x80, 0x00]))]);
        assert!(near(at(&wide, 100.0, 100.0), [128, 128, 128], 1));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-13] paints stencil masks with the fill colour and honours colour-key masks"
    #[test]
    fn f_pdf_13_paints_stencils_and_honours_colour_keys() {
        // Bits 0 paint: the 8×1 stencil 0b10101010 paints every other pixel
        let stencil = image("/Width 8 /Height 1 /ImageMask true /BitsPerComponent 1", &[0b1010_1010]);
        let st = draw("0 0 1 rg q 80 0 0 10 10 90 cm /Im Do Q", IM, vec![(6, stencil)]);
        assert!(!near(at(&st, 15.0, 95.0), BLUE, 1));
        assert!(near(at(&st, 25.0, 95.0), BLUE, 1));
        // The red pixel is keyed out and the green page shows through; blue stays
        let keyed = "/Width 2 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceRGB /Mask [255 255 0 0 0 0]";
        let content = format!("0 1 0 rg 0 0 200 200 re f {PLACE}");
        let key = draw(&content, IM, vec![(6, image(keyed, &[255, 0, 0, 0, 0, 255]))]);
        assert!(near(at(&key, 75.0, 100.0), [0, 255, 0], 1));
        assert!(near(at(&key, 125.0, 100.0), BLUE, 1));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-13] applies /SMask soft masks and explicit /Mask streams"
    #[test]
    fn f_pdf_13_applies_soft_masks_and_mask_streams() {
        // A 50 % soft mask over white gives pink
        let base = "/Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceRGB /SMask 7 0 R";
        let alpha = "/Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray";
        let sm = draw(PLACE, IM, vec![(6, image(base, &[255, 0, 0])), (7, image(alpha, &[128]))]);
        assert!(near(at(&sm, 100.0, 100.0), [255, 127, 127], 3));
        // An explicit stencil mask: bit 0 paints (left pixel), bit 1 masks out (right pixel)
        let base = "/Width 2 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceRGB /Mask 7 0 R";
        let stencil = "/Width 2 /Height 1 /ImageMask true /BitsPerComponent 1";
        let extra = vec![(6, image(base, &[255, 0, 0, 255, 0, 0])), (7, image(stencil, &[0b0100_0000]))];
        let mk = draw(PLACE, IM, extra);
        assert!(near(at(&mk, 75.0, 100.0), RED, 1));
        assert_eq!(at(&mk, 125.0, 100.0), WHITE);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-13] decodes DCT (JPEG), Flate with predictors, and inline images"
    #[test]
    fn f_pdf_13_decodes_jpeg_predicted_flate_and_inline_images() {
        // v1.0's hand-made 8×8 JPEG of gray level 200
        let dict = "/Width 8 /Height 8 /BitsPerComponent 8 /ColorSpace /DeviceGray /Filter /DCTDecode";
        let jpg = draw(PLACE, IM, vec![(6, image(dict, include_bytes!("data/gray200.jpg")))]);
        assert!(near(at(&jpg, 100.0, 100.0), [200, 200, 200], 4));
        // Rows "Up"-predicted (filter type 2), zlib-compressed: row 2 adds 100 to row 1
        let dict = "/Width 1 /Height 2 /BitsPerComponent 8 /ColorSpace /DeviceGray /DecodeParms << /Predictor 12 /Columns 1 >> /Filter /FlateDecode";
        let packed = [0x78, 0x9c, 0x63, 0x4a, 0x61, 0x4a, 0x01, 0x00, 0x01, 0xa0, 0x00, 0xcd];
        let pred = draw(PLACE, IM, vec![(6, image(dict, &packed))]);
        assert!(near(at(&pred, 100.0, 125.0), [100, 100, 100], 1));
        assert!(near(at(&pred, 100.0, 75.0), [200, 200, 200], 1));
        // An inline 2×1 RGB image: red then blue
        let content = b"q 100 0 0 100 50 50 cm BI /W 2 /H 1 /BPC 8 /CS /RGB ID \xff\x00\x00\x00\x00\xff EI Q";
        let inline = page(open(page_with(content, "", vec![], "")).as_ref(), 0, 1.0);
        assert!(near(at(&inline, 75.0, 100.0), RED, 1));
        assert!(near(at(&inline, 125.0, 100.0), BLUE, 1));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-04] [F-PDF-13] decodes CCITT Group 4 (a hand-coded 8×2 picture with a black run)"
    #[test]
    fn f_pdf_04_f_pdf_13_decodes_ccitt_group_4() {
        // Row 1: horizontal mode, white 2 and black 3, then V0 to the edge; row 2: three V0 codes
        let dict = "/Width 8 /Height 2 /BitsPerComponent 1 /ColorSpace /DeviceGray /Filter /CCITTFaxDecode /DecodeParms << /K -1 /Columns 8 /Rows 2 >>";
        let b = draw("q 80 0 0 20 10 90 cm /Im Do Q", IM, vec![(6, image(dict, &[0x2f, 0x78]))]);
        // Pixels 2..4 are black in both rows (each pixel is 10 points wide)
        for y in [95.0, 105.0] {
            assert!(near(at(&b, 35.0, y), BLACK, 5));
            assert!(near(at(&b, 15.0, y), WHITE, 5));
            assert!(near(at(&b, 75.0, y), WHITE, 5));
        }
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-04] has prefix-free, complete CCITT run-length code tables"
    #[test]
    fn f_pdf_04_has_prefix_free_complete_ccitt_tables() {
        // Terminating, make-up and extended codes of each colour
        for black in [false, true] {
            let codes: Vec<&str> = run_codes(black).collect();
            let distinct: std::collections::HashSet<&&str> = codes.iter().collect();
            assert_eq!(distinct.len(), codes.len());
            assert_eq!(codes.len(), 64 + 27 + 13);
            // No code is the start of another
            for a in &codes {
                assert!(codes.iter().all(|b| a == b || !b.starts_with(a)), "{a} is a prefix");
            }
        }
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-13] skips JPEG 2000 and JBIG2 images with a warning instead of failing"
    #[test]
    fn f_pdf_13_skips_jpeg_2000_and_jbig2_with_a_warning() {
        // The page still renders and the engine says an image was skipped
        for filter in ["JPXDecode", "JBIG2Decode"] {
            let dict = format!("/Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray /Filter /{filter}");
            let h = open(page_with(PLACE.as_bytes(), IM, vec![(6, image(&dict, &[1, 2, 3]))], ""));
            assert_eq!(inked(&page(h.as_ref(), 0, 1.0), 200), 0);
            assert_eq!(warned(h.as_ref(), WarningCode::ImageSkipped), 1);
        }
    }

    // ---- F-PDF-14 shadings and patterns --------------------------------------------------------------------

    const RAMP: &str = "<< /FunctionType 2 /Domain [0 1] /C0 [1 0 0] /C1 [0 0 1] /N 1 >>";

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-14] paints axial and radial shadings (with Extend)"
    #[test]
    fn f_pdf_14_paints_axial_and_radial_shadings() {
        // One red-to-blue ramp serves both shadings
        let resources = format!(
            "/Shading << /Ax << /ShadingType 2 /ColorSpace /DeviceRGB /Coords [0 0 200 0] /Function {RAMP} >> \
             /Ra << /ShadingType 3 /ColorSpace /DeviceRGB /Coords [100 100 0 100 100 50] /Extend [false true] /Function {RAMP} >> >>"
        );
        let ax = draw("/Ax sh", &resources, vec![]);
        assert!(near(at(&ax, 2.0, 100.0), RED, 6));
        assert!(near(at(&ax, 198.0, 100.0), BLUE, 6));
        assert!(near(at(&ax, 100.0, 100.0), [128, 0, 128], 6));
        // Radial: red at the centre, blue at radius 50 and beyond (the end circle is extended)
        let ra = draw("/Ra sh", &resources, vec![]);
        assert!(near(at(&ra, 100.0, 100.0), RED, 8));
        assert!(near(at(&ra, 100.0, 150.0), BLUE, 10));
        assert!(near(at(&ra, 5.0, 5.0), BLUE, 3));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-14] paints function-based shadings and triangle meshes"
    #[test]
    fn f_pdf_14_paints_function_shadings_and_triangle_meshes() {
        // Type 1 with a program that pushes 0 after x and y: (x, y, 0)
        let function = stream("/FunctionType 4 /Domain [0 1 0 1] /Range [0 1 0 1 0 1]", b"{ 0 }");
        let resources = "/Shading << /Fb << /ShadingType 1 /ColorSpace /DeviceRGB /Domain [0 1 0 1] /Matrix [200 0 0 200 0 0] /Function 6 0 R >> >>";
        let shaded = draw("/Fb sh", resources, vec![(6, function)]);
        assert!(near(at(&shaded, 190.0, 10.0), [242, 12, 0], 14));
        assert!(near(at(&shaded, 10.0, 190.0), [12, 242, 0], 14));
        // A free-form triangle with red, green and blue corners; outside it the page stays white
        let data = [0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 255, 0, 0, 0, 255, 0, 0, 255];
        let dict = "/ShadingType 4 /ColorSpace /DeviceRGB /BitsPerCoordinate 8 /BitsPerComponent 8 /BitsPerFlag 8 /Decode [0 200 0 200 0 1 0 1 0 1]";
        let mesh = draw("/M sh", "/Shading << /M 6 0 R >>", vec![(6, stream(dict, &data))]);
        assert!(near(at(&mesh, 8.0, 8.0), RED, 25));
        assert!(near(at(&mesh, 190.0, 8.0), [0, 255, 0], 30));
        assert!(near(at(&mesh, 8.0, 190.0), BLUE, 30));
        assert_eq!(at(&mesh, 190.0, 190.0), WHITE);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-14] paints Coons patch meshes"
    #[test]
    fn f_pdf_14_paints_coons_patch_meshes() {
        // One flat-sided patch covering the page: corners red, green, blue, yellow
        let points =
            [0, 0, 0, 85, 0, 170, 0, 255, 85, 255, 170, 255, 255, 255, 255, 170, 255, 85, 255, 0, 170, 0, 85, 0];
        let colours = [255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0];
        let data: Vec<u8> = [&[0u8][..], &points, &colours].concat();
        let dict = "/ShadingType 6 /ColorSpace /DeviceRGB /BitsPerCoordinate 8 /BitsPerComponent 8 /BitsPerFlag 8 /Decode [0 200 0 200 0 1 0 1 0 1]";
        // The patch covers most of the page
        let b = draw("/M sh", "/Shading << /M 6 0 R >>", vec![(6, stream(dict, &data))]);
        assert!(near(at(&b, 6.0, 6.0), RED, 30));
        assert!(inked(&b, 250) > 30_000);
    }

    /// A shading pattern: red to blue across the page width.
    fn shading_pattern() -> Vec<u8> {
        text(&format!(
            "<< /Type /Pattern /PatternType 2 /Shading << /ShadingType 2 /ColorSpace /DeviceRGB /Coords [0 0 200 0] /Function {RAMP} >> >>"
        ))
    }

    /// A 20 × 20 tile with a red 10 × 10 square.
    fn tile(paint_type: u32) -> Vec<u8> {
        let dict = format!(
            "/Type /Pattern /PatternType 1 /PaintType {paint_type} /TilingType 1 /BBox [0 0 20 20] /XStep 20 /YStep 20 /Resources << >>"
        );
        // Uncoloured cells ignore this red
        stream(&dict, b"1 0 0 rg 0 0 10 10 re f")
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-14] tiles a coloured pattern and fills with a shading pattern"
    #[test]
    fn f_pdf_14_tiles_a_pattern_and_fills_with_a_shading_pattern() {
        // The cell repeats across the page
        let resources = "/Pattern << /Tile 6 0 R /Sp 7 0 R >>";
        let tiled =
            draw("/Pattern cs /Tile scn 0 0 200 200 re f", resources, vec![(6, tile(1)), (7, shading_pattern())]);
        assert!(near(at(&tiled, 5.0, 5.0), RED, 6));
        assert!(near(at(&tiled, 15.0, 5.0), WHITE, 6));
        assert!(near(at(&tiled, 45.0, 125.0), RED, 6));
        assert!(near(at(&tiled, 55.0, 125.0), WHITE, 6));
        // The shading pattern fills only the lower half rectangle
        let extra = vec![(6, text("<< >>")), (7, shading_pattern())];
        let sp = draw("/Pattern cs /Sp scn 0 0 200 100 re f", resources, extra);
        assert!(near(at(&sp, 3.0, 50.0), RED, 8));
        assert!(near(at(&sp, 197.0, 50.0), BLUE, 8));
        assert_eq!(at(&sp, 100.0, 150.0), WHITE);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-14] colours an uncoloured pattern with the colour given with the pattern"
    #[test]
    fn f_pdf_14_colours_an_uncoloured_pattern() {
        // PaintType 2: the cell's own colour is ignored; scn supplies green
        let resources = "/ColorSpace << /CS1 [/Pattern /DeviceRGB] >> /Pattern << /P1 6 0 R >>";
        let b = draw("/CS1 cs 0 1 0 /P1 scn 0 0 200 200 re f", resources, vec![(6, tile(2))]);
        assert!(near(at(&b, 5.0, 5.0), [0, 255, 0], 6));
    }

    // ---- F-PDF-15 transparency and optional content ----------------------------------------------------------

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-15] applies constant alpha and blend modes"
    #[test]
    fn f_pdf_15_applies_constant_alpha_and_blend_modes() {
        // 50 % red over white is pink; Multiply of yellow over cyan is green
        let resources = "/ExtGState << /Half << /ca 0.5 >> /Mul << /BM /Multiply >> >>";
        let half = draw("/Half gs 1 0 0 rg 0 0 200 200 re f", resources, vec![]);
        assert!(near(at(&half, 100.0, 100.0), [255, 128, 128], 2));
        let mul = draw("0 1 1 rg 0 0 200 200 re f /Mul gs 1 1 0 rg 0 0 200 200 re f", resources, vec![]);
        assert!(near(at(&mul, 100.0, 100.0), [0, 255, 0], 2));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-15] masks with a luminosity soft mask"
    #[test]
    fn f_pdf_15_masks_with_a_luminosity_soft_mask() {
        // The mask group is white on the left half only
        let group = stream(
            "/Type /XObject /Subtype /Form /BBox [0 0 200 200] /Group << /S /Transparency /CS /DeviceGray >>",
            b"1 g 0 0 100 200 re f",
        );
        let resources = "/ExtGState << /Mk << /SMask << /Type /Mask /S /Luminosity /G 6 0 R >> >> >>";
        let b = draw("/Mk gs 1 0 0 rg 0 0 200 200 re f", resources, vec![(6, group)]);
        // Red shows on the white half of the mask only
        assert!(near(at(&b, 50.0, 100.0), RED, 2));
        assert!(near(at(&b, 150.0, 100.0), WHITE, 2));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-15] hides content of optional-content groups that are off by default"
    #[test]
    fn f_pdf_15_hides_optional_content_that_is_off() {
        // Group 6 is in the catalog's /OFF list; the red square in its marked content is not drawn
        let catalog = "<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [6 0 R] /D << /OFF [6 0 R] >> >> >>";
        let extra = vec![(1, text(catalog)), (6, text("<< /Type /OCG /Name (Layer) >>"))];
        let b = draw(
            "/OC /MC0 BDC 1 0 0 rg 0 0 100 100 re f EMC 0 0 1 rg 100 100 50 50 re f",
            "/Properties << /MC0 6 0 R >>",
            extra,
        );
        // The hidden square is paper; the other one is painted
        assert_eq!(at(&b, 50.0, 50.0), WHITE);
        assert!(near(at(&b, 125.0, 125.0), BLUE, 1));
    }

    // ---- F-PDF-16 annotations ------------------------------------------------------------------------------

    fn annot(entries: &str) -> Vec<u8> {
        text(&format!("<< /Type /Annot {entries} >>"))
    }

    /// A 10 × 10 appearance filled with `colour`.
    fn appearance(colour: &str) -> Vec<u8> {
        let content = format!("{colour} rg 0 0 10 10 re f");
        stream("/Type /XObject /Subtype /Form /BBox [0 0 10 10]", content.as_bytes())
    }

    /// The page with annotations and nothing else.
    fn annotated(content: &str, extra: Vec<(u32, Vec<u8>)>, annots: &str) -> Bitmap {
        let bytes = page_with(content.as_bytes(), "", extra, &format!("/Annots [{annots}]"));
        page(open(bytes).as_ref(), 0, 1.0)
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-16] draws an appearance stream fitted into the annotation rectangle"
    #[test]
    fn f_pdf_16_fits_an_appearance_into_the_rectangle() {
        // A 10×10 red form stretched to the 100×100 /Rect
        let stamp = annot("/Subtype /Stamp /Rect [50 50 150 150] /AP << /N 7 0 R >>");
        let b = annotated("", vec![(6, stamp), (7, appearance("1 0 0"))], "6 0 R");
        assert!(near(at(&b, 100.0, 100.0), RED, 1));
        assert!(near(at(&b, 140.0, 140.0), RED, 1));
        assert_eq!(at(&b, 40.0, 40.0), WHITE);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-16] chooses the appearance state with /AS and skips hidden annotations and popups"
    #[test]
    fn f_pdf_16_chooses_the_state_and_skips_hidden_and_popups() {
        // A checkbox in its /On state
        let widget = annot("/Subtype /Widget /Rect [0 0 100 100] /AS /On /AP << /N << /On 7 0 R /Off 8 0 R >> >>");
        let extra = vec![(6, widget), (7, appearance("1 0 0")), (8, appearance("0 0 1"))];
        assert!(near(at(&annotated("", extra, "6 0 R"), 50.0, 50.0), RED, 1));
        // A hidden stamp (flag 2) and a popup draw nothing
        let hidden = annot("/Subtype /Stamp /F 2 /Rect [0 0 100 100] /AP << /N 7 0 R >>");
        let popup = annot("/Subtype /Popup /Rect [100 100 150 150] /AP << /N 7 0 R >>");
        let extra = vec![(6, hidden), (7, appearance("1 0 0")), (8, popup)];
        assert_eq!(inked(&annotated("", extra, "6 0 R 8 0 R"), 200), 0);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-16] draws a Highlight without an appearance from its quadrilaterals, multiplied onto the text"
    #[test]
    fn f_pdf_16_draws_a_highlight_from_its_quadrilaterals() {
        // Yellow multiplied over a black bar leaves black; over white leaves yellow
        let mark = annot("/Subtype /Highlight /Rect [20 95 160 115] /QuadPoints [20 115 160 115 20 95 160 95]");
        let b = annotated("0 g 20 100 60 10 re f", vec![(6, mark)], "6 0 R");
        assert!(near(at(&b, 50.0, 105.0), BLACK, 2));
        assert!(near(at(&b, 120.0, 105.0), [255, 255, 0], 2));
    }

    // ---- F-PDF-19 paper themes and tiles --------------------------------------------------------------------

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-19] draws dark and sepia paper with remapped colours"
    #[test]
    fn f_pdf_19_draws_dark_and_sepia_paper() {
        // Black fills become light on dark paper; the background takes the paper colour
        let mut h = open(page_with(b"0 g 50 50 100 100 re f", "", vec![], ""));
        let light = page(h.as_ref(), 0, 1.0);
        h.set_view(PdfView { paper: PaperTheme::Dark });
        let dark = page(h.as_ref(), 0, 1.0);
        h.set_view(PdfView { paper: PaperTheme::Sepia });
        let sepia = page(h.as_ref(), 0, 1.0);
        assert_eq!(at(&light, 5.0, 5.0), WHITE);
        assert_eq!(at(&dark, 5.0, 5.0), [0x1e, 0x1e, 0x1e]);
        // Dark paper inverts lightness: black ink becomes white
        assert!(near(at(&dark, 100.0, 100.0), WHITE, 2));
        assert_eq!(at(&sepia, 5.0, 5.0), [0xf4, 0xec, 0xd8]);
        assert!(near(at(&sepia, 100.0, 100.0), [0x5b, 0x46, 0x36], 2));
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-19] renders a tile that matches the same region of the whole page"
    #[test]
    fn f_pdf_19_a_tile_matches_the_same_region_of_the_page() {
        // The whole page at scale 2 is the reference for the tile
        let h = open(page_with(b"1 0 0 rg 60 60 40 40 re f 0 0 1 rg 100 100 40 40 re f", "", vec![], ""));
        let full = page(h.as_ref(), 0, 2.0);
        let tile = area(h.as_ref(), 0, 2.0, RectPt { x: 50.0, y: 50.0, w: 100.0, h: 100.0 });
        assert_eq!((tile.width, tile.height), (200, 200));
        // The tile starts at (50, 50) points, which is (100, 100) device pixels in the full render
        for y in 0..200 {
            let row = ((y + 100) * full.width as usize + 100) * 4;
            assert_eq!(tile.rgba[y * 800..(y + 1) * 800], full.rgba[row..row + 800], "row {y}");
        }
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-19] renders at several scales with the promised bitmap size"
    #[test]
    fn f_pdf_19_renders_at_several_scales() {
        // Width and height are the page size times the scale, rounded up
        let h = open(page_with(b"0 g 0 0 10 10 re f", "", vec![], ""));
        for (scale, side) in [(0.2, 40), (0.5, 100), (1.0, 200), (3.0, 600)] {
            let b = page(h.as_ref(), 0, scale);
            assert_eq!((b.width, b.height), (side, side));
        }
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PDF-19] stops a render when its signal is aborted"
    #[test]
    fn f_pdf_19_stops_a_cancelled_render() {
        // A token cancelled beforehand stops the render with the typed error, page or area
        let h = open(page_with(b"0 g 0 0 10 10 re f", "", vec![], ""));
        let cancel = CancelToken::default();
        cancel.cancel();
        let got = h.render(&PageRenderRequest { page: 0, scale: 1.0 }, &cancel);
        assert_eq!(got.err(), Some(EngineError::Cancelled));
        // A tile is cancelled the same way
        let area = RectPt { x: 0.0, y: 0.0, w: 10.0, h: 10.0 };
        let got = h.render_area(&AreaRenderRequest { page: 0, scale: 1.0, area }, &cancel);
        assert_eq!(got.err(), Some(EngineError::Cancelled));
    }

    // ---- F-PERF-07 / 09 image reductions and painting -------------------------------------------------------

    /// The reduction by its definition: every source coordinate clamped, per pixel.
    fn shrink_by_definition(img: &PdfImage, factor: u32) -> PdfImage {
        // The reduced size, and the destination
        let (w, h) = ((img.width / factor).max(1), (img.height / factor).max(1));
        let mut out = vec![0u8; (w * h * 4) as usize];
        // Each output pixel averages a factor × factor block, alpha-weighted
        // Rows then columns of the output
        for y in 0..h {
            for x in 0..w {
                let (mut sum, mut a, mut n) = ([0.0f64; 3], 0.0f64, 0.0f64);
                for j in 0..factor {
                    for i in 0..factor {
                        let sx = (img.width - 1).min(x * factor + i);
                        let sy = (img.height - 1).min(y * factor + j);
                        let o = ((sy * img.width + sx) * 4) as usize;
                        let wa = f64::from(img.rgba[o + 3]);
                        for k in 0..3 {
                            sum[k] += f64::from(img.rgba[o + k]) * wa;
                        }
                        a += wa;
                        n += 1.0;
                    }
                }
                // Colours weighted by alpha, alpha the plain average
                let o = ((y * w + x) * 4) as usize;
                if a > 0.0 {
                    for k in 0..3 {
                        out[o + k] = (sum[k] / a).round() as u8;
                    }
                }
                out[o + 3] = (a / n).round() as u8;
            }
        }
        PdfImage { width: w, height: h, stencil: img.stencil, rgba: out.into() }
    }

    /// v1.0's xorshift, so the random cases are the same ones.
    struct Rng(u32);

    impl Rng {
        fn new(seed: u32) -> Self {
            Self(seed.max(1))
        }

        /// The next number in 0..1.
        fn next(&mut self) -> f64 {
            // Three shifts over 32 bits
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            f64::from(self.0) / 4_294_967_296.0
        }

        fn below(&mut self, n: f64) -> u32 {
            (self.next() * n).floor() as u32
        }
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PERF-07] the reduction gives the bytes of the clamped per-pixel definition, for every factor and size (edges included)"
    #[test]
    fn f_perf_07_the_reduction_gives_the_bytes_of_its_definition() {
        // 300 random images; sizes below the factor take the clamped path
        let mut next = Rng::new(7);
        for round in 0..300 {
            let (w, h, factor) = (1 + next.below(40.0), 1 + next.below(40.0), 2 + next.below(8.0));
            let mut rgba = vec![0u8; (w * h * 4) as usize];
            for (i, v) in rgba.iter_mut().enumerate() {
                // An alpha byte draws a second number to decide whether it varies; both branches take one more
                if i % 4 == 3 {
                    next.next();
                }
                *v = next.below(256.0) as u8;
            }
            // A stencil every fifth round: its reduction keeps the flag
            let img = PdfImage { width: w, height: h, stencil: round % 5 == 0, rgba: rgba.into() };
            assert_eq!(shrink_image(&img, factor), shrink_by_definition(&img, factor), "{w}x{h} by {factor}");
        }
    }

    /// One image given by number, with or without a place to keep reductions.
    struct Source {
        image: PdfImage,
        keeps: bool,
        kept: RefCell<HashMap<u32, PdfImage>>,
        reductions: Cell<u32>,
    }

    impl Source {
        fn new(image: PdfImage, keeps: bool) -> Self {
            Self { image, keeps, kept: RefCell::default(), reductions: Cell::new(0) }
        }
    }

    impl ImageSource for Source {
        fn load(&self, _id: usize, _scale: JpegScale) -> Option<PdfImage> {
            Some(self.image.clone())
        }

        fn shrunk(&self, _id: usize, img: &PdfImage, factor: u32) -> PdfImage {
            if self.keeps
                && let Some(kept) = self.kept.borrow().get(&factor)
            {
                return kept.clone();
            }
            // Every reduction actually computed is counted
            self.reductions.set(self.reductions.get() + 1);
            // A source that keeps reductions answers from them next time
            let out = shrink_image(img, factor);
            self.kept.borrow_mut().insert(factor, out.clone());
            out
        }
    }

    /// A display-list image operation.
    fn image_op(data: ImageData, size: (u32, u32), matrix: Matrix, color: Rgb, interpolate: bool) -> DisplayOp {
        // A plain image with no clip, mask or blend
        let (width, height) = (f64::from(size.0), f64::from(size.1));
        let image = ImageRef { width, height, reducible: false, data };
        let kind = OpKind::Image { image, matrix, color, interpolate };
        DisplayOp { clip: None, alpha: 1.0, blend: BlendMode::Normal, mask: None, kind }
    }

    fn render(ops: Vec<DisplayOp>, scale: f64, area: Option<RectPt>, images: &dyn ImageSource) -> Bitmap {
        let page = PageDisplay { width: 200.0, height: 200.0, ops };
        let options = RasterOptions { scale, area, paper: PaperTheme::Light, cancel: None };
        draw_display(&page, &options, images).unwrap()
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PERF-07] a cache owned by the caller reduces an image once for any number of renders; without one every render reduces again"
    #[test]
    fn f_perf_07_the_callers_cache_reduces_an_image_once() {
        // 120 pixels drawn on 20 device pixels: a factor of 6, so it is reduced
        let img = PdfImage { width: 120, height: 90, stencil: false, rgba: vec![180; 120 * 90 * 4].into() };
        let ops =
            || vec![image_op(ImageData::Deferred(0), (120, 90), [20.0, 0.0, 0.0, 15.0, 10.0, 10.0], BLACK, false)];
        let cached = Source::new(img.clone(), true);
        let first = render(ops(), 1.0, None, &cached);
        assert_eq!(cached.reductions.get(), 1);
        // The same page and a tile again: nothing is reduced a second time
        render(ops(), 1.0, None, &cached);
        render(ops(), 1.0, Some(RectPt { x: 0.0, y: 0.0, w: 100.0, h: 100.0 }), &cached);
        assert_eq!(cached.reductions.get(), 1);
        // Without a cache every render reduces again, to the same bytes
        let bare = Source::new(img, false);
        let again = render(ops(), 1.0, None, &bare);
        render(ops(), 1.0, None, &bare);
        assert_eq!(bare.reductions.get(), 2);
        assert_eq!(again.rgba, first.rgba);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PERF-07] a scanned PDF renders the same bytes from one handle (page, thumbnail, four tiles, twice over) as from a fresh handle each time"
    #[test]
    fn f_perf_07_a_long_lived_handle_renders_the_bytes_of_fresh_ones() {
        // v1.0's two-page scan of 320 × 416 pixels
        let bytes = include_bytes!("data/scan-2.pdf").to_vec();
        let long = open(bytes.clone());
        // Page, thumbnails, four tiles of a zoomed page, another page, and a thumbnail again
        let tile =
            |k: u32| Some(RectPt { x: f64::from(k % 2) * 306.0, y: f64::from(k / 2) * 396.0, w: 306.0, h: 396.0 });
        let mut requests = vec![(0, 1.0, None), (0, 0.3, None), (0, 0.2, None)];
        requests.extend((0..4).map(|k| (0, 0.5, tile(k))));
        requests.extend([(1, 0.25, None), (0, 0.3, None)]);
        let draw = |h: &dyn PdfHandle, (p, scale, part): (u32, f64, Option<RectPt>)| match part {
            Some(part) => area(h, p, scale, part),
            None => page(h, p, scale),
        };
        // Twice over, so the second pass is served from what the first kept
        for pass in 0..2 {
            for &request in &requests {
                let want = draw(open(bytes.clone()).as_ref(), request);
                let got = draw(long.as_ref(), request);
                assert!(got.rgba == want.rgba, "pass {pass} page {} scale {}", request.0, request.1);
            }
        }
    }

    /// One sample of the reference paint: nearest, or bilinear between four neighbours.
    fn reference_sample(img: &PdfImage, x: f64, y: f64, smooth: bool) -> [f64; 4] {
        // Coordinates clamped to the picture
        let (w, h) = (i64::from(img.width), i64::from(img.height));
        let at = |x: i64, y: i64, k: usize| {
            let (x, y) = (x.clamp(0, w - 1), y.clamp(0, h - 1));
            f64::from(img.rgba[((y * w + x) * 4) as usize + k])
        };
        if !smooth {
            return std::array::from_fn(|k| at(x.floor() as i64, y.floor() as i64, k));
        }
        // Centres are at half-integers
        let (fx, fy) = (x - 0.5, y - 0.5);
        let (x0, y0) = (fx.floor() as i64, fy.floor() as i64);
        let (tx, ty) = (fx - fx.floor(), fy - fy.floor());
        // The two rows are mixed across, then down
        std::array::from_fn(|k| {
            let top = at(x0, y0, k) * (1.0 - tx) + at(x0 + 1, y0, k) * tx;
            let bottom = at(x0, y0 + 1, k) * (1.0 - tx) + at(x0 + 1, y0 + 1, k) * tx;
            top * (1.0 - ty) + bottom * ty
        })
    }

    /// The image operation's painting by a colour per pixel through the polygon fill.
    fn reference_paint(
        canvas: &mut Canvas,
        device: &Matrix,
        image: &PdfImage,
        matrix: &Matrix,
        color: Rgb,
        interpolate: bool,
        alpha: f64,
    ) {
        // Unit square → page → device, and the way back
        let full = multiply(matrix, device);
        let Some(inv) = invert_matrix(&full) else { return };
        let mut corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(x, y)| apply_matrix(&full, x, y));
        // Every quad with the same orientation: a positive shoelace area is reversed
        let area: f64 =
            (0..4).map(|i| corners[i].0 * corners[(i + 1) % 4].1 - corners[(i + 1) % 4].0 * corners[i].1).sum();
        if area > 0.0 {
            corners.reverse();
        }
        let quad = Polyline { pts: corners.iter().flat_map(|c| [c.0, c.1]).collect(), closed: true };
        // Reduced first when drawn much smaller than it is
        let sx = f64::from(image.width) / full[0].hypot(full[1]).max(1e-6);
        let sy = f64::from(image.height) / full[2].hypot(full[3]).max(1e-6);
        let factor = sx.min(sy).floor();
        let src = if factor >= 2.0 { shrink_by_definition(image, factor as u32) } else { image.clone() };
        let hex = format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2]);
        let stencil = image.stencil.then(|| parse_color(&hex, 1.0));
        let (sw, sh) = (f64::from(src.width), f64::from(src.height));
        let smooth = interpolate || sx.max(sy) > 0.5;
        let paint = move |x: f64, y: f64| {
            // Device pixel centre → unit square → image pixels, alpha scaled by the constant alpha
            let u = inv[0] * x + inv[2] * y + inv[4];
            let v = inv[1] * x + inv[3] * y + inv[5];
            let px = reference_sample(&src, u * sw, (1.0 - v) * sh, smooth);
            let a = (px[3] / 255.0) * alpha;
            match stencil {
                Some(c) => Rgba { a: a * c.a, ..c },
                None => Rgba { r: px[0], g: px[1], b: px[2], a },
            }
        };
        canvas.fill_polylines(&[quad], &paint, false);
    }

    fn white_canvas(side: usize) -> Canvas {
        Canvas::new(side, side, Some(parse_color("#ffffff", 1.0)))
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PERF-09] 400 random images (upright, flipped, rotated, sheared; stencils; interpolation; alpha; reduced and enlarged) equal the reference"
    #[test]
    fn f_perf_09_400_random_images_equal_the_reference() {
        // A comparison of two blank pages proves nothing: the cases that painted are counted
        let mut painted = 0;
        for n in 0..400u32 {
            let mut next = Rng::new(n * 7919 + 11);
            // An image of 1 to 60 pixels a side with mixed alpha (a stencil has coverage in alpha and no colour)
            let (w, h) = (1 + next.below(60.0), 1 + next.below(60.0));
            let stencil = n % 9 == 0;
            let mut rgba = vec![0u8; (w * h * 4) as usize];
            for p in rgba.as_chunks_mut::<4>().0 {
                for v in &mut p[..3] {
                    *v = if stencil { 0 } else { next.below(256.0) as u8 };
                }
                p[3] = match () {
                    () if n % 3 == 0 => 255,
                    () if next.next() < 0.15 => 0,
                    () => next.below(256.0) as u8,
                };
            }
            let img = PdfImage { width: w, height: h, stencil, rgba: rgba.into() };
            // Placement: scaled, half rotated or sheared, some mirrored, some tiny, some huge
            let base = if n % 4 == 0 { 4.0 } else { 20.0 };
            let range = if n % 5 == 0 { 8.0 } else { 150.0 };
            let sx = base + next.next() * range;
            let sy = base + next.next() * range;
            let angle = if n % 2 == 0 { 0.0 } else { next.next() * std::f64::consts::PI * 2.0 };
            let shear = if n % 7 == 0 { next.next() - 0.5 } else { 0.0 };
            let flip = if n % 6 == 0 { -1.0 } else { 1.0 };
            let (sin, cos) = angle.sin_cos();
            let e = 20.0 + next.next() * 90.0;
            let f = 20.0 + next.next() * 90.0;
            let matrix = [sx * cos * flip, sx * sin * flip, -sy * sin + shear * sx, sy * cos, e, f];
            let interpolate = n % 3 == 1;
            let alpha = if n % 4 == 3 { 0.4 + next.next() * 0.6 } else { 1.0 };
            let color = [next.below(256.0) as u8, next.below(256.0) as u8, next.below(256.0) as u8];
            let scale = if n % 5 == 0 { 0.5 } else { 1.0 };
            // The reference paints onto a white canvas; the engine renders a page holding the same op
            let data = ImageData::Ready(Arc::new(img.clone()));
            let mut op = image_op(data, (w, h), matrix, color, interpolate);
            op.alpha = alpha;
            let got = render(vec![op], scale, None, &Source::new(img.clone(), false));
            let mut want = white_canvas((200.0 * scale) as usize);
            let device = [scale, 0.0, 0.0, scale, 0.0, 0.0];
            reference_paint(&mut want, &device, &img, &matrix, color, interpolate, alpha);
            // Both must give the same bytes for every case
            painted += u32::from(got.rgba.iter().any(|&v| v != 255));
            assert!(got.rgba[..] == want.rgba[..], "case {n}: {w}x{h} stencil {stencil} matrix {matrix:?}");
        }
        // Almost every case puts ink on the page
        assert!(painted > 300, "{painted}");
    }

    // Ported: $SRC packages/engine-ts/test/pdf-render.test.ts "[F-PERF-09] an image under a rectangular clip paints the bytes of the reference clipped to the same box"
    #[test]
    fn f_perf_09_a_clipped_image_equals_the_clipped_reference() {
        // The clip is a pixel box for an axis-aligned rectangle: the reference sets the same box
        for n in 0..60u32 {
            let mut next = Rng::new(n * 104_729 + 501);
            let (w, h) = (2 + next.below(30.0), 2 + next.below(30.0));
            // A small picture with some clear pixels
            let rgba: Vec<u8> = (0..w * h * 4)
                .map(|i| match i % 4 {
                    3 if next.next() < 0.2 => 0,
                    3 => 255,
                    _ => next.below(256.0) as u8,
                })
                .collect();
            let img = PdfImage { width: w, height: h, stencil: false, rgba: rgba.into() };
            // An upright placement
            let [a, d, e, f] =
                [(100.0, 30.0), (100.0, 30.0), (40.0, 10.0), (40.0, 10.0)].map(|(r, b)| b + next.next() * r);
            let matrix = [a, 0.0, 0.0, d, e, f];
            let [x, y, cw, ch] =
                [(60.0, 20.0), (60.0, 20.0), (90.0, 20.0), (90.0, 20.0)].map(|(r, b)| b + next.next() * r);
            let mut path = PdfPath::default();
            path.move_to(x, y);
            path.line_to(x + cw, y);
            path.line_to(x + cw, y + ch);
            path.line_to(x, y + ch);
            path.close();
            let data = ImageData::Ready(Arc::new(img.clone()));
            let mut op = image_op(data, (w, h), matrix, BLACK, n % 2 == 0);
            op.clip = Some(Arc::new(Clip { path: Arc::new(path), even_odd: false, parent: None }));
            // The engine clips by the path, the reference by the rounded box
            let got = render(vec![op], 1.0, None, &Source::new(img.clone(), false));
            let mut want = white_canvas(200);
            let side = |v: f64| (v + 0.5).floor().clamp(0.0, 200.0);
            want.clip_box = Some(ClipBox { x0: side(x), y0: side(y), x1: side(x + cw), y1: side(y + ch) });
            reference_paint(&mut want, &[1.0, 0.0, 0.0, 1.0, 0.0, 0.0], &img, &matrix, BLACK, n % 2 == 0, 1.0);
            assert!(got.rgba[..] == want.rgba[..], "case {n}");
        }
    }

    // ---- F-PERF-24 JPEG decoded at reduced size --------------------------------------------------------------

    /// Renders page 0 and says how many picture bytes are then kept.
    fn scan(bytes: &[u8], reduced: bool, scale: f64) -> (Bitmap, u64) {
        // A budget large enough to keep whatever is decoded
        let (deps, pictures) = deps(256 * MIB, reduced);
        let h = open_pdf_with(bytes.to_vec().into(), None, &desktop(), deps).unwrap();
        let bitmap = page(h.as_ref(), 0, scale);
        let kept = pictures.lock().unwrap().bytes();
        (bitmap, kept)
    }

    // Ported: $SRC packages/engine-ts/test/jpeg-reduced.test.ts "[F-PERF-24] a scanned PDF page drawn small differs from the full decode within the tolerance"
    #[test]
    fn f_perf_24_a_scan_drawn_small_stays_within_tolerance() {
        // A 1800 × 2400 JPEG over a 612 × 792 pt page
        let bytes = include_bytes!("data/scan-large.pdf");
        for scale in [0.36, 0.27, 0.18, 1.0, 0.67, 0.5, 0.3] {
            let ((a, kept_on), (b, kept_off)) = (scan(bytes, true, scale), scan(bytes, false, scale));
            assert_eq!((a.width, a.height), (b.width, b.height));
            // Colour channels: the largest and the mean difference
            let pairs = a.rgba.as_chunks::<4>().0.iter().zip(b.rgba.as_chunks::<4>().0.iter());
            let diffs: Vec<u8> = pairs.flat_map(|(a, b)| (0..3).map(move |k| a[k].abs_diff(b[k]))).collect();
            let mean = diffs.iter().map(|&d| f64::from(d)).sum::<f64>() / diffs.len() as f64;
            assert!(diffs.iter().all(|&d| d <= 8), "scale {scale}: largest channel difference");
            assert!(mean <= 1.0, "scale {scale}: mean channel difference {mean}");
            // Reduced where the choice says so, identical where it does not
            if scale >= 0.5 || scale == 0.3 {
                assert!(a.rgba == b.rgba, "scale {scale}: no reduction, identical output");
            } else {
                assert!(kept_on < kept_off, "scale {scale}: less is kept ({kept_on} against {kept_off})");
            }
        }
    }

    // Ported: $SRC packages/engine-ts/test/jpeg-reduced.test.ts "[F-PERF-24] a JPEG that carries a soft mask is not reduced: the output is byte-identical with the option on and off"
    #[test]
    fn f_perf_24_a_masked_jpeg_is_not_reduced() {
        // 1000 pixels into 200 points: unmasked it would be decoded at a quarter
        let bytes = include_bytes!("data/scan-masked.pdf");
        let ((a, kept_on), (b, kept_off)) = (scan(bytes, true, 1.0), scan(bytes, false, 1.0));
        assert!(a.rgba == b.rgba);
        // And it stayed in full in the cache
        assert_eq!(kept_on, kept_off);
        assert!(kept_on >= 4_000_000, "{kept_on}");
    }

    // Ported: $SRC packages/engine-ts/test/picture-cache.test.ts "[F-PERF-11] a scanned PDF renders every page at every scale with the bytes of an unlimited budget under a 1 MiB budget, and the engine stays within it"
    #[test]
    fn f_perf_11_a_small_picture_budget_gives_the_same_bytes() {
        // Four scan pages of 320 × 416 pixels (520 KB decoded each)
        let bytes: Arc<[u8]> = include_bytes!("data/scan-4.pdf").to_vec().into();
        let open = |budget| {
            let (deps, pictures) = deps(budget, true);
            (open_pdf_with(bytes.clone(), None, &desktop(), deps).unwrap(), pictures)
        };
        let ((tight, tight_cache), (roomy, roomy_cache)) = (open(MIB), open(1024 * MIB));
        // Every page at three scales (two reduce the picture, one draws it as it is)
        for scale in [0.25, 1.0, 0.5] {
            for p in 0..4 {
                let (a, b) = (page(tight.as_ref(), p, scale), page(roomy.as_ref(), p, scale));
                assert!(a.rgba == b.rgba, "page {p} at {scale}");
                assert!(tight_cache.lock().unwrap().bytes() <= MIB);
            }
        }
        // A tile reduces the same image again: the pixels do not depend on where it came from
        let part = RectPt { x: 0.0, y: 0.0, w: 306.0, h: 396.0 };
        assert!(area(tight.as_ref(), 2, 0.5, part).rgba == area(roomy.as_ref(), 2, 0.5, part).rgba);
        assert!(roomy_cache.lock().unwrap().bytes() > tight_cache.lock().unwrap().bytes());
    }

    // ---- F-PDF-06 and F-PDF-20 -------------------------------------------------------------------------------

    // Ported: $SRC packages/engine-ts/test/pdf-syntax.test.ts "[F-PDF-06] puts the bottom-left corner where the rotation sends it"
    #[test]
    fn f_pdf_06_puts_the_bottom_left_corner_where_the_rotation_sends_it() {
        // A blue square at the bottom left of a 200 × 100 page, probed in the four corners
        for (rotate, corners) in [(0, "0010"), (90, "1000"), (180, "0100"), (270, "0001")] {
            let page_dict =
                format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Rotate {rotate} /Contents 4 0 R >>");
            let bytes = pdf(&[
                (1, text("<< /Type /Catalog /Pages 2 0 R >>")),
                (2, text("<< /Type /Pages /Kids [3 0 R] /Count 1 >>")),
                (3, text(&page_dict)),
                (4, stream("", b"0 0 1 rg 0 0 40 40 re f")),
            ]);
            let b = page(open(bytes).as_ref(), 0, 1.0);
            let (w, h) = (b.width as usize, b.height as usize);
            // Top left, top right, bottom left, bottom right
            // A blue corner has no red
            let got: String = [(5, 5), (w - 5, 5), (5, h - 5), (w - 5, h - 5)]
                .iter()
                .map(|&(x, y)| if b.rgba[(y * w + x) * 4] == 0 { '1' } else { '0' })
                .collect();
            assert_eq!(got, corners, "rotate {rotate}");
        }
    }

    // Ported: $SRC packages/engine-ts/test/pdf-hostile.test.ts "[F-PDF-20] refuses a decompression bomb in a page's content stream and keeps the document open"
    #[test]
    fn f_pdf_20_refuses_a_decompression_bomb_and_keeps_the_document_open() {
        // 2 MiB of spaces against a 1 MiB stream cap, as stored (uncompressed) deflate blocks
        let spaces = vec![b' '; 2 * 1024 * 1024];
        let mut packed = vec![0x78, 0x01];
        // Each stored block: final flag, length, its complement, the bytes
        for (i, block) in spaces.chunks(0xffff).enumerate() {
            let last = u8::from((i + 1) * 0xffff >= spaces.len());
            let len = u16::try_from(block.len()).unwrap();
            packed.push(last);
            packed.extend(len.to_le_bytes());
            packed.extend((!len).to_le_bytes());
            packed.extend_from_slice(block);
        }
        let bytes = pdf(&[
            (1, text("<< /Type /Catalog /Pages 2 0 R >>")),
            (2, text("<< /Type /Pages /Kids [3 0 R] /Count 1 >>")),
            (3, text("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Contents 4 0 R >>")),
            (4, stream("/Filter /FlateDecode", &packed)),
        ]);
        // The stream cap follows the part limit
        let limits = OpenLimits { max_part_bytes: MIB, ..desktop() };
        let h = open_pdf(bytes.into(), None, &limits).unwrap();
        assert_eq!(page(h.as_ref(), 0, 1.0).width, 100);
        assert_eq!(warned(h.as_ref(), WarningCode::PartMissing), 1);
    }

    // Ported: $SRC packages/engine-ts/test/pdf-hostile.test.ts "[F-PDF-20] checks image dimensions before allocating (a 10^6 × 10^6 image is skipped)"
    #[test]
    fn f_pdf_20_skips_a_million_by_million_image() {
        // The pixel cap is checked from /Width × /Height before any buffer exists
        let dict = "/Width 1000000 /Height 1000000 /BitsPerComponent 8 /ColorSpace /DeviceRGB";
        let h = open(page_with(PLACE.as_bytes(), IM, vec![(6, image(dict, &[0; 10]))], ""));
        assert_eq!(inked(&page(h.as_ref(), 0, 1.0), 200), 0);
        assert_eq!(warned(h.as_ref(), WarningCode::ImageSkipped), 1);
    }

    #[test]
    fn f_pdf_20_the_operator_limit_stops_a_page_of_a_million_operators() {
        // A red square, a million no-op operators, then a blue square the budget does not reach
        let content = format!("1 0 0 rg 0 0 50 50 re f {}0 0 1 rg 100 100 50 50 re f", "n ".repeat(1_000_000));
        let h = open_limited(page_with(content.as_bytes(), "", vec![], ""), |l| l.max_operators = 1_000_000);
        let b = page(h.as_ref(), 0, 1.0);
        assert_eq!(at(&b, 25.0, 25.0), RED);
        assert_eq!(at(&b, 125.0, 125.0), WHITE);
        assert_eq!(warned(h.as_ref(), WarningCode::ObjectNotDrawn), 1);
    }

    #[test]
    fn f_pdf_20_the_operator_limit_is_exact() {
        // rg, re and f are three operators: allowed at three, stopped before the fill at two
        for (most, colour, warnings) in [(3, RED, 0), (2, WHITE, 1)] {
            let bytes = page_with(b"1 0 0 rg 0 0 50 50 re f", "", vec![], "");
            let h = open_limited(bytes, |l| l.max_operators = most);
            assert_eq!(at(&page(h.as_ref(), 0, 1.0), 25.0, 25.0), colour, "{most}");
            assert_eq!(warned(h.as_ref(), WarningCode::ObjectNotDrawn), warnings, "{most}");
        }
    }

    #[test]
    fn f_pdf_20_a_form_that_draws_itself_ends_at_the_depth_limit() {
        // Each level draws a red square and itself again; at the limit the whole page stops, as in v1.0
        let form = stream(
            "/Type /XObject /Subtype /Form /BBox [0 0 100 100] /Resources << /XObject << /Fm 6 0 R >> >>",
            b"1 0 0 rg 0 0 50 50 re f /Fm Do",
        );
        let content = b"/Fm Do 0 0 1 rg 100 100 50 50 re f";
        // The blue square comes after the form in the content
        let h = open(page_with(content, "/XObject << /Fm 6 0 R >>", vec![(6, form)], ""));
        let b = page(h.as_ref(), 0, 1.0);
        assert_eq!(at(&b, 25.0, 25.0), RED);
        assert_eq!(at(&b, 125.0, 125.0), WHITE);
        assert_eq!(warned(h.as_ref(), WarningCode::ObjectNotDrawn), 1);
    }

    #[test]
    fn f_pdf_20_patterns_and_soft_masks_that_use_themselves_end() {
        // A tiling pattern whose cell selects the pattern, and a soft mask whose group sets the same mask
        let cell = stream(
            "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 10 10] /XStep 10 /YStep 10 /Resources << /Pattern << /P 6 0 R >> >>",
            b"/Pattern cs /P scn 0 0 10 10 re f",
        );
        // The fill after the looping pattern is still painted
        let looped = draw(
            "/Pattern cs /P scn 0 0 100 100 re f 1 0 0 rg 150 150 20 20 re f",
            "/Pattern << /P 6 0 R >>",
            vec![(6, cell)],
        );
        assert_eq!(at(&looped, 160.0, 160.0), RED);
        // The mask group asks for the mask it is part of
        let state = "<< /SMask << /Type /Mask /S /Luminosity /G 6 0 R >> >>";
        let group = stream(
            &format!(
                "/Type /XObject /Subtype /Form /BBox [0 0 200 200] /Group << /S /Transparency >> /Resources << /ExtGState << /Mk {state} >> >>"
            ),
            b"/Mk gs 1 g 0 0 200 200 re f",
        );
        let resources = format!("/ExtGState << /Mk {state} >>");
        let b = draw("/Mk gs 1 0 0 rg 0 0 200 200 re f", &resources, vec![(6, group)]);
        assert_eq!((b.width, b.height), (200, 200));
    }

    /// A Type 3 font /T (6) whose glyph "a" runs `procedure` (7), drawn once in blue at size 100.
    fn type_3(procedure: &str) -> Box<dyn PdfHandle> {
        // The font names itself in its resources, so a procedure can show its own glyph
        let font = "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 500 500] /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /sq 7 0 R >> /Encoding << /Differences [97 /sq] >> /FirstChar 97 /LastChar 97 /Widths [600] /Resources << /Font << /T 6 0 R >> >> >>";
        let extra = vec![(6, text(font)), (7, stream("", procedure.as_bytes()))];
        let content = "0 0 1 rg BT /T 100 Tf 20 100 Td (a) Tj ET 20 20 30 30 re f";
        open(page_with(content.as_bytes(), "/Font << /T 6 0 R >>", extra, ""))
    }

    #[test]
    fn f_pdf_11_a_type_3_glyph_takes_the_fill_colour() {
        // d1: the procedure is a stencil painted blue
        let h = type_3("600 0 0 0 500 500 d1 0 0 500 500 re f");
        assert_eq!(at(&page(h.as_ref(), 0, 1.0), 45.0, 125.0), BLUE);
    }

    #[test]
    fn f_pdf_11_a_type_3_glyph_that_shows_itself_nests_five_levels() {
        // Each level draws a red bar and shows the glyph again 15 points to the right
        let h = type_3("600 0 d0 1 0 0 rg 0 0 100 500 re f BT /T 1000 Tf 150 0 Td (a) Tj ET");
        let b = page(h.as_ref(), 0, 1.0);
        let bars: Vec<Rgb> = (0..6).map(|k| at(&b, 25.0 + 15.0 * f64::from(k), 125.0)).collect();
        assert_eq!(bars, [RED, RED, RED, RED, RED, WHITE]);
        // The page goes on after the glyph, without a warning, as in v1.0
        assert_eq!(at(&b, 35.0, 35.0), BLUE);
        assert_eq!(h.warnings(), Vec::new());
    }

    #[test]
    fn f_pdf_20_an_image_at_the_pixel_limit_is_drawn_and_one_over_it_is_skipped() {
        // Four pixels are allowed: 4 × 1 is drawn, 5 × 1 is not
        for (width, skipped) in [(4, 0), (5, 1)] {
            let dict = format!("/Width {width} /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray");
            let bytes = page_with(PLACE.as_bytes(), IM, vec![(6, image(&dict, &[0; 5]))], "");
            let h = open_limited(bytes, |l| l.max_image_pixels = 4);
            // A skipped image leaves the page blank
            let drawn = inked(&page(h.as_ref(), 0, 1.0), 200);
            assert_eq!(drawn == 0, skipped == 1, "{width}: {drawn}");
            assert_eq!(warned(h.as_ref(), WarningCode::ImageSkipped), skipped, "{width}");
        }
    }

    // ---- display operations the vector and design formats use --------------------------------------------------

    /// A filled rectangle of a display list.
    fn rect(x: f64, y: f64, w: f64, h: f64) -> PdfPath {
        // Four corners in order, then closed
        let mut path = PdfPath::default();
        path.move_to(x, y);
        path.line_to(x + w, y);
        path.line_to(x + w, y + h);
        path.line_to(x, y + h);
        // Closed, so it fills as a rectangle
        path.close();
        path
    }

    fn op(kind: OpKind, alpha: f64, blend: BlendMode) -> DisplayOp {
        // No clip and no mask
        DisplayOp { clip: None, alpha, blend, mask: None, kind }
    }

    fn filled(path: PdfPath, color: Rgb, blend: BlendMode) -> DisplayOp {
        let kind = OpKind::Fill { path: Arc::new(path), even_odd: false, paint: Paint::Rgb(color) };
        op(kind, 1.0, blend)
    }

    /// Two overlapping rectangles, red and blue.
    fn content() -> [DisplayOp; 2] {
        let red = filled(rect(40.3, 50.6, 90.0, 70.0), [200, 30, 30], BlendMode::Normal);
        [red, filled(rect(90.0, 90.0, 70.0, 60.0), [30, 30, 200], BlendMode::Normal)]
    }

    /// The FNV-1a hash of the bitmap of `top` over a green and yellow page at scale 1.3.
    fn hashed(top: DisplayOp) -> u32 {
        // The same backdrop for every case, so blends and background blurs have something under them
        let back = [
            filled(rect(10.0, 10.0, 100.0, 180.0), [0, 160, 0], BlendMode::Normal),
            filled(rect(110.0, 10.0, 80.0, 180.0), [230, 230, 40], BlendMode::Normal),
        ];
        let none = Source::new(PdfImage { width: 1, height: 1, stencil: false, rgba: vec![0; 4].into() }, false);
        let b = render(back.into_iter().chain([top]).collect(), 1.3, None, &none);
        // One number for the whole bitmap
        b.rgba.iter().fold(0x811c_9dc5_u32, |h, &v| (h ^ u32::from(v)).wrapping_mul(0x0100_0193))
    }

    #[test]
    fn f_pdf_15_group_filters_paint_the_bytes_of_v1() {
        // Hashes from v1.0's renderDisplay on the same display lists
        // Both shadow signs, a sigma of zero and a knockout are among them
        let colour: Rgb = [10, 0, 80];
        let shadow = |dx, sigma, opacity, blend, spread, knockout| GroupFilter::Shadow {
            dx,
            dy: 6.0,
            sigma,
            color: colour,
            opacity,
            blend,
            spread,
            knockout,
        };
        // Glows from the edge and from the centre
        let glow = |blend, center| GroupFilter::InnerGlow { sigma: 4.0, color: WHITE, opacity: 0.9, blend, center };
        // The inner shadow moves and grows the outside
        let inner = GroupFilter::InnerShadow {
            dx: 6.0,
            dy: 4.0,
            sigma: 3.0,
            spread: 2.0,
            color: colour,
            opacity: 0.8,
            blend: BlendMode::Normal,
        };
        let behind = Arc::new(rect(60.0, 30.0, 100.0, 90.0));
        // Each filter alone on a group of two rectangles, with the empty list first
        let cases = [
            (vec![], 0xc022_44cc),
            (vec![GroupFilter::Blur { sigma: 4.0 }], 0xe51c_f0ca),
            (vec![shadow(8.0, 3.0, 0.7, BlendMode::Normal, 4.0, false)], 0x6593_3ddb),
            (vec![shadow(-8.0, 0.0, 1.0, BlendMode::Multiply, -3.0, true)], 0xc0ae_a0b0),
            (vec![inner], 0xd4de_8354),
            (vec![GroupFilter::BackdropBlur { sigma: 5.0, shape: behind, even_odd: false }], 0x003e_ac2b),
            (vec![glow(BlendMode::Screen, false)], 0xc2f3_9a38),
            (vec![glow(BlendMode::Normal, true)], 0x6620_53dd),
            (vec![GroupFilter::Feather { sigma: 5.0 }], 0xc681_fed1),
        ];
        // The group is composited at 0.8
        for (filters, want) in cases {
            let what = format!("{filters:?}");
            let group = OpKind::Group { ops: content().into(), filters, bounds: None };
            assert_eq!(hashed(op(group, 0.8, BlendMode::Normal)), want, "{what}");
        }
    }

    #[test]
    fn f_pdf_15_boolean_operations_paint_the_bytes_of_v1() {
        // Purple content shown through the combined coverage of the two rectangles
        let cases = [
            (BooleanOp::Union, 0x5398_7243),
            (BooleanOp::Subtract, 0xaff3_2f13),
            (BooleanOp::Intersect, 0xb690_683a),
            (BooleanOp::Exclude, 0xd0a4_3f3e),
        ];
        for (how, want) in cases {
            // Each rectangle is one operand
            let operands = content().into_iter().map(|o| vec![o]).collect();
            let purple = filled(rect(0.0, 0.0, 200.0, 200.0), [120, 0, 120], BlendMode::Normal);
            let kind = OpKind::Boolean { op: how, operands, content: vec![purple], bounds: None };
            assert_eq!(hashed(op(kind, 1.0, BlendMode::Normal)), want, "{how:?}");
        }
    }

    #[test]
    fn f_pdf_15_every_blend_mode_paints_the_bytes_of_v1() {
        // One blue-gray square across both halves of the backdrop
        use BlendMode as B;
        // The eleven modes that are not source over
        let cases = [
            (B::Multiply, 0x9e0d_ba45),
            (B::Screen, 0xea36_94a5),
            (B::Overlay, 0x122b_3615),
            (B::Darken, 0xed3e_a1b5),
            (B::Lighten, 0x59c2_6e45),
            (B::ColorDodge, 0xb859_19a5),
            (B::ColorBurn, 0xad90_6245),
            (B::HardLight, 0x6184_c9b5),
            (B::SoftLight, 0x6e3b_4485),
            (B::Difference, 0x9dd8_ad55),
            (B::Exclusion, 0xc588_a745),
        ];
        // Each mode gives its own bytes
        for (mode, want) in cases {
            // The whole page has one colour
            assert_eq!(hashed(filled(rect(50.0, 40.0, 120.0, 120.0), [90, 170, 210], mode)), want, "{mode:?}");
        }
    }

    // ---- error values and empty input ------------------------------------------------------------------------

    #[test]
    fn f_pdf_19_bad_page_and_oversized_bitmap_are_typed_errors() {
        // A page past the end is a validation error, a bitmap over the canvas cap is refused before allocating
        let h = open(page_with(b"", "", vec![], ""));
        let cancel = CancelToken::default();
        let got = h.render(&PageRenderRequest { page: 1, scale: 1.0 }, &cancel);
        assert_eq!(got.err(), Some(EngineError::Validation { field: "page".into() }));
        let got = h.render(&PageRenderRequest { page: 0, scale: 1000.0 }, &cancel);
        assert_eq!(got.err(), Some(EngineError::OutOfMemory));
        // A scale of zero still gives one pixel
        let b = page(h.as_ref(), 0, 0.0);
        assert_eq!((b.width, b.height), (1, 1));
    }

    #[test]
    fn f_pdf_07_empty_and_damaged_content_give_a_blank_page() {
        // No content, unfinished operands and unknown operators draw nothing
        for content in [&b""[..], b"1 0 0 rg 0 0", b"<< [ ( foo", b"BI /W 2 ID", b"zz zz Q Q Q /Nothing Do /Nothing sh"]
        {
            let b = page(open(page_with(content, "", vec![], "")).as_ref(), 0, 1.0);
            assert_eq!(inked(&b, 255), 0, "{content:?}");
        }
    }

    #[test]
    fn f_pdf_07_a_clip_follows_its_own_fill_rule() {
        // Two same-direction squares as a clip: W keeps the inner one, W* leaves it as a hole
        for (op, inner) in [("W", RED), ("W*", WHITE)] {
            let content = format!("20 20 160 160 re 60 60 80 80 re {op} n 1 0 0 rg 0 0 200 200 re f");
            let b = draw(&content, "", vec![]);
            assert_eq!(at(&b, 100.0, 100.0), inner, "{op}");
            assert_eq!(at(&b, 30.0, 30.0), RED, "{op}");
        }
    }

    #[test]
    fn f_pdf_07_dashes_restart_on_each_part_of_a_path() {
        // Two lines of one stroke each start with a dash
        let b = draw("8 w [20 20] 0 d 20 100 m 50 100 l 20 50 m 50 50 l S", "", vec![]);
        for y in [100.0, 50.0] {
            assert!(near(at(&b, 30.0, y), BLACK, 30), "{y}");
            assert!(near(at(&b, 45.0, y), WHITE, 30), "{y}");
        }
    }

    // ---- limits and cancel -----------------------------------------------------------------------------------

    #[test]
    fn f_pdf_20_at_most_4096_saved_states() {
        // Red is saved last; one more save fits at 4095 and is ignored at 4096, so Q gives blue or red
        for (before, colour) in [(4095, BLUE), (4096, RED)] {
            let content = format!("1 0 0 rg {}0 0 1 rg q 0 1 0 rg Q 0 0 50 50 re f", "q ".repeat(before));
            assert_eq!(at(&draw(&content, "", vec![]), 25.0, 25.0), colour, "{before}");
        }
    }

    #[test]
    fn f_pdf_20_the_display_list_stops_at_a_million_and_a_half_operations() {
        // Each B outside the page records a fill and a stroke; the red square is the last operation or one too many
        for (pairs, colour, warnings) in [(749_999, RED, 0), (750_000, WHITE, 1)] {
            let content = format!("{}1 0 0 rg 0 0 50 50 re f", "-9 -9 1 1 re B ".repeat(pairs));
            let h = open(page_with(content.as_bytes(), "", vec![], ""));
            assert_eq!(at(&page(h.as_ref(), 0, 1.0), 25.0, 25.0), colour, "{pairs}");
            assert_eq!(warned(h.as_ref(), WarningCode::ObjectNotDrawn), warnings, "{pairs}");
        }
    }

    #[test]
    fn f_pdf_20_a_mesh_keeps_300_000_triangles() {
        // Points without area first, then one triangle over the lower left half of the page
        let dict = "/ShadingType 4 /ColorSpace /DeviceGray /BitsPerCoordinate 8 /BitsPerComponent 8 /BitsPerFlag 8 /Decode [0 200 0 200 0 1]";
        for (before, colour) in [(299_999, BLACK), (300_000, WHITE)] {
            let mut data = vec![0; before * 12];
            data.extend([0, 0, 0, 0, 0, 255, 0, 0, 0, 0, 255, 0]);
            // Flag, x, y and gray per corner
            let b = draw("/S sh", "/Shading << /S 6 0 R >>", vec![(6, stream(dict, &data))]);
            assert_eq!(at(&b, 50.0, 50.0), colour, "{before}");
        }
    }

    /// A stitching function of `parts` over equal subdomains.
    fn stitched(parts: &[String]) -> String {
        // Equal parts, each with its own input range
        let bounds: String = (1..parts.len()).map(|i| format!("{} ", i as f64 / parts.len() as f64)).collect();
        let encode = "0 1 ".repeat(parts.len());
        format!(
            "<< /FunctionType 3 /Domain [0 1] /Functions [{}] /Bounds [{bounds}] /Encode [{encode}] >>",
            parts.concat()
        )
    }

    #[test]
    fn f_pdf_20_a_function_has_a_limited_number_of_parts() {
        let red = |n: usize| vec!["<< /FunctionType 2 /Domain [0 1] /C0 [1 0 0] /C1 [1 0 0] /N 1 >> ".to_owned(); n];
        // 99 functions of 99 parts and one of `last`: with 98 they are 10 000 functions in all
        let tree = |last: usize| {
            let mut parts = vec![stitched(&red(99)); 99];
            parts.push(stitched(&red(last)));
            stitched(&parts)
        };
        // One function takes 256 parts, the whole tree 10 000 (the second limit is not in v1.0)
        for (function, colour) in
            [(stitched(&red(256)), RED), (stitched(&red(257)), WHITE), (tree(98), RED), (tree(99), WHITE)]
        {
            let shading = "<< /ShadingType 2 /ColorSpace /DeviceRGB /Coords [0 0 200 0] /Function 7 0 R >>";
            let b = draw("/S sh", "/Shading << /S 6 0 R >>", vec![(6, text(shading)), (7, text(&function))]);
            assert_eq!(at(&b, 100.0, 100.0), colour, "{} bytes", function.len());
        }
    }

    #[test]
    fn f_pdf_20_a_page_decodes_a_limited_number_of_bytes() {
        // Each of the two forms takes 23 bytes: 46 are enough, 45 lose the second one; the page content counts apart
        let form = |content: &[u8]| {
            let packed: Vec<u8> = content.iter().flat_map(|b| format!("{b:02x}").into_bytes()).collect();
            stream("/Type /XObject /Subtype /Form /BBox [0 0 200 200] /Filter /ASCIIHexDecode", &packed)
        };
        let extra = || vec![(6, form(b"1 0 0 rg 0 0 9 9 re f  ")), (7, form(b"0 0 1 rg 50 0 9 9 re f "))];
        for (most, second, warnings) in [(46, BLUE, 0), (45, WHITE, 1)] {
            let bytes = page_with(b"/A Do /B Do   ", "/XObject << /A 6 0 R /B 7 0 R >>", extra(), "");
            let h = open_limited(bytes, |l| l.max_page_bytes = most);
            let b = page(h.as_ref(), 0, 1.0);
            // The first form is drawn either way
            assert_eq!((at(&b, 5.0, 5.0), at(&b, 55.0, 5.0)), (RED, second), "{most}");
            assert_eq!(warned(h.as_ref(), WarningCode::ObjectNotDrawn), warnings, "{most}");
        }
    }

    #[test]
    fn f_pdf_15_groups_nest_eight_deep_and_deeper_ones_do_not_fade() {
        let square = || vec![filled(rect(0.0, 0.0, 200.0, 200.0), BLACK, BlendMode::Normal)];
        let none = Source::new(PdfImage { width: 1, height: 1, stencil: false, rgba: vec![0; 4].into() }, false);
        // Each group lets nine tenths through; from the ninth on the members are drawn as they are
        let seen = [1, 7, 8, 9, 12].map(|depth| {
            let nested = (0..depth).fold(square(), |ops, _| {
                vec![op(OpKind::Group { ops, filters: Vec::new(), bounds: None }, 0.9, BlendMode::Normal)]
            });
            at(&render(nested, 0.1, None, &none), 10.0, 10.0)[0]
        });
        // The gray of the black square through all groups
        assert_eq!(seen, [25, 133, 145, 145, 145]);
    }

    #[test]
    fn f_pdf_20_a_stroke_is_cut_into_at_most_200_000_dashes() {
        // Gaps and dashes of 0.0005 points, a gap first: the cuts end 100 points into the line, in a gap
        let b = draw("20 w [0.0005 0.0005] 0.0005 d 0 100 m 200 100 l S", "", vec![]);
        assert_ne!(at(&b, 95.0, 100.0), WHITE);
        assert_eq!(at(&b, 105.0, 100.0), WHITE);
    }

    #[test]
    fn f_pdf_20_each_part_of_a_stroke_has_its_own_dashes() {
        // Lines of 200 points cut every 0.0005 points use up their 200,000 dashes half way, as in v1.0
        let content = |lines: usize| {
            let long = "0 100 m 200 100 l ".repeat(lines);
            format!("20 w [0.0005 0.0005] 0.0005 d {long}0 50 m 80 50 l S")
        };
        // Nine and a short one (160,000) fit in the 2,000,000 of the whole stroke
        let seen = [9, 10].map(|lines| {
            let b = draw(&content(lines), "", vec![]);
            assert_ne!(at(&b, 95.0, 100.0), WHITE, "{lines}");
            at(&b, 40.0, 50.0) != WHITE
        });
        // After ten there is nothing left for the short one
        assert_eq!(seen, [true, false]);
    }

    /// Cancels its token when the first picture is asked for.
    struct CancelsOnLoad(CancelToken, Cell<u32>);

    impl ImageSource for CancelsOnLoad {
        fn load(&self, _id: usize, _scale: JpegScale) -> Option<PdfImage> {
            // Counted, so the test sees how far the render went on
            self.0.cancel();
            self.1.set(self.1.get() + 1);
            Some(PdfImage { width: 1, height: 1, stencil: false, rgba: vec![9; 4].into() })
        }
    }

    #[test]
    fn f_pdf_19_a_render_stops_when_it_is_cancelled_half_way() {
        // Many pictures; the first one cancels, and the token is looked at every 100 operations as in v1.0
        let one = |id| image_op(ImageData::Deferred(id), (1, 1), [20.0, 0.0, 0.0, 20.0, 0.0, 0.0], BLACK, false);
        let list = PageDisplay { width: 200.0, height: 200.0, ops: (0..5_000).map(one).collect() };
        let images = CancelsOnLoad(CancelToken::default(), Cell::new(0));
        let options = RasterOptions { scale: 1.0, area: None, paper: PaperTheme::Light, cancel: Some(&images.0) };
        let got = draw_display(&list, &options, &images);
        assert_eq!(got.err(), Some(RenderError::Cancelled));
        // The error, and how many pictures were loaded before it
        assert_eq!(images.1.get(), 99);
    }

    // ---- entries and edges of the operators ------------------------------------------------------------------

    /// Font /V (6): one glyph, code 1, a 500 × 700 square from x = 100, shown downwards. Its own vertical metrics hang
    /// it from (300, 800) and move the text 900 down.
    fn vertical_font() -> Vec<(u32, Vec<u8>)> {
        // The composite font, its descendant, the descriptor and the program
        vec![
            (6, text("<< /Type /Font /Subtype /Type0 /BaseFont /T /Encoding /Identity-V /DescendantFonts [7 0 R] >>")),
            // One /W2 entry: advance, then the position vector
            (
                7,
                text(
                    "<< /Type /Font /Subtype /CIDFontType0 /BaseFont /T /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /DW 600 /W2 [1 [-900 300 800]] /FontDescriptor 8 0 R >>",
                ),
            ),
            (
                8,
                text(
                    "<< /Type /FontDescriptor /FontName /T /Flags 4 /FontBBox [0 0 700 700] /ItalicAngle 0 /Ascent 700 /Descent 0 /CapHeight 700 /StemV 80 /FontFile3 9 0 R >>",
                ),
            ),
            // Glyph 1 is the square
            (9, stream("/Subtype /CIDFontType0C", include_bytes!("data/square.cff"))),
        ]
    }

    #[test]
    fn f_pdf_09_vertical_text_hangs_from_its_own_position_vector() {
        // Size 100 at (100, 180): the first square covers x 80 to 130 and y 100 to 170, the second one starts 90 lower
        let b = draw("BT /V 100 Tf 100 180 Td <00010001> Tj ET", "/Font << /V 6 0 R >>", vertical_font());
        let seen = [(105.0, 135.0), (85.0, 105.0), (125.0, 165.0), (105.0, 45.0)].map(|(x, y)| at(&b, x, y));
        assert_eq!(seen, [BLACK; 4]);
        let around = [(75.0, 135.0), (135.0, 135.0), (105.0, 175.0), (105.0, 90.0)].map(|(x, y)| at(&b, x, y));
        assert_eq!(around, [WHITE; 4]);
    }

    #[test]
    fn f_pdf_09_text_modes_four_to_seven_clip_what_follows() {
        // Mode 7 only clips, mode 4 fills too: the red page shows inside the glyph only
        for mode in [4, 7] {
            let content = format!("BT /V 100 Tf {mode} Tr 100 180 Td <0001> Tj ET 1 0 0 rg 0 0 200 200 re f");
            let b = draw(&content, "/Font << /V 6 0 R >>", vertical_font());
            assert_eq!((at(&b, 105.0, 135.0), at(&b, 20.0, 20.0)), (RED, WHITE), "{mode}");
        }
    }

    #[test]
    fn f_pdf_15_a_graphics_state_sets_the_font_and_keeps_its_size_when_none_is_given() {
        // /A gives font and size; /B gives the font only, so the 100 set by Tf stays
        let resources = "/Font << /V 6 0 R >> /ExtGState << /A << /Font [6 0 R 100] >> /B << /Font [6 0 R] >> >>";
        for content in ["BT /A gs 100 180 Td <0001> Tj ET", "BT /V 100 Tf /B gs 100 180 Td <0001> Tj ET"] {
            let b = draw(content, resources, vertical_font());
            assert_eq!((at(&b, 105.0, 135.0), at(&b, 105.0, 90.0)), (BLACK, WHITE), "{content}");
        }
    }

    #[test]
    fn f_pdf_15_every_blend_mode_name_selects_its_mode() {
        // Orange-gray (0.8 0.4 0.2) painted over blue-gray (0.25 0.5 0.9)
        let modes = [
            ("Multiply", [51, 51, 46]),
            ("Screen", [217, 179, 235]),
            ("Overlay", [102, 103, 215]),
            ("Darken", [64, 102, 51]),
            ("Lighten", [204, 128, 230]),
            ("ColorDodge", [255, 213, 255]),
            ("ColorBurn", [16, 0, 130]),
            ("HardLight", [179, 102, 92]),
            ("SoftLight", [102, 115, 216]),
            ("Difference", [140, 26, 179]),
            ("Exclusion", [166, 128, 189]),
            ("Hue", [204, 102, 51]),
        ];
        // An unknown or unsupported name paints as Normal; the first known name of a list counts
        for (name, colour) in modes {
            let resources = format!("/ExtGState << /B << /BM /{name} >> /L << /BM [/Nothing /{name}] >> >>");
            // By name, then as an entry of a list
            for state in ["B", "L"] {
                let content = format!("0.25 0.5 0.9 rg 0 0 200 200 re f /{state} gs 0.8 0.4 0.2 rg 0 0 200 200 re f");
                assert_eq!(at(&draw(&content, &resources, vec![]), 100.0, 100.0), colour, "{name} {state}");
            }
        }
    }

    #[test]
    fn f_pdf_14_a_pattern_with_negative_steps_tiles_like_one_with_positive_steps() {
        // Red 10 × 10 squares every 20 points
        let dict = "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 20 20] /XStep -20 /YStep -20 /Resources << >>";
        let cell = stream(dict, b"1 0 0 rg 0 0 10 10 re f");
        let b = draw("/Pattern cs /P scn 0 0 200 200 re f", "/Pattern << /P 6 0 R >>", vec![(6, cell)]);
        // Two squares and two gaps
        assert_eq!(
            [(5.0, 5.0), (145.0, 85.0), (15.0, 5.0), (5.0, 15.0)].map(|(x, y)| at(&b, x, y)),
            [RED, RED, WHITE, WHITE]
        );
    }

    #[test]
    fn f_pdf_14_a_pattern_in_a_form_starts_at_the_space_of_the_form() {
        // The form is moved by 5 points, so the tiles are too
        let form = stream(
            "/Type /XObject /Subtype /Form /BBox [0 0 200 200] /Matrix [1 0 0 1 5 5] /Resources << /Pattern << /P 6 0 R >> >>",
            b"/Pattern cs /P scn 0 0 200 200 re f",
        );
        let b = draw("/Fm Do", "/XObject << /Fm 7 0 R >>", vec![(6, tile(1)), (7, form)]);
        assert_eq!([(12.0, 12.0), (22.0, 22.0), (2.0, 2.0)].map(|(x, y)| at(&b, x, y)), [RED, WHITE, WHITE]);
    }

    #[test]
    fn f_pdf_14_the_background_of_a_shading_pattern_fills_where_it_ends() {
        // Red to blue over the middle half, not extended; the background is for the pattern only (README §4, L3)
        let shading = format!(
            "<< /ShadingType 2 /ColorSpace /DeviceRGB /Coords [50 0 150 0] /Function {RAMP} /Background [0 1 0] >>"
        );
        // The same shading as a pattern and as a resource of `sh`
        let resources =
            format!("/Pattern << /P << /PatternType 2 /Shading {shading} >> >> /Shading << /S {shading} >>");
        for (content, outside) in [("/Pattern cs /P scn 0 0 200 200 re f", [0, 255, 0]), ("/S sh", WHITE)] {
            let b = draw(content, &resources, vec![]);
            // Both ends of the page lie outside the gradient
            assert_eq!((at(&b, 20.0, 100.0), at(&b, 180.0, 100.0)), (outside, outside), "{content}");
        }
    }

    #[test]
    fn f_pdf_14_a_free_form_mesh_continues_from_the_edge_its_flag_names() {
        // A triangle (0,0) (100,0) (0,100) in hundredths; the next point (100,100) joins edge BC for 1, AC for 2
        let dict = "/ShadingType 4 /ColorSpace /DeviceGray /BitsPerCoordinate 8 /BitsPerComponent 8 /BitsPerFlag 8 /Decode [0 255 0 255 0 1]";
        for (flag, upper, lower) in [(1, BLACK, BLACK), (2, WHITE, BLACK)] {
            let data = [0, 0, 0, 0, 0, 100, 0, 0, 0, 0, 100, 0, flag, 100, 100, 0];
            let b = draw("/S sh", "/Shading << /S 6 0 R >>", vec![(6, stream(dict, &data))]);
            assert_eq!((at(&b, 90.0, 50.0), at(&b, 20.0, 20.0)), (upper, lower), "{flag}");
        }
    }

    #[test]
    fn f_pdf_15_base_state_off_hides_every_group_but_those_that_are_on() {
        // Two layers, both off by /BaseState; the second is in /ON
        let catalog = "<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [6 0 R 7 0 R] /D << /BaseState /OFF /ON [7 0 R] >> >> >>";
        let extra = vec![(1, text(catalog)), (6, text("<< /Type /OCG >>")), (7, text("<< /Type /OCG >>"))];
        let content = "1 0 0 rg /OC /A BDC 0 0 50 50 re f EMC /OC /B BDC 100 100 50 50 re f EMC";
        let b = draw(content, "/Properties << /A 6 0 R /B 7 0 R >>", extra);
        assert_eq!((at(&b, 25.0, 25.0), at(&b, 125.0, 125.0)), (WHITE, RED));
    }

    #[test]
    fn f_pdf_15_a_luminosity_mask_weighs_red_green_and_blue() {
        // Black painted through a mask of pure red, green and blue bands: 0.3, 0.59 and 0.11 of it shows
        let group = stream(
            "/Type /XObject /Subtype /Form /BBox [0 0 200 200] /Group << /S /Transparency /CS /DeviceRGB >>",
            b"1 0 0 rg 0 0 60 200 re f 0 1 0 rg 60 0 60 200 re f 0 0 1 rg 120 0 80 200 re f",
        );
        let resources = "/ExtGState << /Mk << /SMask << /Type /Mask /S /Luminosity /G 6 0 R >> >> >>";
        let b = draw("/Mk gs 0 g 0 0 200 200 re f", resources, vec![(6, group)]);
        // 255 less the share of black in each band
        assert_eq!([30.0, 90.0, 160.0].map(|x| at(&b, x, 100.0)[0]), [178, 105, 227]);
    }

    #[test]
    fn f_pdf_15_an_inverted_mask_shows_what_it_would_hide() {
        // The mask is opaque on the left half; a display list may ask for its opposite
        let left = || vec![filled(rect(0.0, 0.0, 100.0, 200.0), BLACK, BlendMode::Normal)];
        let none = Source::new(PdfImage { width: 1, height: 1, stencil: false, rgba: vec![0; 4].into() }, false);
        for (invert, seen) in [(false, (RED, WHITE)), (true, (WHITE, RED))] {
            let mask = SoftMask { luminosity: false, ops: left(), backdrop: [0; 3], invert, bounds: None };
            let mut page = filled(rect(0.0, 0.0, 200.0, 200.0), RED, BlendMode::Normal);
            page.mask = Some(Arc::new(mask));
            let b = render(vec![page], 1.0, None, &none);
            // Red shows where the mask lets it through
            assert_eq!((at(&b, 50.0, 100.0), at(&b, 150.0, 100.0)), seen, "{invert}");
        }
    }

    #[test]
    fn f_pdf_16_an_annotation_with_the_no_view_flag_is_not_shown() {
        // Flag 32 is NoView, 4 is Print
        for (flags, colour) in [(32, WHITE), (4, RED)] {
            let stamp = annot(&format!("/Subtype /Stamp /F {flags} /Rect [0 0 100 100] /AP << /N 7 0 R >>"));
            let b = annotated("", vec![(6, stamp), (7, appearance("1 0 0"))], "6 0 R");
            assert_eq!(at(&b, 50.0, 50.0), colour, "{flags}");
        }
    }

    #[test]
    fn f_pdf_07_dashes_keep_their_length_along_the_line() {
        // Twenty on, twenty off: after 180 points the pattern has not drifted
        let b = draw("8 w [20] 0 d 0 100 m 200 100 l S", "", vec![]);
        let seen = [1.0, 18.0, 21.0, 38.0, 161.0, 178.0, 181.0, 198.0].map(|x| at(&b, x, 100.0));
        assert_eq!(seen, [BLACK, BLACK, WHITE, WHITE, BLACK, BLACK, WHITE, WHITE]);
    }

    #[test]
    fn f_pdf_13_only_jpeg_data_is_read_under_the_dct_filter() {
        // A 1 × 1 BMP named DCTDecode is skipped with the warning
        let mut bmp = b"BM\x3a\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0\x01\0\0\0\x01\0\0\0\x01\0\x18\0".to_vec();
        bmp.extend([0; 24]);
        bmp.extend([0, 0, 255, 0]);
        // The same bytes are a picture to the shared decoder
        let shared = vd_engine_base::image::decode_image(&bmp, 100, JpegScale::Full);
        assert_eq!(shared.map(|b| (b.width, b.height)), Some((1, 1)));
        let dict = "/Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceRGB /Filter /DCTDecode";
        let h = open(page_with(PLACE.as_bytes(), IM, vec![(6, image(dict, &bmp))], ""));
        assert_eq!(inked(&page(h.as_ref(), 0, 1.0), 200), 0);
        assert_eq!(warned(h.as_ref(), WarningCode::ImageSkipped), 1);
    }
}
