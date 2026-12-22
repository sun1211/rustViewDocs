//! Ported from `$SRC` packages/core/test/formats/links-limits.test.ts.

use vd_formats::{LimitOverrides, LimitsProfile, LinkClass, classify_link, limits_for, resolve_limits};

fn class(link: &str) -> &'static str {
    // Only the class is compared, as `$SRC` does
    match classify_link(link) {
        LinkClass::Internal { .. } => "internal",
        LinkClass::External { .. } => "external",
        LinkClass::Blocked { .. } => "blocked",
    }
}

#[test]
fn web_and_mail_links_leave_and_everything_else_is_blocked() {
    // [F-CORE-04] the eleven rows of `$SRC`
    let rows = [
        ("https://a.com/x", "external"),
        ("http://a.b", "external"),
        ("mailto:a@b.c", "external"),
        ("#top", "internal"),
        ("javascript:alert(1)", "blocked"),
        ("file:///etc/passwd", "blocked"),
        ("java\tscript:x", "blocked"),
        ("data:text/html,hi", "blocked"),
        ("relative/path", "blocked"),
        ("https://", "blocked"),
        ("ms-word:ofe|u|x", "blocked"),
    ];
    // The tab inside "java\tscript" must not hide the scheme
    // Each row is checked alone, so a failure names its link
    for (link, expected) in rows {
        assert_eq!(class(link), expected, "{link:?}");
    }
}

#[test]
fn mobile_caps_are_tighter_than_desktop() {
    // [F-CORE-03]
    let (desktop, mobile) = (limits_for(LimitsProfile::Desktop), limits_for(LimitsProfile::Mobile));
    assert!(mobile.max_file_bytes < desktop.max_file_bytes);
    assert!(mobile.max_bitmap_side < desktop.max_bitmap_side);
    assert!(mobile.max_cell_window < desktop.max_cell_window);
}

#[test]
fn ignores_overrides_that_would_disable_a_check() {
    // [F-CORE-03] zero and NaN change nothing; a valid tightening applies
    let desktop = limits_for(LimitsProfile::Desktop);
    let overrides = LimitOverrides {
        max_pages: Some(0.0),
        max_file_bytes: Some(f64::NAN),
        max_cell_window: Some(10.0),
        ..LimitOverrides::default()
    };
    // One bad value of each sort beside one good one
    let resolved = resolve_limits(desktop, &overrides);
    assert_eq!(
        (resolved.max_pages, resolved.max_file_bytes, resolved.max_cell_window),
        (desktop.max_pages, desktop.max_file_bytes, 10)
    );
    // A fraction below one must not turn into "no limit"
    assert_eq!(
        resolve_limits(desktop, &LimitOverrides { max_xml_depth: Some(0.5), ..LimitOverrides::default() })
            .max_xml_depth,
        1
    );
}
