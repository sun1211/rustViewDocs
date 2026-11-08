// Notification rules (pure): levels, how long each stays, repeat folding and the cap on what is shown at once.
// Modelled on ShareX's balloon/toast feedback: a level icon, a short title, one optional action, errors linger longer.
// The UI owns timers and rendering; callbacks of actions stay in the UI (data here is serialisable).

/** How serious a notification is; it picks the icon, the colour, the screen-reader politeness and the duration. */
export type NotificationLevel = "success" | "info" | "warning" | "error";

/** What a caller asks to show. */
export interface NotificationInput {
  readonly level: NotificationLevel;
  readonly message: string;
  /** Optional bold first line (for example "This file can't be opened."). */
  readonly title?: string | undefined;
  /** Label of the single action button (for example "Try again"); the UI keeps what it does. */
  readonly actionLabel?: string | undefined;
}

/** A notification on screen. */
export interface NotificationItem {
  readonly id: string;
  readonly level: NotificationLevel;
  readonly title: string | undefined;
  readonly message: string;
  readonly actionLabel: string | undefined;
  /** How many identical notifications were folded into this one (1 = just one). */
  readonly count: number;
  /** Visible time before it dismisses itself, in ms. */
  readonly durationMs: number;
  /** Bumps on every fold so the UI restarts the countdown. */
  readonly stamp: number;
}

/** At most this many cards are visible; the oldest leaves first. */
export const MAX_VISIBLE_NOTIFICATIONS = 4;

/** Visible time per level in ms: good news is brief, problems stay long enough to read and act on. */
export const NOTIFICATION_DURATION_MS: Readonly<Record<NotificationLevel, number>> = {
  success: 3000,
  info: 4000,
  warning: 6000,
  error: 9000,
};

/** Extra time when the card carries an action, so the user can reach it. */
export const ACTION_EXTRA_MS = 3000;

/** Visible time of a notification: the level's time, plus extra when there is an action to take. */
export function getNotificationDuration(level: NotificationLevel, hasAction: boolean): number {
  return NOTIFICATION_DURATION_MS[level] + (hasAction ? ACTION_EXTRA_MS : 0);
}

/** Warnings and errors interrupt a screen reader; the rest wait their turn. */
export function getNotificationPoliteness(level: NotificationLevel): "polite" | "assertive" {
  return level === "error" || level === "warning" ? "assertive" : "polite";
}

/** True when two notifications say the same thing (level, title, message and action label). */
function isSame(a: NotificationItem, input: NotificationInput): boolean {
  return a.level === input.level && a.title === input.title && a.message === input.message && a.actionLabel === input.actionLabel;
}

/** Adds a notification: a repeat of one already shown folds into it (count + 1, countdown restarts), others stack. */
export function pushNotification(list: readonly NotificationItem[], input: NotificationInput, id: string): readonly NotificationItem[] {
  // 1. A repeat (the same copy action twice) must not stack identical cards: fold it into the existing one
  const existing = list.find((item) => isSame(item, input));
  if (existing) {
    const folded: NotificationItem = { ...existing, count: existing.count + 1, stamp: existing.stamp + 1 };
    return list.map((item) => (item.id === existing.id ? folded : item));
  }
  // 2. A new card goes last (newest at the bottom, nearest the user's eye)
  const fresh: NotificationItem = {
    id,
    level: input.level,
    title: input.title,
    message: input.message,
    actionLabel: input.actionLabel,
    count: 1,
    durationMs: getNotificationDuration(input.level, input.actionLabel !== undefined),
    stamp: 0,
  };
  // 3. Over the cap the oldest cards leave first, so the stack never covers the document
  return [...list, fresh].slice(-MAX_VISIBLE_NOTIFICATIONS);
}

/** Removes a notification; an unknown id (already expired) changes nothing. */
export function dismissNotification(list: readonly NotificationItem[], id: string): readonly NotificationItem[] {
  return list.filter((item) => item.id !== id);
}
