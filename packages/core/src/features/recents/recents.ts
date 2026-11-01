// Recent-files ordering (name + opaque id only, convention §11.4).

import type { RecentFile } from "../../domain/models.js";

/** Default length of the recent list. */
export const MAX_RECENTS = 20;

/** Puts `entry` first, removes older entries for the same source and caps the list. */
export function addRecent(list: readonly RecentFile[], entry: RecentFile, max = MAX_RECENTS): readonly RecentFile[] {
  // Re-opening moves the file to the top instead of duplicating it
  return [entry, ...list.filter((r) => r.sourceId !== entry.sourceId)].slice(0, max);
}
