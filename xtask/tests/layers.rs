//! `cargo xtask layers` (ARCHITECTURE §5): forbidden dependency edges are named, allowed ones pass.

use xtask::layers::{Dep, Package, check};

/// A package in `dir` with normal dependencies.
fn package(name: &str, dir: &str, deps: &[&str]) -> Package {
    let deps = deps.iter().map(|d| Dep { name: (*d).to_owned(), dev: false }).collect();
    Package { name: name.to_owned(), dir: dir.to_owned(), deps }
}

/// The workspace folders the fixtures need, plus one edge under test.
fn fixture(from: &str, to: &str) -> Vec<Package> {
    // Only the folders matter to the rules; the dependencies are the real edges of the design
    let mut packages = vec![
        package("vd-contracts", "crates/contracts", &["serde"]),
        package("vd-engine-base", "engine/base", &["vd-contracts"]),
        package("vd-engine", "engine/engine", &["vd-engine-base"]),
        package("vd-feature-view", "features/domain/view", &["vd-contracts"]),
        package("vd-feature-render", "features/domain/render", &[]),
        package("vd-kernel", "crates/kernel", &["vd-contracts"]),
        package("viewdocs", "apps/viewdocs", &["vd-engine"]),
    ];
    let mut added = 0;
    for source in packages.iter_mut().filter(|p| p.name == from) {
        source.deps.push(Dep { name: to.to_owned(), dev: false });
        added += 1;
    }
    // A misspelt fixture name would make the test check nothing
    // Exactly one source package matched
    assert_eq!(added, 1, "no fixture package {from}");
    packages
}

/// The single violation of the fixture with the edge `from -> to`.
fn violation(from: &str, to: &str) -> String {
    let found = check(&fixture(from, to));
    assert_eq!(found.len(), 1, "{found:?}");
    found.into_iter().next().unwrap_or_default()
}

#[test]
fn an_engine_crate_may_not_depend_on_egui() {
    assert!(violation("vd-engine-base", "egui").starts_with("vd-engine-base -> egui:"));
}

#[test]
fn a_feature_may_not_depend_on_the_concrete_engine() {
    assert!(violation("vd-feature-view", "vd-engine").starts_with("vd-feature-view -> vd-engine:"));
}

#[test]
fn a_feature_may_not_depend_on_another_feature() {
    assert!(violation("vd-feature-view", "vd-feature-render").starts_with("vd-feature-view -> vd-feature-render:"));
}

#[test]
fn contracts_take_only_serde_and_thiserror() {
    assert!(violation("vd-contracts", "serde_json").starts_with("vd-contracts -> serde_json:"));
}

#[test]
fn allowed_edges_pass() {
    // The kernel on contracts, a feature on the kernel, and the app on the engine are all in §5.1
    assert_eq!(check(&fixture("vd-feature-view", "vd-kernel")), Vec::<String>::new());
}

#[test]
fn a_dev_dependency_is_test_code_and_passes() {
    let mut packages = fixture("vd-feature-view", "vd-kernel");
    packages[3].deps.push(Dep { name: "vd-engine".to_owned(), dev: true });
    assert_eq!(check(&packages), Vec::<String>::new());
}

#[test]
fn a_crate_in_an_unknown_folder_is_reported() {
    let found = check(&[package("vd-x", "somewhere/x", &[])]);
    assert_eq!(found, vec!["vd-x: folder somewhere/x has no level (§5.1)".to_owned()]);
}
