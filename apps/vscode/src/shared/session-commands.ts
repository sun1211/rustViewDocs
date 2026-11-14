// The map from a `docViewer.*` session command to the ui-dom command the webview runs (plan VS3-01 step 1). Every entry names a command
// the app already has; a test compares the values with ui-dom's own list, so a rename there fails here.
import type { HostCommand } from "@viewdocs/ui-dom";
import type { SessionCommandName } from "./ids.js";

/** Session command → the command the webview runs. */
export const SESSION_COMMAND_MAP: Readonly<Record<SessionCommandName, HostCommand>> = {
  find: "search",
  findNext: "search-next",
  findPrevious: "search-previous",
  goToPage: "goto",
  zoomIn: "zoom-in",
  zoomOut: "zoom-out",
  zoomReset: "zoom-actual",
  fitWidth: "fit-width",
  fitPage: "fit-page",
  toggleSidebar: "toggle-sidebar",
  showOutline: "show-outline",
  startSlideShow: "present",
  properties: "properties",
  shortcuts: "shortcuts",
  palette: "palette",
  copy: "copy",
  reload: "reload",
};
