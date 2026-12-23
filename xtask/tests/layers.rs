//! `cargo xtask layers` (ARCHITECTURE §5): forbidden dependency edges are named, allowed ones pass.

use xtask::layers::{Dep, Package, check};

/// A package in `dir` with normal dependencies.
fn package(name: &str, dir: &str, deps: &[&str]) -> Package {
    let deps =
        deps.iter().map(|d| Dep { name: (*d).to_owned(), dev: false, optional: false, features: Vec::new() }).collect();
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
        source.deps.push(Dep { name: to.to_owned(), dev: false, optional: false, features: Vec::new() });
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
    packages[3].deps.push(Dep { name: "vd-engine".to_owned(), dev: true, optional: false, features: Vec::new() });
    assert_eq!(check(&packages), Vec::<String>::new());
}

#[test]
fn a_crate_in_an_unknown_folder_is_reported() {
    let found = check(&[package("vd-x", "somewhere/x", &[])]);
    assert_eq!(found, vec!["vd-x: folder somewhere/x has no level (§5.1)".to_owned()]);
}

/// The workspace of the fixtures with one more dependency of `vd-feature-view`.
fn view_with(dep: Dep) -> Vec<String> {
    // The feature is the fourth package of the fixture
    let mut packages = fixture("vd-feature-view", "vd-contracts");
    packages.push(package("vd-ui-kit", "crates/ui-kit", &[]));
    packages[3].deps.push(dep);
    check(&packages)
}

#[test]
fn a_feature_may_have_the_ui_crates_only_as_optional_dependencies() {
    // Without `optional` the headless core would draw
    for (name, reason) in [("eframe", "L0-L3 are headless (§5.2)"), ("vd-ui-kit", "")] {
        let dep = |optional| Dep { name: name.to_owned(), dev: false, optional, features: Vec::new() };
        assert_eq!(view_with(dep(true)), Vec::<String>::new());
        let found = view_with(dep(false));
        assert_eq!(found.len(), 1, "{name}: {found:?}");
        assert!(found[0].starts_with(&format!("vd-feature-view -> {name}: {reason}")), "{found:?}");
    }
    // Being optional excuses nothing else
    let engine = Dep { name: "vd-engine".to_owned(), dev: false, optional: true, features: Vec::new() };
    assert_eq!(view_with(engine).len(), 1);
    // No other core crate may have them, optional or not
    let mut packages = fixture("vd-kernel", "vd-contracts");
    let kernel = packages.iter_mut().find(|package| package.name == "vd-kernel").unwrap();
    kernel.deps.push(Dep { name: "eframe".to_owned(), dev: false, optional: true, features: Vec::new() });
    assert_eq!(check(&packages), vec!["vd-kernel -> eframe: L0-L3 are headless (§5.2)"]);
}

#[test]
fn only_the_app_turns_the_screens_of_a_feature_on() {
    let ui =
        || Dep { name: "vd-feature-view".to_owned(), dev: false, optional: false, features: vec!["ui".to_owned()] };
    // The shell may use a feature, but not switch its screens on for everyone
    let mut packages = fixture("vd-feature-view", "vd-contracts");
    packages.push(package("vd-shell", "crates/shell", &[]));
    packages[7].deps.push(ui());
    assert_eq!(check(&packages), vec!["vd-shell -> vd-feature-view: only apps/ turns the feature `ui` on (§5.2)"]);
    // The app may
    packages[7].deps.clear();
    packages[6].deps.push(ui());
    assert_eq!(check(&packages), Vec::<String>::new());
}

#[test]
fn cargo_metadata_tells_optional_dependencies_and_their_features() {
    // As `cargo metadata` writes it
    let json = r#"{"workspace_root":"/w","packages":[{"name":"a","manifest_path":"/w/crates/ui-kit/Cargo.toml",
        "dependencies":[{"name":"b","kind":null,"optional":true,"features":["ui","x"]},
                        {"name":"c","kind":"dev","optional":false,"features":[]}]}]}"#;
    let packages = xtask::layers::packages_from_metadata(json).unwrap();
    // Name, dev, optional, number of features
    let deps: Vec<_> =
        packages[0].deps.iter().map(|d| (d.name.as_str(), d.dev, d.optional, d.features.len())).collect();
    assert_eq!(deps, vec![("b", false, true, 2), ("c", true, false, 0)]);
}
