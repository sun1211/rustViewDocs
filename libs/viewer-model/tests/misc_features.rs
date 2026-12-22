//! Search helpers, link targets, show timing, capabilities, recents and view settings.

use vd_contracts::{
    EngineCapabilities, FindOptions, KindCapabilities, LinkTarget, PaperTheme, RecentFile, ShowStep, WordMode,
};
use vd_search::{SearchSession, find_in_text, normalize_query};
use vd_viewer_model::capabilities::*;
use vd_viewer_model::links::*;
use vd_viewer_model::recents::{MAX_RECENTS, add_recent};
use vd_viewer_model::slide_show::{auto_advance_delay_ms, step_progress};
use vd_viewer_model::view_settings::*;

/// The engine of `$SRC` `testing/fakes.ts`.
fn fake_capabilities(sheet_recalc: bool) -> EngineCapabilities {
    // Passwords and legacy formats per kind
    let kind = |formats: &[&str], password, legacy: &[&str], recalc| KindCapabilities {
        formats: formats.iter().map(|s| (*s).to_owned()).collect(),
        password,
        legacy: legacy.iter().map(|s| (*s).to_owned()).collect(),
        recalc,
    };
    // Only what the rules read matters
    EngineCapabilities {
        word: kind(&["docx", "doc"], true, &["doc"], false),
        sheet: kind(&["xlsx", "xls"], true, &["xls"], sheet_recalc),
        slides: kind(&["pptx"], false, &[], false),
        ..EngineCapabilities::default()
    }
}

// Ported: core/test/features/misc-features.test.ts "[F-CORE-08] search: whole words, case, caps and wrap-around navigation"
#[test]
fn f_core_08_search_whole_words_case_caps_and_wrap_around() {
    assert_eq!(normalize_query("  a   b "), "a b");
    let find = |text, query, options| find_in_text(text, query, &options);
    let base = FindOptions::default();
    // Whole word skips "concat", match case skips "Cat", the cap stops at two
    assert_eq!(find("cat concat Cat", "cat", FindOptions { whole_word: true, ..base }), [0, 11]);
    assert_eq!(find("cat concat Cat", "cat", FindOptions { match_case: true, ..base }), [0, 7]);
    assert_eq!(find("aaaa", "a", FindOptions { max_results: Some(2), ..base }), [0, 1]);
    // From no current hit, previous wraps to the last and next to the first
    let mut session = SearchSession::new("q".to_owned(), vec![1, 2]);
    assert_eq!(session.previous_hit(), Some(&2));
    assert_eq!(session.next_hit(), Some(&1));
}

// Ported: core/test/features/misc-features.test.ts "[F-CORE-04] resolves internal link targets"
#[test]
fn f_core_04_resolves_internal_link_targets() {
    // Cell references and quoted sheet names
    let bookmark = |n: &str| (n == "x").then_some(4);
    let to = |target| resolve_navigation(&target, bookmark);
    // A known and an unknown bookmark
    assert_eq!(to(LinkTarget::Bookmark { name: "x".into() }), Some(NavigationTarget::Page { page: 4 }));
    assert_eq!(to(LinkTarget::Bookmark { name: "y".into() }), None);
    assert_eq!(
        to(LinkTarget::Cell { sheet: "S".into(), reference: "B3".into() }),
        Some(NavigationTarget::Cell { sheet: "S".into(), row: 2, col: 1 })
    );
    assert_eq!(
        parse_sheet_location("'Bob''s'!$A$1"),
        Some(SheetLocation { sheet: "Bob's".into(), reference: "A1".into() })
    );
}

// Ported: core/test/features/misc-features.test.ts "[F-SLIDES-10] auto-advance never cuts animations short"
#[test]
fn f_slides_10_auto_advance_never_cuts_animations_short() {
    // A step with a one second timer
    let step = |duration_ms| ShowStep {
        slide: 0,
        click: 0,
        clicks: 0,
        transition: None,
        duration_ms,
        auto_advance_ms: Some(1000.0),
    };
    // The longer of the timer and the animations; off means wait for a click
    assert_eq!(auto_advance_delay_ms(&step(3000.0), true), Some(3000.0));
    assert_eq!(auto_advance_delay_ms(&step(0.0), false), None);
    assert_eq!(step_progress(500.0, 1000.0), 0.5);
    assert_eq!(step_progress(5.0, 0.0), 1.0);
}

// Ported: core/test/features/misc-features.test.ts "[F-CORE-12] engine facts cap platform declarations"
#[test]
fn f_core_12_engine_facts_cap_platform_declarations() {
    use ViewerFeature::{OpenPassword, Print, SheetRecalc, SlidesShow};
    let platform = [SheetRecalc, SlidesShow, OpenPassword].map(|f| (f, Support::Full)).into_iter().collect();
    let caps = derive_capabilities(&platform, &fake_capabilities(false));
    // The engine's "no" wins; what the platform never declared is hidden
    assert_eq!(caps[&SheetRecalc], Support::None);
    assert_eq!(caps[&SlidesShow], Support::Full);
    assert!(!is_feature_visible(&caps, Print));
}

// Ported: core/test/features/misc-features.test.ts "[F-CORE-11] recents and view settings"
#[test]
fn f_core_11_recents_and_view_settings() {
    // Zoom is clamped
    let file = |opened_at| RecentFile { name: "a".into(), source_id: "1".into(), kind: None, opened_at };
    // Re-adding replaces the entry
    assert_eq!(add_recent(&[file(1)], file(2), MAX_RECENTS), [file(2)]);
    let zoomed =
        update_view_settings(&DEFAULT_VIEW_SETTINGS, &ViewSettingsPatch { zoom: Some(99.0), ..Default::default() });
    assert_eq!(zoomed.zoom, 8.0);
    let mut dark = DEFAULT_VIEW_SETTINGS;
    dark.paper = PaperTheme::Dark;
    assert_eq!(word_view_from(&dark, WordMode::Print).paper, PaperTheme::Dark);
}
