// Formatting of sizes, dates and names for display (pure; the strings come from the catalog through `t`).
import type { DocumentKind, RecentFile } from "@viewdocs/core/domain";
export { describeErrorParams } from "@viewdocs/core/features";
import { t } from "../i18n.js";

export { formatBytes } from "@viewdocs/core/features";

/** A recent file's age as a label: "Today", "Yesterday", the weekday within a week, else a short date. */
export function formatRecentDate(openedAt: number, now: number): string {
  // Older dates show the weekday inside a week, a short date beyond
  // Compare calendar days in local time, not 24-hour spans, so "yesterday" means yesterday
  const startOfDay = (ms: number): number => { const d = new Date(ms); d.setHours(0, 0, 0, 0); return d.getTime(); };
  const days = Math.round((startOfDay(now) - startOfDay(openedAt)) / 86_400_000);
  if (days <= 0) return t("ui.recent.today");
  if (days === 1) return t("ui.recent.yesterday");
  const date = new Date(openedAt);
  if (days < 7) return date.toLocaleDateString("en", { weekday: "short" });
  return date.toLocaleDateString("en", { month: "short", day: "numeric" });
}

/** The label of a document kind for the format icons ("Word", "Excel", "PowerPoint", "PDF", "VectorCraft"). */
export function formatKindLabel(kind: DocumentKind): string {
  // Labels are the product names; Word is the fallback for kinds without their own
  if (kind === "pdf") return t("ui.format.pdf");
  if (kind === "vector") return t("ui.format.vector");
  if (kind === "design") return t("ui.format.design");
  if (kind === "sheet") return t("ui.format.excel");
  if (kind === "slides") return t("ui.format.powerpoint");
  return t("ui.format.word");
}

/** Recent files with their date labels, in display order (newest first, at most `limit`). */
export function describeRecents(recents: readonly RecentFile[], now: number, limit: number): readonly { readonly recent: RecentFile; readonly when: string }[] {
  return recents.slice(0, limit).map((recent) => ({ recent, when: formatRecentDate(recent.openedAt, now) }));
}
