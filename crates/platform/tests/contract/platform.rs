//! The bundle: every service of one `Platform`, native or fake.

use std::path::Path;

use vd_platform::fake::FakePlatform;
use vd_platform::native::NativeConfig;
use vd_platform::{LogLevel, Platform};

use crate::{TempDir, unsupported};

#[test]
fn the_native_bundle_stores_in_the_data_folder_and_refuses_later_services() {
    let dir = TempDir::new();
    let config = NativeConfig {
        is_e2e: true,
        data_override: Some(dir.path().join("data")),
        font_pack_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts"),
    };
    let platform = Platform::native(config).unwrap();
    // The store is settings.json under the override
    platform.store.set("k", "v").unwrap();
    assert_eq!(std::fs::read_to_string(dir.path().join("data/settings.json")).unwrap(), "{\n  \"k\": \"v\"\n}");
    // The log is a file beside it
    platform.log.write(LogLevel::Warn, "w");
    assert_eq!(std::fs::read_to_string(dir.path().join("data/viewdocs.log")).unwrap(), "w\n");
    assert_eq!(platform.fonts.bundled_fonts().unwrap().len(), 22);
    // Later services say which one is missing
    assert_eq!(platform.links.open("https://example.org/"), unsupported("links"));
    assert_eq!(platform.clipboard.write_text("x"), unsupported("clipboard"));
    assert_eq!(platform.theme.theme(), unsupported("system-theme"));
    assert_eq!(platform.power.idle_seconds(), unsupported("power"));
}

#[test]
fn the_fake_bundle_shares_its_fakes() {
    let fakes = FakePlatform::default();
    let platform = fakes.platform();
    // Used through the bundle
    platform.clipboard.write_text("copied").unwrap();
    platform.links.open("https://example.org/").unwrap();
    platform.log.write(LogLevel::Warn, "w");
    platform.store.set("k", "v").unwrap();
    // Seen on the fakes
    assert_eq!(fakes.clipboard.text(), "copied");
    assert_eq!(fakes.links.opened(), ["https://example.org/"]);
    assert_eq!(fakes.log.lines(), [(LogLevel::Warn, "w".to_owned())]);
    assert_eq!(fakes.store.calls().len(), 1);
}
