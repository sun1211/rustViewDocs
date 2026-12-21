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
fn the_pinned_source_has_402_desktop_ids() {
    // The number card P0-01 expects from `$SRC` @ 7ee47e8
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    assert_eq!(trace::source_ids(&root).unwrap().len(), 402);
}
