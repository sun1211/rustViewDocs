//! The source checks behind `cargo xtask comments`, `ui-rule`, `assets` and `trace`.

use xtask::{assets, comments, trace, ui_rule};

/// Six body lines and no comment: below the floor of `$SRC` `check-comments.mjs`.
const UNCOMMENTED: &str = "fn f() -> u32 {\n    let a = 1;\n    let b = 2;\n    let c = 3;\n    a + b + c\n}\n";

#[test]
fn a_six_line_function_without_a_comment_is_reported() {
    let found = comments::check(UNCOMMENTED).unwrap();
    assert_eq!(found, vec!["1: fn f: 0 comment lines, needs 1 (6 lines)".to_owned()]);
}

#[test]
fn one_step_comment_satisfies_a_short_function_and_a_url_in_a_string_does_not_count() {
    // The same body with one comment passes
    let commented = UNCOMMENTED.replace("    let a = 1;", "    // The parts\n    let a = 1;");
    assert_eq!(comments::check(&commented).unwrap(), Vec::<String>::new());
    let url = UNCOMMENTED.replace("let a = 1;", "let a = \"http://x\";");
    assert_eq!(comments::check(&url).unwrap().len(), 1);
}

#[test]
fn a_render_branch_that_draws_two_things_is_reported() {
    // Two labels in one branch is a second decision
    let source =
        "fn render_row(ui: &mut Ui, on: bool) {\n    if on {\n        ui.label(1);\n        ui.label(2);\n    }\n}\n";
    let found = ui_rule::check(source).unwrap();
    assert_eq!(found, vec!["2: fn render_row: an if branch must only call one render_* or push one intent".to_owned()]);
}

#[test]
fn render_calls_and_intent_pushes_pass_and_other_functions_are_not_judged() {
    let source = "fn render_row(ui: &mut Ui, v: V, out: &mut Vec<u8>) {\n    match v { V::A => render_a(ui), V::B => out.push(1), V::C => {} }\n}\nfn row_vm(on: bool) -> u8 {\n    if on { 1 } else { 2 }\n}\n";
    assert_eq!(ui_rule::check(source).unwrap(), Vec::<String>::new());
}

#[test]
fn an_asset_without_an_attribution_row_with_its_hash_is_reported() {
    // A throwaway asset folder with one file
    let dir = std::env::temp_dir().join(format!("vd-assets-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("fonts")).unwrap();
    std::fs::write(dir.join("fonts/a.ttf"), b"abc").unwrap();
    // SHA-256 of "abc", from FIPS 180-2
    let hash = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    std::fs::write(dir.join("ATTRIBUTION.md"), "| fonts/a.ttf | wrong |\n").unwrap();
    let (checked, problems) = assets::check(&dir).unwrap();
    assert_eq!((checked, problems.len()), (1, 1));
    std::fs::write(dir.join("ATTRIBUTION.md"), format!("| fonts/a.ttf | OFL-1.1 | {hash} |\n")).unwrap();
    assert_eq!(assets::check(&dir).unwrap(), (1, Vec::new()));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn trace_reads_desktop_ids_and_skips_mobile_ones() {
    let ids = trace::ids_in("[F-DESK-4] x [F-MOB-1] [F-NATIVE-2] [F-UI-02] [F-nope-1] [F-DESK-4]");
    assert_eq!(ids.into_iter().collect::<Vec<_>>(), vec!["F-DESK-4".to_owned(), "F-UI-02".to_owned()]);
}

#[test]
fn the_pinned_source_has_401_desktop_ids() {
    // The 402 of card P0-01 from `$SRC` @ 7ee47e8, without `F-UI-21`: only the shell inside VS Code has it (README §6)
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let ids = trace::source_ids(&root).unwrap();
    assert_eq!((ids.len(), ids.contains("F-UI-21")), (401, false));
}

/// The literal findings of a source, as `line: what`.
fn literals(source: &str) -> Vec<String> {
    let found = ui_rule::check_literals(source).unwrap_or_else(|e| vec![e]);
    found.iter().map(|f| f.split(": take it from").next().unwrap_or_default().to_owned()).collect()
}

#[test]
fn a_widget_with_colour_or_size_literals_is_reported_line_by_line() {
    // Colours: constructor, named constant, macro, hex string
    let source = r##"fn button(ui: &mut Ui) {
    let a = Color32::from_rgb(1, 2, 3);
    let b = Color32::WHITE;
    let c = hex_color!("#fff");
    let d = "#12141C0D";
    ui.add_space(8.0);
    let e = Margin::same(4);
    frame.corner_radius(12).inner_margin(-2);
    let f = CornerRadius { nw: 3, ne: 0, sw: 0, se: 0 };
    let g = vec![vec2(40.0, 0.0)];
    let h = Stroke::new(1.5, Rgba(0xFF00_00FF));
    let i = width + 2.0;
}
"##;
    // Sizes: a float, constructors, methods, a struct, a macro and an added offset
    let size = |line: u8| format!("{line}: a size literal");
    // One finding per literal, so a line may appear twice
    let colour = |line: u8| format!("{line}: a colour literal");
    // The expected lines are those of the sample above
    let wanted = vec![
        colour(2),
        colour(3),
        colour(4),
        colour(5),
        size(6),
        size(7),
        size(8),
        size(8),
        size(9),
        size(10),
        size(11),
        colour(11),
        size(12),
    ];
    assert_eq!(literals(source), wanted);
}

#[test]
fn a_widget_that_takes_its_values_from_the_tokens_passes() {
    let source = "fn button(ui: &mut Ui, theme: AppTheme, rows: &[u8]) {\n    let half = style::VD_BTN.gap().unwrap_or(0.0) / 2.0;\n    let twice = 2.0 * half * 0.5 * 1.0;\n    ui.add_space(theme::SPACE_2);\n    let clear = Color32::TRANSPARENT;\n    let c = Color32::from_rgba_unmultiplied(r, g, b, a);\n    let first = rows.get(1).map(|v| v + 2);\n    let id = \"#header\";\n}\n#[cfg(test)]\nmod tests {\n    const EXPECTED: f32 = 36.0;\n}\n";
    assert_eq!(literals(source), Vec::<String>::new());
}

#[test]
fn only_widget_and_screen_files_are_held_to_the_tokens() {
    // UI crates and feature `ui` modules
    for widget in [
        "crates/ui-kit/src/button.rs",
        "crates/ui-kit/src/icons/mod.rs",
        "crates/shell/src/lib.rs",
        "features/domain/view/src/ui.rs",
        "features/domain/sheet/src/ui/grid.rs",
    ] {
        assert!(ui_rule::is_widget_or_screen(widget), "{widget}");
    }
    // The value tables, curve maths, tests and headless code
    for other in [
        "crates/ui-kit/src/theme/tokens.rs",
        "crates/ui-kit/src/style/rules.rs",
        "crates/ui-kit/src/icons/path.rs",
        "crates/ui-kit/tests/theme.rs",
        "features/domain/view/src/lib.rs",
        "engine/office/src/lib.rs",
    ] {
        assert!(!ui_rule::is_widget_or_screen(other), "{other}");
    }
    // The same literal fails in one place and passes in the other
    let literal = "fn pad() -> f32 {\n    8.0\n}\n";
    assert_eq!(ui_rule::check_file("crates/shell/src/lib.rs", literal).unwrap().len(), 1);
    assert_eq!(ui_rule::check_file("libs/paged-view/src/lib.rs", literal).unwrap(), Vec::<String>::new());
}

#[test]
fn a_key_removed_from_a_rust_catalog_is_reported_by_i18n() {
    // A throwaway workspace with the five catalogs, and a source that has the same
    let root = std::env::temp_dir().join(format!("vd-i18n-{}", std::process::id()));
    let catalog = r#"{"a": "A", "b": "B"}"#;
    std::fs::create_dir_all(root.join(xtask::i18n::RUST_DIR)).unwrap();
    for name in xtask::i18n::CATALOGS {
        std::fs::write(root.join(xtask::i18n::RUST_DIR).join(format!("{name}.json")), catalog).unwrap();
    }
    let source = |path: &str| {
        assert!(path.starts_with(xtask::i18n::SOURCE_DIR), "{path}");
        Ok(catalog.to_owned())
    };
    assert_eq!(xtask::i18n::check(&root, source).unwrap(), (10, Vec::new()));
    std::fs::write(root.join(xtask::i18n::RUST_DIR).join("viewer.json"), r#"{"a": "A"}"#).unwrap();
    assert_eq!(xtask::i18n::check(&root, source).unwrap(), (10, vec!["viewer.b".to_owned()]));
    // So is a source that cannot be read, such as a clone without the history
    assert_eq!(xtask::i18n::check(&root, |_| Err("no history".to_owned())), Err("no history".to_owned()));
    // A catalog that is gone is an error, never an empty list
    std::fs::remove_file(root.join(xtask::i18n::RUST_DIR).join("ui.json")).unwrap();
    assert!(xtask::i18n::check(&root, source).unwrap_err().contains("ui.json"));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_bare_request_for_a_frame_is_reported_and_one_with_a_reason_or_a_time_is_not() {
    // RS3: both forms that draw at once
    let bare = "fn f(ctx: &Context) {\n    ctx.request_repaint();\n    ui.ctx().request_repaint_of(id);\n}\n";
    let found = ui_rule::check_file("crates/shell/src/frame_loop.rs", bare).unwrap();
    let said = |line: u32, name: &str| format!("{line}: a bare {name}(): use ui-kit::repaint, which names the reason");
    assert_eq!(found, vec![said(2, "request_repaint"), said(3, "request_repaint_of")]);
    let with_reason =
        "fn f(ctx: &Context) {\n    repaint(ctx, Reason::Changed);\n    ctx.request_repaint_after(left);\n}\n";
    assert_eq!(ui_rule::check_file("crates/shell/src/frame_loop.rs", with_reason).unwrap(), Vec::<String>::new());
    // Every place that draws is held to it, but the one that names the reasons
    for path in ["crates/ui-kit/src/widgets/a.rs", "features/domain/view/src/ui.rs"] {
        assert_eq!(ui_rule::check_file(path, bare).unwrap().len(), 2, "{path}");
    }
    assert_eq!(ui_rule::check_file("crates/ui-kit/src/repaint.rs", bare).unwrap(), Vec::<String>::new());
}
