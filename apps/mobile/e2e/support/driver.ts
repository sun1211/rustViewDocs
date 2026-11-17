// The Detox driver (plan MOB-34): small helpers over Detox so specs read like what a user does. Element lookups, the in-app command
// channel (src/e2e/commands.ts) and launch helpers. Specs never import app code: the command shapes are kept loose on purpose.
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { by, device, element, expect as detoxExpect, waitFor } from "detox";

const run = promisify(execFile);

/** Default patience for UI that appears after an async step. */
export const T = 15_000;
/** Patience for app launch, which includes the JS bundle load. */
export const LAUNCH = 60_000;

let commandSeq = 0;

// ── element helpers ──────────────────────────────────────────────────────────
// Accessible parents carry an accessibilityLabel that their child text repeats, and iOS reports both for `by.label`.
// The parent comes first in the hierarchy, so `.atIndex(0)` is the tappable one on both platforms.

/** The (first) element with an accessibility label. */
export const byLabel = (label: string): Detox.NativeElement => element(by.label(label)).atIndex(0);
/** The (first) element showing a text. */
export const byText = (text: string): Detox.NativeElement => element(by.text(text)).atIndex(0);
/** The element with a test id. */
export const byId = (id: string): Detox.NativeElement => element(by.id(id));
/** The n-th element with a test id (lists). */
export const byIdAt = (id: string, index: number): Detox.NativeElement => element(by.id(id)).atIndex(index);

/** Waits for a label, then taps it. */
export async function tapLabel(label: string): Promise<void> {
  await waitFor(byLabel(label)).toBeVisible().withTimeout(T);
  await byLabel(label).tap();
}

/** Waits for an id, then taps it. */
export async function tapId(id: string): Promise<void> {
  await waitFor(byId(id)).toBeVisible().withTimeout(T);
  await byId(id).tap();
}

/** Waits for a text, then taps it. */
export async function tapText(text: string): Promise<void> {
  await waitFor(byText(text)).toBeVisible().withTimeout(T);
  await byText(text).tap();
}

/** The text must be visible within the timeout. */
export async function seeText(text: string, timeout = T): Promise<void> {
  await waitFor(byText(text)).toBeVisible().withTimeout(timeout);
}

/** The label must be visible within the timeout. */
export async function seeLabel(label: string, timeout = T): Promise<void> {
  await waitFor(byLabel(label)).toBeVisible().withTimeout(timeout);
}

/** The id must be visible within the timeout. */
export async function seeId(id: string, timeout = T): Promise<void> {
  await waitFor(byId(id)).toBeVisible().withTimeout(timeout);
}

/**
 * The id must exist (mounted), visible or not. Use it for screens and other layout containers: Detox decides visibility from the pixels
 * of the view itself, and a container that only lays out its children has none.
 */
export async function existsId(id: string, timeout = T): Promise<void> {
  // The first match only: a list or a page stack mounts the same id many times, and Detox on Android fails `toExist` on an ambiguous
  // matcher ("matches 4 views") where iOS accepts it
  await waitFor(byIdAt(id, 0)).toExist().withTimeout(timeout);
}

/** Something that must NOT be on screen (never matches, or is gone). */
export async function notSeeId(id: string): Promise<void> {
  await detoxExpect(element(by.id(id))).not.toExist();
}

/**
 * A page (or slide) was drawn: its canvas is mounted and at least one engine bitmap reached the UI's cache. Detox cannot snapshot a
 * Skia (Metal) view, so it cannot judge its visibility or read its pixels; the probe is the evidence that pixels arrived.
 */
export async function seeDrawnPage(timeout = T): Promise<void> {
  await existsId("page-canvas", timeout);
  await eventually(async () => Number(await read("ui-bitmap-entries")) > 0, true, timeout);
}

/** The element's accessibility label must become `label` within the timeout (page chips and counters carry their text as a label). */
export async function expectLabel(id: string, label: string, timeout = T): Promise<void> {
  await waitFor(byId(id)).toHaveLabel(label).withTimeout(timeout);
}

/** A text that must NOT be on screen. */
export async function notSeeText(text: string): Promise<void> {
  await detoxExpect(element(by.text(text))).not.toExist();
}

/** Types into a field by replacing its text. */
export async function setText(id: string, value: string): Promise<void> {
  await seeId(id);
  await byId(id).replaceText(value);
}

/** The app's id and the file in its cache folder where the overlay also writes each answer (src/e2e/overlay.tsx), Android only. */
const APP_ID = "app.viewdocs.mobile";
const ANSWER_FILE = "cache/e2e-result.txt";

/** Reads the answer file of the overlay through `adb run-as` (a debug build allows it); empty when there is none yet. */
async function readAnswerFile(): Promise<string> {
  // The adb of the SDK the build used; fall back to whatever is on the PATH
  const adb = process.env.ANDROID_HOME ? `${process.env.ANDROID_HOME}/platform-tools/adb` : "adb";
  try {
    const { stdout } = await run(adb, ["-s", device.id, "shell", "run-as", APP_ID, "cat", ANSWER_FILE]);
    return stdout.trim();
  } catch {
    // No file yet (nothing answered since the app was installed): the caller keeps polling until its deadline
    return "";
  }
}

/**
 * The text of the command overlay's result label. On Android a dialog is a separate window and Detox searches only the top one, so
 * while a dialog is up (a document opened with warnings) the label is out of reach: the answer is read from the file instead.
 */
async function readResult(): Promise<string> {
  try {
    return await textOf("e2e-result");
  } catch (error) {
    // iOS sees every window: a missing label there is a real failure
    if (device.getPlatform() !== "android") throw error;
    return readAnswerFile();
  }
}

/**
 * Typing into a field leaves the iOS keyboard up over the controls below it, where a tap would hit the keyboard. Opening and closing the
 * command box dismisses the keyboard (the dot rides above it, so it is always hittable) without touching any app state.
 */
export async function dismissKeyboard(): Promise<void> {
  await tapId("e2e-toggle");
  await tapId("e2e-toggle");
}

/** The visible text (label on iOS) of an element, for assertions Detox has no matcher for. */
export async function textOf(id: string): Promise<string> {
  const attributes = await byId(id).getAttributes();
  const single = "elements" in attributes ? attributes.elements[0] : attributes;
  return String((single?.text ?? single?.label ?? "") as string);
}

/**
 * Scrolls a container by `pixels`. The start point is the upper-middle of the view: Detox refuses to scroll from a point that another
 * view covers, and the page chip and the command dot sit along the bottom edge.
 */
export async function scrollBy(scrollId: string, pixels: number, direction: "down" | "up" = "down"): Promise<void> {
  await element(by.id(scrollId)).scroll(pixels, direction, 0.5, 0.3);
}

/** Scrolls the container `scrollId` down until `target` is visible. */
export async function scrollUntilVisible(scrollId: string, target: () => Detox.NativeElement, direction: "down" | "up" = "down"): Promise<void> {
  const STEPS = 14;
  for (let step = 0; step <= STEPS; step++) {
    try {
      await waitFor(target()).toBeVisible().withTimeout(step === 0 ? 6_000 : 500);
      return;
    } catch (error) {
      // The target never came on screen: report why
      if (step === STEPS) throw error;
    }
    await element(by.id(scrollId)).scroll(300, direction);
    // Let the fling settle: a tap on a target that is still moving lands beside it
    await new Promise((resolve) => setTimeout(resolve, 500));
  }
}

/** Polls `read` until it returns `expected`; the final mismatch is reported in full. */
export async function eventually<R>(read: () => Promise<R>, expected: R, timeout = T): Promise<void> {
  // Poll instead of waiting once: the value may settle just after the UI does
  // The last value seen is reported on failure so the cause is visible
  const deadline = Date.now() + timeout;
  let last: R | undefined;
  for (;;) {
    last = await read();
    if (last === expected) return;
    if (Date.now() > deadline) throw new Error(`expected ${String(expected)}, last saw ${String(last)}`);
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
}

/** Polls until the element's text contains `fragment`. */
export async function eventuallyContains(id: string, fragment: string, timeout = T): Promise<void> {
  // Poll the element text until it contains the fragment
  // The text seen last is reported on failure
  const deadline = Date.now() + timeout;
  for (;;) {
    const last = await textOf(id);
    if (last.includes(fragment)) return;
    if (Date.now() > deadline) throw new Error(`"${fragment}" never appeared in ${id}; last text was "${last}"`);
    await new Promise((resolve) => setTimeout(resolve, 200));
  }
}

/**
 * Runs `body` with Detox synchronization off. Needed to observe transient UI (progress, spinners) and to act while an async step is
 * still running: with sync on, Detox waits for the app to go idle first and skips right past it.
 */
export async function unsynced<R>(body: () => Promise<R>): Promise<R> {
  // Synchronization is switched back on even when the body throws
  await device.disableSynchronization();
  try {
    return await body();
  } finally {
    if (process.env["DETOX_NO_SYNC"] !== "1") await device.enableSynchronization();
  }
}

// ── in-app command channel (see src/e2e/commands.ts) ─────────────────────────

/** Sends one command through the overlay and waits for its own answer. */
async function sendCommand(command: Record<string, unknown>): Promise<{ id: string; answer: string }> {
  const id = String(++commandSeq);
  await tapId("e2e-toggle");
  try {
    await seeId("e2e-input", 4_000);
  } catch {
    // The box was already open (a tap on the dot during an app resume can be swallowed or doubled), so that tap closed it: open it again
    await tapId("e2e-toggle");
    await seeId("e2e-input");
  }
  // Hex, not JSON: iOS turns the quotes and apostrophes typed into a text field into curly ones
  await byId("e2e-input").replaceText(`hex:${Buffer.from(JSON.stringify({ id, ...command }), "utf8").toString("hex")}`);
  await byId("e2e-run").tap();
  // The result label starts with this command's own id, so a stale answer is never mistaken for it
  const deadline = Date.now() + T;
  for (;;) {
    const text = await readResult();
    if (text.startsWith(`${id}|`)) return { id, answer: text.slice(id.length + 1) };
    if (Date.now() > deadline) throw new Error(`no answer for e2e command ${JSON.stringify(command)}; label says "${text}"`);
    await new Promise((resolve) => setTimeout(resolve, 150));
  }
}

/** Runs a command that answers `ok`. */
export async function command(cmd: Record<string, unknown>): Promise<void> {
  const { answer } = await sendCommand(cmd);
  if (answer !== "ok") throw new Error(`e2e command ${JSON.stringify(cmd)} failed: ${answer}`);
}

/** Runs a command and returns its answer as text (for commands that answer a value, such as `probe`). */
export async function ask(cmd: Record<string, unknown>): Promise<string> {
  const { answer } = await sendCommand(cmd);
  return answer;
}

/** Reads an app-side value (`status`, `docs`, `active`, `recents`, `render-bytes`, …). */
export async function read(key: string): Promise<string> {
  // The answer is `key=value`; anything else is an error answer
  const { answer } = await sendCommand({ cmd: "read", key });
  const prefix = `${key}=`;
  if (!answer.startsWith(prefix)) throw new Error(`reading ${key} failed: ${answer}`);
  return answer.slice(prefix.length);
}

/** `read` repeated until it equals `expected`: for values that settle just after the UI does. */
export const expectRead = (key: string, expected: string, timeout = T): Promise<void> => eventually(() => read(key), expected, timeout);

// ── launch ───────────────────────────────────────────────────────────────────

/** Escape hatch for a device where a perpetual native animation keeps Detox from ever seeing the app idle: `DETOX_NO_SYNC=1`. */
async function applySyncPolicy(): Promise<void> {
  if (process.env["DETOX_NO_SYNC"] === "1") await device.disableSynchronization();
}

/** A clean app: relaunch the process, then forget settings, recents and imported files, and start the engine from nothing. */
export async function launchFresh(): Promise<void> {
  // Wait for the overlay (the app is up), wipe state, then wait for the home screen of the restarted engine
  await device.launchApp({ newInstance: true });
  await applySyncPolicy();
  await seeId("e2e-toggle", LAUNCH);
  await command({ cmd: "reset" });
  await seeId("open-file-button", LAUNCH);
}

/** Kills and reopens the app, keeping everything on disk (a user quitting and coming back). */
export async function relaunch(): Promise<void> {
  await device.launchApp({ newInstance: true });
  await applySyncPolicy();
  await seeId("e2e-toggle", LAUNCH);
}

/**
 * Core shows the reader's warnings (a font replaced, a picture skipped) once per document; the dialog covers the screen, so a spec that
 * wants to see the document dismisses it first. Most fixtures raise none, so the wait is short.
 */
export async function dismissWarnings(timeout = 6_000): Promise<void> {
  try {
    await waitFor(byId("warnings-ok")).toBeVisible().withTimeout(timeout);
  } catch {
    // No warnings for this document: nothing to dismiss
    return;
  }
  await byId("warnings-ok").tap();
}

/** Opens a fixture the way a picked file opens (copied into the sandbox, then through the host) and dismisses its warnings, if any. */
export async function openFixture(name: string): Promise<void> {
  await command({ cmd: "open", names: [name] });
  await dismissWarnings();
}

/** Queues the next picker answer (the picker double returns it when the app asks). */
export async function pickFixture(name: string): Promise<void> {
  await command({ cmd: "pick", names: [name] });
}
