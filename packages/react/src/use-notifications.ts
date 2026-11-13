// Notification state for the app shell: core's rules (fold, cap, duration) over React state, plus the callbacks of actions. Shared by ui-dom and ui-native.
import { useCallback, useRef, useState } from "react";
import { dismissNotification, pushNotification, type NotificationItem, type NotificationLevel } from "@viewdocs/core/features";

/** Options of a notification beyond its text. */
export interface NotifyOptions {
  /** Defaults to "info". */
  readonly level?: NotificationLevel | undefined;
  readonly title?: string | undefined;
  /** One action on the card, for example "Try again". */
  readonly action?: { readonly label: string; readonly run: () => void } | undefined;
}

/** Shows a notification. */
export type Notify = (text: string, options?: NotifyOptions) => void;

/** The shell's notification API. */
export interface Notifications {
  readonly items: readonly NotificationItem[];
  readonly notify: Notify;
  readonly dismiss: (id: string) => void;
  /** Runs the card's action and closes the card. */
  readonly runAction: (item: NotificationItem) => void;
}

/** What identifies "the same" notification, so a folded repeat keeps the action registered for it. */
function keyOf(level: NotificationLevel, title: string | undefined, message: string): string {
  return `${level}|${title ?? ""}|${message}`;
}

/** Holds the visible notifications. */
export function useNotifications(): Notifications {
  const [items, setItems] = useState<readonly NotificationItem[]>([]);
  const seq = useRef(0);
  // Action callbacks live here (not in core: they are UI closures); keyed by what the card says
  const actions = useRef(new Map<string, () => void>());

  const notify = useCallback<Notify>((text, options) => {
    // 1. Ids are sequential per window: they only need to be unique among the cards on screen
    seq.current += 1;
    const level = options?.level ?? "info";
    // 2. Remember what the action does, then hand the data part to core's rules
    if (options?.action) actions.current.set(keyOf(level, options.title, text), options.action.run);
    setItems((prev) => pushNotification(prev, { level, message: text, title: options?.title, actionLabel: options?.action?.label }, `n${seq.current}`));
  }, []);

  const dismiss = useCallback((id: string) => {
    setItems((prev) => {
      // 3. Forget the action of a card that leaves, so the map does not grow
      const gone = prev.find((item) => item.id === id);
      if (gone) actions.current.delete(keyOf(gone.level, gone.title, gone.message));
      return dismissNotification(prev, id);
    });
  }, []);

  const runAction = useCallback((item: NotificationItem) => {
    // 4. Run first, then close: the action may open another notification
    actions.current.get(keyOf(item.level, item.title, item.message))?.();
    dismiss(item.id);
  }, [dismiss]);

  return { items, notify, dismiss, runAction };
}
