// Keyboard shortcuts (design "Keyboard shortcuts") as a pure mapping from a key press and the screen state to a command.
// The component only calls `commandForKey` and dispatches the result, so every binding is unit-testable.
import type { DocumentKind } from "@viewdocs/core/domain";

/** What a key press can ask for. */
export type Command =
  | "open" | "close-tab" | "next-tab" | "previous-tab" | "palette" | "search-all" | "search" | "search-next" | "search-previous" | "goto" | "next-page" | "previous-page" | "first-page" | "last-page"
  | "zoom-in" | "zoom-out" | "zoom-actual" | "fit-width" | "fit-page" | "toggle-sidebar" | "fullscreen" | "present"
  | "toggle-notes" | "toggle-grid" | "escape" | "copy";

/** The parts of a keyboard event the mapping needs (a plain object in tests). */
export interface KeyPress {
  readonly key: string;
  readonly ctrlKey: boolean;
  readonly metaKey: boolean;
  readonly shiftKey: boolean;
  readonly altKey: boolean;
}

/** What is on screen, because the same key means different things in different places. */
export interface KeyContext {
  readonly kind: DocumentKind | undefined;
  readonly searchOpen: boolean;
  /** A text field has focus: plain keys must go to it. */
  readonly typing: boolean;
  /** Text is selected inside the focused field (the formula bar, the find box): Ctrl/Cmd+C then copies that text. */
  readonly fieldSelection?: boolean;
  /** A dialog is open: only Escape is handled. */
  readonly modal: boolean;
}

/** The command for a key press, or `undefined` when the key is not ours. */
export function commandForKey(press: KeyPress, ctx: KeyContext): Command | undefined {
  // 1. A modal owns the keyboard: Escape closes it, nothing else leaks to the viewer behind it
  if (ctx.modal) return press.key === "Escape" ? "escape" : undefined;
  const mod = press.ctrlKey || press.metaKey;
  // 2. Shortcuts with Ctrl/Cmd work everywhere, even in a text field
  if (mod && !press.altKey) {
    const command = commandForModifier(press.key.toLowerCase(), press.shiftKey);
    // Why: with text selected in a field, the viewer's copy (a cell range as TSV) would overwrite what the user selected
    if (command === "copy" && ctx.typing && ctx.fieldSelection === true) return undefined;
    return command;
  }
  // 3. Escape and Enter are handled by the field itself while typing; other keys belong to the field
  if (ctx.typing) return press.key === "Escape" ? "escape" : undefined;
  // 4. Function keys and plain keys
  return commandForPlainKey(press, ctx);
}

/** Ctrl/Cmd combinations. */
function commandForModifier(key: string, shift: boolean): Command | undefined {
  // Ctrl and Cmd are treated alike
  // Shift reverses the direction of Enter and of tab switching
  switch (key) {
    // Ctrl+T ("new tab") opens the file picker: a new tab is always a new file
    case "o": case "t": return "open";
    case "w": return "close-tab";
    // Ctrl+Tab and Ctrl+PageDown/PageUp cycle through the tabs, like a browser
    case "tab": return shift ? "previous-tab" : "next-tab";
    case "pagedown": return "next-tab";
    case "pageup": return "previous-tab";
    // Ctrl/Cmd+Shift+F searches the text of every open document; plain Ctrl/Cmd+F finds in this one
    case "f": return shift ? "search-all" : "search";
    // Ctrl/Cmd+K opens the palette: commands, documents, recent files and text
    case "k": return "palette";
    case "g": return "goto";
    case "c": return "copy";
    case "=": case "+": return "zoom-in";
    case "-": case "_": return "zoom-out";
    case "0": return "zoom-actual";
    case "1": return "fit-width";
    case "2": return "fit-page";
    case "enter": return shift ? "search-previous" : "search-next";
    default: return undefined;
  }
}

/** Keys without Ctrl/Cmd. */
function commandForPlainKey(press: KeyPress, ctx: KeyContext): Command | undefined {
  // Only PowerPoint uses the arrow keys for navigation
  // Digits are zoom shortcuts only when no field has focus
  const slides = ctx.kind === "slides";
  switch (press.key) {
    case "F4": return "toggle-sidebar";
    case "F5": return slides ? "present" : undefined;
    case "F11": return "fullscreen";
    case "Escape": return "escape";
    case "PageDown": return "next-page";
    case "PageUp": return "previous-page";
    case "Home": return "first-page";
    case "End": return "last-page";
    // Arrows page through slides; in Word and Excel they scroll
    case "ArrowRight": case "ArrowDown": return slides ? "next-page" : undefined;
    case "ArrowLeft": case "ArrowUp": return slides ? "previous-page" : undefined;
    case "Enter": return ctx.searchOpen ? (press.shiftKey ? "search-previous" : "search-next") : undefined;
    case "n": case "N": return slides ? "toggle-notes" : undefined;
    case "g": case "G": return slides ? "toggle-grid" : undefined;
    case "0": return "zoom-actual";
    case "1": return "fit-width";
    case "2": return "fit-page";
    default: return undefined;
  }
}
