// A trigger plus a floating panel that closes on an outside press or Escape. Used by the More menu, zoom and fit menus.
import type { ReactElement, ReactNode } from "react";
import { useElement, useDismiss } from "../dom-hooks.js";
import { classNames } from "../logic/class-names.js";

/** Props of the popover host. */
export interface PopoverHostProps {
  readonly open: boolean;
  readonly onClose: () => void;
  /** The button that opens the panel; it stays inside the dismiss area so its own click toggles. */
  readonly trigger: ReactElement;
  readonly children: ReactNode;
  /** Align the panel's left edge to the trigger instead of the right edge. */
  readonly alignLeft?: boolean | undefined;
}

/** Wraps a trigger and its panel. */
export function PopoverHost({ open, onClose, trigger, children, alignLeft }: PopoverHostProps): ReactElement {
  // The panel is a sibling of the trigger so it positions against the same wrapper
  // The wrapper holds trigger and panel, so a press on the trigger is "inside" and toggles instead of closing twice
  const [root, ref] = useElement<HTMLDivElement>();
  useDismiss(open ? root : undefined, onClose);
  return (
    <div className="vd-popwrap" ref={ref}>
      {trigger}
      {renderPanel(open, alignLeft, children)}
    </div>
  );
}

/** Right-aligned by default; left-aligned for menus that open at a left-hand trigger. */
function getPanelClass(alignLeft: boolean | undefined): string {
  return classNames("vd-pop", alignLeft === true && "is-left");
}

/** The panel, only while open. */
function renderPanel(open: boolean, alignLeft: boolean | undefined, children: ReactNode): ReactElement | undefined {
  if (!open) return undefined;
  return <div className={getPanelClass(alignLeft)}>{children}</div>;
}
