//! Tab order and the notification stack.

use vd_viewer_model::notifications::*;
use vd_viewer_model::tabs::{pick_active_after_close, step_tab};

/// A plain notification.
fn note(level: NotificationLevel, message: &str) -> NotificationInput {
    NotificationInput { level, message: message.to_owned(), title: None, action_label: None }
}

// Ported: core/test/features/tabs-notifications.test.ts "[F-CORE-30] closing a tab selects the tab that slides into its place, else the left neighbour"
#[test]
fn f_core_30_closing_a_tab_selects_the_one_that_slides_into_its_place() {
    let ids = ["a", "b", "c"];
    // Middle, last, first
    assert_eq!(pick_active_after_close(&ids, "b"), Some("c"));
    assert_eq!(pick_active_after_close(&ids, "c"), Some("b"));
    assert_eq!(pick_active_after_close(&ids, "a"), Some("b"));
    // The only tab, and an unknown id
    assert_eq!(pick_active_after_close(&["a"], "a"), None);
    assert_eq!(pick_active_after_close(&["a", "b"], "zzz"), Some("a"));
}

// Ported: core/test/features/tabs-notifications.test.ts "[F-CORE-30] Ctrl+Tab steps forward and backward, wrapping at both ends"
#[test]
fn f_core_30_ctrl_tab_steps_and_wraps_at_both_ends() {
    let ids = ["a", "b", "c"];
    assert_eq!(step_tab(&ids, Some("a"), 1), Some("b"));
    assert_eq!(step_tab(&ids, Some("c"), 1), Some("a"));
    assert_eq!(step_tab(&ids, Some("a"), -1), Some("c"));
    // Fewer than two tabs: nowhere to go
    assert_eq!(step_tab(&["a"], Some("a"), 1), None);
    assert_eq!(step_tab(&[], None, 1), None);
    // No active tab: forward picks the first, backward the last
    assert_eq!(step_tab(&ids, None, 1), Some("a"));
    assert_eq!(step_tab(&ids, None, -1), Some("c"));
}

// Ported: core/test/features/tabs-notifications.test.ts "[F-CORE-31] stacks distinct notifications newest last and folds repeats into one card"
#[test]
fn f_core_31_stacks_distinct_notifications_and_folds_repeats() {
    let list = push_notification(&[], &note(NotificationLevel::Success, "Copied"), "n1");
    let list = push_notification(&list, &note(NotificationLevel::Info, "Opened"), "n2");
    assert_eq!(list.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(), ["n1", "n2"]);
    // The same again folds: count grows, the countdown restarts, no new card
    let folded = push_notification(&list, &note(NotificationLevel::Success, "Copied"), "n3");
    assert_eq!(folded.len(), 2);
    assert_eq!((folded[0].id.as_str(), folded[0].count, folded[0].stamp), ("n1", 2, 1));
    // Another level is another notification
    assert_eq!(push_notification(&list, &note(NotificationLevel::Error, "Copied"), "n4").len(), 3);
}

// Ported: core/test/features/tabs-notifications.test.ts "[F-CORE-31] caps the visible stack and drops the oldest first"
#[test]
fn f_core_31_caps_the_stack_and_drops_the_oldest_first() {
    let mut list = Vec::new();
    // Six distinct messages
    for (i, text) in ["1", "2", "3", "4", "5", "6"].into_iter().enumerate() {
        list = push_notification(&list, &note(NotificationLevel::Info, text), &format!("n{i}"));
    }
    assert_eq!(list.len(), MAX_VISIBLE_NOTIFICATIONS);
    assert_eq!(list.iter().map(|n| n.message.as_str()).collect::<Vec<_>>(), ["3", "4", "5", "6"]);
}

// Ported: core/test/features/tabs-notifications.test.ts "[F-CORE-31] errors stay longer than good news, actions add time, and dismissing ignores unknown ids"
#[test]
fn f_core_31_errors_stay_longer_actions_add_time_and_unknown_ids_are_ignored() {
    // A card with a title and an action
    use NotificationLevel::{Error, Success, Warning};
    assert!(notification_duration_of(Success) < notification_duration_of(Error));
    assert_eq!(get_notification_duration(Error, true), notification_duration_of(Error) + ACTION_EXTRA_MS);
    let input = NotificationInput {
        title: Some("Failed".to_owned()),
        action_label: Some("Try again".to_owned()),
        ..note(Error, "x")
    };
    let list = push_notification(&[], &input, "n1");
    assert_eq!(list[0].title.as_deref(), Some("Failed"));
    assert_eq!(list[0].action_label.as_deref(), Some("Try again"));
    assert_eq!(list[0].duration_ms, 12_000);
    // Problems interrupt, news waits
    assert_eq!(get_notification_politeness(Error), Politeness::Assertive);
    assert_eq!(get_notification_politeness(Warning), Politeness::Assertive);
    assert_eq!(get_notification_politeness(Success), Politeness::Polite);
    // Only the named card goes
    assert_eq!(dismiss_notification(&list, "n1"), []);
    assert_eq!(dismiss_notification(&list, "gone"), list);
}
