import { describe, expect, it } from "vitest";
import { pickActiveAfterClose, stepTab } from "../../src/features/tabs/index.js";
import {
  ACTION_EXTRA_MS, MAX_VISIBLE_NOTIFICATIONS, NOTIFICATION_DURATION_MS, dismissNotification, getNotificationDuration, getNotificationPoliteness, pushNotification,
  type NotificationItem,
} from "../../src/features/notifications/index.js";

/** Pushes several info notifications in order with sequential ids. */
function pushAll(texts: readonly string[]): readonly NotificationItem[] {
  // Each text is a distinct message, so none of them folds into another
  let list: readonly NotificationItem[] = [];
  texts.forEach((message, i) => { list = pushNotification(list, { level: "info", message }, `n${i}`); });
  return list;
}

describe("document tabs", () => {
  it("[F-CORE-30] closing a tab selects the tab that slides into its place, else the left neighbour", () => {
    // Middle tab: the right neighbour takes over, like a browser
    expect(pickActiveAfterClose(["a", "b", "c"], "b")).toBe("c");
    // Last tab: nothing to its right, so the left neighbour
    expect(pickActiveAfterClose(["a", "b", "c"], "c")).toBe("b");
    // First tab: the new first tab
    expect(pickActiveAfterClose(["a", "b", "c"], "a")).toBe("b");
    // The only tab: nothing is left to show
    expect(pickActiveAfterClose(["a"], "a")).toBeUndefined();
    // An unknown id changes nothing about the order; the first tab is the fallback
    expect(pickActiveAfterClose(["a", "b"], "zzz")).toBe("a");
  });

  it("[F-CORE-30] Ctrl+Tab steps forward and backward, wrapping at both ends", () => {
    const ids = ["a", "b", "c"];
    expect(stepTab(ids, "a", 1)).toBe("b");
    expect(stepTab(ids, "c", 1)).toBe("a");
    expect(stepTab(ids, "a", -1)).toBe("c");
    // Fewer than two tabs: nowhere to go
    expect(stepTab(["a"], "a", 1)).toBeUndefined();
    expect(stepTab([], undefined, 1)).toBeUndefined();
    // No active tab yet: forward picks the first, backward the last
    expect(stepTab(ids, undefined, 1)).toBe("a");
    expect(stepTab(ids, undefined, -1)).toBe("c");
  });
});

describe("notifications", () => {
  it("[F-CORE-31] stacks distinct notifications newest last and folds repeats into one card", () => {
    // Two different messages stack
    let list = pushNotification([], { level: "success", message: "Copied" }, "n1");
    list = pushNotification(list, { level: "info", message: "Opened" }, "n2");
    expect(list.map((n) => n.id)).toEqual(["n1", "n2"]);
    // The same message again folds: count grows and the countdown restarts, no new card
    const folded = pushNotification(list, { level: "success", message: "Copied" }, "n3");
    expect(folded).toHaveLength(2);
    expect(folded[0]).toMatchObject({ id: "n1", count: 2, stamp: 1 });
    // The same text at another level is a different notification
    expect(pushNotification(list, { level: "error", message: "Copied" }, "n4")).toHaveLength(3);
  });

  it("[F-CORE-31] caps the visible stack and drops the oldest first", () => {
    const list = pushAll(["1", "2", "3", "4", "5", "6"]);
    expect(list).toHaveLength(MAX_VISIBLE_NOTIFICATIONS);
    expect(list.map((n) => n.message)).toEqual(["3", "4", "5", "6"]);
  });

  it("[F-CORE-31] errors stay longer than good news, actions add time, and dismissing ignores unknown ids", () => {
    // Durations grow with severity, and a card with an action gets extra time to be reached
    expect(NOTIFICATION_DURATION_MS.success).toBeLessThan(NOTIFICATION_DURATION_MS.error);
    expect(getNotificationDuration("error", true)).toBe(NOTIFICATION_DURATION_MS.error + ACTION_EXTRA_MS);
    const list = pushNotification([], { level: "error", message: "x", title: "Failed", actionLabel: "Try again" }, "n1");
    expect(list[0]).toMatchObject({ title: "Failed", actionLabel: "Try again", durationMs: getNotificationDuration("error", true) });
    // Politeness: problems interrupt, news waits
    expect(getNotificationPoliteness("error")).toBe("assertive");
    expect(getNotificationPoliteness("warning")).toBe("assertive");
    expect(getNotificationPoliteness("success")).toBe("polite");
    // Dismissing removes only the named card; a stale id is a no-op
    expect(dismissNotification(list, "n1")).toEqual([]);
    expect(dismissNotification(list, "gone")).toEqual(list);
  });
});
