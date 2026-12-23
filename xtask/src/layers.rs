//! `cargo xtask layers`: the dependency rules of ARCHITECTURE §5, checked on `cargo metadata`.

use serde_json::Value;

/// A dependency edge of one package.
#[derive(Debug, Clone)]
pub struct Dep {
    pub name: String,
    /// A dev-dependency is test code and may depend on anything
    pub dev: bool,
    /// Only there when a cargo feature asks for it
    pub optional: bool,
    /// The cargo features that are turned on in it
    pub features: Vec<String>,
}

/// A workspace package: its name, its folder relative to the workspace root and its dependencies.
#[derive(Debug, Clone)]
pub struct Package {
    pub name: String,
    pub dir: String,
    pub deps: Vec<Dep>,
}

/// UI and window crates that the headless core (L0–L3) never depends on (§5.2 row 1).
const UI_CRATES: &[&str] = &["egui", "eframe", "winit", "wgpu", "muda", "rfd", "arboard"];

/// What the `ui` module of a feature may use on top (§5.1 L4), as optional dependencies.
const FEATURE_UI_CRATES: &[&str] = &["eframe", "vd-ui-kit"];

/// The level of a package, decided by its folder (§5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    Contracts,
    Engine,
    Library,
    Platform,
    Kernel,
    Feature,
    Ui,
    Entry,
    Test,
}

/// Maps a folder to its level; an unknown folder is an error, so a new crate has to be placed on purpose.
fn level_of(dir: &str) -> Option<Level> {
    // Named crates first, then the folder families of Appendix A
    let level = match dir {
        "crates/contracts" => Level::Contracts,
        "crates/platform" => Level::Platform,
        "crates/kernel" => Level::Kernel,
        "crates/ui-kit" | "crates/shell" | "crates/control" => Level::Ui,
        "crates/e2e-client" | "crates/test-support" => Level::Test,
        "xtask" => Level::Entry,
        // Everything else is placed by its top folder
        _ if dir.starts_with("engine/") => Level::Engine,
        _ if dir.starts_with("libs/") => Level::Library,
        _ if dir.starts_with("features/") => Level::Feature,
        _ if dir.starts_with("apps/") || dir.starts_with("tools/") => Level::Entry,
        _ => return None,
    };
    Some(level)
}

/// The engine crates another engine crate may use (§5.4).
fn engine_may_use(name: &str) -> &'static [&'static str] {
    // The graph of §5.4: engine-base imports no kind
    match name {
        // Each kind builds on the base; vector and design also on the PDF display list
        "vd-engine-office" | "vd-engine-pdf" => &["vd-engine-base"],
        "vd-engine-vector" => &["vd-engine-base", "vd-engine-pdf"],
        "vd-engine-design" => &["vd-engine-base", "vd-engine-pdf", "vd-engine-vector"],
        "vd-engine" => &["vd-engine-base", "vd-engine-office", "vd-engine-pdf", "vd-engine-vector", "vd-engine-design"],
        _ => &[],
    }
}

/// The libraries a library may use (§5.3).
fn library_may_use(name: &str) -> &'static [&'static str] {
    // The graph of §5.3
    match name {
        // The leaf libraries first: they use no other library
        "vd-formats" | "vd-doc-rules" | "vd-redact" | "vd-ipc" => &[],
        "vd-paged-view" => &["vd-doc-rules", "vd-formats"],
        "vd-grid-view" | "vd-search" => &["vd-doc-rules"],
        "vd-viewer-model" => &["vd-doc-rules", "vd-formats", "vd-paged-view", "vd-grid-view", "vd-search"],
        _ => &[],
    }
}

/// Third-party crates an engine crate may use: pure crates with the same output everywhere (§19 SD5).
const PURE_CRATES: &[&str] =
    &["miniz_oxide", "ruzstd", "sha1", "sha2", "md-5", "aes", "rc4", "encoding_rs", "indexmap", "libm", "thiserror"];

/// Why `package` may not depend on `dep`, or `None` when the edge is allowed.
fn broken_rule(package: &Package, level: Level, edge: &Dep, dep_level: Option<Level>) -> Option<&'static str> {
    let dep = edge.name.as_str();
    // The `ui` module of a feature draws with these two; without the cargo feature `ui` they are not there
    if level == Level::Feature && edge.optional && FEATURE_UI_CRATES.contains(&dep) {
        return None;
    }
    // A library that turns it on would bring the UI into the headless core
    let turns_ui_on = dep_level == Some(Level::Feature) && edge.features.iter().any(|feature| feature == "ui");
    if turns_ui_on && !package.dir.starts_with("apps/") {
        return Some("only apps/ turns the feature `ui` on (§5.2)");
    }
    let core = matches!(level, Level::Contracts | Level::Engine | Level::Library | Level::Platform | Level::Kernel)
        || level == Level::Feature;
    // The headless core never sees a UI or window crate
    if core && UI_CRATES.contains(&dep) {
        return Some("L0-L3 are headless (§5.2)");
    }
    // Only entry points construct the concrete engine
    if dep == "vd-engine" && level != Level::Entry && level != Level::Test {
        return Some("only apps/, tools/ and tests may depend on vd-engine (P3)");
    }
    // Test support crates are dev-dependencies only
    if dep_level == Some(Level::Test) && level != Level::Test {
        return Some("test crates are dev-dependencies only (§5.1)");
    }
    let name = package.name.as_str();
    let allowed = match level {
        Level::Contracts => dep == "serde" || dep == "thiserror",
        Level::Engine => {
            let shared = dep == "vd-contracts" || dep == "vd-doc-rules" || (dep == "vd-formats" && name == "vd-engine");
            shared || engine_may_use(name).contains(&dep) || PURE_CRATES.contains(&dep)
        }
        // A library may use third-party crates; its workspace edges are L0 and its row of §5.3
        Level::Library => dep_level.is_none() || dep == "vd-contracts" || library_may_use(name).contains(&dep),
        Level::Platform => dep_level.is_none() || dep == "vd-contracts",
        Level::Kernel => dep_level.is_none() || dep == "vd-contracts" || dep == "vd-platform",
        // A feature uses L0, the libraries and the kernel, never another feature or an engine crate
        Level::Feature => !matches!(dep_level, Some(Level::Feature | Level::Engine | Level::Ui | Level::Entry)),
        Level::Ui => !matches!(dep_level, Some(Level::Engine | Level::Entry)),
        Level::Entry | Level::Test => true,
    };
    (!allowed).then_some("not an allowed edge of its level (§5.1, §5.3, §5.4)")
}

/// Every broken rule as `from -> to: reason`.
pub fn check(packages: &[Package]) -> Vec<String> {
    let mut violations = Vec::new();
    for package in packages {
        // A crate outside the known folders cannot be judged, which is itself a violation
        let Some(level) = level_of(&package.dir) else {
            violations.push(format!("{}: folder {} has no level (§5.1)", package.name, package.dir));
            continue;
        };
        for dep in package.deps.iter().filter(|dep| !dep.dev) {
            let dep_level = packages.iter().find(|p| p.name == dep.name).and_then(|p| level_of(&p.dir));
            // Report the edge by name, so the message says exactly which line of which manifest to remove
            if let Some(reason) = broken_rule(package, level, dep, dep_level) {
                violations.push(format!("{} -> {}: {reason}", package.name, dep.name));
            }
        }
    }
    violations
}

/// Reads the workspace packages out of `cargo metadata --no-deps` JSON.
pub fn packages_from_metadata(json: &str) -> Result<Vec<Package>, String> {
    // The workspace root turns manifest paths into crate folders
    let root: Value = serde_json::from_str(json).map_err(|e| format!("cargo metadata is not JSON: {e}"))?;
    let workspace = root["workspace_root"].as_str().ok_or("cargo metadata has no workspace_root")?;
    let text = |value: &Value| value.as_str().map(str::to_owned).ok_or("cargo metadata: a string is missing");
    let mut packages = Vec::new();
    // One entry per workspace member (--no-deps)
    for package in root["packages"].as_array().ok_or("cargo metadata has no packages")? {
        let manifest = text(&package["manifest_path"])?;
        // The folder is the manifest path without the root and without /Cargo.toml
        let dir = std::path::Path::new(&manifest)
            .parent()
            .and_then(|dir| dir.strip_prefix(workspace).ok())
            .map(|dir| dir.to_string_lossy().replace('\\', "/"))
            .ok_or_else(|| format!("{manifest} is outside the workspace"))?;
        let mut deps = Vec::new();
        for dep in package["dependencies"].as_array().ok_or("cargo metadata: no dependencies")? {
            let features = dep["features"].as_array().ok_or("cargo metadata: a dependency has no features")?;
            deps.push(Dep {
                name: text(&dep["name"])?,
                dev: dep["kind"].as_str() == Some("dev"),
                optional: dep["optional"].as_bool() == Some(true),
                features: features.iter().map(text).collect::<Result<_, _>>()?,
            });
        }
        packages.push(Package { name: text(&package["name"])?, dir, deps });
    }
    Ok(packages)
}
