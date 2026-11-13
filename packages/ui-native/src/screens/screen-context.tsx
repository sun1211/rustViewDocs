// Services shared by the screens: notifications, the dialogs opened from menus, the host and the layout class.
import { createContext, useContext } from "react";
import type { Notify } from "@viewdocs/react";
import type { HostBridge } from "./host.js";

/** Everything a screen can ask of the app shell. */
export interface ScreenServices {
  readonly host: HostBridge;
  readonly notify: Notify;
  /** Opens the document properties dialog. */
  readonly openInfo: () => void;
  /** Shows the system file picker and opens the chosen files. */
  readonly pickAndOpen: () => Promise<void>;
  /** Makes another open document the active one. */
  readonly activate: (docId: string) => Promise<void>;
  /** True while a file is opening (the loading bar shows under the top bar). */
  readonly loading: boolean;
  /** True when animation should be minimal: the system asked for reduced motion (or the host overrides it). */
  readonly reduceMotion: boolean;
  /** Tablet width: spreads and a side-by-side layout are offered. */
  readonly tablet: boolean;
}

/** The context; it has no default because a screen outside the app shell is a programming error. */
export const ScreenContext = createContext<ScreenServices | undefined>(undefined);

/** The shell services; throws a clear error outside `ViewerApp`. */
export function useScreenServices(): ScreenServices {
  const services = useContext(ScreenContext);
  if (!services) throw new Error("ScreenContext is missing: render screens inside ViewerApp");
  return services;
}
