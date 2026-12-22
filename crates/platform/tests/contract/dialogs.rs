//! `Dialogs`: the fake plays scripted answers; the native picker comes with P4-07.

use std::path::PathBuf;

use vd_platform::fake::FakeDialogs;
use vd_platform::native::UnsupportedDialogs;
use vd_platform::{Dialogs, PickRequest};

use crate::unsupported;

fn request() -> PickRequest {
    PickRequest { extensions: vec!["docx".into(), "pdf".into()], multiple: true }
}

#[test]
fn the_fake_returns_the_answers_in_order_then_cancel() {
    let dialogs = FakeDialogs::default();
    dialogs.answer(Some(vec![PathBuf::from("/a.pdf")]));
    assert_eq!(dialogs.pick_files(&request()), Ok(Some(vec![PathBuf::from("/a.pdf")])));
    // No answer left is a cancelled dialog
    assert_eq!(dialogs.pick_files(&request()), Ok(None));
    assert_eq!(dialogs.calls(), [request(), request()]);
}

#[test]
fn the_native_picker_is_not_supported_yet() {
    assert_eq!(UnsupportedDialogs.pick_files(&request()), unsupported("dialogs"));
}
