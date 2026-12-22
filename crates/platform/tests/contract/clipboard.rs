//! `Clipboard`: the fake can be read back; the native one comes with P4-07.

use vd_platform::Clipboard;
use vd_platform::fake::FakeClipboard;
use vd_platform::native::UnsupportedClipboard;

use crate::unsupported;

#[test]
fn the_fake_holds_the_last_text_written() {
    let clipboard = FakeClipboard::default();
    assert_eq!(clipboard.text(), "");
    // A later write replaces the text
    clipboard.write_text("one").unwrap();
    clipboard.write_text("é 文").unwrap();
    assert_eq!(clipboard.text(), "é 文");
    assert_eq!(clipboard.writes(), ["one", "é 文"]);
}

#[test]
fn the_native_clipboard_is_not_supported_yet() {
    assert_eq!(UnsupportedClipboard.write_text("x"), unsupported("clipboard"));
}
