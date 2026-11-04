// IconButton (design "IconButton"): the only toolbar control. 36 x 36, tooltip with the shortcut after 500 ms.
import type { ReactElement } from "react";
import { Icon, type IconName } from "../icons/icon.js";
import { classNames } from "../logic/class-names.js";

/** Props of an icon button. `label` is required: it is the accessible name and the tooltip. */
export interface IconButtonProps {
  readonly icon: IconName;
  readonly label: string;
  readonly shortcut?: string | undefined;
  /** Pressed look and `aria-pressed` (toggle tools). Leave undefined for plain actions. */
  readonly active?: boolean | undefined;
  readonly disabled?: boolean | undefined;
  readonly onClick?: (() => void) | undefined;
  readonly testId?: string | undefined;
  /** Marks a button that opens a menu (`aria-haspopup`). */
  readonly hasPopup?: boolean | undefined;
  readonly expanded?: boolean | undefined;
}

/** A square icon button with a tooltip. */
export function IconButton(props: IconButtonProps): ReactElement {
  // The tooltip appears after 500 ms (CSS) and shows the shortcut
  // aria-label carries the same name for assistive technology
  // Toggle buttons expose aria-pressed
  const { icon, label, shortcut, active, disabled, onClick, testId, hasPopup, expanded } = props;
  return (
    <span className="vd-tipwrap">
      <button
        type="button"
        className={getIconButtonClass(active)}
        aria-label={label}
        aria-pressed={getPressed(active)}
        aria-haspopup={getPopup(hasPopup)}
        aria-expanded={expanded}
        disabled={disabled}
        onClick={onClick}
        data-testid={testId}
      >
        <Icon name={icon} />
      </button>
      <span className="vd-tip" role="tooltip">
        {label}
        {renderShortcut(shortcut)}
      </span>
    </span>
  );
}

/** Active tools use the accent tint (design "Selected-state rule"). */
function getIconButtonClass(active: boolean | undefined): string {
  return classNames("vd-iconbtn", active === true && "is-active");
}

/** `aria-pressed` exists only for toggles. */
function getPressed(active: boolean | undefined): boolean | undefined {
  return active === undefined ? undefined : active;
}

/** Menu buttons announce their popup. */
function getPopup(hasPopup: boolean | undefined): "menu" | undefined {
  return hasPopup === true ? "menu" : undefined;
}

/** The shortcut inside the tooltip, if the tool has one. */
function renderShortcut(shortcut: string | undefined): ReactElement | undefined {
  if (shortcut === undefined) return undefined;
  return <kbd>{shortcut}</kbd>;
}
