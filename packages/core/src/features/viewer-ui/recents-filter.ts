// The home screen's "filter recent files" (typos and word starts included), ranked with the same engine as the palette.
import type { RecentFile } from "../../domain/index.js";
import { rankEntries, type RankableEntry } from "../search/index.js";

/** The recent files as rankable entries: the name is the title, the kind a keyword, the opaque source id the identity. */
function recentEntries(recents: readonly RecentFile[]): RankableEntry<string>[] {
  return recents.map((r) => ({ id: `recent:${r.sourceId}`, title: r.name, keywords: r.kind ?? "", value: r.sourceId }));
}

/** The recent files that match `query` (typos and word starts included), best first; a blank query returns them all unchanged. */
export function filterRecentFiles(recents: readonly RecentFile[], query: string): readonly RecentFile[] {
  // 1. Nothing typed: keep the list as it is (newest first)
  if (query.trim() === "") return recents;
  // 2. Ranking keys on the opaque source id, so two recents with the same name stay two rows
  const byId = new Map(recents.map((r) => [r.sourceId, r]));
  const out: RecentFile[] = [];
  for (const ranked of rankEntries(query, recentEntries(recents))) {
    // Entries come back in rank order; each one points at its recent file by source id
    const recent = byId.get(ranked.value);
    if (recent) out.push(recent);
  }
  return out;
}
