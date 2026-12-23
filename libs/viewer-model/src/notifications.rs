//! Notification rules (`$SRC` `notifications/notifications.ts`): levels, durations, repeat folding and the cap.
//! The UI owns timers and drawing.

use serde::{Deserialize, Serialize};

/// How serious a notification is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NotificationLevel {
    Success,
    #[default]
    Info,
    Warning,
    Error,
}

/// How a screen reader is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Politeness {
    Polite,
    Assertive,
}

/// What a caller asks to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationInput {
    pub level: NotificationLevel,
    pub message: String,
    pub title: Option<String>,
    pub action_label: Option<String>,
}

/// A notification on screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationItem {
    pub id: String,
    pub level: NotificationLevel,
    pub title: Option<String>,
    pub message: String,
    pub action_label: Option<String>,
    /// Identical notifications folded into this one.
    pub count: u32,
    pub duration_ms: u64,
    /// Bumps on every fold so the countdown restarts.
    pub stamp: u32,
}

/// Cards visible at once; the oldest leaves first.
pub const MAX_VISIBLE_NOTIFICATIONS: usize = 4;
/// Extra time when the card carries an action.
pub const ACTION_EXTRA_MS: u64 = 3000;

/// Visible time of a level.
#[must_use]
pub fn notification_duration_of(level: NotificationLevel) -> u64 {
    // Good news is brief; problems stay long enough to read and act on
    match level {
        NotificationLevel::Success => 3000,
        NotificationLevel::Info => 4000,
        NotificationLevel::Warning => 6000,
        NotificationLevel::Error => 9000,
    }
}

/// The level's time, plus the extra when there is an action.
#[must_use]
pub fn get_notification_duration(level: NotificationLevel, has_action: bool) -> u64 {
    notification_duration_of(level) + if has_action { ACTION_EXTRA_MS } else { 0 }
}

/// Warnings and errors interrupt a screen reader.
#[must_use]
pub fn get_notification_politeness(level: NotificationLevel) -> Politeness {
    // Problems interrupt, news waits
    match level {
        NotificationLevel::Error | NotificationLevel::Warning => Politeness::Assertive,
        NotificationLevel::Success | NotificationLevel::Info => Politeness::Polite,
    }
}

/// True when both say the same thing.
fn is_same(item: &NotificationItem, input: &NotificationInput) -> bool {
    // Level, title, message and action label
    item.level == input.level
        && item.title == input.title
        && item.message == input.message
        && item.action_label == input.action_label
}

/// Adds a notification: a repeat folds into the card on screen, others stack.
#[must_use]
pub fn push_notification(list: &[NotificationItem], input: &NotificationInput, id: &str) -> Vec<NotificationItem> {
    let mut out = list.to_vec();
    // A repeat must not stack identical cards: count it and restart the countdown
    if let Some(existing) = out.iter_mut().find(|item| is_same(item, input)) {
        existing.count = existing.count.saturating_add(1);
        existing.stamp = existing.stamp.saturating_add(1);
        return out;
    }
    // A new card goes last, nearest the eye
    out.push(NotificationItem {
        id: id.to_owned(),
        level: input.level,
        title: input.title.clone(),
        message: input.message.clone(),
        action_label: input.action_label.clone(),
        count: 1,
        duration_ms: get_notification_duration(input.level, input.action_label.is_some()),
        stamp: 0,
    });
    // Over the cap the oldest leave first
    let excess = out.len().saturating_sub(MAX_VISIBLE_NOTIFICATIONS);
    out.split_off(excess)
}

/// Removes a card; an unknown id changes nothing.
#[must_use]
pub fn dismiss_notification(list: &[NotificationItem], id: &str) -> Vec<NotificationItem> {
    list.iter().filter(|item| item.id != id).cloned().collect()
}
