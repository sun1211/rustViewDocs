//! Notification rules (`$SRC` `notifications/notifications.ts`): levels, durations, repeat folding and the cap.
//! The UI owns timers and drawing.

/// How serious a notification is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationLevel {
    Success,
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
    todo!()
}

/// The level's time, plus the extra when there is an action.
#[must_use]
pub fn get_notification_duration(level: NotificationLevel, has_action: bool) -> u64 {
    todo!()
}

/// Warnings and errors interrupt a screen reader.
#[must_use]
pub fn get_notification_politeness(level: NotificationLevel) -> Politeness {
    todo!()
}

/// True when both say the same thing.
fn is_same(item: &NotificationItem, input: &NotificationInput) -> bool {
    todo!()
}

/// Adds a notification: a repeat folds into the card on screen, others stack.
#[must_use]
pub fn push_notification(list: &[NotificationItem], input: &NotificationInput, id: &str) -> Vec<NotificationItem> {
    todo!()
}

/// Removes a card; an unknown id changes nothing.
#[must_use]
pub fn dismiss_notification(list: &[NotificationItem], id: &str) -> Vec<NotificationItem> {
    todo!()
}
