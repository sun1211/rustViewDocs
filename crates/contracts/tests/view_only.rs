//! View-only by construction (ARCHITECTURE §12): no method of the engine contract changes a document.
// Helpers outside #[test] functions unwrap too: a failing unwrap is a failing test
#![allow(clippy::unwrap_used)]

use syn::{Item, TraitItem};

const FORBIDDEN: [&str; 8] = ["save", "write", "export", "set_cell", "insert", "delete", "edit", "lock"];

/// `(trait, method)` of every trait in the contract's engine file.
fn methods() -> Vec<(String, String)> {
    // The source is parsed, so a method is found however it is written
    // Only trait items count: a helper function cannot change a document through a handle
    let file = syn::parse_file(include_str!("../src/engine.rs")).unwrap();
    let traits = file.items.iter().filter_map(|i| if let Item::Trait(t) = i { Some(t) } else { None });
    traits
        .flat_map(|t| {
            t.items.iter().filter_map(move |i| match i {
                TraitItem::Fn(f) => Some((t.ident.to_string(), f.sig.ident.to_string())),
                _ => None,
            })
        })
        .collect()
}

/// A method is a write when its name is a forbidden word or starts with one (`save_as`, `insert_row`).
fn writes(name: &str) -> bool {
    FORBIDDEN.iter().any(|w| name == *w || name.starts_with(&format!("{w}_")))
}

#[test]
fn no_handle_trait_has_a_write_method() {
    let found: Vec<_> = methods().into_iter().filter(|(_, m)| writes(m)).collect();
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn every_handle_trait_was_looked_at() {
    // Guards the test above: it would pass on an empty list
    // A trait added to the contract file is looked at without being listed here
    let traits: std::collections::BTreeSet<String> = methods().into_iter().map(|(t, _)| t).collect();
    for name in [
        "DocumentEngine",
        "HandleBase",
        "PagedHandle",
        "WordHandle",
        "PdfHandle",
        "VectorHandle",
        "DesignHandle",
        "SlideShow",
        "SlidesHandle",
        "SheetHandle",
    ] {
        assert!(traits.contains(name), "{name} not seen: {traits:?}");
    }
}

#[test]
fn write_names_are_recognised() {
    // The names of the step card, and names that only look like them
    for name in ["save", "save_as", "write", "export", "set_cell", "insert_row", "delete", "edit", "lock"] {
        assert!(writes(name), "{name}");
    }
    for name in ["set_view", "selection_rects", "find", "recalc"] {
        assert!(!writes(name), "{name}");
    }
}
