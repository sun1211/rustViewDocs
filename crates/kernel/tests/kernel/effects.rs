//! Effects, events, the dispatcher log and the order of things after a commit.

use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use serde_json::json;
use vd_contracts::Origin;
use vd_kernel::{CommandRequest, Effect, Enqueue, Feature, InstallError, Installer, Pool, ReadView};
use vd_platform::fake::{FakePlatform, StoreCall};
use vd_platform::{KeyValueStore, LinkLauncher, LogLevel};
use vd_test_support::kernel::{FakeEngine, TestKernelBuilder};

use crate::common::{NoteFeature, Notes, WAIT, Written, add, job, kernel, notes, script, settle};

fn write(key: &str, value: &str) -> Effect {
    Effect::WriteValue { key: key.into(), value: value.into() }
}

#[test]
fn effects_reach_the_platform_in_the_order_they_were_asked_for() {
    let mut k = kernel();
    // Many commands and four Io threads: only a strict order leaves the last value in the store
    for n in 0..200 {
        let request = script(move |ctx| {
            ctx.effect(write("zoom", &n.to_string()));
            Ok(())
        });
        k.kernel.dispatch(request, Origin::Ui).unwrap();
    }
    k.settle().unwrap();
    // Every write arrived, none overtook another
    let expected: Vec<_> = (0..200).map(|n| StoreCall::Set("zoom".into(), n.to_string())).collect();
    assert_eq!(k.platform.store.calls(), expected);
}

#[test]
fn each_effect_calls_its_service() {
    let mut k = kernel();
    k.run(script(|ctx| {
        // One of each kind
        ctx.effect(write("a", "1"));
        ctx.effect(Effect::DeleteValue { key: "b".into() });
        ctx.effect(Effect::OpenUrl("https://example.com/".into()));
        ctx.effect(Effect::CopyText("cells".into()));
        // The last wish counts: the window has one state
        ctx.effect(Effect::FullScreen(true));
        ctx.effect(Effect::FullScreen(false));
        Ok(())
    }))
    .unwrap();
    assert_eq!(k.platform.store.calls(), [StoreCall::Set("a".into(), "1".into()), StoreCall::Delete("b".into())]);
    assert_eq!(k.platform.links.opened(), ["https://example.com/"]);
    assert_eq!((k.platform.clipboard.text(), k.full_screen), ("cells".to_owned(), Some(false)));
}

#[test]
fn the_full_screen_wish_is_reported_once_and_keeps_the_kernel_unsettled_until_then() {
    let mut k = kernel();
    // The shell has not seen the wish yet, so there is work left
    let wish = script(|ctx| {
        ctx.effect(Effect::FullScreen(true));
        Ok(())
    });
    k.kernel.dispatch(wish, Origin::Ui).unwrap();
    assert!(!k.kernel.is_settled());
    // Reported by the next pump, and by no later one
    assert_eq!(k.kernel.pump().full_screen, Some(true));
    assert_eq!((k.kernel.pump().full_screen, k.kernel.is_settled()), (None, true));
}

struct Broken;
impl LinkLauncher for Broken {
    fn open(&self, _url: &str) -> vd_platform::Result<()> {
        Err(vd_contracts::EngineError::Permission)
    }
}

#[test]
fn a_failed_effect_is_logged_without_its_value_and_the_next_one_still_runs() {
    // Only the browser is broken
    let fakes = FakePlatform::default();
    let mut platform = fakes.platform();
    platform.links = Arc::new(Broken);
    let mut k = kernel_with(platform);
    k.dispatch(
        script(|ctx| {
            ctx.effect(Effect::OpenUrl("https://secret.example/".into()));
            ctx.effect(Effect::CopyText("after".into()));
            Ok(())
        }),
        Origin::Ui,
    )
    .unwrap();
    // Without the test kernel the test pumps on its own
    settle(&mut k);
    // The effect after the failed one ran, and the log names neither URL nor text
    assert_eq!(fakes.clipboard.text(), "after");
    let warnings: Vec<_> = fakes.log.lines().into_iter().filter(|(level, _)| *level == LogLevel::Warn).collect();
    assert_eq!(warnings, [(LogLevel::Warn, "effect open-url failed: permission".to_owned())]);
}

fn kernel_with(platform: vd_platform::Platform) -> vd_kernel::Kernel {
    // For tests that replace one service of the bundle
    // The parts are the ones the test kernel uses
    vd_kernel::Kernel::new(vd_kernel::KernelParts {
        platform,
        engine: Arc::new(FakeEngine::default()),
        features: vec![Box::new(NoteFeature)],
        wake: Arc::new(|| ()),
    })
    .unwrap()
}

/// Holds the first write until the test lets it go.
struct SlowStore {
    gate: Mutex<mpsc::Receiver<()>>,
    started: mpsc::Sender<()>,
    values: Arc<Mutex<Vec<String>>>,
}
impl KeyValueStore for SlowStore {
    fn get(&self, _key: &str) -> Option<String> {
        None
    }
    fn set(&self, _key: &str, value: &str) -> vd_platform::Result<()> {
        // Says that it started, then blocks like a slow disk
        if value == "slow" {
            self.started.send(()).unwrap();
            self.gate.lock().unwrap().recv_timeout(WAIT).unwrap();
        }
        self.values.lock().unwrap().push(value.to_owned());
        Ok(())
    }
    fn delete(&self, _key: &str) -> vd_platform::Result<()> {
        Ok(())
    }
}

#[test]
fn settings_asked_for_just_before_quitting_are_still_written() {
    // The store blocks inside its first write
    let (open, gate) = mpsc::channel();
    let (started, starts) = mpsc::channel();
    let values = Arc::new(Mutex::new(Vec::new()));
    let mut platform = FakePlatform::default().platform();
    platform.store = Arc::new(SlowStore { gate: Mutex::new(gate), started, values: values.clone() });
    let mut k = kernel_with(platform);
    k.dispatch(
        script(|ctx| {
            ctx.effect(write("a", "slow"));
            ctx.effect(write("a", "last"));
            Ok(())
        }),
        Origin::Ui,
    )
    .unwrap();
    // The app quits while the disk is slow: the drop waits for both writes, in order
    starts.recv_timeout(WAIT).unwrap();
    assert!(!k.is_settled());
    let (returned, returns) = mpsc::channel();
    let opener = std::thread::spawn(move || {
        // A drop that does not wait returns while the write is still blocked
        let too_early = returns.recv_timeout(Duration::from_millis(200)).is_ok();
        open.send(()).unwrap();
        too_early
    });
    // Dropping the kernel is quitting
    drop(k);
    returned.send(()).unwrap_or_default();
    assert!(!opener.join().unwrap(), "the app quit before the write was done");
    assert_eq!(*values.lock().unwrap(), ["slow", "last"]);
}

#[test]
fn an_effect_of_a_later_command_waits_for_the_one_that_runs() {
    let (open, gate) = mpsc::channel();
    let (started, starts) = mpsc::channel();
    let values = Arc::new(Mutex::new(Vec::new()));
    let mut platform = FakePlatform::default().platform();
    platform.store = Arc::new(SlowStore { gate: Mutex::new(gate), started, values: values.clone() });
    let mut k = kernel_with(platform);
    // One command, one write
    let one = |value: &'static str| {
        script(move |ctx| {
            ctx.effect(write("a", value));
            Ok(())
        })
    };
    // The first write blocks on one Io thread; three threads are free for the others
    k.dispatch(one("slow"), Origin::Ui).unwrap();
    starts.recv_timeout(WAIT).unwrap();
    for value in ["1", "2", "3"] {
        k.dispatch(one(value), Origin::Ui).unwrap();
    }
    // Other Io work still gets a thread, and its end shows that the waiting writes had their chance to overtake
    k.dispatch(job(None, Pool::Io, |_| "page".into()), Origin::Ui).unwrap();
    let start = Instant::now();
    while k.read().slice::<Notes>().unwrap().0.is_empty() && start.elapsed() < WAIT / 2 {
        k.pump();
    }
    assert_eq!(
        (k.read().slice::<Notes>().unwrap().0.clone(), values.lock().unwrap().clone()),
        (vec!["page".to_owned()], vec![])
    );
    open.send(()).unwrap();
    settle(&mut k);
    // One after the other, in the order of the commands
    assert_eq!(*values.lock().unwrap(), ["slow", "1", "2", "3"]);
}

struct Bomb;
impl LinkLauncher for Bomb {
    fn open(&self, url: &str) -> vd_platform::Result<()> {
        panic!("{url}")
    }
}

#[test]
fn an_effect_that_panics_is_logged_without_its_value_and_does_not_block_the_queue() {
    let fakes = FakePlatform::default();
    let mut platform = fakes.platform();
    // Opening a link panics, copying works
    platform.links = Arc::new(Bomb);
    let mut k = kernel_with(platform);
    for effect in [Effect::OpenUrl("https://secret.example/".into()), Effect::CopyText("after".into())] {
        let request = script(move |ctx| {
            ctx.effect(effect.clone());
            Ok(())
        });
        k.dispatch(request, Origin::Ui).unwrap();
    }
    // The panic text holds the URL, the log line must not. Both effects end, and quitting does not hang
    settle(&mut k);
    drop(k);
    assert_eq!(fakes.clipboard.text(), "after");
    assert!(fakes.log.lines().contains(&(LogLevel::Error, "effect open-url panicked".to_owned())));
}

struct Listener(&'static str);
impl Feature for Listener {
    fn id(&self) -> &'static str {
        self.0
    }
    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        // The name shows who heard the event first
        let name = self.0;
        installer.on(move |_: &ReadView, event: &Written, out: &mut Enqueue| {
            // One round only: the answers are written as events too
            if event.0 == "go" || event.0 == "go2" {
                out.push(add(&format!("{name} heard {}", event.0)));
            }
        });
        Ok(())
    }
}

#[test]
fn events_go_to_the_features_in_install_order_after_the_follow_ups_were_queued() {
    // Installed in this order, not in the order of their names
    let builder = TestKernelBuilder::default().feature(NoteFeature).feature(Listener("z")).feature(Listener("a"));
    let mut k = builder.build().unwrap();
    k.run(script(|ctx| {
        ctx.emit(Written("go".into()));
        ctx.emit(Written("go2".into()));
        ctx.enqueue(add("follow-up"));
        Ok(())
    }))
    .unwrap();
    // The follow-up first, then event by event, feature by feature
    assert_eq!(
        notes(&k),
        ["follow-up@Command", "z heard go@Event", "a heard go@Event", "z heard go2@Event", "a heard go2@Event"]
    );
}

#[test]
fn follow_ups_run_in_the_next_pump_before_mail_from_other_threads() {
    let mut k = kernel();
    // Mail is there before the command that has follow-ups
    k.kernel.inbox().post(add("mail"), Origin::Watcher);
    let chain = script(|ctx| {
        ctx.enqueue(add("one"));
        ctx.enqueue(add("two"));
        Ok(())
    });
    k.kernel.dispatch(chain, Origin::Ui).unwrap();
    assert!(notes(&k).is_empty());
    let report = k.kernel.pump();
    assert_eq!(notes(&k), ["one@Command", "two@Command", "mail@Watcher"]);
    // The report tells the shell how each of them ended
    let seen: Vec<_> = report.outcomes.iter().map(|o| (o.id.as_str(), o.origin, o.result.clone())).collect();
    assert_eq!(seen[2], ("note.add", Origin::Watcher, Ok(json!(3))));
}

#[test]
fn the_log_has_id_origin_duration_and_outcome_and_no_parameters() {
    let mut k = kernel();
    // A command that takes 12 ms on the fake clock
    let clock = k.platform.clock.clone();
    let slow = script(move |_| {
        clock.advance(std::time::Duration::from_millis(12));
        Ok(())
    });
    k.kernel.dispatch(slow, Origin::Menu).unwrap();
    k.kernel.dispatch(add("off"), Origin::Shortcut).unwrap_err();
    // An id from outside may be anything, so it is not repeated
    k.kernel.dispatch(CommandRequest::named("my secret", json!("text")), Origin::Control).unwrap_err();
    // A read of a slice nobody installed is a bug, the only thing logged as an error
    let broken = script(|ctx| ctx.slice::<String>().map(drop));
    k.kernel.dispatch(broken, Origin::Ui).unwrap_err();
    let line = |level, text: &str| (level, text.to_owned());
    assert_eq!(
        k.platform.log.lines(),
        [
            line(LogLevel::Debug, "command note.script from Menu: ok in 12 ms"),
            line(LogLevel::Info, "command note.add from Shortcut: disabled in 0 ms"),
            line(LogLevel::Info, "command ? from Control: unknown in 0 ms"),
            line(LogLevel::Error, "command note.script from Ui: internal in 0 ms"),
        ]
    );
}
