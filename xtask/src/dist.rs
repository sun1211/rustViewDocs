//! `cargo xtask dist`: what the installer is made of. `cargo packager` (ARCHITECTURE SD8) does the packing.
// Ported: $SRC apps/desktop/scripts/package.mjs

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use vd_contracts::DocumentKind;
use vd_formats::SUPPORTED_FORMATS;

/// Plain text, web pages and tables of text keep their own programs: a viewer must not stand in front of an editor. They
/// still open through the dialog, a drop or "Open with".
const NOT_ASSOCIATED: [&str; 6] = ["txt", "md", "html", "htm", "csv", "tsv"];
/// Under this name the installer of v1.0 is in the list of installed apps (made by electron-builder from the app id).
const V1_KEY: &str = "c27a6551-4580-5e62-a2b9-6758f3f2cf9e";
pub const APP_ID: &str = "app.viewdocs.desktop";

/// The kinds of document, the class of their files in Windows and the name that Explorer shows. v1.0 had names for the
/// first three only, the others were "undefined".
const KINDS: [(DocumentKind, &str, &str); 6] = [
    (DocumentKind::Word, "ViewDocs.Document", "Document"),
    (DocumentKind::Sheet, "ViewDocs.Spreadsheet", "Spreadsheet"),
    (DocumentKind::Slides, "ViewDocs.Presentation", "Presentation"),
    (DocumentKind::Pdf, "ViewDocs.Pdf", "PDF document"),
    (DocumentKind::Vector, "ViewDocs.Drawing", "Vector drawing"),
    (DocumentKind::Design, "ViewDocs.Design", "Design file"),
];

/// The file types that a double click opens in the app, from the format table.
fn associations() -> Vec<Value> {
    // Those of other programs are left to them
    let is_ours = |ext: &str| !NOT_ASSOCIATED.contains(&ext);
    let kinds = KINDS.iter().map(|(kind, class, name)| {
        // Without those that the app refuses to open
        let formats = SUPPORTED_FORMATS.iter().filter(|format| format.kind == *kind && format.openable);
        let extensions: Vec<&str> = formats.map(|format| format.ext).filter(|ext| is_ours(ext)).collect();
        json!({ "extensions": extensions, "name": class, "description": name, "role": "viewer" })
    });
    kinds.collect()
}

/// Takes v1.0 away before the new files are written, so one entry stays in the list of installed apps. Its uninstaller
/// leaves settings and recent files where they are.
fn removal_of_v1() -> String {
    // Nothing to do where v1.0 is not installed, or its folder is gone already.
    // `_?=` makes it stay where it is, or it would go on in the background from a copy; then it cannot delete itself.
    // Two entries would be worse than none: when it does not go, nothing is installed.
    format!(
        r#"Section "-RemoveV1"
  ReadRegStr $R0 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\{V1_KEY}" "UninstallString"
  ReadRegStr $R1 HKCU "Software\{V1_KEY}" "InstallLocation"
  StrCmp $R0 "" done
  StrCmp $R1 "" done
  IfFileExists "$R1\Uninstall ViewDocs.exe" 0 done
  ExecWait '"$R1\Uninstall ViewDocs.exe" /currentuser /S _?=$R1' $R2
  IntCmp $R2 0 removed
  Abort "ViewDocs 1.0 could not be removed. Close it and try again."
  removed:
  Delete "$R1\Uninstall ViewDocs.exe"
  RMDir "$R1"
  done:
SectionEnd
"#
    )
}

/// What lies beside the program, and where: the fonts for documents with their licences. The app has no others.
#[must_use]
pub fn files(root: &Path) -> Vec<(PathBuf, String)> {
    let fonts = root.join("assets").join("fonts");
    // Those of the window are inside the program, and only their licence is needed
    let kept = [("files", "fonts/files"), ("licenses", "fonts/licenses"), ("manifest.json", "fonts/manifest.json")];
    let inter = (fonts.join("inter").join("LICENSE.txt"), "fonts/licenses/Inter-OFL.txt".to_owned());
    kept.into_iter().map(|(from, to)| (fonts.join(from), to.to_owned())).chain([inter]).collect()
}

/// The settings for `cargo packager`: a Windows installer for one user, who chooses the folder, as in v1.0.
#[must_use]
pub fn config(root: &Path, binaries: &Path, out: &Path, licences: &Path, version: &str) -> Value {
    let icon = root.join("assets/icons/app.ico");
    let mut resources = vec![json!({ "src": licences, "target": "THIRD-PARTY-LICENSES.txt" })];
    resources.extend(files(root).into_iter().map(|(from, to)| json!({ "src": from, "target": to })));
    json!({
        // Names as in v1.0, so that Windows takes it for the same app
        // Without a name the packer looks for a package beside this file, and fails
        "name": "viewdocs",
        "productName": "ViewDocs",
        "version": version,
        "identifier": APP_ID,
        "publisher": "ViewDocs",
        "description": "Read-only viewer for documents",
        "homepage": "https://github.com/sun1211/viewdocs",
        // What goes in: the program, its fonts, and the licences of what it is made of
        "binariesDir": binaries,
        "binaries": [{ "path": "viewdocs", "main": true }],
        "resources": resources,
        // One installer, with the file types that a double click opens
        "outDir": out,
        "formats": ["nsis"],
        "icons": [icon],
        "fileAssociations": associations(),
        "nsis": { "installMode": "currentUser", "installerIcon": icon, "preinstallSection": removal_of_v1() },
    })
}

/// What cargo needs so that no path of this computer gets into the program: messages about faults name source files, and
/// those lie in the home folder of whoever builds.
#[must_use]
pub fn build_flags(home: &str, root: &Path) -> String {
    let remap = |from: &str, to: &str| format!("'--remap-path-prefix={from}={to}'");
    let flags = [
        remap(home, "home"),
        // The last one that fits counts, and the project may lie in the home folder
        remap(&root.to_string_lossy(), "viewdocs"),
        // The name of the file with the debug symbols, without its folder
        "'-Clink-arg=/PDBALTPATH:%_PDB%'".to_owned(),
    ];
    format!("build.rustflags=[{}]", flags.join(", "))
}

/// Whether the program names a folder of this computer, written with either kind of slash.
#[must_use]
pub fn names_folder(program: &[u8], folder: &str) -> bool {
    let forms = [folder.replace('/', "\\"), folder.replace('\\', "/")];
    // An empty name would be found everywhere
    forms.iter().any(|form| !form.is_empty() && program.windows(form.len()).any(|part| part == form.as_bytes()))
}

/// The packages of the shipped program that others wrote: everything `viewdocs` needs to run, by `cargo metadata`.
fn packages(metadata: &Value) -> Result<BTreeMap<String, &Value>, String> {
    let list = |value: &'_ Value| value.as_array().cloned().unwrap_or_default();
    let nodes: BTreeMap<String, Value> =
        list(&metadata["resolve"]["nodes"]).into_iter().map(|node| (text(&node["id"]), node)).collect();
    let all = metadata["packages"].as_array().ok_or("no packages")?;
    let app = all.iter().find(|package| package["name"] == "viewdocs").ok_or("no app")?;
    // From the app to all it needs
    let mut found = BTreeSet::new();
    let mut open = vec![text(&app["id"])];
    while let Some(id) = open.pop() {
        if !found.insert(id.clone()) {
            continue;
        }
        let needs = nodes.get(&id).map(|node| list(&node["deps"])).unwrap_or_default();
        // A null kind is a normal need; tools for building and testing are not shipped
        let shipped = needs.iter().filter(|need| list(&need["dep_kinds"]).iter().any(|kind| kind["kind"].is_null()));
        open.extend(shipped.map(|need| text(&need["pkg"])));
    }
    // Without a source it is one of ours
    let others = all.iter().filter(|package| found.contains(&text(&package["id"])) && !package["source"].is_null());
    Ok(others.map(|package| (format!("{} {}", text(&package["name"]), text(&package["version"])), package)).collect())
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

/// The licence texts that must go with the program, each once, with the packages it belongs to.
///
/// # Errors
/// Metadata that is not as cargo writes it, or a package without any licence.
pub fn licences(metadata: &Value, texts_of: impl Fn(&Path) -> Vec<String>) -> Result<String, String> {
    let mut texts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (name, package) in packages(metadata)? {
        // Without one it may not be passed on
        let licence = text(&package["license"]);
        if licence.is_empty() {
            return Err(format!("{name} has no licence"));
        }
        let folder = text(&package["manifest_path"]);
        let found = texts_of(Path::new(&folder).parent().unwrap_or(Path::new("")));
        // A package that forgot the file still names its licence and its authors
        let authors = package["authors"].as_array().into_iter().flatten().map(text).collect::<Vec<_>>().join(", ");
        let found = if found.is_empty() { vec![format!("{licence}\n{authors}")] } else { found };
        for text in found {
            texts.entry(text.trim().replace("\r\n", "\n")).or_default().push(format!("{name} ({licence})"));
        }
    }
    // The packages, then their text, with a line between two of them
    let parts = texts.iter().map(|(text, names)| format!("{}\n\n{text}\n", names.join("\n")));
    Ok(parts.collect::<Vec<_>>().join(&format!("\n{}\n\n", "=".repeat(80))))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    // Ported: `fileAssociations()` of $SRC package.mjs; all six kinds by P10-05
    #[test]
    fn a_double_click_opens_every_kind_but_texts_pages_and_tables() {
        let associations = associations();
        assert_eq!(associations.len(), 6);
        let extensions = associations.iter().flat_map(|one| one["extensions"].as_array().unwrap());
        let extensions: Vec<&str> = extensions.filter_map(Value::as_str).collect();
        // One of each kind
        for ext in ["docx", "xls", "pptx", "pdf", "vectorcraft", "fig"] {
            assert!(extensions.contains(&ext), "{ext}");
        }
        // Those of other programs, and those that the app refuses
        for ext in ["txt", "md", "html", "htm", "csv", "tsv", "ppt", "odp"] {
            assert!(!extensions.contains(&ext), "{ext}");
        }
        assert_eq!(extensions.len(), 22);
        assert!(associations.iter().all(|one| one["role"] == "viewer" && one["description"] != ""));
    }

    #[test]
    fn the_fonts_for_documents_go_with_the_program() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let all = files(root);
        assert!(all.iter().all(|(from, _)| from.exists()), "{all:?}");
        // Where the app looks for them
        assert!(all.iter().any(|(_, to)| to == "fonts/manifest.json") && all.iter().any(|(_, to)| to == "fonts/files"));
        // And into the installer
        let config = config(root, root, root, root, "2.0.0");
        assert_eq!(config["resources"].as_array().unwrap().len(), all.len() + 1);
    }

    #[test]
    fn the_installer_is_for_one_user_and_has_the_names_of_v1_0() {
        let here = Path::new("here");
        let config = config(here, here, here, here, "2.0.0");
        assert_eq!(
            (&config["identifier"], &config["productName"]),
            (&json!("app.viewdocs.desktop"), &json!("ViewDocs"))
        );
        // The next two are told apart by the installer
        assert_eq!(config["version"], "2.0.0");
        assert_eq!(config["nsis"]["installMode"], "currentUser");
        // v1.0 goes first, and its settings stay
        let first = text(&config["nsis"]["preinstallSection"]);
        assert!(first.contains(V1_KEY) && first.contains("ExecWait") && !first.contains("delete-app-data"));
    }

    #[test]
    fn a_program_that_names_a_folder_of_this_computer_is_found() {
        let home = r"C:\Users\Someone";
        // Both slashes, anywhere in it
        assert!(names_folder(br"xx C:\Users\Someone\.cargo\x.rs", home));
        assert!(names_folder(b"xx C:/Users/Someone/.cargo", home));
        assert!(!names_folder(br"home\.cargo\x.rs", home));
        // Without a home folder there is nothing to look for
        assert!(!names_folder(b"xx", ""));
        // The project comes last, so it wins when it lies in the home folder
        let flags = build_flags(home, Path::new(r"C:\Users\Someone\viewdocs"));
        assert!(flags.find("=home'") < flags.find("=viewdocs'"), "{flags}");
    }

    #[test]
    fn the_licences_are_those_of_what_is_shipped() {
        let package = |name: &str, licence: &str, source: Value| {
            json!({ "id": name, "name": name, "version": "1.0.0", "license": licence, "source": source,
                    "authors": ["A. Person"], "manifest_path": format!("{name}/Cargo.toml") })
        };
        let need = |name: &str, kind: Value| json!({ "pkg": name, "dep_kinds": [{ "kind": kind }] });
        let mut metadata = json!({
            "packages": [
                package("viewdocs", "", Value::Null), package("used", "MIT", json!("registry")),
                package("deep", "Zlib", json!("registry")), package("tool", "GPL-3.0", json!("registry")),
            ],
            "resolve": { "nodes": [
                { "id": "viewdocs", "deps": [need("used", Value::Null), need("tool", json!("dev"))] },
                { "id": "used", "deps": [need("deep", Value::Null)] },
            ] },
        });
        // One has a file, the other only names its licence
        let texts = |folder: &Path| if folder == Path::new("used") { vec!["The MIT text".to_owned()] } else { vec![] };
        let all = licences(&metadata, texts).unwrap();
        assert!(all.contains("used 1.0.0 (MIT)\n\nThe MIT text"), "{all}");
        assert!(all.contains("deep 1.0.0 (Zlib)\n\nZlib\nA. Person"), "{all}");
        assert!(!all.contains("tool") && !all.contains("viewdocs"), "{all}");
        // A tool and our own code are not shipped as the work of others: see above
        // One without a licence must not be shipped
        metadata["packages"][1]["license"] = Value::Null;
        assert!(licences(&metadata, texts).is_err());
    }
}
