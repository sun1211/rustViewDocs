// Recent files (architect §4.6): a thin, intention-named API over the settings document where they are stored.

import type { DocumentKind, RecentFile } from "../domain/models.js";
import type { SettingsService } from "./settings-service.js";

/** Recent list operations; names and opaque ids only, never content. */
export class RecentFilesService {
  constructor(private readonly settings: SettingsService) {}
  /** Newest first. */
  list(): readonly RecentFile[] { return this.settings.recents; }
  /** Records an opened file. */
  add(name: string, sourceId: string, kind?: DocumentKind): readonly RecentFile[] { return this.settings.addRecent(name, sourceId, kind); }
  /** Clears the list. */
  clear(): void { this.settings.clearRecents(); }
}
