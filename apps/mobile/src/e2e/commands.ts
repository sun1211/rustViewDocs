// The in-app command channel (plan MOB-33). Detox cannot call into JS, so tests type one JSON command into the E2E overlay's input
// and read the answer from its result label. Every command carries a caller-chosen `id`; the answer is `"<id>|<value>"`, so a test
// waits for its own answer and never reads a stale one. Pure logic: no React Native, unit-tested.
import type { OpenLimits } from "@viewdocs/core/domain";

/** One command from a test. */
export type E2ECommand =
  | { readonly id: string; readonly cmd: "reset" }
  | { readonly id: string; readonly cmd: "open"; readonly names: readonly string[] }
  | { readonly id: string; readonly cmd: "pick"; readonly names: readonly string[] }
  | { readonly id: string; readonly cmd: "limits"; readonly limits: Partial<OpenLimits> }
  | { readonly id: string; readonly cmd: "crash" }
  | { readonly id: string; readonly cmd: "probe" }
  | { readonly id: string; readonly cmd: "memwarn" }
  | { readonly id: string; readonly cmd: "read"; readonly key: string };

/** What a command needs from the running app. Implemented by the overlay host. */
export interface CommandEnv {
  /** Forgets settings, recents and imported files, then starts the engine again. */
  reset(): Promise<void>;
  /** Copies the named fixtures into the sandbox and opens them like a picked file. */
  openFixtures(names: readonly string[]): Promise<void>;
  /** Copies the named fixtures into the sandbox and answers the next picker call with them. */
  queuePick(names: readonly string[]): Promise<void>;
  /** Sets the open limits and starts the engine again with them. */
  setLimits(limits: Partial<OpenLimits>): Promise<void>;
  /** Kills the engine as a crash would. */
  crash(): Promise<void>;
  /** The supervisor's bounded liveness probe; resolves to its answer. */
  probe(): Promise<boolean>;
  /** The platform's low-memory signal. */
  memoryWarning(): Promise<void>;
  /** An app-side value for probes. */
  read(key: string): Promise<string>;
}

/** Prefix of a hex-encoded command. */
const HEX_PREFIX = "hex:";

/**
 * The driver sends commands as `hex:<utf-8 bytes in hex>`: iOS rewrites straight quotes and apostrophes typed into a text field
 * ("smart punctuation"), which would corrupt JSON and file names alike. Plain JSON is still accepted.
 */
export function decodeTransport(raw: string): string {
  // 1. Plain JSON passes through
  if (!raw.startsWith(HEX_PREFIX)) return raw;
  // 2. Hex must be whole bytes
  const hex = raw.slice(HEX_PREFIX.length);
  if (!/^([0-9a-f]{2})*$/i.test(hex)) throw new Error("hex command is malformed");
  // 3. Percent-decoding turns the byte pairs back into UTF-8 text
  return decodeURIComponent(hex.replace(/../g, "%$&"));
}

/** True for a plain object (JSON `null` and arrays are not commands). */
function isObject(value: unknown): value is Record<string, unknown> {
  // `Boolean(value)` rules out JSON null without writing the literal (convention §7)
  return typeof value === "object" && Boolean(value) && !Array.isArray(value);
}

/** Parses the text typed into the overlay. Throws a readable error for anything that is not a command. */
export function parseCommand(raw: string): E2ECommand {
  const parsed: unknown = JSON.parse(decodeTransport(raw));
  if (!isObject(parsed)) throw new Error("command must be a JSON object");
  const { id, cmd } = parsed;
  if (typeof id !== "string" || id === "") throw new Error("command needs a string id");
  if (typeof cmd !== "string") throw new Error("command needs a cmd");
  // Boundary cast: the shape is checked per command in `executeCommand`
  return parsed as unknown as E2ECommand;
}

/** Runs one command and returns its answer (the part after `"<id>|"`). */
export async function executeCommand(env: CommandEnv, command: E2ECommand): Promise<string> {
  // Each command maps to one env call; the answer is "ok" unless the command returns a value
  // `probe` answers true or false, `read` answers key=value, so a test can tell its own answer from a stale one
  // An unknown command is an error the test sees in the result label
  // Values are plain strings because the overlay shows them as text
  switch (command.cmd) {
    case "reset":
      await env.reset();
      return "ok";
    case "open":
      await env.openFixtures(command.names);
      return "ok";
    case "pick":
      await env.queuePick(command.names);
      return "ok";
    case "limits":
      await env.setLimits(command.limits);
      return "ok";
    case "crash":
      await env.crash();
      return "ok";
    case "probe":
      return String(await env.probe());
    case "memwarn":
      await env.memoryWarning();
      return "ok";
    case "read":
      return `${command.key}=${await env.read(command.key)}`;
    default:
      throw new Error(`unknown command: ${JSON.stringify(command)}`);
  }
}

/** Formats a command's outcome for the overlay's result label. */
export function formatResult(id: string, outcome: { readonly ok: true; readonly value: string } | { readonly ok: false; readonly error: string }): string {
  if (outcome.ok) return `${id}|${outcome.value}`;
  return `${id}|error:${outcome.error}`;
}
