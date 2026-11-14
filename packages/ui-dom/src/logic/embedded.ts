// Decisions of the embedded shell (a host that owns the window, such as a VS Code editor tab) as pure functions, so each is testable.
import type { HostCommand } from "../screens/host.js";
import type { Command } from "./keys.js";

/**
 * Key commands that belong to the embedding shell: it has its own tabs, open dialog and a search across its tabs (the app's own "search
 * all" only reaches the one document a shell tab holds), so the app leaves these keys alone.
 */
const HOST_OWNED: ReadonlySet<Command> = new Set<Command>(["open", "close-tab", "next-tab", "previous-tab", "search-all"]);

/** True for a command the embedding shell handles itself (the key is not claimed and nothing happens in the app). */
export function isHostOwnedCommand(command: Command): boolean {
  return HOST_OWNED.has(command);
}

/**
 * True when the embedded shell must stop a key event from reaching anything else on the page. The host forwards every key it sees to its
 * own keybindings, so a key the app acts on would otherwise be acted on twice (Ctrl+K opens the palette and starts a chord).
 */
export function shouldClaimKey(command: Command | undefined, embedded: boolean): boolean {
  // Outside an embedding nothing is claimed; inside, every key the app handles is, except the ones the shell owns
  if (!embedded || command === undefined) return false;
  return !isHostOwnedCommand(command);
}

/** The key command a host command stands for, or `undefined` for the host commands that are not keys (panels, reload, outline). */
export function keyCommandOf(command: HostCommand): Command | undefined {
  // The four host-only commands have no key; everything else is a key command already
  switch (command) {
    case "properties":
    case "shortcuts":
    case "reload":
    case "show-outline":
      return undefined;
    default:
      // Narrowed to a key command by the cases above
      return command;
  }
}

/** Every command a host may send. A record keyed by the type, so adding a command to the type fails to compile until it is listed here. */
const KNOWN_HOST_COMMANDS: Readonly<Record<HostCommand, true>> = {
  "open": true, "close-tab": true, "next-tab": true, "previous-tab": true, "palette": true, "search-all": true, "search": true, "search-next": true,
  "search-previous": true, "goto": true, "next-page": true, "previous-page": true, "first-page": true, "last-page": true, "zoom-in": true,
  "zoom-out": true, "zoom-actual": true, "fit-width": true, "fit-page": true, "toggle-sidebar": true, "fullscreen": true, "present": true,
  "toggle-notes": true, "toggle-grid": true, "escape": true, "copy": true, "properties": true, "shortcuts": true, "reload": true, "show-outline": true,
};

/** True when `value` is a command the app knows (a host's message is untrusted data until checked). */
export function isHostCommand(value: unknown): value is HostCommand {
  // Own keys only: "constructor" and "__proto__" are not commands
  return typeof value === "string" && Object.prototype.hasOwnProperty.call(KNOWN_HOST_COMMANDS, value);
}

/** The names of every command a host may send (tests compare a host's own tables against it). */
export function hostCommandNames(): readonly HostCommand[] {
  return Object.keys(KNOWN_HOST_COMMANDS) as HostCommand[];
}
