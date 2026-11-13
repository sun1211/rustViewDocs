// Composition of the core services into one `ViewerService`, written once and reused by every app (architect §4.6).
// Apps pass in their adapters (engine, file source, key-value store, clipboard, link launcher); everything else is core.
import type { FontFile, OpenLimits } from "../domain/models.js";
import type { SearchLimits } from "../domain/search.js";
import { renderBudgetFor, searchLimitsFor, type LimitsProfile } from "../formats/limits.js";
import type { PlatformDeclaration } from "../features/capabilities/capabilities.js";
import type { DocumentEngine } from "../interfaces/document-engine.js";
import type { Clipboard, Clock, FileSource, FontProvider, KeyValueStore, LinkLauncher } from "../interfaces/platform.js";
import type { Log } from "../log/log.js";
import { AppService } from "./app-service.js";
import type { Scheduler } from "./deadline.js";
import { DocumentService } from "./document-service.js";
import { FontService } from "./font-service.js";
import { HybridSearchService } from "./hybrid-search-service.js";
import { IndexingService } from "./indexing-service.js";
import { LinkService } from "./link-service.js";
import { OutlineService } from "./outline-service.js";
import { RecentFilesService } from "./recent-files-service.js";
import { RenderService } from "./render-service.js";
import { SearchService } from "./search-service.js";
import { SelectionService } from "./selection-service.js";
import { SettingsService } from "./settings-service.js";
import { SheetService } from "./sheet-service.js";
import { SlideShowService } from "./slide-show-service.js";
import { ViewService } from "./view-service.js";
import { DialogQueue } from "./viewer-dialogs.js";
import { ViewerService } from "./viewer-service.js";

/** Everything an app provides to get a working viewer. */
export interface CreateViewerDeps {
  readonly engine: DocumentEngine;
  readonly files: FileSource;
  readonly store: KeyValueStore;
  readonly clock: Clock;
  readonly clipboard: Clipboard;
  readonly launcher: LinkLauncher;
  readonly limits: OpenLimits;
  /** What this platform supports (merged with the engine's capabilities). */
  readonly platform: PlatformDeclaration;
  /** The bundled font pack, registered with the engine at start. */
  readonly fontPack: readonly FontFile[];
  readonly fontProvider?: FontProvider;
  readonly log?: Log;
  readonly scheduler?: Scheduler;
  readonly newId?: () => string;
  /** The platform profile the budgets default from (default `desktop`). */
  readonly profile?: LimitsProfile;
  /** Byte budget of the host's bitmap cache (default: `renderBudgetFor(profile)`: 64 MiB on desktop). */
  readonly renderBudgetBytes?: number;
  /** Search index and query limits (default: `searchLimitsFor(profile)`). */
  readonly searchLimits?: SearchLimits;
  /** Gives other work a turn between indexing slices (default: a zero-delay timer; tests pass a no-op). */
  readonly yieldToHost?: () => Promise<void>;
}

/** Builds and boots the services; resolves when the font pack is registered. */
export async function createViewer(deps: CreateViewerDeps): Promise<ViewerService> {
  // 1. Persistence-backed services first: preferences decide the initial view of every document
  const settings = new SettingsService(deps.store, deps.clock);
  const recents = new RecentFilesService(settings);
  // 2. Boot: capabilities from platform plus engine, then the font pack (before any document opens)
  const fonts = new FontService(deps.engine, deps.fontProvider);
  const boot = await new AppService({ engine: deps.engine, settings, fonts, platform: deps.platform, ...(deps.log ? { log: deps.log } : {}) }).boot(deps.fontPack);
  // 3. User interaction is data: one dialog queue serves the open pipeline and link confirmation
  const dialogs = new DialogQueue();
  // 4. Per-feature services share the limits and the optional test scheduler
  const render = new RenderService(deps.limits, deps.renderBudgetBytes ?? renderBudgetFor(deps.profile ?? "desktop"));
  const sheets = new SheetService(deps.limits, deps.scheduler);
  const documents = new DocumentService({
    files: deps.files, engine: deps.engine, interaction: dialogs, clock: deps.clock, limits: deps.limits,
    ...(deps.log ? { log: deps.log } : {}), ...(deps.scheduler ? { scheduler: deps.scheduler } : {}), ...(deps.newId ? { newId: deps.newId } : {}),
  });
  // 5. Hybrid search: one in-memory index of the open documents, filled lazily, and the queries over it
  const searchLimits = deps.searchLimits ?? searchLimitsFor(deps.profile ?? "desktop");
  const indexing = new IndexingService({ limits: searchLimits, openLimits: deps.limits, clock: deps.clock, ...(deps.yieldToHost ? { yieldToHost: deps.yieldToHost } : {}), ...(deps.log ? { log: deps.log } : {}) });
  // 6. The facade ties them together
  return new ViewerService({
    indexing, hybrid: new HybridSearchService(indexing, searchLimits),
    documents, render, views: new ViewService(render, settings.view), sheets,
    selection: new SelectionService(deps.clipboard, sheets), search: new SearchService(deps.limits, deps.scheduler),
    outline: new OutlineService(), links: new LinkService(deps.launcher, dialogs), show: new SlideShowService(deps.clock, deps.scheduler),
    settings, recents, files: deps.files, dialogs, capabilities: boot.capabilities, limits: deps.limits,
    // The engine's own caches (decoded pictures) are given back through its optional hook
    ...(deps.engine.releaseMemory ? { releaseEngineMemory: () => { deps.engine.releaseMemory?.(); } } : {}),
  });
}
