//! Layout and design system: every screen at every breakpoint (1200 and 768), the colours in both themes, the theme of the
//! system, the sizes of components and of type, focus rings and reduced motion.
// Ported: $SRC apps/desktop/e2e/specs/06-layout.spec.mjs

use std::time::Duration;

use serde_json::{Value, json};
use vd_e2e_client::{App, Case, Launch, Result, Session, Suite, check, check_eq};
use vd_ui_kit::style::{self, Decl, Font};
use vd_ui_kit::theme::{AppTheme, ColorToken};

use crate::pages::{LIMIT, bounds, cycle_more, frames, is_white, open, page_box, paper, type_page, wait_zoom, zoom};
use crate::states::wait_drawn;

pub fn suites() -> Vec<Suite> {
    let launch = |_: &_| Ok(Launch::default());
    vec![Suite { spec: "06-layout", name: "Layout and design system", launch, body: layout }]
}

const REPORT: &str = "Quarterly report.docx";
const BUDGET: &str = "Budget 2026.xlsx";
const DECK: &str = "Pitch deck.pptx";
const NOTES: &str = "Notes.txt";
/// The size of the window that every case starts with.
const FULL: (f64, f64) = (1280.0, 860.0);

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Desktop,
    Tablet,
    Phone,
}

/// On both sides of each breakpoint, and the smallest width.
const SIZES: [(f64, f64, Mode); 8] = [
    (1280.0, 860.0, Mode::Desktop),
    (1200.0, 800.0, Mode::Desktop),
    (1199.0, 800.0, Mode::Tablet),
    (900.0, 700.0, Mode::Tablet),
    (768.0, 700.0, Mode::Tablet),
    (767.0, 700.0, Mode::Phone),
    (600.0, 800.0, Mode::Phone),
    (480.0, 800.0, Mode::Phone),
];

fn layout(session: &mut Session<'_>) -> Result {
    // Each kind of document at each width, then the home screen
    word(session);
    workbook(session);
    slides(session);
    home(session);
    smallest(session);
    place(session);
    // The second of these two needs the dark theme and the text file that the first leaves
    tokens(session);
    chrome(session);
    system(session);
    sizes(session);
    type_styles(session);
    ring(session);
    motion(session);
    Ok(())
}

/// The bars that go over the whole width.
const BARS: [&str; 5] = ["top-bar", "status-bar", "cell-bar", "sheet-tabs", "tab-strip"];

/// Fails when a bar, or anything in one, reaches past the window.
fn check_inside(app: &mut App, width: f64) -> Result {
    let nodes = app.nodes()?;
    let placed: Vec<_> = nodes.iter().filter_map(|node| Some((node.id()?, node.bounds()?))).collect();
    let bars: Vec<_> = placed.iter().filter(|(id, _)| BARS.contains(id)).collect();
    for (id, [left, top, wide, high]) in &placed {
        let middle = top + high / 2.0;
        let is_in_bar = bars.iter().any(|(_, bar)| middle > bar[1] && middle < bar[1] + bar[3]);
        // Half a pixel is the rounding to whole ones
        let is_inside = *left >= -0.5 && left + wide <= width + 0.5;
        // Tabs scroll in their strip, so one of them may stand outside
        let is_scrolled = id.starts_with("doc-tab") || id.starts_with("sheet-tab-");
        check(!is_in_bar || is_inside || is_scrolled, format!("{id} from {left}, {wide} wide, at {width}"))?;
    }
    Ok(())
}

/// How often each element is there.
fn check_counts(app: &mut App, at: &str, wanted: &[(&str, usize)]) -> Result {
    // The message says which one, and at which width
    for (id, count) in wanted {
        check_eq(&app.count(id)?, count, &format!("{id} at {at}"))?;
    }
    Ok(())
}

/// Opened: 240 points wide at the left edge, with a scrim. A click beside it closes it.
fn check_drawer(app: &mut App, at: &str, width: f64) -> Result {
    app.wait_for("sidebar")?;
    check_counts(app, at, &[("drawer-scrim", 1)])?;
    let [left, _, wide, _] = bounds(&app.by_id("sidebar")?)?;
    check(left.abs() < 0.5 && (wide - 240.0).abs() <= 1.0, format!("the drawer from {left}, {wide} wide, at {at}"))?;
    // On the scrim
    app.click_at("drawer-scrim", width - 40.0, 200.0, None)?;
    app.wait_gone("sidebar")
}

fn full(app: &mut App) -> Result {
    app.resize(FULL.0, FULL.1)
}

fn word(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-95] Word at every width: full layout from 1200 px, drawer sidebar and merged fit menu from 768 \
                   px, phone layout below",
            input: "`Quarterly report.docx` at 1280, 1200, 1199, 900, 768, 767, 600 and 480 px.",
            flow: "1) At each width look for the controls. 2) Below 1200 px open the zoom menu and the sidebar, and click \
                   beside it.",
            purpose: "Everything that fits is there, and nothing is cut off.",
            expected: "From 1200 px: sidebar beside the page, fit menu, zoom, full screen and badge. From 768 px: the \
                       sidebar is a drawer 240 px wide and the zoom menu has the fits. Below: a floating \"1 / 8\" and no \
                       zoom.",
        },
        |app, fixtures| {
            // Eight pages, so there is something in every control
            open(app, fixtures, "report", REPORT)?;
            for (width, height, mode) in SIZES {
                app.resize(width, height)?;
                // For the messages
                let at = &format!("{width} px");
                check_inside(app, width)?;
                // What each of the three has
                match mode {
                    Mode::Desktop => check_word_desktop(app, at)?,
                    Mode::Tablet => check_word_tablet(app, at, width)?,
                    Mode::Phone => check_word_phone(app, at)?,
                }
                // These stay at every width
                check_counts(app, at, &[("status-bar", 1), ("paged-viewport", 1)])?;
            }
            full(app)
        },
    );
}

fn check_word_desktop(app: &mut App, at: &str) -> Result {
    check_counts(app, at, &[("sidebar", 1), ("drawer-scrim", 0), ("page-indicator", 0)])?;
    // The whole top bar
    check_counts(app, at, &[("fit-dropdown", 1), ("zoom-level", 1), ("fullscreen-button", 1), ("view-only-badge", 1)])
}

fn check_word_tablet(app: &mut App, at: &str, width: f64) -> Result {
    // Closed at first, and one menu for zoom and fit
    check_counts(app, at, &[("sidebar", 0), ("fit-dropdown", 0), ("zoom-level", 1), ("view-only-badge", 1)])?;
    app.click("zoom-level")?;
    app.wait_for("choice-fit-width")?;
    check_counts(app, at, &[("choice-fit-width", 1), ("choice-fit-page", 1), ("choice-actual", 1)])?;
    app.press("Escape")?;
    app.wait_gone("choice-fit-width")?;
    // The sidebar on demand
    app.click("sidebar-toggle")?;
    check_drawer(app, at, width)
}

fn check_word_phone(app: &mut App, at: &str) -> Result {
    // Zoom is a gesture there
    check_counts(app, at, &[("zoom-level", 0), ("fit-dropdown", 0), ("fullscreen-button", 0), ("view-only-badge", 0)])?;
    check_counts(app, at, &[("pager-input", 1), ("search-toggle", 1), ("more-button", 1), ("sidebar-toggle", 1)])?;
    // "1 / 8"
    let chip = app.text_of("page-indicator")?;
    let is_number = |text: &str| !text.is_empty() && text.chars().all(|digit| digit.is_ascii_digit());
    check(chip.split_once(" / ").is_some_and(|(page, of)| is_number(page) && is_number(of)), format!("{chip} at {at}"))
}

fn workbook(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-96] Excel at every width: the same layouts, with the cell bar, tabs and quick stats kept",
            input: "`Budget 2026.xlsx` at the eight widths.",
            flow: "1) At each width look for the controls. 2) Below 1200 px press F4 and click beside the drawer.",
            purpose: "A table can be read on a narrow window as well.",
            expected: "Cell bar, sheet tabs and grid at every width; no page box and no fit menu. Below 768 px neither the \
                       \"Read-only\" of the cell bar nor zoom nor full screen. The list of sheets is a drawer below 1200 px.",
        },
        |app, fixtures| {
            // The report is still open
            app.go_home()?;
            app.open_and_wait(&fixtures.path("budget")?, BUDGET, "sheet-scroll")?;
            for (width, height, mode) in SIZES {
                app.resize(width, height)?;
                let at = &format!("{width} px");
                check_inside(app, width)?;
                // What a table needs is always there
                check_counts(app, at, &[("cell-bar", 1), ("sheet-tabs", 1), ("sheet-scroll", 1)])?;
                check_counts(app, at, &[("pager-input", 0), ("fit-dropdown", 0)])?;
                // A phone drops both
                let wide = usize::from(mode != Mode::Phone);
                check_counts(app, at, &[("cell-read-only", wide), ("zoom-level", wide), ("fullscreen-button", wide)])?;
                if mode != Mode::Desktop {
                    // The list of sheets, on demand
                    app.press("F4")?;
                    app.wait_for("sheet-list")?;
                    check_drawer(app, at, width)?;
                }
            }
            full(app)
        },
    );
}

fn slides(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-97] PowerPoint at every width: Present stays on tablet and desktop, goes on the phone; notes and \
                   thumbnails adapt",
            input: "`Pitch deck.pptx` at the eight widths.",
            flow: "1) At each width look for the controls.",
            purpose: "The show can be started wherever there is room for it.",
            expected: "The notes and one slide at every width. Present from 768 px, the fit menu and the thumbnails from \
                       1200 px, and the zoom on one line.",
        },
        |app, fixtures| {
            // The workbook is still open
            app.go_home()?;
            open(app, fixtures, "deck", DECK)?;
            for (width, height, mode) in SIZES {
                app.resize(width, height)?;
                let at = &format!("{width} px");
                check_inside(app, width)?;
                // One or none, by the width
                let (wide, desktop) = (usize::from(mode != Mode::Phone), usize::from(mode == Mode::Desktop));
                // The notes and one slide everywhere
                check_counts(app, at, &[("notes-panel", 1), ("page-frame", 1), ("present-button", wide)])?;
                check_counts(app, at, &[("zoom-level", wide), ("fit-dropdown", desktop), ("sidebar", desktop)])?;
                if mode != Mode::Phone {
                    // Two lines would be higher
                    let [.., high] = bounds(&app.by_id("zoom-level")?)?;
                    check(high <= 32.0, format!("the zoom is {high} high at {at}"))?;
                }
            }
            full(app)?;
            app.go_home()
        },
    );
}

fn home(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-98] the home screen fits every width: the drop zone is at most 520 px and 90% wide, nothing \
                   overflows",
            input: "The home screen at the eight widths.",
            flow: "1) At each width measure the drop zone.",
            purpose: "The first thing a new user sees is whole.",
            expected: "At most 520 px and 90 % of the window, and inside it.",
        },
        |app, _| {
            // Nothing is open here
            for (width, height, _) in SIZES {
                app.resize(width, height)?;
                // The new place of everything is told with the frame after the resize
                app.settle()?;
                let [left, _, wide, _] = bounds(&app.by_id("drop-zone")?)?;
                // At most 520 points, and room at both sides
                check(wide <= (width * 0.9).min(520.0) + 1.0, format!("{wide} wide at {width}"))?;
                // And whole
                check(wide > 200.0 && left >= 0.0 && left + wide <= width, format!("from {left}, {wide} at {width}"))?;
            }
            full(app)
        },
    );
}

fn smallest(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-99] the window cannot be made smaller than 480 x 360",
            input: "The window.",
            flow: "1) Ask the window what it tells the system about its smallest size.",
            purpose: "The controls never lie on top of each other.",
            expected: "480 by 360, and its frame around it. The system stops the hand of the user there.",
        },
        |app, _| {
            // Windows holds the user to it, not a program: `ui.resize` can do more than a hand
            let limits = app.call("platform.smallestWindow", &Value::Null)?;
            // It answers in the pixels of the screen
            let screen = app.window()?["screenScale"].as_f64().ok_or("no scale of the screen")?;
            let side = |index: usize| limits[index].as_f64().ok_or("no smallest size").map(|side| side / screen);
            let (width, height) = (side(0)?, side(1)?);
            // With the frame, the title bar and the menu, which are not large
            check((480.0..520.0).contains(&width), format!("{width} wide"))?;
            check((360.0..440.0).contains(&height), format!("{height} high"))
        },
    );
}

fn place(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-100] resizing keeps the reader's place and recomputes the fit",
            input: "`Quarterly report.docx`, page 4, at fit width.",
            flow: "1) Make the window 900 by 700. 2) Make it 1280 by 860 again.",
            purpose: "Moving the window beside another one does not lose the page.",
            expected: "A smaller zoom and page 4, then the zoom from before and page 4.",
        },
        |app, fixtures| {
            open(app, fixtures, "report", REPORT)?;
            // A place in the middle
            type_page(app, "4")?;
            app.expect_page(4)?;
            let wide = zoom(app)?;
            // Narrower, so the pages get smaller
            app.resize(900.0, 700.0)?;
            wait_zoom(app, "a smaller zoom", |zoom| zoom < wide)?;
            check_eq(&page_box(app)?, &4, "page in the small window")?;
            full(app)?;
            // As if nothing had happened
            wait_zoom(app, "the zoom from before", |zoom| (zoom - wide).abs() < 0.02)?;
            check_eq(&page_box(app)?, &4, "page in the large window")?;
            app.go_home()
        },
    );
}

/// The design file, the source of truth for how the app looks.
const DESIGN: &str = include_str!("../../../../docs/design/viewdocs-design-system.html");

/// The value of a colour of the design in a theme, `0xRRGGBBAA`.
fn wanted_colour(theme: &str, name: &str) -> Result<u32> {
    let open = r#"<script id="tokens-json" type="application/json">"#;
    let block = DESIGN.split_once(open).and_then(|(_, rest)| rest.split_once("</script>")).ok_or("no tokens")?.0;
    let tokens: Value = serde_json::from_str(block).map_err(|error| error.to_string())?;
    // By its name
    let mut list = tokens["color"]["tokens"].as_array().into_iter().flatten();
    let token = list.find(|token| token["name"] == name).ok_or_else(|| format!("no {name} in the design"))?;
    let text = token["value"][theme].as_str().ok_or_else(|| format!("no {theme} {name} in the design"))?;
    let number = u32::from_str_radix(text.trim_start_matches('#'), 16).map_err(|error| error.to_string())?;
    // Six digits are an opaque colour
    Ok(if text.len() == 7 { number << 8 | 0xff } else { number })
}

fn tokens(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-101] both themes set every colour token of the design system, and the app shows the theme that \
                   was chosen",
            input: "The 34 colours of the design in light and dark; `Notes.txt`.",
            flow: "1) Compare the light colours. 2) Choose \"Dark\" in the More menu and compare the dark ones.",
            purpose: "The app and the design have one set of colours.",
            expected: "Every colour has the value of the design file, and the top bar is drawn in it. (v1.0 read CSS \
                       variables; there are none here: README L8.)",
        },
        |app, fixtures| {
            // A text has every surface
            app.open_and_wait(&fixtures.path("text")?, NOTES, "page-canvas")?;
            // The menu goes from light to dark
            for (theme, name) in [(AppTheme::Light, "light"), (AppTheme::Dark, "dark")] {
                if theme == AppTheme::Dark {
                    cycle_more(app, "theme", "Dark")?;
                }
                // All of them, one by one
                for token in ColorToken::ALL {
                    let said = format!("{name} {}", token.name());
                    check_eq(&token.rgba(theme).0, &wanted_colour(name, token.name())?, &said)?;
                }
                // What is on the screen
                check_eq(&surface(app, "top-bar", 60.0, 3.0)?, &colour(ColorToken::Topbar, theme), name)?;
            }
            Ok(())
        },
    );
}

/// An opaque colour as pixels have it.
fn colour(token: ColorToken, theme: AppTheme) -> [u8; 3] {
    let [red, green, blue, _] = token.rgba(theme).0.to_be_bytes();
    [red, green, blue]
}

/// The colour of a surface at a place without text.
fn surface(app: &mut App, id: &str, x: f64, y: f64) -> Result<[u8; 3]> {
    // A colour may still be on its way
    app.settle()?;
    app.pixel_at(id, x, y)
}

fn chrome(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-102] the chrome is dark in the dark theme while pages stay white, and the topbar, canvas and \
                   sidebar use their own surfaces",
            input: "`Notes.txt` in the dark theme.",
            flow: "1) Read the colour of the top bar, the canvas, the sidebar, the status bar and the page.",
            purpose: "Dark around the page, and the page as it is printed.",
            expected: "The colours of the design for dark; white paper; the yellow and the orange of the search in both \
                       themes.",
        },
        |app, _| {
            // Each surface has a colour of its own
            let dark = |token| colour(token, AppTheme::Dark);
            check_eq(&surface(app, "top-bar", 60.0, 3.0)?, &dark(ColorToken::Topbar), "top bar")?;
            check_eq(&surface(app, "paged-viewport", 4.0, 60.0)?, &dark(ColorToken::Canvas), "canvas")?;
            // Below the last thumbnail
            let [.., high] = bounds(&app.by_id("sidebar")?)?;
            check_eq(&surface(app, "sidebar", 120.0, high - 20.0)?, &dark(ColorToken::Sidebar), "sidebar")?;
            // The status bar is a pill on the surface of the panels
            check_eq(&surface(app, "status-bar", 60.0, 4.0)?, &dark(ColorToken::Topbar), "status bar")?;
            check(is_white(paper(app)?), format!("the paper is {:?}", paper(app)?))?;
            // The same in both themes
            for theme in [AppTheme::Light, AppTheme::Dark] {
                check_eq(&colour(ColorToken::Hit, theme), &[0xff, 0xf4, 0x75], "a match")?;
                check_eq(&colour(ColorToken::HitCurrent, theme), &[0xff, 0x96, 0x32], "the current match")?;
            }
            Ok(())
        },
    );
}

/// Waits until the top bar has the colour of a theme.
fn wait_theme(app: &mut App, theme: AppTheme) -> Result {
    let wanted = colour(ColorToken::Topbar, theme);
    app.wait_until("the theme", LIMIT, |app| Ok(app.pixel_at("top-bar", 60.0, 3.0)? == wanted))
}

fn set_system(app: &mut App, theme: &str) -> Result {
    app.call("platform.fake.theme", &json!({ "theme": theme }))?;
    app.settle()
}

fn system(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-103] a new install takes the system's theme once and saves it; after that only an explicit Light \
                   or Dark counts",
            input: "A new data folder on a dark system; `Notes.txt`.",
            flow: "1) Start. 2) The system becomes light. 3) Start again on a light system. 4) Choose Light, and the system \
                   becomes dark.",
            purpose: "The app does not change its looks behind the reader's back.",
            expected: "Dark, and the menu says so; still dark; still dark; light, whatever the system says.",
        },
        |app, fixtures| {
            let dark = Launch { is_dark: true, ..Launch::default() };
            app.quit()?;
            app.launch(&dark)?;
            open(app, fixtures, "text", NOTES)?;
            wait_theme(app, AppTheme::Dark)?;
            app.click("more-button")?;
            app.wait_text("more-theme", "Dark")?;
            app.press("Escape")?;
            // Saved at the first start, not followed
            set_system(app, "light")?;
            wait_theme(app, AppTheme::Dark)?;
            app.quit()?;
            app.relaunch(&Launch::default())?;
            open(app, fixtures, "text", NOTES)?;
            wait_theme(app, AppTheme::Dark)?;
            // The user's own choice
            // Not what the system has
            cycle_more(app, "theme", "Light")?;
            set_system(app, "dark")?;
            wait_theme(app, AppTheme::Light)?;
            // A new install on a light system, for the cases that follow
            app.quit()?;
            app.launch(&Launch::default())
        },
    );
}

/// Width and height of an element in whole points.
fn size(app: &mut App, id: &str) -> Result<(i64, i64)> {
    let [_, _, wide, high] = bounds(&app.by_id(id)?)?;
    Ok((wide.round() as i64, high.round() as i64))
}

fn sizes(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-104] bars, controls and panels have the sizes of the design system",
            input: "`Budget 2026.xlsx` and `Quarterly report.docx`.",
            flow: "1) Measure the bars and buttons of the workbook, the search bar and the sidebar. 2) Measure the page box, \
                   the thumbnails and the space between two pages of the report.",
            purpose: "The app looks as it was designed.",
            expected: "Top bar 52, status bar 28, cell bar and sheet tabs 32, buttons 40 by 40, tab strip 48 with tabs of 40, \
                       file 40, search bar 48, sidebar 240, page box 48 by 32, thumbnails 120, pages 16 apart.",
        },
        |app, fixtures| {
            app.open_and_wait(&fixtures.path("budget")?, BUDGET, "sheet-scroll")?;
            // What lies over the whole width
            let heights = [("top-bar", 52), ("status-bar", 28), ("cell-bar", 32), ("sheet-tabs", 32), ("tab-strip", 48)];
            for (id, high) in heights.into_iter().chain([("doc-tab-select", 40), ("file-chip", 40)]) {
                check_eq(&size(app, id)?.1, &high, id)?;
            }
            for button in ["sidebar-toggle", "search-toggle", "more-button", "tab-add"] {
                check_eq(&size(app, button)?, &(40, 40), button)?;
            }
            // Those that are open on demand
            app.press("ControlOrMeta+f")?;
            app.wait_for("search-bar")?;
            check_eq(&size(app, "search-bar")?.1, &48, "search-bar")?;
            app.press("Escape")?;
            app.press("F4")?;
            app.wait_for("sidebar")?;
            check_eq(&size(app, "sidebar")?.0, &240, "sidebar")?;
            app.press("F4")?;
            app.go_home()?;
            // What only a text has
            open(app, fixtures, "report", REPORT)?;
            check_eq(&size(app, "sidebar")?.0, &240, "sidebar of a text")?;
            check_eq(&size(app, "pager-input")?, &(48, 32), "page box")?;
            // The picture in it, on a screen with one pixel for each point
            wait_drawn(app)?;
            let wide: Vec<f64> = app.pictures_in("thumbnail", 0)?.iter().map(|(_, place)| place[2]).collect();
            check_eq(&wide, &vec![120.0], "pictures in the first thumbnail")?;
            // The space between two pages
            let pages = frames(app)?;
            let [first, second] = [1, 2].map(|page| pages.get(&page).copied());
            let ([_, top, _, high], [_, next, ..]) = first.zip(second).ok_or("not two pages")?;
            check((next - top - high - 16.0).abs() < 1.0, format!("{} between two pages", next - top - high))
        },
    );
}

/// The type that a rule of the design gives, which is what its widget is drawn with.
fn font(selector: &str) -> Result<Font> {
    let rule = style::rule(selector).ok_or_else(|| format!("no rule {selector}"))?;
    let font = rule.decls.iter().find_map(|decl| if let Decl::Font(font) = decl { Some(*font) } else { None });
    font.ok_or_else(|| format!("{selector} has no type"))
}

fn type_styles(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-105] type follows the design system: Inter or the system font, 14/13/12 px sizes, weights and the \
                   mono face for cells",
            input: "The styles that the file chip, status bar, sidebar tab, dialog title and cell address are drawn with.",
            flow: "1) Read size, line height, weight and face of each. 2) Open the elements.",
            purpose: "One scale of type everywhere.",
            expected: "13 px of weight 500, 12 px on 16, 13 px of weight 500, 16 px of weight 500, and the mono face. Every \
                       one of the elements is there.",
        },
        |app, fixtures| {
            // Size, line, weight and face
            let facts = |selector: &str| font(selector).map(|font| (font.size, font.line, font.weight, font.mono));
            check_eq(&facts(".vd-file")?, &(13.0, 20.0, 500, false), "file chip")?;
            check_eq(&facts(".vd-statusbar")?, &(12.0, 16.0, 400, false), "status bar")?;
            check_eq(&facts(".vd-tab")?, &(13.0, 20.0, 500, false), "sidebar tab")?;
            check_eq(&facts(".vd-modal h3")?, &(16.0, 24.0, 500, false), "dialog title")?;
            check_eq(&facts(".vd-cellbar__addr")?, &(13.0, 20.0, 400, true), "cell address")?;
            // They are on the screen
            check_counts(app, "the report", &[("file-chip", 1), ("status-bar", 1), ("sidebar-tab-outline", 1)])?;
            // The dialog with that title
            app.click("file-chip")?;
            app.wait_text("info-modal", "")?;
            app.press("Escape")?;
            app.wait_gone("info-modal")?;
            app.go_home()?;
            // Only a workbook has cells
            app.open_and_wait(&fixtures.path("budget")?, BUDGET, "sheet-scroll")?;
            check_counts(app, "the workbook", &[("cell-address", 1)])
        },
    );
}

fn ring(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-106] keyboard focus shows a 2 px accent outline on every control",
            input: "`Budget 2026.xlsx`, open.",
            flow: "1) Press Tab until each control of the top bar has had the focus. 2) Click one.",
            purpose: "A reader without a mouse sees where they are.",
            expected: "Left of the focused control the row of pixels crosses two pixels in the accent colour; none is there \
                       before it has the focus, and none after a click.",
        },
        |app, _| {
            let accent = colour(ColorToken::Accent, AppTheme::Light);
            // How many pixels in the accent colour stand left of an element, half way up
            let outline = |app: &mut App, id: &str| -> Result<usize> {
                let [.., high] = bounds(&app.by_id(id)?)?;
                let mut found = 0;
                for step in 1..=6 {
                    found += usize::from(app.pixel_at(id, 0.5 - f64::from(step), high / 2.0)? == accent);
                }
                Ok(found)
            };
            // Three buttons, from the first to the last
            for id in ["search-toggle", "more-button", "sidebar-toggle"] {
                check_eq(&outline(app, id)?, &0, &format!("ring of {id} without the focus"))?;
                // A window has fewer controls than this
                let mut presses = 0;
                while !app.by_id(id)?.is("focused") {
                    presses += 1;
                    check(presses < 80, format!("Tab never reaches {id}"))?;
                    app.press("Tab")?;
                }
                // The ring may fade in
                app.settle()?;
                check_eq(&outline(app, id)?, &2, &format!("ring of {id}"))?;
            }
            // The same button has the focus after a click, and no ring: who clicks knows where they are
            app.click("sidebar-toggle")?;
            app.settle()?;
            check(app.by_id("sidebar-toggle")?.is("focused"), "the clicked button has no focus")?;
            check_eq(&outline(app, "sidebar-toggle")?, &0, "ring after a click")
        },
    );
}

/// The frames that are drawn while the pointer comes to a button and its colour changes.
fn hover_frames(app: &mut App) -> Result<u64> {
    app.move_mouse(640.0, 500.0)?;
    app.settle()?;
    let count =
        |app: &mut App| -> Result<u64> { app.window()?["frame"].as_u64().ok_or_else(|| "no frames".to_owned()) };
    // At rest no frame is drawn
    let before = count(app)?;
    app.hover("search-toggle")?;
    // Longer than a transition and shorter than the wait for a tooltip
    std::thread::sleep(Duration::from_millis(250));
    Ok(count(app)? - before)
}

fn motion(session: &mut Session<'_>) {
    session.test(
        Case {
            name: "[F-DESK-107] with reduced motion requested, transitions and the shake animation are off",
            input: "The search button.",
            flow: "1) Move the pointer on it. 2) Switch animations off in the system and do it again. 3) Switch them on.",
            purpose: "Movement makes some people ill.",
            expected: "The colour fades over several frames; without animations it is there at once; then it fades again.",
        },
        |app, _| {
            let set = |app: &mut App, is_reduced: bool| {
                app.call("platform.fake.motion", &json!({ "reduced": is_reduced })).map(drop)
            };
            // As the system has it
            let faded = hover_frames(app)?;
            set(app, true)?;
            // The next frame reads the wish of the system
            let at_once = hover_frames(app)?;
            set(app, false)?;
            let again = hover_frames(app)?;
            // A fade takes 0.12 s, which is seven frames at 60 Hz
            check(at_once + 3 <= faded.min(again), format!("frames: {faded}, {at_once} without motion, {again}"))?;
            app.go_home()
        },
    );
}
