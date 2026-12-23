//! Settings: the v1.0 file read and written in place, first launch, damaged files, and changes made before the file was
//! read. The `recents` feature runs too, because both share the file.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use vd_contracts::{
    AppTheme, DocumentKind, Origin, PageLayoutMode, PaperTheme, RecentFile, RecentFiles, SettingsChanged, ViewSettings,
};
use vd_feature_recents::{Add, Clear, RecentsFeature};
use vd_feature_settings::codec::{SETTINGS_KEY, SettingsDocument, decode_settings, encode_settings};
use vd_feature_settings::{Load, SettingsFeature, Update};
use vd_kernel::{CommandRequest, Kernel, KernelParts};
use vd_platform::KeyValueStore;
use vd_platform::fake::FakePlatform;
use vd_platform::native::JsonKeyValueStore;
use vd_test_support::kernel::{FakeEngine, Recorded, TestKernel, TestKernelBuilder};
use vd_viewer_model::view_settings::{DEFAULT_VIEW_SETTINGS, ViewSettingsPatch};

fn file(name: &str, id: &str, kind: DocumentKind, opened_at: i64) -> RecentFile {
    RecentFile { name: name.to_owned(), source_id: id.to_owned(), kind: Some(kind), opened_at }
}

/// A kernel whose store holds `raw`; nothing is read yet.
fn unread(raw: Option<&str>) -> (TestKernel, Recorded<SettingsChanged>) {
    let platform = FakePlatform::default();
    // Stored before the start, as on disk
    if let Some(raw) = raw {
        platform.store.set(SETTINGS_KEY, raw).unwrap();
    }
    // A theme that differs from the fake's own answer
    platform.theme.set(AppTheme::Dark);
    let mut builder = TestKernelBuilder::default().platform(platform).feature(SettingsFeature).feature(RecentsFeature);
    let events = builder.record();
    (builder.build().unwrap(), events)
}

/// The same after start-up.
fn started(raw: Option<&str>) -> TestKernel {
    let (mut k, _) = unread(raw);
    run(&mut k, CommandRequest::of::<Load>(()));
    k
}

/// Runs a command; everything it causes must succeed.
fn run(k: &mut TestKernel, request: CommandRequest) {
    for outcome in k.run(request).unwrap() {
        assert!(outcome.result.is_ok(), "{}: {:?}", outcome.id, outcome.result);
    }
}

fn update(k: &mut TestKernel, patch: ViewSettingsPatch) {
    run(k, CommandRequest::of::<Update>(patch));
}

fn view(k: &TestKernel) -> ViewSettings {
    k.kernel.read().slice::<ViewSettings>().unwrap().clone()
}

fn recent_names(k: &TestKernel) -> Vec<String> {
    k.kernel.read().slice::<RecentFiles>().unwrap().0.iter().map(|r| r.name.clone()).collect()
}

fn stored(k: &TestKernel) -> Option<String> {
    k.platform.store.get(SETTINGS_KEY)
}

fn saved(k: &TestKernel) -> Value {
    serde_json::from_str(&stored(k).unwrap()).unwrap()
}

// Ported: core/test/services/other-services.test.ts "[F-CORE-11] settings: validated, versioned, unknown keys preserved, recents bounded"
#[test]
fn f_core_11_settings_validated_versioned_unknown_keys_preserved() {
    // Old-version settings with out-of-range values and an unknown key
    let raw = json!({ "version": 0, "view": { "zoom": 999, "paper": "neon" }, "recents": [{ "bad": 1 }], "window": { "x": 5 } });
    let mut k = started(Some(&raw.to_string()));
    // Invalid values fall back to defaults
    assert_eq!((view(&k).zoom, view(&k).paper), (8.0, PaperTheme::Light));
    run(&mut k, CommandRequest::of::<Add>(file("a.docx", "id1", DocumentKind::Word, 7)));
    // Saving upgrades the version, keeps unknown keys and stores the recent
    assert_eq!(saved(&k)["window"], json!({ "x": 5 }));
    assert_eq!(saved(&k)["version"], json!(1));
    assert_eq!(saved(&k)["recents"], json!([{ "name": "a.docx", "sourceId": "id1", "kind": "word", "openedAt": 7 }]));
    assert_eq!(decode_settings("not json"), None);
    assert_eq!(SettingsDocument::default().view, DEFAULT_VIEW_SETTINGS);
}

// Ported: core/test/services/other-services.test.ts "[F-CORE-11] the app theme is light or dark; absent, invalid or the retired "system" read as not chosen yet"
#[test]
fn f_core_11_the_app_theme_is_light_or_dark_or_not_chosen() {
    let theme = |raw: Value| decode_settings(&raw.to_string()).unwrap().view.app_theme;
    // Nothing stored: no theme is chosen, so the app can pick one from the system once
    assert_eq!(SettingsDocument::default().view.app_theme, None);
    // Files written while Auto existed hold "system", and garbage may hold anything: neither is a theme
    assert_eq!(theme(json!({ "view": { "appTheme": "system" } })), None);
    assert_eq!(theme(json!({ "view": { "appTheme": 7 } })), None);
    // A saved choice is kept, and a bad theme does not disturb the other settings
    assert_eq!(theme(json!({ "view": { "appTheme": "dark" } })), Some(AppTheme::Dark));
    let raw = json!({ "view": { "appTheme": "system", "zoom": 2 } }).to_string();
    assert_eq!(decode_settings(&raw).unwrap().view.zoom, 2.0);
    // Saving a choice writes it, and reading it back returns it
    let mut k = started(None);
    update(&mut k, ViewSettingsPatch { app_theme: Some(AppTheme::Light), ..Default::default() });
    assert_eq!(view(&started(stored(&k).as_deref())).app_theme, Some(AppTheme::Light));
}

/// Opens a file of a kind, stores it and reads the text back.
fn kept_kind(kind: DocumentKind) -> Option<DocumentKind> {
    let mut k = started(None);
    run(&mut k, CommandRequest::of::<Add>(file("a", "/a", kind, 1)));
    decode_settings(&stored(&k).unwrap()).unwrap().recents[0].kind
}

// Ported: core/test/services/design-kind.test.ts "[F-FIG-17] keeps design recents when settings are saved and read back"
#[test]
fn f_fig_17_keeps_design_recents() {
    assert_eq!(kept_kind(DocumentKind::Design), Some(DocumentKind::Design));
}

// Ported: core/test/services/pdf-kind.test.ts "[F-PDF-21] keeps pdf recents when settings are saved and read back"
#[test]
fn f_pdf_21_keeps_pdf_recents() {
    assert_eq!(kept_kind(DocumentKind::Pdf), Some(DocumentKind::Pdf));
}

// Ported: core/test/services/vector-kind.test.ts "[F-VEC-21] keeps vector recents when settings are saved and read back"
#[test]
fn f_vec_21_keeps_vector_recents() {
    assert_eq!(kept_kind(DocumentKind::Vector), Some(DocumentKind::Vector));
}

// Ported: core/test/services/viewer-service.test.ts "[F-VIEWER-10] persists view preferences and old settings files read with the new defaults"
#[test]
fn f_viewer_10_persists_view_preferences_and_reads_old_files() {
    let mut k = started(None);
    run(&mut k, CommandRequest::of::<Add>(file("a.docx", "/a", DocumentKind::Word, 1)));
    update(&mut k, ViewSettingsPatch { show_sidebar: Some(false), zoom: Some(2.0), ..Default::default() });
    assert_eq!((view(&k).show_sidebar, view(&k).zoom), (false, 2.0));
    // The value is written through the key-value store
    assert_eq!(saved(&k)["view"]["showSidebar"], json!(false));
    run(&mut k, CommandRequest::of::<Clear>(()));
    assert_eq!((recent_names(&k), &saved(&k)["recents"]), (vec![], &json!([])));
    // A file written before showSidebar and showStatusBar existed reads with the defaults
    let raw = json!({ "version": 1, "view": { "zoom": 1.5, "layout": "single" }, "recents": [] }).to_string();
    let old = decode_settings(&raw).unwrap().view;
    assert_eq!(old, ViewSettings { zoom: 1.5, layout: PageLayoutMode::Single, ..DEFAULT_VIEW_SETTINGS });
}

fn fixtures() -> Vec<PathBuf> {
    // Every folder of v1.0 data that holds a file
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/data/v1.0");
    let folders = std::fs::read_dir(root).unwrap().map(|e| e.unwrap().path().join("settings.json"));
    folders.filter(|p| p.is_file()).collect()
}

#[test]
fn every_value_of_the_real_v1_files_is_read_and_written_back() {
    assert!(!fixtures().is_empty());
    for path in fixtures() {
        // The outer level holds the document as a text
        let outer: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let raw = outer[SETTINGS_KEY].as_str().unwrap();
        let document = decode_settings(raw).unwrap();
        // Equal as JSON: no value was dropped, defaulted or renamed
        let again: Value = serde_json::from_str(&encode_settings(&document)).unwrap();
        let before: Value = serde_json::from_str(raw).unwrap();
        // 1 and 1.0 are one number to v1.0 but two to this JSON library
        assert_eq!(again["view"]["zoom"].as_f64(), before["view"]["zoom"].as_f64());
        let without_zoom = |mut v: Value| {
            v["view"].as_object_mut().unwrap().remove("zoom");
            v
        };
        assert_eq!(without_zoom(again), without_zoom(before));
        // And the app shows them
        let k = started(Some(raw));
        assert_eq!(view(&k), document.view);
        assert_eq!(recent_names(&k), document.recents.iter().map(|r| r.name.clone()).collect::<Vec<_>>());
    }
}

#[test]
fn a_real_file_is_changed_in_place_on_disk() {
    let source = &fixtures()[0];
    // A copy: the fixture itself is never written
    let folder = std::env::temp_dir().join(format!("vd-settings-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("settings.json");
    std::fs::copy(source, &path).unwrap();
    // The real store of the app, everything else is a fake
    let mut platform = FakePlatform::default().platform();
    platform.store = Arc::new(JsonKeyValueStore::new(path.clone()));
    let mut kernel = Kernel::new(KernelParts {
        platform,
        engine: Arc::new(FakeEngine::default()),
        features: vec![Box::new(SettingsFeature), Box::new(RecentsFeature)],
        wake: Arc::new(|| {}),
    })
    .unwrap();
    kernel.dispatch(CommandRequest::of::<Load>(()), Origin::Launch).unwrap();
    let patch = ViewSettingsPatch { show_markup: Some(true), ..Default::default() };
    kernel.dispatch(CommandRequest::of::<Update>(patch), Origin::Ui).unwrap();
    while !kernel.is_settled() {
        kernel.pump();
    }
    // Quitting waits for the write; then the file holds the change and all the rest
    drop(kernel);
    // Read again from disk, by a new store
    let store = JsonKeyValueStore::new(path);
    let after = decode_settings(&store.get(SETTINGS_KEY).unwrap()).unwrap();
    let outer: Value = serde_json::from_slice(&std::fs::read(source).unwrap()).unwrap();
    let mut expected = decode_settings(outer[SETTINGS_KEY].as_str().unwrap()).unwrap();
    assert!(!expected.view.show_markup);
    expected.view.show_markup = true;
    assert_eq!(after, expected);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_damaged_file_gives_defaults_and_is_not_written_until_a_change() {
    for damaged in ["{\"version\":1,\"view\":{", "[]", "null", ""] {
        let mut k = started(Some(damaged));
        // Defaults, with the theme of the system for this session
        assert_eq!(view(&k), ViewSettings { app_theme: Some(AppTheme::Dark), ..DEFAULT_VIEW_SETTINGS }, "{damaged}");
        assert_eq!(stored(&k).as_deref(), Some(damaged));
        // The first change may write
        update(&mut k, ViewSettingsPatch { show_gridlines: Some(false), ..Default::default() });
        assert_eq!(saved(&k)["view"]["showGridlines"], json!(false));
    }
}

#[test]
fn each_field_falls_back_alone() {
    // Every field but one is wrong; a missing or wrong `view` is all defaults
    let wrong = json!({ "view": { "zoom": "2", "layout": "facing", "paper": 1, "showMarkup": "no", "showFieldCodes": 1,
        "showGridlines": null, "showFormulas": [], "showSidebar": {}, "showStatusBar": 0 }, "recents": 5 });
    let document = decode_settings(&wrong.to_string()).unwrap();
    assert_eq!(document.view, ViewSettings { layout: PageLayoutMode::Facing, ..DEFAULT_VIEW_SETTINGS });
    assert!(document.recents.is_empty());
    // No object at all
    assert_eq!(decode_settings("{\"view\":7}").unwrap().view, DEFAULT_VIEW_SETTINGS);
    // A recent file with a missing or wrong field is dropped, the others stay; the kind may be absent
    let recents = json!({ "recents": [
        { "name": "a", "sourceId": "/a", "openedAt": 1.5 },
        { "name": "b", "sourceId": "/b", "kind": "zip", "openedAt": 2 },
        { "name": "c", "sourceId": "/c", "kind": "pdf" },
        { "name": 4, "sourceId": "/d", "openedAt": 4 },
        { "name": "e", "sourceId": "/e", "kind": "sheet", "openedAt": 5, "text": "hidden" },
    ] });
    let kept = decode_settings(&recents.to_string()).unwrap().recents;
    let first = RecentFile { name: "a".into(), source_id: "/a".into(), kind: None, opened_at: 1 };
    assert_eq!(kept, [first, file("e", "/e", DocumentKind::Sheet, 5)]);
}

#[test]
fn first_launch_takes_the_theme_of_the_system_once() {
    let k = started(None);
    assert_eq!((view(&k).app_theme, k.platform.theme.reads()), (Some(AppTheme::Dark), 1));
    assert_eq!(saved(&k)["view"]["appTheme"], json!("dark"));
    // The next launch keeps it although the system changed, and does not ask
    let (mut next, changes) = unread(stored(&k).as_deref());
    next.platform.theme.set(AppTheme::Light);
    run(&mut next, CommandRequest::of::<Load>(()));
    assert_eq!((view(&next).app_theme, next.platform.theme.reads()), (Some(AppTheme::Dark), 0));
    assert_eq!(changes.all().len(), 1);
    // Nothing was written at that launch
    assert_eq!(next.platform.store.calls().iter().filter(|c| format!("{c:?}").starts_with("Set")).count(), 1);
}

#[test]
fn changes_made_before_the_file_was_read_are_added_to_it() {
    let raw = json!({ "view": { "showMarkup": false, "appTheme": "light" }, "recents": [
        { "name": "old", "sourceId": "/old", "openedAt": 1 }, { "name": "twice", "sourceId": "/twice", "openedAt": 2 },
    ], "later": true });
    let (mut k, changes) = unread(Some(&raw.to_string()));
    // Both are shown at once, and nothing is written over the file
    update(&mut k, ViewSettingsPatch { show_sidebar: Some(false), ..Default::default() });
    update(&mut k, ViewSettingsPatch { show_formulas: Some(true), ..Default::default() });
    run(&mut k, CommandRequest::of::<Add>(file("twice", "/twice", DocumentKind::Word, 8)));
    run(&mut k, CommandRequest::of::<Add>(file("new", "/new", DocumentKind::Pdf, 9)));
    assert_eq!((view(&k).show_sidebar, view(&k).show_formulas), (false, true));
    assert_eq!((stored(&k), changes.all().len()), (Some(raw.to_string()), 2));
    // Reading adds what the file knows
    run(&mut k, CommandRequest::of::<Load>(()));
    // From the file: markup and theme; from the user: the other two
    let expected = ViewSettings {
        show_markup: false,
        app_theme: Some(AppTheme::Light),
        show_sidebar: false,
        show_formulas: true,
        ..DEFAULT_VIEW_SETTINGS
    };
    assert_eq!(view(&k), expected);
    assert_eq!(recent_names(&k), ["new", "twice", "old"]);
    let document = decode_settings(&stored(&k).unwrap()).unwrap();
    assert_eq!((document.view, document.extra["later"].clone()), (expected, json!(true)));
    assert_eq!(document.recents.iter().map(|r| r.opened_at).collect::<Vec<_>>(), [9, 8, 1]);
}

#[test]
fn a_second_read_does_not_undo_changes() {
    let mut k = started(None);
    update(&mut k, ViewSettingsPatch { show_formulas: Some(true), ..Default::default() });
    // As if the store still held an older text
    k.platform.store.set(SETTINGS_KEY, "{}").unwrap();
    run(&mut k, CommandRequest::of::<Load>(()));
    assert!(view(&k).show_formulas);
}

#[test]
fn an_update_without_a_difference_tells_nobody() {
    let (mut k, changes) = unread(Some("{\"view\":{\"appTheme\":\"light\"}}"));
    run(&mut k, CommandRequest::of::<Load>(()));
    let before = changes.all().len();
    // Markup is on by default
    update(&mut k, ViewSettingsPatch { show_markup: Some(true), ..Default::default() });
    assert_eq!(changes.all().len(), before);
    // This one is a change
    update(&mut k, ViewSettingsPatch { show_markup: Some(false), ..Default::default() });
    assert_eq!(changes.all().len(), before + 1);
}

#[test]
fn only_the_app_itself_may_hand_over_a_file_or_a_list() {
    let mut k = started(None);
    for (id, params) in [
        ("settings.loaded", json!({ "raw": "{}", "theme": null })),
        ("settings.saveRecents", json!([])),
        ("recents.restore", json!([])),
    ] {
        // From the control channel, for example
        let result = k.kernel.dispatch(CommandRequest::named(id, params), Origin::Control);
        assert_eq!(result.unwrap_err().kind(), "forbidden", "{id}");
    }
    // An unknown preference is refused, not ignored
    let unknown = CommandRequest::named("settings.update", json!({ "showSidebars": true }));
    assert_eq!(k.kernel.dispatch(unknown, Origin::Control).unwrap_err().kind(), "invalid-params");
}
