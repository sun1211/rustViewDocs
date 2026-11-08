// The notification stack (ShareX-style feedback): level icon, title, message, one action, close, a countdown that pauses
// under the pointer or keyboard focus. Rules (levels, durations, folding, cap) are core's; this file draws and times them.
import { useCallback, useState, type ReactElement } from "react";
import { getNotificationPoliteness, type NotificationItem } from "@viewdocs/core/features";
import { useCountdown } from "../dom-hooks.js";
import { t } from "../i18n.js";
import { Toast } from "./bars.js";

/** Props of the stack. */
export interface NotificationStackProps {
  readonly items: readonly NotificationItem[];
  readonly onDismiss: (id: string) => void;
  readonly onAction: (item: NotificationItem) => void;
}

/** The stack in the bottom-right corner above the status bar; nothing is drawn while there is nothing to say. */
export function NotificationStack({ items, onDismiss, onAction }: NotificationStackProps): ReactElement | undefined {
  // An empty stack leaves no empty region in the accessibility tree
  if (items.length === 0) return undefined;
  return (
    <div className="vd-toastzone" role="region" aria-label={t("ui.notify.region")} data-testid="toast-zone">
      {items.map((item) => <NotificationCard key={item.id} item={item} onDismiss={onDismiss} onAction={onAction} />)}
    </div>
  );
}

/** Props of one card. */
interface CardProps {
  readonly item: NotificationItem;
  readonly onDismiss: (id: string) => void;
  readonly onAction: (item: NotificationItem) => void;
}

/** One card with its own countdown: it pauses while hovered or focused so it never vanishes under the user's hand. */
function NotificationCard({ item, onDismiss, onAction }: CardProps): ReactElement {
  // Two reasons to pause: the pointer is over the card, or keyboard focus is inside it
  const [hovered, setHovered] = useState(false);
  const [focused, setFocused] = useState(false);
  const expire = useCallback(() => { onDismiss(item.id); }, [onDismiss, item.id]);
  // The card dismisses itself after its duration unless the user is pointing at it or has focus inside it
  const paused = hovered || focused;
  useCountdown(item.durationMs, paused, item.stamp, expire);
  // Hover and focus handlers sit on the wrapper so the whole card (action and close included) pauses the clock
  // The wrapper carries the live-region role: errors interrupt, news waits
  return (
    <div
      className="vd-toastwrap"
      role={getRole(item)}
      data-testid="toast"
      onPointerEnter={() => { setHovered(true); }}
      onPointerLeave={() => { setHovered(false); }}
      onFocus={() => { setFocused(true); }}
      onBlur={() => { setFocused(false); }}
    >
      <Toast
        tone={item.level}
        title={item.title}
        count={item.count}
        actionLabel={item.actionLabel}
        onAction={() => { onAction(item); }}
        onDismiss={() => { onDismiss(item.id); }}
        durationMs={item.durationMs}
        stamp={item.stamp}
        paused={paused}
      >
        {item.message}
      </Toast>
    </div>
  );
}

/** Problems are announced at once ("alert"); good news and information wait their turn ("status"). */
function getRole(item: NotificationItem): "alert" | "status" {
  return getNotificationPoliteness(item.level) === "assertive" ? "alert" : "status";
}
