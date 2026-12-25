//! The bundle: every service of one `Platform`, native or fake.

use std::path::Path;

use vd_contracts::EngineError;
use vd_platform::fake::FakePlatform;
use vd_platform::native::NativeConfig;
use vd_platform::{LogLevel, Platform};

use crate::TempDir;

#[test]
fn the_native_bundle_stores_in_the_data_folder() {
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
    // Asked without a trace on this computer: a wrong link is refused, and the others only read
    let is_there = cfg!(any(windows, target_os = "linux"));
    assert_eq!(platform.links.open("no-link"), refused_link(is_there));
    assert_eq!((platform.theme.theme().is_ok(), platform.power.idle_seconds().is_ok()), (is_there, is_there));
    assert_eq!(platform.theme.is_motion_reduced().is_ok(), is_there);
}

/// The answer to a text that is no link; an OS without the service says so.
fn refused_link(is_there: bool) -> Result<(), EngineError> {
    let missing = EngineError::UnsupportedOnPlatform { feature: "links".into() };
    Err(if is_there { EngineError::Validation { field: "url".into() } } else { missing })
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
