// "Search Open Documents" (plan VS3-09, ADR 0025): a quick pick over the text of every open ViewDocs tab. Each tab has its own viewer and
// index in the worker; the worker asks them all and merges with core's `mergeSearchResponses`. Choosing a hit reveals its tab and hands
// the hit to that tab's webview, which opens its find bar at it, exactly as the palette does. Passage text is shown, never logged.
import * as vscode from "vscode";
import type { ChunkLocation } from "@viewdocs/core/domain";
import type { SessionHit } from "../../shared/messages.js";
import type { EngineSupervisor } from "../engine/engine-supervisor.js";
import type { SessionRegistry } from "../editor/session-registry.js";

/** Hits asked for per query. */
export const SEARCH_LIMIT = 30;
/** Quiet time after typing before the worker is asked (ms). */
export const SEARCH_DEBOUNCE_MS = 150;
/** How long to wait before asking again while documents are still being read (ms), and how many times at most. */
export const REFRESH_MS = 800;
export const MAX_REFRESHES = 25;
/** Longest label shown for a passage. */
const LABEL_CHARS = 140;

/** A pick item with the hit behind it. */
export interface SearchItem extends vscode.QuickPickItem {
  readonly hit: SessionHit;
}

/** "Page 3", "Slide 2" or "Sheet 1, row 4, column 2" (1-based, as the UI shows them). */
export function locationLabel(location: ChunkLocation): string {
  // The three kinds of place a passage can be in; the switch is exhaustive
  switch (location.kind) {
    case "page": return `Page ${location.index + 1}`;
    case "slide": return `Slide ${location.index + 1}`;
    case "cell": return `Sheet ${location.sheet + 1}, row ${location.row + 1}, column ${location.col + 1}`;
  }
}

/** One line of the passage for a label: whitespace folded, cut with an ellipsis. */
export function passageLabel(text: string): string {
  const flat = text.replace(/\s+/g, " ").trim();
  return flat.length > LABEL_CHARS ? `${flat.slice(0, LABEL_CHARS - 1)}…` : flat;
}

/** The pick item of a hit. `alwaysShow` keeps VS Code from filtering it again: the worker already ranked it. */
export function toSearchItem(sessionHit: SessionHit, documentName: string): SearchItem {
  const { hit } = sessionHit;
  return { label: passageLabel(hit.snippet.text), description: `${documentName} · ${locationLabel(hit.location)}`, alwaysShow: true, hit: sessionHit };
}

/** Opens the quick pick. */
export function createSearchOpenDocuments(deps: { readonly supervisor: EngineSupervisor; readonly registry: SessionRegistry }): () => Promise<void> {
  return async () => {
    // 1. Nothing to search without an open tab
    if (deps.registry.all().length === 0) {
      await vscode.window.showInformationMessage("No Doc Viewer documents are open.");
      return;
    }
    // 2. The pick: items are `alwaysShow` so VS Code does not filter the worker's ranking away, and a newer query makes older answers stale
    const pick = vscode.window.createQuickPick<SearchItem>();
    pick.placeholder = "Search the text of every open document";
    pick.matchOnDescription = false;
    let latest = 0;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let refreshes = 0;
    const run = async (value: string): Promise<void> => {
      const mine = ++latest;
      // An empty query clears the list
      if (value.trim() === "") { pick.items = []; pick.busy = false; pick.title = undefined; return; }
      pick.busy = true;
      const outcome = await deps.supervisor.search(value, SEARCH_LIMIT);
      // A newer query was typed while this one ran: its answer is the one to show
      if (mine !== latest) return;
      pick.items = outcome.hits.map((h) => toSearchItem(h, deps.registry.get(h.sessionId)?.name ?? ""));
      pick.busy = false;
      // Documents still being read can add hits: say so (the next keystroke asks again)
      pick.title = outcome.pending > 0 ? `Still reading ${outcome.pending} document${outcome.pending === 1 ? "" : "s"}…` : undefined;
      // 4. Documents still being read can add hits: ask again shortly (a bounded number of times), so the list completes by itself
      if (outcome.pending > 0 && refreshes < MAX_REFRESHES && pick.value === value) {
        refreshes++;
        timer = setTimeout(() => { void run(value); }, REFRESH_MS);
      }
    };
    pick.onDidChangeValue((value) => {
      refreshes = 0;
      if (timer !== undefined) clearTimeout(timer);
      timer = setTimeout(() => { void run(value); }, SEARCH_DEBOUNCE_MS);
    });
    // 3. Choosing a hit reveals its tab and hands the hit over (the tab opens its find bar at the passage)
    pick.onDidAccept(() => {
      // The first selected item is the hit chosen (the pick allows one)
      const chosen = pick.selectedItems[0];
      // Choosing a hit reveals its tab and hands it the hit; closing the list with Escape does nothing
      if (chosen) {
        const record = deps.registry.get(chosen.hit.sessionId);
        record?.reveal();
        record?.notify({ control: "find-hit", hit: chosen.hit.hit });
      }
      pick.hide();
    });
    pick.onDidHide(() => { if (timer !== undefined) clearTimeout(timer); pick.dispose(); });
    pick.show();
  };
}
