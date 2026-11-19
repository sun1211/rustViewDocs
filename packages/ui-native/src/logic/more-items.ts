// The More menu (design "MoreMenu", shown as a BottomSheet on phones): at most 8 items, chosen by document kind and platform
// capability. Items that need a keyboard (the shortcut list) are left out on phones.
import type { AppTheme, DocumentKind, PageLayoutMode, PaperTheme, ViewSettings } from "@viewdocs/core/domain";
import type { PlatformCapabilities } from "@viewdocs/core/features";
import type { IconName } from "../icons/icon.js";
import { t } from "../i18n.js";

/** Hard cap from the design system. */
export const MAX_MORE_ITEMS = 8;

/** What choosing an item does. The screen maps each action to a call. */
export type MoreAction =
  | { readonly type: "layout"; readonly next: PageLayoutMode }
  | { readonly type: "markup"; readonly next: boolean }
  | { readonly type: "field-codes"; readonly next: boolean }
  | { readonly type: "paper"; readonly next: PaperTheme }
  | { readonly type: "gridlines"; readonly next: boolean }
  | { readonly type: "recalc" }
  | { readonly type: "notes" }
  | { readonly type: "slide-grid" }
  | { readonly type: "status"; readonly next: boolean }
  | { readonly type: "theme"; readonly next: AppTheme }
  | { readonly type: "properties" };

/** One row of the menu: icon, label, optional value text, and what it does. */
export interface MoreItem {
  readonly id: string;
  readonly icon: IconName;
  readonly label: string;
  /** Current value shown on the right ("Continuous", "On"). */
  readonly value?: string;
  readonly action: MoreAction;
}

/** Everything the list depends on. */
export interface MoreContext {
  readonly kind: DocumentKind;
  readonly view: ViewSettings;
  readonly capabilities: PlatformCapabilities | undefined;
  readonly notesOpen: boolean;
}

/** On phones a page is shown one at a time or in a column; spreads need a tablet. */
const LAYOUTS: readonly PageLayoutMode[] = ["continuous", "single"];
const PAPERS: readonly PaperTheme[] = ["light", "dark", "sepia"];
const THEMES: readonly AppTheme[] = ["light", "dark"];

/** The next value in a cycle (the menu cycles through short lists instead of nesting menus). */
export function cycle<T>(values: readonly T[], current: T): T {
  const i = values.indexOf(current);
  return values[(i + 1) % values.length] ?? values[0] ?? current;
}

/** "On" or "Off" for a toggle. */
function onOff(v: boolean): string {
  if (v) return t("ui.more.on");
  return t("ui.more.off");
}

/** The items for a document kind, never more than `MAX_MORE_ITEMS`. */
export function buildMoreItems(ctx: MoreContext): readonly MoreItem[] {
  // 1. Each kind starts with its own items, then the shared ones
  const { view } = ctx;
  // Before the first launch has saved a theme there is none to show; the app saves one at once, so "light" only stands in for a moment
  const appTheme = view.appTheme ?? "light";
  const common: MoreItem[] = [
    { id: "status", icon: "status", label: t("ui.more.status"), value: onOff(view.showStatusBar), action: { type: "status", next: !view.showStatusBar } },
    { id: "theme", icon: "theme", label: t("ui.more.theme"), value: t(`ui.more.theme-${appTheme}`), action: { type: "theme", next: cycle(THEMES, appTheme) } },
    { id: "properties", icon: "info", label: t("ui.more.properties"), action: { type: "properties" } },
  ];
  // 2. The list is capped at eight items
  return [...ownItems(ctx), ...common].slice(0, MAX_MORE_ITEMS);
}

/** The leading items of each kind (design "Per format"). */
function ownItems(ctx: MoreContext): MoreItem[] {
  // Word has the most items; PDF and artboard documents only arrange pages and pick paper
  // Sheets and slides build their own lists below
  const { kind, view } = ctx;
  const layout: MoreItem = { id: "layout", icon: "layout", label: t("ui.more.layout"), value: t(`ui.more.layout-${view.layout}`), action: { type: "layout", next: cycle(LAYOUTS, view.layout) } };
  const paper: MoreItem = { id: "paper", icon: "file", label: t("ui.more.paper"), value: t(`ui.more.paper-${view.paper}`), action: { type: "paper", next: cycle(PAPERS, view.paper) } };
  if (kind === "word") {
    return [
      layout,
      { id: "markup", icon: "eye", label: t("ui.more.markup"), value: onOff(view.showMarkup), action: { type: "markup", next: !view.showMarkup } },
      { id: "field-codes", icon: "list", label: t("ui.more.field-codes"), value: onOff(view.showFieldCodes), action: { type: "field-codes", next: !view.showFieldCodes } },
      paper,
    ];
  }
  // A PDF or an artboard document has one fixed layout: only the page arrangement and the paper theme apply
  if (kind === "pdf" || kind === "vector" || kind === "design") return [layout, paper];
  if (kind === "sheet") return sheetItems(ctx);
  return [
    { id: "notes", icon: "notes", label: t("ui.more.notes"), value: onOff(ctx.notesOpen), action: { type: "notes" } },
    { id: "slide-grid", icon: "grid", label: t("ui.more.slide-grid"), action: { type: "slide-grid" } },
  ];
}

/** Sheet items: gridlines, and recalculation where the platform and engine support it (off by default; convention §11.4). */
function sheetItems(ctx: MoreContext): MoreItem[] {
  // Recalculation is offered only where the platform and the engine both support it
  const items: MoreItem[] = [{ id: "gridlines", icon: "grid", label: t("ui.more.gridlines"), value: onOff(ctx.view.showGridlines), action: { type: "gridlines", next: !ctx.view.showGridlines } }];
  if (ctx.capabilities !== undefined && ctx.capabilities["sheet.recalc"] !== "none") {
    items.push({ id: "recalc", icon: "refresh", label: t("ui.more.recalc"), action: { type: "recalc" } });
  }
  return items;
}
