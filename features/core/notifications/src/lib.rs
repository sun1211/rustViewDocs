//! L3: the notification stack: tone, countdown, repeat rule and at most four cards. The rules are `viewer-model`'s; this
//! feature keeps the cards, their actions and their timers.
// Ported: $SRC packages/react/src/use-notifications.ts, packages/ui-dom/src/dom-hooks.ts (useCountdown)

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use vd_contracts::EngineRestarted;
use vd_kernel::i18n::t;
use vd_kernel::{Command, CommandError, CommandRequest, Ctx, Feature, InstallError, Installer};
use vd_viewer_model::notifications::{
    MAX_VISIBLE_NOTIFICATIONS, NotificationInput, NotificationItem, NotificationLevel, dismiss_notification,
    push_notification,
};

/// The cards on screen, oldest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notifications {
    pub items: Vec<NotificationItem>,
    /// What the button of a card runs, by card id.
    actions: BTreeMap<String, NotificationAction>,
    /// Cards under the pointer or the keyboard focus: their countdown waits.
    held: BTreeSet<String>,
    /// The card whose button was clicked last, as long as it would have stayed: "Try again" that fails in the same way brings
    /// it back and counts.
    answered: Option<NotificationItem>,
    shown_so_far: u64,
}

/// The button of a card: its text and the command it runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NotificationAction {
    pub label: String,
    pub command: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShowParams {
    /// Translated text.
    pub message: String,
    #[serde(default)]
    pub level: NotificationLevel,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub action: Option<NotificationAction>,
}

fn timer_key(id: &str) -> String {
    format!("notifications.{id}")
}

/// Takes a card away with everything that belongs to it; an unknown id changes nothing.
fn close(ctx: &mut Ctx<'_>, id: &str) -> Result<(), CommandError> {
    // Its countdown must not run on
    ctx.cancel_timer(&timer_key(id));
    let stack = ctx.slice_mut::<Notifications>()?;
    stack.items = dismiss_notification(&stack.items, id);
    stack.actions.remove(id);
    stack.held.remove(id);
    // Also one that is only remembered
    stack.answered.take_if(|card| card.id == id);
    Ok(())
}

/// Shows a card, or counts a repeat of one that is on screen.
pub struct Show;

impl Command for Show {
    const ID: &'static str = "notifications.show";
    type Params = ShowParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, params: ShowParams) -> Result<(), CommandError> {
        let ShowParams { message, level, title, action } = params;
        let input = NotificationInput { level, message, title, action_label: action.as_ref().map(|a| a.label.clone()) };
        // Ids only have to differ among the cards on screen
        let stack = ctx.slice_mut::<Notifications>()?;
        stack.shown_so_far += 1;
        let id = format!("n{}", stack.shown_so_far);
        // The card of the last click comes back when it says the same; two cards mean that it does not
        let returned =
            stack.answered.take_if(|card| push_notification(std::slice::from_ref(card), &input, &id).len() == 1);
        let before: Vec<_> = stack.items.iter().cloned().chain(returned).collect();
        let mut after = push_notification(&before, &input, &id);
        // One that comes back is one more, and the cap holds for it too
        after.drain(..after.len().saturating_sub(MAX_VISIBLE_NOTIFICATIONS));
        // Cards over the cap left, the oldest first
        let gone: Vec<String> = stack
            .items
            .iter()
            .filter(|old| after.iter().all(|new| new.id != old.id))
            .map(|old| old.id.clone())
            .collect();
        // The one card that is new or whose stamp grew
        let shown = after.iter().find(|new| !stack.items.contains(new)).cloned();
        stack.items = after;
        for id in gone {
            close(ctx, &id)?;
        }
        let Some(shown) = shown else { return Ok(()) };
        let stack = ctx.slice_mut::<Notifications>()?;
        // A repeat runs what was asked for last
        if let Some(action) = action {
            stack.actions.insert(shown.id.clone(), action);
        }
        let is_held = stack.held.contains(&shown.id);
        // The full time, also for a repeat; it waits while the card is held
        let key = timer_key(&shown.id);
        ctx.schedule(&key, Duration::from_millis(shown.duration_ms), CommandRequest::of::<Dismiss>(shown.id));
        if is_held {
            ctx.pause_timer(&key);
        }
        Ok(())
    }
}

/// Closes a card: its time is up, or the user closed it.
pub struct Dismiss;

impl Command for Dismiss {
    const ID: &'static str = "notifications.dismiss";
    type Params = String;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, id: String) -> Result<(), CommandError> {
        close(ctx, &id)
    }
}

/// Runs the action of a card and closes the card. It is remembered for the time it would have stayed.
pub struct Act;

impl Command for Act {
    const ID: &'static str = "notifications.act";
    type Params = String;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, id: String) -> Result<(), CommandError> {
        // The action is a command like any other, with every check
        if let Some(action) = ctx.slice::<Notifications>()?.actions.get(&id).cloned() {
            ctx.enqueue(CommandRequest::named(&action.command, action.params));
        }
        let card = ctx.slice::<Notifications>()?.items.iter().find(|card| card.id == id).cloned();
        close(ctx, &id)?;
        // Later the same message is news again
        if let Some(card) = card {
            let time = Duration::from_millis(card.duration_ms);
            ctx.schedule(&timer_key(&id), time, CommandRequest::of::<Dismiss>(id));
            ctx.slice_mut::<Notifications>()?.answered = Some(card);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoldParams {
    pub id: String,
    pub held: bool,
}

/// Stops the countdown while the pointer or the focus is on the card, and lets it go on afterwards.
pub struct Hold;

impl Command for Hold {
    const ID: &'static str = "notifications.hold";
    type Params = HoldParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, HoldParams { id, held }: HoldParams) -> Result<(), CommandError> {
        let stack = ctx.slice_mut::<Notifications>()?;
        // The card may have closed in the meantime
        if !stack.items.iter().any(|item| item.id == id) {
            return Ok(());
        }
        // The timer keeps the time that is left
        let key = timer_key(&id);
        if held {
            stack.held.insert(id);
            ctx.pause_timer(&key);
        } else {
            stack.held.remove(&id);
            ctx.resume_timer(&key);
        }
        Ok(())
    }
}

pub struct NotificationsFeature;

impl Feature for NotificationsFeature {
    fn id(&self) -> &'static str {
        "notifications"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        installer.slice(Notifications::default())?;
        // `Dismiss` is also what the countdown runs
        installer.command::<Show>()?;
        installer.command::<Dismiss>()?;
        installer.command::<Act>()?;
        installer.command::<Hold>()?;
        // The documents are gone, so the user has to know why; the first start says nothing
        installer.on(|_view, _event: &EngineRestarted, out| {
            out.push(CommandRequest::of::<Show>(ShowParams {
                message: t("ui.engine.restarted", &[]),
                level: NotificationLevel::Info,
                title: None,
                action: None,
            }));
        });
        Ok(())
    }
}
