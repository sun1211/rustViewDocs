// The E2E implementation of the seam (Metro resolves it instead of `hooks.ts` when VIEWDOCS_E2E=1): the command overlay, the picker
// and clipboard doubles, and the commands that steer the engine runtime. Everything else in the app is the real thing.
import { useCallback, useMemo, useSyncExternalStore, type ReactElement } from "react";
import { LogBox, View } from "react-native";
import { DocumentDirectoryPath } from "@dr.pogodin/react-native-fs";
import type { UiStats } from "@viewdocs/ui-native";
import type { OpenLimits } from "@viewdocs/core/domain";
import type { HostIo } from "../engine/host-io.js";
import type { E2EHooks, SeamProps } from "./hooks.js";
import { executeCommand, formatResult, parseCommand, type CommandEnv } from "./commands.js";
import { E2EController } from "./controller.js";
import { copyFixtures, wipeSandbox } from "./fixtures.js";
import { E2EOverlay } from "./overlay.js";

// The suite runs with reduce-motion on (below), which makes Reanimated print a development-only warning. In a debug build LogBox shows
// it as a red toast over the bottom of the screen, where it can swallow taps meant for the bottom bar; this one message is hidden.
LogBox.ignoreLogs(["[Reanimated] Reduced motion setting is enabled"]);

/** The state the commands share: one controller and the UI's cache probe. */
const controller = new E2EController();
let uiStats: (() => UiStats) | undefined;

/** The E2E hooks. */
export const e2e: E2EHooks = {
  Host,
  wrapIo,
  limitOverrides: () => controller.limits(),
  // The suite needs a still screen (Detox waits for animations to end) and slide-show controls that stay up
  reduceMotion: () => true,
  slideShowIdleMs: () => 10 * 60_000,
  onUiStats: (read) => { uiStats = read; },
};

/** Steers the picker and records links and clipboard text; everything else is the real device. */
function wrapIo(io: HostIo): HostIo {
  return {
    ...io,
    // A test cannot drive the system picker: it answers from the queue, and cancels when nothing is queued
    pick: async () => controller.nextPick(),
    // A test cannot watch the browser or read the pasteboard: it asks what the app tried
    openUrl: async (url) => { controller.recordUrl(url); },
    copyText: async (text) => { controller.recordCopy(text); await io.copyText(text); },
  };
}

/** Wraps the app with the overlay and runs the commands typed into it. */
function Host({ supervisor, children }: SeamProps): ReactElement {
  // The supervisor's state is read through the store so `status` and `epoch` are always current
  useSyncExternalStore(supervisor.subscribe, supervisor.getState);
  const env = useMemo(() => createEnv(supervisor), [supervisor]);
  const run = useCallback(async (raw: string): Promise<string> => {
    // 1. Parse (a malformed command still gets an answer, tagged with whatever id could be read)
    let id = "?";
    try {
      const command = parseCommand(raw);
      id = command.id;
      // 2. Execute and answer with the value
      return formatResult(id, { ok: true, value: await executeCommand(env, command) });
    } catch (e) {
      return formatResult(id, { ok: false, error: e instanceof Error ? e.message : "failed" });
    }
  }, [env]);
  return (
    <View style={{ flex: 1 }}>
      {children}
      <E2EOverlay onRun={run} />
    </View>
  );
}

/** The commands' view of the running app. */
function createEnv(supervisor: SeamProps["supervisor"]): CommandEnv {
  const runtime = (): NonNullable<ReturnType<SeamProps["supervisor"]["getState"]>["runtime"]> => {
    const rt = supervisor.getState().runtime;
    if (!rt) throw new Error("engine is not running");
    return rt;
  };
  // Each command is one small step on the supervised engine; the heavy lifting stays in the controller and the fixture helpers
  // A command that needs the engine fails with a readable error while it is not running
  return {
    async reset() {
      // 1. Write what is pending, so nothing is saved after the wipe; 2. wipe; 3. start the engine again from nothing
      await supervisor.getState().runtime?.host.flush();
      await wipeSandbox(`${DocumentDirectoryPath}/viewdocs`);
      controller.reset();
      await supervisor.restartNow();
    },
    async openFixtures(names) { await runtime().host.openPaths(await copyFixtures(names)); },
    async queuePick(names) { controller.queuePick(await copyFixtures(names)); },
    async setLimits(limits: Partial<OpenLimits>) { controller.setLimits(limits); await supervisor.restartNow(); },
    async crash() { await supervisor.died(); },
    probe: () => supervisor.probe(),
    async memoryWarning() { await runtime().viewer.releaseMemory("suspend"); },
    read: (key) => readValue(supervisor, key),
  };
}

/** Answers `read` keys: engine status and counters, the snapshot summary, cache sizes, and what the app handed to the system. */
async function readValue(supervisor: SeamProps["supervisor"], key: string): Promise<string> {
  const state = supervisor.getState();
  // Values that need no running engine: the supervisor's own state and what the app handed to the system
  // A missing probe reads as -1 so a test can tell "not wired" from "empty"
  if (key === "status") return state.status;
  if (key === "epoch") return String(state.epoch);
  if (key === "restarted") return String(state.restarted);
  if (key === "opened-url") return controller.lastUrl();
  if (key === "url-count") return String(controller.urlCount());
  if (key === "copied") return controller.lastCopy();
  if (key === "ui-bitmap-bytes") return String(uiStats?.().bitmapBytes ?? -1);
  if (key === "ui-bitmap-entries") return String(uiStats?.().bitmapEntries ?? -1);
  // Values read from the engine; each needs it to be running
  const rt = state.runtime;
  if (!rt) return "none";
  if (key === "render-bytes") return String(rt.host.stats().renderBytes);
  if (key === "picture-bytes") return String(rt.host.stats().pictureBytes);
  // The snapshot summary: one call, then plain reads
  const snap = await rt.viewer.snapshot();
  const active = snap.documents.find((d) => d.id === snap.activeId);
  if (key === "docs") return String(snap.documents.length);
  if (key === "active") return active?.name ?? "none";
  if (key === "kind") return active?.kind ?? "none";
  if (key === "count") return String(active?.count ?? 0);
  if (key === "recents") return snap.recents.map((r) => r.name).join("|");
  if (key === "failure") return snap.failure?.error.key ?? "none";
  if (key === "dialog") return snap.dialog?.kind ?? "none";
  // "none" until the first launch has saved a theme (it does so as soon as the first snapshot arrives)
  if (key === "theme") return snap.view.appTheme ?? "none";
  // The other stored view settings the settings sheet changes, as plain text
  if (key === "view-paper") return snap.view.paper;
  if (key === "view-layout") return snap.view.layout;
  if (key === "view-markup") return String(snap.view.showMarkup);
  if (key === "view-gridlines") return String(snap.view.showGridlines);
  if (key === "view-status-bar") return String(snap.view.showStatusBar);
  if (key === "show") return snap.show ? String(snap.show.step.slide) : "none";
  throw new Error(`unknown key: ${key}`);
}
