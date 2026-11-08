// Turns the outcome of a link activation into UI feedback (navigation, or a short message).
import type { LinkResult } from "@viewdocs/core/services";
import { t } from "../i18n.js";
import type { Notify } from "./use-notifications.js";

/** The places a link can take the user, per document kind; unused ones are omitted. */
export interface LinkHandlers {
  readonly goPage?: (index: number) => void;
  readonly goSlide?: (index: number) => void;
  readonly goCell?: (sheet: string, row: number, col: number) => void;
  readonly notify: Notify;
}

/** Performs what `activateLink` decided. */
export function handleLinkOutcome(outcome: LinkResult, h: LinkHandlers): void {
  // Navigation targets differ per document kind
  // Handlers a kind does not have are simply absent
  // Anything but "navigate" has already been handled in core (opened, declined) or needs a message (blocked, dead)
  if (outcome.result === "blocked") h.notify(t("ui.link.blocked"), { level: "warning" });
  else if (outcome.result === "dead") h.notify(t("ui.link.dead"), { level: "info" });
  else if (outcome.result === "navigate") {
    const to = outcome.to;
    if (to.kind === "page") h.goPage?.(to.page);
    else if (to.kind === "slide") (h.goSlide ?? h.goPage)?.(to.slide);
    else if (to.kind === "cell") h.goCell?.(to.sheet, to.row, to.col);
  }
}
