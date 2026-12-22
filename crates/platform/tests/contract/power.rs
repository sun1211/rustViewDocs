//! `Power`: events and idle seconds.

use std::sync::mpsc::channel;

use vd_platform::fake::FakePower;
use vd_platform::native::UnsupportedPower;
use vd_platform::{Power, PowerEvent};

use crate::unsupported;

#[test]
fn the_fake_sends_events_to_subscribers_and_reports_idle_time() {
    let power = FakePower::default();
    let (send, events) = channel();
    power.subscribe(Box::new(move |event| send.send(event).unwrap())).unwrap();
    // Both kinds, in order
    power.emit(PowerEvent::Suspend);
    power.emit(PowerEvent::LockScreen);
    assert_eq!(events.try_iter().collect::<Vec<_>>(), [PowerEvent::Suspend, PowerEvent::LockScreen]);
    // Idle time is what was set
    assert_eq!(power.idle_seconds(), Ok(0));
    power.set_idle_seconds(300);
    assert_eq!(power.idle_seconds(), Ok(300));
    assert_eq!((power.subscriptions(), power.idle_reads()), (1, 2));
}

#[test]
fn native_power_is_not_supported_yet() {
    assert_eq!(UnsupportedPower.subscribe(Box::new(|_| {})), unsupported("power"));
    assert_eq!(UnsupportedPower.idle_seconds(), unsupported("power"));
}
