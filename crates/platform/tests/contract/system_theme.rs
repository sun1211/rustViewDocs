//! `SystemTheme`: dark or light.

use vd_contracts::AppTheme;
use vd_platform::SystemTheme;
use vd_platform::fake::FakeSystemTheme;
use vd_platform::native::UnsupportedSystemTheme;

use crate::unsupported;

#[test]
fn the_fake_gives_the_chosen_theme() {
    let theme = FakeSystemTheme::default();
    assert_eq!(theme.theme(), Ok(AppTheme::Light));
    // Changed by the test
    theme.set(AppTheme::Dark);
    assert_eq!(theme.theme(), Ok(AppTheme::Dark));
    assert_eq!(theme.reads(), 2);
}

#[test]
fn the_native_theme_is_not_supported_yet() {
    assert_eq!(UnsupportedSystemTheme.theme(), unsupported("system-theme"));
}
