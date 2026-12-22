//! `SingleInstance`: a later launch hands its arguments to the first.

use std::sync::mpsc::channel;

use vd_platform::fake::FakeSingleInstance;
use vd_platform::native::UnsupportedSingleInstance;
use vd_platform::{InstanceRole, SingleInstance};

use crate::unsupported;

#[test]
fn the_fake_forwards_a_second_launch_to_the_first() {
    let instance = FakeSingleInstance::default();
    // What the first launch gets
    let (send, received) = channel();
    let first = instance.acquire(&["a".into()], Box::new(move |args| send.send(args).unwrap()));
    assert_eq!(first, Ok(InstanceRole::Primary));
    assert!(received.try_recv().is_err(), "its own arguments are not forwarded");
    // The second launch is told to leave
    let second = instance.acquire(&["b.pdf".into()], Box::new(|_| {}));
    assert_eq!(second, Ok(InstanceRole::Secondary));
    assert_eq!(received.try_iter().collect::<Vec<_>>(), [["b.pdf".to_owned()]]);
    assert_eq!(instance.calls(), [["a".to_owned()], ["b.pdf".to_owned()]]);
}

#[test]
fn the_native_lock_is_not_supported_yet() {
    let result = UnsupportedSingleInstance.acquire(&[], Box::new(|_| {}));
    assert_eq!(result, unsupported("single-instance"));
}
