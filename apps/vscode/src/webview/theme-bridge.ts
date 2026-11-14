// The theme of the page follows VS Code (plan §5.4 "Theme"): the host marks `body` with `vscode-light`, `vscode-dark`,
// `vscode-high-contrast` or `vscode-high-contrast-light`. Only light or dark (and a high-contrast outline class) follow VS Code; the
// design tokens stay ViewDocs's. A setting can pin light or dark over VS Code's.
import type { ThemeName } from "@viewdocs/tokens";
import type { ThemePin } from "../shared/messages.js";

/** What the bridge reads from a `body` class list. */
export interface ThemeReading {
  readonly theme: ThemeName;
  readonly highContrast: boolean;
}

/** The theme a class list stands for: light unless dark or high-contrast (dark) is set; high contrast is a flag on top. */
export function themeFromClasses(classes: readonly string[]): ThemeReading {
  // 1. High contrast comes in a dark and a light flavour; the light one is `vscode-high-contrast-light`
  const highContrast = classes.includes("vscode-high-contrast") || classes.includes("vscode-high-contrast-light");
  const light = classes.includes("vscode-light") || classes.includes("vscode-high-contrast-light");
  const dark = classes.includes("vscode-dark") || (classes.includes("vscode-high-contrast") && !light);
  // 2. Anything else (no class yet, an unknown theme kind) is light, the design system's default
  return { theme: dark ? "dark" : "light", highContrast };
}

/** The theme to show: the pinned one, else VS Code's. */
export function resolveVsCodeTheme(reading: ThemeReading, pin: ThemePin): ThemeName {
  return pin ?? reading.theme;
}

/** The class that stronger outlines hang on (CSS in this app, not in ui-dom). */
export const HIGH_CONTRAST_CLASS = "vd-hc";

/** A live view of the host's theme. */
export interface ThemeWatcher {
  /** The current reading. */
  read(): ThemeReading;
  /** Calls `listener` whenever the reading changes; returns how to stop. */
  subscribe(listener: (reading: ThemeReading) => void): () => void;
}

/** Watches `body`'s class list with a MutationObserver (VS Code changes it when the colour theme changes). */
export function watchBodyTheme(body: HTMLElement): ThemeWatcher {
  const read = (): ThemeReading => {
    const reading = themeFromClasses([...body.classList]);
    // The high-contrast outline class follows the reading wherever it is read
    body.classList.toggle(HIGH_CONTRAST_CLASS, reading.highContrast);
    return reading;
  };
  // The reading is live; a subscriber hears only real theme changes
  return {
    read,
    subscribe: (listener) => {
      // Class changes only; compare before telling the listener, because the toggle above also changes the class list
      let last = read();
      const observer = new MutationObserver(() => {
        // VS Code swaps the whole class list when the colour theme changes
        const now = read();
        // Our own high-contrast toggle also fires this observer: equal readings are not news
        if (now.theme === last.theme && now.highContrast === last.highContrast) return;
        last = now;
        listener(now);
      });
      observer.observe(body, { attributes: true, attributeFilter: ["class"] });
      return () => { observer.disconnect(); };
    },
  };
}
