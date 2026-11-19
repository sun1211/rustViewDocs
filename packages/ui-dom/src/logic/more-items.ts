// The More menu (design "MoreMenu"): at most 8 items, chosen by document kind and platform capability.
import type { AppTheme, DocumentKind, PageLayoutMode, PaperTheme, ViewSettings } from "@viewdocs/core/domain";
import type { PlatformCapabilities } from "@viewdocs/core/features";
import type { IconName } from "../icons/icon.js";
import { t } from "../i18n.js";

/** Hard cap from the design system. */
export const MAX_MORE_ITEMS = 8;

/** What choosing an item does. The component maps each action to a call. */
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
  | { readonly type: "properties" }
  | { readonly type: "shortcuts" }
  | { readonly type: "reopen-as-text" };

/** One row of the menu: icon, label, optional value text or shortcut, and what it does. */
export interface MoreItem {
  readonly id: string;
  readonly icon: IconName;
  readonly label: string;
  /** Current value shown on the right ("Continuous", "On"). */
  readonly value?: string;
  readonly shortcut?: string;
  readonly action: MoreAction;
}

/** Everything the list depends on. */
export interface MoreContext {
  readonly kind: DocumentKind;
  readonly view: ViewSettings;
  readonly capabilities: PlatformCapabilities | undefined;
  readonly notesOpen: boolean;
  /** An embedding shell owns the theme: the theme item is left out. */
  readonly embedded?: boolean;
  /** The host offers to reopen the file in its text editor. */
  readonly canReopenAsText?: boolean;
}

const LAYOUTS: readonly PageLayoutMode[] = ["continuous", "single", "facing"];
const PAPERS: readonly PaperTheme[] = ["light", "dark", "sepia"];
const THEMES: readonly AppTheme[] = ["light", "dark"];

/** The next value in a cycle (the menu cycles through short lists instead of nesting menus). */
export function cycle<T>(values: readonly T[], current: T): T {
  const i = values.indexOf(current);
  return values[(i + 1) % values.length] ?? values[0] ?? current;
}

/** The items for a document kind, never more than `MAX_MORE_ITEMS`. */
export function buildMoreItems(ctx: MoreContext): readonly MoreItem[] {
  // Each kind starts with its own items, then the shared ones
  // Recalculation is shown only where the platform supports it
  // The list is capped at eight items
  const { kind, view } = ctx;
  const onOff = (v: boolean): string => (v ? t("ui.more.on") : t("ui.more.off"));
  // Before the first launch has saved a theme there is none to show; the app saves one at once, so "light" only stands in for a moment
  const appTheme = view.appTheme ?? "light";
  const theme: MoreItem = { id: "theme", icon: "theme", label: t("ui.more.theme"), value: t(`ui.more.theme-${appTheme}`), action: { type: "theme", next: cycle(THEMES, appTheme) } };
  const reopen: MoreItem = { id: "reopen-as-text", icon: "file", label: t("ui.more.reopen-as-text"), action: { type: "reopen-as-text" } };
  const common: MoreItem[] = [
    { id: "status", icon: "status", label: t("ui.more.status"), value: onOff(view.showStatusBar), action: { type: "status", next: !view.showStatusBar } },
    // The theme belongs to the embedding shell when there is one (it follows the host's theme)
    ...(ctx.embedded === true ? [] : [theme]),
    { id: "properties", icon: "info", label: t("ui.more.properties"), action: { type: "properties" } },
    { id: "shortcuts", icon: "keyboard", label: t("ui.more.shortcuts"), action: { type: "shortcuts" } },
    // The one extra item of an embedding shell: hand the file to the host's text editor
    ...(ctx.canReopenAsText === true ? [reopen] : []),
  ];
  let own: MoreItem[];
  // Each kind has its own leading items (design "Per format")
  if (kind === "word") {
    own = [
      { id: "layout", icon: "layout", label: t("ui.more.layout"), value: t(`ui.more.layout-${view.layout}`), action: { type: "layout", next: cycle(LAYOUTS, view.layout) } },
      { id: "markup", icon: "eye", label: t("ui.more.markup"), value: onOff(view.showMarkup), action: { type: "markup", next: !view.showMarkup } },
      { id: "field-codes", icon: "list", label: t("ui.more.field-codes"), value: onOff(view.showFieldCodes), action: { type: "field-codes", next: !view.showFieldCodes } },
      { id: "paper", icon: "file", label: t("ui.more.paper"), value: t(`ui.more.paper-${view.paper}`), action: { type: "paper", next: cycle(PAPERS, view.paper) } },
    ];
  } else if (kind === "pdf" || kind === "vector" || kind === "design") {
    // A PDF or an artboard document has one fixed layout: only the page arrangement and the paper theme apply (no markup or field codes)
    own = [
      { id: "layout", icon: "layout", label: t("ui.more.layout"), value: t(`ui.more.layout-${view.layout}`), action: { type: "layout", next: cycle(LAYOUTS, view.layout) } },
      { id: "paper", icon: "file", label: t("ui.more.paper"), value: t(`ui.more.paper-${view.paper}`), action: { type: "paper", next: cycle(PAPERS, view.paper) } },
    ];
  } else if (kind === "sheet") {
    own = [{ id: "gridlines", icon: "grid", label: t("ui.more.gridlines"), value: onOff(view.showGridlines), action: { type: "gridlines", next: !view.showGridlines } }];
    // Recalculation is offered only where the platform and engine support it (off by default; convention §11.4)
    if (ctx.capabilities !== undefined && ctx.capabilities["sheet.recalc"] !== "none") {
      own.push({ id: "recalc", icon: "refresh", label: t("ui.more.recalc"), action: { type: "recalc" } });
    }
  } else {
    own = [
      { id: "notes", icon: "notes", label: t("ui.more.notes"), shortcut: "N", value: onOff(ctx.notesOpen), action: { type: "notes" } },
      { id: "slide-grid", icon: "grid", label: t("ui.more.slide-grid"), shortcut: "G", action: { type: "slide-grid" } },
    ];
  }
  return [...own, ...common].slice(0, MAX_MORE_ITEMS);
}
