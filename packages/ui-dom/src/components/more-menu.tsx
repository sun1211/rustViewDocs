// MoreMenu (design "MoreMenu"): the overflow menu, 8 items at most, built from `buildMoreItems`.
import type { ReactElement } from "react";
import { Icon } from "../icons/icon.js";
import { MAX_MORE_ITEMS, type MoreAction, type MoreItem } from "../logic/more-items.js";

/** Props of the menu. */
export interface MoreMenuProps {
  readonly items: readonly MoreItem[];
  readonly onAction: (action: MoreAction) => void;
}

/** The menu panel. */
export function MoreMenu({ items, onAction }: MoreMenuProps): ReactElement {
  // The design caps the menu at eight rows; the builder already respects it, this keeps a bad caller honest
  const rows = items.slice(0, MAX_MORE_ITEMS);
  return (
    <div className="vd-menu" role="menu" data-testid="more-menu">
      {rows.map((item) => <MoreRow key={item.id} item={item} onAction={onAction} />)}
    </div>
  );
}

/** One row: icon, label and, at the right, the current value or the shortcut. */
function MoreRow({ item, onAction }: { readonly item: MoreItem; readonly onAction: (action: MoreAction) => void }): ReactElement {
  // The action is data (see logic/more-items); the click only hands it on
  // The shortcut or the current value sits at the right edge
  return (
    <button type="button" role="menuitem" className="vd-menu__item" onClick={() => { onAction(item.action); }} data-testid={`more-${item.id}`}>
      <Icon name={item.icon} />
      {item.label}
      {renderTail(item)}
    </button>
  );
}

/** The current value as a hint, or the shortcut as a key cap. */
function renderTail(item: MoreItem): ReactElement | undefined {
  if (item.value !== undefined) return <span className="vd-menu__hint">{item.value}</span>;
  if (item.shortcut !== undefined) return <kbd>{item.shortcut}</kbd>;
  return undefined;
}
