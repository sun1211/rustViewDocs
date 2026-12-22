//! `LinkLauncher`: the fake records; the native one comes with P4-07.

use vd_platform::LinkLauncher;
use vd_platform::fake::FakeLinkLauncher;
use vd_platform::native::UnsupportedLinkLauncher;

use crate::unsupported;

#[test]
fn the_fake_records_every_opened_url() {
    let links = FakeLinkLauncher::default();
    // Web and mail addresses
    links.open("https://example.org/a").unwrap();
    links.open("mailto:a@example.org").unwrap();
    assert_eq!(links.opened(), ["https://example.org/a", "mailto:a@example.org"]);
}

#[test]
fn the_native_launcher_is_not_supported_yet() {
    assert_eq!(UnsupportedLinkLauncher.open("https://example.org/"), unsupported("links"));
}
