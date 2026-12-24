//! `SystemTheme`: dark or light, and animations on or off.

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
fn the_fake_reduces_motion_only_when_asked() {
    let theme = FakeSystemTheme::default();
    assert_eq!(theme.is_motion_reduced(), Ok(false));
    // And back again
    for is_reduced in [true, false] {
        theme.reduce_motion(is_reduced);
        assert_eq!(theme.is_motion_reduced(), Ok(is_reduced));
    }
}

#[test]
fn the_native_theme_is_not_supported_yet() {
    assert_eq!(UnsupportedSystemTheme.theme(), unsupported("system-theme"));
    assert_eq!(UnsupportedSystemTheme.is_motion_reduced(), unsupported("system-theme"));
}
