//! `--grep`: the patterns of the cards choose the tests that they name, and no others.

use vd_e2e_client::texts_of;

#[test]
fn a_pattern_stands_for_each_test_id_in_it() {
    // From card P6-01
    let ids = ["20", "21", "22", "23", "24", "28", "29", "35", "36", "37", "38", "39", "31"];
    let found = texts_of("F-DESK-(2[0-489]|3[15-9])");
    assert_eq!(found.len(), ids.len(), "{found:?}");
    assert!(ids.iter().all(|id| found.contains(&format!("f-desk-{id}"))), "{found:?}");
    // One id that is whole, beside a group: card P6-03
    assert_eq!(texts_of("F-(0|1[05])"), ["f-0", "f-10", "f-15"]);
}

#[test]
fn a_plain_text_stands_for_itself() {
    assert_eq!(texts_of("Go to a page"), ["go to a page"]);
    // A dash at the end is a character, and a bracket that never closes ends with the text
    assert_eq!(texts_of("x[a-]"), ["xa", "x-"]);
    assert_eq!(texts_of("(a|b"), ["a", "b"]);
}
