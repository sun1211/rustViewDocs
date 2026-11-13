// The root component of the UI runtime: safe areas and gestures around the viewer, wired to the supervised engine runtime through the
// host adapters. It decides nothing about documents: that is core's, reached through the viewer proxy.
import { useEffect, useMemo, useSyncExternalStore, type ReactElement } from "react";
import { AppState, StyleSheet } from "react-native";
import { GestureHandlerRootView } from "react-native-gesture-handler";
import { SafeAreaProvider } from "react-native-safe-area-context";
import type { ViewerApi } from "@viewdocs/core/services";
import { EngineStatusScreen, ViewerRoot, type HostBridge } from "@viewdocs/ui-native";
import { createAppHostBridge } from "./adapters/app-host-bridge";
import { NativeLogSink } from "./adapters/native-log-sink";
import { createNativeHostIo } from "./adapters/native-host-io";
import { e2e } from "./e2e/hooks";
import { startRuntime } from "./runtime/start-runtime";
import { createSupervisor, type Supervisor } from "./runtime/supervisor";

/** Waits for a number of milliseconds. */
const wait = (ms: number): Promise<void> => new Promise((resolve) => { setTimeout(resolve, ms); });

/** Builds the supervisor over the real device capabilities (the end-to-end build steers them through the seam). */
function createAppSupervisor(): Supervisor {
  // The seam wraps the capabilities and reads limit overrides each time the engine starts (no-ops in a shipping build)
  const io = e2e.wrapIo(createNativeHostIo());
  return createSupervisor({
    start: () => startRuntime({ io, limitOverrides: e2e.limitOverrides(), logSink: new NativeLogSink() }),
    now: () => Date.now(),
    wait,
  });
}

/** The app. */
export function App(): ReactElement {
  const supervisor = useMemo(createAppSupervisor, []);
  const state = useSyncExternalStore(supervisor.subscribe, supervisor.getState);
  // Start the engine once; it runs for the life of the app. A resume proves it is still alive (the system may have killed work meanwhile)
  useEffect(() => {
    void supervisor.begin();
    const sub = AppState.addEventListener("change", (next) => { if (next === "active") void supervisor.probe(); });
    return () => { sub.remove(); supervisor.dispose(); };
  }, [supervisor]);
  // The bridge carries the cache probe of the end-to-end build and the motion overrides
  const host = useMemo<HostBridge>(() => createAppHostBridge({ onUiStats: e2e.onUiStats, reduceMotion: e2e.reduceMotion(), slideShowIdleMs: e2e.slideShowIdleMs() }), [supervisor]);
  // A restarted engine is announced once by the UI (the bridge carries the flag)
  const bridge = useMemo<HostBridge>(() => ({ ...host, restarted: state.restarted }), [host, state.restarted]);
  return (
    <GestureHandlerRootView style={styles.fill}>
      <SafeAreaProvider>
        <e2e.Host supervisor={supervisor}>
          {renderViewer(state.runtime?.viewer, bridge, state.epoch, state.status, () => { void supervisor.restartNow(); })}
        </e2e.Host>
      </SafeAreaProvider>
    </GestureHandlerRootView>
  );
}

/** The UI once the engine has answered (a new engine, by epoch, gets a fresh UI state); the status screen while there is none. */
function renderViewer(viewer: ViewerApi | undefined, host: HostBridge, epoch: number, status: "starting" | "ready" | "stopped", restart: () => void): ReactElement {
  if (!viewer) return <EngineStatusScreen status={getStatusScreen(status)} onRestart={restart} />;
  return <ViewerRoot key={epoch} viewer={viewer} host={host} />;
}

/** Which status screen to show while there is no engine: the stopped card once it was given up on, a quiet line otherwise. */
function getStatusScreen(status: "starting" | "ready" | "stopped"): "starting" | "stopped" {
  if (status === "stopped") return "stopped";
  return "starting";
}

const styles = StyleSheet.create({
  fill: { flex: 1 },
});
