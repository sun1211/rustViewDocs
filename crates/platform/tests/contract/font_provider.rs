//! `FontProvider`: the same lookups over both, then the pack and the folder scan of the native one.

use std::path::{Path, PathBuf};

use vd_contracts::{EngineError, FontFile, FontStyle};
use vd_platform::FontProvider;
use vd_platform::fake::{FakeFontProvider, FontCall};
use vd_platform::native::{PackFontProvider, system_font_dirs};

use crate::TempDir;

fn pack_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts")
}

fn finds_a_face_by_family_and_style(provider: &dyn FontProvider) {
    // The family list is lower case; lookup ignores case
    assert!(provider.system_families().unwrap().contains(&"demo sans".to_owned()));
    assert_eq!(provider.font_bytes("Demo Sans", FontStyle::Bold), Ok(Some(vec![1])));
    assert_eq!(provider.font_bytes("Demo Sans", FontStyle::Italic), Ok(None));
    assert_eq!(provider.font_bytes("No Such", FontStyle::Bold), Ok(None));
}

fn scanning(dir: &Path) -> PackFontProvider {
    PackFontProvider::new(pack_dir(), vec![dir.to_path_buf()])
}

// Ported: packages/node/test/adapters.test.ts "[F-CORE-11] node adapters > [F-CORE-10] scans font folders by file name"
#[test]
fn f_core_10_scans_font_folders_by_file_name() {
    let dir = TempDir::new();
    std::fs::write(dir.path().join("Demo Sans Bold.ttf"), [1]).unwrap();
    finds_a_face_by_family_and_style(&scanning(dir.path()));
}

#[test]
fn the_fake_finds_a_face_by_family_and_style() {
    let fake = FakeFontProvider::default();
    // The same face the native test puts on disk
    let font = |style| FontFile { id: "d".into(), family: "Demo Sans".into(), style, bytes: vec![1].into() };
    fake.add_system(font(FontStyle::Bold));
    finds_a_face_by_family_and_style(&fake);
    assert_eq!(fake.calls()[0], FontCall::Families);
    // The pack is a separate list
    fake.add_bundled(font(FontStyle::Regular));
    assert_eq!(fake.bundled_fonts(), Ok(vec![font(FontStyle::Regular)]));
}

// Ported: packages/node/test/adapters.test.ts "[F-CORE-11] node adapters > [F-CORE-10] loads the OFL pack with hash verification"
#[test]
fn f_core_10_loads_the_ofl_pack_with_hash_verification() {
    let pack = PackFontProvider::new(pack_dir(), Vec::new()).bundled_fonts().unwrap();
    // Four styles of each of the five text families, plus the two symbol fallback faces
    assert_eq!(pack.len(), 22);
    for family in ["Carlito", "Caladea", "Liberation Sans", "Liberation Serif", "Liberation Mono"] {
        let styles: Vec<FontStyle> = pack.iter().filter(|f| f.family == family).map(|f| f.style).collect();
        assert_eq!(styles.len(), 4, "{family}");
        for style in [FontStyle::Regular, FontStyle::Bold, FontStyle::Italic, FontStyle::BoldItalic] {
            assert!(styles.contains(&style), "{family} {style:?}");
        }
    }
    // The fallbacks have one face each
    for family in ["Noto Sans Symbols 2", "Noto Sans Math"] {
        assert_eq!(pack.iter().filter(|f| f.family == family).count(), 1, "{family}");
    }
}

/// SHA-256 of the three bytes "abc" (FIPS 180-2 example).
const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

fn manifest_row(file: &str, sha256: &str) -> String {
    format!(r#"{{"file":"{file}","family":"A","style":"bold-italic","sha256":"{sha256}","role":"x"}}"#)
}

#[test]
fn a_tampered_pack_file_is_left_out() {
    let dir = TempDir::new();
    // Two files that differ in one byte, both listed with the hash of "abc"
    std::fs::write(dir.path().join("good.ttf"), "abc").unwrap();
    std::fs::write(dir.path().join("bad.ttf"), "abd").unwrap();
    let rows = [manifest_row("bad.ttf", ABC), manifest_row("good.ttf", ABC)].join(",");
    std::fs::write(dir.path().join("manifest.json"), format!(r#"{{"version":1,"fonts":[{rows}]}}"#)).unwrap();
    // Only the matching one is loaded
    let pack = PackFontProvider::new(dir.path().into(), Vec::new()).bundled_fonts().unwrap();
    let want = FontFile {
        id: "pack:good.ttf".into(),
        family: "A".into(),
        style: FontStyle::BoldItalic,
        bytes: b"abc".to_vec().into(),
    };
    assert_eq!(pack, [want]);
}

#[test]
fn a_missing_or_broken_pack_is_a_typed_error() {
    let dir = TempDir::new();
    let provider = PackFontProvider::new(dir.path().into(), Vec::new());
    let missing = Err(EngineError::NotFound { what: "font pack".into() });
    assert_eq!(provider.bundled_fonts(), missing);
    let manifest = dir.path().join("manifest.json");
    // A manifest that is not JSON
    std::fs::write(&manifest, "{not json").unwrap();
    let invalid = Err(EngineError::Storage { message: "the font manifest is not valid".into() });
    assert_eq!(provider.bundled_fonts(), invalid);
    // A listed file that is not there
    std::fs::write(&manifest, format!(r#"{{"fonts":[{}]}}"#, manifest_row("gone.ttf", ABC))).unwrap();
    assert_eq!(provider.bundled_fonts(), missing);
}

#[test]
fn family_and_style_come_from_the_name_as_in_src() {
    let dir = TempDir::new();
    // Expected values from running `$SRC`'s expressions in Node
    let names = ["Arial Bold Italic.ttf", "Arial-BoldItalic.ttf", "DejaVuSans-Oblique.TTF", "notes.otf", "readme.txt"];
    for name in names {
        std::fs::write(dir.path().join(name), name).unwrap();
    }
    let provider = scanning(dir.path());
    assert_eq!(provider.system_families().unwrap(), ["arial", "arial bolditalic", "dejavusans"]);
    // Each file holds its own name, so the content says which one won
    let bytes = |f, s| provider.font_bytes(f, s).unwrap().map(|b| String::from_utf8(b).unwrap());
    assert_eq!(bytes("ARIAL", FontStyle::BoldItalic).as_deref(), Some("Arial Bold Italic.ttf"));
    assert_eq!(bytes("arial bolditalic", FontStyle::BoldItalic).as_deref(), Some("Arial-BoldItalic.ttf"));
    assert_eq!(bytes("dejavusans", FontStyle::Italic).as_deref(), Some("DejaVuSans-Oblique.TTF"));
}

#[test]
fn the_walk_stops_below_depth_four_and_the_first_folder_wins() {
    let (first, second) = (TempDir::new(), TempDir::new());
    // One file at the last level read, one just below
    let deep = first.path().join("a/b/c/d");
    std::fs::create_dir_all(deep.join("e")).unwrap();
    std::fs::write(deep.join("Four.ttf"), [4]).unwrap();
    std::fs::write(deep.join("e/Five.ttf"), [5]).unwrap();
    std::fs::write(second.path().join("Four.ttf"), [9]).unwrap();
    // A missing folder between two real ones is skipped
    let dirs = vec![first.path().into(), "/nonexistent/fonts".into(), second.path().into()];
    let provider = PackFontProvider::new(pack_dir(), dirs);
    assert_eq!(provider.system_families().unwrap(), ["four"]);
    assert_eq!(provider.font_bytes("Four", FontStyle::Regular), Ok(Some(vec![4])));
}

#[test]
fn each_os_has_the_font_folders_of_src_and_windows_those_of_the_user() {
    // `$SRC` `SYSTEM_FONT_DIRS`: darwin, win32, linux
    assert_eq!(system_font_dirs("macos"), ["/System/Library/Fonts", "/Library/Fonts", "~/Library/Fonts"]);
    assert_eq!(system_font_dirs("windows"), ["C:\\Windows\\Fonts", "~/AppData/Local/Microsoft/Windows/Fonts"]);
    let linux = ["/usr/share/fonts", "/usr/local/share/fonts", "~/.fonts", "~/.local/share/fonts"];
    assert_eq!(system_font_dirs("linux"), linux);
}
