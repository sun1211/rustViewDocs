//! The i18n cases of `$SRC` `packages/ui-dom/test/logic.test.ts` and the catalog test of card P5-01.
#![allow(clippy::unwrap_used)]

mod i18n {
    use std::path::{Path, PathBuf};

    use vd_kernel::i18n::{Param, has_message, message_keys, t};

    /// Every key `$SRC` `packages/ui-dom/src` passes to `t("…")` at 7ee47e8: the keys the screens use.
    #[rustfmt::skip]
    const SOURCE_KEYS: &[&str] = &[
    "ui.app-name", "ui.cancel", "ui.cell.address", "ui.cell.collapse", "ui.cell.expand", "ui.cell.formula",
    "ui.cell.read-only", "ui.changed.text", "ui.close", "ui.copied", "ui.dismiss", "ui.embedded.cancelled",
    "ui.embedded.cancelled-hint", "ui.empty.clear-recent", "ui.empty.drop-hint", "ui.empty.filter",
    "ui.empty.filter-none", "ui.empty.recent", "ui.empty.text", "ui.empty.title", "ui.engine.restart",
    "ui.engine.restarted", "ui.engine.stopped", "ui.error.choose", "ui.error.reopen-as-text", "ui.error.retry",
    "ui.error.title", "ui.fit.label", "ui.fit.page", "ui.fit.width", "ui.format.design", "ui.format.excel",
    "ui.format.pdf", "ui.format.powerpoint", "ui.format.vector", "ui.format.word", "ui.fullscreen", "ui.goto.go",
    "ui.info.close-file", "ui.info.format", "ui.info.name", "ui.info.open-files", "ui.info.protected",
    "ui.info.size", "ui.info.title", "ui.info.yes", "ui.large.hint", "ui.large.open", "ui.large.text",
    "ui.large.title", "ui.link.blocked", "ui.link.dead", "ui.link.open", "ui.link.text", "ui.link.where",
    "ui.loading", "ui.more", "ui.more.field-codes", "ui.more.gridlines", "ui.more.layout", "ui.more.markup",
    "ui.more.notes", "ui.more.off", "ui.more.on", "ui.more.paper", "ui.more.properties", "ui.more.recalc",
    "ui.more.reopen-as-text", "ui.more.shortcuts", "ui.more.slide-grid", "ui.more.status", "ui.more.theme",
    "ui.notes.empty", "ui.notes.label", "ui.notify.dismiss", "ui.notify.region", "ui.notify.repeated", "ui.open",
    "ui.open-file", "ui.opening", "ui.outline.empty", "ui.outline.filter", "ui.outline.filter-none",
    "ui.pager.total", "ui.palette.cell", "ui.palette.empty", "ui.palette.empty-content", "ui.palette.failed",
    "ui.palette.group-commands", "ui.palette.group-content", "ui.palette.group-documents",
    "ui.palette.group-recent", "ui.palette.hint", "ui.palette.ignored", "ui.palette.indexing", "ui.palette.label",
    "ui.palette.more", "ui.palette.none", "ui.palette.none-content", "ui.palette.page", "ui.palette.partial",
    "ui.palette.placeholder-all", "ui.palette.placeholder-content", "ui.palette.signal-title",
    "ui.palette.truncated-query", "ui.password.label", "ui.password.text", "ui.password.wrong", "ui.present",
    "ui.recalculated", "ui.recent.today", "ui.recent.yesterday", "ui.reload", "ui.search.close", "ui.search.count",
    "ui.search.in-sheet", "ui.search.label", "ui.search.match-case", "ui.search.next", "ui.search.none",
    "ui.search.placeholder", "ui.search.previous", "ui.search.suggest", "ui.sheet.hidden", "ui.sheet.scroll-left",
    "ui.sheet.scroll-right", "ui.shortcuts.actual", "ui.shortcuts.close-tab", "ui.shortcuts.copy",
    "ui.shortcuts.escape", "ui.shortcuts.first-last", "ui.shortcuts.fit-page", "ui.shortcuts.fit-width",
    "ui.shortcuts.fullscreen", "ui.shortcuts.goto", "ui.shortcuts.grid", "ui.shortcuts.next-hit",
    "ui.shortcuts.notes", "ui.shortcuts.open", "ui.shortcuts.page", "ui.shortcuts.palette", "ui.shortcuts.present",
    "ui.shortcuts.search", "ui.shortcuts.search-all", "ui.shortcuts.sidebar", "ui.shortcuts.switch-tab",
    "ui.shortcuts.title", "ui.shortcuts.zoom", "ui.show.controls", "ui.show.count", "ui.show.exit", "ui.show.next",
    "ui.show.previous", "ui.sidebar-toggle", "ui.slide-grid.label", "ui.stats.average", "ui.stats.count",
    "ui.stats.sum", "ui.status.sheet", "ui.status.zoom", "ui.tab.outline", "ui.tab.thumbs", "ui.tabs.add",
    "ui.tabs.changed", "ui.tabs.close", "ui.tabs.label", "ui.tabs.opening", "ui.thumb.slide", "ui.view-only",
    "ui.view-only-hint", "ui.warnings.ok", "ui.warnings.text", "ui.warnings.title", "ui.zoom.actual", "ui.zoom.in",
    "ui.zoom.level", "ui.zoom.out", "viewer.link-confirm", "viewer.page-of", "viewer.password-title",
    "viewer.slide-of", "warning.fonts-substituted",
    ];

    /// The workspace root.
    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    /// The literal keys of `t("…")` calls in the Rust sources below `dir`.
    fn used_keys(dir: &Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            // Only `src` trees are UI source; tests name unknown keys on purpose
            if path.is_dir() {
                if !path.ends_with("tests") && !path.ends_with("target") {
                    used_keys(&path, found);
                }
            } else if path.extension().is_some_and(|e| e == "rs") {
                // Take the text after each `t("` up to the closing quote
                let text = std::fs::read_to_string(&path).unwrap();
                // A plain text search is enough: keys are written as literals
                for (at, _) in text.match_indices("t(\"") {
                    // The function itself, not another one whose name ends in `t`
                    if text[..at].ends_with(|before: char| before.is_alphanumeric() || before == '_') {
                        continue;
                    }
                    let key = text[at + 3..].split('"').next().unwrap();
                    if ["ui.", "viewer.", "error.", "warning."].iter().any(|p| key.starts_with(p)) {
                        found.push(key.to_owned());
                    }
                }
            }
        }
    }

    // Ported: packages/ui-dom/test/logic.test.ts "[F-UI-01] every message key used in the source exists in the English catalogs"
    #[test]
    fn f_ui_01_every_message_key_used_in_the_source_exists_in_the_english_catalogs() {
        // The literal keys of the v1.0 UI, and of whatever Rust UI source calls `t` so far
        let mut used: Vec<String> = SOURCE_KEYS.iter().map(|k| (*k).to_owned()).collect();
        for top in ["crates", "features", "apps"] {
            used_keys(&root().join(top), &mut used);
        }
        // Report every missing key at once
        let missing: Vec<&String> = used.iter().filter(|k| !has_message(k)).collect();
        assert_eq!(missing, Vec::<&String>::new());
        // Guard against a list that went missing
        assert!(used.len() > 40);
        // Keys the UI builds dynamically are checked from their parts
        for k in [
            "ui.more.layout-continuous",
            "ui.more.layout-single",
            "ui.more.layout-facing",
            "ui.more.theme-light",
            "ui.more.theme-dark",
            "ui.more.paper-light",
            "ui.more.paper-dark",
            "ui.more.paper-sepia",
            "ui.status.mode-continuous",
            "ui.status.mode-single",
            "ui.status.mode-facing",
            "ui.goto.page",
            "ui.goto.slide",
            "ui.goto.cell",
            "ui.goto.cell-placeholder",
            "ui.page.previous",
            "ui.slide.next",
        ] {
            assert!(has_message(k), "{k}");
        }
        // Every warning code core can report has a message
        for code in [
            "image-skipped",
            "object-not-drawn",
            "chart-not-drawn",
            "part-missing",
            "sheet-skipped",
            "pages-truncated",
            "fonts-substituted",
            "effect-not-drawn",
            "feature-not-supported",
            "repaired",
            "font-not-loaded",
        ] {
            assert!(has_message(&format!("warning.{code}")), "warning.{code}");
        }
        // And an unknown key has none, or the checks above would prove nothing
        assert!(!has_message("ui.no-such-key"));
        // The catalogs were loaded, not just a handful of keys
        assert!(message_keys().len() > 100);
    }

    // Ported: packages/ui-dom/test/logic.test.ts "[F-UI-01] fills placeholders and ICU plurals, and shows an unknown key instead of nothing"
    #[test]
    fn f_ui_01_fills_placeholders_and_icu_plurals_and_shows_an_unknown_key_instead_of_nothing() {
        let page = [("page", Param::Int(3)), ("count", Param::Int(24))];
        // Placeholders, then both plural branches
        assert_eq!(t("viewer.page-of", &page), "Page 3 of 24");
        assert_eq!(
            t("warning.fonts-substituted", &[("count", Param::Int(1))]),
            "1 font was replaced with similar fonts."
        );
        assert_eq!(
            t("warning.fonts-substituted", &[("count", Param::Int(3))]),
            "3 fonts were replaced with similar fonts."
        );
        assert_eq!(t("ui.search.count", &[("current", Param::Int(3)), ("total", Param::Int(17))]), "3 of 17");
        // A missing parameter stays visible; an unknown key is returned as is (never a blank label)
        assert_eq!(t("ui.thumb.page", &[]), "Page {n}");
        assert_eq!(t("ui.no-such-key", &[]), "ui.no-such-key");
    }

    // Card P5-01 "Write": every key of the 5 `$SRC` catalogs exists in Rust, with the same text
    #[test]
    fn f_ui_01_every_key_of_the_five_source_catalogs_exists_in_rust() {
        let mut total = 0;
        // Entries per catalog at 7ee47e8
        for (name, count) in [("errors", 17), ("search", 77), ("ui", 188), ("viewer", 15), ("warnings", 11)] {
            let path = root().join(format!("packages/i18n/catalogs/en/{name}.json"));
            let text = std::fs::read_to_string(path).unwrap();
            let catalog: std::collections::BTreeMap<String, String> = serde_json::from_str(&text).unwrap();
            assert_eq!(catalog.len(), count, "{name}");
            for (key, value) in &catalog {
                assert!(has_message(key), "{key}");
                // Without parameters a message with no plural is returned exactly as written
                if !value.contains(", plural,") {
                    assert_eq!(&t(key, &[]), value, "{key}");
                }
            }
            total += catalog.len();
        }
        // The name of the grid, which `$SRC` has in its code (`sheet-viewer.tsx`), and the buttons that stand for the
        // players of the browser (README D9)
        let moved = ["ui.sheet.grid", "ui.show.play-video", "ui.show.play-audio"];
        assert!(moved.iter().all(|key| has_message(key)));
        assert_eq!(message_keys().len(), total + moved.len());
    }

    #[test]
    fn i18n_a_plural_of_zero_or_of_a_missing_count_takes_the_other_branch() {
        let zero = "0 fonts were replaced with similar fonts.";
        assert_eq!(t("warning.fonts-substituted", &[("count", Param::Int(0))]), zero);
        // `$SRC` reads a missing count as 0
        assert_eq!(t("warning.fonts-substituted", &[]), zero);
        assert_eq!(t("ui.palette.indexing", &[("count", Param::Int(1))]), "Reading 1 document…");
        assert_eq!(t("ui.palette.indexing", &[("count", Param::Int(2))]), "Reading 2 documents…");
    }

    #[test]
    fn i18n_a_parameter_value_is_inserted_as_it_is_and_never_read_as_a_placeholder() {
        // A file name is document content: braces, `#` and non-Latin letters stay as typed
        let name = [("name", Param::Text("{name} #1 Báo cáo 报告.docx"))];
        assert_eq!(t("ui.tabs.close", &name), "Close {name} #1 Báo cáo 报告.docx");
        assert_eq!(t("ui.tabs.close", &[("name", Param::Text(""))]), "Close ");
        // Text that looks like a plural is a name too, so the message's own plural is resolved first
        let plural = "{name, plural, one {a} other {b}}.docx";
        assert_eq!(t("ui.tabs.close", &[("name", Param::Text(plural))]), format!("Close {plural}"));
        // A parameter the message does not use changes nothing; an empty message stays empty
        assert_eq!(t("ui.close", &[("name", Param::Text("x"))]), "Close");
        assert_eq!(t("error.cancelled", &[]), "");
        assert_eq!(t("", &[]), "");
    }
}
