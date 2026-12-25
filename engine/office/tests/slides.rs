//! P2-06: the Slides reader, renderer, animations, transitions and show (`$SRC` `slides.test.ts`,
//! `slides-effects.test.ts` and the listed cases of five other suites).
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

#[path = "common/slides.rs"]
mod deck;
#[allow(dead_code)]
#[path = "common/docx.rs"]
mod docx;

use std::path::Path;
use std::sync::{Arc, Mutex};

use deck::{EMU, P_NS, Slide, click_timing, effect, pptx, rect, slide};
use vd_contracts::{
    Bitmap, CancelToken, EngineError, FindHit, FindOptions, LinkTarget, MediaKind, PointPt, ShowStartOptions,
    SlideRenderRequest, SlidesHandle, WarningCode,
};
use vd_engine_base::fonts::embedded::embedded_sfnt;
use vd_engine_base::image::PictureCache;
use vd_engine_base::package::opc::OpcPackage;
use vd_engine_base::scene::{DEFAULT_PICTURE_BYTES, ImageCache};
use vd_engine_office::slides::handle::{SlidesDeps, open_slides};
use vd_engine_office::slides::motion::{motion_at, parse_motion_path};
use vd_engine_office::slides::transition::composite_transition;

type Deck = Box<dyn SlidesHandle>;

/// Opens bytes over the font pack and a picture cache the test can look into.
fn open_over(bytes: Vec<u8>, pictures: Arc<Mutex<PictureCache>>, reduced: bool) -> Result<Deck, EngineError> {
    // Desktop limits, as the app opens
    let limits = docx::desktop();
    let package = OpcPackage::open(bytes, limits)?;
    let deps = SlidesDeps {
        fonts: docx::fonts(),
        images: ImageCache::new(pictures, reduced),
        max_media_bytes: limits.max_media_bytes,
        max_search_results: limits.max_search_results,
        encrypted: false,
    };
    // Only the handle is wanted here
    open_slides(package, deps).map(|(handle, _)| handle)
}

fn cache() -> Arc<Mutex<PictureCache>> {
    Arc::new(Mutex::new(PictureCache::new(DEFAULT_PICTURE_BYTES)))
}

fn open(bytes: Vec<u8>) -> Deck {
    open_over(bytes, cache(), true).unwrap()
}

/// A deck of the corpus, written by v1.0's own builders.
fn corpus(name: &str) -> Vec<u8> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/corpus/slides");
    std::fs::read(root.join(name)).unwrap()
}

/// The deck of `slides.test.ts`.
fn sample() -> Deck {
    open(corpus("a-af2757ae.pptx"))
}

fn render(h: &Deck, slide: u32, scale: f64, step: Option<u32>) -> Bitmap {
    h.render(&SlideRenderRequest { slide, scale, step }, &CancelToken::default()).unwrap()
}

/// RGB of the pixel holding (x, y).
fn pixel(b: &Bitmap, x: f64, y: f64) -> [u8; 3] {
    docx::pixel(b, x, y)
}

fn is_red(b: &Bitmap, x: f64, y: f64) -> bool {
    let [r, g, bl] = pixel(b, x, y);
    r > 200 && g < 80 && bl < 80
}

fn texts(h: &Deck, slide: u32) -> Vec<String> {
    h.text_runs(slide).into_iter().map(|r| r.text).collect()
}

fn frame(h: &mut Deck, t: f64, scale: f64) -> Bitmap {
    h.show().frame(t, scale, &CancelToken::default()).unwrap()
}

/// Starts the show and takes one step.
fn started(h: &mut Deck) {
    h.show().start(&ShowStartOptions::default()).unwrap();
    h.show().next().unwrap();
}

/// Frame of the first click step at time t; one pixel per point.
fn frame_at(h: &mut Deck, t: f64) -> Bitmap {
    started(h);
    frame(h, t, 1.0)
}

/// One red square of w × h points at (100, 100) with one click effect.
fn animated(fx: &str, w: i64, h: i64) -> Deck {
    let tree = rect(7, 100, 100, w, h, "FF0000");
    open(pptx(&[Slide { timing: click_timing(fx), ..slide(tree) }]))
}

/// The behaviour XML every emphasis and path below hangs on.
const BHVR: &str = "<p:cBhvr><p:cTn id=\"9\" dur=\"1000\"/><p:tgtEl><p:spTgt spid=\"7\"/></p:tgtEl></p:cBhvr>";

// ---- slides.test.ts -------------------------------------------------------------------------------------------------

// v1.0: [F-SLIDES-01] [F-SLIDES-02]
#[test]
fn slides_render_with_inherited_master_background_fonts_and_decorations() {
    let h = sample();
    assert_eq!(h.slide_count(), 3);
    assert_eq!((h.slide_size().w, h.slide_size().h), (720.0, 540.0));
    let b = render(&h, 0, 0.5, None);
    assert_eq!((b.width, b.height), (360, 270));
    // Master background at a corner, the master's accent bar at the bottom
    assert_eq!(pixel(&b, 3.0, 3.0), [240, 240, 240]);
    assert_eq!(pixel(&b, 180.0, 265.0), [0x44, 0x72, 0xc4]);
    // The title inherits the master's place near the top
    let title = h.text_runs(0).into_iter().find(|r| r.text == "Welcome to ViewDocs").unwrap();
    assert!(title.rect.y < 120.0);
}

// v1.0: [F-SLIDES-03] [F-SLIDES-14]
#[test]
fn slides_text_layer_bullets_links_hit_test_find_and_outline() {
    let h = sample();
    let found = texts(&h, 0);
    for wanted in ["First bullet", "A link", "Oval text"] {
        assert!(found.iter().any(|t| t == wanted), "{wanted} in {found:?}");
    }
    // The external link of the first slide
    let url = LinkTarget::Url { url: "https://example.org/".into() };
    assert!(h.links(0).iter().any(|l| l.target == url));
    // The oval is shape 4
    assert_eq!(h.hit_test(0, PointPt { x: 140.0, y: 420.0 }).unwrap().shape_id, Some(4));
    let hits = h.find("oval", &FindOptions::default(), &CancelToken::default()).unwrap();
    assert!(matches!(hits.first(), Some(FindHit::Paged { index: 0, .. })), "{hits:?}");
    let titles: Vec<String> = h.outline().into_iter().map(|o| o.title).collect();
    assert_eq!(titles, ["Welcome to ViewDocs", "Hidden slide", "Slide 3"]);
}

// v1.0: [F-SLIDES-07] [F-SLIDES-08]
#[test]
fn slides_draw_tables_and_charts() {
    let h = sample();
    // Table cells are in the text layer
    let found = texts(&h, 2);
    for wanted in ["H1", "H2", "r1c1", "r1c2"] {
        assert!(found.iter().any(|t| t == wanted), "{wanted} in {found:?}");
    }
    let b = render(&h, 2, 0.5, None);
    // Pie slices in theme accents inside the chart frame
    let coloured = (120..215).step_by(4).flat_map(|y| (25..175).step_by(4).map(move |x| (x, y)));
    let coloured = coloured
        .filter(|&(x, y)| {
            let p = pixel(&b, f64::from(x), f64::from(y));
            p.iter().max().unwrap() - p.iter().min().unwrap() > 60
        })
        .count();
    assert!(coloured > 50, "{coloured}");
}

// v1.0: [F-SLIDES-06] [F-SLIDES-13]
#[test]
fn slides_crop_pictures_and_expose_embedded_media() {
    // The third slide holds one video
    let media = sample().media(2);
    assert_eq!(media.len(), 1);
    assert_eq!((media[0].kind, media[0].mime.as_str()), (MediaKind::Video, "video/mp4"));
    assert!(media[0].rect.w > 100.0);
}

// v1.0: [F-SLIDES-09]
#[test]
fn slides_notes_comments_hidden_slides_transitions_and_click_steps() {
    let h = sample();
    // Two clicks and a timed fade on the first slide
    let info = h.slide_info(0).unwrap();
    assert_eq!(info.click_steps, 2);
    let t = info.transition.unwrap();
    assert_eq!((t.kind.as_str(), t.advance_after_ms, t.duration_ms), ("fade", Some(3000.0), 750.0));
    // One comment with its author; the second slide is hidden
    assert_eq!(info.comments.len(), 1);
    assert_eq!(
        (info.comments[0].author.as_deref(), info.comments[0].text.as_str()),
        (Some("Reviewer"), "Check this slide")
    );
    assert!(h.slide_info(1).unwrap().hidden);
}

// v1.0: [F-SLIDES-11]
#[test]
fn slides_animation_steps_hide_shapes_until_their_click() {
    let h = sample();
    // Orange of the oval
    let shown = |step| {
        let p = pixel(&render(&h, 0, 0.5, step), 48.0, 212.0);
        p[0] > 200 && p[2] < 60
    };
    // Hidden before its click, there after it and in the built view
    assert!(!shown(Some(0)));
    assert!(shown(Some(1)));
    assert!(shown(None));
}

// v1.0: [F-SLIDES-10] [F-SLIDES-12]
#[test]
fn slides_show_skips_hidden_slides_and_plays_clicks_transitions_and_auto_advance() {
    let mut h = sample();
    // Two clicks, then the timer is offered
    let s = h.show().start(&ShowStartOptions::default()).unwrap();
    assert_eq!((s.slide, s.click, s.clicks), (0, 0, 2));
    h.show().next().unwrap();
    let last = h.show().next().unwrap();
    assert_eq!((last.click, last.auto_advance_ms), (2, Some(3000.0)));
    // The hidden second slide is passed over
    assert_eq!(h.show().next().unwrap().slide, 2);
    let mid = frame(&mut h, 0.0, 0.25);
    let end = frame(&mut h, 10_000.0, 0.25);
    assert_eq!((mid.width, mid.height), (end.width, end.height));
    assert!(h.show().next().is_none());
    assert!(h.show().custom_shows().is_empty());
}

// ---- slides-effects.test.ts -----------------------------------------------------------------------------------------

// v1.0: [F-SLIDES-11]
#[test]
fn slides_circle_entrance_opens_from_the_centre() {
    let filter = format!("<p:animEffect filter=\"circle(out)\">{BHVR}</p:animEffect>");
    let mut h = animated(&effect(7, "entr", 6, 32, 1000, &filter), 200, 200);
    // Half-way the centre shows and a corner does not
    let b = frame_at(&mut h, 500.0);
    assert!(is_red(&b, 200.0, 200.0));
    assert!(!is_red(&b, 105.0, 105.0));
    assert!(is_red(&frame_at(&mut h, 5000.0), 105.0, 105.0));
}

// v1.0: [F-SLIDES-11]
#[test]
fn slides_blinds_reveal_every_slat_at_once() {
    let mut h = animated(&effect(7, "entr", 3, 5, 1000, ""), 200, 200);
    let b = frame_at(&mut h, 500.0);
    // Vertical slats of a sixth of the width: the first half of each is shown
    assert!(is_red(&b, 100.0 + 200.0 * 0.05, 200.0));
    assert!(!is_red(&b, 100.0 + 200.0 * 0.13, 200.0));
    assert!(is_red(&b, 100.0 + 200.0 * (1.0 / 6.0 + 0.05), 200.0));
}

// v1.0: [F-SLIDES-11]
#[test]
fn slides_spin_and_grow_emphases_keep_their_end_state() {
    // A quarter turn stands the wide bar upright
    let turn = format!("<p:animRot by=\"5400000\">{BHVR}</p:animRot>");
    let mut spin = animated(&effect(7, "emph", 8, 0, 500, &turn), 300, 60);
    assert!(!is_red(&render(&spin, 0, 1.0, None), 250.0, 70.0));
    assert!(is_red(&frame_at(&mut spin, 10_000.0), 250.0, 70.0));
    // Half as large again covers points outside the square
    let by = format!("<p:animScale>{BHVR}<p:by x=\"150000\" y=\"150000\"/></p:animScale>");
    let mut grow = animated(&effect(7, "emph", 6, 0, 500, &by), 200, 200);
    assert!(is_red(&frame_at(&mut grow, 10_000.0), 310.0, 200.0));
    assert!(!is_red(&render(&grow, 0, 1.0, None), 310.0, 200.0));
}

// v1.0: [F-SLIDES-11]
#[test]
fn slides_peek_in_slides_the_shape_into_its_own_box() {
    let mut h = animated(&effect(7, "entr", 12, 4, 1000, ""), 200, 200);
    let b = frame_at(&mut h, 500.0);
    // From the bottom: the lower half shows the shape's top, nothing below the box
    assert!(!is_red(&b, 200.0, 150.0));
    assert!(is_red(&b, 200.0, 250.0));
    assert!(!is_red(&b, 200.0, 320.0));
}

// v1.0: [F-SLIDES-11]
#[test]
fn slides_colour_emphases_mix_the_fill_and_keep_it() {
    let clr = "<p:animClr clrSpc=\"rgb\"><p:cBhvr><p:cTn id=\"9\" dur=\"1000\"/><p:tgtEl><p:spTgt spid=\"7\"/>\
        </p:tgtEl><p:attrNameLst><p:attrName>fillcolor</p:attrName></p:attrNameLst></p:cBhvr>\
        <p:to><a:srgbClr val=\"0000FF\"/></p:to></p:animClr>";
    let mut h = animated(&effect(7, "emph", 1, 2, 1000, clr), 200, 200);
    let [r, g, b] = pixel(&frame_at(&mut h, 500.0), 200.0, 200.0);
    assert!(r.abs_diff(128) < 4 && g < 4 && b.abs_diff(128) < 4, "{r} {g} {b}");
    assert_eq!(pixel(&frame_at(&mut h, 10_000.0), 200.0, 200.0), [0, 0, 255]);
    // Darken ends 40 % towards black, desaturate ends grey
    let end = |preset| {
        let mut h = animated(&effect(7, "emph", preset, 0, 500, ""), 200, 200);
        pixel(&frame_at(&mut h, 10_000.0), 200.0, 200.0)
    };
    assert_eq!(end(24), [153, 0, 0]);
    let [r, g, b] = end(25);
    assert!(r == g && g == b, "{r} {g} {b}");
    // The normal view is untouched
    assert!(is_red(&render(&h, 0, 1.0, None), 200.0, 200.0));
}

// v1.0: [F-SLIDES-11]
#[test]
fn slides_motion_paths_move_the_shape_and_leave_it_there() {
    let path = format!(
        "<p:animMotion origin=\"layout\" path=\"M 0 0 L 0.25 0 E\" pathEditMode=\"relative\">{BHVR}</p:animMotion>"
    );
    let mut h = animated(&effect(7, "path", 64, 0, 1000, &path), 200, 200);
    // A quarter of the slide's width to the right
    let end = frame_at(&mut h, 10_000.0);
    assert!(!is_red(&end, 150.0, 200.0) && is_red(&end, 450.0, 200.0));
    // Half-way the square is 90 pt along
    let mid = frame_at(&mut h, 500.0);
    assert!(!is_red(&mid, 150.0, 200.0) && is_red(&mid, 380.0, 200.0) && !is_red(&mid, 400.0, 200.0));
}

// v1.0: [F-SLIDES-11]
#[test]
fn slides_motion_path_syntax_is_followed_by_arc_length() {
    let at = |text: &str, p: f64| motion_at(&parse_motion_path(text), p);
    // Two equal legs: half-way is the corner
    let p = "M 0 0 L 0.25 0 L 0.25 0.25 E";
    assert_eq!((at(p, 0.5), at(p, 1.0)), ([0.25, 0.0], [0.25, 0.25]));
    assert_eq!(at("m 0 0 l 0.1 0 c 0 0.1 0 0.1 0 0.2 z", 1.0), [0.0, 0.0]);
    let [x, y] = at("M0,0C0.1,0,0.2,0.1,0.2,0.2E", 1.0);
    assert!((x - 0.2).abs() < 1e-6 && (y - 0.2).abs() < 1e-6);
    // Garbage yields what was read before it; an empty path stays put
    assert_eq!(at("M 0 0 L 0.1 0 L 0.3 x", 1.0), [0.1, 0.0]);
    assert_eq!(at("", 0.7), [0.0, 0.0]);
}

fn solid(w: u32, h: u32, rgb: [u8; 3]) -> Bitmap {
    let one = [rgb[0], rgb[1], rgb[2], 255];
    Bitmap { width: w, height: h, rgba: one.repeat((w * h) as usize).into() }
}

const RED: [u8; 3] = [255, 0, 0];
const BLUE: [u8; 3] = [0, 0, 255];

// v1.0: [F-SLIDES-12]
#[test]
fn slides_transitions_follow_their_direction_and_orientation() {
    let (red, blue) = (solid(40, 20, RED), solid(40, 20, BLUE));
    let mix = |kind: &str, p: f64, option: &str| composite_transition(kind, &red, &blue, p, Some(option));
    // Each kind is probed where old and new must differ
    let push = mix("push", 0.5, "u");
    assert_eq!((pixel(&push, 20.0, 3.0), pixel(&push, 20.0, 17.0)), (RED, BLUE));
    let split = mix("split", 0.5, "vert-out");
    assert_eq!((pixel(&split, 20.0, 10.0), pixel(&split, 2.0, 10.0)), (BLUE, RED));
    let inwards = mix("split", 0.5, "horz-in");
    assert_eq!((pixel(&inwards, 20.0, 1.0), pixel(&inwards, 20.0, 10.0)), (BLUE, RED));
    assert_eq!(pixel(&mix("fade", 0.5, "throughBlack"), 20.0, 10.0), [0, 0, 0]);
    // Circle from the centre, cover from the right
    let circle = composite_transition("circle", &red, &blue, 0.4, None);
    assert_eq!((pixel(&circle, 20.0, 10.0), pixel(&circle, 0.0, 0.0)), (BLUE, RED));
    let cover = mix("cover", 0.5, "l");
    assert_eq!((pixel(&cover, 5.0, 10.0), pixel(&cover, 35.0, 10.0)), (RED, BLUE));
}

// v1.0: [F-SLIDES-12]
#[test]
fn slides_3d_transitions_are_drawn_from_projected_layers() {
    let (red, blue) = (solid(160, 90, RED), solid(160, 90, BLUE));
    // The old slide is red in every case
    let mix = |kind: &str, to: &Bitmap, p: f64, option: &str| composite_transition(kind, &red, to, p, Some(option));
    let kinds = [
        ("flip", "r"),
        ("prism", "l"),
        ("prism", "u-inverted"),
        ("prism", "content"),
        ("gallery", "l"),
        ("conveyor", "r"),
        ("switch", "r"),
        ("doors", "horz"),
        ("window", "vert"),
        ("ferris", "l"),
        ("flythrough", "out-bounce"),
        ("fallOver", ""),
        ("drape", "invX"),
        ("curtains", ""),
        ("wind", ""),
        ("prestige", ""),
    ];
    // Every 3-D kind starts on the old slide and ends on the new one
    for (kind, option) in kinds {
        assert_eq!(pixel(&mix(kind, &blue, 0.0, option), 80.0, 45.0), RED, "{kind} {option}");
        assert_eq!(pixel(&mix(kind, &blue, 1.0, option), 80.0, 45.0), BLUE, "{kind} {option}");
    }
    // A turning card moves back, so black shows at the edges
    let f = mix("flip", &blue, 0.3, "r");
    assert!(is_red(&f, 80.0, 45.0));
    assert_eq!(pixel(&f, 1.0, 45.0), [0, 0, 0]);
    // After the flip the new slide reads the right way round
    let mut two = solid(160, 90, BLUE).rgba.to_vec();
    for (i, p) in two.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        if i % 160 < 80 {
            p.copy_from_slice(&[0, 255, 0, 255]);
        }
    }
    let two = Bitmap { width: 160, height: 90, rgba: two.into() };
    let late = mix("flip", &two, 0.9, "r");
    assert!(pixel(&late, 60.0, 45.0)[1] > 150 && pixel(&late, 100.0, 45.0)[2] > 150);
    // Cube half-way: both faces show
    let cube = mix("prism", &blue, 0.5, "l");
    assert!(pixel(&cube, 30.0, 45.0)[0] > 100 && pixel(&cube, 130.0, 45.0)[2] > 100);
}

/// A slide filled by one colour, entered with a transition.
fn filled(color: &str, transition: &str) -> Slide {
    Slide { transition: transition.to_owned(), ..slide(rect(2, 0, 0, 720, 540, color)) }
}

// v1.0: [F-SLIDES-12]
#[test]
fn slides_read_the_3d_transition_variants() {
    let p14 = "xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\"";
    let p15 = "xmlns:p15=\"http://schemas.microsoft.com/office/powerpoint/2012/main\"";
    // A p14 prism and a p15 preset
    let h = open(pptx(&[
        filled(
            "FF0000",
            &format!("<p:transition><p14:prism {p14} dir=\"u\" isContent=\"1\" isInverted=\"1\"/></p:transition>"),
        ),
        filled("0000FF", &format!("<p:transition><p15:prstTrans {p15} prst=\"fallOver\" invX=\"1\"/></p:transition>")),
    ]));
    // The flags become one option string
    let of = |i| {
        let t = h.slide_info(i).unwrap().transition.unwrap();
        (t.kind, t.option.unwrap())
    };
    assert_eq!(of(0), ("prism".to_owned(), "u-content-inverted".to_owned()));
    assert_eq!(of(1), ("fallOver".to_owned(), "invX".to_owned()));
}

// v1.0: [F-SLIDES-12]
#[test]
fn slides_morph_moves_matched_shapes_from_their_old_box_to_their_new_one() {
    let morph = "<p:transition spd=\"slow\"><p159:morph \
        xmlns:p159=\"http://schemas.microsoft.com/office/powerpoint/2015/09/main\" option=\"byObject\"/></p:transition>";
    let second = rect(7, 400, 300, 200, 100, "0000FF") + &rect(9, 50, 400, 100, 100, "00FF00");
    let mut h = open(pptx(&[
        slide(rect(7, 100, 100, 100, 100, "FF0000")),
        Slide { transition: morph.to_owned(), ..slide(second) },
    ]));
    started(&mut h);
    // Half-way the square is between its boxes
    let b = frame(&mut h, 500.0, 1.0);
    let [r, _, bl] = pixel(&b, 375.0, 250.0);
    assert!(u32::from(r) + u32::from(bl) > 200);
    assert_eq!(pixel(&b, 120.0, 120.0), [255, 255, 255]);
    assert_eq!(pixel(&b, 580.0, 380.0), [255, 255, 255]);
    // The unmatched new shape fades in
    let [gr, gg, _] = pixel(&b, 100.0, 450.0);
    assert_eq!(gg, 255);
    assert!(gr > 80 && gr < 180, "{gr}");
    // The old slide at the start, the new one near the end
    assert!(is_red(&frame(&mut h, 0.0, 1.0), 150.0, 150.0));
    assert!(pixel(&frame(&mut h, 999.0, 1.0), 500.0, 350.0)[2] > 240);
}

// v1.0: [F-SLIDES-12]
#[test]
fn slides_transition_options_are_read_and_played_in_the_show() {
    let split = "<p:transition spd=\"slow\"><p:split orient=\"vert\" dir=\"out\"/></p:transition>";
    let mut h = open(pptx(&[filled("FF0000", ""), filled("0000FF", split)]));
    let t = h.slide_info(1).unwrap().transition.unwrap();
    assert_eq!((t.kind.as_str(), t.option.as_deref(), t.duration_ms), ("split", Some("vert-out"), 1000.0));
    // Sample the split half-way
    started(&mut h);
    let b = frame(&mut h, 500.0, 0.25);
    // Blue in the middle, red still at the left edge
    assert!(pixel(&b, 90.0, 67.0)[2] > 200);
    assert!(pixel(&b, 3.0, 67.0)[0] > 200);
}

/// The red square with a `</a:solidFill>`-adjacent effect list.
fn with_effects(x: i64, size: i64, color: &str, effects: &str) -> Deck {
    let list = format!("</a:solidFill><a:effectLst>{effects}</a:effectLst></p:spPr>");
    let tree = rect(3, x, x, size, size, color).replace("</a:solidFill></p:spPr>", &list);
    open(pptx(&[slide(tree)]))
}

fn warns(h: &Deck, code: WarningCode) -> bool {
    h.warnings().iter().any(|w| w.code == code)
}

// v1.0: [F-SLIDES-16]
#[test]
fn slides_outer_shadows_are_offset_blurred_and_translucent() {
    let shadow = format!(
        "<a:outerShdw blurRad=\"{}\" dist=\"{}\" dir=\"2700000\"><a:srgbClr val=\"000000\"><a:alpha val=\"50000\"/>\
         </a:srgbClr></a:outerShdw>",
        6 * EMU,
        12 * EMU
    );
    let h = with_effects(100, 100, "FFFFFF", &shadow);
    // Half grey below and right of the square, white above it
    let b = render(&h, 0, 1.0, None);
    let r = pixel(&b, 198.0, 203.0)[0];
    assert!(r > 80 && r < 200, "{r}");
    assert_eq!((pixel(&b, 150.0, 150.0)[0], pixel(&b, 300.0, 300.0)[0]), (255, 255));
    // The edge is soft
    let edge = |d: f64| pixel(&b, 150.0, 209.0 + d)[0];
    assert!(edge(0.0) < edge(6.0), "{} {}", edge(0.0), edge(6.0));
    assert!(!warns(&h, WarningCode::EffectNotDrawn));
}

// v1.0: [F-SLIDES-16]
#[test]
fn slides_glow_soft_edges_and_reflections_are_drawn() {
    // Glow: colour just outside, gone further out
    let glow =
        with_effects(100, 200, "FF0000", &format!("<a:glow rad=\"{}\"><a:srgbClr val=\"0000FF\"/></a:glow>", 12 * EMU));
    let g = render(&glow, 0, 1.0, None);
    let [r, _, b] = pixel(&g, 303.0, 200.0);
    assert!(b > 200 && r < 160, "{r} {b}");
    assert_eq!(pixel(&g, 322.0, 200.0), [255, 255, 255]);
    assert!(is_red(&g, 200.0, 200.0));
    let soft = render(&with_effects(100, 200, "FF0000", &format!("<a:softEdge rad=\"{}\"/>", 20 * EMU)), 0, 1.0, None);
    assert!(pixel(&soft, 101.0, 200.0)[1] > 200 && is_red(&soft, 200.0, 200.0));
    let mid = pixel(&soft, 110.0, 200.0)[1];
    assert!(mid > 20 && mid < 230, "{mid}");
    // Half opaque at the shape, gone at the far end
    let fx = "<a:reflection stA=\"50000\" endA=\"0\" endPos=\"100000\" dist=\"0\" dir=\"5400000\" sy=\"-100000\" \
        algn=\"bl\" rotWithShape=\"0\"/>";
    let reflected = with_effects(100, 200, "FF0000", fx);
    let sharp = render(&reflected, 0, 1.0, None);
    let [r, g2, _] = pixel(&sharp, 200.0, 303.0);
    assert!(r > 240 && g2 > 100 && g2 < 160, "{r} {g2}");
    assert!(pixel(&sharp, 200.0, 495.0)[1] > 245 && is_red(&sharp, 200.0, 200.0));
    let fx =
        format!("<a:reflection blurRad=\"{}\" stA=\"50000\" endA=\"0\" endPos=\"100000\" sy=\"-100000\"/>", 8 * EMU);
    // A blurred reflection spreads past the sides
    let blurred = render(&with_effects(100, 200, "FF0000", &fx), 0, 1.0, None);
    assert!(pixel(&blurred, 97.0, 320.0)[1] < 252);
    assert_eq!(pixel(&sharp, 97.0, 320.0)[1], 255);
    assert!(!warns(&glow, WarningCode::EffectNotDrawn) && !warns(&reflected, WarningCode::EffectNotDrawn));
}

// v1.0: [F-SLIDES-17]
#[test]
fn slides_smartart_is_drawn_from_its_saved_drawing_as_one_shape() {
    // The frame on the slide names the data part
    let frame_xml = format!(
        "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"4\" name=\"Diagram\"/><p:cNvGraphicFramePr/><p:nvPr/>\
         </p:nvGraphicFramePr><p:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></p:xfrm><a:graphic>\
         <a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\"><dgm:relIds \
         xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\" r:dm=\"rId2\" r:lo=\"rId3\" \
         r:qs=\"rId4\" r:cs=\"rId5\"/></a:graphicData></a:graphic></p:graphicFrame>",
        100 * EMU,
        100 * EMU,
        300 * EMU,
        200 * EMU
    );
    // The data part names the saved drawing
    let data = format!(
        "<dgm:dataModel xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\" {P_NS}><dgm:ptLst/>\
         <dgm:extLst><a:ext uri=\"x\"><dsp:dataModelExt \
         xmlns:dsp=\"http://schemas.microsoft.com/office/drawing/2008/diagram\" relId=\"rId6\"/></a:ext>\
         </dgm:extLst></dgm:dataModel>"
    );
    // The drawing holds one filled shape with text
    let drawing = format!(
        "<dsp:drawing xmlns:dsp=\"http://schemas.microsoft.com/office/drawing/2008/diagram\" {P_NS}><dsp:spTree>\
         <dsp:nvGrpSpPr><dsp:cNvPr id=\"0\" name=\"\"/><dsp:cNvGrpSpPr/></dsp:nvGrpSpPr><dsp:grpSpPr/>\
         <dsp:sp modelId=\"{{1}}\"><dsp:nvSpPr><dsp:cNvPr id=\"0\" name=\"\"/><dsp:cNvSpPr/></dsp:nvSpPr><dsp:spPr>\
         <a:xfrm><a:off x=\"{0}\" y=\"{0}\"/><a:ext cx=\"{1}\" cy=\"{2}\"/></a:xfrm><a:prstGeom prst=\"roundRect\"/>\
         <a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></dsp:spPr><dsp:txBody><a:bodyPr anchor=\"ctr\"/>\
         <a:p><a:r><a:rPr sz=\"1400\"/><a:t>Step one</a:t></a:r></a:p></dsp:txBody></dsp:sp></dsp:spTree></dsp:drawing>",
        20 * EMU,
        100 * EMU,
        60 * EMU
    );
    // Both parts are related to the slide
    let h = open(pptx(&[Slide {
        rels: vec![
            ("rId2", "diagramData", "../diagrams/data1.xml"),
            ("rId6", "diagramDrawing", "../diagrams/drawing1.xml"),
        ],
        parts: vec![("ppt/diagrams/data1.xml", data.into_bytes()), ("ppt/diagrams/drawing1.xml", drawing.into_bytes())],
        ..slide(frame_xml)
    }]));
    // Drawn at the frame's offset, one hit area for the frame
    assert!(is_red(&render(&h, 0, 1.0, None), 170.0, 125.0));
    assert!(texts(&h, 0).iter().any(|t| t == "Step one"));
    assert_eq!(h.hit_test(0, PointPt { x: 170.0, y: 125.0 }).unwrap().shape_id, Some(4));
    assert!(!warns(&h, WarningCode::ObjectNotDrawn));
}

/// Two slides with a picture each; the second enters with `inner`.
fn transition_deck(inner: &str) -> Vec<u8> {
    // The same picture on both slides
    let picture = format!(
        "<p:pic><p:nvPicPr><p:cNvPr id=\"6\" name=\"Pic\"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill>\
         <a:blip r:embed=\"rId2\"/></p:blipFill><p:spPr><a:xfrm><a:off x=\"{0}\" y=\"{0}\"/><a:ext cx=\"{1}\" \
         cy=\"{1}\"/></a:xfrm></p:spPr></p:pic>",
        100 * EMU,
        200 * EMU
    );
    // Its relationship and part are shared
    let shared = Slide {
        rels: vec![("rId2", "image", "../media/p.png")],
        parts: vec![("ppt/media/p.png", docx::PNG.to_vec())],
        ..Slide::default()
    };
    // Different boxes so a mix is visible
    let first = Slide { tree: rect(5, 0, 0, 300, 300, "2255CC") + &picture, ..shared.clone() };
    let second = Slide {
        tree: rect(5, 200, 100, 400, 300, "CC5522") + &picture,
        transition: format!("<p:transition dur=\"800\">{inner}</p:transition>"),
        ..shared
    };
    pptx(&[first, second])
}

#[test]
fn slides_frames_of_a_cached_transition_equal_the_frames_of_an_uncached_one() {
    // A mix, two movements and a shape
    let kinds = [
        ("fade", "<p:fade/>"),
        ("push", "<p:push dir=\"l\"/>"),
        ("wipe", "<p:wipe dir=\"r\"/>"),
        ("circle", "<p:circle/>"),
    ];
    for (name, inner) in kinds {
        let mut cached = open(transition_deck(inner));
        cached.show().start(&ShowStartOptions::default()).unwrap();
        // The second step enters the second slide
        let step = cached.show().next().unwrap();
        let transition = step.transition.unwrap();
        assert_eq!(transition.kind, name);
        for part in [0.0, 0.25, 0.5, 0.75, 0.99] {
            let t = part * transition.duration_ms;
            // A fresh handle has nothing cached
            let mut fresh = open(transition_deck(inner));
            started(&mut fresh);
            assert!(frame(&mut cached, t, 1.0).rgba == frame(&mut fresh, t, 1.0).rgba, "{name} at {part}");
        }
    }
}

#[test]
fn slides_compositing_never_writes_into_the_two_bitmaps_it_is_given() {
    let (a, b) = (solid(40, 30, [200, 20, 20]), solid(40, 30, [20, 20, 200]));
    // The same two bitmaps serve every kind
    let before = (a.rgba.to_vec(), b.rgba.to_vec());
    for kind in ["fade", "push", "wipe", "circle", "flash", "split", "checker", "zoom", "cube", "flip"] {
        let _ = composite_transition(kind, &a, &b, 0.4, Some(""));
        assert_eq!((a.rgba.to_vec(), b.rgba.to_vec()), before, "{kind}");
    }
}

/// The generator `data/generate-transitions.ts` draws its frames with.
struct Xorshift(u32);

impl Xorshift {
    fn next(&mut self) -> f64 {
        // Three shifts, as the recorder's generator
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        f64::from(self.0) / 4_294_967_296.0
    }

    fn side(&mut self) -> u32 {
        1 + (self.next() * 23.0) as u32
    }

    fn frame(&mut self, width: u32, height: u32) -> Bitmap {
        // Mostly opaque, as slide renders are
        // One draw per byte, a second for a translucent alpha
        let rgba: Vec<u8> = (0..width * height * 4)
            .map(|i| match (i % 4, i % 4 == 3 && self.next() < 0.9) {
                (3, true) => 255,
                _ => (self.next() * 256.0) as u8,
            })
            .collect();
        Bitmap { width, height, rgba: rgba.into() }
    }
}

#[test]
fn slides_every_transition_composites_the_bytes_of_v1() {
    let recorded: Vec<(String, String, u32, String)> =
        serde_json::from_str(include_str!("data/transitions.json")).unwrap();
    let progress = [0.0, 0.04, 0.25, 0.5, 0.77, 0.99, 1.0, -0.5, 1.5, f64::NAN];
    // Every case is run before reporting
    let mut differing = Vec::new();
    // The cases after the small ones use one larger frame per 3-D kind and option
    let large_from = 49 * 20;
    for (index, (kind, option, n, wanted)) in recorded.iter().enumerate() {
        let large = index >= large_from;
        let mut next = Xorshift(n.wrapping_mul(2_654_435_761).max(1));
        // The seed, sizes and frames as the recorder made them
        let (w, h) = if large { (96, 54) } else { (next.side(), next.side()) };
        let to = next.frame(w, h);
        let mut from = if !large && n % 8 == 0 {
            let (w, h) = (next.side(), next.side());
            next.frame(w, h)
        } else {
            next.frame(w, h)
        };
        // Every thirteenth source is cut short
        if !large && n % 13 == 0 {
            from.rgba = from.rgba[..from.rgba.len() / 2].to_vec().into();
        }
        if std::env::var("DUMP").is_ok_and(|d| d == n.to_string()) {
            println!("to {:?}\nfrom {:?}", &to.rgba[..16], &from.rgba[..16]);
            for p in progress {
                let out = composite_transition(kind, &from, &to, p, Some(option));
                println!("{p} {}x{} {:?}", out.width, out.height, &out.rgba[..12]);
            }
        }
        // FNV-1a over the frames of every progress
        let mut hash = 2_166_136_261_u32;
        for p in progress {
            for &byte in composite_transition(kind, &from, &to, p, Some(option)).rgba.iter() {
                hash = (hash ^ u32::from(byte)).wrapping_mul(16_777_619);
            }
        }
        if format!("{hash:x}") != *wanted {
            differing.push(format!("{kind} \"{option}\" case {n} {w}x{h} {}", index >= large_from));
        }
    }
    // The recording is whole and nothing differs
    assert!(recorded.len() > 1100);
    let kinds: std::collections::BTreeSet<&str> = differing.iter().filter_map(|d| d.split(' ').next()).collect();
    assert!(
        differing.is_empty(),
        "{} of {}: {kinds:?} {:?}",
        differing.len(),
        recorded.len(),
        &differing[..differing.len().min(12)]
    );
}

// ---- Listed cases of other suites -----------------------------------------------------------------------------------

// v1.0: [F-SLIDES-15]
#[test]
fn slides_theme_fonts_that_were_substituted_are_reported() {
    // Georgia and Verdana are not in the pack
    let h = open(corpus("a-aa6eae8f.pptx"));
    render(&h, 0, 0.1, None);
    let missing = h.missing_fonts();
    for family in ["Georgia", "Verdana"] {
        assert!(missing.iter().any(|f| f == family), "{family} in {missing:?}");
    }
}

// v1.0: [F-SLIDES-15]
#[test]
fn slides_embedded_faces_load_and_undecodable_ones_are_reported() {
    // One face is a font, the other is not
    let h = open(corpus("d-43433fd3.pptx"));
    render(&h, 0, 0.25, None);
    assert!(!h.missing_fonts().iter().any(|f| f == "Deck Embedded"));
    let skipped = h.warnings().into_iter().find(|w| w.code == WarningCode::FontNotLoaded).unwrap();
    assert_eq!(skipped.count, 1);
    assert!(embedded_sfnt(&[0; 10]).is_none());
}

// v1.0: [F-SLIDES-18]
#[test]
fn slides_draw_emf_pictures() {
    // The picture part is a metafile
    let h = open(corpus("s-f5501d9a.pptx"));
    let b = render(&h, 0, 1.0, None);
    assert!(is_red(&b, 150.0, 150.0));
    let [r, g, bl] = pixel(&b, 275.0, 250.0);
    assert!(g > 150 && r < 80 && bl < 80, "{r} {g} {bl}");
}

#[test]
fn slides_master_photo_at_3_3_source_pixels_per_pixel_is_not_reduced() {
    // A 1200 x 900 photo under a 720 x 540 slide
    let bytes = corpus("d-54d59002.pptx");
    let slide_at = |reduced, scale| render(&open_over(bytes.clone(), cache(), reduced).unwrap(), 0, scale, None);
    let (on, off) = (slide_at(true, 0.5), slide_at(false, 0.5));
    assert_eq!((on.width, on.height), (360, 270));
    assert!(on.rgba == off.rgba);
    // At 0.2 the photo is decoded reduced and stays within the tolerance
    let (on, off) = (slide_at(true, 0.2), slide_at(false, 0.2));
    let pairs = on.rgba.as_chunks::<4>().0.iter().zip(off.rgba.as_chunks::<4>().0);
    let all: Vec<u8> = pairs.flat_map(|(a, b)| (0..3).map(move |k| a[k].abs_diff(b[k]))).collect();
    let mean = all.iter().map(|&d| f64::from(d)).sum::<f64>() / all.len() as f64;
    assert!(*all.iter().max().unwrap() <= 8 && mean <= 1.0, "mean {mean}");
}

// v1.0: [F-PERF-05]
#[test]
fn slides_with_a_master_photo_share_one_decode_and_draw_as_a_fresh_deck_does() {
    let bytes = corpus("d-d76dc6e4.pptx");
    // One picture cached after all three slides
    let pictures = cache();
    let shared = open_over(bytes.clone(), pictures.clone(), true).unwrap();
    let drawn: Vec<Bitmap> = (0..shared.slide_count()).map(|i| render(&shared, i, 0.5, None)).collect();
    assert_eq!(drawn.len(), 3);
    assert_eq!(pictures.lock().unwrap().len(), 1);
    // The shared decode changes no pixel
    for (i, b) in drawn.iter().enumerate() {
        let fresh = open(bytes.clone());
        assert!(render(&fresh, i as u32, 0.5, None).rgba == b.rgba, "slide {i}");
    }
}

// v1.0: [F-PERF-05]
#[test]
fn slides_rendering_never_writes_into_the_shared_picture_bytes() {
    let bytes = corpus("d-d76dc6e4.pptx");
    // The part as the file holds it
    let mut package = OpcPackage::open(bytes.clone(), docx::desktop()).unwrap();
    let wanted = package.bytes("ppt/media/master.jpg").unwrap().unwrap().to_vec();
    let limits = docx::desktop();
    let deps = SlidesDeps {
        fonts: docx::fonts(),
        images: ImageCache::new(cache(), true),
        max_media_bytes: limits.max_media_bytes,
        max_search_results: limits.max_search_results,
        encrypted: false,
    };
    // Shares the kept pictures with the package of the deck
    let mut beside = package.fork();
    let (h, held) = open_slides(package, deps).unwrap();
    // Full size and reduced, so both decode paths run
    for i in 0..3 {
        render(&h, i, 1.0, None);
        render(&h, i, 0.1, None);
    }
    // The part the open deck keeps is still the file's
    assert!(held.upgrade().unwrap().bytes() > 0);
    let kept = beside.bytes("ppt/media/master.jpg").unwrap().unwrap();
    assert_eq!(&kept[..], &wanted[..]);
}

// ---- Hostile input and limits ---------------------------------------------------------------------------------------

fn refused(bytes: Vec<u8>) -> EngineError {
    // The handle is not printable, so only the error is kept
    match open_over(bytes, cache(), true) {
        Ok(_) => panic!("opened"),
        Err(e) => e,
    }
}

#[test]
fn slides_empty_and_truncated_packages_are_typed_errors() {
    // No bytes at all
    assert!(matches!(refused(Vec::new()), EngineError::CorruptDocument { .. }));
    let whole = corpus("a-af2757ae.pptx");
    // Cut at many places: a typed error, or a deck whose every slide still draws or says why not
    for part in 1..40 {
        match open_over(whole[..whole.len() * part / 40].to_vec(), cache(), true) {
            Ok(h) => {
                for i in 0..h.slide_count() {
                    let _ = h.render(&SlideRenderRequest { slide: i, scale: 0.1, step: None }, &CancelToken::default());
                }
            }
            Err(e) => assert!(matches!(e, EngineError::CorruptDocument { .. }), "{part}: {e:?}"),
        }
    }
}

#[test]
fn slides_deck_without_slides_opens_and_shows_nothing() {
    // Nothing to draw, list or play
    let mut h = open(pptx(&[]));
    assert_eq!(h.slide_count(), 0);
    let none = h.render(&SlideRenderRequest { slide: 0, scale: 1.0, step: None }, &CancelToken::default());
    assert!(matches!(none, Err(EngineError::Validation { .. })));
    // No slide answers, and the show cannot start
    assert!(h.slide_info(0).is_err() && h.outline().is_empty() && h.text_runs(0).is_empty());
    assert!(h.show().start(&ShowStartOptions::default()).is_err());
    assert!(h.show().next().is_none());
}

#[test]
fn slides_animation_that_triggers_itself_opens_and_plays_to_the_end() {
    // The effect waits for its own end, which no timeline can resolve
    let own = effect(7, "entr", 10, 0, 500, "")
        .replace("<p:cond delay=\"0\"/>", "<p:cond evt=\"onEnd\" delay=\"0\"><p:tn val=\"5\"/></p:cond>");
    let mut h = animated(&own, 100, 100);
    // Every click is taken
    let mut step = h.show().start(&ShowStartOptions::default()).unwrap();
    for _ in 0..step.clicks {
        step = h.show().next().unwrap();
    }
    assert!(step.duration_ms.is_finite());
    assert!(is_red(&frame(&mut h, 10_000.0, 1.0), 150.0, 150.0));
    assert!(h.show().next().is_none());
}

#[test]
fn slides_listed_past_the_limit_are_left_out() {
    // One slide part listed again and again
    let listed = |count: usize| {
        let entry = "<p:sldId id=\"256\" r:id=\"rId2\"/>";
        open(repacked(pptx(&[slide("")]), 1, entry, &entry.repeat(count))).slide_count()
    };
    // At the limit all are read, one past it is dropped
    assert_eq!(listed(10_000), 10_000);
    assert_eq!(listed(10_001), 10_000);
}

#[test]
fn slides_comments_and_effects_past_the_limits_are_left_out() {
    let comments = |count: usize| {
        let list = "<p:cm authorId=\"0\"><p:text>note</p:text></p:cm>".repeat(count);
        let part = format!("<p:cmLst {P_NS}>{list}</p:cmLst>").into_bytes();
        let one = Slide {
            rels: vec![("rId2", "comments", "../comments/comment1.xml")],
            parts: vec![("ppt/comments/comment1.xml", part)],
            ..slide("")
        };
        open(pptx(&[one])).slide_info(0).unwrap().comments.len()
    };
    // At the limit and one past it
    assert_eq!((comments(1000), comments(1001)), (1000, 1000));
    // Far more effects in one click group than are read: the deck still opens and draws
    let many = effect(7, "entr", 10, 0, 500, "").repeat(2000);
    let mut h = animated(&many, 100, 100);
    assert!(is_red(&frame_at(&mut h, 10_000.0), 150.0, 150.0));
}

#[test]
fn slides_motion_path_of_any_length_is_bounded() {
    let endless = format!("M 0 0 {}", "L 0.001 0.001 ".repeat(200_000));
    let path = parse_motion_path(&endless);
    assert!(path.pts.len() <= 20_001, "{}", path.pts.len());
    // Text that is not ASCII, and nothing but signs, ends the path quietly
    for text in ["é漢😀", "M + - . e", "M 1e999 1e999 L 0 0"] {
        let _ = motion_at(&parse_motion_path(text), 0.5);
    }
}

/// The package with `from` replaced by `to` in its presentation part.
fn repacked(bytes: Vec<u8>, slides: usize, from: &str, to: &str) -> Vec<u8> {
    // The built package is read back part by part
    let mut package = OpcPackage::open(bytes, docx::desktop()).unwrap();
    // Every part the builder writes, the slides last
    let mut names: Vec<String> = [
        "[Content_Types].xml",
        "_rels/.rels",
        "ppt/presentation.xml",
        "ppt/_rels/presentation.xml.rels",
        "ppt/slideMasters/slideMaster1.xml",
        "ppt/slideMasters/_rels/slideMaster1.xml.rels",
        "ppt/slideLayouts/slideLayout1.xml",
        "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
    ]
    .map(str::to_owned)
    .to_vec();
    // Each slide and its relationships
    for i in 1..=slides {
        names.push(format!("ppt/slides/slide{i}.xml"));
        names.push(format!("ppt/slides/_rels/slide{i}.xml.rels"));
    }
    // Copied over, the presentation part edited
    let parts: Vec<(&str, Vec<u8>)> = names
        .iter()
        .map(|name| {
            let mut data = package.bytes(name).unwrap().unwrap().to_vec();
            if name == "ppt/presentation.xml" {
                data = String::from_utf8(data).unwrap().replace(from, to).into_bytes();
            }
            (name.as_str(), data)
        })
        .collect();
    docx::zip(&parts)
}

/// Three slides in two sections, with one custom show of the third and first.
fn listed_deck() -> Deck {
    // Sections name slide ids, the custom show relationship ids
    let lists = "<p:sectionLst><p:section name=\"Start\"><p:sldIdLst><p:sldId id=\"256\"/></p:sldIdLst></p:section>\
        <p:section name=\"Rest\"><p:sldIdLst><p:sldId id=\"257\"/><p:sldId id=\"258\"/></p:sldIdLst></p:section>\
        </p:sectionLst><p:custShowLst><p:custShow name=\"Short\"><p:sldLst><p:sld r:id=\"rId4\"/>\
        <p:sld r:id=\"rId2\"/></p:sldLst></p:custShow></p:custShowLst></p:presentation>";
    let slides = [slide(""), slide(""), slide("")];
    open(repacked(pptx(&slides), 3, "</p:presentation>", lists))
}

#[test]
fn slides_sections_group_the_outline_and_custom_shows_play_in_their_order() {
    let mut h = listed_deck();
    // Each slide knows its section, and the outline is grouped by it
    let section = |h: &Deck, i| h.slide_info(i).unwrap().section.unwrap();
    assert_eq!((section(&h, 0), section(&h, 2)), ("Start".to_owned(), "Rest".to_owned()));
    let outline = h.outline();
    let shape: Vec<(&str, usize)> = outline.iter().map(|o| (o.title.as_str(), o.children.len())).collect();
    assert_eq!(shape, [("Start", 1), ("Rest", 2)]);
    assert_eq!(h.show().custom_shows(), ["Short"]);
    // The custom show plays the third slide, then the first
    let options = ShowStartOptions { custom_show: Some("Short".into()), ..ShowStartOptions::default() };
    assert_eq!(h.show().start(&options).unwrap().slide, 2);
    assert_eq!(h.show().next().unwrap().slide, 0);
    assert!(h.show().next().is_none());
}

#[test]
fn slides_speaker_notes_come_from_the_notes_slide() {
    // A notes slide with a body placeholder
    let notes = format!(
        "<p:notes {P_NS}><p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"N\"/><p:cNvSpPr/><p:nvPr>\
         <p:ph type=\"body\"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:p><a:r><a:t>Say hello</a:t></a:r>\
         </a:p></p:txBody></p:sp></p:spTree></p:cSld></p:notes>"
    );
    let one = Slide {
        rels: vec![("rId2", "notesSlide", "../notesSlides/notesSlide1.xml")],
        parts: vec![("ppt/notesSlides/notesSlide1.xml", notes.into_bytes())],
        ..slide("")
    };
    // Only the slide that links notes has them
    let h = open(pptx(&[one, slide("")]));
    assert_eq!(h.slide_info(0).unwrap().notes.as_deref(), Some("Say hello"));
    assert_eq!(h.slide_info(1).unwrap().notes, None);
}

#[test]
fn slides_comment_limit_holds_across_several_parts() {
    let part = |count: usize| {
        let list = "<p:cm authorId=\"0\"><p:text>note</p:text></p:cm>".repeat(count);
        format!("<p:cmLst {P_NS}>{list}</p:cmLst>").into_bytes()
    };
    // Two parts of 600: the limit is per slide, not per part
    let one = Slide {
        rels: vec![("rId2", "comments", "../comments/a.xml"), ("rId3", "comments", "../comments/b.xml")],
        parts: vec![("ppt/comments/a.xml", part(600)), ("ppt/comments/b.xml", part(600))],
        ..slide("")
    };
    // The thousand first comments are kept
    assert_eq!(open(pptx(&[one])).slide_info(0).unwrap().comments.len(), 1000);
}

#[test]
fn slides_search_stops_at_the_asked_number_of_hits() {
    let h = sample();
    // The number of hits for a letter the deck is full of
    let found = |max_results| {
        let options = FindOptions { max_results, ..FindOptions::default() };
        h.find("e", &options, &CancelToken::default()).unwrap().len()
    };
    // Many hits, several of them within one run
    assert!(found(None) > 3);
    assert_eq!((found(Some(1)), found(Some(2))), (1, 2));
}

#[test]
fn slides_substituted_fonts_are_counted_in_the_warnings() {
    let h = open(corpus("a-aa6eae8f.pptx"));
    render(&h, 0, 0.1, None);
    // One count for all the families that had to be replaced
    let counted = h.warnings().into_iter().find(|w| w.code == WarningCode::FontsSubstituted).unwrap();
    assert_eq!(counted.count as usize, h.missing_fonts().len());
}

#[test]
fn slides_morph_fades_the_old_outline_out_in_the_second_half() {
    let morph = "<p:transition spd=\"slow\"><p159:morph \
        xmlns:p159=\"http://schemas.microsoft.com/office/powerpoint/2015/09/main\" option=\"byObject\"/></p:transition>";
    // A red square becomes a blue ellipse in the same box: only the square covers the corners
    let square = rect(7, 100, 100, 200, 200, "FF0000");
    let ellipse = rect(7, 100, 100, 200, 200, "0000FF").replace("prst=\"rect\"", "prst=\"ellipse\"");
    let mut h = open(pptx(&[slide(square), Slide { transition: morph.to_owned(), ..slide(ellipse) }]));
    // A quarter in the old corner is whole, three quarters in it is fading
    started(&mut h);
    let corner = |h: &mut Deck, t| pixel(&frame(h, t, 1.0), 105.0, 105.0);
    assert_eq!(corner(&mut h, 250.0), [255, 0, 0]);
    let [r, g, _] = corner(&mut h, 750.0);
    assert!(r == 255 && g > 100 && g < 240, "{g}");
}

#[test]
fn a_fade_rounds_every_pair_of_bytes_as_v1_0_did() {
    // Every value of one slide over every value of the other
    let picture = |byte: fn(u32) -> u8| {
        let rgba: Vec<u8> = (0..65_536).map(byte).collect();
        Bitmap { width: 128, height: 128, rgba: rgba.into() }
    };
    let (from, to) = (picture(|i| (i >> 8) as u8), picture(|i| i as u8));
    for progress in [0.0, 0.1, 1.0 / 3.0, 0.5, 0.999, 1.0] {
        let mixed = composite_transition("fade", &from, &to, progress, None);
        // `Math.round(a * (1 - k) + b * k)`
        let one = |a: u8, b: u8| (f64::from(a) * (1.0 - progress) + f64::from(b) * progress + 0.5).floor() as u8;
        let wanted: Vec<u8> = from.rgba.iter().zip(to.rgba.iter()).map(|(a, b)| one(*a, *b)).collect();
        assert!(mixed.rgba[..] == wanted[..], "at {progress}");
    }
}
