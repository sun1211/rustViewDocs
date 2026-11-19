// The app's side of the UI's host bridge: whether the app is in the background (AppState), the motion and timing overrides, the
// cache probe the end-to-end build reads, and what the settings sheet's About group shows (the version and the bundled fonts).
import { AppState } from "react-native";
import type { HostBridge, UiStats } from "@viewdocs/ui-native";
import { APP_VERSION } from "../app-version";
import { fontCredits } from "./font-credits";

/** What the bridge needs from the app. */
export interface BridgeOptions {
  /** Receives the UI's cache probe (end-to-end builds only; a no-op otherwise). */
  readonly onUiStats: (read: () => UiStats) => void;
  /** Overrides of the UI's motion and slide-show timing (end-to-end builds only). */
  readonly reduceMotion: boolean | undefined;
  readonly slideShowIdleMs: number | undefined;
}

/** Creates the bridge the UI reads. */
export function createAppHostBridge(options: BridgeOptions): HostBridge {
  // `background` is hidden; `inactive` (the app switcher, a permission prompt) is not, so a short interruption never drops the caches
  const listeners = new Set<() => void>();
  const memoryListeners = new Set<() => void>();
  let hidden = AppState.currentState === "background";
  AppState.addEventListener("change", (state) => {
    const next = state === "background";
    // Only a real change is announced
    if (next === hidden) return;
    hidden = next;
    for (const l of [...listeners]) l();
  });
  // The UI reads `hidden` as a store: subscribe, then get; the listeners above are told only about real changes
  // The system's low-memory signal is passed on to whoever listens (the UI trims its caches and asks the host to release memory)
  AppState.addEventListener("memoryWarning", () => { for (const l of [...memoryListeners]) l(); });
  return {
    onMemoryWarning: (listener) => { memoryListeners.add(listener); return () => { memoryListeners.delete(listener); }; },
    hidden: {
      subscribe: (listener) => { listeners.add(listener); return () => { listeners.delete(listener); }; },
      get: () => hidden,
    },
    about: { version: APP_VERSION, fonts: fontCredits() },
    exposeStats: options.onUiStats,
    reduceMotion: options.reduceMotion,
    slideShowIdleMs: options.slideShowIdleMs,
  };
}
