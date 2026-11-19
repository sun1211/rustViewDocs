// DocumentTabs (design "DocumentTabs"): one tab per open document and a "+" right after the last tab that opens the
// file picker. Each tab is a pill on the canvas; the active one wears the brand gradient because it names the file being read.
// Which tab takes over on close, and where Ctrl+Tab goes, is core's (`features/tabs`); this component only draws tabs and reports clicks and keys.
import { useEffect, type KeyboardEvent, type MouseEvent, type ReactElement } from "react";
import type { DocumentKind } from "@viewdocs/core/domain";
import { stepTab } from "@viewdocs/core/features";
import { useElement } from "../dom-hooks.js";
import { Icon, getKindIcon } from "../icons/icon.js";
import { t } from "../i18n.js";
import { classNames } from "../logic/class-names.js";
import { IconButton } from "./icon-button.js";

/** One open document as a tab. */
export interface DocumentTab {
  readonly id: string;
  readonly name: string;
  readonly kind: DocumentKind;
  readonly active: boolean;
  /** The file changed on disk since it was opened (a dot marks it so it is noticed on a background tab). */
  readonly changed: boolean;
}

/** Props of the tab strip. */
export interface DocumentTabsProps {
  readonly tabs: readonly DocumentTab[];
  /** Names of files still opening; each shows as a busy placeholder tab at the end. */
  readonly opening: readonly string[];
  readonly onActivate: (id: string) => void;
  readonly onClose: (id: string) => void;
  /** The "+" button: shows the file picker. */
  readonly onAdd: () => void;
}

/** The strip above the top bar. */
export function DocumentTabs({ tabs, opening, onActivate, onClose, onAdd }: DocumentTabsProps): ReactElement {
  const [list, listRef] = useElement<HTMLDivElement>();
  const activeId = tabs.find((tab) => tab.active)?.id;
  // A newly activated tab scrolls into view when the strip overflows: the whole pill (its close button included), not only its label button
  useEffect(() => {
    const reveal = (): void => {
      const selected = list?.querySelector<HTMLElement>('[aria-selected="true"]')?.closest<HTMLElement>(".vd-doctab");
      // jsdom (unit tests) has no scrollIntoView; real browsers always do
      if (selected && typeof selected.scrollIntoView === "function") selected.scrollIntoView({ block: "nearest", inline: "nearest" });
    };
    reveal();
    // A narrower window can make the strip overflow after the tab was opened (the design's wider gaps do so sooner): reveal the active pill again when the strip is resized
    if (!list || typeof ResizeObserver === "undefined") return undefined;
    const observer = new ResizeObserver(reveal);
    observer.observe(list);
    return () => { observer.disconnect(); };
  }, [list, activeId]);

  // Arrow keys move between tabs (the strip is one tab stop), Home/End jump to the ends
  const handleKeyDown = (event: KeyboardEvent<HTMLDivElement>): void => {
    const ids = tabs.map((tab) => tab.id);
    const target = getKeyTarget(event.key, ids, activeId);
    if (target === undefined) return;
    event.preventDefault();
    onActivate(target);
    // Focus follows the selection, so the next arrow press continues from the new tab
    list?.querySelector<HTMLElement>(`[data-tab-id="${CSS.escape(target)}"]`)?.focus();
  };

  return (
    <div className="vd-tabstrip" data-testid="tab-strip">
      <div className="vd-tabstrip__list" role="tablist" aria-label={t("ui.tabs.label")} ref={listRef} onKeyDown={handleKeyDown}>
        {tabs.map((tab) => <DocumentTabItem key={tab.id} tab={tab} onActivate={onActivate} onClose={onClose} />)}
        {opening.map((name, i) => <PendingTabItem key={`${i}:${name}`} name={name} />)}
      </div>
      <IconButton icon="plus" label={t("ui.tabs.add")} shortcut="Ctrl+T" onClick={onAdd} testId="tab-add" />
    </div>
  );
}

/** The tab a key leads to, or `undefined` when the key is not a tab-navigation key. */
function getKeyTarget(key: string, ids: readonly string[], activeId: string | undefined): string | undefined {
  // Left and right step with wrap-around (core's rule, shared with Ctrl+Tab); Home and End jump
  if (key === "ArrowRight") return stepTab(ids, activeId, 1);
  if (key === "ArrowLeft") return stepTab(ids, activeId, -1);
  if (key === "Home") return ids[0];
  if (key === "End") return ids[ids.length - 1];
  return undefined;
}

/** Props of one tab. */
interface TabItemProps {
  readonly tab: DocumentTab;
  readonly onActivate: (id: string) => void;
  readonly onClose: (id: string) => void;
}

/** One tab: format icon, name, and a close button that sits inside the tab. */
function DocumentTabItem({ tab, onActivate, onClose }: TabItemProps): ReactElement {
  // Middle click closes, like a browser; the press itself must not start the OS auto-scroll
  const handleMouseDown = (event: MouseEvent): void => { if (event.button === 1) event.preventDefault(); };
  const handleAuxClick = (event: MouseEvent): void => { if (event.button === 1) onClose(tab.id); };
  // The tab is two sibling buttons (select, close) so no interactive element nests inside another
  // Only the active tab is a tab stop; arrows move between tabs (see the strip's key handler)
  return (
    <div className={getTabClass(tab)} data-testid="doc-tab" data-active={tab.active} onMouseDown={handleMouseDown} onAuxClick={handleAuxClick}>
      <button
        type="button"
        role="tab"
        aria-selected={tab.active}
        tabIndex={getTabIndex(tab)}
        className="vd-doctab__main"
        title={getTabTitle(tab)}
        data-tab-id={tab.id}
        onClick={() => { onActivate(tab.id); }}
        data-testid="doc-tab-select"
      >
        <Icon name={getKindIcon(tab.kind)} />
        <span className="vd-doctab__name">{tab.name}</span>
        {renderChangedDot(tab.changed)}
      </button>
      <button type="button" className="vd-doctab__close" aria-label={t("ui.tabs.close", { name: tab.name })} tabIndex={-1} onClick={() => { onClose(tab.id); }} data-testid="doc-tab-close">
        <Icon name="close" size={14} />
      </button>
    </div>
  );
}

/** Active tab = brand gradient; a changed file adds a marker class. */
function getTabClass(tab: DocumentTab): string {
  return classNames("vd-doctab", tab.active && "is-active", tab.changed && "is-changed");
}

/** One tab stop for the whole strip: the active tab (or the first one when none is active). */
function getTabIndex(tab: DocumentTab): 0 | -1 {
  return tab.active ? 0 : -1;
}

/** The tooltip carries the full name (the tab truncates it) and the changed-on-disk note. */
function getTabTitle(tab: DocumentTab): string {
  if (tab.changed) return t("ui.tabs.changed", { name: tab.name });
  return tab.name;
}

/** The marker for "changed on disk". */
function renderChangedDot(changed: boolean): ReactElement | undefined {
  if (!changed) return undefined;
  return <span className="vd-doctab__dot" aria-hidden="true" data-testid="doc-tab-changed" />;
}

/** A placeholder tab while a file opens: a spinner and the name, not selectable. */
function PendingTabItem({ name }: { readonly name: string }): ReactElement {
  // Not a button: a file that is still opening cannot be selected or closed yet
  // aria-busy tells assistive technology the tab is loading
  return (
    <div className="vd-doctab is-pending" aria-busy="true" title={t("ui.tabs.opening", { name })} data-testid="doc-tab-pending">
      <span className="vd-doctab__main">
        <span className="vd-spinner" aria-hidden="true" />
        <span className="vd-doctab__name">{name}</span>
      </span>
    </div>
  );
}
