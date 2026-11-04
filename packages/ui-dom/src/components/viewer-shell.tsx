// ViewerShell (design "ViewerShell"): the one layout for all three formats. Only the slot contents change per format.
import type { ReactElement, ReactNode } from "react";

/** Slots of the shell. */
export interface ViewerShellProps {
  readonly topbar: ReactNode;
  readonly banner?: ReactNode;
  readonly search?: ReactNode;
  readonly cellbar?: ReactNode;
  readonly sidebar?: ReactNode;
  /** The overlay scrim behind a drawer sidebar. */
  readonly scrim?: ReactNode;
  readonly children: ReactNode;
  readonly overlay?: ReactNode;
  readonly bottom?: ReactNode;
  readonly status?: ReactNode;
}

/** Top bar, optional bars, then [sidebar | canvas], then the bottom strips. The canvas scrolls; chrome never does. */
export function ViewerShell(props: ViewerShellProps): ReactElement {
  // Order, top to bottom: top bar, banner, search, cell bar
  // Then the body: scrim, sidebar, canvas, overlay
  // Then the bottom strip and the status bar
  const { topbar, banner, search, cellbar, sidebar, scrim, children, overlay, bottom, status } = props;
  return (
    <div className="vd-shell" data-testid="viewer-shell">
      {topbar}
      {banner}
      {search}
      {cellbar}
      <div className="vd-shell__body">
        {scrim}
        {sidebar}
        <main className="vd-canvas" style={{ overflow: "hidden" }} data-testid="canvas">{children}</main>
        {overlay}
      </div>
      {bottom}
      {status}
    </div>
  );
}
