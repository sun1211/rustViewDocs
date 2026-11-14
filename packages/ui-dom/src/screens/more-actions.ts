// Performs a More-menu action: persists the preference through the viewer API and, for Word, applies it to the engine.
import type { ViewerApi, ViewerDocument } from "@viewdocs/core/services";
import type { DocumentUi } from "@viewdocs/react";
import { t } from "../i18n.js";
import type { MoreAction } from "../logic/more-items.js";
import type { HostBridge } from "./host.js";
import type { Panel } from "./screen-context.js";
import type { Notify } from "./use-notifications.js";

/** Everything an action may touch. */
export interface ActionContext {
  readonly viewer: ViewerApi;
  readonly doc: ViewerDocument;
  readonly ui: DocumentUi;
  readonly patch: (patch: Partial<DocumentUi>) => void;
  readonly openPanel: (panel: Panel) => void;
  readonly notify: Notify;
  /** The host's "reopen with the text editor", when it offers one. */
  readonly reopenAsText?: (() => void) | undefined;
}

/** The host's "reopen with the text editor" as a plain function, or `undefined` when the host has none. */
export function reopenHandler(host: HostBridge): (() => void) | undefined {
  // Only hosts that own the editors (an embedded shell) offer it
  if (host.reopenAsText === undefined) return undefined;
  return () => { host.reopenAsText?.(); };
}

/** Runs one action. Failures surface as typed errors to the caller, which shows a toast. */
export async function applyMoreAction(action: MoreAction, ctx: ActionContext): Promise<void> {
  // Preferences are persisted first so a failure does not leave the engine and the saved state apart
  // Word-only actions also change the engine's view
  // Local UI toggles (notes, grid) need no host call
  const { viewer, doc, ui, patch } = ctx;
  switch (action.type) {
    case "layout":
      // Page layout is a preference for every Word document
      await viewer.updateView({ layout: action.next });
      return;
    case "markup":
      // Tracked changes and comments: the engine re-lays out, and the choice is remembered
      await viewer.updateView({ showMarkup: action.next });
      await viewer.setWordView(doc.id, { markup: action.next });
      return;
    case "field-codes":
      await viewer.updateView({ showFieldCodes: action.next });
      await viewer.setWordView(doc.id, { fieldCodes: action.next });
      return;
    case "paper":
      await viewer.updateView({ paper: action.next });
      await viewer.setWordView(doc.id, { paper: action.next });
      return;
    case "gridlines":
      await viewer.updateView({ showGridlines: action.next });
      return;
    case "recalc":
      // Recalculation is off by default and runs only on request, under a time limit in the host (convention §11.4)
      await viewer.recalc(doc.id, undefined);
      ctx.notify(t("ui.recalculated"), { level: "success" });
      return;
    case "notes":
      patch({ notesOpen: !ui.notesOpen });
      return;
    case "slide-grid":
      patch({ gridOpen: !ui.gridOpen });
      return;
    case "status":
      await viewer.updateView({ showStatusBar: action.next });
      return;
    case "theme":
      await viewer.updateView({ appTheme: action.next });
      return;
    case "properties":
      ctx.openPanel("info");
      return;
    case "shortcuts":
      ctx.openPanel("shortcuts");
      return;
    case "reopen-as-text":
      // The host owns the editors: it reopens this file in its text editor
      ctx.reopenAsText?.();
      return;
  }
}
