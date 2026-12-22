//! A1 references: the edges of the grid.

// Helpers outside #[test] functions unwrap too: a failing unwrap is a failing test
#![allow(clippy::unwrap_used)]

use vd_contracts::CellRange;
use vd_doc_rules::a1::{a1, col_label, parse_a1, parse_col_label, parse_range_ref, range_area, range_contains};

#[test]
fn labels_go_from_a_to_xfd() {
    // Both ways, across each change of length
    for (column, label) in [(0, "A"), (25, "Z"), (26, "AA"), (701, "ZZ"), (702, "AAA"), (16_383, "XFD")] {
        assert_eq!(col_label(column), label);
        assert_eq!(parse_col_label(label), Some(column));
    }
    assert_eq!((parse_col_label("XFE"), parse_col_label(""), parse_col_label("A1")), (None, None, None));
}

#[test]
fn references_stay_inside_the_grid() {
    // Spaces and "$" are allowed; anything past the last row or column is not
    assert_eq!((a1(2, 1), parse_a1(" $b$3 ")), ("B3".to_owned(), Some((2, 1))));
    assert_eq!(parse_a1("XFD1048576"), Some((1_048_575, 16_383)));
    for bad in ["A0", "A1048577", "XFE1", "A", "1", "A1B", "A$", "AAAA1", "A12345678"] {
        assert_eq!(parse_a1(bad), None, "{bad}");
    }
}

#[test]
fn a_range_is_normalised() {
    // Written bottom right first
    let range = parse_range_ref("C3:A1").unwrap();
    assert_eq!(range, CellRange { first_row: 0, first_col: 0, last_row: 2, last_col: 2 });
    assert_eq!((range_area(&range), range_contains(&range, 2, 2), range_contains(&range, 3, 0)), (9, true, false));
    assert_eq!((parse_range_ref("B2").map(|r| range_area(&r)), parse_range_ref("B2:zz")), (Some(1), None));
}
