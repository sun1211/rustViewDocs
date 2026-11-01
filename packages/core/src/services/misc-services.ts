import type { FindHit, OutlineItem } from "../domain/models.js";
import { DEFAULT_VIEW_SETTINGS, clampZoom, type ViewSettings } from "../domain/models.js";
import { classifyLink } from "../formats/links.js";
import { normalizeQuery, SearchSession } from "../features/search.js";
import { SlideShow } from "../features/slide-show.js";
import type { DocumentHandle, SheetHit, SlidesHandle } from "../interfaces/engine.js";
import type { KeyValueStore, LinkLauncher, ViewInteraction, Clock } from "../interfaces/platform.js";

export type AnyHit = (FindHit & { sheet?: undefined }) | (SheetHit & { sheet: number });

export class SearchService {
  private token = 0;
  /** A newer search invalidates an older one still in flight (returns undefined for the stale call). */
  async search(h: DocumentHandle, query: string): Promise<SearchSession<AnyHit> | undefined> {
    // Each search gets a ticket; a newer search makes older tickets stale
    const my = ++this.token;
    const q = normalizeQuery(query);
    let hits: AnyHit[] = [];
    if (q) {
      // Sheets search every tab and tag hits with their sheet index
      if (h.kind === "sheet") {
        for (let i = 0; i < h.sheets.length; i++) for (const s of h.sheet(i).find(q)) hits.push({ ...s, sheet: i });
      } else {
        // Word and slides engines search their own text layer
        hits = (await h.find(q)) as AnyHit[];
      }
    }
    // Stale result: a newer search started while this one ran, so drop it
    return my === this.token ? new SearchSession(q, hits) : undefined;
  }
}

export class OutlineService {
  async outline(h: DocumentHandle): Promise<OutlineItem[]> { return h.outline(); }
}

export class LinkService {
  constructor(private readonly deps: { launcher: LinkLauncher; interaction: ViewInteraction }) {}
  /** Returns what happened so the UI can navigate for internal anchors. */
  async activate(raw: string): Promise<{ result: "internal"; anchor: string } | { result: "opened" | "declined" | "blocked" }> {
    // Policy lives in core (convention §11.4): classify before doing anything
    const c = classifyLink(raw);
    if (c.type === "internal") return { result: "internal", anchor: c.anchor };
    // Dangerous or unknown schemes never leave the app
    if (c.type === "blocked") return { result: "blocked" };
    // External navigation always needs the user's explicit confirmation
    if (!(await this.deps.interaction.confirmExternalLink(c.url))) return { result: "declined" };
    await this.deps.launcher.open(c.url);
    return { result: "opened" };
  }
}

export class SlideShowService {
  create(deck: SlidesHandle, opts?: { showHidden?: boolean }): SlideShow { return new SlideShow(deck, opts); }
}

export interface RecentFile { name: string; sourceId: string; openedAt: number }

export class RecentFilesService {
  private static readonly KEY = "recents.v1";
  constructor(private readonly store: KeyValueStore, private readonly clock: Clock, private readonly max = 20) {}

  async list(): Promise<RecentFile[]> {
    // Missing key: first run, nothing stored yet
    const raw = await this.store.get(RecentFilesService.KEY);
    if (!raw) return [];
    try {
      // Stored data is untrusted: validate its shape instead of casting
      const v: unknown = JSON.parse(raw);
      if (!Array.isArray(v)) return [];
      // Drop malformed entries rather than failing the whole list
      return v.filter((x): x is RecentFile => !!x && typeof x.name === "string" && typeof x.sourceId === "string" && typeof x.openedAt === "number");
    } catch { return []; }
  }
  /** Stores name and opaque source id only, never content. */
  async add(name: string, sourceId: string): Promise<RecentFile[]> {
    // Re-opening a file moves it to the top instead of duplicating it
    const rest = (await this.list()).filter((r) => r.sourceId !== sourceId);
    // Keep at most `max` entries (newest first); only the name and opaque id are stored, never contents
    const next = [{ name, sourceId, openedAt: this.clock.now() }, ...rest].slice(0, this.max);
    await this.store.set(RecentFilesService.KEY, JSON.stringify(next));
    return next;
  }
  async clear(): Promise<void> { await this.store.set(RecentFilesService.KEY, "[]"); }
}

export class SettingsService {
  private static readonly KEY = "settings.v1";
  constructor(private readonly store: KeyValueStore) {}

  async load(): Promise<ViewSettings> {
    const raw = await this.store.get(SettingsService.KEY);
    if (!raw) return { ...DEFAULT_VIEW_SETTINGS };
    try { return SettingsService.validate(JSON.parse(raw)); } catch { return { ...DEFAULT_VIEW_SETTINGS }; }
  }
  async save(s: Partial<ViewSettings>): Promise<ViewSettings> {
    const next = SettingsService.validate({ ...(await this.load()), ...s });
    await this.store.set(SettingsService.KEY, JSON.stringify(next));
    return next;
  }
  /** Unknown or invalid fields fall back to defaults, so a corrupt store never blocks startup. */
  static validate(v: unknown): ViewSettings {
    // Anything that is not an object becomes {}, so every field falls back to its default
    const o = (v && typeof v === "object" ? v : {}) as Record<string, unknown>;
    const d = DEFAULT_VIEW_SETTINGS;
    // Enum fields accept only listed values
    const pick = <T extends string>(x: unknown, allowed: readonly T[], f: T): T => (allowed as readonly unknown[]).includes(x) ? (x as T) : f;
    return {
      // Numbers are clamped, wrong types fall back to defaults
      zoom: typeof o.zoom === "number" ? clampZoom(o.zoom) : d.zoom,
      layout: pick(o.layout, ["continuous", "single", "facing"] as const, d.layout),
      theme: pick(o.theme, ["light", "dark", "sepia"] as const, d.theme),
      showGridlines: typeof o.showGridlines === "boolean" ? o.showGridlines : d.showGridlines,
      showFormulas: typeof o.showFormulas === "boolean" ? o.showFormulas : d.showFormulas,
    };
  }
}
