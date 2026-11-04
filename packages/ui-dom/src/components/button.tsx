// Button (design "Button"): text button for dialogs and empty/error states only. 32 px high; one primary per dialog.
import type { ReactElement, ReactNode } from "react";
import { classNames } from "../logic/class-names.js";

/** Props of a text button. */
export interface ButtonProps {
  readonly children: ReactNode;
  readonly primary?: boolean | undefined;
  readonly disabled?: boolean | undefined;
  readonly onClick?: (() => void) | undefined;
  readonly testId?: string | undefined;
  /** Gives the button initial focus when it mounts (the safe choice of a dialog). */
  readonly autoFocus?: boolean | undefined;
}

/** A secondary or primary text button. */
export function Button({ children, primary, disabled, onClick, testId, autoFocus }: ButtonProps): ReactElement {
  // Buttons are never submit buttons: dialogs submit through the form's own handler
  return (
    <button type="button" className={getButtonClass(primary)} disabled={disabled} onClick={onClick} data-testid={testId} autoFocus={autoFocus}>
      {children}
    </button>
  );
}

/** The primary button fills with the accent colour. */
function getButtonClass(primary: boolean | undefined): string {
  return classNames("vd-btn", primary === true && "is-primary");
}
