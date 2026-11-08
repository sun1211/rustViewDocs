// Services shared by the screens: notifications (levels, titles, actions), the dialogs opened from menus, keyboard commands, host and layout class.
import { createContext, useContext, useEffect, type MutableRefObject } from "react";
import type { ThemeName } from "@viewdocs/tokens";
import type { Breakpoint } from "../dom-hooks.js";
import type { Command } from "../logic/keys.js";
import type { HostBridge } from "./host.js";
import type { Notify } from "./use-notifications.js";

/** Panels opened from the More menu or the file chip. */
export type Panel = "info" | "shortcuts";

/** A function that performs a keyboard command for the screen currently shown. */
export type CommandHandler = (command: Command) => void;

/** Everything a screen can ask of the app shell. */
export interface ScreenServices {
  readonly host: HostBridge;
  readonly breakpoint: Breakpoint;
  readonly theme: ThemeName;
  readonly notify: Notify;
  readonly openPanel: (panel: Panel) => void;
  readonly commands: MutableRefObject<CommandHandler | undefined>;
  readonly loading: boolean;
}

/** The context; it has no default because a screen outside the app shell is a programming error. */
export const ScreenContext = createContext<ScreenServices | undefined>(undefined);

/** The shell services; throws a clear error outside `ViewerApp`. */
export function useScreenServices(): ScreenServices {
  const services = useContext(ScreenContext);
  if (!services) throw new Error("ScreenContext is missing: render screens inside ViewerApp");
  return services;
}

/** Registers the screen's command handler for the lifetime of the screen. */
export function useCommands(handler: CommandHandler): void {
  const { commands } = useScreenServices();
  // The handler is replaced on every render so it always sees current state; it is removed on unmount
  useEffect(() => {
    commands.current = handler;
    return () => { if (commands.current === handler) commands.current = undefined; };
  }, [commands, handler]);
}
