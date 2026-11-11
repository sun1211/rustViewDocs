// Sidebar, SidebarTabs, OutlineTree and SheetList (design "Sidebar"): 240 px panel with a right border.
import type { ReactElement, ReactNode } from "react";
import type { OutlineItem } from "@viewdocs/core/domain";
import type { SheetSummary } from "@viewdocs/core/domain";
import type { SidebarTab } from "@viewdocs/react";
import { Icon, type IconName } from "../icons/icon.js";
import { t } from "../i18n.js";
import { classNames } from "../logic/class-names.js";

/** Props of the sidebar frame. */
export interface SidebarProps {
  /** Tabs (Word only); absent for Slides and Excel. */
  readonly tabs?: { readonly active: SidebarTab; readonly onChange: (tab: SidebarTab) => void } | undefined;
  /** Shown as an overlay drawer (tablet and phone). */
  readonly drawer: boolean;
  readonly children: ReactNode;
}

/** The sidebar frame with optional tabs. */
export function Sidebar({ tabs, drawer, children }: SidebarProps): ReactElement {
  // Tabs exist for Word only
  // The content scrolls on its own; the frame does not
  return (
    <aside className={getSidebarClass(drawer)} data-testid="sidebar">
      {renderTabs(tabs)}
      <div className="vd-sidebar__scroll">{children}</div>
    </aside>
  );
}

/** Below 1200 px the sidebar floats over the canvas. */
function getSidebarClass(drawer: boolean): string {
  return classNames("vd-sidebar", drawer && "is-drawer");
}

/** Tabs for Word. */
function renderTabs(tabs: SidebarProps["tabs"]): ReactElement | undefined {
  if (!tabs) return undefined;
  return <SidebarTabs active={tabs.active} onChange={tabs.onChange} />;
}

/** Thumbs / Outline tabs. */
export function SidebarTabs({ active, onChange }: { readonly active: SidebarTab; readonly onChange: (tab: SidebarTab) => void }): ReactElement {
  // Two tabs only (design "SidebarTabs")
  return (
    <div className="vd-sidebar__tabs" role="tablist">
      <TabButton id="thumbs" icon="thumbs" label={t("ui.tab.thumbs")} active={active === "thumbs"} onSelect={() => { onChange("thumbs"); }} />
      <TabButton id="outline" icon="list" label={t("ui.tab.outline")} active={active === "outline"} onSelect={() => { onChange("outline"); }} />
    </div>
  );
}

/** The active tab uses the selected-state look. */
function getTabClass(active: boolean): string {
  return classNames("vd-tab", active && "is-active");
}

/** One tab. */
function TabButton({ id, icon, label, active, onSelect }: { readonly id: string; readonly icon: IconName; readonly label: string; readonly active: boolean; readonly onSelect: () => void }): ReactElement {
  // The tab role and aria-selected expose the state to assistive technology
  return (
    <button type="button" role="tab" aria-selected={active} className={getTabClass(active)} onClick={onSelect} data-testid={`sidebar-tab-${id}`}>
      <Icon name={icon} />
      {label}
    </button>
  );
}

/** The field above the outline tree: typing keeps the headings that match (typos and word starts included) and their parents. */
export function OutlineFilter({ value, onChange }: { readonly value: string; readonly onChange: (value: string) => void }): ReactElement {
  // Escape clears the field first; the app's own Escape handling only runs when the field is already empty
  const handleKeyDown = (event: { readonly key: string; stopPropagation: () => void }): void => {
    if (event.key === "Escape" && value !== "") { event.stopPropagation(); onChange(""); }
  };
  // The field is a search input: it is announced as one and has its own clear control in the browser
  // Typing changes only the filter text; the tree below is computed from it by core's `filterOutline`
  return (
    <div className="vd-outline__filter">
      <input
        type="search"
        className="vd-outline__filterfield"
        value={value}
        placeholder={t("ui.outline.filter")}
        aria-label={t("ui.outline.filter")}
        onChange={(e) => { onChange(e.target.value); }}
        onKeyDown={handleKeyDown}
        data-testid="outline-filter"
      />
    </div>
  );
}

/** A visible row of the flattened outline. */
export interface OutlineRow {
  readonly key: string;
  readonly title: string;
  readonly level: number;
  readonly target: OutlineItem["target"];
  readonly expandable: boolean;
  readonly expanded: boolean;
}

/** Flattens the outline to the rows that are visible given the collapsed set (levels are capped at 3 like the design). */
export function flattenOutline(items: readonly OutlineItem[], collapsed: ReadonlySet<string>, prefix = "", depth = 0): readonly OutlineRow[] {
  const rows: OutlineRow[] = [];
  items.forEach((item, i) => {
    // The key is the path of positions: stable while the outline does not change
    const key = `${prefix}${i}`;
    const expandable = item.children.length > 0;
    const expanded = !collapsed.has(key);
    rows.push({ key, title: item.title, level: Math.min(3, depth + 1), target: item.target, expandable, expanded });
    // Children of a collapsed heading are not listed; recursion depth follows the outline's own bounded depth
    if (expandable && expanded && depth < 8) rows.push(...flattenOutline(item.children, collapsed, `${key}.`, depth + 1));
  });
  return rows;
}

/** Props of the outline tree. */
export interface OutlineTreeProps {
  readonly rows: readonly OutlineRow[];
  /** Key of the row that holds the current page. */
  readonly activeKey: string | undefined;
  readonly onSelect: (row: OutlineRow) => void;
  readonly onToggle: (row: OutlineRow) => void;
}

/** Collapsible heading tree (levels 1 to 3, indented 16 px each). */
export function OutlineTree({ rows, activeKey, onSelect, onToggle }: OutlineTreeProps): ReactElement {
  // Rows are already flattened and filtered by the collapsed set
  return (
    <div className="vd-outline" role="tree" data-testid="outline-tree">
      {rows.map((row) => <OutlineRowButton key={row.key} row={row} active={row.key === activeKey} onSelect={onSelect} onToggle={onToggle} />)}
    </div>
  );
}

/** One heading row: a chevron for headings with children, then the title. */
function OutlineRowButton(props: { readonly row: OutlineRow; readonly active: boolean; readonly onSelect: (r: OutlineRow) => void; readonly onToggle: (r: OutlineRow) => void }): ReactElement {
  // The row shows its level by indentation (CSS)
  // The chevron toggles children without selecting
  const { row, active, onSelect, onToggle } = props;
  return (
    <button
      type="button"
      role="treeitem"
      aria-selected={active}
      aria-expanded={getExpanded(row)}
      className={getOutlineRowClass(row, active)}
      onClick={() => { onSelect(row); }}
      data-testid="outline-row"
    >
      {renderChevron(row, onToggle)}
      {row.title}
    </button>
  );
}

/** Indented by level; the row holding the current page is highlighted. */
function getOutlineRowClass(row: OutlineRow, active: boolean): string {
  return classNames("vd-outline__row", active && "is-active", `vd-outline__lvl${row.level}`);
}

/** `aria-expanded` only for rows with children. */
function getExpanded(row: OutlineRow): boolean | undefined {
  return row.expandable ? row.expanded : undefined;
}

/** The chevron toggles children without selecting the row. */
function renderChevron(row: OutlineRow, onToggle: (r: OutlineRow) => void): ReactElement | undefined {
  // The label says what a click does, not the current state
  // Stop the click so toggling does not also navigate
  if (!row.expandable) return undefined;
  const toggle = (event: { stopPropagation: () => void }): void => { event.stopPropagation(); onToggle(row); };
  return (
    <span role="presentation" onClick={toggle} aria-label={t(getChevronLabel(row.expanded))}>
      <Icon name={getChevronIcon(row.expanded)} />
    </span>
  );
}

/** Label key of the chevron. */
function getChevronLabel(expanded: boolean): string {
  return expanded ? "ui.outline.collapse" : "ui.outline.expand";
}

/** Chevron direction. */
function getChevronIcon(expanded: boolean): "down" | "right" {
  return expanded ? "down" : "right";
}

/** Props of the sheet list. */
export interface SheetListProps {
  readonly sheets: readonly SheetSummary[];
  readonly active: number;
  readonly onSelect: (index: number) => void;
}

/** Excel sidebar content: hidden sheets are italic, muted and tagged "hidden". */
export function SheetList({ sheets, active, onSelect }: SheetListProps): ReactElement {
  // Hidden sheets are listed but marked
  return (
    <div data-testid="sheet-list">
      {sheets.map((sheet, i) => <SheetRow key={`${i}:${sheet.name}`} sheet={sheet} index={i} active={i === active} onSelect={onSelect} />)}
    </div>
  );
}

/** One sheet row. */
function SheetRow(props: { readonly sheet: SheetSummary; readonly index: number; readonly active: boolean; readonly onSelect: (i: number) => void }): ReactElement {
  // Keyboard users activate a sheet with Enter
  // The row is a div because it holds an icon, a name and a tag
  const { sheet, index, active, onSelect } = props;
  const hidden = sheet.visibility !== "visible";
  return (
    <div role="button" tabIndex={0} className={getSheetRowClass(active, hidden)} onClick={() => { onSelect(index); }} onKeyDown={(e) => { if (e.key === "Enter") onSelect(index); }}>
      <Icon name={getSheetIcon(hidden)} />
      {sheet.name}
      {renderHiddenTag(hidden)}
    </div>
  );
}

/** Active = accent tint; hidden = italic and muted. */
function getSheetRowClass(active: boolean, hidden: boolean): string {
  return classNames("vd-sheetrow", active && "is-active", hidden && "is-hidden");
}

/** Hidden sheets carry the eye-off icon. */
function getSheetIcon(hidden: boolean): "eyeoff" | "sheet" {
  return hidden ? "eyeoff" : "sheet";
}

/** The "hidden" tag. */
function renderHiddenTag(hidden: boolean): ReactElement | undefined {
  if (!hidden) return undefined;
  return <span className="vd-menu__hint">{t("ui.sheet.hidden")}</span>;
}
