// The editor sessions of this window (plan VS2-04, G5): one record per open ViewDocs tab. Commands find the active tab here, the memory
// policy counts the visible ones, and the context keys follow it. Pure bookkeeping: no `vscode`, so it is unit-testable.
import type { DocumentKind } from "@viewdocs/core/domain";
import type { ToWebview } from "../../shared/messages.js";

/** What the registry needs to know about one tab. */
export interface SessionRecord {
  readonly id: string;
  /** Sends a control message to the tab's webview (held until it is ready). */
  readonly notify: (message: ToWebview) => void;
  /** Reveals the tab (a search hit picked in another tab). */
  readonly reveal: () => void;
  /** The tab's file name, for pickers (never logged). */
  readonly name: string;
  /** Requests this tab sent to the worker that are still waiting for an answer. */
  readonly inFlight: () => number;
  active: boolean;
  visible: boolean;
  kind: DocumentKind | undefined;
}

/** The sessions and who is active. */
export class SessionRegistry {
  private readonly records = new Map<string, SessionRecord>();
  private readonly listeners = new Set<() => void>();

  /** Adds a session. */
  add(record: SessionRecord): void {
    this.records.set(record.id, record);
    this.changed();
  }

  /** Removes a session (its tab closed). Removing twice does nothing. */
  remove(id: string): void {
    if (this.records.delete(id)) this.changed();
  }

  /** Updates whether a tab is active and visible. */
  setViewState(id: string, state: { readonly active: boolean; readonly visible: boolean }): void {
    const record = this.records.get(id);
    if (!record) return;
    // Nothing changed: no event (VS Code reports view state on many occasions)
    if (record.active === state.active && record.visible === state.visible) return;
    record.active = state.active;
    record.visible = state.visible;
    this.changed();
  }

  /** Records the kind of the document a tab shows. */
  setKind(id: string, kind: DocumentKind | undefined): void {
    const record = this.records.get(id);
    // An unknown tab, or a kind that did not change, is not an event
    if (!record || record.kind === kind) return;
    record.kind = kind;
    this.changed();
  }

  /** The active ViewDocs tab, if one is focused. */
  active(): SessionRecord | undefined {
    for (const record of this.records.values()) if (record.active) return record;
    return undefined;
  }

  /** One session by id. */
  get(id: string): SessionRecord | undefined {
    return this.records.get(id);
  }

  /** Every session, in the order they opened. */
  all(): readonly SessionRecord[] {
    return [...this.records.values()];
  }

  /** The number of tabs that are visible (their webview is on screen). */
  visibleCount(): number {
    let n = 0;
    for (const record of this.records.values()) if (record.visible) n++;
    return n;
  }

  /** Requests waiting for the worker over all tabs (the watchdog asks). */
  inFlightTotal(): number {
    let n = 0;
    for (const record of this.records.values()) n += record.inFlight();
    return n;
  }

  /** Subscribes to any change; returns how to stop. */
  onDidChange(listener: () => void): { dispose(): void } {
    this.listeners.add(listener);
    return { dispose: () => { this.listeners.delete(listener); } };
  }

  private changed(): void {
    for (const listener of [...this.listeners]) listener();
  }
}
