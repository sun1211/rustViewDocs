// settings.json: view preferences only, zod-validated, versioned, unknown keys preserved (architect §5.3).

import { z } from "zod";
import { DOCUMENT_KINDS, type RecentFile, type ViewSettings } from "../domain/models.js";
import { DEFAULT_VIEW_SETTINGS, updateViewSettings } from "../features/view-settings/view-settings.js";
import { addRecent } from "../features/recents/recents.js";
import type { Clock, KeyValueStore } from "../interfaces/platform.js";
import { StorageError } from "../errors/index.js";

/** Storage key of the settings document. */
export const SETTINGS_KEY = "settings.json";
/** Current schema version (writers emit this; readers accept older ones). */
export const SETTINGS_VERSION = 1;

/** Recent-file entry schema. */
const recentSchema = z.object({ name: z.string(), sourceId: z.string(), kind: z.enum(DOCUMENT_KINDS).optional(), openedAt: z.number() });
/** View settings schema; each field falls back to its default when invalid. */
const viewSchema = z.object({
  zoom: z.number().catch(DEFAULT_VIEW_SETTINGS.zoom),
  layout: z.enum(["continuous", "single", "facing"]).catch(DEFAULT_VIEW_SETTINGS.layout),
  paper: z.enum(["light", "dark", "sepia"]).catch(DEFAULT_VIEW_SETTINGS.paper),
  // Absent or anything but light/dark (older files hold "system", which no longer exists) reads as "not chosen yet"
  appTheme: z.enum(["light", "dark"]).optional().catch(undefined),
  showMarkup: z.boolean().catch(DEFAULT_VIEW_SETTINGS.showMarkup),
  showFieldCodes: z.boolean().catch(DEFAULT_VIEW_SETTINGS.showFieldCodes),
  showGridlines: z.boolean().catch(DEFAULT_VIEW_SETTINGS.showGridlines),
  showFormulas: z.boolean().catch(DEFAULT_VIEW_SETTINGS.showFormulas),
  // Added after the first release: files written before it lack these keys and read as the defaults
  showSidebar: z.boolean().catch(DEFAULT_VIEW_SETTINGS.showSidebar),
  showStatusBar: z.boolean().catch(DEFAULT_VIEW_SETTINGS.showStatusBar),
});
/** The whole document; `.loose()` keeps unknown keys written by newer versions. */
const settingsSchema = z.object({
  version: z.number().catch(SETTINGS_VERSION),
  view: viewSchema.catch(DEFAULT_VIEW_SETTINGS),
  recents: z.array(z.unknown()).catch([]),
}).loose();

/** Parsed settings document. */
export interface SettingsDocument { readonly version: number; readonly view: ViewSettings; readonly recents: readonly RecentFile[]; readonly extra: Readonly<Record<string, unknown>> }

/** Parses stored JSON; never throws: corrupt storage yields defaults (startup must not be blocked). */
export function decodeSettings(raw: string | undefined): SettingsDocument {
  let json: unknown = {};
  // Missing or unparsable JSON is treated as an empty document
  if (raw !== undefined) { try { json = JSON.parse(raw); } catch { json = {}; } }
  const parsed = settingsSchema.safeParse(json && typeof json === "object" ? json : {});
  const data = parsed.success ? parsed.data : settingsSchema.parse({});
  // Recents: keep only valid entries
  const recents = data.recents.flatMap((r) => { const p = recentSchema.safeParse(r); return p.success ? [p.data as RecentFile] : []; });
  const { version: _v, view, recents: _r, ...extra } = data;
  return { version: SETTINGS_VERSION, view: updateViewSettings(DEFAULT_VIEW_SETTINGS, view as Partial<ViewSettings>), recents, extra };
}

/** Serialises settings with the current version; unknown keys are written back unchanged. */
export function encodeSettings(doc: SettingsDocument): string {
  return JSON.stringify({ ...doc.extra, version: SETTINGS_VERSION, view: doc.view, recents: doc.recents });
}

/** Reads and writes preferences and recent files. */
export class SettingsService {
  private doc: SettingsDocument;

  constructor(private readonly store: KeyValueStore, private readonly clock: Clock) {
    this.doc = decodeSettings(store.get(SETTINGS_KEY));
  }

  /** Current view preferences. */
  get view(): ViewSettings { return this.doc.view; }
  /** Recent files, newest first. */
  get recents(): readonly RecentFile[] { return this.doc.recents; }

  /** Updates view preferences and persists them. */
  updateView(patch: Partial<ViewSettings>): ViewSettings {
    this.doc = { ...this.doc, view: updateViewSettings(this.doc.view, patch) };
    this.save();
    return this.doc.view;
  }

  /** Records an opened file (name + opaque id only). */
  addRecent(name: string, sourceId: string, kind?: RecentFile["kind"]): readonly RecentFile[] {
    // Stamp the open time, dedupe and bound the list, then persist
    const entry: RecentFile = kind ? { name, sourceId, kind, openedAt: this.clock.now() } : { name, sourceId, openedAt: this.clock.now() };
    this.doc = { ...this.doc, recents: addRecent(this.doc.recents, entry) };
    this.save();
    return this.doc.recents;
  }

  /** Clears the recent list. */
  clearRecents(): void {
    this.doc = { ...this.doc, recents: [] };
    this.save();
  }

  /** Writes through the store; adapters make it atomic (temp + rename on desktop). */
  private save(): void {
    try { this.store.set(SETTINGS_KEY, encodeSettings(this.doc)); } catch (e) { throw new StorageError("could not write settings", { cause: e }); }
  }
}
