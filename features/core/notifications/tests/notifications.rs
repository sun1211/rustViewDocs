//! The stack over time: countdown, pause, repeat, cap and action. The durations are `viewer-model`'s, tested there.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used)]

use std::time::Duration;

use serde_json::{Value, json};
use vd_contracts::EngineRestarted;
use vd_feature_notifications::{Act, Dismiss, Hold, HoldParams, Notifications, NotificationsFeature};
use vd_kernel::{Command, CommandError, CommandRequest, Ctx, Feature, InstallError, Installer};
use vd_test_support::kernel::{TestKernel, TestKernelBuilder};
use vd_viewer_model::notifications::NotificationLevel;

const MS: Duration = Duration::from_millis(1);

fn kernel() -> TestKernel {
    TestKernelBuilder::default().feature(NotificationsFeature).build().unwrap()
}

/// Shows a card as another feature does: by id and JSON.
fn show(k: &mut TestKernel, params: Value) {
    let outcomes = k.run(CommandRequest::named("notifications.show", params)).unwrap();
    assert!(outcomes.iter().all(|o| o.result.is_ok()));
}

/// Id, message and count of the cards on screen.
fn cards(k: &TestKernel) -> Vec<(String, String, u32)> {
    let view = k.kernel.read();
    let items = &view.slice::<Notifications>().unwrap().items;
    items.iter().map(|i| (i.id.clone(), i.message.clone(), i.count)).collect()
}

fn card(id: &str, message: &str, count: u32) -> (String, String, u32) {
    (id.to_owned(), message.to_owned(), count)
}

fn hold(k: &mut TestKernel, id: &str, held: bool) {
    k.run(CommandRequest::of::<Hold>(HoldParams { id: id.to_owned(), held })).unwrap();
}

#[test]
fn a_card_leaves_when_its_time_is_up() {
    let mut k = kernel();
    // Without a level it is news: 4 seconds; an error with an action stays 12
    show(&mut k, json!({ "message": "news" }));
    show(
        &mut k,
        json!({ "message": "bad", "level": "error", "title": "T", "action": { "label": "Retry", "command": "x.y" } }),
    );
    // Level, title and button arrive as they were sent
    let view = k.kernel.read();
    let items = view.slice::<Notifications>().unwrap().items.clone();
    assert_eq!((items[0].level, items[1].level), (NotificationLevel::Info, NotificationLevel::Error));
    assert_eq!((items[1].title.as_deref(), items[1].action_label.as_deref()), (Some("T"), Some("Retry")));
    k.advance(3999 * MS).unwrap();
    assert_eq!(cards(&k).len(), 2);
    k.advance(MS).unwrap();
    assert_eq!(cards(&k), [card("n2", "bad", 1)]);
    k.advance(7999 * MS).unwrap();
    assert_eq!(cards(&k).len(), 1);
    k.advance(MS).unwrap();
    // Nothing is left that would wake the app
    assert_eq!((cards(&k).len(), k.kernel.next_timer()), (0, None));
}

/// Stands for the `engine` feature: a new engine is ready after the old one has died.
struct Restarted;

impl Command for Restarted {
    const ID: &'static str = "engine.restarted";
    type Params = ();
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        ctx.emit(EngineRestarted);
        Ok(())
    }
}

struct EngineStandIn;

impl Feature for EngineStandIn {
    fn id(&self) -> &'static str {
        "engine"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        installer.command::<Restarted>()
    }
}

#[test]
fn a_new_engine_is_told_every_time() {
    let mut k = TestKernelBuilder::default().feature(NotificationsFeature).feature(EngineStandIn).build().unwrap();
    // Nothing before
    assert_eq!(cards(&k), []);
    k.run(CommandRequest::of::<Restarted>(())).unwrap();
    assert_eq!(cards(&k), [card("n1", "The viewer restarted.", 1)]);
    k.run(CommandRequest::of::<Restarted>(())).unwrap();
    assert_eq!(cards(&k), [card("n1", "The viewer restarted.", 2)]);
}

#[test]
fn the_countdown_waits_while_the_card_is_held() {
    let mut k = kernel();
    show(&mut k, json!({ "message": "news" }));
    k.advance(3000 * MS).unwrap();
    hold(&mut k, "n1", true);
    // Twice is the same as once, and a held card does not wake the app
    k.advance(500 * MS).unwrap();
    hold(&mut k, "n1", true);
    k.advance(60_000 * MS).unwrap();
    assert_eq!((cards(&k).len(), k.kernel.next_timer()), (1, None));
    // It goes on with the second that was left
    hold(&mut k, "n1", false);
    k.advance(500 * MS).unwrap();
    hold(&mut k, "n1", false);
    k.advance(499 * MS).unwrap();
    assert_eq!(cards(&k).len(), 1);
    k.advance(MS).unwrap();
    assert!(cards(&k).is_empty());
}

#[test]
fn a_repeat_is_counted_and_gets_the_full_time_again() {
    let mut k = kernel();
    show(&mut k, json!({ "message": "same" }));
    show(&mut k, json!({ "message": "other" }));
    // One second is left when the repeat comes
    k.advance(3000 * MS).unwrap();
    show(&mut k, json!({ "message": "same" }));
    assert_eq!(cards(&k), [card("n1", "same", 2), card("n2", "other", 1)]);
    // The other card is not touched by it
    k.advance(3999 * MS).unwrap();
    assert_eq!(cards(&k), [card("n1", "same", 2)]);
    k.advance(MS).unwrap();
    assert!(cards(&k).is_empty());
}

#[test]
fn a_repeat_of_a_held_card_waits_too_and_then_has_the_full_time() {
    let mut k = kernel();
    show(&mut k, json!({ "message": "same" }));
    k.advance(3000 * MS).unwrap();
    hold(&mut k, "n1", true);
    // The pointer is still on the card
    show(&mut k, json!({ "message": "same" }));
    k.advance(10_000 * MS).unwrap();
    assert_eq!(cards(&k), [card("n1", "same", 2)]);
    // Four seconds from the moment the pointer leaves
    hold(&mut k, "n1", false);
    k.advance(3999 * MS).unwrap();
    assert_eq!(cards(&k).len(), 1);
    k.advance(MS).unwrap();
    assert!(cards(&k).is_empty());
}

#[test]
fn at_most_four_cards_and_the_oldest_leaves_first() {
    let mut k = kernel();
    // The first would leave after three seconds
    show(&mut k, json!({ "message": "1", "level": "success" }));
    for n in 2..=5 {
        show(&mut k, json!({ "message": n.to_string() }));
    }
    assert_eq!(cards(&k).iter().map(|c| c.1.as_str()).collect::<Vec<_>>(), ["2", "3", "4", "5"]);
    // The countdown of the card that left ended with it: the next to wake the app is card 2
    assert_eq!(k.kernel.next_timer(), Some(4000 * MS));
}

#[test]
fn closing_a_card_ends_its_countdown_and_an_unknown_id_changes_nothing() {
    let mut k = kernel();
    show(&mut k, json!({ "message": "a" }));
    // Nothing has this id
    k.run(CommandRequest::of::<Dismiss>("n9".to_owned())).unwrap();
    hold(&mut k, "n9", true);
    assert_eq!(cards(&k).len(), 1);
    // The user closes the card
    k.run(CommandRequest::of::<Dismiss>("n1".to_owned())).unwrap();
    assert_eq!((cards(&k).len(), k.kernel.next_timer()), (0, None));
}

#[test]
fn the_action_runs_its_command_once_and_closes_the_card() {
    let mut k = kernel();
    // The action is a command by id; this one shows another card, as a retry that fails does
    let action =
        |message: &str| json!({ "label": "Retry", "command": "notifications.show", "params": { "message": message } });
    show(&mut k, json!({ "message": "bad", "action": action("first") }));
    // A repeat runs what was asked for last
    show(&mut k, json!({ "message": "bad", "action": action("second") }));
    k.run(CommandRequest::of::<Act>("n1".to_owned())).unwrap();
    assert_eq!(cards(&k), [card("n3", "second", 1)]);
    // The card is gone, so is its action; a card without an action only closes
    k.run(CommandRequest::of::<Act>("n1".to_owned())).unwrap();
    assert_eq!(cards(&k), [card("n3", "second", 1)]);
    k.run(CommandRequest::of::<Act>("n3".to_owned())).unwrap();
    assert!(cards(&k).is_empty());
}

// From `$SRC` docs/plan/desktop-app-plan.md F-DESK-177: "Try again folds into the same card (×2)"
#[test]
fn try_again_that_fails_in_the_same_way_counts_on_the_same_card() {
    let mut k = kernel();
    // The button changes nothing here; the failure comes later, as from a file that is read again
    let failure = json!({
        "message": "bad", "level": "error",
        "action": { "label": "Try again", "command": "notifications.dismiss", "params": "none" },
    });
    show(&mut k, failure.clone());
    k.run(CommandRequest::of::<Act>("n1".to_owned())).unwrap();
    assert!(cards(&k).is_empty());
    k.advance(5000 * MS).unwrap();
    // Another message does not disturb it
    show(&mut k, json!({ "message": "news" }));
    show(&mut k, failure.clone());
    assert_eq!(cards(&k), [card("n2", "news", 1), card("n1", "bad", 2)]);
    // The full time again, and its button works again
    k.advance(11_999 * MS).unwrap();
    assert_eq!(cards(&k), [card("n1", "bad", 2)]);
    k.run(CommandRequest::of::<Act>("n1".to_owned())).unwrap();
    // After the time that the card would have stayed it is a new failure
    k.advance(12_000 * MS).unwrap();
    show(&mut k, failure);
    assert_eq!(cards(&k), [card("n4", "bad", 1)]);
}

#[test]
fn a_card_that_comes_back_does_not_break_the_cap() {
    let mut k = kernel();
    let failure = json!({
        "message": "bad", "level": "error",
        "action": { "label": "Try again", "command": "notifications.dismiss", "params": "none" },
    });
    show(&mut k, failure.clone());
    k.run(CommandRequest::of::<Act>("n1".to_owned())).unwrap();
    // As many as there is room for
    for message in ["a", "b", "c", "d"] {
        show(&mut k, json!({ "message": message, "level": "error" }));
    }
    // It is the fifth, so the oldest leaves
    show(&mut k, failure);
    assert_eq!(cards(&k), [card("n3", "b", 1), card("n4", "c", 1), card("n5", "d", 1), card("n1", "bad", 2)]);
}
