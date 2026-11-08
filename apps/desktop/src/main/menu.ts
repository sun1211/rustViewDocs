// The application menu. Commands that the renderer also handles by keyboard (open) go through main so the menu and the
// key do the same thing once; everything else uses Electron's standard roles.
import { Menu, type MenuItemConstructorOptions } from "electron";

/** What the menu can trigger in the app. */
export interface MenuActions {
  readonly open: () => void;
}

/** Builds and installs the menu for the platform. */
export function installMenu(isMac: boolean, isDev: boolean, actions: MenuActions): void {
  // The edit menu uses standard roles so copy works as expected
  // The window menu is standard
  const file: MenuItemConstructorOptions = {
    label: "File",
    submenu: [
      { label: "Open…", accelerator: "CmdOrCtrl+O", click: actions.open },
      { type: "separator" },
      // Ctrl/Cmd+W closes a document tab (the renderer handles it), so closing the whole window moves to Shift+Ctrl/Cmd+W
      isMac ? { role: "close", accelerator: "Shift+CmdOrCtrl+W" } : { role: "quit" },
    ],
  };
  const view: MenuItemConstructorOptions = {
    label: "View",
    submenu: [
      { role: "togglefullscreen" },
      // Developer tools only in development builds
      ...(isDev ? ([{ type: "separator" }, { role: "toggleDevTools" }] as MenuItemConstructorOptions[]) : []),
    ],
  };
  const windowMenu: MenuItemConstructorOptions = {
    label: "Window",
    submenu: [{ role: "minimize" }, { role: "zoom" }, ...(isMac ? ([{ type: "separator" }, { role: "front" }] as MenuItemConstructorOptions[]) : [])],
  };
  const template: MenuItemConstructorOptions[] = [
    ...(isMac ? ([{ role: "appMenu" }] as MenuItemConstructorOptions[]) : []),
    file,
    { role: "editMenu" },
    view,
    // The stock window menu binds Ctrl/Cmd+W to "Close Window", which would swallow the key before the tab strip sees it
    windowMenu,
  ];
  Menu.setApplicationMenu(Menu.buildFromTemplate(template));
}
