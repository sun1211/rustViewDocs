//! The command palette and the search keys.

#[path = "common/keys.rs"]
mod press;
#[path = "common/translate.rs"]
mod translate;

use press::{ctrl, key, meta, word};
use std::collections::BTreeMap;
use translate::t;
use vd_contracts::*;
use vd_viewer_model::capabilities::{PlatformCapabilities, Support, ViewerFeature};
use vd_viewer_model::keys::{Command, KeyContext, KeyPress, command_for_key};
use vd_viewer_model::palette::*;
use vd_viewer_model::recents::filter_recent_files;

fn doc(id: &str, name: &str, kind: DocumentKind) -> PaletteDocument {
    PaletteDocument { id: id.to_owned(), name: name.to_owned(), kind }
}

/// A lease passage on page 2 with "invoice" marked.
fn hit() -> SearchHit {
    // A body hit of a Word document
    // found by the lexical signal
    // with one mark
    SearchHit {
        id: "d1#0".into(),
        doc_id: "d1".into(),
        doc_name: "Lease.docx".into(),
        doc_kind: DocumentKind::Word,
        location: ChunkLocation::Page { index: 1 },
        part: ChunkPart::Body,
        title: None,
        score: 0.03,
        ranks: BTreeMap::from([(SearchSignal::Lexical, 1)]),
        matched_by: vec![SearchSignal::Lexical],
        snippet: Snippet {
            text: "Late invoice fee applies".into(),
            marks: vec![TextRange { start: 5, end: 12 }],
            cut_before: false,
            cut_after: false,
        },
    }
}

fn context() -> CommandContext<'static> {
    // Not embedded, capabilities unknown
    // One Word document in a window that can go full screen
    CommandContext {
        kind: Some(DocumentKind::Word),
        document_count: 1,
        capabilities: None,
        can_fullscreen: true,
        embedded: false,
    }
}

fn ids(context: CommandContext<'_>) -> Vec<&'static str> {
    command_entries(&context, &t).iter().map(|e| e.value).collect()
}

fn has_all(list: &[&str], wanted: &[&str]) -> bool {
    wanted.iter().all(|w| list.contains(w))
}

// Ported: ui-dom/test/search-logic.test.ts "[F-SEARCH-17] offers only the commands that apply: with no document, per kind, per tab count and per platform"
#[test]
fn f_search_17_offers_only_the_commands_that_apply() {
    let of = |kind| ids(CommandContext { kind, ..context() });
    // Nothing open
    assert_eq!(
        ids(CommandContext { kind: None, document_count: 0, ..context() }),
        ["open", "shortcuts", "theme-light", "theme-dark"]
    );
    let word = ids(context());
    assert!(has_all(
        &word,
        &["search", "search-all", "goto", "zoom-in", "fit-width", "fit-page", "properties", "fullscreen"]
    ));
    assert!(!word.contains(&"present") && !word.contains(&"next-tab"));
    // Slides add the show, notes and grid; sheets have no fit modes
    assert!(has_all(&of(Some(DocumentKind::Slides)), &["present", "toggle-notes", "toggle-grid"]));
    assert!(!of(Some(DocumentKind::Sheet)).contains(&"fit-width"));
    assert!(has_all(&ids(CommandContext { document_count: 3, ..context() }), &["next-tab", "previous-tab"]));
    assert!(!ids(CommandContext { can_fullscreen: false, ..context() }).contains(&"fullscreen"));
    // A platform without the slide show does not offer it
    let none: PlatformCapabilities = [(ViewerFeature::SlidesShow, Support::None)].into_iter().collect();
    let slides = CommandContext { kind: Some(DocumentKind::Slides), capabilities: Some(&none), ..context() };
    assert!(!ids(slides).contains(&"present"));
}

// Ported: ui-dom/test/search-logic.test.ts "[F-SEARCH-17] gives every command a unique id, a title and keywords in the catalog"
#[test]
fn f_search_17_gives_every_command_a_unique_id_title_and_keywords() {
    // No id twice
    // Each has both catalog entries
    let all = command_ids();
    assert_eq!(all.iter().collect::<std::collections::HashSet<_>>().len(), all.len());
    for id in all {
        assert!(vd_kernel::i18n::has_message(&format!("ui.command.{id}")), "{id}");
        assert!(vd_kernel::i18n::has_message(&format!("ui.command.{id}-keywords")), "{id}");
    }
    // The dynamic keys of the palette
    for k in [
        "ui.palette.signal-exact",
        "ui.palette.signal-lexical",
        "ui.palette.signal-approximate",
        "ui.palette.slide-notes",
        "ui.palette.slide-comment",
        "ui.palette.page",
        "ui.palette.cell",
    ] {
        assert!(vd_kernel::i18n::has_message(k), "{k}");
    }
}

fn documents() -> Vec<PaletteDocument> {
    vec![doc("d1", "Lease.docx", DocumentKind::Word), doc("d2", "Budget.xlsx", DocumentKind::Sheet)]
}

fn recents() -> Vec<RecentFile> {
    // A Word file and a slide deck
    // Newest first
    let recent = |name: &str, id: &str, kind, opened_at| RecentFile {
        name: name.into(),
        source_id: id.into(),
        kind: Some(kind),
        opened_at,
    };
    vec![recent("Old lease.docx", "r1", DocumentKind::Word, 3), recent("Roadmap.pptx", "r2", DocumentKind::Slides, 2)]
}

/// The sections for a query with the two documents (d2 shown) and recents.
fn sections(mode: PaletteMode, query: &str, hits: &[SearchHit]) -> Vec<PaletteSection> {
    // Two documents are open
    let (documents, recents) = (documents(), recents());
    let commands = CommandContext { document_count: 2, ..context() };
    let input =
        PaletteInput { mode, query, documents: &documents, active_id: Some("d2"), recents: &recents, commands, hits };
    build_sections(&input, &t)
}

fn groups(sections: &[PaletteSection]) -> Vec<PaletteGroup> {
    sections.iter().map(|s| s.group).collect()
}

fn titles(section: &PaletteSection) -> Vec<&str> {
    section.rows.iter().map(|r| r.title.as_str()).collect()
}

// Ported: ui-dom/test/search-logic.test.ts "[F-SEARCH-17] shows a short default list before anything is typed: useful commands, the shown document first, recent files"
#[test]
fn f_search_17_shows_a_short_default_list_before_anything_is_typed() {
    // At most five commands
    use PaletteGroup::*;
    let got = sections(PaletteMode::All, "", &[]);
    assert_eq!(groups(&got), [Commands, Documents, Recent]);
    let commands = titles(&got[0]);
    assert!(commands.contains(&t("ui.command.open", &[]).as_str()), "{commands:?}");
    assert!(commands.len() <= 5);
    assert_eq!(titles(&got[1]), ["Budget.xlsx", "Lease.docx"]);
    assert_eq!(titles(&got[2]), ["Old lease.docx", "Roadmap.pptx"]);
    // What the component needs
    let first = &got[0].rows[0];
    assert_eq!(
        (first.group, &first.action, first.shortcut),
        (Commands, &PaletteAction::Command(Command::Open), Some("Ctrl/⌘ O"))
    );
    let shown = &got[1].rows[0];
    assert_eq!((shown.icon, &shown.action), ("sheet", &PaletteAction::Activate { doc_id: "d2".into() }));
}

// Ported: ui-dom/test/search-logic.test.ts "[F-SEARCH-17] ranks every list with the search engine: typos, word starts and titles, per group"
#[test]
fn f_search_17_ranks_every_list_with_the_search_engine() {
    // The match is marked in the title
    let typed = sections(PaletteMode::All, "leas", &[]);
    assert_eq!(groups(&typed), [PaletteGroup::Documents, PaletteGroup::Recent]);
    let first = &typed[0].rows[0];
    assert_eq!((first.title.as_str(), &first.title_marks[..]), ("Lease.docx", &[TextRange { start: 0, end: 5 }][..]));
    // A typo of a command word
    let zoom = sections(PaletteMode::All, "zoon", &[]);
    assert!(zoom[0].rows.iter().any(|r| r.action == PaletteAction::Command(Command::ZoomIn)));
    assert_eq!(sections(PaletteMode::All, "qqqqq", &[]), []);
}

// Ported: ui-dom/test/search-logic.test.ts "[F-SEARCH-17] adds content hits after the other groups, and shows only hits in the content palette"
#[test]
fn f_search_17_adds_content_hits_after_the_other_groups() {
    // A second hit, in a sheet cell
    // The content palette ignores commands
    let cell = SearchHit {
        id: "d2#4".into(),
        doc_id: "d2".into(),
        doc_name: "Budget.xlsx".into(),
        doc_kind: DocumentKind::Sheet,
        location: ChunkLocation::Cell { sheet: 0, row: 6, col: 1 },
        title: Some("Totals".into()),
        ..hit()
    };
    let hits = [hit(), cell];
    let all = sections(PaletteMode::All, "invoice", &hits);
    let last = all.last().expect("sections");
    assert_eq!(last.group, PaletteGroup::Content);
    let details: Vec<_> = last.rows.iter().map(|r| r.detail.as_deref()).collect();
    assert_eq!(details, [Some("Page 2"), Some("Totals, B7")]);
    // Old hits are not shown before anything is typed
    assert!(!groups(&sections(PaletteMode::All, "", &hits)).contains(&PaletteGroup::Content));
    assert_eq!(groups(&sections(PaletteMode::Content, "invoice", &hits)), [PaletteGroup::Content]);
    assert_eq!(sections(PaletteMode::Content, "", &[]), []);
    assert_eq!(flatten_sections(&all).len(), all.iter().map(|s| s.rows.len()).sum::<usize>());
}

// Ported: ui-dom/test/search-logic.test.ts "[F-SEARCH-17] says where a hit is, in words, and what choosing it asks for"
#[test]
fn f_search_17_says_where_a_hit_is_and_what_choosing_it_asks_for() {
    // Pages and slides are counted from 1
    // The first mark is the find query
    // A hit without marks gives none
    let slide = |index, part| SearchHit {
        doc_kind: DocumentKind::Slides,
        location: ChunkLocation::Slide { index },
        part,
        ..hit()
    };
    let label = |h: &SearchHit| location_label(h, &t);
    assert_eq!(label(&hit()), "Page 2");
    assert_eq!(label(&slide(4, ChunkPart::Body)), "Slide 5");
    assert_eq!(label(&slide(4, ChunkPart::Notes)), "Slide 5, notes");
    assert_eq!(label(&slide(0, ChunkPart::Comment)), "Slide 1, comment");
    // A sheet name that looks like a key stays text
    let cell = SearchHit {
        doc_kind: DocumentKind::Sheet,
        location: ChunkLocation::Cell { sheet: 0, row: 2, col: 27 },
        title: Some("ui.palette.page".into()),
        ..hit()
    };
    assert_eq!(label(&cell), "ui.palette.page, AB3");
    assert_eq!(find_query_for(&hit()), "invoice");
    assert_eq!(
        pending_find_for(&hit()),
        PendingFind { query: "invoice".into(), location: ChunkLocation::Page { index: 1 } }
    );
    let mut bare = hit();
    bare.snippet.marks.clear();
    assert_eq!(find_query_for(&bare), "");
    let row = hit_row(&hit(), &t);
    assert_eq!((row.group, row.icon, row.title.as_str()), (PaletteGroup::Content, "file", "Lease.docx"));
    assert_eq!(row.signals, [SearchSignal::Lexical]);
    assert_eq!(row.action, PaletteAction::Hit(Box::new(hit())));
}

// Ported: ui-dom/test/search-logic.test.ts "[F-SEARCH-17] cuts text into marked and plain pieces without ever producing markup, and moves the highlight with wrap-around"
#[test]
fn f_search_17_cuts_marked_pieces_and_wraps_the_highlight() {
    // Text is cut, never interpreted
    let part = |text: &str, marked| TextPart { text: text.to_owned(), marked };
    let range = |start, end| TextRange { start, end };
    assert_eq!(
        text_parts("Late invoice fee", &[range(5, 12)]),
        [part("Late ", false), part("invoice", true), part(" fee", false)]
    );
    // Bad ranges are clamped
    let joined: String = text_parts("abc", &[range(2, 99), range(0, 1)]).into_iter().map(|p| p.text).collect();
    assert_eq!(joined, "abc");
    assert_eq!(text_parts("<b>x</b>", &[]), [part("<b>x</b>", false)]);
    assert_eq!(text_parts("", &[]), []);
    assert_eq!(move_active(2, 1, 3), 0);
    assert_eq!(move_active(0, -1, 3), 2);
    assert_eq!(move_active(1, 1, 3), 2);
    assert_eq!(move_active(5, 1, 0), 0);
}

// Ported: ui-dom/test/search-logic.test.ts "[F-SEARCH-17] lists the notes under the palette: a failure, progress, limits, a cut query and parts not understood"
#[test]
fn f_search_17_lists_the_notes_under_the_palette() {
    // One note at a time
    // A failure and a cut query together
    // A truncated index
    let base = SearchStatus::default();
    let lines = |s: SearchStatus<'_>| status_lines(&s, &t);
    assert_eq!(lines(base), Vec::<String>::new());
    assert_eq!(lines(SearchStatus { pending: 1, ..base }), ["Reading 1 document…"]);
    assert_eq!(lines(SearchStatus { pending: 3, ..base }), ["Reading 3 documents…"]);
    let ignored = ["kind:nope".to_owned()];
    let failed = SearchStatus { failed: true, truncated_query: true, ignored: &ignored, ..base };
    assert_eq!(
        lines(failed),
        [t("ui.palette.failed", &[]), t("ui.palette.truncated-query", &[]), "Not understood: kind:nope".to_owned()]
    );
    let cut = [DocumentCoverage {
        doc_id: "d1".into(),
        name: "a.docx".into(),
        state: IndexState::Ready,
        done: 3,
        total: 3,
        chunks: 2,
        truncated: true,
    }];
    assert_eq!(lines(SearchStatus { coverage: &cut, ..base }), [t("ui.palette.partial", &[])]);
}

// Ported: ui-dom/test/search-logic.test.ts "[F-SEARCH-17] filters the recent files with the same engine and keeps two files of one name apart"
#[test]
fn f_search_17_filters_recent_files_and_keeps_same_names_apart() {
    // A blank query is the list itself
    // Two files share a name
    // The source id keeps them apart
    let recent = |name: &str, id: &str, kind| RecentFile {
        name: name.into(),
        source_id: id.into(),
        kind: Some(kind),
        opened_at: 0,
    };
    let list = [
        recent("Budget 2026.xlsx", "a", DocumentKind::Sheet),
        recent("Lease.docx", "b", DocumentKind::Word),
        recent("Lease.docx", "c", DocumentKind::Word),
    ];
    let found = |query| filter_recent_files(&list, query).into_iter().map(|r| r.source_id).collect::<Vec<_>>();
    assert_eq!(filter_recent_files(&list, ""), list);
    assert_eq!(found("budgt"), ["a"]);
    assert_eq!(found("lease"), ["b", "c"]);
    assert_eq!(found("zzzz"), Vec::<String>::new());
}

// Ported: ui-dom/test/search-logic.test.ts "[F-SEARCH-18] Ctrl/Cmd+K is the palette, Ctrl/Cmd+Shift+F searches all documents, plain Ctrl/Cmd+F still finds in this one"
#[test]
fn f_search_18_palette_and_search_all_keys() {
    // Shift changes F, not K
    let shifted = |p: KeyPress<'static>| KeyPress { shift: true, ..p };
    for make in [ctrl, meta] {
        assert_eq!(command_for_key(&make("k"), &word()), Some(Command::Palette));
        assert_eq!(command_for_key(&shifted(make("K")), &word()), Some(Command::Palette));
        assert_eq!(command_for_key(&make("f"), &word()), Some(Command::Search));
        assert_eq!(command_for_key(&shifted(make("F")), &word()), Some(Command::SearchAll));
    }
    // From a text field with no document; not past a modal; a plain k is nothing
    assert_eq!(command_for_key(&ctrl("k"), &KeyContext { typing: true, kind: None, ..word() }), Some(Command::Palette));
    assert_eq!(command_for_key(&ctrl("k"), &KeyContext { modal: true, ..word() }), None);
    assert_eq!(command_for_key(&key("k"), &word()), None);
}
